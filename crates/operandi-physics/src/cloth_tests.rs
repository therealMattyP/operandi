//! Cloth (stage 6): hanging from pins, draping on a body, pressure,
//! tethers, the strain limit, pins that move, determinism, resume and the
//! cache file.

use std::sync::atomic::AtomicBool;

use crate::opsim_tests::scratch;
use crate::test_scenes::*;
use crate::*;

pub(crate) const CLOTH: u64 = 300;
pub(crate) const SECOND: i32 = 25;

pub(crate) fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

pub(crate) fn cloth(sim: &Simulation, frame: i32) -> ClothFrame {
    sim.frame(frame)
        .unwrap()
        .state
        .cloths
        .iter()
        .find(|c| c.cloth.0 == CLOTH)
        .unwrap()
        .clone()
}

/// A flat square of `n` × `n` points, `size` metres wide, centred on
/// `centre`, in the XZ plane (`vertical`: the XY plane instead).
pub(crate) fn grid(n: u32, size: f32, centre: Vec3, vertical: bool) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let mut points = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let u = size * (i as f32 / (n - 1) as f32 - 0.5);
            let v = size * (j as f32 / (n - 1) as f32 - 0.5);
            points.push(if vertical {
                [centre[0] + u, centre[1] - v, centre[2]]
            } else {
                [centre[0] + u, centre[1], centre[2] + v]
            });
        }
    }
    let mut triangles = Vec::new();
    for j in 0..n - 1 {
        for i in 0..n - 1 {
            let a = j * n + i;
            let (b, c, d) = (a + 1, a + n, a + n + 1);
            triangles.push([a, c, b]);
            triangles.push([b, c, d]);
        }
    }
    (points, triangles)
}

/// A scene with a ground and one cloth.
pub(crate) fn scene(desc: ClothDesc, frames: i32) -> SimSetup {
    let (ground, ground_collider) = ground();
    SimSetup {
        settings: settings(frames),
        bodies: vec![ground],
        colliders: vec![ground_collider],
        kinematic_tracks: Vec::new(),
        constraint_tracks: Vec::new(),
        constraints: Vec::new(),
        flips: Vec::new(),
        forces: Vec::new(),
        goals: Vec::new(),
        hook_key: None,
        shape_hook_key: None,
        particles: Vec::new(),
        cloths: vec![desc],
        mpms: Vec::new(),
        smokes: Vec::new(),
        whitewaters: Vec::new(),
        worlds: Vec::new(),
        rules: Vec::new(),
    }
}

/// A 1 m curtain hanging from its two top corners at y = 2.
fn curtain() -> ClothDesc {
    let n = 12;
    let (points, triangles) = grid(n, 1.0, [0.0, 2.0, 0.0], true);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.pinned = vec![0, n - 1];
    desc
}

pub(crate) fn length(a: Vec3, b: Vec3) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

pub(crate) fn volume(points: &[Vec3], triangles: &[[u32; 3]]) -> f32 {
    triangles
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| points[i as usize]);
            let cross = [
                b[1] * c[2] - b[2] * c[1],
                b[2] * c[0] - b[0] * c[2],
                b[0] * c[1] - b[1] * c[0],
            ];
            a[0] * cross[0] + a[1] * cross[1] + a[2] * cross[2]
        })
        .sum::<f32>()
        / 6.0
}

/// A closed cube of side `size` around `centre`, its triangles facing out.
pub(crate) fn cube(size: f32, centre: Vec3) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let h = size / 2.0;
    let points = (0..8)
        .map(|i| {
            [
                centre[0] + if i & 1 == 0 { -h } else { h },
                centre[1] + if i & 2 == 0 { -h } else { h },
                centre[2] + if i & 4 == 0 { -h } else { h },
            ]
        })
        .collect();
    let quads = [
        [0, 2, 3, 1], // -z
        [4, 5, 7, 6], // +z
        [0, 1, 5, 4], // -y
        [2, 6, 7, 3], // +y
        [0, 4, 6, 2], // -x
        [1, 3, 7, 5], // +x
    ];
    let triangles = quads
        .iter()
        .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
        .collect();
    (points, triangles)
}

