//! Liquid stays on its side of bodies without an inside the grid can see
//! (`flip_thin.rs`): one-polygon grounds, thin plates, open bowls.

use crate::flip::{FlipDesc, FlipFrame};
use crate::flip_tests::{BLOCK, DX, block_fill, fastest, liquid, run, scene, tank};
use crate::setup::{BodyId, BodyKind, ColliderShape, KinematicTrack, Pose, SimSetup, Vec3};
use crate::test_scenes::{body, both_solvers, collider};

/// Frames for a splash to come to rest, near enough.
const SETTLED: i32 = 60;
/// How far past a surface a particle counts as through it, metres.
const PAST: f32 = 1.0e-3 * DX;

/// The scene with `shape` standing still at `at`.
fn with_body(mut setup: SimSetup, shape: ColliderShape, at: Vec3) -> SimSetup {
    setup.bodies.push(body(BLOCK, BodyKind::Static, at));
    setup.colliders.push(collider(BodyId(BLOCK), shape));
    setup
}

/// A square of two triangles, 4 m wide, through the origin and rising by
/// `slope` along x; seen from above, or from below when `flipped`.
fn square(slope: f32, flipped: bool) -> ColliderShape {
    let corner = |x: f32, z: f32| [x, slope * x, z];
    let mut triangles = vec![[0, 1, 2], [0, 2, 3]];
    if flipped {
        triangles
            .iter_mut()
            .for_each(|t: &mut [u32; 3]| t.swap(1, 2));
    }
    ColliderShape::TriMesh {
        points: vec![
            corner(-2.0, -2.0),
            corner(-2.0, 2.0),
            corner(2.0, 2.0),
            corner(2.0, -2.0),
        ],
        triangles,
    }
}

/// The tank with a block of liquid in the middle, above y = 0.2.
fn splash() -> FlipDesc {
    let mut desc = tank();
    desc.fills
        .push(block_fill([0.3, 0.2, 0.0], [0.7, 0.45, 0.25]));
    desc
}

/// How many particles lie more than `PAST` below height `y`.
fn below(f: &FlipFrame, y: f32) -> usize {
    f.positions.iter().filter(|p| p[1] < y - PAST).count()
}

fn mean_height(f: &FlipFrame) -> f32 {
    f.positions.iter().map(|p| p[1]).sum::<f32>() / f.len() as f32
}

/// The liquid of [`splash`] on `shape`, whose top is at height `top`: none
/// of it ever under the shape, and once it has spread as deep as its
/// volume makes it, within a voxel.
fn lies_on(shape: ColliderShape, y: f32, top: f32, what: &str) {
    const SPREAD: i32 = 30;
    let setup = with_body(scene(splash(), SETTLED), shape, [0.5, y, 0.125]);
    let sim = run(setup, SETTLED);
    for frame in 1..=SETTLED {
        let f = liquid(&sim, frame);
        assert_eq!(below(&f, top), 0, "{what}: through it on frame {frame}");
    }
    let start = liquid(&sim, 1).len();
    let end = liquid(&sim, SPREAD);
    // 0.4 × 0.25 of liquid spread over 1 m.
    let middle = 0.5 * 0.1;
    let mean = mean_height(&end) - top;
    assert!(
        (mean - middle).abs() < 0.7 * DX,
        "{what}: {mean} m up on average, not {middle}"
    );
    assert!(
        end.len() as f32 > 0.95 * start as f32,
        "{what}: {} of {start} left",
        end.len()
    );
}

#[test]
fn liquid_lies_on_a_one_polygon_ground() {
    // On a voxel face, and part of the way into a voxel.
    for part in [0.0, 0.3, 0.5, 0.8] {
        for flipped in [false, true] {
            let y = (3.0 + part) * DX;
            let what = format!("ground {part} into a voxel, flipped {flipped}");
            lies_on(square(0.0, flipped), y, y, &what);
        }
    }
}

#[test]
fn liquid_lies_on_a_thin_plate() {
    for part in [0.0, 0.3, 0.5, 0.8] {
        let y = (3.0 + part) * DX;
        let plate = ColliderShape::Box {
            half_extents: [2.0, 5.0e-4, 2.0],
        };
        lies_on(plate, y, y + 5.0e-4, &format!("plate {part} into a voxel"));
    }
}

