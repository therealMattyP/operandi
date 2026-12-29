//! Smoke and fire (stage 9): rising and sinking smoke, fading, an
//! incompressible velocity, flow around a body, burning fuel, wind, bad
//! domains, determinism, resume and the cache file. Grids stay small (20³
//! or so) because tests run unoptimised.

use std::sync::atomic::AtomicBool;

use crate::opsim_tests::scratch;
use crate::results::BodyState;
use crate::shape_cache::ShapeCache;
use crate::smoke_advect::Dims;
use crate::smoke_multigrid::Multigrid;
use crate::smoke_pressure::{Boundary, outflow, project};
use crate::smoke_world::{SmokeGrid, SmokeWorld};
use crate::test_scenes::*;
use crate::*;

const SMOKE: u64 = 900;
const BLOCK: u64 = 2;

pub(crate) fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

pub(crate) fn smoke(sim: &Simulation, frame: i32) -> SmokeFrame {
    sim.frame(frame).unwrap().state.smokes[0].clone()
}

/// A 1 m box of air standing on y = 0, 20 voxels a side, with one source.
pub(crate) fn domain(source: SmokeSource) -> SmokeDesc {
    let mut desc = SmokeDesc::new(SmokeId(SMOKE), [-0.5, 0.0, -0.5], [0.5, 1.0, 0.5], 0.05);
    desc.sources.push(source);
    desc
}

/// A hot sphere of smoke near the floor.
pub(crate) fn hot_source() -> SmokeSource {
    SmokeSource::new(
        SmokeShape::Sphere { radius: 0.12 },
        Pose::at([0.0, 0.2, 0.0]),
    )
}

pub(crate) fn scene(desc: SmokeDesc, frames: i32) -> SimSetup {
    SimSetup {
        settings: settings(frames),
        bodies: Vec::new(),
        colliders: Vec::new(),
        kinematic_tracks: Vec::new(),
        constraint_tracks: Vec::new(),
        constraints: Vec::new(),
        flips: Vec::new(),
        forces: Vec::new(),
        goals: Vec::new(),
        hook_key: None,
        shape_hook_key: None,
        particles: Vec::new(),
        cloths: Vec::new(),
        mpms: Vec::new(),
        smokes: vec![desc],
        whitewaters: Vec::new(),
        worlds: Vec::new(),
        rules: Vec::new(),
    }
}

/// The scene with a static 0.3 m box at `centre`.
pub(crate) fn with_block(mut setup: SimSetup, centre: Vec3) -> SimSetup {
    setup.bodies.push(body(BLOCK, BodyKind::Static, centre));
    setup.colliders.push(collider(
        BodyId(BLOCK),
        ColliderShape::Box {
            half_extents: [0.15; 3],
        },
    ));
    setup
}

/// The density-weighted mean position.
pub(crate) fn centroid(f: &SmokeFrame) -> Vec3 {
    let mut sum = [0.0f64; 3];
    let mut total = 0.0f64;
    for (voxel, d) in f.voxels(SmokeChannel::Density) {
        let p = f.voxel_centre(voxel);
        for a in 0..3 {
            sum[a] += f64::from(p[a]) * f64::from(d);
        }
        total += f64::from(d);
    }
    assert!(total > 0.0, "no smoke");
    sum.map(|s| (s / total) as f32)
}

#[test]
fn hot_smoke_rises() {
    let sim = run(scene(domain(hot_source()), 12), 12);
    let early = centroid(&smoke(&sim, 3))[1];
    let late = centroid(&smoke(&sim, 12))[1];
    assert!(late > early + 0.1, "{early} -> {late}");
    // It rises straight: nothing pushes it sideways.
    let c = centroid(&smoke(&sim, 12));
    assert!(c[0].abs() < 0.02 && c[2].abs() < 0.02, "{c:?}");
}

#[test]
fn dense_cold_smoke_sinks_and_still_smoke_stays() {
    let mut source = hot_source();
    source.frame = Pose::at([0.0, 0.7, 0.0]);
    source.temperature = 0.0;
    source.density = 5.0;
    source.end = 3;
    let mut desc = domain(source);
    desc.density_weight = 5.0;
    let sim = run(scene(desc.clone(), 12), 12);
    let early = centroid(&smoke(&sim, 3))[1];
    let late = centroid(&smoke(&sim, 12))[1];
    assert!(late < early - 0.05, "{early} -> {late}");
    // Without weight or heat nothing moves the air at all.
    desc.density_weight = 0.0;
    let sim = run(scene(desc, 12), 12);
    assert_eq!(centroid(&smoke(&sim, 3)), centroid(&smoke(&sim, 12)));
}

