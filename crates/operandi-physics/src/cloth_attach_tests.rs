//! Cloth and rope points attached to bodies (cloth_attach.rs) on both
//! solvers: a crane's rope holds a heavy load at about its length and lets
//! it swing, a rope follows its animated hook, a load pulls a light rope
//! taut, a sheet tied to a box drags it along; attachments are checked;
//! resuming matches.

use std::sync::atomic::AtomicBool;

use crate::cloth_tests::{CLOTH, SECOND, cloth, length, run, scene};
use crate::opsim_tests::scratch;
use crate::test_scenes::*;
use crate::*;

const HOOK: u64 = 10;
const LOAD: u64 = 11;

/// A rope of `n` points hanging `size` metres straight down from `top`.
fn hanging_rope(n: u32, size: f32, top: Vec3) -> ClothDesc {
    let points = (0..n)
        .map(|i| [top[0], top[1] - size * i as f32 / (n - 1) as f32, top[2]])
        .collect();
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, Vec::new());
    desc.lines = (0..n - 1).map(|i| [i, i + 1]).collect();
    desc
}

fn tie(body: u64, points: Vec<u32>) -> ClothAttachment {
    ClothAttachment {
        body: BodyId(body),
        points,
    }
}

fn state(sim: &Simulation, frame: i32, id: u64) -> BodyState {
    *sim.frame(frame).unwrap().state.body(BodyId(id)).unwrap()
}

/// A crane: a 2 m rope from a kinematic hook at 5 m, its lower end tied
/// to the top of a `kg` box (half size 0.25) pushed sideways by `swing`
/// m/s at the start.
fn crane(kg: f32, swing: f32, frames: i32) -> SimSetup {
    let mut desc = hanging_rope(21, 2.0, [0.0, 5.0, 0.0]);
    desc.attachments = vec![tie(HOOK, vec![0]), tie(LOAD, vec![20])];
    let mut setup = scene(desc, frames);
    setup
        .bodies
        .push(body(HOOK, BodyKind::Kinematic, [0.0, 5.0, 0.0]));
    setup.colliders.push(collider(
        BodyId(HOOK),
        ColliderShape::Box {
            half_extents: [0.1; 3],
        },
    ));
    let mut load = body(LOAD, BodyKind::Dynamic, [0.0, 2.75, 0.0]);
    load.mass = MassSpec::Mass(kg);
    load.start_velocity.linear = [swing, 0.0, 0.0];
    load.may_sleep = false;
    setup.bodies.push(load);
    setup.colliders.push(collider(
        BodyId(LOAD),
        ColliderShape::Box {
            half_extents: [0.25; 3],
        },
    ));
    setup
}

/// How far the load's top is from the hook.
fn reach(sim: &Simulation, frame: i32) -> f32 {
    let p = state(sim, frame, LOAD).pose;
    let top = rotate(p.rotation, [0.0, 0.25, 0.0]);
    let top = [
        p.position[0] + top[0],
        p.position[1] + top[1],
        p.position[2] + top[2],
    ];
    length(top, [0.0, 5.0, 0.0])
}

fn rotate(q: Quat, v: Vec3) -> Vec3 {
    let [x, y, z, w] = q;
    let t = [
        2.0 * (y * v[2] - z * v[1]),
        2.0 * (z * v[0] - x * v[2]),
        2.0 * (x * v[1] - y * v[0]),
    ];
    [
        v[0] + w * t[0] + (y * t[2] - z * t[1]),
        v[1] + w * t[1] + (z * t[0] - x * t[2]),
        v[2] + w * t[2] + (x * t[1] - y * t[0]),
    ]
}

