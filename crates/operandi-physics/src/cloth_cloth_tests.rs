//! Two cloths meet (`cloth_cloth.rs`).

use crate::cloth_tests::{CLOTH, cloth, grid, run, scene};
use crate::rules::{RuleDesc, RuleTarget};
use crate::*;

const FRAMES: i32 = 48;
const TOP: u64 = CLOTH + 1;

/// A 1 m square held all round, 1 m up, solved with VBD.
fn hammock() -> ClothDesc {
    let n = 15u32;
    let (points, triangles) = grid(n, 1.0, [0.0, 1.0, 0.0], false);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.mass_per_area = 0.3;
    desc.thickness = 0.01;
    desc.solver = ClothSolver::VBD;
    desc.pinned = (0..n * n)
        .filter(|&p| p % n == 0 || p % n == n - 1 || p / n == 0 || p / n == n - 1)
        .collect();
    desc.push_bodies = true;
    desc
}

/// A 50 cm sheet `y` up, three times as heavy per area.
fn sheet(id: u64, y: f32) -> ClothDesc {
    let (points, triangles) = grid(9, 0.5, [0.0, y, 0.0], false);
    let mut desc = ClothDesc::new(ClothId(id), points, triangles);
    desc.mass_per_area = 1.0;
    desc.thickness = 0.01;
    desc.solver = ClothSolver::VBD;
    desc.push_bodies = true;
    desc
}

fn two(lower: ClothDesc, upper: ClothDesc) -> SimSetup {
    let mut setup = scene(lower, FRAMES);
    setup.cloths.push(upper);
    setup
}

fn of(sim: &Simulation, f: i32, id: u64) -> ClothFrame {
    (sim.frame(f).unwrap().state.cloths.iter())
        .find(|c| c.cloth.0 == id)
        .unwrap()
        .clone()
}

fn mean_y(c: &ClothFrame) -> f32 {
    c.positions.iter().map(|p| p[1]).sum::<f32>() / c.positions.len() as f32
}

fn lowest(c: &ClothFrame) -> f32 {
    c.positions.iter().map(|p| p[1]).fold(f32::MAX, f32::min)
}

fn fastest(c: &ClothFrame) -> f32 {
    (c.velocities.iter())
        .map(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt())
        .fold(0.0, f32::max)
}

#[test]
fn a_sheet_dropped_on_a_hammock_lies_on_it() {
    let sim = run(two(hammock(), sheet(TOP, 1.2)), FRAMES);
    let alone = run(scene(hammock(), FRAMES), FRAMES);
    for f in [24, FRAMES] {
        let (low, top) = (of(&sim, f, CLOTH), of(&sim, f, TOP));
        println!(
            "frame {f}: hammock down to {:.3} (alone {:.3}), sheet's lowest {:.3}",
            lowest(&low),
            lowest(&cloth(&alone, f)),
            lowest(&top)
        );
        // The sheet lies on the hammock: no point of it below the
        // hammock's lowest.
        assert!(lowest(&top) > lowest(&low) - 0.005, "frame {f}: through");
    }
    // Its weight pulls the hammock down further.
    let (low, free) = (of(&sim, FRAMES, CLOTH), cloth(&alone, FRAMES));
    assert!(lowest(&low) < lowest(&free) - 0.005);
    // At rest by then.
    assert!(fastest(&of(&sim, FRAMES, TOP)) < 0.1);
    assert!(fastest(&low) < 0.1);
    // Without the coupling it falls through.
    let mut apart = two(hammock(), sheet(TOP, 1.2));
    apart.cloths[1].push_bodies = false;
    let through = run(apart, FRAMES);
    assert!(mean_y(&of(&through, FRAMES, TOP)) < 0.5);
}

