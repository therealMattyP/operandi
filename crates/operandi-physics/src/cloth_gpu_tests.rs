//! VBD cloth on the graphics card (`cloth_gpu.rs`) against the CPU path.
//! The card colours VBD's points and runs self-collision as Jacobi, so it
//! isn't the CPU's result to the bit: the checks are what the cloth must
//! do (rest on a ball, keep its layers apart, heap up and lie still) and
//! how near the CPU it ends. Each does nothing on a machine without a
//! card that computes (or with `OPERANDI_TEST_GPU=off`).

use rapier3d::math::Vector;

use crate::cloth_tests::{CLOTH, cloth, grid, length, run, scene};
use crate::solver::ComputePath;
use crate::test_scenes::*;
use crate::*;

fn on(mut setup: SimSetup, compute: Compute) -> SimSetup {
    setup.settings.compute = compute;
    setup
}

fn have_gpu() -> bool {
    if std::env::var_os("OPERANDI_TEST_GPU").is_some_and(|value| value == "off") {
        println!("GPU tests disabled by OPERANDI_TEST_GPU");
        return false;
    }
    let ok = crate::cloth_gpu::cloth_gpu().is_some();
    if !ok {
        println!("no graphics card that can compute; nothing to compare");
    }
    ok
}

fn on_card(sim: &Simulation) -> bool {
    matches!(sim.compute_path(), ComputePath::Gpu { .. })
}

const BALL: u64 = 50;
const BALL_RADIUS: f32 = 0.35;
const BALL_Y: f32 = 0.35;

/// A 25 × 25 VBD sheet 1.4 m wide falling from 1 m onto a ball on the
/// ground, with self-collision.
fn on_a_ball(frames: i32) -> SimSetup {
    let (points, triangles) = grid(25, 1.4, [0.0, 1.0, 0.0], false);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.solver = ClothSolver::VBD;
    desc.self_collide = true;
    let mut setup = scene(desc, frames);
    (setup.bodies).push(body(BALL, BodyKind::Static, [0.0, BALL_Y, 0.0]));
    let ball = ColliderShape::Sphere {
        radius: BALL_RADIUS,
    };
    setup.colliders.push(collider(BodyId(BALL), ball));
    setup
}

/// A 25 × 25 VBD sheet 1 m tall standing 10 cm over the ground, leaning
/// 5° (an upright one stands on its edge on the card: nothing in it leans
/// it either way, where the CPU's triangle contacts with the ground do),
/// falling over into a heap.
fn toppling(frames: i32) -> SimSetup {
    let (mut points, triangles) = grid(25, 1.0, [0.0, 0.6, 0.0], true);
    let lean = 5.0f32.to_radians().tan();
    for p in &mut points {
        p[2] = lean * (p[1] - 0.1);
    }
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.solver = ClothSolver::VBD;
    desc.self_collide = true;
    scene(desc, frames)
}

/// The most any triangle edge is stretched past its rest length, as a
/// share.
fn most_stretch(desc: &ClothDesc, c: &ClothFrame) -> f32 {
    let mut most = 0.0f32;
    for t in &desc.triangles {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            let (a, b) = (a as usize, b as usize);
            let rest = length(desc.points[a], desc.points[b]);
            let now = length(c.positions[a], c.positions[b]);
            most = most.max(now / rest - 1.0);
        }
    }
    most
}

/// Edges that pass through a triangle they don't belong to.
fn crossings(desc: &ClothDesc, c: &ClothFrame) -> usize {
    let p = |i: u32| Vector::from(c.positions[i as usize]);
    let mut edges = std::collections::BTreeSet::new();
    for t in &desc.triangles {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            edges.insert((a.min(b), a.max(b)));
        }
    }
    let mut count = 0;
    for &(a, b) in &edges {
        let (o, d) = (p(a), p(b) - p(a));
        for t in &desc.triangles {
            if t.contains(&a) || t.contains(&b) {
                continue;
            }
            // Möller and Trumbore.
            let (v0, v1, v2) = (p(t[0]), p(t[1]), p(t[2]));
            let (e1, e2) = (v1 - v0, v2 - v0);
            let h = d.cross(e2);
            let det = e1.dot(h);
            if det.abs() < 1e-12 {
                continue;
            }
            let s = o - v0;
            let u = s.dot(h) / det;
            let q = s.cross(e1);
            let v = d.dot(q) / det;
            let w = e2.dot(q) / det;
            if u >= 0.0 && v >= 0.0 && u + v <= 1.0 && (0.0..=1.0).contains(&w) {
                count += 1;
            }
        }
    }
    count
}