#[test]
fn the_start_frame_is_the_rest_shape_at_rest() {
    let desc = curtain();
    let sim = run(scene(desc.clone(), 3), 1);
    let start = cloth(&sim, 1);
    assert_eq!(start.positions, desc.points);
    assert!(start.velocities.iter().all(|v| *v == [0.0; 3]));
}

#[test]
fn a_curtain_hangs_from_its_pins_without_stretching_much() {
    let desc = curtain();
    let sim = run(scene(desc.clone(), 2 * SECOND), 2 * SECOND);
    let c = cloth(&sim, 2 * SECOND);
    for &p in &desc.pinned {
        assert_eq!(c.positions[p as usize], desc.points[p as usize], "pin {p}");
    }
    // The free bottom corners dropped and swung in under the pins.
    let n = 12usize;
    let bottom = c.positions[n * n - 1];
    assert!(bottom[1] < 1.6, "{bottom:?}");
    assert!(c.positions.iter().all(|p| p[1] > 0.0), "above the ground");
    // No edge grew by more than a few percent.
    for j in 0..n {
        for i in 0..n - 1 {
            let (a, b) = (j * n + i, j * n + i + 1);
            let rest = length(desc.points[a], desc.points[b]);
            let now = length(c.positions[a], c.positions[b]);
            assert!(now < rest * 1.1, "edge {a}-{b}: {now} vs {rest}");
        }
    }
}

#[test]
fn tethers_and_the_strain_limit_keep_points_near_their_pins() {
    let mut loose = curtain();
    loose.stretch_compliance = 0.02;
    let mut held = loose.clone();
    held.tethers = true;
    held.strain_limit = Some(0.05);
    let frames = SECOND;
    let sag = |desc: ClothDesc| {
        let sim = run(scene(desc, frames), frames);
        cloth(&sim, frames).positions[143][1]
    };
    let (loose_y, held_y) = (sag(loose.clone()), sag(held.clone()));
    assert!(held_y > loose_y + 0.01, "held {held_y}, loose {loose_y}");
    // A tethered point is never further from its pin than along the cloth.
    let sim = run(scene(held.clone(), frames), frames);
    let c = cloth(&sim, frames);
    let pin = held.points[11];
    let along = length(held.points[143], pin);
    assert!(length(c.positions[143], c.positions[11]) <= along * 1.06);
}

both_solvers! {
    fn a_cloth_drapes_over_a_box_and_stays_on_top() {
        let n = 16;
        let (points, triangles) = grid(n, 1.6, [0.0, 1.0, 0.0], false);
        let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
        desc.thickness = 0.02;
        let mut setup = scene(desc, 2 * SECOND);
        setup.bodies.push(body(2, BodyKind::Static, [0.0, 0.25, 0.0]));
        setup.colliders.push(collider(
            BodyId(2),
            ColliderShape::Box { half_extents: [0.3, 0.25, 0.3] },
        ));
        let sim = run(setup, 2 * SECOND);
        let c = cloth(&sim, 2 * SECOND);
        // Points over the box's top rest on it; the rest hang down its sides.
        let mut on_top = 0;
        for p in &c.positions {
            if p[0].abs() < 0.25 && p[2].abs() < 0.25 {
                assert!(p[1] > 0.5, "inside the box: {p:?}");
                assert!(p[1] < 0.6, "floating: {p:?}");
                on_top += 1;
            }
            assert!(p[1] > -0.01, "below the ground: {p:?}");
        }
        assert!(on_top > 10);
        let lowest = c.positions.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
        assert!(lowest < 0.45, "the corners hang down: {lowest}");
    }
}

#[test]
fn pressure_inflates_a_closed_cloth() {
    let (points, triangles) = cube(0.5, [0.0, 1.0, 0.0]);
    let start = volume(&points, &triangles);
    assert!(start > 0.0, "the cube's triangles face out");
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles.clone());
    desc.gravity_scale = 0.0;
    desc.pressure = Some(1.5);
    desc.stretch_compliance = 1.0e-2;
    let sim = run(scene(desc, SECOND), SECOND);
    let now = volume(&cloth(&sim, SECOND).positions, &triangles);
    assert!(now > start * 1.2, "{now} vs {start}");
}

