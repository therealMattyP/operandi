//! Ropes that keep a curl: a helix hanging from a pinned root springs
//! back to about its rest shape instead of hanging out straight.

use std::sync::atomic::AtomicBool;

use crate::cloth_tests::{CLOTH, SECOND, cloth, length, run, scene};
use crate::opsim_tests::scratch;
use crate::*;
use rapier3d::math::Vector;

/// A curl: a rope of `segments` lines wound as a helix 1.5 cm across with
/// a turn every 2 cm, 12 cm long, hanging down from a pinned root at the
/// top.
fn curl(segments: u32, solver: ClothSolver) -> ClothDesc {
    let points: Vec<Vec3> = (0..=segments)
        .map(|k| {
            let along = 0.12 * k as f32 / segments as f32;
            let phase = along / 0.02 * std::f32::consts::TAU;
            [0.0075 * phase.cos(), 1.0 - along, 0.0075 * phase.sin()]
        })
        .collect();
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, Vec::new());
    desc.lines = (0..segments).map(|i| [i, i + 1]).collect();
    desc.pinned = vec![0, 1];
    desc.mass_per_length = 0.0005;
    desc.collide = false;
    desc.solver = solver;
    desc
}

/// Root to tip over its rest, on average over the third second (a
/// light curl still bounces a little after the first).
fn spread(segments: u32) -> f32 {
    let desc = curl(segments, ClothSolver::Xpbd);
    let rest = length(desc.points[0], desc.points[segments as usize]);
    let sim = run(scene(desc, 3 * SECOND), 3 * SECOND);
    let frames = 2 * SECOND + 1..=3 * SECOND;
    let count = frames.clone().count() as f32;
    let tip = |f| {
        let c = cloth(&sim, f);
        length(c.positions[0], c.positions[segments as usize])
    };
    frames.map(tip).sum::<f32>() / count / rest
}

#[test]
fn a_curl_keeps_its_shape_under_its_own_weight() {
    // Bending held only the angle at each point, by a spring over two
    // lines, and left the twist free: a curl unwound under its own weight
    // and hung out almost straight (root to tip 1.8 times its rest with
    // 24 pieces, 2.4 with 48; 2.6 straight). As rods the turns hold.
    for (segments, most) in [(24, 1.25), (48, 1.6)] {
        let s = spread(segments);
        println!("{segments} pieces: root to tip {s:.3} of rest");
        assert!(s < most, "{segments} pieces hung out to {s} of their rest");
    }
}

#[test]
fn a_curl_resumed_from_the_cache_carries_on_exactly() {
    // The turns and spins are in the frame and the file: a run picked up
    // from the cache at frame 10 goes on as the straight run does.
    let setup = scene(curl(24, ClothSolver::Xpbd), SECOND);
    let straight = run(setup.clone(), SECOND);
    let c = cloth(&straight, 10);
    assert_eq!(
        c.turns.len(),
        c.positions.len(),
        "the frame keeps the turns"
    );
    let mut half = Simulation::new(setup.clone()).unwrap();
    half.advance_to(10, &AtomicBool::new(false), |_| {})
        .unwrap();
    let path = scratch("cloth-curl").join("c.opsim");
    half.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, setup).unwrap();
    assert_eq!(cloth(&loaded, 10), c, "the file keeps the turns");
    loaded
        .advance_to(SECOND, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(cloth(&loaded, SECOND), cloth(&straight, SECOND));
}

