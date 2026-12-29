//! The FLIP liquid on the graphics card (stage 10), behind the crate's
//! `gpu` feature and the solver's Compute setting, on the device the
//! particles use (`particle_gpu.rs`).
//!
//! Three parts of a step run on the card, the ones that cost the most:
//!
//! * particle to grid (`flip_grid.rs`, `flip_apic.rs`): the particles go
//!   up sorted by voxel, and each face gathers from the particles in the
//!   voxels around it in a fixed order, so the sum is the same every time
//!   on the same machine and driver;
//! * the pressure solve (`flip_gpu_pressure.rs`), with the smoke's
//!   multigrid kernels;
//! * grid to particle and the particles' midpoint hops
//!   (`FlipWorld::move_particles`): each particle's new velocity (FLIP or
//!   APIC), its gradient, where its hops end and the box they stayed in.
//!
//! The liquid's level set near its surface (`flip_level.rs`) runs there
//! too. The rest of the step (bodies, walls, viscosity, reseeding,
//! the narrow band) stays on the CPU. A particle whose hops came near a
//! body is moved again on the CPU, exactly as there; the others only meet
//! the walls there. Each part falls back to the CPU when the card can't.
//! The result is within rounding of the CPU path; the cache records which
//! made it.

use std::sync::{Arc, Mutex, OnceLock};

use crate::flip::FlipFrame;
use crate::flip_grid::{Faces, Transfer, cell_of};
use crate::particle_gpu::{Gpu, bind, gpu};
use crate::smoke_advect::Dims;
use crate::smoke_gpu::SmokeGpu;

/// The level set's per-voxel flags; match `LEVEL_*` in the shader.
pub(crate) const LEVEL_BAND: u32 = 1;
pub(crate) const LEVEL_LIQUID: u32 = 2;
pub(crate) const LEVEL_FILLED: u32 = 4;
/// Threads per workgroup; matches `WORKGROUP` in the shader.
const WORKGROUP: u32 = 64;
/// Workgroups along x per row; matches `ROW_GROUPS`.
const ROW_GROUPS: u32 = 65_535;
/// Floats per particle going up and coming back; match the shader.
const IN_WORDS: usize = 15;
const OUT_WORDS: usize = 21;
/// Bytes of the shader's `Params`.
const PARAMS_BYTES: usize = 80;

/// The compiled kernels.
pub(crate) struct FlipGpu {
    gpu: Arc<Gpu>,
    smoke: Option<Arc<SmokeGpu>>,
    layout: wgpu::BindGroupLayout,
    to_grid: wgpu::ComputePipeline,
    to_particles: wgpu::ComputePipeline,
    level: wgpu::ComputePipeline,
    /// The buffers kept between calls (parameters, particles, voxels'
    /// particles, three face arrays, moved particles, two read-backs);
    /// locked for a whole call, so one transfer at a time uses the card.
    pool: Mutex<Vec<wgpu::Buffer>>,
}

static FLIP_GPU: OnceLock<Option<Arc<FlipGpu>>> = OnceLock::new();

/// The liquid's kernels on the graphics card, or `None` without one.
pub(crate) fn flip_gpu() -> Option<Arc<FlipGpu>> {
    FLIP_GPU
        .get_or_init(|| gpu().and_then(|g| FlipGpu::new(g).map(Arc::new)))
        .clone()
}

/// How a step moves its particles.
#[derive(Clone, Copy)]
pub(crate) struct Advance {
    pub ratio: f32,
    pub apic: bool,
    pub h: f32,
    pub cfl: f32,
}

/// One particle as the card moved it, before bodies and walls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Moved {
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub affine: [f32; 9],
    /// The box its hops stayed in.
    pub lo: [f32; 3],
    pub hi: [f32; 3],
}

impl FlipGpu {
    fn new(gpu: Arc<Gpu>) -> Option<FlipGpu> {
        let device = gpu.device();
        // A kernel a driver refuses means the CPU computes; it mustn't
        // panic.
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let made = Self::make(&gpu);
        let refused = pollster::block_on(device.pop_error_scope()).is_some();
        if refused { None } else { Some(made) }
    }

    fn make(gpu: &Arc<Gpu>) -> FlipGpu {
        let device = gpu.device();
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flip"),
            source: wgpu::ShaderSource::Wgsl(include_str!("flip_gpu.wgsl").into()),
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
            label: Some("flip"),
            entries: &[
                entry(0, uniform),
                entry(1, storage(true)),
                entry(2, storage(true)),
                entry(3, storage(false)),
                entry(4, storage(false)),
                entry(5, storage(true)),
                entry(6, storage(false)),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flip"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        FlipGpu {
            to_grid: pipeline("to_grid"),
            to_particles: pipeline("to_particles"),
            level: pipeline("level"),
            layout,
            smoke: crate::smoke_gpu::smoke_gpu(),
            gpu: gpu.clone(),
            pool: Mutex::new(Vec::new()),
        }
    }