both_solvers! {
    fn a_crane_rope_holds_a_heavy_load_at_its_length() {
        let sim = run(crane(20.0, 0.0, 3 * SECOND), 3 * SECOND);
        for frame in [SECOND, 2 * SECOND, 3 * SECOND] {
            let r = reach(&sim, frame);
            assert!((r - 2.0).abs() < 0.1, "within 5 % of 2 m at frame {frame}: {r}");
            // It hangs still, not bouncing off the rope's end every frame.
            let speed = state(&sim, frame, LOAD).velocity.linear[1].abs();
            assert!(speed < 0.05, "hangs still at frame {frame}: {speed} m/s");
        }
        let c = cloth(&sim, 3 * SECOND);
        assert_eq!(c.positions[0], [0.0, 5.0, 0.0], "the hook holds its end");
        // Half a tonne on a rope of about 0.2 kg still hangs at its length.
        let sim = run(crane(500.0, 0.0, SECOND), SECOND);
        let r = reach(&sim, SECOND);
        assert!((r - 2.0).abs() < 0.1, "500 kg within 5 % of 2 m: {r}");
    }

    fn a_load_on_a_crane_rope_swings() {
        let sim = run(crane(20.0, 1.5, 3 * SECOND), 3 * SECOND);
        let xs: Vec<f32> = (1..=3 * SECOND).map(|f| state(&sim, f, LOAD).pose.position[0]).collect();
        let most = xs.iter().copied().fold(f32::MIN, f32::max);
        let least = xs.iter().copied().fold(f32::MAX, f32::min);
        assert!(most > 0.3 && least < -0.3, "swings both ways: {least} .. {most}");
        let r = reach(&sim, 3 * SECOND);
        assert!((r - 2.0).abs() < 0.12, "still about the rope's length: {r}");
    }

    fn a_rope_follows_its_animated_hook() {
        // The hook slides 1 m along X over a second; the rope's top end
        // rides with it, and a light rope (no load) trails behind.
        let mut desc = hanging_rope(11, 1.0, [0.0, 3.0, 0.0]);
        desc.attachments = vec![tie(HOOK, vec![0])];
        let mut setup = scene(desc, SECOND);
        setup.bodies.push(body(HOOK, BodyKind::Kinematic, [0.0, 3.0, 0.0]));
        setup.kinematic_tracks = vec![KinematicTrack {
            body: BodyId(HOOK),
            first_frame: 1,
            poses: (1..=SECOND)
                .map(|f| Pose::at([(f - 1) as f32 / (SECOND - 1) as f32, 3.0, 0.0]))
                .collect(),
        }];
        let sim = run(setup, SECOND);
        let c = cloth(&sim, SECOND);
        assert!(length(c.positions[0], [1.0, 3.0, 0.0]) < 1.0e-4, "on the hook: {:?}", c.positions[0]);
        let end = length(c.positions[10], [1.0, 3.0, 0.0]);
        assert!(end > 0.9 && end < 1.1, "the end hangs about 1 m off the hook: {end}");
    }

    fn a_sheet_tied_to_a_box_pulls_it_along() {
        // A box on the ground with a sheet's edge tied to it; the far
        // edge pinned to a kinematic bar that moves away drags the box.
        let n = 6;
        let mut points = Vec::new();
        for j in 0..n {
            for i in 0..n {
                points.push([0.3 + i as f32 * 0.2, 0.5, -0.5 + j as f32 * 0.2]);
            }
        }
        let mut triangles = Vec::new();
        for j in 0..n - 1 {
            for i in 0..n - 1 {
                let k = j * n + i;
                triangles.push([k, k + 1, k + n]);
                triangles.push([k + 1, k + n + 1, k + n]);
            }
        }
        let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
        desc.mass_per_area = 0.5;
        let near: Vec<u32> = (0..n).map(|j| j * n).collect();
        let far: Vec<u32> = (0..n).map(|j| j * n + n - 1).collect();
        desc.attachments = vec![tie(LOAD, near), tie(HOOK, far)];
        let mut setup = scene(desc, 2 * SECOND);
        let mut b = body(LOAD, BodyKind::Dynamic, [0.0, 0.25, 0.0]);
        b.mass = MassSpec::Mass(5.0);
        setup.bodies.push(b);
        setup.colliders.push(collider(BodyId(LOAD), ColliderShape::Box { half_extents: [0.25; 3] }));
        setup.bodies.push(body(HOOK, BodyKind::Kinematic, [1.3, 0.5, 0.0]));
        setup.kinematic_tracks = vec![KinematicTrack {
            body: BodyId(HOOK),
            first_frame: 1,
            poses: (1..=2 * SECOND)
                .map(|f| Pose::at([1.3 + 2.0 * (f - 1) as f32 / (2 * SECOND) as f32, 0.5, 0.0]))
                .collect(),
        }];
        let sim = run(setup, 2 * SECOND);
        let x = state(&sim, 2 * SECOND, LOAD).pose.position[0];
        assert!(x > 0.8, "dragged after the bar: {x}");
    }

    fn a_resumed_run_with_attachments_carries_on_exactly() {
        let setup = || {
            let mut setup = crane(20.0, 1.0, 60);
            setup.settings.checkpoint_interval = 10;
            setup
        };
        let straight = run(setup(), 60);
        let path = scratch("cloth-attach-resume").join("scene.opsim");
        run(setup(), 30).save(&path, 1).unwrap();
        let mut resumed = Simulation::load(&path, 1, setup()).unwrap();
        resumed.advance_to(60, &AtomicBool::new(false), |_| {}).unwrap();
        for frame in [31, 45, 60] {
            assert_eq!(
                resumed.frame(frame).unwrap().state,
                straight.frame(frame).unwrap().state,
                "frame {frame}"
            );
        }
    }
}

