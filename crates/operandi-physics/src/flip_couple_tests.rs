//! Liquid pushing rigid bodies (`flip_couple.rs`).

use crate::flip_tests::{block_fill, liquid, run};
use crate::opsim_tests::scratch;
use crate::test_scenes::*;
use crate::*;

const BOX: BodyId = BodyId(500);
const POOL: u64 = 700;
/// Voxels of 1/24 m.
const DX: f32 = 1.0 / 24.0;
/// How deep the pool's water stands, metres.
const LEVEL: f32 = 0.5;
/// The cube's side, metres: six voxels.
const SIDE: f32 = 0.25;
/// Half the pool's width, metres.
const HALF: f32 = 0.375;

/// A cube of [`SIDE`] at `at`.
fn cube(at: Vec3, density: f32) -> (BodyDesc, ColliderDesc) {
    let mut b = body(BOX.0, BodyKind::Dynamic, at);
    b.mass = MassSpec::Density(density);
    let shape = ColliderShape::Box {
        half_extents: [0.5 * SIDE; 3],
    };
    (b, collider(BOX, shape))
}

/// A closed tank standing on y = 0 with water up to [`LEVEL`], that pushes
/// bodies.
fn pool() -> FlipDesc {
    let (lo, hi) = ([-HALF, 0.0, -HALF], [HALF, 0.875, HALF]);
    let mut d = FlipDesc::new(FlipId(POOL), lo, hi, DX);
    d.fills.push(block_fill(lo, [HALF, LEVEL, HALF]));
    d.transfer = FlipTransfer::Apic;
    d.reseed = true;
    d.push_bodies = true;
    d
}

/// The ground under the tank, `bodies` and one liquid.
fn scene(bodies: Vec<(BodyDesc, ColliderDesc)>, flip: FlipDesc, frames: i32) -> SimSetup {
    let mut s = falling_cubes(0, frames);
    let (more, colliders): (Vec<_>, Vec<_>) = bodies.into_iter().unzip();
    s.bodies.extend(more);
    s.colliders.extend(colliders);
    s.flips.push(flip);
    s
}

fn the_box(sim: &Simulation, frame: i32) -> BodyState {
    *sim.frame(frame).unwrap().state.body(BOX).unwrap()
}

fn speed(b: &BodyState) -> f32 {
    b.velocity.linear.iter().map(|v| v * v).sum::<f32>().sqrt()
}

/// Where the cube's centre floats in the pool: as deep in as its density
/// says, in water the cube itself has raised.
fn afloat_at(density: f32) -> f32 {
    let draft = SIDE * density / 1000.0;
    let raised = SIDE * SIDE * draft / (4.0 * HALF * HALF);
    LEVEL + raised + 0.5 * SIDE - draft
}

/// A cube put where it floats stays there, a light one high and a heavy
/// one low. (Between about 0.2 and 0.8 of water's density a cube floats
/// on an edge, so not those.)
#[test]
fn a_box_floats_as_deep_as_its_density_says() {
    for density in [150.0, 850.0] {
        let at = afloat_at(density);
        let sim = run(scene(vec![cube([0.0, at, 0.0], density)], pool(), 48), 48);
        for frame in [24, 36, 48] {
            let b = the_box(&sim, frame);
            println!("{density} frame {frame}: {b:?}");
            // Within a voxel: the grid sees the cube's faces no finer.
            let off = b.pose.position[1] - at;
            assert!(off.abs() < DX, "{density} frame {frame}: {off}");
            assert!(speed(&b) < 0.2, "{density} frame {frame}: {b:?}");
        }
    }
}

