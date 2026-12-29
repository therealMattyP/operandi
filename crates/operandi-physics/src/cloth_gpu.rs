//! VBD cloth on the graphics card, behind the crate's `gpu` feature and
//! the solver's Compute setting, on the device the particles use
//! (`particle_gpu.rs`).
//!
//! A cloth's whole frame runs on the card: its points go up once, every
//! substep runs there (`cloth_gpu.wgsl`, the steps of `step_cloth` in
//! `cloth_world.rs`), and the points come back once. The CPU only poses
//! the bodies and the pins for each substep. VBD goes one colour of a
//! graph colouring at a time and self-collision is Jacobi with
//! fixed-point sums, so the result is the same every time on the same
//! machine and driver but not the CPU's to the bit; the cache records
//! which made it.
//!
//! What steps on the CPU instead is decided in `cloth_world_gpu.rs`.

use std::sync::{Arc, OnceLock};

use crate::particle_gpu::{Gpu, bind, gpu};

/// Threads per workgroup; matches `@workgroup_size` in the shader.
const WORKGROUP: u32 = 64;
/// The most workgroups one dispatch may have along x.
const MAX_GROUPS: u32 = 65_535;
/// Buckets a block of the grid's prefix sum takes (`BLOCK` in the shader).
const BLOCK: u32 = 256;
/// Regions of `n` vec4s in the state buffer (`X` ... `STILL`).
const REGIONS: u64 = 9;
/// Words of the sums per point.
const ACC_WORDS: u64 = 8;
/// Bytes of the shader's `Params`.
const PARAMS_BYTES: u64 = 160;
/// Words a collider takes on the card.
pub(crate) const COLLIDER_WORDS: usize = 20;
/// Bit of the flags that says an element covered too many cells or the
/// grid ran out of room: the frame goes back to the CPU.
const FLAG_OVERFLOW: u32 = 1;

/// The compiled kernels.
pub(crate) struct ClothGpu {
    gpu: Arc<Gpu>,
    layout: wgpu::BindGroupLayout,
    kernels: Kernels,
    /// One frame at a time on the card.
    turn: std::sync::Mutex<()>,
}

struct Kernels {
    aero: wgpu::ComputePipeline,
    solved: wgpu::ComputePipeline,
    integrate: wgpu::ComputePipeline,
    pins: wgpu::ComputePipeline,
    planes: wgpu::ComputePipeline,
    vbd: wgpu::ComputePipeline,
    bodies: wgpu::ComputePipeline,
    spans: wgpu::ComputePipeline,
    velocity: wgpu::ComputePipeline,
    scan_blocks: wgpu::ComputePipeline,
    scan_top: wgpu::ComputePipeline,
    scan_down: wgpu::ComputePipeline,
    bin_points: wgpu::ComputePipeline,
    file_points: wgpu::ComputePipeline,
    point_pairs: wgpu::ComputePipeline,
    apply_points: wgpu::ComputePipeline,
    surfaces_begin: wgpu::ComputePipeline,
    bin_paths: wgpu::ComputePipeline,
    file_paths: wgpu::ComputePipeline,
    triangle_pairs: wgpu::ComputePipeline,
    bin_edges: wgpu::ComputePipeline,
    file_edges: wgpu::ComputePipeline,
    edge_pairs: wgpu::ComputePipeline,
    apply_surfaces: wgpu::ComputePipeline,
    surfaces_end: wgpu::ComputePipeline,
}

static CLOTH_GPU: OnceLock<Option<Arc<ClothGpu>>> = OnceLock::new();

/// The cloth kernels on the graphics card, or `None` without one.
pub(crate) fn cloth_gpu() -> Option<Arc<ClothGpu>> {
    CLOTH_GPU
        .get_or_init(|| gpu().map(|g| Arc::new(ClothGpu::new(g))))
        .clone()
}

/// What stays the same through a frame (`Params` in the shader).
#[derive(Clone, Debug, Default)]
pub(crate) struct ClothParams {
    pub passes: u32,
    pub bodies: bool,
    pub self_collide: bool,
    pub air: bool,
    /// Jacobi rounds of the surface passes a substep.
    pub iterations: u32,
    pub h: f32,
    pub keep: f32,
    pub thickness: f32,
    pub gap: f32,
    /// Gravity's velocity change a substep.
    pub gravity: [f32; 3],
    pub friction: f32,
    pub drag_normal: f32,
    pub drag_tangent: f32,
    /// The surface passes' grid cell, metres.
    pub surf_cell: f32,
}

