//! Position-based MPM on the graphics card (stage 8), behind the crate's
//! `gpu` feature and the solver's Compute setting, on the device the
//! particles use (`particle_gpu.rs`).
//!
//! A material body's whole frame runs on the card: its points go up once,
//! every substep and iteration runs there (`mpm_gpu.wgsl`, the same steps
//! as `pb_substep` in `mpm_world.rs`), and the points come back once. The
//! CPU only works out, for each substep, which grid nodes touch a body
//! and how that body moves there (`NodeContact`), since bodies can be any
//! shape. P2G adds fixed-point integers, so the result is the same every
//! time on the same machine and driver, and within a small tolerance of
//! the CPU path; the cache records which made it.
//!
//! Left on the CPU: bodies a force reaches and bodies with rest layers.
//! Points that end up inside a body are not pushed back out on the card
//! (the grid keeps them out; the CPU path does both).

use std::sync::{Arc, OnceLock};

use crate::particle_gpu::{Gpu, bind, gpu};

/// Threads per workgroup; matches `@workgroup_size` in the shader.
const WORKGROUP: u32 = 64;
/// The most workgroups one dispatch may have along x.
const MAX_GROUPS: u32 = 65_535;
/// Floats a point takes on the card (`mpm_gpu.wgsl`).
pub(crate) const POINT_WORDS: usize = 28;
/// Floats a node contact takes on the card.
const CONTACT_WORDS: usize = 20;

/// The compiled kernels.
pub(crate) struct MpmGpu {
    gpu: Arc<Gpu>,
    layout: wgpu::BindGroupLayout,
    begin: wgpu::ComputePipeline,
    p2g: wgpu::ComputePipeline,
    update: wgpu::ComputePipeline,
    collide: wgpu::ComputePipeline,
    g2p: wgpu::ComputePipeline,
    integrate: wgpu::ComputePipeline,
    mark: wgpu::ComputePipeline,
    /// One frame at a time on the card.
    turn: std::sync::Mutex<()>,
}

static MPM_GPU: OnceLock<Option<Arc<MpmGpu>>> = OnceLock::new();

/// The material-point kernels on the graphics card, or `None` without one.
pub(crate) fn mpm_gpu() -> Option<Arc<MpmGpu>> {
    MPM_GPU
        .get_or_init(|| gpu().map(|g| Arc::new(MpmGpu::new(g))))
        .clone()
}

/// A grid node next to up to two bodies: their outward normals, how far
/// their surface moves there in a substep and how far the node is from
/// it, in cells.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct NodeContact {
    pub node: u32,
    pub normals: [[f32; 3]; 2],
    pub surface: [[f32; 3]; 2],
    /// Each node's signed distance from the body's surface, cells
    /// (negative inside).
    pub gaps: [f32; 2],
}

/// What stays the same through a frame (`Params` in the shader).
pub(crate) struct GpuParams {
    pub dims: [u32; 3],
    pub origin: [f32; 3],
    pub dx: f32,
    pub share: f32,
    /// 0 liquid, 1 snow, 2 Drucker-Prager, 3 elastic.
    pub law: u32,
    pub friction: f32,
    pub viscous: f32,
    /// Gravity's displacement a substep, cells.
    pub gravity: [f32; 3],
    pub law_a: f32,
    pub law_b: f32,
    /// The material's adhesion as the displacement (cells a substep) it
    /// takes off a node of unit mass that leaves a body it touches.
    pub grip: f32,
    /// Snow's hardening (0 for the other laws).
    pub law_c: f32,
}

/// One material body's frame.
pub(crate) struct GpuJob<'a> {
    pub params: GpuParams,
    pub substeps: u32,
    pub iterations: u32,
    /// `POINT_WORDS` floats a point.
    pub points: &'a [f32],
    /// Per substep, the nodes next to bodies.
    pub contacts: &'a [Vec<NodeContact>],
}