    pub fn path(&self) -> crate::solver::ComputePath {
        self.gpu.path()
    }

    /// The kernels that solve the pressure (the smoke's).
    pub fn pressure(&self) -> Option<&SmokeGpu> {
        self.smoke.as_deref()
    }

    /// Particle to grid on the card: each face's weighted mean velocity,
    /// with each particle's gradient when `apic`. `None` when the card
    /// can't (the CPU then spreads).
    #[cfg(test)]
    pub fn to_grid(&self, d: &Dims, particles: &FlipFrame, apic: bool) -> Option<Transfer> {
        self.begin(d, particles, apic).map(|(_, transfer)| transfer)
    }

    /// Grid to particle and the particles' hops on the card, through the
    /// projected velocity `vel` and the one before, `old`.
    #[cfg(test)]
    pub fn advance(
        &self,
        d: &Dims,
        (vel, old): (&Faces, &Faces),
        particles: &FlipFrame,
        advance: Advance,
    ) -> Option<Vec<Moved>> {
        let (step, _) = self.begin(d, particles, advance.apic)?;
        step.advance(vel, Some(old), advance)
    }

    /// Starts a step on the card: the particles go up once, sorted by
    /// voxel, and spread onto the grid (particle to grid, FLIP or APIC),
    /// which comes back. The particles, their voxels and that first grid
    /// velocity stay on the card for the step's level set and its
    /// particle moves ([`CardStep`]). `None` when the card can't (the CPU
    /// then does it all).
    pub fn begin<'a>(
        &'a self,
        d: &Dims,
        particles: &FlipFrame,
        apic: bool,
    ) -> Option<(CardStep<'a>, Transfer)> {
        let count = particles.len();
        let faces: [usize; 3] = [0, 1, 2].map(|a| d.face_size(a).iter().product());
        let total: usize = faces.iter().sum();
        let cells = by_voxel(d, &particles.positions)?;
        let words = Words {
            cells: cells.len(),
            faces: total.max(d.cells()),
            moved: OUT_WORDS * count,
        };
        let mut pool = self.pool.lock().ok()?;
        let up = upload(particles, apic);
        let card = self.buffers(&mut pool, count, &up, words)?;
        let step = CardStep {
            gpu: self,
            _pool: pool,
            card,
            d: *d,
            count,
            faces,
            apic,
        };
        let queue = self.gpu.queue();
        queue.write_buffer(&step.card.cells, 0, &words_bytes(&cells));
        step.set_params(&faces, step.advance_none(), (0, 0.0));
        let mut encoder = (self.gpu.device()).create_command_encoder(&Default::default());
        let c = &step.card;
        self.run(&mut encoder, &c.group, &self.to_grid, total);
        // The first velocity, kept for FLIP's change in the moves.
        copy(&mut encoder, &c.vel, &c.old, total);
        copy(&mut encoder, &c.vel, &c.back[0], total);
        copy(&mut encoder, &c.known, &c.back[1], total);
        queue.submit([encoder.finish()]);
        let vel = self.gpu.read_back(&c.back[0], bytes_of(total))?;
        let known = self.gpu.read_back(&c.back[1], bytes_of(total))?;
        let mut vel = vel.into_iter().map(f32::from_bits);
        let mut known = known.into_iter().map(|k| k != 0);
        let vel: Faces = [0, 1, 2].map(|a| vel.by_ref().take(faces[a]).collect());
        let known = [0, 1, 2].map(|a| known.by_ref().take(faces[a]).collect());
        Some((step, Transfer { vel, known }))
    }

    /// The buffers of one call from `pool`, with the particles and
    /// particles up.
    fn buffers(
        &self,
        pool: &mut Vec<wgpu::Buffer>,
        count: usize,
        up: &[u8],
        words: Words,
    ) -> Option<OnCard> {
        let device = self.gpu.device();
        let queue = self.gpu.queue();
        let threads = count.max(words.faces);
        if groups(threads).1 > ROW_GROUPS {
            return None;
        }
        use wgpu::BufferUsages as U;
        let storage = U::STORAGE | U::COPY_DST | U::COPY_SRC;
        let read = U::MAP_READ | U::COPY_DST;
        let back = bytes_of(words.faces.max(words.moved));
        let sizes = [
            (PARAMS_BYTES as u64, U::UNIFORM | U::COPY_DST),
            (up.len() as u64, storage),
            (bytes_of(words.cells), storage),
            (bytes_of(words.faces), storage),
            (bytes_of(words.faces), storage),
            (bytes_of(words.faces), storage),
            (bytes_of(words.moved), storage),
            (back, read),
            (back, read),
        ];
        let b = take(device, pool, &sizes);
        queue.write_buffer(&b[1], 0, up);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("flip"),
            layout: &self.layout,
            entries: &(0..7).map(|k| bind(k as u32, &b[k])).collect::<Vec<_>>(),
        });
        Some(OnCard {
            params: b[0].clone(),
            cells: b[2].clone(),
            vel: b[3].clone(),
            known: b[4].clone(),
            old: b[5].clone(),
            moved: b[6].clone(),
            back: [b[7].clone(), b[8].clone()],
            group: Some(group),
        })
    }

    fn run(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        group: &Option<wgpu::BindGroup>,
        pipeline: &wgpu::ComputePipeline,
        threads: usize,
    ) {
        let (x, y) = groups(threads);
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group.as_ref(), &[]);
        pass.dispatch_workgroups(x, y, 1);
    }
}