fn mean_y(c: &ClothFrame) -> f32 {
    c.positions.iter().map(|p| p[1]).sum::<f32>() / c.positions.len() as f32
}

fn fastest(c: &ClothFrame) -> f32 {
    (c.velocities.iter())
        .map(|v| length(*v, [0.0; 3]))
        .fold(0.0, f32::max)
}

#[test]
fn a_sheet_on_a_ball_rests_on_it_as_on_the_cpu() {
    if !have_gpu() {
        return;
    }
    let frames = 48;
    let setup = on_a_ball(frames);
    let desc = setup.cloths[0].clone();
    let cpu = run(setup.clone(), frames);
    let card = run(on(setup, Compute::Gpu), frames);
    assert!(on_card(&card), "stepped on the CPU");
    let (c, g) = (cloth(&cpu, frames), cloth(&card, frames));
    let centre = [0.0, BALL_Y, 0.0];
    for (i, p) in g.positions.iter().enumerate() {
        let d = length(*p, centre);
        assert!(d > BALL_RADIUS + 0.005, "point {i} {d} m from the centre");
        assert!(p[1] > 0.005, "point {i} under the ground: {p:?}");
    }
    let stretch = most_stretch(&desc, &g);
    assert!(stretch < 0.1, "stretched {stretch}");
    let (yc, yg) = (mean_y(&c), mean_y(&g));
    assert!((yc - yg).abs() < 0.03, "mean height cpu {yc} card {yg}");
    // The CPU's is still settling too (about 2 m/s at its fastest point).
    let (speed, cpu_speed) = (fastest(&g), fastest(&c));
    assert!(
        speed < cpu_speed + 0.5,
        "still moving at {speed} m/s (the CPU's at {cpu_speed})"
    );
    let crossed = crossings(&desc, &g);
    assert!(crossed == 0, "{crossed} edges through the sheet");
}

#[test]
fn a_toppled_sheet_heaps_up_without_going_through_itself() {
    if !have_gpu() {
        return;
    }
    let frames = 72;
    let setup = on(toppling(frames), Compute::Gpu);
    let desc = setup.cloths[0].clone();
    let card = run(setup, frames);
    assert!(on_card(&card), "stepped on the CPU");
    for f in 30..=frames {
        let y = mean_y(&cloth(&card, f));
        assert!(y < 0.15, "frame {f}: mean height {y}");
    }
    let end = cloth(&card, frames);
    let crossed = crossings(&desc, &end);
    assert!(crossed <= 2, "{crossed} edges through the sheet");
    for (i, p) in end.positions.iter().enumerate() {
        assert!(p[1] > 0.005, "point {i} under the ground: {p:?}");
    }
    let stretch = most_stretch(&desc, &end);
    assert!(stretch < 0.15, "stretched {stretch}");
    let speed = fastest(&end);
    assert!(speed < 0.5, "still moving at {speed} m/s");
}

#[test]
fn a_sheet_lands_on_a_pinned_sheet_and_stays_over_it() {
    if !have_gpu() {
        return;
    }
    // A pinned sheet at y = 0.3 and a loose one dropped on it from 0.3 m,
    // shifted so no point lies over a point.
    let (mut points, mut triangles) = grid(12, 0.6, [0.0, 0.3, 0.0], false);
    let lower = points.len() as u32;
    let (upper, upper_triangles) = grid(10, 0.5, [0.027, 0.6, 0.027], false);
    points.extend(upper);
    triangles.extend(upper_triangles.iter().map(|t| t.map(|i| i + lower)));
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.pinned = (0..lower).collect();
    desc.solver = ClothSolver::VBD;
    desc.self_collide = true;
    desc.thickness = 0.005;
    desc.collide = false;
    let frames = 25;
    let card = run(on(scene(desc, frames), Compute::Gpu), frames);
    assert!(on_card(&card), "stepped on the CPU");
    let c = cloth(&card, frames);
    let low = (c.positions[lower as usize..].iter())
        .map(|p| p[1])
        .fold(f32::INFINITY, f32::min);
    assert!(low > 0.3, "the upper sheet went through, lowest y {low}");
    for i in 0..lower as usize {
        let p = c.positions[i];
        assert!((p[1] - 0.3).abs() < 1e-6, "pinned point {i} moved to {p:?}");
    }
}

