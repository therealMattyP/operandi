//! The smoke's pressure solve on the graphics card (stage 9), with the
//! advection (`smoke_gpu.rs`) when Compute is GPU.
//!
//! The CPU builds the matrix and the multigrid hierarchy as before
//! (`smoke_pressure.rs`, `smoke_multigrid.rs`); the card runs the same
//! multigrid-preconditioned conjugate gradients on them
//! (`smoke_gpu_pressure.wgsl`) in f32. Each iteration is one submission;
//! the host reads back the curvature and the largest residual to know when
//! to stop, like the CPU loop. The result is within the solve's tolerance
//! of the CPU's and the same twice on the same machine.

use crate::particle_gpu::{Gpu, bind};
use crate::smoke_multigrid::{COARSEST_SWEEPS, Multigrid, SMOOTHING};

const SOURCE: &str = include_str!("smoke_gpu_pressure.wgsl");
const MG_MARK: &str = "// ---- multigrid: one level ----";
const CG_MARK: &str = "// ---- conjugate gradients on the fine level ----";
/// Threads per workgroup; matches `GROUP` in the shader.
const GROUP: u32 = 256;
/// Workgroups along x per row; matches `ROW`.
const ROW: u32 = 65_535;

/// The compiled kernels.
pub(crate) struct PressureKernels {
    level_layout: wgpu::BindGroupLayout,
    cg_layout: wgpu::BindGroupLayout,
    zero_x: wgpu::ComputePipeline,
    sweep: wgpu::ComputePipeline,
    residual: wgpu::ComputePipeline,
    restrict: wgpu::ComputePipeline,
    prolong: wgpu::ComputePipeline,
    matvec: wgpu::ComputePipeline,
    partial_zr: wgpu::ComputePipeline,
    partial_curvature: wgpu::ComputePipeline,
    partial_largest: wgpu::ComputePipeline,
    finish: wgpu::ComputePipeline,
    step_solution: wgpu::ComputePipeline,
    step_direction: wgpu::ComputePipeline,
    advance: wgpu::ComputePipeline,
}

fn layout(device: &wgpu::Device, label: &str, storage: u32) -> wgpu::BindGroupLayout {
    let mut entries = vec![wgpu::BindGroupLayoutEntry {
        binding: 0,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }];
    for binding in 1..=storage {
        entries.push(wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                // The rows are only read.
                ty: wgpu::BufferBindingType::Storage {
                    read_only: binding == 1,
                },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        });
    }
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &entries,
    })
}

impl PressureKernels {
    pub fn new(device: &wgpu::Device) -> Option<PressureKernels> {
        // One file, two modules: the shared head with the multigrid part,
        // and with the CG part (each declares its own group 0).
        // A kernel a driver refuses means the CPU solves; it mustn't panic.
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let made = Self::make(device);
        let refused = pollster::block_on(device.pop_error_scope()).is_some();
        if refused { None } else { made }
    }

    fn make(device: &wgpu::Device) -> Option<PressureKernels> {
        let mg_at = SOURCE.find(MG_MARK)?;
        let cg_at = SOURCE.find(CG_MARK)?;
        let head = &SOURCE[..mg_at];
        let module = |label: &str, body: &str| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(format!("{head}{body}").into()),
            })
        };
        let mg = module("smoke multigrid", &SOURCE[mg_at..cg_at]);
        let cg = module("smoke cg", &SOURCE[cg_at..]);
        let level_layout = layout(device, "smoke multigrid", 6);
        let cg_layout = layout(device, "smoke cg", 8);
        let pipeline = |module: &wgpu::ShaderModule, layout: &wgpu::BindGroupLayout, entry| {
            let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(entry),
                bind_group_layouts: &[layout],
                push_constant_ranges: &[],
            });
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&pl),
                module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let level = |entry| pipeline(&mg, &level_layout, entry);
        let solve = |entry| pipeline(&cg, &cg_layout, entry);
        Some(PressureKernels {
            zero_x: level("zero_x"),
            sweep: level("sweep"),
            residual: level("residual"),
            restrict: level("restrict_down"),
            prolong: level("prolong"),
            matvec: solve("matvec"),
            partial_zr: solve("partial_zr"),
            partial_curvature: solve("partial_curvature"),
            partial_largest: solve("partial_largest"),
            finish: solve("finish"),
            step_solution: solve("step_solution"),
            step_direction: solve("step_direction"),
            advance: solve("advance"),
            level_layout,
            cg_layout,
        })
    }
}