#[test]
fn pins_follow_their_moving_frame() {
    let mut desc = curtain();
    desc.track_first_frame = 1;
    desc.track = (0..=SECOND)
        .map(|f| Pose::at([f as f32 * 0.04, 0.0, 0.0]))
        .collect();
    let sim = run(scene(desc.clone(), SECOND), SECOND);
    let c = cloth(&sim, SECOND);
    let moved = (SECOND - 1) as f32 * 0.04;
    for &p in &desc.pinned {
        let want = desc.points[p as usize][0] + moved;
        assert!(
            (c.positions[p as usize][0] - want).abs() < 1.0e-4,
            "pin {p}"
        );
    }
    for f in (1..=SECOND).step_by(3) {
        let c = cloth(&sim, f);
        println!(
            "f{f} lag {}",
            desc.points[143][0] + (f - 1) as f32 * 0.04 - c.positions[143][0]
        );
    }
    // The cloth trails behind its pins as they set off. (Later its bottom
    // swings to and fro about them, a little behind or ahead.)
    let set_off = cloth(&sim, 2);
    let bottom = 132..144;
    let lag: f32 = (bottom.clone())
        .map(|p| desc.points[p][0] + 0.04 - set_off.positions[p][0])
        .sum::<f32>()
        / bottom.len() as f32;
    assert!(lag > 0.01, "the bottom row trails by {lag}");
}

#[test]
fn a_force_naming_the_cloth_pushes_it() {
    let mut desc = curtain();
    desc.drag_normal = 0.0;
    desc.drag_tangent = 0.0;
    let still = run(scene(desc.clone(), SECOND), SECOND);
    let mut setup = scene(desc, SECOND);
    setup.forces.push(ForceDesc {
        by_value: None,
        id: ForceId(400),
        kind: ForceKind::Directional,
        // The axis (local +Y) turned to +Z.
        frame: Pose {
            position: [0.0; 3],
            rotation: [
                std::f32::consts::FRAC_1_SQRT_2,
                0.0,
                0.0,
                std::f32::consts::FRAC_1_SQRT_2,
            ],
        },
        strength: 5.0,
        per_mass: true,
        falloff: None,
        bodies: Some(vec![BodyId(CLOTH)]),
        track: None,
        surface: None,
    });
    let blown = run(setup, SECOND);
    let z = |sim: &Simulation| cloth(sim, SECOND).positions[143][2];
    assert!(
        z(&blown) > z(&still) + 0.1,
        "{} vs {}",
        z(&blown),
        z(&still)
    );
}

#[test]
fn self_collision_keeps_a_folding_cloth_apart() {
    // Two layers 2 cm apart falling flat onto the ground.
    let (mut points, mut triangles) = grid(8, 0.5, [0.0, 0.3, 0.0], false);
    let (upper, upper_triangles) = grid(8, 0.5, [0.0, 0.32, 0.0], false);
    let offset = points.len() as u32;
    points.extend(upper);
    triangles.extend(upper_triangles.iter().map(|t| t.map(|i| i + offset)));
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.self_collide = true;
    desc.thickness = 0.01;
    let sim = run(scene(desc, SECOND), SECOND);
    let c = cloth(&sim, SECOND);
    for i in 0..offset as usize {
        let gap = c.positions[i + offset as usize][1] - c.positions[i][1];
        assert!(
            gap > 0.012,
            "point {i}: the layers passed through, gap {gap}"
        );
    }
}

#[test]
fn bad_cloth_is_refused() {
    let mut desc = curtain();
    desc.pinned = vec![5, 2];
    assert!(
        Simulation::new(scene(desc, 3)).is_err(),
        "pins out of order"
    );
    let mut desc = curtain();
    desc.triangles.push([0, 0, 1]);
    assert!(
        Simulation::new(scene(desc, 3)).is_err(),
        "a degenerate triangle"
    );
    let mut desc = curtain();
    desc.id = ClothId(GROUND_ID.0);
    assert!(Simulation::new(scene(desc, 3)).is_err(), "a body's id");
    let mut desc = curtain();
    desc.substeps = 0;
    assert!(Simulation::new(scene(desc, 3)).is_err(), "no substeps");
}