#[test]
fn the_card_gives_the_same_result_twice() {
    if !have_gpu() {
        return;
    }
    let frames = 24;
    let a = run(on(toppling(frames), Compute::Gpu), frames);
    let b = run(on(toppling(frames), Compute::Gpu), frames);
    let (ca, cb) = (cloth(&a, frames), cloth(&b, frames));
    assert_eq!(ca.positions, cb.positions);
    assert_eq!(ca.velocities, cb.velocities);
}

#[test]
fn a_cloth_the_card_cant_take_steps_on_the_cpu() {
    if !have_gpu() {
        return;
    }
    // XPBD, and VBD with a strain limit, stay on the CPU and match it to
    // the bit.
    let frames = 12;
    let mut xpbd = toppling(frames);
    xpbd.cloths[0].solver = ClothSolver::Xpbd;
    let mut limited = on_a_ball(frames);
    limited.cloths[0].strain_limit = Some(0.1);
    for setup in [xpbd, limited] {
        let cpu = run(setup.clone(), frames);
        let card = run(on(setup, Compute::Gpu), frames);
        assert_eq!(card.compute_path(), ComputePath::Cpu);
        let (c, g) = (cloth(&cpu, frames), cloth(&card, frames));
        assert_eq!(c.positions, g.positions);
    }
}

/// Push Bodies (on by default in the app) keeps a cloth on the CPU only
/// while a body it could push is in reach: one that only touches a
/// static ball steps on the card.
#[test]
fn push_bodies_with_only_colliders_in_reach_steps_on_the_card() {
    if !have_gpu() {
        return;
    }
    let frames = 12;
    let mut setup = on_a_ball(frames);
    setup.cloths[0].push_bodies = true;
    let card = run(on(setup.clone(), Compute::Gpu), frames);
    assert!(on_card(&card), "stepped on the CPU");
    // A box on the ball that it lands on is still pushed (on the CPU,
    // in the frames the box is in reach).
    let boxed = |push: bool| {
        let mut s = setup.clone();
        s.cloths[0].push_bodies = push;
        s.bodies
            .push(body(BOX, BodyKind::Dynamic, [0.0, 0.76, 0.0]));
        let cube = ColliderShape::Box {
            half_extents: [0.05; 3],
        };
        s.colliders.push(collider(BodyId(BOX), cube));
        let sim = run(on(s, Compute::Gpu), frames);
        let f = sim.frame(frames).unwrap();
        (f.state.bodies.iter().find(|b| b.id == BodyId(BOX)))
            .unwrap()
            .pose
            .position
    };
    let (pushed, left) = (boxed(true), boxed(false));
    println!("box pushed {pushed:?}, left alone {left:?}");
    let moved = length(pushed, left);
    assert!(moved > 0.001, "the cloth didn't push the box ({moved} m)");
}

const BOX: u64 = BALL + 1;

#[test]
fn a_hanging_sheet_matches_the_cpu() {
    if !have_gpu() {
        return;
    }
    // Pinned along its top edge, no self-collision: only the colour order
    // and the card's rounding differ from the CPU, so they end close.
    let (points, triangles) = grid(15, 1.0, [0.0, 1.5, 0.0], true);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.solver = ClothSolver::VBD;
    desc.pinned = (0..15).collect();
    let frames = 25;
    let setup = scene(desc, frames);
    let cpu = run(setup.clone(), frames);
    let card = run(on(setup, Compute::Gpu), frames);
    assert!(on_card(&card), "stepped on the CPU");
    let (c, g) = (cloth(&cpu, frames), cloth(&card, frames));
    let far = (c.positions.iter().zip(&g.positions))
        .map(|(a, b)| length(*a, *b))
        .fold(0.0, f32::max);
    assert!(far < 0.01, "a point ended {far} m from the CPU's");
}

/// Not a check: frames per second of a 100 × 100 VBD sheet (10 000
/// points) falling onto a ball with self-collision, on the card and on
/// the CPU (`cargo test --release --features gpu cloth_gpu_speed --
/// --ignored --nocapture`). Only a real card's numbers mean anything.
#[test]
#[ignore]
fn cloth_gpu_speed() {
    if !have_gpu() {
        return;
    }
    let frames = 24;
    let mut setup = on_a_ball(frames);
    let (points, triangles) = grid(100, 1.4, [0.0, 1.0, 0.0], false);
    setup.cloths[0].points = points;
    setup.cloths[0].triangles = triangles;
    setup.cloths[0].thickness = 0.004;
    for compute in [Compute::Gpu, Compute::Cpu] {
        let started = std::time::Instant::now();
        let sim = run(on(setup.clone(), compute), frames);
        let seconds = started.elapsed().as_secs_f64();
        let path = sim.compute_path();
        println!(
            "{compute:?} ({path:?}): {:.1} fps",
            f64::from(frames) / seconds
        );
    }
}