/// A stone sinks slower than it falls, comes to rest on the floor and
/// lies still there; the liquid alone decides nothing with the switch
/// off.
#[test]
fn a_stone_sinks_slowly_and_rests_on_the_floor() {
    let sink = |push: bool| {
        let mut d = pool();
        d.push_bodies = push;
        run(scene(vec![cube([0.0, 0.7, 0.0], 2000.0)], d, 36), 36)
    };
    let (pushed, alone) = (sink(true), sink(false));
    let dry = run(
        {
            let mut s = scene(vec![cube([0.0, 0.7, 0.0], 2000.0)], pool(), 36);
            s.flips.clear();
            s
        },
        36,
    );
    for frame in 1..=36 {
        // Off, the body goes as if there were no liquid.
        assert_eq!(the_box(&alone, frame), the_box(&dry, frame), "{frame}");
    }
    let y = |sim: &Simulation, frame| the_box(sim, frame).pose.position[1];
    println!("frame 8: {} vs {}", y(&pushed, 8), y(&alone, 8));
    assert!(y(&pushed, 8) > y(&alone, 8) + 0.02);
    for frame in [30, 36] {
        let b = the_box(&pushed, frame);
        println!("frame {frame}: {b:?}");
        assert!((b.pose.position[1] - 0.5 * SIDE).abs() < 0.01, "{b:?}");
        assert!(speed(&b) < 0.05, "{b:?}");
    }
}

/// What lies on the floor under water comes up when it is lighter than
/// the water (the liquid's film gets under it), and stays when it is
/// heavier.
#[test]
fn a_box_on_the_floor_comes_up_only_when_lighter_than_water() {
    let lying = |density: f32| {
        let on_floor = cube([0.0, 0.5 * SIDE, 0.0], density);
        run(scene(vec![on_floor], pool(), 30), 30)
    };
    let wood = lying(500.0);
    let up = the_box(&wood, 30).pose.position[1];
    println!("wood: {up}");
    assert!(up > LEVEL - 0.5 * SIDE, "{up}");
    let stone = lying(2000.0);
    for frame in [2, 12, 30] {
        let b = the_box(&stone, frame);
        assert!((b.pose.position[1] - 0.5 * SIDE).abs() < 2.0e-3, "{b:?}");
        assert!(speed(&b) < 0.02, "{b:?}");
    }
    // The stone displaces liquid without destroying it.
    let (start, end) = (liquid(&stone, 1).len(), liquid(&stone, 30).len());
    assert!(start - end < start / 100, "{start} to {end}");
}

/// A dam break in a trough with a light box standing in its way, awake or
/// asleep: the wave takes the box along.
#[test]
fn a_wave_carries_a_box_along() {
    for asleep in [false, true] {
        let (lo, hi) = ([-0.5, 0.0, -0.25], [0.5, 0.75, 0.25]);
        let mut d = FlipDesc::new(FlipId(POOL), lo, hi, DX);
        d.fills.push(block_fill(lo, [-0.2, 0.5, 0.25]));
        d.transfer = FlipTransfer::Apic;
        d.reseed = true;
        d.push_bodies = true;
        let (mut b, c) = cube([0.15, 0.5 * SIDE, 0.0], 400.0);
        b.start_asleep = asleep;
        let sim = run(scene(vec![(b, c)], d, 16), 16);
        // The wave reaches the box after a quarter of a second and takes
        // it to the far wall, 0.3 m further.
        let path: Vec<f32> = (1..=16)
            .map(|f| the_box(&sim, f).pose.position[0])
            .collect();
        println!("asleep {asleep}: {path:.3?}");
        assert!((path[4] - 0.15).abs() < 0.01, "asleep {asleep}: {path:?}");
        let furthest = path.iter().copied().fold(0.0, f32::max);
        assert!(furthest > 0.25, "asleep {asleep}: {path:?}");
        // Nothing blew up: it stays in the trough, at a wave's speed.
        for frame in 1..=16 {
            let b = the_box(&sim, frame);
            let p = b.pose.position;
            assert!(
                p[0].abs() < 0.5 && p[1] < 0.75 && p[2].abs() < 0.25,
                "{b:?}"
            );
            assert!(speed(&b) < 4.0, "{frame}: {b:?}");
        }
    }
}