#[test]
fn bad_attachments_are_refused() {
    let mut setup = crane(20.0, 0.0, 10);
    setup.cloths[0].attachments[1].body = BodyId(99);
    let e = setup.validate().unwrap_err().to_string();
    assert!(e.contains("missing body"), "{e}");
    let mut setup = crane(20.0, 0.0, 10);
    setup.cloths[0].attachments[1].points = vec![21];
    let e = setup.validate().unwrap_err().to_string();
    assert!(e.contains("no point 21"), "{e}");
    let mut setup = crane(20.0, 0.0, 10);
    setup.cloths[0].pinned = vec![0];
    let e = setup.validate().unwrap_err().to_string();
    assert!(e.contains("both pinned and attached"), "{e}");
    let mut setup = crane(20.0, 0.0, 10);
    setup.cloths[0].attachments[1].points = vec![0];
    let e = setup.validate().unwrap_err().to_string();
    assert!(e.contains("attached twice"), "{e}");
}

/// A VBD sheet with its corners tied to a falling 1 kg box falls with
/// it. The VBD solve took the tied corners for light points while the
/// pull moved the box as heavy as both: each substep the springs moved
/// the corners far and the box took that as a blow, until both flew off
/// at about 90 m/s within a second.
#[test]
fn a_vbd_sheet_tied_to_a_falling_box_falls_with_it() {
    const BOX: u64 = 10;
    const FRAMES: i32 = 24;
    let (points, triangles) = crate::cloth_tests::grid(9, 1.0, [0.0, 30.0, 0.0], false);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.solver = ClothSolver::VBD;
    desc.attachments = vec![tie(BOX, vec![0, 8, 72, 80])];
    let mut setup = scene(desc, FRAMES);
    let mut gift = body(BOX, BodyKind::Dynamic, [0.0, 29.6, 0.0]);
    gift.mass = MassSpec::Mass(1.0);
    gift.may_sleep = false;
    setup.bodies.push(gift);
    setup.colliders.push(collider(
        BodyId(BOX),
        ColliderShape::Box {
            half_extents: [0.1; 3],
        },
    ));
    let sim = run(setup, FRAMES);
    let free = 9.81 * FRAMES as f32 / 24.0;
    for f in [6, 12, 18, FRAMES] {
        let fall = -state(&sim, f, BOX).velocity.linear[1];
        let sheet = cloth(&sim, f);
        let fastest = (sheet.velocities.iter())
            .map(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt())
            .fold(0.0, f32::max);
        println!("frame {f}: box falls at {fall:.2} m/s, sheet at most {fastest:.2}");
        assert!(fall > 0.0 && fall < 1.1 * free, "frame {f}: box at {fall}");
        assert!(fastest < 2.0 * free, "frame {f}: sheet at {fastest}");
    }
}