#[test]
fn liquid_runs_down_a_slope_without_thickness() {
    const SLOPE: f32 = 0.35;
    for flipped in [false, true] {
        let at = [0.5, 0.2, 0.125];
        let mut desc = tank();
        desc.fills
            .push(block_fill([0.35, 0.3, 0.0], [0.65, 0.45, 0.25]));
        let setup = with_body(scene(desc, SETTLED), square(SLOPE, flipped), at);
        let sim = run(setup, SETTLED);
        for frame in 1..=SETTLED {
            let f = liquid(&sim, frame);
            let through = (f.positions.iter())
                .filter(|p| p[1] < at[1] + SLOPE * (p[0] - at[0]) - PAST)
                .count();
            assert_eq!(through, 0, "frame {frame}, flipped {flipped}");
        }
        let end = liquid(&sim, SETTLED);
        // Level at the foot of the slope it reaches half way up; it still
        // sloshes there.
        let mean = end.positions.iter().map(|p| p[0]).sum::<f32>() / end.len() as f32;
        assert!(mean < 0.35, "it ran down: {mean}");
    }
}

/// An open box of single polygons, `half` wide each way from its middle,
/// its polygons facing in or (`outward`) out.
fn open_box(half: Vec3, outward: bool) -> ColliderShape {
    let [x, y, z] = half;
    let points = vec![
        [-x, -y, -z],
        [x, -y, -z],
        [x, -y, z],
        [-x, -y, z],
        [-x, y, -z],
        [x, y, -z],
        [x, y, z],
        [-x, y, z],
    ];
    // The bottom and four sides, counter-clockwise seen from outside.
    let quads: [[u32; 4]; 5] = [
        [0, 1, 2, 3],
        [0, 4, 5, 1],
        [1, 5, 6, 2],
        [2, 6, 7, 3],
        [3, 7, 4, 0],
    ];
    let mut triangles: Vec<[u32; 3]> = (quads.iter())
        .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
        .collect();
    if !outward {
        triangles.iter_mut().for_each(|t| t.swap(1, 2));
    }
    ColliderShape::TriMesh { points, triangles }
}

/// Liquid that starts inside an open box in the air, off the voxels'
/// planes, and stays in it.
#[test]
fn an_open_box_without_thickness_holds_liquid() {
    let half = [0.21, 0.15, 0.09];
    let at = [0.503, 0.207, 0.127];
    for outward in [false, true] {
        let mut desc = tank();
        desc.fills
            .push(block_fill([0.35, 0.1, 0.06], [0.65, 0.32, 0.19]));
        let setup = with_body(scene(desc, SETTLED), open_box(half, outward), at);
        let sim = run(setup, SETTLED);
        let start = liquid(&sim, 1).len();
        for frame in 1..=SETTLED {
            let f = liquid(&sim, frame);
            let out = (f.positions.iter())
                .filter(|p| (0..3).any(|a| (p[a] - at[a]).abs() > half[a] + PAST))
                .count();
            assert_eq!(out, 0, "frame {frame}, outward {outward}");
        }
        let end = liquid(&sim, SETTLED);
        let deep = 0.3 * 0.22 * 0.13 / (4.0 * half[0] * half[2]);
        let mean = mean_height(&end) - (at[1] - half[1]);
        assert!(
            (mean - 0.5 * deep).abs() < 0.3 * DX,
            "{mean}, not {}",
            0.5 * deep
        );
        assert!(end.len() as f32 > 0.95 * start as f32);
    }
}

/// A one-polygon lift carries its liquid up, however fast.
#[test]
fn a_rising_ground_lifts_the_liquid_on_it() {
    const TOP: i32 = 20;
    // Metres a frame: up to a voxel and a half.
    for speed in [0.004, 0.015] {
        let at = |frame: i32| 0.1 + speed * (frame - 1).clamp(0, TOP) as f32;
        let mut desc = tank();
        desc.fills
            .push(block_fill([0.0, 0.1, 0.0], [1.0, 0.18, 0.25]));
        let mut setup = scene(desc, 2 * TOP);
        setup
            .bodies
            .push(body(BLOCK, BodyKind::Kinematic, [0.5, at(1), 0.125]));
        setup
            .colliders
            .push(collider(BodyId(BLOCK), square(0.0, false)));
        setup.kinematic_tracks.push(KinematicTrack {
            body: BodyId(BLOCK),
            first_frame: 1,
            poses: (1..=2 * TOP)
                .map(|f| Pose::at([0.5, at(f), 0.125]))
                .collect(),
        });
        let sim = run(setup, 2 * TOP);
        let start = liquid(&sim, 1).len();
        for frame in 1..=2 * TOP {
            let f = liquid(&sim, frame);
            assert_eq!(
                below(&f, at(frame)),
                0,
                "frame {frame} at {speed} m a frame"
            );
        }
        let end = liquid(&sim, 2 * TOP);
        assert!(end.len() as f32 > 0.95 * start as f32);
    }
}