/// The same frames whether stepped in one go, in two, or from a file.
#[test]
fn pushing_frames_are_exact_again_and_resumed() {
    let setup = || scene(vec![cube([0.05, 0.6, 0.0], 400.0)], pool(), 16);
    let straight = run(setup(), 16);
    let mut parts = run(setup(), 7);
    let go = std::sync::atomic::AtomicBool::new(false);
    parts.advance_to(16, &go, |_| {}).unwrap();
    let path = scratch("flip-couple").join("pool.opsim");
    run(setup(), 11).save(&path, 1).unwrap();
    let mut read = Simulation::load(&path, 1, setup()).unwrap();
    read.advance_to(16, &go, |_| {}).unwrap();
    for frame in 1..=16 {
        let one = straight.frame(frame).unwrap().state;
        assert_eq!(one, parts.frame(frame).unwrap().state, "{frame}");
        assert_eq!(one, read.frame(frame).unwrap().state, "{frame}");
    }
    // And the box did get wet.
    assert_ne!(the_box(&straight, 16), {
        let mut dry = setup();
        dry.flips.clear();
        the_box(&run(dry, 16), 16)
    });
}

/// One thread or all of them: the same bits.
#[test]
fn pushing_is_the_same_on_one_thread() {
    let setup = || scene(vec![cube([0.05, 0.6, 0.0], 400.0)], pool(), 8);
    let all = run(setup(), 8);
    let one = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap()
        .install(|| run(setup(), 8));
    for frame in 1..=8 {
        assert_eq!(
            all.frame(frame).unwrap().state,
            one.frame(frame).unwrap().state,
            "{frame}"
        );
    }
}

/// The tank of the wave-basin probe: 0.6 × 0.4 m, water 0.2 m deep,
/// voxels of 15 mm. (The liquid's id seeds its particles; this one
/// showed the bugs below.)
const BASIN_DX: f32 = 0.015;
const BASIN_DEPTH: f32 = 0.2;
const BASIN_LO: Vec3 = [-0.3, 0.0, -0.2];

/// The basin with boxes of 10 cm and these densities dropped into it,
/// 14 cm apart, their bottoms 5 cm above the water (they hit at about
/// 1 m/s); run for `frames`.
fn basin(densities: &[f32], frames: i32) -> Simulation {
    let hi = [0.3, 0.45, 0.2];
    let mut d = FlipDesc::new(FlipId(50), BASIN_LO, hi, BASIN_DX);
    d.fills.push(block_fill(BASIN_LO, [0.3, BASIN_DEPTH, 0.2]));
    d.transfer = FlipTransfer::Apic;
    d.push_bodies = true;
    let boxes = (densities.iter().enumerate())
        .map(|(n, &density)| {
            let id = BodyId(BOX.0 + n as u64);
            let at = [-0.21 + 0.14 * n as f32, BASIN_DEPTH + 0.1, 0.0];
            let mut b = body(id.0, BodyKind::Dynamic, at);
            b.mass = MassSpec::Density(density);
            let shape = ColliderShape::Box {
                half_extents: [BASIN_HALF; 3],
            };
            (b, collider(id, shape))
        })
        .collect();
    run(scene(boxes, d, frames), frames)
}

/// Half a basin box's side, metres.
const BASIN_HALF: f32 = 0.05;
/// A voxel holds about 8 particles; while a box bobs a few hundred may
/// crowd against its face for a moment (the bugs: thousands, for good).
const CROWD: usize = 500;