#[test]
fn dissipation_reduces_density() {
    let mut source = hot_source();
    source.temperature = 0.0;
    source.end = 2;
    let mut desc = domain(source);
    desc.density_weight = 0.0;
    let kept = run(scene(desc.clone(), 10), 10);
    let before = smoke(&kept, 2).total(SmokeChannel::Density);
    let after = smoke(&kept, 10).total(SmokeChannel::Density);
    assert!(before > 0.0 && ((after - before) / before).abs() < 1e-5);
    desc.density_dissipation = 1.0;
    let faded = run(scene(desc, 10), 10);
    let before = smoke(&faded, 2).total(SmokeChannel::Density);
    let after = smoke(&faded, 10).total(SmokeChannel::Density);
    // 8 frames at 1/s with one step each: (1 / (1 + 1/24))^8.
    let expected = before * (1.0f64 / (1.0 + 1.0 / 24.0)).powi(8);
    assert!(
        ((after - expected) / expected).abs() < 1e-3,
        "{after} vs {expected}"
    );
}

/// Steps a world directly, so the test sees its face velocities.
pub(crate) fn step_world(setup: &SimSetup, frames: i32) -> (SmokeWorld, Vec<Vec<SmokeGrid>>) {
    let setup = setup.clone().normalized();
    let world = SmokeWorld::new(&setup, &mut ShapeCache::default())
        .unwrap()
        .unwrap();
    let state = still_state(&setup);
    let mut grids = world.start();
    for frame in 2..=frames {
        world.step(
            &mut grids,
            &state,
            &state,
            frame,
            &crate::abort::Abort::never(),
        );
    }
    (world, grids)
}

/// The setup's bodies standing still where they start.
pub(crate) fn still_state(setup: &SimSetup) -> FrameState {
    FrameState {
        frame: 0,
        bodies: setup
            .bodies
            .iter()
            .map(|b| BodyState {
                id: b.id,
                pose: b.start_pose,
                velocity: Velocity::default(),
                asleep: false,
            })
            .collect(),
        broken: Vec::new(),
        flips: Vec::new(),
        particles: Vec::new(),
        cloths: Vec::new(),
        mpms: Vec::new(),
        smokes: Vec::new(),
        whitewaters: Vec::new(),
        worlds: Vec::new(),
        shapes: Vec::new(),
        body_values: Default::default(),
        constraint_values: Default::default(),
    }
}

#[test]
fn projected_velocity_is_divergence_free() {
    let mut desc = domain(hot_source());
    desc.pressure_tolerance = 1.0e-6;
    desc.vorticity = 0.5;
    desc.closed_walls = [true, true, true, false, true, true];
    let setup = with_block(scene(desc, 8), [0.0, 0.55, 0.0]);
    let (world, grids) = step_world(&setup, 8);
    let g = &grids[0][0];
    // The last step worked in a box around the smoke (smoke_window.rs),
    // which is all that is kept: its air is divergence-free.
    let d: Dims = g.window.dims(&world.runs[0].d);
    assert!(g.window.cells() > 0);
    let fastest = [&g.u, &g.v, &g.w]
        .iter()
        .flat_map(|f| f.iter())
        .fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(fastest > 0.1, "the air should move: {fastest}");
    // Solid voxels are left out of the flow (their faces carry the body).
    let solid: Vec<bool> = (0..d.cells())
        .map(|c| {
            let [i, j, k] = d.ijk(c);
            let p = d.cell_centre(i, j, k);
            (0..3).all(|a| (p[a] - [0.0, 0.55, 0.0][a]).abs() <= 0.15)
        })
        .collect();
    assert!(solid.iter().any(|&s| s));
    let flow = outflow(&d, [&g.u, &g.v, &g.w], &solid);
    let worst = flow.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(worst < 1.0e-3 * fastest, "{worst} against {fastest}");
}

