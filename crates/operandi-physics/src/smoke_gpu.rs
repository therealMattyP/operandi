//! Smoke advection on the graphics card (stage 9), behind the crate's
//! `gpu` feature and the solver's Compute setting, like the particles
//! (`particle_gpu.rs`, whose device it shares).
//!
//! Advection is the biggest share of a smoke step. Each step the box's
//! face velocities and the channels with something in them go up, two
//! passes per field run there (`smoke_gpu.wgsl`, the same MacCormack step
//! as `smoke_advect.rs`), and the moved fields come back. Everything else
//! (sources, burning, forces, the pressure solve) stays on the CPU for
//! now. The result is the same on the same machine and driver and within
//! rounding of the CPU path; the cache records which made it.

use std::sync::{Arc, Mutex, OnceLock};

use crate::particle_gpu::{Gpu, bind, gpu};
use crate::smoke_advect::Dims;

/// Threads per workgroup; matches `@workgroup_size` in the shader.
const WORKGROUP: u32 = 64;
/// Workgroups along x per row; the shader spreads more over y.
const ROW_GROUPS: u32 = 65_535;

/// The compiled kernels and the buffers kept between steps.
pub(crate) struct SmokeGpu {
    gpu: Arc<Gpu>,
    layout: wgpu::BindGroupLayout,
    forward: wgpu::ComputePipeline,
    correct: wgpu::ComputePipeline,
    pool: Mutex<Vec<wgpu::Buffer>>,
    /// The pressure solve's kernels (`smoke_gpu_pressure.rs`).
    pressure: Option<crate::smoke_gpu_pressure::PressureKernels>,
}

static SMOKE_GPU: OnceLock<Option<Arc<SmokeGpu>>> = OnceLock::new();

/// The smoke kernels on the graphics card, or `None` without one.
pub(crate) fn smoke_gpu() -> Option<Arc<SmokeGpu>> {
    SMOKE_GPU
        .get_or_init(|| gpu().map(|g| Arc::new(SmokeGpu::new(g))))
        .clone()
}

/// One field to move: its values and where its nodes are.
pub(crate) struct GpuField<'a> {
    pub data: &'a [f32],
    pub size: [usize; 3],
    pub offset: [f32; 3],
}