/// Workgroups for `count` threads, spread over rows.
fn groups(count: usize) -> (u32, u32) {
    let g = (count as u32).div_ceil(GROUP).max(1);
    (g.min(ROW), g.div_ceil(ROW))
}

/// The shader's `Params`: this level's voxels, the coarser one's, extras.
fn params(n: [usize; 3], nc: [usize; 3], extra: [u32; 4]) -> Vec<u8> {
    let count = |n: [usize; 3]| (n[0] * n[1] * n[2]) as u32;
    let mut words: Vec<u32> = n.map(|v| v as u32).to_vec();
    words.push(count(n));
    words.extend(nc.map(|v| v as u32));
    words.push(count(nc));
    words.extend(extra);
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

/// One level on the card.
struct Level {
    n: [usize; 3],
    /// Bind groups for a red and a black sweep (the rest use either).
    groups: [wgpu::BindGroup; 2],
}

/// Solves `A p = b` on the card with the hierarchy `mg` (whose finest
/// level is `A`). Returns the pressure and the iterations taken, or
/// `None` when the card can't.
pub(crate) fn solve(
    gpu: &Gpu,
    k: &PressureKernels,
    mg: &Multigrid,
    b: &[f64],
    iterations: u32,
    (tolerance, every): (f64, u32),
) -> Option<(Vec<f64>, u32)> {
    let device = gpu.device();
    let queue = gpu.queue();
    let start = b.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    if start == 0.0 {
        return Some((vec![0.0; b.len()], 0));
    }
    let card = upload(gpu, k, mg, b)?;
    let OnCard {
        cells,
        sol,
        scalars,
        scalars_back,
        levels,
        plain,
        to_next_sigma,
        to_curvature,
        to_largest,
        first_direction,
    } = &card;
    let cells = *cells;
    let run = |pass: &mut wgpu::ComputePass,
               p: &wgpu::ComputePipeline,
               g: &wgpu::BindGroup,
               (x, y): (u32, u32)| {
        pass.set_pipeline(p);
        pass.set_bind_group(0, g, &[]);
        pass.dispatch_workgroups(x, y, 1);
    };
    let cycle = |pass: &mut wgpu::ComputePass| {
        encode_cycle(pass, k, levels, &run);
    };
    let one = (1, 1);
    let all = groups(cells);
    // z = M⁻¹ res, sigma = z·res, s = z.
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        cycle(&mut pass);
        run(&mut pass, &k.partial_zr, plain, all);
        run(&mut pass, &k.finish, to_next_sigma, one);
        run(&mut pass, &k.step_direction, first_direction, all);
        run(&mut pass, &k.advance, plain, one);
    }
    queue.submit([encoder.finish()]);
    let mut taken = iterations;
    let every = every.max(1);
    let mut iteration = 0;
    while iteration < iterations {
        // `every` iterations per submission, the host looking at the last
        // one's curvature and residual: past convergence an iteration
        // changes next to nothing (and a non-positive curvature skips its
        // step), so the few extra are harmless and save waits on the card.
        let batch = every.min(iterations - iteration);
        iteration += batch;
        let mut encoder = device.create_command_encoder(&Default::default());
        for n in 0..batch {
            {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                run(&mut pass, &k.matvec, plain, all);
                run(&mut pass, &k.partial_curvature, plain, all);
                run(&mut pass, &k.finish, to_curvature, one);
                run(&mut pass, &k.step_solution, plain, all);
                run(&mut pass, &k.partial_largest, plain, all);
                run(&mut pass, &k.finish, to_largest, one);
            }
            if n + 1 == batch {
                encoder.copy_buffer_to_buffer(scalars, 0, scalars_back, 0, 16);
            }
            // The next direction, in the same submission; unused when this
            // iteration turns out to be the last.
            let mut pass = encoder.begin_compute_pass(&Default::default());
            cycle(&mut pass);
            run(&mut pass, &k.partial_zr, plain, all);
            run(&mut pass, &k.finish, to_next_sigma, one);
            run(&mut pass, &k.step_direction, plain, all);
            run(&mut pass, &k.advance, plain, one);
        }
        queue.submit([encoder.finish()]);
        let back = gpu.read_back(scalars_back, 16)?;
        let curvature = f32::from_bits(back[2]);
        let largest = f64::from(f32::from_bits(back[3]));
        if !curvature.is_finite() || !largest.is_finite() {
            return None;
        }
        if curvature <= 0.0 || largest <= tolerance * start {
            taken = iteration;
            break;
        }
    }
    let bytes = (cells * 4) as u64;
    let sol_back = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sol back"),
        size: bytes.max(16),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_buffer_to_buffer(sol, 0, &sol_back, 0, bytes);
    queue.submit([encoder.finish()]);
    let words = gpu.read_back(&sol_back, bytes)?;
    let p = words
        .into_iter()
        .take(cells)
        .map(|w| f64::from(f32::from_bits(w)))
        .collect();
    Some((p, taken))
}