/// The lists `data` holds, each as words.
#[derive(Default)]
pub(crate) struct ClothLists {
    /// Per point where its springs start, and one past the last.
    pub spring_start: Vec<u32>,
    /// Per spring: the other point, rest length, stiffness, 1 for an edge.
    pub springs: Vec<[u32; 4]>,
    /// Per point how far a Newton step may take it.
    pub reach: Vec<f32>,
    /// Per point its rest place and piece.
    pub rest: Vec<([f32; 3], u32)>,
    /// The points colour by colour, and each colour's start and count.
    pub order: Vec<u32>,
    pub colors: Vec<(u32, u32)>,
    /// Per point the triangles around it (for the air).
    pub tri_start: Vec<u32>,
    pub tri_list: Vec<u32>,
    pub tris: Vec<[u32; 3]>,
    pub edges: Vec<[u32; 2]>,
    /// `substeps × colliders` colliders, `COLLIDER_WORDS` words each.
    pub colliders: Vec<u32>,
    pub colliders_per_substep: u32,
    /// Pinned points and their place in the pin frame.
    pub pins: Vec<(u32, [f32; 3])>,
    /// The pin frame per substep: translation and rotation (x, y, z, w).
    pub poses: Vec<([f32; 3], [f32; 4])>,
    /// The forces reaching the cloth, `FORCE_WORDS` words each.
    pub forces: Vec<u32>,
    /// Simulated seconds at each substep's end (the noise's time, as the
    /// CPU takes it).
    pub times: Vec<f32>,
    /// The mesh shapes' words (`cloth_gpu_shapes.rs`).
    pub shapes: Vec<u32>,
}

/// One cloth's frame.
pub(crate) struct ClothJob<'a> {
    pub params: ClothParams,
    pub substeps: u32,
    pub lists: &'a ClothLists,
    /// Per point position and inverse mass, velocity and mass.
    pub x: &'a [[f32; 4]],
    pub v: &'a [[f32; 4]],
}

/// The points after the frame: positions and velocities.
pub(crate) type ClothOut = (Vec<[f32; 3]>, Vec<[f32; 3]>);

/// Where each list starts in `data`, in words.
struct Offsets([u32; 15]);

fn pack(l: &ClothLists) -> Option<(Vec<u32>, Offsets)> {
    let mut data: Vec<u32> = Vec::new();
    let mut at = [0u32; 15];
    let mut mark = |data: &Vec<u32>, k: usize| -> Option<()> {
        at[k] = u32::try_from(data.len()).ok()?;
        Some(())
    };
    let f = f32::to_bits;
    mark(&data, 0)?;
    data.extend(&l.spring_start);
    mark(&data, 1)?;
    data.extend(l.springs.iter().flatten());
    mark(&data, 2)?;
    data.extend(l.reach.iter().map(|r| f(*r)));
    mark(&data, 3)?;
    for (p, piece) in &l.rest {
        data.extend([f(p[0]), f(p[1]), f(p[2]), *piece]);
    }
    mark(&data, 4)?;
    data.extend(&l.order);
    mark(&data, 5)?;
    data.extend(&l.tri_start);
    mark(&data, 6)?;
    data.extend(&l.tri_list);
    mark(&data, 7)?;
    for t in &l.tris {
        data.extend([t[0], t[1], t[2], 0]);
    }
    mark(&data, 8)?;
    for e in &l.edges {
        data.extend([e[0], e[1], 0, 0]);
    }
    mark(&data, 9)?;
    data.extend(&l.colliders);
    mark(&data, 10)?;
    for (i, p) in &l.pins {
        data.extend([*i, f(p[0]), f(p[1]), f(p[2])]);
    }
    mark(&data, 11)?;
    for (t, q) in &l.poses {
        data.extend([
            f(t[0]),
            f(t[1]),
            f(t[2]),
            0,
            f(q[0]),
            f(q[1]),
            f(q[2]),
            f(q[3]),
        ]);
    }
    mark(&data, 12)?;
    data.extend(&l.forces);
    mark(&data, 13)?;
    data.extend(l.times.iter().map(|t| f(*t)));
    mark(&data, 14)?;
    data.extend(&l.shapes);
    // A binding can't be empty.
    data.push(0);
    Some((data, Offsets(at)))
}