/// Meeting other cloths has its own switch (`ClothDesc::meet_cloths`):
/// with Push Bodies off on both, the sheet still lies on the hammock, and
/// turned off, it falls through although both push bodies. Left unset,
/// it follows Push Bodies, as it did before it had a switch.
#[test]
fn meeting_cloths_has_its_own_switch() {
    let pair = |meet: Option<bool>, push: bool| {
        let mut setup = two(hammock(), sheet(TOP, 1.2));
        for c in &mut setup.cloths {
            c.meet_cloths = meet;
            c.push_bodies = push;
        }
        mean_y(&of(&run(setup, FRAMES), FRAMES, TOP))
    };
    let lies = |y: f32| y > 0.8;
    assert!(lies(pair(Some(true), false)), "meets without pushing");
    assert!(!lies(pair(Some(false), true)), "pushes without meeting");
    assert!(lies(pair(None, true)), "unset follows Push Bodies");
    assert!(!lies(pair(None, false)), "unset follows Push Bodies off");
}

#[test]
fn which_cloth_comes_first_changes_little() {
    // The hammock first, then the sheet first (ids set the order).
    let a = run(two(hammock(), sheet(TOP, 1.2)), FRAMES);
    let mut low = hammock();
    low.id = ClothId(CLOTH + 2);
    let mut first = sheet(TOP, 1.2);
    first.id = ClothId(CLOTH);
    let b = run(two(low, first), FRAMES);
    let sheet_a = mean_y(&of(&a, FRAMES, TOP));
    let sheet_b = mean_y(&of(&b, FRAMES, CLOTH));
    println!("sheet at {sheet_a:.4} and {sheet_b:.4}");
    assert!((sheet_a - sheet_b).abs() < 0.01);
}

#[test]
fn two_cloths_resume_the_same() {
    use std::sync::atomic::AtomicBool;
    let mut setup = two(hammock(), sheet(TOP, 1.05));
    setup.settings = crate::test_scenes::settings(24);
    let straight = run(setup.clone(), 24);
    let mut half = Simulation::new(setup.clone()).unwrap();
    half.advance_to(12, &AtomicBool::new(false), |_| {})
        .unwrap();
    let path = crate::opsim_tests::scratch("cloth-cloth-resume").join("c.opsim");
    half.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, setup).unwrap();
    loaded
        .advance_to(24, &AtomicBool::new(false), |_| {})
        .unwrap();
    for f in [13, 24] {
        for id in [CLOTH, TOP] {
            assert_eq!(of(&straight, f, id), of(&loaded, f, id), "frame {f}");
        }
    }
}

/// A closed ball of `rings` × 2·`rings` points, `radius` round `centre`.
fn ball(centre: [f32; 3], radius: f32, rings: u32) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    let sides = 2 * rings;
    let mut points = vec![[centre[0], centre[1] + radius, centre[2]]];
    for r in 1..rings {
        let t = r as f32 / rings as f32 * std::f32::consts::PI;
        for s in 0..sides {
            let a = s as f32 / sides as f32 * std::f32::consts::TAU;
            points.push([
                centre[0] + radius * t.sin() * a.cos(),
                centre[1] + radius * t.cos(),
                centre[2] + radius * t.sin() * a.sin(),
            ]);
        }
    }
    points.push([centre[0], centre[1] - radius, centre[2]]);
    let bottom = points.len() as u32 - 1;
    let at = |r: u32, s: u32| 1 + (r - 1) * sides + s % sides;
    let mut triangles = Vec::new();
    for s in 0..sides {
        triangles.push([0, at(1, s + 1), at(1, s)]);
        triangles.push([bottom, at(rings - 1, s), at(rings - 1, s + 1)]);
        for r in 1..rings - 1 {
            triangles.push([at(r, s), at(r, s + 1), at(r + 1, s)]);
            triangles.push([at(r, s + 1), at(r + 1, s + 1), at(r + 1, s)]);
        }
    }
    (points, triangles)
}

fn volume(points: &[[f32; 3]], triangles: &[[u32; 3]]) -> f32 {
    let v = |i: u32| parry3d::math::Vector::from_array(points[i as usize]);
    (triangles.iter())
        .map(|t| v(t[0]).dot(v(t[1]).cross(v(t[2]))) / 6.0)
        .sum()
}