/// The water keeps its particles and doesn't crowd, and every box floats
/// as deep as its density says, give or take a voxel and the water the
/// boxes raised.
fn assert_afloat(sim: &Simulation, densities: &[f32], frames: &[i32]) {
    let start = liquid(sim, 1).positions.len();
    for &frame in frames {
        let water = liquid(sim, frame);
        let lost = 1.0 - water.positions.len() as f32 / start as f32;
        let crowd = most_in_a_voxel(&water.positions, BASIN_LO, BASIN_DX);
        println!("frame {frame}: lost {lost:.3}, crowd {crowd}");
        assert!(lost < 0.01, "frame {frame}: {lost}");
        assert!(crowd < CROWD, "frame {frame}: {crowd} particles in a voxel");
        for (n, density) in densities.iter().enumerate() {
            let state = sim.frame(frame).unwrap().state;
            let b = state.body(BodyId(BOX.0 + n as u64)).unwrap();
            let deep = BASIN_DEPTH - (b.pose.position[1] - BASIN_HALF);
            let draft = 2.0 * BASIN_HALF * density / 1000.0;
            println!("  {density}: {deep:.3} deep, Archimedes {draft:.3}");
            assert!(
                (deep - draft).abs() < 2.0 * BASIN_DX,
                "frame {frame}, {density}: {deep}"
            );
        }
    }
}

/// A light box dropped into a tank. Bobbing, it used to stack the water
/// it swept up against its faces, hundreds of particles to a voxel, until
/// the tank drained away under it and it sank to the floor.
#[test]
fn a_dropped_box_floats_and_the_water_keeps_its_volume() {
    let densities = [300.0];
    let sim = basin(&densities, 48);
    assert_afloat(&sim, &densities, &[24, 36, 48]);
}

/// Two boxes, one of them tipping onto an edge: the water was told a spin
/// the box didn't have, crowded against its faces and drained away.
#[test]
fn two_dropped_boxes_float_and_the_water_keeps_its_volume() {
    let densities = [300.0, 600.0];
    let sim = basin(&densities, 72);
    assert_afloat(&sim, &densities, &[36, 54, 72]);
}

/// The most particles any voxel of a grid of `dx` from `lo` holds.
fn most_in_a_voxel(points: &[Vec3], lo: Vec3, dx: f32) -> usize {
    let mut count = std::collections::HashMap::new();
    for p in points {
        let cell = [0, 1, 2].map(|a| ((p[a] - lo[a]) / dx).floor() as i32);
        *count.entry(cell).or_insert(0usize) += 1;
    }
    count.into_values().max().unwrap_or(0)
}

/// The basin with boxes of these densities whose bottoms start at
/// `bottom` (metres above the floor), run for `frames`.
fn basin_from(densities: &[f32], bottom: f32, frames: i32) -> Simulation {
    let hi = [0.3, 0.45, 0.2];
    let mut d = FlipDesc::new(FlipId(50), BASIN_LO, hi, BASIN_DX);
    d.fills.push(block_fill(BASIN_LO, [0.3, BASIN_DEPTH, 0.2]));
    d.transfer = FlipTransfer::Apic;
    d.push_bodies = true;
    let boxes = (densities.iter().enumerate())
        .map(|(n, &density)| {
            let id = BodyId(BOX.0 + n as u64);
            let at = [-0.21 + 0.14 * n as f32, bottom + BASIN_HALF, 0.0];
            let mut b = body(id.0, BodyKind::Dynamic, at);
            b.mass = MassSpec::Density(density);
            let shape = ColliderShape::Box {
                half_extents: [BASIN_HALF; 3],
            };
            (b, collider(id, shape))
        })
        .collect();
    run(scene(boxes, d, frames), frames)
}

/// How high the film under a box lying on the floor may hold it, metres.
const FLOOR_FILM: f32 = 1.0e-3;

/// How deep box `n` of the basin is in the water at `frame`.
fn basin_draft(sim: &Simulation, n: u64, frame: i32) -> f32 {
    let state = sim.frame(frame).unwrap().state;
    let b = state.body(BodyId(BOX.0 + n)).unwrap();
    BASIN_DEPTH - (b.pose.position[1] - BASIN_HALF)
}