/// Everything the solve keeps on the card, and the bind groups to run it.
struct OnCard {
    cells: usize,
    sol: wgpu::Buffer,
    scalars: wgpu::Buffer,
    scalars_back: wgpu::Buffer,
    levels: Vec<Level>,
    plain: wgpu::BindGroup,
    to_next_sigma: wgpu::BindGroup,
    to_curvature: wgpu::BindGroup,
    to_largest: wgpu::BindGroup,
    first_direction: wgpu::BindGroup,
}

/// Puts the hierarchy and the right-hand side `b` on the card.
fn upload(gpu: &Gpu, k: &PressureKernels, mg: &Multigrid, b: &[f64]) -> Option<OnCard> {
    let device = gpu.device();
    let queue = gpu.queue();
    let shapes: Vec<([usize; 3], &[[f32; 4]])> = mg.levels().collect();
    let (fine_n, _) = *shapes.first()?;
    let cells = b.len();
    if groups(cells).1 > ROW {
        return None;
    }
    use wgpu::BufferUsages as U;
    let storage = U::STORAGE | U::COPY_DST | U::COPY_SRC;
    let buffer = |label, bytes: u64, usage| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: bytes.max(16),
            usage,
            mapped_at_creation: false,
        })
    };
    let floats = |n: usize| (n * 4) as u64;
    let uniform = |data: Vec<u8>| {
        let b = buffer("smoke params", data.len() as u64, U::UNIFORM | U::COPY_DST);
        queue.write_buffer(&b, 0, &data);
        b
    };
    // The CG vectors; z and res are level 0's x and b.
    let sol = buffer("sol", floats(cells), storage);
    let res = buffer("res", floats(cells), storage);
    let z = buffer("z", floats(cells), storage);
    let s = buffer("s", floats(cells), storage);
    let az = buffer("az", floats(cells), storage);
    let (gx, gy) = groups(cells);
    let partials = (gx * gy) as usize;
    let partial = buffer("partial", floats(partials), storage);
    let scalars = buffer("scalars", 16, storage);
    let scalars_back = buffer("scalars back", 16, U::MAP_READ | U::COPY_DST);
    let res_words: Vec<u8> = b.iter().flat_map(|&v| (v as f32).to_le_bytes()).collect();
    queue.write_buffer(&res, 0, &res_words);
    queue.write_buffer(&sol, 0, &vec![0u8; cells * 4]);
    queue.write_buffer(&scalars, 0, &[0u8; 16]);
    // Each level's rows and vectors.
    let mut rows = Vec::new();
    let mut xs = Vec::new();
    let mut bs = Vec::new();
    let mut rs = Vec::new();
    for (l, (n, r)) in shapes.iter().enumerate() {
        let count = n[0] * n[1] * n[2];
        let rb = buffer("rows", floats(4 * count), storage);
        let bytes: Vec<u8> = r.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        queue.write_buffer(&rb, 0, &bytes);
        rows.push(rb);
        if l == 0 {
            xs.push(z.clone());
            bs.push(res.clone());
        } else {
            xs.push(buffer("x", floats(count), storage));
            bs.push(buffer("b", floats(count), storage));
        }
        rs.push(buffer("r", floats(count), storage));
    }
    let spare = buffer("spare", 16, storage);
    let levels: Vec<Level> = (0..shapes.len())
        .map(|l| {
            let n = shapes[l].0;
            let nc = shapes.get(l + 1).map_or([0; 3], |c| c.0);
            let (xc, bc) = match (xs.get(l + 1), bs.get(l + 1)) {
                (Some(x), Some(b)) => (x, b),
                _ => (&spare, &spare),
            };
            let group = |colour: u32| {
                let p = uniform(params(n, nc, [colour, 0, 0, 0]));
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("smoke level"),
                    layout: &k.level_layout,
                    entries: &[
                        bind(0, &p),
                        bind(1, &rows[l]),
                        bind(2, &xs[l]),
                        bind(3, &bs[l]),
                        bind(4, &rs[l]),
                        bind(5, xc),
                        bind(6, bc),
                    ],
                })
            };
            Level {
                n,
                groups: [group(0), group(1)],
            }
        })
        .collect();
    let cg_group = |extra: [u32; 4]| {
        let p = uniform(params(fine_n, [partials, 1, 1], extra));
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("smoke cg"),
            layout: &k.cg_layout,
            entries: &[
                bind(0, &p),
                bind(1, &rows[0]),
                bind(2, &sol),
                bind(3, &res),
                bind(4, &z),
                bind(5, &s),
                bind(6, &az),
                bind(7, &partial),
                bind(8, &scalars),
            ],
        })
    };
    let plain = cg_group([0, 0, 0, 0]);
    let to_next_sigma = cg_group([1, 0, 0, 0]);
    let to_curvature = cg_group([2, 0, 0, 0]);
    let to_largest = cg_group([3, 1, 0, 0]);
    let first_direction = cg_group([0, 0, 1, 0]);

    Some(OnCard {
        cells,
        sol,
        scalars,
        scalars_back,
        levels,
        plain,
        to_next_sigma,
        to_curvature,
        to_largest,
        first_direction,
    })
}