/// A 1 m sheet at 30 m with its corners tied to a 1 kg box 0.4 m below,
/// stepped by `solver`, with the sheet's Air Drag `air`: a parachute.
fn parachute(solver: ClothSolver, air: f32) -> SimSetup {
    const BOX: u64 = 10;
    let (points, triangles) = crate::cloth_tests::grid(9, 1.0, [0.0, 30.0, 0.0], false);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.solver = solver;
    desc.drag_normal = air;
    desc.attachments = vec![tie(BOX, vec![0, 8, 72, 80])];
    let mut setup = scene(desc, SECOND + 1);
    let mut gift = body(BOX, BodyKind::Dynamic, [0.0, 29.6, 0.0]);
    gift.mass = MassSpec::Mass(1.0);
    gift.may_sleep = false;
    setup.bodies.push(gift);
    setup.colliders.push(collider(
        BodyId(BOX),
        ColliderShape::Box {
            half_extents: [0.1; 3],
        },
    ));
    setup
}

/// How fast the parachute's box falls at frame 1 and `SECOND` frames
/// later, and how many seconds that is.
fn falls(solver: ClothSolver, air: f32) -> (f32, f32, f32) {
    let setup = parachute(solver, air);
    let seconds = SECOND as f32 / setup.settings.frame_rate.fps() as f32;
    let sim = run(setup, SECOND + 1);
    let fall = |f| -state(&sim, f, 10).velocity.linear[1];
    (fall(1), fall(SECOND + 1), seconds)
}

both_solvers! {
    fn a_box_under_a_sheet_falls_freely_in_no_air() {
        // The tie gave the box a small lift every substep: it fell 0.2 m/s
        // slow after a second, and the sheet sank onto it. (VBD's implicit
        // steps still take a few cm/s off.)
        for solver in [ClothSolver::Xpbd, ClothSolver::VBD] {
            let (start, fall, seconds) = falls(solver, 0.0);
            let free = start + 9.81 * seconds;
            assert!((fall - free).abs() < 0.01 * free, "{solver:?}: falls at {fall} m/s, free {free}");
        }
    }

    fn a_sheet_in_the_air_brakes_the_box_tied_under_it() {
        // Sheet and box (1.2 kg) sink towards their weight over the Air
        // Drag (area 1 m²), as a body under linear drag does. The tie used
        // to pass on a hundredth of the drag: each corner was taken alone,
        // and the box's turn swallowed its pull.
        const MASS: f32 = 1.2;
        for solver in [ClothSolver::Xpbd, ClothSolver::VBD] {
            for air in [2.5, 10.0] {
                let (start, fall, seconds) = falls(solver, air);
                let terminal = MASS * 9.81 / air;
                let expected = terminal + (start - terminal) * (-air * seconds / MASS).exp();
                assert!(
                    (fall - expected).abs() < 0.1 * expected,
                    "{solver:?}, Air Drag {air}: falls at {fall} m/s, drag allows {expected}"
                );
            }
        }
    }
}

const GIFT: u64 = 12;