impl SmokeGpu {
    fn new(gpu: Arc<Gpu>) -> SmokeGpu {
        let device = gpu.device();
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("smoke"),
            source: wgpu::ShaderSource::Wgsl(include_str!("smoke_gpu.wgsl").into()),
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
            label: Some("smoke"),
            entries: &[
                entry(0, uniform),
                entry(1, storage(true)),
                entry(2, storage(true)),
                entry(3, storage(true)),
                entry(4, storage(true)),
                entry(5, storage(false)),
                entry(6, storage(false)),
                entry(7, storage(false)),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("smoke"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("smoke"),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let forward = pipeline("forward_pass");
        let correct = pipeline("correct_pass");
        let pressure = crate::smoke_gpu_pressure::PressureKernels::new(device);
        SmokeGpu {
            pressure,
            gpu,
            layout,
            forward,
            correct,
            pool: Mutex::new(Vec::new()),
        }
    }

    /// Solves the pressure on the card (`smoke_gpu_pressure.rs`): the
    /// pressure and the iterations, or `None` when the card can't.
    pub fn solve_pressure(
        &self,
        mg: &crate::smoke_multigrid::Multigrid,
        b: &[f64],
        iterations: u32,
        tolerance: f64,
    ) -> Option<(Vec<f64>, u32)> {
        self.solve_pressure_checking(mg, b, iterations, (tolerance, 1))
    }

    /// [`SmokeGpu::solve_pressure`], looking at the residual only every
    /// `every` iterations (the iterations taken are then a multiple of
    /// it): fewer waits on the card for a few iterations more.
    pub fn solve_pressure_checking(
        &self,
        mg: &crate::smoke_multigrid::Multigrid,
        b: &[f64],
        iterations: u32,
        (tolerance, every): (f64, u32),
    ) -> Option<(Vec<f64>, u32)> {
        let kernels = self.pressure.as_ref()?;
        // One solve at a time on the card.
        let _turn = self.pool.lock().ok()?;
        crate::smoke_gpu_pressure::solve(&self.gpu, kernels, mg, b, iterations, (tolerance, every))
    }

    pub fn path(&self) -> crate::solver::ComputePath {
        self.gpu.path()
    }

    /// Moves `fields` with the air (`u`, `v`, `w` on the faces of box `d`)
    /// for `dt` seconds, with clean, still air coming in through `ambient`'s
    /// open sides. `None` when the card can't (the caller then
    /// moves them on the CPU).
    pub fn advect(
        &self,
        d: &Dims,
        vel: [&[f32]; 3],
        fields: &[GpuField],
        dt: f32,
        ambient: crate::smoke_advect::Ambient,
    ) -> Option<Vec<Vec<f32>>> {
        let device = self.gpu.device();
        let queue = self.gpu.queue();
        let biggest = fields.iter().map(|f| f.data.len()).max()?;
        let rows = u32::try_from(biggest)
            .ok()?
            .div_ceil(WORKGROUP)
            .div_ceil(ROW_GROUPS);
        if rows > ROW_GROUPS {
            return None;
        }
        let mut pool = self.pool.lock().ok()?;
        use wgpu::BufferUsages as U;
        let storage = U::STORAGE | U::COPY_DST | U::COPY_SRC;
        // Buffers: 0-2 velocity, 3 field, 4 forward, 5 range, 6 out, then
        // one parameter block and one read-back buffer per field.
        let mut sizes: Vec<(u64, U)> = vec![
            (bytes_of(vel[0].len()), storage),
            (bytes_of(vel[1].len()), storage),
            (bytes_of(vel[2].len()), storage),
            (bytes_of(biggest), storage),
            (bytes_of(biggest), storage),
            (bytes_of(2 * biggest), storage),
            (bytes_of(biggest), storage),
        ];
        for _ in fields {
            sizes.push((64, U::UNIFORM | U::COPY_DST));
            sizes.push((bytes_of(biggest), U::MAP_READ | U::COPY_DST));
        }
        let buffers = buffers(device, &mut pool, &sizes);
        for (a, data) in vel.iter().enumerate() {
            queue.write_buffer(&buffers[a], 0, &f32_bytes(data));
        }
        // A cell field needs its own buffer on the card (a face field is
        // already up as velocity): the passes of all fields go in one
        // submission.
        let own: Vec<Option<wgpu::Buffer>> = fields
            .iter()
            .map(|f| {
                if vel.iter().any(|v| std::ptr::eq(*v, f.data)) {
                    return None;
                }
                let b = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("smoke field"),
                    size: bytes_of(f.data.len()),
                    usage: storage,
                    mapped_at_creation: false,
                });
                queue.write_buffer(&b, 0, &f32_bytes(f.data));
                Some(b)
            })
            .collect();
        let mut encoder = device.create_command_encoder(&Default::default());
        for (k, f) in fields.iter().enumerate() {
            let params = &buffers[7 + 2 * k];
            queue.write_buffer(params, 0, &params_bytes(d, f, dt, ambient.bits()));
            let src = match (&own[k], vel.iter().position(|v| std::ptr::eq(*v, f.data))) {
                (Some(b), _) => b,
                (None, Some(a)) => &buffers[a],
                (None, None) => return None,
            };
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("smoke"),
                layout: &self.layout,
                entries: &[
                    bind(0, params),
                    bind(1, &buffers[0]),
                    bind(2, &buffers[1]),
                    bind(3, &buffers[2]),
                    bind(4, src),
                    bind(5, &buffers[4]),
                    bind(6, &buffers[5]),
                    bind(7, &buffers[6]),
                ],
            });
            let count = f.data.len() as u32;
            let groups = count.div_ceil(WORKGROUP);
            let (x, y) = (groups.min(ROW_GROUPS), groups.div_ceil(ROW_GROUPS));
            for pipeline in [&self.forward, &self.correct] {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &group, &[]);
                pass.dispatch_workgroups(x, y, 1);
            }
            encoder.copy_buffer_to_buffer(
                &buffers[6],
                0,
                &buffers[8 + 2 * k],
                0,
                bytes_of(f.data.len()),
            );
        }
        queue.submit([encoder.finish()]);
        // `pool` stays locked until the fields are read back: one step at
        // a time uses the buffers.
        let mut out = Vec::with_capacity(fields.len());
        for (k, f) in fields.iter().enumerate() {
            let words = self
                .gpu
                .read_back(&buffers[8 + 2 * k], bytes_of(f.data.len()))?;
            out.push(
                words
                    .into_iter()
                    .take(f.data.len())
                    .map(f32::from_bits)
                    .collect(),
            );
        }
        drop(pool);
        Some(out)
    }
}

fn bytes_of(values: usize) -> u64 {
    (values.max(4) * 4) as u64
}

/// `f32`s as the bytes the card reads (little-endian on every GPU wgpu
/// targets).
fn f32_bytes(data: &[f32]) -> Vec<u8> {
    data.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// The shader's `Params` block for one field; `open`: the sides clean
/// air comes in through, as bits (`Ambient::bits`).
fn params_bytes(d: &Dims, f: &GpuField, dt: f32, open: u32) -> Vec<u8> {
    let mut words: Vec<u32> = Vec::with_capacity(16);
    words.extend(d.n.map(|v| v as u32));
    words.push(open);
    words.extend(f.size.map(|v| v as u32));
    words.push(0);
    words.extend(f.offset.map(f32::to_bits));
    words.push(dt.to_bits());
    words.push((1.0 / d.dx).to_bits());
    words.push((f.data.len() as f32).to_bits());
    words.extend([0, 0]);
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

/// The pool's buffers for this step: each kept one reused when it is big
/// enough and of the same use, otherwise replaced by one of the next power
/// of two.
fn buffers(
    device: &wgpu::Device,
    pool: &mut Vec<wgpu::Buffer>,
    sizes: &[(u64, wgpu::BufferUsages)],
) -> Vec<wgpu::Buffer> {
    for (k, &(size, usage)) in sizes.iter().enumerate() {
        let fits = pool
            .get(k)
            .is_some_and(|b| b.size() >= size && b.usage() == usage);
        if fits {
            continue;
        }
        let b = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("smoke"),
            size: size.max(16).next_power_of_two(),
            usage,
            mapped_at_creation: false,
        });
        if k < pool.len() {
            pool[k] = b;
        } else {
            pool.push(b);
        }
    }
    pool[..sizes.len()].to_vec()
}