impl MpmGpu {
    fn new(gpu: Arc<Gpu>) -> MpmGpu {
        let device = gpu.device();
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("mpm"),
            source: wgpu::ShaderSource::Wgsl(include_str!("mpm_gpu.wgsl").into()),
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty,
            count: None,
        };
        let storage = |read_only| wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let uniform = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mpm"),
            entries: &[
                entry(0, uniform),
                entry(1, uniform),
                entry(2, storage(false)),
                entry(3, storage(false)),
                entry(4, storage(false)),
                entry(5, storage(true)),
                entry(6, storage(false)),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("mpm"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("mpm"),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        MpmGpu {
            begin: pipeline("begin"),
            p2g: pipeline("p2g"),
            update: pipeline("update"),
            collide: pipeline("collide"),
            g2p: pipeline("g2p"),
            integrate: pipeline("integrate"),
            mark: pipeline("mark"),
            layout,
            gpu,
            turn: std::sync::Mutex::new(()),
        }
    }

    pub fn path(&self) -> crate::solver::ComputePath {
        self.gpu.path()
    }

    /// Runs one body's frame and returns its points, `POINT_WORDS` floats
    /// each. `None` when the card can't (the grid or the points don't fit
    /// its limits, or the device is gone); the caller then steps on the
    /// CPU.
    pub fn step_frame(&self, job: &GpuJob) -> Option<Vec<f32>> {
        let device = self.gpu.device();
        let queue = self.gpu.queue();
        let points = u32::try_from(job.points.len() / POINT_WORDS).ok()?;
        let [nx, ny, nz] = job.params.dims;
        let nodes = nx.checked_mul(ny)?.checked_mul(nz)?;
        let limit = u64::from(device.limits().max_storage_buffer_binding_size);
        let point_bytes = (job.points.len() * 4) as u64;
        let grid_bytes = u64::from(nodes) * 16;
        if points == 0 || point_bytes > limit || grid_bytes > limit {
            return None;
        }
        let point_groups = groups(points)?;
        let node_groups = groups(nodes)?;
        let _turn = self.turn.lock().ok()?;
        use wgpu::BufferUsages as U;
        let buffer = |size: u64, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("mpm"),
                size: size.max(16),
                usage,
                mapped_at_creation: false,
            })
        };
        let params = buffer(80, U::UNIFORM | U::COPY_DST);
        let step = buffer(16, U::UNIFORM | U::COPY_DST);
        let pts = buffer(point_bytes, U::STORAGE | U::COPY_DST | U::COPY_SRC);
        let sums = buffer(grid_bytes, U::STORAGE | U::COPY_DST);
        let grid = buffer(grid_bytes, U::STORAGE);
        let all: Vec<NodeContact> = job.contacts.iter().flatten().copied().collect();
        let contacts = buffer(
            (all.len().max(1) * CONTACT_WORDS * 4) as u64,
            U::STORAGE | U::COPY_DST,
        );
        let back = buffer(point_bytes, U::MAP_READ | U::COPY_DST);
        let lookup = buffer(u64::from(nodes) * 4, U::STORAGE | U::COPY_DST);
        queue.write_buffer(&params, 0, &params_bytes(&job.params, points, nodes));
        queue.write_buffer(&pts, 0, &f32_bytes(job.points));
        if !all.is_empty() {
            queue.write_buffer(&contacts, 0, &contact_bytes(&all));
        }
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mpm"),
            layout: &self.layout,
            entries: &[
                bind(0, &params),
                bind(1, &step),
                bind(2, &pts),
                bind(3, &sums),
                bind(4, &grid),
                bind(5, &contacts),
                bind(6, &lookup),
            ],
        });
        let mut start = 0u32;
        for k in 0..job.substeps as usize {
            let count = u32::try_from(job.contacts.get(k).map_or(0, Vec::len)).ok()?;
            queue.write_buffer(&step, 0, &u32_bytes(&[start, count, 0, 0]));
            start += count;
            let mut encoder = device.create_command_encoder(&Default::default());
            let run = |encoder: &mut wgpu::CommandEncoder, pipeline, (x, y)| {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &group, &[]);
                pass.dispatch_workgroups(x, y, 1);
            };
            run(&mut encoder, &self.begin, point_groups);
            encoder.clear_buffer(&lookup, 0, None);
            if count > 0 {
                run(&mut encoder, &self.mark, groups(count)?);
            }
            for _ in 0..job.iterations {
                encoder.clear_buffer(&sums, 0, None);
                run(&mut encoder, &self.p2g, point_groups);
                run(&mut encoder, &self.update, node_groups);
                if count > 0 {
                    run(&mut encoder, &self.collide, groups(count)?);
                }
                run(&mut encoder, &self.g2p, point_groups);
            }
            run(&mut encoder, &self.integrate, point_groups);
            if k + 1 == job.substeps as usize {
                encoder.copy_buffer_to_buffer(&pts, 0, &back, 0, point_bytes);
            }
            queue.submit([encoder.finish()]);
        }
        let words = self.gpu.read_back(&back, point_bytes)?;
        Some(words.into_iter().map(f32::from_bits).collect())
    }
}

/// Workgroups along x and y for `count` threads (`point_index` in the
/// shader spreads them over y past `MAX_GROUPS`).
fn groups(count: u32) -> Option<(u32, u32)> {
    let groups = count.div_ceil(WORKGROUP);
    let y = groups.div_ceil(MAX_GROUPS);
    (y <= MAX_GROUPS).then_some((groups.min(MAX_GROUPS), y))
}

fn f32_bytes(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn u32_bytes(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// `Params` as the shader lays it out (vec3s on 16-byte boundaries).
fn params_bytes(p: &GpuParams, points: u32, nodes: u32) -> Vec<u8> {
    let f = f32::to_bits;
    let words = [
        p.dims[0],
        p.dims[1],
        p.dims[2],
        points,
        f(p.origin[0]),
        f(p.origin[1]),
        f(p.origin[2]),
        f(p.dx),
        f(p.share),
        p.law,
        f(p.friction),
        f(p.viscous),
        f(p.gravity[0]),
        f(p.gravity[1]),
        f(p.gravity[2]),
        f(p.law_a),
        f(p.law_b),
        nodes,
        f(p.grip),
        f(p.law_c),
    ];
    u32_bytes(&words)
}

/// The contacts as the shader's `Contact` (a node index, three pad words,
/// then four vec4s).
fn contact_bytes(contacts: &[NodeContact]) -> Vec<u8> {
    let mut words = Vec::with_capacity(contacts.len() * CONTACT_WORDS);
    for c in contacts {
        words.extend([c.node, 0, 0, 0]);
        for k in 0..2 {
            let [nx, ny, nz] = c.normals[k];
            words.extend([nx, ny, nz, c.gaps[k]].map(f32::to_bits));
            let [sx, sy, sz] = c.surface[k];
            words.extend([sx, sy, sz, 0.0].map(f32::to_bits));
        }
    }
    u32_bytes(&words)
}