fn force(id: u64, kind: ForceKind, strength: f32) -> ForceDesc {
    ForceDesc {
        id: ForceId(id),
        kind,
        // Its axis along +x, half a metre to the side.
        frame: Pose {
            position: [-0.5, 1.0, 0.3],
            rotation: [
                0.0,
                0.0,
                -std::f32::consts::FRAC_1_SQRT_2,
                std::f32::consts::FRAC_1_SQRT_2,
            ],
        },
        strength,
        per_mass: true,
        falloff: None,
        bodies: None,
        by_value: None,
        track: None,
        surface: None,
    }
}

#[test]
fn forces_push_the_cloth_on_the_card_as_on_the_cpu() {
    if !have_gpu() {
        return;
    }
    let turbulence = ForceKind::Turbulence {
        frequency: 2.0,
        octaves: 3,
        seed: 0x1234_5678_9abc,
        speed: 1.5,
    };
    let mut boxed = force(7, turbulence, 6.0);
    boxed.falloff = Some(ForceFalloff {
        region: FalloffRegion::Box {
            half_extents: [0.6, 0.6, 0.6],
        },
        curve: FalloffCurve::Smooth,
        invert: false,
    });
    let mut ball = force(3, ForceKind::Radial, 3.0);
    ball.falloff = Some(ForceFalloff {
        region: FalloffRegion::Sphere { radius: 1.5 },
        curve: FalloffCurve::EaseOut,
        invert: true,
    });
    let mut heavy = force(2, ForceKind::Wind { speed: 8.0 }, 0.5);
    heavy.per_mass = false;
    // Along +z, out of the sheet.
    let across = [
        std::f32::consts::FRAC_1_SQRT_2,
        0.0,
        0.0,
        std::f32::consts::FRAC_1_SQRT_2,
    ];
    heavy.frame.rotation = across;
    let mut out = force(11, ForceKind::Directional, 2.0);
    out.frame.rotation = across;
    let cases = [
        vec![out],
        vec![heavy, force(9, ForceKind::Drag { angular: 0.0 }, 0.3)],
        vec![ball.clone()],
        vec![force(4, ForceKind::Newton { softening: 0.2 }, 2.0)],
        vec![ball, force(4, ForceKind::Newton { softening: 0.2 }, 2.0)],
        vec![force(5, ForceKind::Vortex { inward: 0.3 }, 3.0)],
        vec![boxed],
    ];
    for forces in cases {
        // Pinned along its top edge, no self-collision.
        let (points, triangles) = grid(15, 1.0, [0.0, 1.5, 0.0], true);
        let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
        // Converged: at the default passes the card's colour order and
        // the CPU's point order leave a swinging sheet a few centimetres
        // apart (both as far from the converged answer).
        desc.solver = ClothSolver::Vbd {
            passes: 4 * crate::cloth::DEFAULT_VBD_PASSES,
        };
        desc.substeps *= 4;
        desc.pinned = (0..15).collect();
        let frames = 12;
        let mut setup = scene(desc, frames);
        setup.forces = forces.clone();
        let cpu = run(setup.clone(), frames);
        let card = run(on(setup, Compute::Gpu), frames);
        let kinds: Vec<_> = forces.iter().map(|f| f.kind).collect();
        assert!(on_card(&card), "{kinds:?} stepped on the CPU");
        let (c, g) = (cloth(&cpu, frames), cloth(&card, frames));
        let moved = (c.positions.iter().zip(&setup_points()))
            .map(|(a, b)| length(*a, *b))
            .fold(0.0, f32::max);
        let far = (c.positions.iter().zip(&g.positions))
            .map(|(a, b)| length(*a, *b))
            .fold(0.0, f32::max);
        println!("{kinds:?}: {far} m apart, moved {moved} m");
        assert!(moved > 0.02, "{kinds:?} hardly moved the cloth");
        // Newton's pull near its centre is steep: there the card's float
        // maths drifts further (8 mm on Lavapipe, 10 mm on an M1 Max).
        assert!(
            far < 0.02,
            "{kinds:?}: a point ended {far} m from the CPU's"
        );
    }
}