/// A parachute built as in the app: a 13 × 13 canopy 1.2 m wide at 3.2 m
/// (0.1 kg/m², Air Drag 10) with four 1.2 cm ribbons of 8 quads from its
/// corners down to the top corners of a 1 kg box (0.25 m) at 2.3 m. The
/// ribbon points weigh about 0.06 g, two thousandths of the box's share.
/// Also each ribbon's (top, bottom) point and rest length.
fn ribbon_chute(solver: ClothSolver) -> (SimSetup, Vec<(usize, usize, f32)>) {
    const N: u32 = 13;
    let (mut points, mut triangles) = crate::cloth_tests::grid(N, 1.2, [0.0, 3.2, 0.0], false);
    let (half, top_of_box, wide) = (0.125, 2.425, 0.012);
    let mut ribbons = Vec::new();
    let mut tied = Vec::new();
    for (corner, side) in [
        (0, [-1.0, -1.0]),
        (N - 1, [1.0, -1.0]),
        (N * (N - 1), [-1.0, 1.0]),
        (N * N - 1, [1.0, 1.0]),
    ] {
        let from = points[corner as usize];
        let to = [side[0] * half, top_of_box, side[1] * half];
        let at = |t: f32| [0, 1, 2].map(|k| from[k] + (to[k] - from[k]) * t);
        let beside = |p: Vec3| [p[0] - side[0] * wide, p[1], p[2]];
        points.push(beside(from));
        let (mut left, mut right) = (corner, points.len() as u32 - 1);
        for step in 1..=8 {
            let p = at(step as f32 / 8.0);
            points.push(p);
            points.push(beside(p));
            let (l, r) = (points.len() as u32 - 2, points.len() as u32 - 1);
            triangles.push([left, right, r]);
            triangles.push([left, r, l]);
            (left, right) = (l, r);
        }
        ribbons.push((corner as usize, left as usize, length(from, to)));
        tied.extend([left, right]);
    }
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.solver = solver;
    desc.mass_per_area = 0.1;
    desc.drag_normal = 10.0;
    desc.push_bodies = true;
    desc.attachments = vec![tie(GIFT, tied)];
    let mut setup = scene(desc, SECOND);
    let mut gift = body(GIFT, BodyKind::Dynamic, [0.0, 2.3, 0.0]);
    gift.mass = MassSpec::Mass(1.0);
    gift.may_sleep = false;
    setup.bodies.push(gift);
    setup.colliders.push(collider(
        BodyId(GIFT),
        ColliderShape::Box {
            half_extents: [half; 3],
        },
    ));
    (setup, ribbons)
}

both_solvers! {
    fn light_ribbons_keep_their_length_under_a_heavy_box() {
        // Each ribbon spring passed a point two thousandths of the box's
        // share a sliver of the pull per substep: the ribbons stretched by
        // a quarter (in the app to more than double), the canopy stayed up
        // and the box fell nearly freely. (Before the box lands at frame 23.)
        for solver in [ClothSolver::Xpbd, ClothSolver::VBD] {
            let (setup, ribbons) = ribbon_chute(solver);
            let sim = run(setup, 20);
            for frame in [5, 10, 15, 20] {
                let at = cloth(&sim, frame).positions;
                for &(top, bottom, rest) in &ribbons {
                    let stretch = length(at[top], at[bottom]) / rest;
                    assert!(stretch < 1.03, "{solver:?}, frame {frame}: a ribbon is {stretch} × its length");
                }
            }
        }
    }

    fn vbd_points_tied_to_a_box_stay_on_it() {
        // VBD's contacts pushed tied points off the box they sit on, and
        // the box followed them up: it flew 30 m high or turned NaN.
        let (setup, _) = ribbon_chute(ClothSolver::VBD);
        let sim = run(setup, 20);
        for frame in 1..=20 {
            let y = state(&sim, frame, GIFT).pose.position[1];
            assert!(y.is_finite() && y <= 2.3 + 1.0e-3, "frame {frame}: the box is at {y} m");
        }
    }
}

/// A leaf as one grows round a lettuce core: `size` long, standing up
/// from `y` 3.5 cm out from the core's axis, narrow at its root (its first
/// row, tied to the core) and widest two thirds up, cupped across.
fn lettuce_leaf(id: u64, y: f32, size: f32) -> ClothDesc {
    let (nx, ny) = (7usize, 11usize);
    let mut points = Vec::new();
    for j in 0..ny {
        let v = j as f32 / (ny - 1) as f32;
        let width = size * 0.8 * (0.25 + (v * std::f32::consts::PI * 0.8).sin());
        for i in 0..nx {
            let x = (i as f32 / (nx - 1) as f32 - 0.5) * width;
            points.push([x, y + v * size, 0.035 + 1.2 * x * x / size]);
        }
    }
    let mut triangles = Vec::new();
    for j in 0..ny - 1 {
        for i in 0..nx - 1 {
            let a = (j * nx + i) as u32;
            let (b, c, d) = (a + 1, a + nx as u32, a + nx as u32 + 1);
            triangles.push([a, b, c]);
            triangles.push([b, d, c]);
        }
    }
    let mut desc = ClothDesc::new(ClothId(id), points, triangles);
    desc.mass_per_area = 0.25;
    desc.thickness = 0.002;
    desc.attachments = vec![tie(LOAD, (0..nx as u32).collect())];
    desc
}