/// The grid's buckets and room for entries for `n` points and `edges`
/// edges: the shader's `table` and `capacity`.
fn grid_size(n: u32, edges: u32) -> Option<(u32, u32)> {
    let most = n.max(edges).max(1);
    let table = most.checked_mul(2)?.next_power_of_two().max(BLOCK);
    // A point's or an edge's padded box covers eight cells at most in a
    // cloth that moves less than a cell a substep; more runs out of room
    // and the frame goes back to the CPU.
    let capacity = most.checked_mul(8)?.checked_add(1024)?;
    Some((table, capacity))
}

/// Words of the grid buffer (`entries_at` plus the entries).
fn grid_words(table: u32, capacity: u32) -> u64 {
    3 * u64::from(table) + u64::from(table / BLOCK) + 1 + 4 + 4 * u64::from(capacity)
}

/// The word of the grid's flag.
fn flag_word(table: u32) -> u64 {
    3 * u64::from(table) + u64::from(table / BLOCK) + 1
}

impl ClothGpu {
    fn new(gpu: Arc<Gpu>) -> ClothGpu {
        let device = gpu.device();
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cloth"),
            source: wgpu::ShaderSource::Wgsl(include_str!("cloth_gpu.wgsl").into()),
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
        let uniform = |dynamic, size| wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: dynamic,
            min_binding_size: wgpu::BufferSize::new(size),
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cloth"),
            entries: &[
                entry(0, uniform(false, PARAMS_BYTES)),
                entry(1, uniform(true, 16)),
                entry(2, storage(true)),
                entry(3, storage(false)),
                entry(4, storage(false)),
                entry(5, storage(false)),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cloth"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let k = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("cloth"),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let kernels = Kernels {
            aero: k("aero"),
            solved: k("solved"),
            integrate: k("integrate"),
            pins: k("pins"),
            planes: k("planes"),
            vbd: k("vbd"),
            bodies: k("bodies"),
            spans: k("spans"),
            velocity: k("velocity"),
            scan_blocks: k("scan_blocks"),
            scan_top: k("scan_top"),
            scan_down: k("scan_down"),
            bin_points: k("bin_points"),
            file_points: k("file_points"),
            point_pairs: k("point_pairs"),
            apply_points: k("apply_points"),
            surfaces_begin: k("surfaces_begin"),
            bin_paths: k("bin_paths"),
            file_paths: k("file_paths"),
            triangle_pairs: k("triangle_pairs"),
            bin_edges: k("bin_edges"),
            file_edges: k("file_edges"),
            edge_pairs: k("edge_pairs"),
            apply_surfaces: k("apply_surfaces"),
            surfaces_end: k("surfaces_end"),
        };
        ClothGpu {
            gpu,
            layout,
            kernels,
            turn: std::sync::Mutex::new(()),
        }
    }

    pub fn path(&self) -> crate::solver::ComputePath {
        self.gpu.path()
    }