/// A one-polygon ground that rocks from side to side under its liquid.
#[test]
fn a_rocking_ground_keeps_the_liquid_on_it() {
    const END: i32 = 48;
    let tilt = |frame: i32| 0.3 * (0.4 * (frame - 1) as f32).sin();
    let at = [0.5, 0.21, 0.125];
    let mut desc = tank();
    desc.fills
        .push(block_fill([0.0, 0.21, 0.0], [1.0, 0.3, 0.25]));
    let mut setup = scene(desc, END);
    setup.bodies.push(body(BLOCK, BodyKind::Kinematic, at));
    setup
        .colliders
        .push(collider(BodyId(BLOCK), square(0.0, true)));
    let pose = |frame: i32| Pose {
        rotation: [
            0.0,
            0.0,
            (0.5 * tilt(frame)).sin(),
            (0.5 * tilt(frame)).cos(),
        ],
        ..Pose::at(at)
    };
    setup.kinematic_tracks.push(KinematicTrack {
        body: BodyId(BLOCK),
        first_frame: 1,
        poses: (1..=END).map(pose).collect(),
    });
    let sim = run(setup, END);
    for frame in 1..=END {
        let slope = tilt(frame).tan();
        let through = (liquid(&sim, frame).positions.iter())
            .filter(|p| p[1] < at[1] + slope * (p[0] - at[0]) - PAST)
            .count();
        assert_eq!(through, 0, "frame {frame}");
    }
}

/// Points around each ring of [`cup`].
const CUP_SIDES: usize = 32;
/// The cup's outer radius, its height and how thick it is, metres: half
/// a voxel.
const CUP: [f32; 3] = [0.3, 0.5, 0.5 * DX];
const CUP_AT: Vec3 = [0.0, 0.5, 0.0];

/// A round cup, a closed mesh with thickness; its origin is the middle of
/// its underside, away from its centre of mass.
fn cup() -> ColliderShape {
    let [r, h, wall] = CUP;
    let ring = |radius: f32, y: f32| {
        (0..CUP_SIDES).map(move |s| {
            let (sin, cos) = (std::f32::consts::TAU * s as f32 / CUP_SIDES as f32).sin_cos();
            [radius * cos, y, radius * sin]
        })
    };
    // Up the outside, over the rim and down the inside.
    let mut points: Vec<Vec3> = [(r, 0.0), (r, h), (r - wall, h), (r - wall, wall)]
        .into_iter()
        .flat_map(|(radius, y)| ring(radius, y))
        .collect();
    let under = points.len() as u32;
    points.extend([[0.0; 3], [0.0, wall, 0.0]]);
    let at = |ring: usize, s: usize| (ring * CUP_SIDES + s % CUP_SIDES) as u32;
    let mut triangles = Vec::new();
    for s in 0..CUP_SIDES {
        for ring in 0..3 {
            let (a, b) = (at(ring, s), at(ring, s + 1));
            let (c, d) = (at(ring + 1, s + 1), at(ring + 1, s));
            triangles.extend([[a, c, b], [a, d, c]]);
        }
        triangles.push([under, at(0, s), at(0, s + 1)]);
        triangles.push([under + 1, at(3, s + 1), at(3, s)]);
    }
    ColliderShape::TriMesh { points, triangles }
}