#[test]
fn smoke_flows_around_a_body_and_never_into_it() {
    let centre = [0.0, 0.55, 0.0];
    const FRAMES: i32 = 14;
    let setup = with_block(scene(domain(hot_source()), FRAMES), centre);
    let sim = run(setup, FRAMES);
    for frame in 1..=FRAMES {
        let f = smoke(&sim, frame);
        for (voxel, _) in f.voxels(SmokeChannel::Density) {
            let p = f.voxel_centre(voxel);
            let inside = (0..3).all(|a| (p[a] - centre[a]).abs() <= 0.15);
            assert!(!inside, "smoke inside the box at {p:?} on frame {frame}");
        }
    }
    // Some of it has gone round the box: beside it, above its bottom.
    let f = smoke(&sim, FRAMES);
    let beside: f64 = f
        .voxels(SmokeChannel::Density)
        .filter(|(v, _)| {
            let p = f.voxel_centre(*v);
            p[1] > 0.5 && (p[0].abs() > 0.15 || p[2].abs() > 0.15)
        })
        .map(|(_, d)| f64::from(d))
        .sum();
    assert!(beside > 0.0, "nothing beside the box");
}

/// The smoke right above the source after `frames`, under `plate` (a
/// static collider over the source at y = 0.5, or none).
fn smoke_above_source(plate: Option<ColliderShape>, frames: i32) -> f64 {
    let mut setup = scene(domain(hot_source()), frames);
    if let Some(shape) = plate {
        setup
            .bodies
            .push(body(BLOCK, BodyKind::Static, [0.0, 0.5, 0.0]));
        setup.colliders.push(collider(BodyId(BLOCK), shape));
    }
    let f = smoke(&run(setup, frames), frames);
    f.voxels(SmokeChannel::Density)
        .filter(|(v, _)| {
            let p = f.voxel_centre(*v);
            p[1] > 0.56 && p[0].abs() < 0.2 && p[2].abs() < 0.2
        })
        .map(|(_, d)| f64::from(d))
        .sum()
}

/// #1922: a plate thinner than a voxel and a flat mesh (no inside at
/// all) hold the smoke back like a thick body, instead of letting it
/// rise through.
#[test]
fn thin_and_mesh_colliders_hold_smoke_back() {
    const FRAMES: i32 = 12;
    let open = smoke_above_source(None, FRAMES);
    assert!(open > 0.0, "the plume reaches y = 0.56 without a plate");
    let thin = ColliderShape::Box {
        half_extents: [0.35, 0.005, 0.35],
    };
    let h = 0.35;
    let mesh = ColliderShape::TriMesh {
        points: vec![[-h, 0.0, -h], [h, 0.0, -h], [h, 0.0, h], [-h, 0.0, h]],
        triangles: vec![[0, 1, 2], [0, 2, 3]],
    };
    for (name, plate) in [("thin box", thin), ("mesh", mesh)] {
        let above = smoke_above_source(Some(plate), FRAMES);
        assert!(
            above < 0.05 * open,
            "{name}: {above} of {open} got above the plate"
        );
    }
}

#[test]
fn fuel_burns_above_ignition_into_flame_and_smoke() {
    let mut source = hot_source();
    source.density = 0.0;
    source.fuel = 4.0;
    source.temperature = 300.0;
    let mut desc = domain(source.clone());
    desc.fire = Some(FireSettings::default());
    let lit = run(scene(desc.clone(), 6), 6);
    let f = smoke(&lit, 6);
    assert!(f.total(SmokeChannel::Flame) > 0.0);
    assert!(f.total(SmokeChannel::Density) > 0.0, "burning makes smoke");
    // The same fuel without fire keeps all of it and makes nothing.
    desc.fire = None;
    let unlit = run(scene(desc.clone(), 6), 6);
    let g = smoke(&unlit, 6);
    assert_eq!(g.total(SmokeChannel::Flame), 0.0);
    assert_eq!(g.total(SmokeChannel::Density), 0.0);
    assert!(f.total(SmokeChannel::Fuel) < 0.5 * g.total(SmokeChannel::Fuel));
    // Below the ignition temperature nothing catches.
    desc.fire = Some(FireSettings::default());
    desc.sources[0].temperature = 100.0;
    let cold = run(scene(desc, 6), 6);
    assert_eq!(smoke(&cold, 6).total(SmokeChannel::Flame), 0.0);
}