    /// Runs one cloth's frame. `None` when the card can't (the cloth
    /// doesn't fit its limits, a point flew further in a substep than the
    /// grid allows, or the device is gone); the caller then steps on the
    /// CPU.
    pub fn step_frame(&self, job: &ClothJob) -> Option<ClothOut> {
        let device = self.gpu.device();
        let queue = self.gpu.queue();
        let l = job.lists;
        let n = u32::try_from(job.x.len()).ok()?;
        let tris = u32::try_from(l.tris.len()).ok()?;
        let edges = u32::try_from(l.edges.len()).ok()?;
        if n == 0 || job.v.len() != job.x.len() {
            return None;
        }
        let (table, capacity) = grid_size(n, edges)?;
        let (data, offsets) = pack(l)?;
        let state_bytes = REGIONS * u64::from(n) * 16;
        let acc_bytes = ACC_WORDS * u64::from(n) * 4;
        let grid_bytes = grid_words(table, capacity) * 4;
        let data_bytes = data.len() as u64 * 4;
        let limit = u64::from(device.limits().max_storage_buffer_binding_size);
        if [state_bytes, acc_bytes, grid_bytes, data_bytes]
            .iter()
            .any(|&b| b > limit)
        {
            return None;
        }
        let align = u64::from(device.limits().min_uniform_buffer_offset_alignment).max(16);
        let slots = u64::from(job.substeps) + l.colors.len() as u64;
        let _turn = self.turn.lock().ok()?;
        use wgpu::BufferUsages as U;
        let buffer = |size: u64, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("cloth"),
                size: size.max(16),
                usage,
                mapped_at_creation: false,
            })
        };
        let params = buffer(PARAMS_BYTES, U::UNIFORM | U::COPY_DST);
        let dispatch = buffer(slots * align, U::UNIFORM | U::COPY_DST);
        let data_buf = buffer(data_bytes, U::STORAGE | U::COPY_DST);
        let state = buffer(state_bytes, U::STORAGE | U::COPY_DST | U::COPY_SRC);
        let acc = buffer(acc_bytes, U::STORAGE | U::COPY_DST);
        let grid = buffer(grid_bytes, U::STORAGE | U::COPY_DST | U::COPY_SRC);
        let back_bytes = 2 * u64::from(n) * 16 + 16;
        let back = buffer(back_bytes, U::MAP_READ | U::COPY_DST);
        let colors = u32::try_from(l.colors.len()).ok()?;
        let numbers = Numbers {
            n,
            tris,
            edges,
            pins: u32::try_from(l.pins.len()).ok()?,
            colliders: l.colliders_per_substep,
            table,
            capacity,
            colors,
            forces: u32::try_from(l.forces.len() / crate::forces::FORCE_WORDS).ok()?,
        };
        queue.write_buffer(&params, 0, &params_bytes(&job.params, &numbers, &offsets));
        queue.write_buffer(&dispatch, 0, &dispatch_bytes(job.substeps, l, align));
        queue.write_buffer(&data_buf, 0, &u32_bytes(&data));
        let mut start = Vec::with_capacity(state_bytes as usize);
        for p in job.x.iter().chain(job.v) {
            start.extend(p.iter().flat_map(|v| v.to_le_bytes()));
        }
        queue.write_buffer(&state, 0, &start);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cloth"),
            layout: &self.layout,
            entries: &[
                bind(0, &params),
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &dispatch,
                        offset: 0,
                        size: wgpu::BufferSize::new(16),
                    }),
                },
                bind(2, &data_buf),
                bind(3, &state),
                bind(4, &acc),
                bind(5, &grid),
            ],
        });
        let run = Run {
            k: &self.kernels,
            group: &group,
            grid: &grid,
            table,
            align,
            substeps: job.substeps,
            numbers: &numbers,
            params: &job.params,
            colors: &l.colors,
        };
        for k in 0..job.substeps {
            let mut encoder = device.create_command_encoder(&Default::default());
            run.substep(&mut encoder, k)?;
            if k + 1 == job.substeps {
                let points = 2 * u64::from(n) * 16;
                encoder.copy_buffer_to_buffer(&state, 0, &back, 0, points);
                encoder.copy_buffer_to_buffer(&grid, flag_word(table) * 4, &back, points, 16);
            }
            queue.submit([encoder.finish()]);
        }
        let words = self.gpu.read_back(&back, back_bytes)?;
        let n = n as usize;
        if words[8 * n] & FLAG_OVERFLOW != 0 {
            return None;
        }
        let f = |w: &[u32]| [w[0], w[1], w[2]].map(f32::from_bits);
        let positions = (0..n).map(|i| f(&words[4 * i..])).collect();
        let velocities = (0..n).map(|i| f(&words[4 * (n + i)..])).collect();
        Some((positions, velocities))
    }
}

/// The counts the shader's `Params` starts with.
struct Numbers {
    n: u32,
    tris: u32,
    edges: u32,
    pins: u32,
    colliders: u32,
    table: u32,
    capacity: u32,
    colors: u32,
    forces: u32,
}

/// What a substep's dispatches need.
struct Run<'a> {
    k: &'a Kernels,
    group: &'a wgpu::BindGroup,
    grid: &'a wgpu::Buffer,
    table: u32,
    align: u64,
    substeps: u32,
    numbers: &'a Numbers,
    params: &'a ClothParams,
    colors: &'a [(u32, u32)],
}