/// Curly hair on a head that shakes for a second and then holds still:
/// how far the curls hang out, how many points get into the head, and
/// how long it takes. Run by hand (`--ignored --nocapture`); the number
/// of curls is `OPERANDI_HAIR_STRANDS` (240).
#[test]
#[ignore = "a showcase scene, run by hand"]
fn curly_hair_on_a_shaking_head() {
    use crate::test_scenes::*;
    use std::f32::consts::TAU;
    let frames = 72;
    let mut setup = falling_cubes(0, frames);
    setup.bodies.clear();
    setup.colliders.clear();
    let (r, centre) = (0.1, [0.0, 1.6, 0.0]);
    let poses: Vec<Pose> = (1..=frames)
        .map(|f| {
            let t = (f - 1) as f32 / 24.0;
            let shake = if t < 1.0 {
                0.5 * (TAU * 1.5 * t).sin()
            } else {
                0.0
            };
            let (s, c) = (0.5 * shake).sin_cos();
            Pose {
                position: centre,
                rotation: [0.0, s, 0.0, c],
            }
        })
        .collect();
    setup.bodies.push(body(10, BodyKind::Kinematic, centre));
    setup
        .colliders
        .push(collider(BodyId(10), ColliderShape::Sphere { radius: r }));
    setup.kinematic_tracks.push(KinematicTrack {
        body: BodyId(10),
        first_frame: 1,
        poses,
    });
    let strands: usize = std::env::var("OPERANDI_HAIR_STRANDS").map_or(240, |v| v.parse().unwrap());
    let segments = 48;
    let (mut points, mut lines, mut ends) = (Vec::new(), Vec::new(), Vec::new());
    for s in 0..strands {
        // Roots spread evenly over the top half (golden angle spiral).
        let up = 0.05 + 0.95 * s as f32 / strands as f32;
        let around = s as f32 * 2.399;
        let flat = (1.0 - up * up).sqrt();
        let dir = Vector::new(flat * around.cos(), up, flat * around.sin());
        let side = dir
            .cross(if dir.y.abs() < 0.9 {
                Vector::Y
            } else {
                Vector::X
            })
            .normalize();
        let other = dir.cross(side);
        let root = Vector::from_array(centre) + dir * (r + 0.003);
        let first = points.len() as u32;
        for k in 0..=segments {
            let along = 0.12 * k as f32 / segments as f32;
            let phase = along / 0.02 * TAU + s as f32;
            // The curl leaves the head along its normal, then hangs out.
            let w = 0.0075 * (k as f32 / (segments as f32 / 8.0)).min(1.0);
            let p = root + dir * along + (side * phase.cos() + other * phase.sin()) * w;
            points.push(p.to_array());
            if k > 0 {
                lines.push([first + k - 1, first + k]);
            }
        }
        ends.push((first, first + segments));
    }
    let mut hair = ClothDesc::new(ClothId(CLOTH), points.clone(), Vec::new());
    hair.lines = lines;
    hair.mass_per_length = 0.0005;
    hair.bend_compliance = 1.0e-4;
    hair.thickness = 0.001;
    hair.self_collide = true;
    hair.attachments = vec![ClothAttachment {
        body: BodyId(10),
        points: ends.iter().map(|e| e.0).collect(),
    }];
    setup.cloths.push(hair);
    let rest: Vec<f32> = (ends.iter())
        .map(|&(a, b)| length(points[a as usize], points[b as usize]))
        .collect();
    let mut sim = Simulation::new(setup).unwrap();
    let started = std::time::Instant::now();
    for frame in [12, 24, 36, 48, 72] {
        sim.advance_to(frame, &AtomicBool::new(false), |_| {})
            .unwrap();
        let p = cloth(&sim, frame).positions;
        let spread: Vec<f32> = (ends.iter().zip(&rest))
            .map(|(&(a, b), r0)| length(p[a as usize], p[b as usize]) / r0)
            .collect();
        let mean = spread.iter().sum::<f32>() / spread.len() as f32;
        let most = spread.iter().copied().fold(0.0, f32::max);
        let inside = p.iter().filter(|x| length(**x, centre) < r - 0.001).count();
        println!(
            "frame {frame}: root to tip {mean:.2} of rest (most {most:.2}), {inside} points in the head, {:.0} s",
            started.elapsed().as_secs_f32()
        );
    }
}