/// A step's particles, their voxels and first grid velocity on the card,
/// between [`FlipGpu::begin`] and the step's moves. It holds the card's
/// buffers: one step at a time.
pub(crate) struct CardStep<'a> {
    gpu: &'a FlipGpu,
    _pool: std::sync::MutexGuard<'a, Vec<wgpu::Buffer>>,
    card: OnCard,
    d: Dims,
    count: usize,
    faces: [usize; 3],
    apic: bool,
}

impl CardStep<'_> {
    /// How many particles are on the card.
    pub fn len(&self) -> usize {
        self.count
    }

    fn advance_none(&self) -> Advance {
        Advance {
            ratio: 0.0,
            apic: self.apic,
            h: 0.0,
            cfl: 0.0,
        }
    }

    fn set_params(&self, faces: &[usize; 3], advance: Advance, level: (u32, f32)) {
        let params = Params {
            d: &self.d,
            count: self.count,
            faces,
            advance,
            level,
        };
        (self.gpu.gpu.queue()).write_buffer(&self.card.params, 0, &params.bytes());
    }

    /// The averaged-position surface at the voxel centres from the step's
    /// particles, as `flip_level::raw_phi`: per voxel `flags` says
    /// whether it is in the band ([`LEVEL_BAND`]), liquid
    /// ([`LEVEL_LIQUID`]) and filled under a narrow band
    /// ([`LEVEL_FILLED`]). `None` when the card can't.
    pub fn raw_phi(&self, flags: &[u32], closed: [bool; 6], radius: f32) -> Option<Vec<f32>> {
        let voxels = self.d.cells();
        let bits = (0..6).fold(0u32, |b, w| b | (u32::from(closed[w]) << w));
        self.set_params(&[voxels, 0, 0], self.advance_none(), (bits, radius));
        let gpu = &self.gpu.gpu;
        let c = &self.card;
        gpu.queue().write_buffer(&c.known, 0, &words_bytes(flags));
        let mut encoder = gpu.device().create_command_encoder(&Default::default());
        self.gpu
            .run(&mut encoder, &c.group, &self.gpu.level, voxels);
        copy(&mut encoder, &c.vel, &c.back[0], voxels);
        gpu.queue().submit([encoder.finish()]);
        let phi = gpu.read_back(&c.back[0], bytes_of(voxels))?;
        Some(phi.into_iter().take(voxels).map(f32::from_bits).collect())
    }

    /// Grid to particle and the particles' hops, through the projected
    /// velocity `vel`; FLIP's change is against the step's first grid
    /// velocity, or `old` when the CPU changed it (the narrow band's deep
    /// liquid). `None` when the card can't (the CPU then moves them).
    pub fn advance(
        &self,
        vel: &Faces,
        old: Option<&Faces>,
        advance: Advance,
    ) -> Option<Vec<Moved>> {
        let count = self.count;
        self.set_params(&self.faces, advance, (0, 0.0));
        let gpu = &self.gpu.gpu;
        let c = &self.card;
        gpu.queue().write_buffer(&c.vel, 0, &faces_bytes(vel));
        if let Some(old) = old {
            gpu.queue().write_buffer(&c.old, 0, &faces_bytes(old));
        }
        let mut encoder = gpu.device().create_command_encoder(&Default::default());
        self.gpu
            .run(&mut encoder, &c.group, &self.gpu.to_particles, count);
        copy(&mut encoder, &c.moved, &c.back[0], OUT_WORDS * count);
        gpu.queue().submit([encoder.finish()]);
        let words = gpu.read_back(&c.back[0], bytes_of(OUT_WORDS * count))?;
        let moved = (words.as_chunks::<OUT_WORDS>().0.iter())
            .take(count)
            .map(|w| {
                let f = |k: usize| f32::from_bits(w[k]);
                Moved {
                    position: [f(0), f(1), f(2)],
                    velocity: [f(3), f(4), f(5)],
                    affine: std::array::from_fn(|k| f(6 + k)),
                    lo: [f(15), f(16), f(17)],
                    hi: [f(18), f(19), f(20)],
                }
            })
            .collect();
        Some(moved)
    }
}