/// A strip of cloth `nx` × `ny` points standing up from `base`, `size`
/// long, leaning out along `dir` (x, z); its first row is its base.
fn leaf(id: u64, base: Vec3, dir: [f32; 2], size: f32) -> ClothDesc {
    let (nx, ny) = (5usize, 9usize);
    let width = 0.5 * size;
    let points = (0..nx * ny)
        .map(|p| {
            let (u, v) = (
                (p % nx) as f32 / (nx - 1) as f32 - 0.5,
                (p / nx) as f32 / (ny - 1) as f32,
            );
            let out = 0.5 * v * size;
            [
                base[0] + dir[0] * out - dir[1] * u * width,
                base[1] + v * size,
                base[2] + dir[1] * out + dir[0] * u * width,
            ]
        })
        .collect();
    let mut triangles = Vec::new();
    for j in 0..ny - 1 {
        for i in 0..nx - 1 {
            let a = (j * nx + i) as u32;
            let (b, c, d) = (a + 1, a + nx as u32, a + nx as u32 + 1);
            triangles.push([a, c, b]);
            triangles.push([b, c, d]);
        }
    }
    let mut desc = ClothDesc::new(ClothId(id), points, triangles);
    desc.mass_per_area = 0.25;
    desc.collide = false;
    // No air, so nothing but the attachment holds a leaf back.
    desc.damping = 0.0;
    desc.drag_normal = 0.0;
    desc.drag_tangent = 0.0;
    desc.attachments = vec![tie(LOAD, (0..nx as u32).collect())];
    desc
}

both_solvers! {
    fn leaves_tied_to_one_falling_core_fall_with_it() {
        // A lettuce: light leaves tied to a small dynamic core. In free
        // fall nothing pulls them apart, so they keep falling with it.
        let frames = 16;
        let drop = 3.0;
        let mut setup = scene(leaf(CLOTH, [0.0, drop, 0.0], [1.0, 0.0], 0.12), frames);
        setup.cloths.push(leaf(CLOTH + 1, [0.0, drop, 0.0], [-1.0, 0.0], 0.12));
        let mut core = body(LOAD, BodyKind::Dynamic, [0.0, drop, 0.0]);
        core.mass = MassSpec::Density(900.0);
        core.may_sleep = false;
        setup.bodies.push(core);
        setup.colliders.push(collider(BodyId(LOAD), ColliderShape::Sphere { radius: 0.03 }));
        let sim = run(setup, frames);
        for frame in [4, 8, frames] {
            let v = state(&sim, frame, LOAD).velocity.linear;
            let all = &sim.frame(frame).unwrap().state.cloths;
            let off = (all.iter().flat_map(|c| c.velocities.iter()))
                .map(|p| length(*p, v))
                .fold(0.0f32, f32::max);
            let fall = (frame - 1) as f32 / SECOND as f32 * 9.81;
            println!("frame {frame}: core falls at {:.2} m/s (free fall {fall:.2}), leaves off it by {off:.3} m/s", -v[1]);
            assert!(off < 0.2, "frame {frame}: a leaf moves {off} m/s off the core");
            assert!((-v[1] - fall).abs() < 0.3, "frame {frame}: the core falls at {} m/s", -v[1]);
        }
    }
}