impl Run<'_> {
    /// Dispatches `pipeline` for `count` threads with dispatch slot `slot`.
    fn go(
        &self,
        pass: &mut wgpu::ComputePass,
        pipeline: &wgpu::ComputePipeline,
        count: u32,
        slot: u64,
    ) -> Option<()> {
        if count == 0 {
            return Some(());
        }
        let (x, y) = groups(count)?;
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, self.group, &[u32::try_from(slot * self.align).ok()?]);
        pass.dispatch_workgroups(x, y, 1);
        Some(())
    }

    /// Fills the grid's buckets from `bin` (counting) and `file`
    /// (filing) over `count` elements.
    fn grid(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        (bin, file): (&wgpu::ComputePipeline, &wgpu::ComputePipeline),
        count: u32,
        slot: u64,
    ) -> Option<()> {
        encoder.clear_buffer(self.grid, 0, Some(u64::from(self.table) * 4));
        let mut pass = encoder.begin_compute_pass(&Default::default());
        let blocks = self.table / BLOCK + 1;
        self.go(&mut pass, bin, count, slot)?;
        self.go(&mut pass, &self.k.scan_blocks, blocks, slot)?;
        self.go(&mut pass, &self.k.scan_top, 1, slot)?;
        self.go(&mut pass, &self.k.scan_down, blocks, slot)?;
        self.go(&mut pass, file, count, slot)?;
        Some(())
    }

    fn substep(&self, encoder: &mut wgpu::CommandEncoder, k: u32) -> Option<()> {
        let (n, p) = (self.numbers.n, self.params);
        let slot = u64::from(k);
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            self.go(&mut pass, &self.k.aero, n, slot)?;
            self.go(&mut pass, &self.k.integrate, n, slot)?;
            self.go(&mut pass, &self.k.pins, self.numbers.pins, slot)?;
            self.go(&mut pass, &self.k.planes, n, slot)?;
            for sweep in 0..p.passes {
                // Every other sweep goes through the colours backwards, as
                // the CPU goes through the points.
                for c in 0..self.colors.len() {
                    let c = if sweep % 2 == 0 {
                        c
                    } else {
                        self.colors.len() - 1 - c
                    };
                    let color_slot = u64::from(self.substeps) + c as u64;
                    self.go(&mut pass, &self.k.vbd, self.colors[c].1, color_slot)?;
                }
            }
            if p.bodies {
                self.go(&mut pass, &self.k.solved, n, slot)?;
            }
        }
        if p.self_collide {
            let k = self.k;
            self.grid(encoder, (&k.bin_points, &k.file_points), n, slot)?;
            {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                self.go(&mut pass, &k.point_pairs, n, slot)?;
                self.go(&mut pass, &k.apply_points, n, slot)?;
                self.go(&mut pass, &k.surfaces_begin, n, slot)?;
            }
            for _ in 0..p.iterations.max(1) {
                self.grid(encoder, (&k.bin_paths, &k.file_paths), n, slot)?;
                {
                    let mut pass = encoder.begin_compute_pass(&Default::default());
                    self.go(&mut pass, &k.triangle_pairs, self.numbers.tris, slot)?;
                    self.go(&mut pass, &k.apply_surfaces, n, slot)?;
                }
                let edges = self.numbers.edges;
                self.grid(encoder, (&k.bin_edges, &k.file_edges), edges, slot)?;
                let mut pass = encoder.begin_compute_pass(&Default::default());
                self.go(&mut pass, &k.edge_pairs, edges, slot)?;
                self.go(&mut pass, &k.apply_surfaces, n, slot)?;
            }
            let mut pass = encoder.begin_compute_pass(&Default::default());
            self.go(&mut pass, &k.surfaces_end, n, slot)?;
        }
        let mut pass = encoder.begin_compute_pass(&Default::default());
        if p.bodies {
            self.go(&mut pass, &self.k.bodies, n, slot)?;
            // Jacobi again: averaged, a triangle's push out of a body
            // spreads more slowly than the CPU's one sweep.
            for _ in 0..p.iterations.max(1) {
                self.go(&mut pass, &self.k.spans, self.numbers.tris, slot)?;
                self.go(&mut pass, &self.k.apply_surfaces, n, slot)?;
            }
        }
        self.go(&mut pass, &self.k.velocity, n, slot)?;
        Some(())
    }
}