/// Water in [`cup`], which turns about its origin to `degrees` over ten
/// frames: none of it is ever under the cup or outside its lower half,
/// where it can't get over the rim.
fn a_cup_holds(degrees: f32) {
    const END: i32 = 12;
    let [r, h, wall] = CUP;
    // Within the ring's flat sides.
    let half = 0.65 * (r - wall);
    let mut desc = FlipDesc::new(tank().id, [-1.2, -0.7, -1.2], [1.2, 1.7, 1.2], DX);
    desc.fills.push(block_fill(
        [-half, CUP_AT[1] + wall + 0.01, -half],
        [half, CUP_AT[1] + 0.7 * h, half],
    ));
    desc.reseed = true;
    desc.keep_sheets = true;
    let mut setup = scene(desc, END);
    setup.bodies.push(body(BLOCK, BodyKind::Kinematic, CUP_AT));
    setup.colliders.push(collider(BodyId(BLOCK), cup()));
    let turn = |frame: i32| degrees.to_radians() * ((frame - 1) as f32 / 10.0).min(1.0);
    setup.kinematic_tracks.push(KinematicTrack {
        body: BodyId(BLOCK),
        first_frame: 1,
        poses: (1..=END)
            .map(|frame| Pose {
                rotation: [
                    (0.5 * turn(frame)).sin(),
                    0.0,
                    0.0,
                    (0.5 * turn(frame)).cos(),
                ],
                ..Pose::at(CUP_AT)
            })
            .collect(),
    });
    let sim = run(setup, END);
    let start = liquid(&sim, 1).len();
    for frame in 1..=END {
        let (sin, cos) = turn(frame).sin_cos();
        let f = liquid(&sim, frame);
        let out = (f.positions.iter())
            .filter(|p| {
                let (y, z) = (p[1] - CUP_AT[1], p[2]);
                let (up, side) = (y * cos + z * sin, z * cos - y * sin);
                up < -PAST || (up < 0.5 * h && p[0].hypot(side) > r + PAST)
            })
            .count();
        assert_eq!(out, 0, "{degrees} degrees, frame {frame}");
    }
    assert!(liquid(&sim, END).len() as f32 > 0.95 * start as f32);
}

both_solvers! {
    fn a_still_cup_thinner_than_a_voxel_holds_water() {
        a_cup_holds(0.0);
    }

    fn a_tipping_cup_thinner_than_a_voxel_holds_water() {
        a_cup_holds(-122.0);
    }
}

/// A tank full to above a shelf without thickness: both sides are wet,
/// nothing goes through it, and it stays still.
#[test]
fn a_shelf_under_water_keeps_the_two_sides_apart() {
    let y = 5.3 * DX;
    let mut desc = tank();
    desc.fills.push(block_fill([0.0; 3], [1.0, 0.375, 0.25]));
    let setup = with_body(scene(desc, SETTLED), square(0.0, false), [0.5, y, 0.125]);
    let sim = run(setup, SETTLED);
    let start = liquid(&sim, 1);
    let end = liquid(&sim, SETTLED);
    let was: std::collections::HashMap<u64, bool> = (start.ids.iter().copied())
        .zip(start.positions.iter().map(|p| p[1] > y))
        .collect();
    let crossed = (end.ids.iter().zip(&end.positions))
        .filter(|(id, p)| was.get(id).is_some_and(|&above| above != (p[1] > y)))
        .count();
    assert_eq!(crossed, 0);
    assert!(end.len() as f32 > 0.95 * start.len() as f32);
    assert!(fastest(&end) < 0.2, "{}", fastest(&end));
}

#[test]
#[ignore = "a probe: cargo test --release -p operandi-physics thin_speed_probe -- --ignored --nocapture"]
fn thin_speed_probe() {
    const FRAMES: i32 = 12;
    let thick = ColliderShape::Box {
        half_extents: [2.0, 0.5, 2.0],
    };
    for (what, shape, y) in [("box", thick, -0.4), ("polygon", square(0.0, false), 0.1)] {
        let mut desc = FlipDesc::new(tank().id, [0.0; 3], [1.0, 1.0, 1.0], 1.0 / 48.0);
        desc.fills
            .push(block_fill([0.0, 0.1, 0.0], [0.4, 0.8, 1.0]));
        let setup = with_body(scene(desc, FRAMES), shape, [0.5, y, 0.5]);
        let at = std::time::Instant::now();
        let sim = run(setup, FRAMES);
        let each = at.elapsed().as_secs_f64() / f64::from(FRAMES - 1);
        println!(
            "{what}: {} particles, {each:.2} s a frame",
            liquid(&sim, FRAMES).len()
        );
    }
}