#[test]
fn the_same_cloth_gives_the_same_frames_and_a_resume_matches() {
    let mut desc = curtain();
    desc.self_collide = true;
    desc.tethers = true;
    let setup = scene(desc, 2 * SECOND);
    let straight = run(setup.clone(), 2 * SECOND);
    let again = run(setup.clone(), 2 * SECOND);
    let mut half = Simulation::new(setup.clone()).unwrap();
    half.advance_to(SECOND, &AtomicBool::new(false), |_| {})
        .unwrap();
    let path = scratch("cloth-resume").join("c.opsim");
    half.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, setup).unwrap();
    assert_eq!(
        cloth(&loaded, SECOND),
        cloth(&half, SECOND),
        "the file keeps the cloth"
    );
    loaded
        .advance_to(2 * SECOND, &AtomicBool::new(false), |_| {})
        .unwrap();
    for f in [SECOND, SECOND + 7, 2 * SECOND] {
        let a = cloth(&straight, f);
        assert_eq!(a, cloth(&again, f), "frame {f}");
        assert_eq!(a, cloth(&loaded, f), "frame {f} after a resume");
    }
}

/// A cache whose cloth has fewer points than the setup (damaged) is
/// refused on resume, not a panic on the pins (review of #862).
#[test]
fn a_damaged_cloth_cache_is_refused_on_resume() {
    let setup = scene(curtain(), SECOND);
    let mut half = Simulation::new(setup.clone()).unwrap();
    // Past the checkpoint at frame 11, so a resume restores from it.
    half.advance_to(15, &AtomicBool::new(false), |_| {})
        .unwrap();
    let mut damaged = Simulation::new(setup).unwrap();
    damaged.cache = half.cache.clone();
    for f in damaged.cache.frames.values_mut() {
        for c in &mut f.solved_mut().state.cloths {
            c.positions.truncate(3);
            c.velocities.truncate(3);
        }
    }
    let done = damaged.advance_to(SECOND, &AtomicBool::new(false), |_| {});
    let error = done.expect_err("a damaged cache is refused").to_string();
    assert!(error.contains("doesn't match"), "{error}");
}

/// The largest speed of a point of a free sheet off the sheet's mean,
/// after a second of free fall (no ground, no air).
fn shake_in_free_fall(vertical: bool, edit: impl Fn(&mut ClothDesc)) -> f32 {
    let (points, triangles) = grid(25, 1.0, [0.0, 3.0, 0.0], vertical);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.collide = false;
    desc.drag_normal = 0.0;
    desc.drag_tangent = 0.0;
    edit(&mut desc);
    let sim = run(scene(desc, SECOND), SECOND);
    let v = cloth(&sim, SECOND).velocities;
    let mean = v
        .iter()
        .fold([0.0; 3], |m, p| [m[0] + p[0], m[1] + p[1], m[2] + p[2]]);
    let mean = mean.map(|s| s / v.len() as f32);
    let off = |p: &Vec3| (0..3).map(|k| (p[k] - mean[k]).powi(2)).sum::<f32>().sqrt();
    v.iter().map(off).fold(0.0, f32::max)
}

type Edit = fn(&mut ClothDesc);

#[test]
fn a_falling_sheet_keeps_still_within_itself() {
    // Gravity moves every point alike: nothing in the sheet should move.
    // Float rounding seeds a vertical sheet with a little noise, which
    // a one-way spring sweep blew up to 18 m/s (61 m/s at 80 substeps).
    let cases: [(&str, bool, Edit); 4] = [
        ("vertical", true, |_| {}),
        ("vertical, 80 substeps", true, |d| d.substeps = 80),
        ("vertical, soft stretch", true, |d| {
            d.stretch_compliance = 1.0e-4
        }),
        ("flat", false, |_| {}),
    ];
    for (name, vertical, edit) in cases {
        let shake = shake_in_free_fall(vertical, edit);
        assert!(
            shake < 0.01,
            "{name}: a point moves {shake} m/s off the sheet"
        );
    }
}
