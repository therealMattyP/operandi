//! Cloth against itself surface to surface (`cloth_self.rs`): layers whose
//! points don't line up, fast falls, ropes crossing, and fine meshes at
//! rest.

use crate::cloth_tests::{CLOTH, SECOND, cloth, grid, run, scene};
use crate::test_scenes::{body, collider};
use crate::*;

/// A pinned sheet at y = 0.3, and a loose one of `n` × `n` points 0.5 m
/// wide `drop` above it shifted by half a spacing, so no
/// point of one is over a point of the other.
fn two_layers(n: u32, drop: f32) -> (ClothDesc, usize) {
    let spacing = 0.5 / (n - 1) as f32;
    let half = 0.5 * spacing;
    // The pinned one reaches a point further on every side, so the loose
    // one lies wholly over it.
    let (mut points, mut triangles) = grid(n + 2, 0.5 + 2.0 * spacing, [0.0, 0.3, 0.0], false);
    let lower = points.len();
    let (upper, upper_triangles) = grid(n, 0.5, [half, 0.3 + drop, half], false);
    points.extend(upper);
    let offset = lower as u32;
    triangles.extend(upper_triangles.iter().map(|t| t.map(|i| i + offset)));
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.pinned = (0..offset).collect();
    desc.self_collide = true;
    desc.thickness = 0.005;
    desc.collide = false;
    (desc, lower)
}

fn lowest_upper(c: &ClothFrame, lower: usize) -> f32 {
    c.positions[lower..]
        .iter()
        .map(|p| p[1])
        .fold(f32::INFINITY, f32::min)
}

#[test]
fn a_sheet_lands_on_a_sheet_whose_points_dont_line_up() {
    // 7 cm between points, 1 cm gap: points alone would slip through.
    let (desc, lower) = two_layers(8, 0.05);
    let sim = run(scene(desc, SECOND), SECOND);
    let low = lowest_upper(&cloth(&sim, SECOND), lower);
    assert!(low > 0.3, "the upper sheet went through, lowest y {low}");
}

#[test]
fn a_fast_sheet_lands_on_a_sheet_too() {
    // Dropped 1.25 m: about 5 m/s on landing, at 20 substeps a frame
    // 1 cm a substep, the whole gap.
    let (desc, lower) = two_layers(8, 1.25);
    let sim = run(scene(desc, 18), 18);
    let low = lowest_upper(&cloth(&sim, 18), lower);
    assert!(low > 0.3, "the upper sheet went through, lowest y {low}");
}

/// How far down the slope the loose sheet of [`two_layers`] slid in a
/// second, with both tilted 20° about X and the cloth's `friction`.
fn slid_down_a_tilted_sheet(solver: ClothSolver, friction: f32) -> f32 {
    let (mut desc, lower) = two_layers(8, 0.012);
    desc.solver = solver;
    let (sin, cos) = 20.0f32.to_radians().sin_cos();
    for p in &mut desc.points {
        let (y, z) = (p[1] - 0.3, p[2]);
        *p = [p[0], 0.3 + y * cos - z * sin, y * sin + z * cos];
    }
    desc.friction = friction;
    let start: f32 = desc.points[lower..].iter().map(|p| p[2]).sum();
    let sim = run(scene(desc, SECOND), SECOND);
    let c = cloth(&sim, SECOND);
    let end: f32 = c.positions[lower..].iter().map(|p| p[2]).sum();
    // Down the slope is +Z: y falls by z sin 20°.
    (end - start) / (c.positions.len() - lower) as f32
}

#[test]
fn a_sheet_on_a_tilted_sheet_is_held_by_friction() {
    // tan 20° ≈ 0.36: friction 0.6 holds the sheet, none lets it slide.
    for solver in [ClothSolver::Xpbd, ClothSolver::VBD] {
        let held = slid_down_a_tilted_sheet(solver, 0.6);
        let free = slid_down_a_tilted_sheet(solver, 0.0);
        assert!(
            free > 0.2,
            "{solver:?}: without friction it should slide, slid {free}"
        );
        assert!(
            held < 0.02,
            "{solver:?}: friction 0.6 should hold it, slid {held}"
        );
    }
}