/// Five soft balls (pressure 1, XPBD) thrown at each other off centre at
/// about 1 m/s, without gravity. Their contact came a frame late, so each
/// hit gave them more energy than it took: they wobbled ever harder,
/// passed into each other and turned inside out three frames after they
/// touched. They now meet in every slice of the frame.
#[test]
fn soft_balls_thrown_at_each_other_hold() {
    const FRAMES: i32 = 14;
    // Centre, radius, velocity, bending.
    const BALLS: [([f32; 3], f32, [f32; 3], f32); 5] = [
        ([-0.3, 0.02, 0.0], 0.08, [1.2, 0.0, 0.0], 1.0e-6),
        ([0.3, -0.03, 0.0], 0.07, [-1.2, 0.0, 0.0], 1.0e-4),
        ([0.0, 0.3, 0.03], 0.06, [0.0, -1.0, 0.0], 1.0e-5),
        ([0.02, -0.3, -0.02], 0.05, [0.0, 1.1, 0.0], 1.0e-3),
        ([0.0, 0.0, 0.35], 0.06, [0.0, 0.0, -1.0], 1.0e-5),
    ];
    let mut setup = scene(sheet(TOP, 1.0), 1);
    setup.cloths.clear();
    setup.bodies.clear();
    setup.colliders.clear();
    setup.settings = crate::test_scenes::settings(FRAMES);
    setup.settings.gravity = [0.0; 3];
    let mut meshes = Vec::new();
    for (k, (at, radius, speed, bend)) in BALLS.into_iter().enumerate() {
        let id = ClothId(CLOTH + 10 + k as u64);
        let (points, triangles) = ball(at, radius, 12);
        let mut desc = ClothDesc::new(id, points, triangles.clone());
        desc.pressure = Some(1.0);
        desc.bend_compliance = bend;
        desc.mass_per_area = 0.5;
        desc.thickness = 0.004;
        desc.friction = 0.8;
        desc.self_collide = true;
        desc.push_bodies = true;
        setup.cloths.push(desc);
        for (a, set) in ["vx", "vy", "vz"].into_iter().enumerate() {
            setup.rules.push(RuleDesc {
                every_substep: false,
                name: format!("throw {k} {set}"),
                target: RuleTarget::Cloth(id),
                when: "frame < 2".into(),
                set: set.into(),
                to: format!("{}", speed[a]),
                points: Vec::new(),
                fields: Vec::new(),
            });
        }
        meshes.push(triangles);
    }
    let start: Vec<f32> = (setup.cloths.iter())
        .zip(&meshes)
        .map(|(c, t)| volume(&c.points, t))
        .collect();
    let sim = run(setup, FRAMES);
    for f in 2..=FRAMES {
        let state = &sim.frame(f).unwrap().state;
        for (k, c) in state.cloths.iter().enumerate() {
            let kept = volume(&c.positions, &meshes[k]) / start[k];
            println!("frame {f}: ball {k} keeps {kept:.3}");
            assert!(
                (0.85..1.15).contains(&kept),
                "frame {f}: ball {k} keeps {kept}"
            );
            assert!(fastest(c) < 5.0, "frame {f}: ball {k} flies apart");
        }
    }
}