both_solvers! {
    fn leaves_touching_their_core_dont_push_it_away() {
        // The same lettuce with Push Bodies and collisions on: the leaves
        // grow from the same spot inside the core, so their roots start
        // inside it and inside each other. Neither the core nor the other
        // leaf may push them off.
        let frames = 16;
        let drop = 3.0;
        let touching = |id, dir| {
            let mut leaf = leaf(id, [0.0, drop, 0.0], dir, 0.12);
            leaf.collide = true;
            leaf.push_bodies = true;
            leaf
        };
        let mut setup = scene(touching(CLOTH, [1.0, 0.0]), frames);
        setup.cloths.push(touching(CLOTH + 1, [-1.0, 0.0]));
        let mut core = body(LOAD, BodyKind::Dynamic, [0.0, drop, 0.0]);
        core.mass = MassSpec::Density(900.0);
        core.may_sleep = false;
        setup.bodies.push(core);
        setup.colliders.push(collider(BodyId(LOAD), ColliderShape::Sphere { radius: 0.03 }));
        let sim = run(setup, frames);
        for frame in [2, 4, 8, frames] {
            let v = state(&sim, frame, LOAD).velocity.linear;
            let all = &sim.frame(frame).unwrap().state.cloths;
            let off = (all.iter().flat_map(|c| c.velocities.iter()))
                .map(|p| length(*p, v))
                .fold(0.0f32, f32::max);
            let fall = (frame - 1) as f32 / SECOND as f32 * 9.81;
            println!("frame {frame}: core falls at {:.2} m/s (free fall {fall:.2}), leaves off it by {off:.3} m/s", -v[1]);
            assert!(off < 0.2, "frame {frame}: a leaf moves {off} m/s off the core");
            assert!((-v[1] - fall).abs() < 0.3, "frame {frame}: the core falls at {} m/s", -v[1]);
        }
    }
}

both_solvers! {
    fn a_lettuce_lands_and_settles() {
        // Ten leaves round a core dropped 0.8 m land and stay down.
        let frames = 36;
        let drop = 0.8;
        let mut setup = scene(leaf(CLOTH, [0.0, drop, 0.0], [1.0, 0.0], 0.12), frames);
        setup.cloths.clear();
        for n in 0..10 {
            let a = n as f32 * 2.399 + 0.3;
            let mut leaf = leaf(CLOTH + n, [0.0, drop - 0.02, 0.0], [a.cos(), a.sin()], 0.12);
            leaf.collide = true;
            leaf.thickness = 0.002;
            setup.cloths.push(leaf);
        }
        let mut core = body(LOAD, BodyKind::Dynamic, [0.0, drop, 0.0]);
        core.mass = MassSpec::Density(900.0);
        setup.bodies.push(core);
        setup.colliders.push(collider(BodyId(LOAD), ColliderShape::Sphere { radius: 0.03 }));
        let sim = run(setup, frames);
        for frame in [18, 24, frames] {
            let core = state(&sim, frame, LOAD);
            let all = &sim.frame(frame).unwrap().state.cloths;
            let fastest = (all.iter().flat_map(|c| c.velocities.iter()))
                .map(|p| length(*p, [0.0; 3]))
                .fold(0.0f32, f32::max);
            let y = core.pose.position[1];
            println!("frame {frame}: core at {y:.3} m, fastest leaf point {fastest:.2} m/s");
            // Each leaf moved the core as if it hung there alone: they
            // all corrected the same sag and threw it 70 m up.
            assert!((0.0..0.1).contains(&y), "frame {frame}: the core is at {y} m");
            assert!(fastest < 8.0, "frame {frame}: a leaf moves {fastest} m/s");
        }
    }
}

both_solvers! {
    fn a_rope_tied_to_a_ball_drapes_over_it_instead_of_through_it() {
        // A rope rooted on top of a ball and laid out sideways: it falls
        // and drapes over the ball. Only its root starts on the ball, so
        // the rest of the rope still meets it. Before, a cloth tied to a
        // body didn't meet it at all, and hair rooted on a head swung
        // through the head.
        let centre = [0.0, 1.0, 0.0];
        let r = 0.1;
        let points: Vec<Vec3> = (0..=20)
            .map(|i| [0.15 * i as f32 / 20.0, centre[1] + r + 0.002, 0.0])
            .collect();
        let mut desc = ClothDesc::new(ClothId(CLOTH), points, Vec::new());
        desc.lines = (0..20).map(|i| [i, i + 1]).collect();
        desc.thickness = 0.002;
        desc.attachments = vec![tie(HOOK, vec![0])];
        let mut setup = scene(desc, SECOND);
        setup.bodies.push(body(HOOK, BodyKind::Static, centre));
        setup.colliders.push(collider(BodyId(HOOK), ColliderShape::Sphere { radius: r }));
        let sim = run(setup, SECOND);
        let p = cloth(&sim, SECOND).positions;
        let inside = p.iter().filter(|q| length(**q, centre) < r - 0.001).count();
        let lowest = p.iter().map(|q| q[1]).fold(f32::MAX, f32::min);
        assert_eq!(inside, 0, "no point goes into the ball: {p:?}");
        assert!(lowest < centre[1] + 0.05, "the rope drapes down the ball's side: {lowest}");
    }
}