/// Workgroups along x and y for `count` threads (`index` in the shader
/// spreads them over y past `MAX_GROUPS`).
fn groups(count: u32) -> Option<(u32, u32)> {
    let groups = count.div_ceil(WORKGROUP);
    let y = groups.div_ceil(MAX_GROUPS);
    (y <= MAX_GROUPS).then_some((groups.min(MAX_GROUPS), y))
}

fn u32_bytes(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// `Params` as the shader lays it out.
fn params_bytes(p: &ClothParams, c: &Numbers, o: &Offsets) -> Vec<u8> {
    let f = f32::to_bits;
    let flags = u32::from(p.bodies) | u32::from(p.self_collide) << 1 | u32::from(p.air) << 2;
    let mut words = vec![
        c.n,
        c.tris,
        c.edges,
        c.pins,
        c.colliders,
        p.passes,
        flags,
        c.table,
        c.capacity,
        c.colors,
        p.iterations,
        0,
        f(p.h),
        f(p.keep),
        f(p.thickness),
        f(p.gap),
        f(p.gravity[0]),
        f(p.gravity[1]),
        f(p.gravity[2]),
        0,
        f(p.friction),
        f(p.drag_normal),
        f(p.drag_tangent),
        f(p.surf_cell),
    ];
    words.extend(o.0);
    words.push(c.forces);
    u32_bytes(&words)
}

/// The dispatch slots, each `align` bytes: one per substep (its index),
/// then one per colour (its start and count in `order`).
fn dispatch_bytes(substeps: u32, l: &ClothLists, align: u64) -> Vec<u8> {
    let slot = |words: [u32; 4]| {
        let mut b = u32_bytes(&words);
        b.resize(align as usize, 0);
        b
    };
    let mut out = Vec::new();
    for k in 0..substeps {
        out.extend(slot([k, 0, 0, 0]));
    }
    for &(first, count) in &l.colors {
        out.extend(slot([0, first, count, 0]));
    }
    out
}

/// The points coloured so that no two of a colour share a spring, first
/// fit in point order; the points colour by colour, in point order within
/// each, and each colour's start and count.
pub(crate) fn colour(
    n: usize,
    partners: impl Fn(usize) -> Vec<u32>,
) -> (Vec<u32>, Vec<(u32, u32)>) {
    let mut colour = vec![u32::MAX; n];
    let mut taken: Vec<u32> = Vec::new();
    for i in 0..n {
        taken.clear();
        taken.extend(
            partners(i)
                .iter()
                .map(|&j| colour[j as usize])
                .filter(|&c| c != u32::MAX),
        );
        taken.sort_unstable();
        taken.dedup();
        let mut c = 0;
        for &t in &taken {
            if t == c {
                c += 1;
            } else if t > c {
                break;
            }
        }
        colour[i] = c;
    }
    let count = colour.iter().copied().max().map_or(0, |c| c + 1);
    let mut order = Vec::with_capacity(n);
    let mut colors = Vec::with_capacity(count as usize);
    for c in 0..count {
        let first = order.len() as u32;
        order.extend((0..n as u32).filter(|&i| colour[i as usize] == c));
        colors.push((first, order.len() as u32 - first));
    }
    (order, colors)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_two_points_of_a_colour_share_a_spring() {
        // A 4 × 4 grid with its diagonals.
        let n = 16;
        let mut pairs = Vec::new();
        for j in 0..4u32 {
            for i in 0..4u32 {
                let a = j * 4 + i;
                if i < 3 {
                    pairs.push((a, a + 1));
                }
                if j < 3 {
                    pairs.push((a, a + 4));
                }
                if i < 3 && j < 3 {
                    pairs.push((a, a + 5));
                }
            }
        }
        let partners = |i: usize| {
            (pairs.iter())
                .filter_map(|&(a, b)| {
                    if a as usize == i {
                        Some(b)
                    } else if b as usize == i {
                        Some(a)
                    } else {
                        None
                    }
                })
                .collect::<Vec<u32>>()
        };
        let (order, colors) = colour(n, partners);
        assert_eq!(order.len(), n);
        let mut of = vec![0; n];
        for (c, &(first, count)) in colors.iter().enumerate() {
            for &i in &order[first as usize..(first + count) as usize] {
                of[i as usize] = c;
            }
        }
        for &(a, b) in &pairs {
            assert_ne!(of[a as usize], of[b as usize], "{a} and {b}");
        }
    }
}