/// Two soft balls (pressure 1, XPBD, no friction) thrown at each other at
/// 1.2 m/s, a little off centre, without gravity. The push one ball gave
/// the other came in as a load meant for a heap at rest, capped near
/// 0.04 m/s a frame, and a point leaving the other ball was held to it.
/// The balls stuck and passed into each other. They now bounce apart and
/// keep going.
#[test]
fn soft_balls_that_meet_bounce_apart() {
    const FRAMES: i32 = 24;
    let mut setup = scene(sheet(TOP, 1.0), 1);
    setup.cloths.clear();
    setup.bodies.clear();
    setup.colliders.clear();
    setup.settings = crate::test_scenes::settings(FRAMES);
    setup.settings.gravity = [0.0; 3];
    for (k, (at, speed)) in [([-0.15, 0.0, 0.0], 1.2), ([0.15, 0.013, 0.007], -1.2)]
        .into_iter()
        .enumerate()
    {
        let id = ClothId(if std::env::var("IDS").is_ok() {
            CLOTH + k as u64
        } else {
            CLOTH + 20 + k as u64
        });
        let (points, triangles) = ball(at, 0.06, 10);
        let mut desc = ClothDesc::new(id, points, triangles);
        desc.pressure = Some(1.0);
        desc.mass_per_area = 0.5;
        desc.thickness = 0.004;
        desc.friction = 0.0;
        desc.solver = ClothSolver::Xpbd;
        desc.push_bodies = true;
        setup.cloths.push(desc);
        setup.rules.push(RuleDesc {
            every_substep: false,
            name: format!("throw {k}"),
            target: RuleTarget::Cloth(id),
            when: "frame < 2".into(),
            set: "vx".into(),
            to: format!("{speed}"),
            points: Vec::new(),
            fields: Vec::new(),
        });
    }
    let sim = run(setup, FRAMES);
    let centre = |f: i32, k: usize| {
        let c = &sim.frame(f).unwrap().state.cloths[k];
        c.positions.iter().map(|p| p[0]).sum::<f32>() / c.positions.len() as f32
    };
    let gap = |f: i32| centre(f, 1) - centre(f, 0);
    println!("gap: frame 12 {:.3}, frame 24 {:.3}", gap(12), gap(FRAMES));
    // They touch at frame 3 (gap 0.12); apart at 2 × 0.7 m/s or more they
    // are 0.5 m apart by frame 24.
    assert!(gap(12) > 0.3, "frame 12: gap {}", gap(12));
    assert!(
        gap(FRAMES) > gap(12) + 0.3,
        "frame {FRAMES}: gap {}",
        gap(FRAMES)
    );
}

/// A light sheet (VBD, 0.3 kg/m²) dropped from 45 cm on a resting soft
/// ball (Keep Shape 0.5, 4 kg/m²) drapes over it and stays. Each cloth met
/// the other as a wall held still and the ball handed the sheet its push
/// a slice late: the sheet buzzed at 3 to 10 m/s and slid off by frame 21.
#[test]
fn a_light_sheet_dropped_on_a_soft_ball_stays_on_it() {
    let frames = 72;
    let (points, triangles) = ball([0.0, 0.151, 0.0], 0.15, 12);
    let mut skin = ClothDesc::new(ClothId(CLOTH + 30), points, triangles.clone());
    skin.mass_per_area = 4.0;
    skin.shape_stiffness = 0.5;
    skin.stretch_compliance = 1.0e-6;
    skin.push_bodies = true;
    let (points, tris) = grid(15, 0.6, [0.0, 0.45, 0.0], false);
    let mut sheet = ClothDesc::new(ClothId(TOP), points, tris);
    sheet.solver = ClothSolver::VBD;
    sheet.push_bodies = true;
    let mut setup = scene(sheet, frames);
    setup.cloths.push(skin);
    let start = volume(&setup.cloths[1].points, &triangles);
    let sim = run(setup, frames);
    for f in [12, 24, 48, frames] {
        let (b, s) = (of(&sim, f, CLOTH + 30), of(&sim, f, TOP));
        let kept = volume(&b.positions, &triangles) / start;
        let middle = s.positions[112];
        // Sheet points more than 2 cm inside the ball's skin.
        let inside = (s.positions.iter())
            .filter(|p| (p[0] * p[0] + (p[1] - 0.151).powi(2) + p[2] * p[2]).sqrt() < 0.13)
            .count();
        println!(
            "frame {f}: ball keeps {kept:.2}, sheet's middle at {:.3} ({:.3} off centre), {inside} inside, fastest {:.2}",
            middle[1],
            (middle[0] * middle[0] + middle[2] * middle[2]).sqrt(),
            fastest(&s)
        );
        assert!(kept > 0.95, "frame {f}: the ball keeps {kept}");
        assert!(
            middle[1] > 0.27,
            "frame {f}: the sheet slid off, at {}",
            middle[1]
        );
        assert_eq!(inside, 0, "frame {f}: the sheet went into the ball");
        assert!(fastest(&s) < 5.0, "frame {f}: the sheet buzzes");
    }
}