fn setup_points() -> Vec<[f32; 3]> {
    grid(15, 1.0, [0.0, 1.5, 0.0], true).0
}

#[test]
fn a_surface_force_keeps_the_cloth_on_the_cpu() {
    if !have_gpu() {
        return;
    }
    let mut setup = on_a_ball(6);
    let mut pull = force(1, ForceKind::Surface { softening: 0.1 }, 2.0);
    pull.surface = Some(ForceSurface {
        points: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
        triangles: vec![[0, 1, 2]],
    });
    setup.forces = vec![pull];
    let card = run(on(setup, Compute::Gpu), 6);
    assert_eq!(card.compute_path(), ComputePath::Cpu);
}

const TIP: f32 = 0.4;

/// An octahedron reaching `TIP` from its centre each way, faces outward.
fn octahedron() -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    let r = TIP;
    let points = vec![
        [r, 0.0, 0.0],
        [-r, 0.0, 0.0],
        [0.0, r, 0.0],
        [0.0, -r, 0.0],
        [0.0, 0.0, r],
        [0.0, 0.0, -r],
    ];
    let triangles = vec![
        [0, 2, 4],
        [4, 2, 1],
        [1, 2, 5],
        [5, 2, 0],
        [4, 3, 0],
        [1, 3, 4],
        [5, 3, 1],
        [0, 3, 5],
    ];
    (points, triangles)
}

/// The sheet's lowest height straight over the ball's centre.
fn height_over_centre(desc: &ClothDesc, c: &ClothFrame) -> Option<f32> {
    let p = |i: u32| c.positions[i as usize];
    (desc.triangles.iter())
        .filter_map(|t| {
            let [a, b, d] = t.map(p);
            let (x1, z1, x2, z2) = (b[0] - a[0], b[2] - a[2], d[0] - a[0], d[2] - a[2]);
            let det = x1 * z2 - x2 * z1;
            if det.abs() < 1e-12 {
                return None;
            }
            let u = (-a[0] * z2 + a[2] * x2) / det;
            let v = (-a[2] * x1 + a[0] * z1) / det;
            (u >= 0.0 && v >= 0.0 && u + v <= 1.0)
                .then(|| a[1] + u * (b[1] - a[1]) + v * (d[1] - a[1]))
        })
        .reduce(f32::min)
}

#[test]
fn a_sheet_drapes_over_a_hull_a_mesh_and_a_decomposition_as_on_the_cpu() {
    if !have_gpu() {
        return;
    }
    let (points, triangles) = octahedron();
    let shapes = [
        ColliderShape::ConvexHull {
            points: points.clone(),
        },
        ColliderShape::TriMesh {
            points: points.clone(),
            triangles: triangles.clone(),
        },
        ColliderShape::ConvexDecomposition { points, triangles },
    ];
    let frames = 36;
    for shape in shapes {
        let mut setup = on_a_ball(frames);
        setup.colliders[1].shape = shape.clone();
        let desc = setup.cloths[0].clone();
        let cpu = run(setup.clone(), frames);
        let card = run(on(setup, Compute::Gpu), frames);
        let name = format!("{shape:?}").chars().take(14).collect::<String>();
        assert!(on_card(&card), "{name}: stepped on the CPU");
        let (c, g) = (cloth(&cpu, frames), cloth(&card, frames));
        let (yc, yg) = (mean_y(&c), mean_y(&g));
        assert!(
            (yc - yg).abs() < 0.03,
            "{name}: mean height cpu {yc} card {yg}"
        );
        // The tip stays under the sheet, about the thickness under it.
        let over = height_over_centre(&desc, &g).expect("the sheet over the tip");
        let tip = BALL_Y + TIP + 0.5 * desc.thickness;
        assert!(over > tip, "{name}: the sheet at {over} m over the tip");
        // Over the tip it stretches (the CPU's by about a quarter).
        let stretch = most_stretch(&desc, &g);
        assert!(stretch < 0.3, "{name}: stretched {stretch}");
        let crossed = crossings(&desc, &g);
        assert!(crossed == 0, "{name}: {crossed} edges through the sheet");
        // No point inside the solid ones (a mesh has no inside).
        if !matches!(shape, ColliderShape::TriMesh { .. }) {
            for (i, p) in g.positions.iter().enumerate() {
                let l = [p[0], p[1] - BALL_Y, p[2]];
                let inside = l[0].abs() + l[1].abs() + l[2].abs() < TIP - 1e-3;
                assert!(!inside, "{name}: point {i} inside at {p:?}");
            }
        }
    }
}