#[test]
fn wind_pushes_the_plume_sideways() {
    let calm = run(scene(domain(hot_source()), 12), 12);
    let mut setup = scene(domain(hot_source()), 12);
    // Wind along +X: the force frame's Y axis turned onto X.
    let half = std::f32::consts::FRAC_1_SQRT_2;
    setup.forces.push(ForceDesc {
        by_value: None,
        id: ForceId(1),
        kind: ForceKind::Wind { speed: 3.0 },
        frame: Pose {
            position: [0.0; 3],
            rotation: [0.0, 0.0, -half, half],
        },
        strength: 2.0,
        per_mass: true,
        falloff: None,
        bodies: None,
        track: None,
        surface: None,
    });
    let windy = run(setup, 12);
    let still = centroid(&smoke(&calm, 12))[0];
    let blown = centroid(&smoke(&windy, 12))[0];
    assert!(blown > still + 0.05, "{still} -> {blown}");
}

#[test]
fn bad_domains_are_refused() {
    let refused = |change: &dyn Fn(&mut SmokeDesc)| {
        let mut desc = domain(hot_source());
        change(&mut desc);
        matches!(
            scene(desc, 2).validate(),
            Err(PhysicsError::InvalidSetup(_))
        )
    };
    assert!(!refused(&|_| {}));
    assert!(refused(&|d| d.voxel_size = 0.0));
    assert!(refused(&|d| d.voxel_size = -0.1));
    assert!(refused(&|d| d.voxel_size = f32::NAN));
    assert!(refused(&|d| d.domain_max = d.domain_min));
    assert!(refused(&|d| d.domain_max[1] = -1.0));
    // 2100³ voxels is past the cap; 300³ only when the boxes don't
    // follow the smoke (CFL 0).
    assert!(refused(&|d| d.voxel_size = 1.0 / 2100.0));
    assert!(!refused(&|d| d.voxel_size = 1.0 / 300.0));
    assert!(refused(&|d| {
        d.voxel_size = 1.0 / 300.0;
        d.cfl = 0.0;
    }));
    assert!(refused(
        &|d| d.sources[0].shape = SmokeShape::Sphere { radius: 0.0 }
    ));
    assert!(refused(&|d| d.sources[0].density = -1.0));
    assert!(refused(&|d| d.substeps = 0));
    assert!(refused(&|d| d.pressure_iterations = 0));
    assert!(refused(&|d| d.fire = Some(FireSettings {
        burn_rate: 0.0,
        ..FireSettings::default()
    })));
    // A smoke domain can't share its id with a body.
    let mut setup = with_block(scene(domain(hot_source()), 2), [0.0; 3]);
    setup.smokes[0].id = SmokeId(BLOCK);
    assert!(setup.validate().is_err());
    // Without smoke the setup (and its hash) is as before stage 9.
    let mut plain = scene(domain(hot_source()), 2);
    plain.smokes.clear();
    assert!(!serde_json::to_string(&plain).unwrap().contains("smokes"));
}

/// A busy scene: fire, swirl, a body in the way.
pub(crate) fn busy() -> SimSetup {
    let mut source = hot_source();
    source.fuel = 3.0;
    let mut desc = domain(source);
    desc.fire = Some(FireSettings::default());
    desc.vorticity = 0.6;
    desc.output_velocity = true;
    let mut setup = with_block(scene(desc, 10), [0.1, 0.6, 0.0]);
    setup.settings.checkpoint_interval = 3;
    setup
}

pub(crate) fn bytes(sim: &Simulation, frames: std::ops::RangeInclusive<i32>) -> Vec<Vec<u8>> {
    frames
        .map(|f| postcard::to_stdvec(&sim.frame(f).unwrap().state.smokes).unwrap())
        .collect()
}

#[test]
fn reruns_are_bit_for_bit_the_same() {
    let a = run(busy(), 10);
    let b = run(busy(), 10);
    assert_eq!(bytes(&a, 1..=10), bytes(&b, 1..=10));
    assert!(!smoke(&a, 10).velocity.is_empty());
}