#[test]
fn a_rope_falls_across_a_rope_and_hangs_on_it() {
    // A pinned rope along X, and a loose one along Z dropped onto it with
    // its points either side of the crossing.
    let mut points = Vec::new();
    let mut lines = Vec::new();
    for i in 0..11 {
        points.push([-0.5 + 0.1 * i as f32, 0.3, 0.0]);
        if i > 0 {
            lines.push([i - 1, i]);
        }
    }
    let first = points.len() as u32;
    for i in 0..10 {
        points.push([0.0, 0.36, -0.45 + 0.1 * i as f32]);
        if i > 0 {
            lines.push([first + i - 1, first + i]);
        }
    }
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, Vec::new());
    desc.lines = lines;
    desc.pinned = (0..first).collect();
    desc.self_collide = true;
    desc.thickness = 0.005;
    desc.collide = false;
    // Landed (after about 0.1 s) but not yet slid off sideways.
    let sim = run(scene(desc, 8), 8);
    let c = cloth(&sim, 8);
    // The two middle points of the loose rope hang over the fixed one.
    for p in [first + 4, first + 5] {
        let y = c.positions[p as usize][1];
        assert!(y > 0.3, "point {p} went under the rope, y {y}");
    }
}

#[test]
fn a_fine_thick_sheet_at_rest_stays_put() {
    // 1 cm between points and 1 cm thick: the second neighbours are
    // nearer than the gap in the rest shape, and must be left alone.
    let (points, triangles) = grid(11, 0.1, [0.0, 0.3, 0.0], false);
    let start = points.clone();
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.self_collide = true;
    desc.thickness = 0.01;
    desc.collide = false;
    desc.gravity_scale = 0.0;
    let sim = run(scene(desc, 12), 12);
    let c = cloth(&sim, 12);
    for (i, (p, q)) in c.positions.iter().zip(&start).enumerate() {
        let moved = ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt();
        assert!(moved < 1.0e-4, "point {i} moved {moved}");
    }
}

#[test]
fn layers_that_start_too_close_are_parted_without_being_thrown() {
    // Two 10 × 10 sheets, points over points, 2 mm apart where the cloth
    // keeps 1 cm (a point a tear just cut loose beside its old
    // neighbours starts like this). The lower one is pinned and nothing
    // pulls on the upper one: parting them must not fling it. The
    // point-to-point pass turned the whole 8 mm push into speed: 3.7 m/s.
    let (mut points, mut triangles) = grid(10, 0.5, [0.0, 0.3, 0.0], false);
    let lower = points.len();
    let (upper, upper_triangles) = grid(10, 0.5, [0.0, 0.302, 0.0], false);
    points.extend(upper);
    triangles.extend(upper_triangles.iter().map(|t| t.map(|i| i + lower as u32)));
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.pinned = (0..lower as u32).collect();
    desc.self_collide = true;
    desc.thickness = 0.005;
    desc.collide = false;
    desc.gravity_scale = 0.0;
    let sim = run(scene(desc, 4), 4);
    // Frame 1 is where they start.
    for frame in 2..=4 {
        let c = cloth(&sim, frame);
        let fastest = c.velocities[lower..]
            .iter()
            .map(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt())
            .fold(0.0f32, f32::max);
        assert!(fastest < 0.05, "frame {frame}: thrown at {fastest} m/s");
        let low = lowest_upper(&c, lower);
        assert!(
            low > 0.3095,
            "frame {frame}: still too close, lowest y {low}"
        );
    }
}