/// Boxes lighter than water lying on the floor of the basin come up and
/// float. The rigid solver used to pull them down by their whole weight
/// every frame and its floor held them; the liquid could lift a box off
/// only by what its push beat that weight by within the frame, so from
/// about 0.7 of water's density up a box never got far enough off the
/// floor to stay off it.
#[test]
fn a_box_on_the_floor_lighter_than_water_comes_up() {
    let densities = [700.0, 900.0];
    let sim = basin_from(&densities, 0.0, 72);
    for (n, density) in densities.iter().enumerate() {
        let draft = 2.0 * BASIN_HALF * density / 1000.0;
        let deep = basin_draft(&sim, n as u64, 72);
        println!("{density}: {deep:.3} deep, Archimedes {draft:.3}");
        assert!((deep - draft).abs() < 3.0 * BASIN_DX, "{density}: {deep}");
    }
}

/// The same on AVBD.
#[test]
fn a_box_on_the_floor_lighter_than_water_comes_up_on_avbd() {
    use_method(SolverMethod::Avbd);
    let sim = basin_from(&[900.0], 0.0, 72);
    let deep = basin_draft(&sim, 0, 72);
    println!("900: {deep:.3} deep, Archimedes 0.090");
    assert!((deep - 0.09).abs() < 3.0 * BASIN_DX, "{deep}");
}

/// Four boxes dropped in, the third of 900 kg/m³: it plunges to the
/// floor, lands a little tipped and has to come up again. Tipped, only
/// an edge of it touched the floor, and the film under the rest had the
/// pressure of its voxels taken off twice: it stayed down.
#[test]
fn a_dropped_box_that_reaches_the_floor_comes_up_again() {
    let densities = [300.0, 600.0, 900.0, 1200.0];
    let sim = basin_from(&densities, BASIN_DEPTH + 0.05, 96);
    let deep = basin_draft(&sim, 2, 96);
    println!("900: {deep:.3} deep, Archimedes 0.090");
    assert!((deep - 0.09).abs() < 3.0 * BASIN_DX, "{deep}");
    // The heavy one stays down: on the floor, give or take the film
    // under it (a tenth of a millimetre).
    let heavy = basin_draft(&sim, 3, 96);
    assert!(heavy > BASIN_DEPTH - FLOOR_FILM, "{heavy}");
}

/// The water's level: the median over its 1-voxel columns of the highest
/// particle in each.
fn water_level(points: &[Vec3], dx: f32) -> f32 {
    let mut top = std::collections::HashMap::new();
    for p in points {
        let column = ((p[0] / dx).floor() as i32, (p[2] / dx).floor() as i32);
        let t = top.entry(column).or_insert(f32::MIN);
        *t = t.max(p[1]);
    }
    let mut tops: Vec<f32> = top.into_values().collect();
    tops.sort_by(f32::total_cmp);
    tops[tops.len() / 2]
}

/// Three ice cubes bobbing in the basin. Moving through the water they
/// leave voxels with fewer particles behind, and the volume correction
/// only ever pushed particles out of crowded voxels: the water swelled
/// by a centimetre a second and the ice seemed to sink into it.
#[test]
fn bobbing_boxes_do_not_make_the_water_swell() {
    let densities = [800.0, 800.0, 800.0];
    let sim = basin(&densities, 96);
    // 0.6 × 0.4 m of water, raised by the volume of the boxes under it.
    // (The top particles sit a little below the fill's top: measure from
    // where they start.)
    let raised = 3.0 * (2.0 * BASIN_HALF).powi(3) * 0.8 / (0.6 * 0.4);
    let expected = water_level(&liquid(&sim, 1).positions, BASIN_DX) + raised;
    for frame in [48, 72, 96] {
        let level = water_level(&liquid(&sim, frame).positions, BASIN_DX);
        println!("frame {frame}: level {level:.4}, expected {expected:.4}");
        assert!(
            (level - expected).abs() < BASIN_DX,
            "frame {frame}: {level}"
        );
    }
}