both_solvers! {
    fn a_leaf_tied_near_a_cores_centre_lets_it_land_and_rest() {
        // One light leaf tied a centimetre or two from the centre of a
        // small core dropped on the floor. The core turned exactly as the
        // leaf's roots moved off it, so it turned with their rounding
        // noise, spun up and hopped off the floor again and again.
        let frames = 72;
        let drop = 0.8;
        let mut setup = scene(lettuce_leaf(CLOTH, drop - 0.02, 0.14), frames);
        let mut core = body(LOAD, BodyKind::Dynamic, [0.0, drop, 0.0]);
        core.mass = MassSpec::Density(900.0);
        core.may_sleep = false;
        setup.bodies.push(core);
        setup.colliders.push(collider(BodyId(LOAD), ColliderShape::Sphere { radius: 0.03 }));
        let sim = run(setup, frames);
        let (mut high, mut spin) = (0.0f32, 0.0f32);
        for frame in 24..=frames {
            let core = state(&sim, frame, LOAD);
            high = high.max(core.pose.position[1]);
            spin = spin.max(length(core.velocity.angular, [0.0; 3]));
        }
        println!("after landing: core at most {high:.3} m up, spinning at most {spin:.2} rad/s");
        assert!(high < 0.05, "the core hopped up to {high} m");
        assert!(spin < 3.0, "the core spun at {spin} rad/s");
    }
}

both_solvers! {
    fn a_core_on_the_floor_keeps_its_leaves_above_it() {
        // Ten cupped leaves tied to a small core that lands on the floor
        // and rests there on some of them. The core was met after the
        // floor, so it pushed its own leaves up to 15 mm down through it.
        let frames = 60;
        let drop = 0.8;
        let mut setup = scene(lettuce_leaf(CLOTH, drop, 0.14), frames);
        setup.cloths.clear();
        for n in 0..10u8 {
            let mut leaf = lettuce_leaf(CLOTH + u64::from(n), 0.0, 0.14);
            let (sin, cos) = (f32::from(n) * 2.399 + 0.3).sin_cos();
            for p in &mut leaf.points {
                // Tipped out from the core, then turned to its own side.
                let (y, z) = (0.76 * p[1] - 0.64 * p[2], 0.64 * p[1] + 0.76 * p[2]);
                *p = [cos * p[0] + sin * z, y + drop - 0.02, cos * z - sin * p[0]];
            }
            leaf.self_collide = true;
            leaf.bend_compliance = 2.0e-3;
            setup.cloths.push(leaf);
        }
        let mut core = body(LOAD, BodyKind::Dynamic, [0.0, drop, 0.0]);
        core.mass = MassSpec::Density(900.0);
        setup.bodies.push(core);
        setup.colliders.push(collider(BodyId(LOAD), ColliderShape::Sphere { radius: 0.03 }));
        let sim = run(setup, frames);
        let lowest = (1..=frames)
            .flat_map(|f| sim.frame(f).unwrap().state.cloths.clone())
            .flat_map(|c| c.positions)
            .map(|p| p[1])
            .fold(f32::MAX, f32::min);
        println!("lowest leaf point {:.1} mm", lowest * 1000.0);
        assert!(lowest > -0.001, "a leaf went {lowest} m into the floor");
    }
}