/// Not a check: how long a 60 × 60 sheet falling in a heap on the ground
/// takes with self-collision, for a speed probe
/// (`cargo test --release cloth_self_speed -- --ignored --nocapture`).
/// On 4 cores, 24 frames took 7.6 s, against 2.6 s with points alone;
/// on 4 cloud cores 7.9 s before the pairs were kept between substeps and
/// 8.0 s after (a fine cloth folding fast mostly finds them anew).
#[test]
#[ignore]
fn cloth_self_speed() {
    let (points, triangles) = grid(60, 1.0, [0.0, 0.5, 0.0], true);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.self_collide = true;
    desc.thickness = 0.004;
    let started = std::time::Instant::now();
    let _ = run(scene(desc, 24), 24);
    println!("24 frames: {:.2} s", started.elapsed().as_secs_f64());
}

#[test]
fn a_toppled_sheet_with_self_collision_stays_down() {
    // A 1 m VBD sheet standing 10 cm over the ground falls over onto it
    // and heaps up: the layers' pushes apart must not throw it back up.
    let (points, triangles) = grid(25, 1.0, [0.0, 0.6, 0.0], true);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.solver = ClothSolver::VBD;
    desc.self_collide = true;
    let sim = run(scene(desc, 72), 72);
    for f in 30..=72 {
        let c = cloth(&sim, f);
        let height = c.positions.iter().map(|p| p[1]).sum::<f32>() / c.positions.len() as f32;
        assert!(height < 0.15, "frame {f}: mean height {height}");
    }
}

#[test]
fn a_sheet_whose_gap_is_its_edge_drapes_without_tearing_apart() {
    // 4 cm between points, 2 cm thick: the gap (4 cm) is the edge, so a
    // point beside a neighbouring triangle sits right at the gap. It was
    // pushed across the cloth a whole gap from that triangle's face, every
    // substep: edges stretched to 3 times (40 times on a finer sheet).
    let (points, triangles) = grid(26, 1.0, [0.0, 1.0, 0.0], false);
    let rest = points.clone();
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles.clone());
    desc.self_collide = true;
    desc.thickness = 0.02;
    let mut setup = scene(desc, SECOND);
    setup
        .bodies
        .push(body(10, BodyKind::Static, [0.0, 0.3, 0.0]));
    let ball = ColliderShape::Sphere { radius: 0.3 };
    setup.colliders.push(collider(BodyId(10), ball));
    let sim = run(setup, SECOND);
    let length = crate::cloth_tests::length;
    for frame in 1..=SECOND {
        let c = cloth(&sim, frame);
        for t in &triangles {
            for k in 0..3 {
                let (a, b) = (t[k] as usize, t[(k + 1) % 3] as usize);
                let ratio = length(c.positions[a], c.positions[b]) / length(rest[a], rest[b]);
                // Without self-collision this drape stretches to 1.56.
                assert!(
                    ratio < 1.8,
                    "frame {frame}: an edge stretched {ratio} times"
                );
            }
        }
    }
}

/// Not a check: frames per second of a 25 × 25 sheet (625 points per
/// layer) standing 10 cm over the ground, toppling into a heap with
/// self-collision, three seconds, for each solver (`cargo test --release
/// cloth_heap_speed -- --ignored --nocapture`). On 4 cloud cores: VBD
/// 12.7 fps and XPBD 14.6 before the self-collision passes were sped up,
/// about 21 and 20 after.
#[test]
#[ignore]
fn cloth_heap_speed() {
    for solver in [ClothSolver::VBD, ClothSolver::Xpbd] {
        let (points, triangles) = grid(25, 1.0, [0.0, 0.6, 0.0], true);
        let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
        desc.solver = solver;
        desc.self_collide = true;
        let started = std::time::Instant::now();
        let _ = run(scene(desc, 72), 72);
        let seconds = started.elapsed().as_secs_f64();
        println!("{solver:?}: {:.1} fps", 72.0 / seconds);
    }
}