#[test]
fn saved_and_resumed_runs_match_a_straight_run() {
    let straight = run(busy(), 10);
    let dir = scratch("smoke-resume");
    let path = dir.join("smoke.opsim");
    let first = run(busy(), 6);
    first.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, busy()).unwrap();
    assert_eq!(bytes(&loaded, 1..=6), bytes(&straight, 1..=6));
    loaded
        .advance_to(10, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(bytes(&loaded, 1..=10), bytes(&straight, 1..=10));
    // A cancelled run resumes from where it stopped.
    let mut stopped = Simulation::new(busy()).unwrap();
    let cancel = AtomicBool::new(false);
    stopped
        .advance_to(10, &cancel, |p| {
            if p.done == 5 {
                cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        })
        .unwrap();
    stopped
        .advance_to(10, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(bytes(&stopped, 1..=10), bytes(&straight, 1..=10));
    let _ = std::fs::remove_dir_all(dir);
}

/// A cheap, fixed sequence of numbers in -1..1 for test fields.
fn noise(count: usize, seed: u64) -> Vec<f32> {
    let mut x = seed;
    (0..count)
        .map(|_| {
            x = x
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((x >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
        })
        .collect()
}

/// Projects a random velocity on an `n`³ grid with a solid block in the
/// middle and a closed floor; returns the iterations and the worst
/// leftover outflow against the fastest air.
fn project_noise(n: usize, closed: [bool; 6]) -> (u32, f32) {
    let d = Dims {
        n: [n; 3],
        dx: 1.0 / n as f32,
        origin: [0.0; 3],
    };
    let faces = |a: usize| d.face_size(a).iter().product::<usize>();
    let (mut u, mut v, mut w) = (noise(faces(0), 1), noise(faces(1), 2), noise(faces(2), 3));
    let solid: Vec<bool> = (0..d.cells())
        .map(|c| d.ijk(c).iter().all(|&i| i >= n / 3 && i < n / 2))
        .collect();
    let still = vec![[0.0f32; 3]; d.cells()];
    let boundary = Boundary {
        solid: &solid,
        solid_velocity: &still,
        closed,
        liquid: None,
    };
    let taken = project(&d, [&mut u, &mut v, &mut w], &boundary, 500, 1.0e-6, None);
    let fastest = [&u, &v, &w]
        .iter()
        .flat_map(|f| f.iter())
        .fold(0.0f32, |m, x| m.max(x.abs()));
    let flow = outflow(&d, [&u, &v, &w], &solid);
    let worst = flow.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    (taken, worst / fastest)
}

#[test]
fn the_pressure_solve_needs_few_iterations_on_any_grid() {
    // Open walls but the floor, and a closed box (pressure free up to a
    // constant): multigrid-preconditioned CG converges in a handful of
    // iterations, and twice the voxels per side hardly adds any.
    for closed in [[false, false, true, false, false, false], [true; 6]] {
        let (small, small_left) = project_noise(12, closed);
        let (big, big_left) = project_noise(24, closed);
        assert!(
            small_left < 1.0e-4 && big_left < 1.0e-4,
            "{small_left} {big_left}"
        );
        assert!(small <= 25 && big <= 25, "{small} and {big} iterations");
        assert!(big <= small + 6, "{small} then {big} iterations");
    }
}

#[test]
fn the_multigrid_preconditioner_is_symmetric_and_positive() {
    // CG needs M⁻¹ symmetric positive: xᵀ M⁻¹ y = yᵀ M⁻¹ x and xᵀ M⁻¹ x > 0.
    let n = 10usize;
    let cells = n * n * n;
    let rows: Vec<[f32; 4]> = (0..cells)
        .map(|c| {
            let ijk = [c % n, (c / n) % n, c / (n * n)];
            let link = |a: usize| if ijk[a] + 1 < n { 1.0 } else { 0.0 };
            // A Dirichlet wall at y = 0 keeps the matrix definite.
            let diag = (0..3)
                .map(|a| f32::from(ijk[a] > 0) + f32::from(ijk[a] + 1 < n))
                .sum::<f32>()
                + f32::from(ijk[1] == 0);
            [diag, link(0), link(1), link(2)]
        })
        .collect();
    let mut mg = Multigrid::new([n; 3], rows);
    let x: Vec<f64> = noise(cells, 7).into_iter().map(f64::from).collect();
    let y: Vec<f64> = noise(cells, 8).into_iter().map(f64::from).collect();
    let (mut mx, mut my) = (vec![0.0; cells], vec![0.0; cells]);
    mg.apply(&x, &mut mx);
    mg.apply(&y, &mut my);
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    let (xy, yx) = (dot(&x, &my), dot(&y, &mx));
    // The cycle runs in f32.
    assert!(
        (xy - yx).abs() <= 1.0e-4 * xy.abs().max(yx.abs()),
        "{xy} {yx}"
    );
    assert!(dot(&x, &mx) > 0.0 && dot(&y, &my) > 0.0);
}

/// A small fire low in a 4 × 3 × 4 m domain.
fn small_fire_big_domain() -> SimSetup {
    let mut source = hot_source();
    source.fuel = 3.0;
    let mut desc = domain(source);
    desc.domain_min = [-2.0, 0.0, -2.0];
    desc.domain_max = [2.0, 3.0, 2.0];
    desc.voxel_size = 0.1;
    desc.fire = Some(FireSettings::default());
    let mut setup = scene(desc, 12);
    setup.settings.checkpoint_interval = 4;
    setup
}

#[test]
fn a_small_plume_in_a_big_domain_works_in_a_box_around_it() {
    let setup = small_fire_big_domain();
    let (world, grids) = step_world(&setup, 12);
    let d = world.runs[0].d;
    let g = &grids[0][0];
    let window = g.window;
    assert!(
        window.cells() > 0 && window.cells() * 3 < d.cells(),
        "{:?} of {:?}",
        window.n,
        d.n
    );
    // Only the box is kept.
    assert_eq!(g.density.len(), window.cells());
    assert_eq!(g.u.len(), (window.n[0] + 1) * window.n[1] * window.n[2]);
    // The box takes in all the smoke, with room around it.
    let f = &world.frames(&grids)[0];
    for a in 0..3 {
        let lo = f.active_min[a] as usize;
        let hi = f.active_max[a] as usize;
        assert!(lo >= window.lo[a] && hi <= window.lo[a] + window.n[a]);
        assert!(
            window.lo[a] == 0 || lo >= window.lo[a] + 4,
            "axis {a}: {lo} in {window:?}"
        );
    }
    // And the plume still rises, well above the source at 0.2 m (the
    // source's soft rim fills voxels under it too, which pulls the mean
    // down a little).
    let sim = run(small_fire_big_domain(), 12);
    let f = smoke(&sim, 12);
    assert!(centroid(&f)[1] > 0.35, "{:?}", centroid(&f));
}

#[test]
fn a_boxed_plume_resumes_bit_for_bit() {
    let straight = run(small_fire_big_domain(), 12);
    let dir = scratch("smoke-window-resume");
    let path = dir.join("smoke.opsim");
    let first = run(small_fire_big_domain(), 7);
    first.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, small_fire_big_domain()).unwrap();
    loaded
        .advance_to(12, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(bytes(&loaded, 1..=12), bytes(&straight, 1..=12));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn smoke_is_the_same_on_one_thread() {
    let many = run(busy(), 6);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    let one = pool.install(|| run(busy(), 6));
    assert_eq!(bytes(&one, 1..=6), bytes(&many, 1..=6));
}

/// Per-frame cost on bigger grids. Opt-in:
/// `cargo test --release -p operandi-physics smoke_speed_probe -- --ignored --nocapture`
#[test]
#[ignore = "timing probe; run with --release --ignored"]
fn smoke_speed_probe() {
    for n in [32u32, 64] {
        let mut source = hot_source();
        source.fuel = 3.0;
        let mut desc = domain(source);
        desc.voxel_size = 1.0 / n as f32;
        desc.fire = Some(FireSettings::default());
        let frames = 24;
        let setup = with_block(scene(desc, frames), [0.1, 0.6, 0.0]);
        let mut sim = Simulation::new(setup).unwrap();
        let t = std::time::Instant::now();
        sim.advance_to(frames, &AtomicBool::new(false), |_| {})
            .unwrap();
        let ms = t.elapsed().as_secs_f64() * 1000.0 / f64::from(frames - 1);
        let f = smoke(&sim, frames);
        println!(
            "{n}³: {ms:.1} ms a frame; active box {:?}, {} voxels",
            f.active_dims(),
            f.active_len()
        );
    }
}

/// A small fire in a tall, wide domain: what a user sets up when they
/// want room for the plume. Opt-in:
/// `cargo test --release -p operandi-physics smoke_big_domain_probe -- --ignored --nocapture`
#[test]
#[ignore = "timing probe; run with --release --ignored"]
fn smoke_big_domain_probe() {
    // OPERANDI_SMOKE_PROBE="64:24" runs one size for that many frames.
    let only = std::env::var("OPERANDI_SMOKE_PROBE").ok();
    let runs: Vec<(u32, i32)> = match only.as_deref().and_then(|s| s.split_once(':')) {
        Some((n, f)) => vec![(n.parse().unwrap(), f.parse().unwrap())],
        None => vec![(32, 48), (64, 48)],
    };
    for (n, frames) in runs {
        let mut source = hot_source();
        source.fuel = 3.0;
        let mut desc = domain(source);
        desc.domain_min = [-1.0, 0.0, -1.0];
        desc.domain_max = [1.0, 3.0, 1.0];
        desc.voxel_size = 1.0 / n as f32;
        desc.fire = Some(FireSettings::default());
        let setup = scene(desc, frames);
        let mut sim = Simulation::new(setup).unwrap();
        let t = std::time::Instant::now();
        sim.advance_to(frames, &AtomicBool::new(false), |_| {})
            .unwrap();
        let ms = t.elapsed().as_secs_f64() * 1000.0 / f64::from(frames - 1);
        let f = smoke(&sim, frames);
        let c = centroid(&f);
        println!(
            "{n} per m, domain {:?}: {ms:.1} ms a frame; active box {:?}, centroid {c:?}",
            f.dims,
            f.active_dims(),
        );
    }
}

#[test]
fn a_source_fades_in_over_one_voxel_at_its_edge() {
    let d = Dims {
        n: [20, 20, 20],
        dx: 0.1,
        origin: [-1.0, -1.0, -1.0],
    };
    let shape = SmokeShape::Sphere { radius: 0.42 };
    let cells = crate::smoke_world::covered(
        &d,
        &shape,
        &crate::rapier_solver::rapier_pose(Pose::at([0.0; 3])),
    )
    .unwrap();
    let mut rim = 0;
    for &(c, w) in &cells {
        let [i, j, k] = d.ijk(c);
        let p = d.cell_centre(i, j, k);
        let r = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
        // Half filled on the edge, full a half voxel in, empty a half out.
        let want = ((0.42 - r + 0.05) / 0.1).clamp(0.0, 1.0);
        assert!((w - want).abs() < 1e-4, "{r}: {w} vs {want}");
        if w < 0.99 {
            rim += 1;
        }
    }
    assert!(rim > 0);
    // About the ball's volume in voxels, not more or fewer.
    let filled: f32 = cells.iter().map(|c| c.1).sum::<f32>() * 0.001;
    let ball = 4.0 / 3.0 * std::f32::consts::PI * 0.42f32.powi(3);
    assert!((filled / ball - 1.0).abs() < 0.05, "{filled} vs {ball}");
}

#[test]
fn air_drawn_in_through_an_open_side_is_clean() {
    // Smoke against the −x side, with the air flowing in through it.
    let d = Dims {
        n: [8, 4, 4],
        dx: 0.1,
        origin: [0.0; 3],
    };
    let u = vec![2.0f32; 9 * 4 * 4];
    let (v, w) = (vec![0.0f32; 8 * 5 * 4], vec![0.0f32; 8 * 4 * 5]);
    let vel = crate::smoke_advect::Velocity {
        u: &u,
        v: &v,
        w: &w,
        d,
    };
    let density = vec![1.0f32; d.cells()];
    let step = |ambient| {
        crate::smoke_advect::advect(
            &[&density],
            d.n,
            Dims::node_offset(None),
            &vel,
            0.1,
            ambient,
        )
        .pop()
        .unwrap()
    };
    // Closed: the edge's smoke comes back in.
    let held = step(crate::smoke_advect::Ambient::open([true; 6]));
    assert!(held.iter().all(|&x| (x - 1.0).abs() < 1e-6));
    // Open: the air moved 2 voxels, so the first two columns' came from
    // outside and are clean; the rest still full.
    let open = step(crate::smoke_advect::Ambient::open([false; 6]));
    for (c, &x) in open.iter().enumerate() {
        let [i, ..] = d.ijk(c);
        let want = if i < 2 { 0.0 } else { 1.0 };
        assert!((x - want).abs() < 1e-6, "{i}: {x}");
    }
}

/// The fastest air of frame `frame`, m/s.
fn fastest(sim: &Simulation, frame: i32) -> f32 {
    let f = smoke(sim, frame);
    f.velocity.iter().flatten().fold(0.0, |m, v| m.max(v.abs()))
}

#[test]
fn a_domain_barely_bigger_than_its_source_stays_calm() {
    // Air drawn in through the open sides used to carry the edge's own
    // speed back in: in a small domain the flow fed itself and blew up
    // after a few seconds.
    let mut source = hot_source();
    source.shape = SmokeShape::Sphere { radius: 0.25 };
    source.frame = Pose::at([0.0, 0.3, 0.0]);
    let mut desc = SmokeDesc::new(SmokeId(SMOKE), [-0.3, 0.0, -0.3], [0.3, 0.6, 0.3], 0.04);
    desc.sources.push(source);
    desc.closed_walls[2] = true;
    desc.vorticity = 3.0;
    desc.output_velocity = true;
    let sim = run(scene(desc, 144), 144);
    let early = fastest(&sim, 24);
    let worst = (24..=144).map(|f| fastest(&sim, f)).fold(0.0, f32::max);
    assert!(worst < 2.0 * early, "{early} m/s grew to {worst}");
}

/// Bodies that close in a pocket of air of more than one voxel while
/// they move (fresh pieces of an explosion) leave a piece of the pressure
/// system with no open side whose walls squeeze it: the solve stays
/// finite, and the air in the box and in the pocket flows nowhere.
#[test]
fn air_shut_in_between_moving_bodies_stays_finite() {
    let n = 12;
    let d = Dims {
        n: [n; 3],
        dx: 1.0 / n as f32,
        origin: [0.0; 3],
    };
    let faces = |a: usize| d.face_size(a).iter().product::<usize>();
    let (mut u, mut v, mut w) = (noise(faces(0), 1), noise(faces(1), 2), noise(faces(2), 3));
    // A 4×3×3 shell of solid round a 2×1×1 pocket at (5..7, 5, 5).
    let pocket = |ijk: [usize; 3]| (5..7).contains(&ijk[0]) && ijk[1] == 5 && ijk[2] == 5;
    let shell = |ijk: [usize; 3]| {
        (4..8).contains(&ijk[0]) && (4..7).contains(&ijk[1]) && (4..7).contains(&ijk[2])
    };
    let solid: Vec<bool> = (0..d.cells())
        .map(|c| shell(d.ijk(c)) && !pocket(d.ijk(c)))
        .collect();
    // The shell flies apart: each voxel moves away from the pocket.
    let velocity: Vec<[f32; 3]> = (0..d.cells())
        .map(|c| {
            let [i, j, k] = d.ijk(c).map(|x| x as f32);
            [i - 5.5, j - 5.0, k - 5.0].map(|x| 5.0 * x)
        })
        .collect();
    let boundary = Boundary {
        solid: &solid,
        solid_velocity: &velocity,
        closed: [false, false, true, false, false, false],
        liquid: None,
    };
    project(&d, [&mut u, &mut v, &mut w], &boundary, 200, 1.0e-6, None);
    for (name, f) in [("u", &u), ("v", &v), ("w", &w)] {
        assert!(f.iter().all(|x| x.is_finite()), "{name} isn't finite");
    }
    let flow = outflow(&d, [&u, &v, &w], &solid);
    // Outside the pocket nothing flows; inside, only the part the walls
    // force (the pocket can't keep up with them, its mean goes).
    let worst = (0..d.cells())
        .filter(|&c| !solid[c] && !pocket(d.ijk(c)))
        .fold(0.0f32, |m, c| m.max(flow[c].abs()));
    assert!(worst < 1.0e-3, "{worst}");
    let pocket_flow: Vec<f32> = (0..d.cells())
        .filter(|&c| pocket(d.ijk(c)))
        .map(|c| flow[c])
        .collect();
    assert!(
        (pocket_flow[0] - pocket_flow[1]).abs() < 1.0e-3,
        "{pocket_flow:?}"
    );
}