/// One V-cycle from zero, as `smoke_multigrid::cycle` does it.
fn encode_cycle(
    pass: &mut wgpu::ComputePass,
    k: &PressureKernels,
    levels: &[Level],
    run: &impl Fn(&mut wgpu::ComputePass, &wgpu::ComputePipeline, &wgpu::BindGroup, (u32, u32)),
) {
    let count = |n: [usize; 3]| n[0] * n[1] * n[2];
    let last = levels.len() - 1;
    for (l, level) in levels.iter().enumerate() {
        let g = groups(count(level.n));
        run(pass, &k.zero_x, &level.groups[0], g);
        if l == last {
            for _ in 0..COARSEST_SWEEPS {
                for colour in [0, 1, 1, 0] {
                    run(pass, &k.sweep, &level.groups[colour], g);
                }
            }
            break;
        }
        for _ in 0..SMOOTHING {
            run(pass, &k.sweep, &level.groups[0], g);
            run(pass, &k.sweep, &level.groups[1], g);
        }
        run(pass, &k.residual, &level.groups[0], g);
        let coarse = groups(count(levels[l + 1].n));
        run(pass, &k.restrict, &level.groups[0], coarse);
    }
    for l in (0..last).rev() {
        let level = &levels[l];
        let g = groups(count(level.n));
        run(pass, &k.prolong, &level.groups[0], g);
        // The way up mirrors the way down, so the cycle is symmetric.
        for _ in 0..SMOOTHING {
            run(pass, &k.sweep, &level.groups[1], g);
            run(pass, &k.sweep, &level.groups[0], g);
        }
    }
}