/// Encodes a copy of `words` words from `from` into `to`.
fn copy(encoder: &mut wgpu::CommandEncoder, from: &wgpu::Buffer, to: &wgpu::Buffer, words: usize) {
    encoder.copy_buffer_to_buffer(from, 0, to, 0, bytes_of(words));
}

/// The pool's buffers for one call: each kept one reused when it is big
/// enough and of the same use, otherwise replaced by one of the next power
/// of two (as the smoke's, `smoke_gpu.rs`).
fn take(
    device: &wgpu::Device,
    pool: &mut Vec<wgpu::Buffer>,
    sizes: &[(u64, wgpu::BufferUsages)],
) -> Vec<wgpu::Buffer> {
    for (k, &(size, usage)) in sizes.iter().enumerate() {
        let fits = (pool.get(k)).is_some_and(|b| b.size() >= size && b.usage() == usage);
        if fits {
            continue;
        }
        let b = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("flip"),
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

/// Words each buffer of a call holds.
#[derive(Clone, Copy)]
struct Words {
    cells: usize,
    faces: usize,
    moved: usize,
}

/// One call's buffers on the card.
struct OnCard {
    params: wgpu::Buffer,
    cells: wgpu::Buffer,
    vel: wgpu::Buffer,
    known: wgpu::Buffer,
    old: wgpu::Buffer,
    moved: wgpu::Buffer,
    /// Read-back buffers.
    back: [wgpu::Buffer; 2],
    group: Option<wgpu::BindGroup>,
}

/// What the shader's `Params` is made from.
struct Params<'a> {
    d: &'a Dims,
    count: usize,
    faces: &'a [usize; 3],
    advance: Advance,
    /// For the level set: the closed walls as bits (−X first) and the
    /// surface's radius in voxels.
    level: (u32, f32),
}

impl Params<'_> {
    fn bytes(&self) -> Vec<u8> {
        let d = self.d;
        let a = &self.advance;
        let mut words: Vec<u32> = d.n.map(|v| v as u32).to_vec();
        words.push(self.count as u32);
        words.extend(d.origin.map(f32::to_bits));
        words.push(d.dx.to_bits());
        words.extend([a.h, a.ratio, a.cfl].map(f32::to_bits));
        words.push(u32::from(a.apic));
        words.extend([self.level.0, self.level.1.to_bits()]);
        let y = self.faces[0];
        let z = y + self.faces[1];
        words.extend([y, z, z + self.faces[2]].map(|v| v as u32));
        words.extend([0, 0, 0]);
        debug_assert_eq!(words.len() * 4, PARAMS_BYTES);
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }
}

/// The particles by voxel for the card's gather: where each voxel's
/// particles start (counted past this table of starts), the end, then the
/// particles, in voxel order and by index within a voxel. `None` when it
/// doesn't fit in 32 bits.
fn by_voxel(d: &Dims, positions: &[[f32; 3]]) -> Option<Vec<u32>> {
    let voxels = d.cells();
    let table = voxels + 1;
    u32::try_from(table + positions.len()).ok()?;
    let cell: Vec<usize> = positions.iter().map(|p| cell_of(d, *p)).collect();
    let mut out = vec![0u32; table + positions.len()];
    for &c in &cell {
        out[c + 1] += 1;
    }
    out[0] = table as u32;
    for c in 0..voxels {
        out[c + 1] += out[c];
    }
    let mut next: Vec<u32> = out[..voxels].to_vec();
    for (i, &c) in cell.iter().enumerate() {
        out[next[c] as usize] = i as u32;
        next[c] += 1;
    }
    Some(out)
}

/// The particles as the card reads them: position, velocity, gradient.
fn upload(particles: &FlipFrame, apic: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(particles.len() * IN_WORDS * 4);
    for i in 0..particles.len() {
        let c = if apic {
            particles.affine.get(i).copied().unwrap_or([0.0; 9])
        } else {
            [0.0; 9]
        };
        let row = particles.positions[i]
            .iter()
            .chain(&particles.velocities[i])
            .chain(&c);
        for v in row {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    if out.is_empty() {
        out.resize(16, 0);
    }
    out
}

fn words_bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

fn faces_bytes(f: &Faces) -> Vec<u8> {
    f.iter().flatten().flat_map(|v| v.to_le_bytes()).collect()
}

fn bytes_of(words: usize) -> u64 {
    (words.max(4) * 4) as u64
}

/// Workgroups for `threads`, spread over rows.
fn groups(threads: usize) -> (u32, u32) {
    let g = u32::try_from(threads.div_ceil(WORKGROUP as usize))
        .unwrap_or(u32::MAX)
        .max(1);
    (g.min(ROW_GROUPS), g.div_ceil(ROW_GROUPS))
}
