//! Solid soft bodies (`solid.rs`, `solid_tets.rs`): a filled box keeps
//! its shape and volume where a skin collapses, stiffer stands taller,
//! a solid falls freely without changing shape, a pinned bar holds itself
//! out, and the frames are the same every run, with VBD and with XPBD.

use crate::cloth_tests::*;
use crate::solid_fill_tests::boxed;
use crate::*;

/// A 40 cm box filled at 10 cm, its bottom `lift` above the ground.
fn solid_box(solver: ClothSolver, stiffness: f32, lift: f32) -> ClothDesc {
    let (points, triangles) = boxed(3, [0.4; 3], [0.0, 0.2 + lift, 0.0]);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    let mut solid = SolidDesc::new(0.1);
    solid.stiffness = stiffness;
    desc.extensions.push(solid.extension());
    desc.solver = solver;
    desc.substeps = 10;
    desc.drag_normal = 0.0;
    desc.drag_tangent = 0.0;
    desc
}

/// Changes the solid of `desc` (its `solid` extension).
pub(crate) fn change_solid(desc: &mut ClothDesc, change: impl FnOnce(&mut SolidDesc)) {
    let e = (desc.extensions.iter_mut())
        .find(|e| e.kind == crate::solid_extension::KIND)
        .expect("a solid");
    let mut solid: SolidDesc = e.read().unwrap();
    change(&mut solid);
    *e = solid.extension();
}

/// Height of the points' box.
fn height(c: &ClothFrame) -> f32 {
    let ys = c.positions.iter().map(|p| p[1]);
    let (lo, hi) = ys.fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), y| {
        (lo.min(y), hi.max(y))
    });
    hi - lo
}

fn settled(desc: ClothDesc, frames: i32) -> ClothFrame {
    let sim = run(scene(desc, frames), frames);
    cloth(&sim, frames)
}

const SOLVERS: [ClothSolver; 2] = [ClothSolver::VBD, ClothSolver::Xpbd];

#[test]
fn a_solid_box_keeps_its_shape_on_the_ground() {
    for solver in SOLVERS {
        let desc = solid_box(solver, 1.0e5, 0.1);
        let n = desc.points.len();
        let c = settled(desc.clone(), SECOND);
        assert!(
            c.positions.len() > n,
            "{solver:?}: interior points were added"
        );
        assert!(
            c.positions.iter().flatten().all(|v| v.is_finite()),
            "{solver:?}"
        );
        let low = c
            .positions
            .iter()
            .map(|p| p[1])
            .fold(f32::INFINITY, f32::min);
        assert!(
            low > -0.02,
            "{solver:?}: on the ground, not through it: {low}"
        );
        let h = height(&c);
        assert!(h > 0.36, "{solver:?}: stands nearly 40 cm tall: {h}");
        let v = volume(&c.positions[..n], &desc.triangles);
        assert!(
            (v / 0.064 - 1.0).abs() < 0.1,
            "{solver:?}: keeps its volume: {v}"
        );
    }
}

#[test]
fn a_stiffer_solid_sags_less() {
    let sag = |stiffness| {
        let mut desc = solid_box(ClothSolver::VBD, stiffness, 0.0);
        // A long bar on the ground isn't needed: a soft box squats.
        desc.damping = 2.0;
        0.4 - height(&settled(desc, SECOND))
    };
    let (soft, stiff) = (sag(5.0e3), sag(1.0e6));
    assert!(soft > 0.02, "jelly squats under its weight: {soft}");
    assert!(stiff < 0.5 * soft, "rubber squats less: {stiff} vs {soft}");
}

/// The tetrahedra only push points against each other: free in the air a
/// solid falls as gravity says and keeps its rest shape.
#[test]
fn a_free_solid_falls_at_gravity() {
    for solver in SOLVERS {
        let mut desc = solid_box(solver, 1.0e5, 5.0);
        desc.damping = 0.0;
        let frames = 10;
        let c = settled(desc.clone(), frames);
        let t = (frames - 1) as f32 / 24.0;
        let drop = 0.5 * 9.81 * t * t;
        for (p, q) in c.positions.iter().zip(&desc.points) {
            assert!(
                (q[1] - drop - p[1]).abs() < 0.01,
                "{solver:?}: {p:?} from {q:?}"
            );
            assert!(
                (p[0] - q[0]).abs() < 1.0e-3 && (p[2] - q[2]).abs() < 1.0e-3,
                "{solver:?}"
            );
        }
    }
}

/// A bar held at one end stands out and droops by about what beam theory
/// says (w L⁴ / 8 E I, Euler-Bernoulli): the tetrahedra give it a real
/// bending stiffness from its thickness.
#[test]
fn a_pinned_solid_bar_holds_itself_out() {
    const STIFFNESS: f32 = 1.0e7;
    let (points, triangles) = boxed(4, [1.0, 0.2, 0.2], [0.5, 1.0, 0.0]);
    let pinned: Vec<u32> = (0..points.len() as u32)
        .filter(|&i| points[i as usize][0] < 1.0e-4)
        .collect();
    let tip = (0..points.len())
        .max_by(|&a, &b| points[a][0].total_cmp(&points[b][0]))
        .unwrap();
    let mut desc = ClothDesc::new(ClothId(CLOTH), points.clone(), triangles);
    let mut solid = SolidDesc::new(0.07);
    solid.stiffness = STIFFNESS;
    desc.extensions.push(solid.extension());
    desc.solver = ClothSolver::VBD;
    desc.pinned = pinned;
    desc.damping = 2.0;
    // Stiff and long: more substeps (`solid.rs`).
    desc.substeps = 40;
    let c = settled(desc, SECOND);
    let dropped = points[tip][1] - c.positions[tip][1];
    // 1 m long, 20 cm square, water's density.
    const STIFFNESS_I: f32 = STIFFNESS * 0.2 * 0.2 * 0.2 * 0.2 / 12.0;
    let theory = 1000.0 * 9.81 * 0.04 / (8.0 * STIFFNESS_I);
    assert!(
        // Linear tetrahedra three across are stiffer than a beam.
        dropped > 0.4 * theory && dropped < 1.5 * theory,
        "the tip droops {dropped} m, beam theory {theory} m"
    );
}

#[test]
fn the_same_solid_gives_the_same_frames() {
    for solver in SOLVERS {
        let desc = solid_box(solver, 1.0e5, 0.1);
        let a = run(scene(desc.clone(), 12), 12);
        let b = run(scene(desc, 12), 12);
        assert_eq!(cloth(&a, 12), cloth(&b, 12), "{solver:?}");
    }
}

#[test]
fn bad_solid_settings_are_refused() {
    for change in [
        |s: &mut SolidDesc| s.poisson = 0.5,
        |s: &mut SolidDesc| s.stiffness = 0.0,
        |s: &mut SolidDesc| s.density = -1.0,
        |s: &mut SolidDesc| s.cell = 0.0,
        |s: &mut SolidDesc| s.tets = vec![[0, 1, 2, 9999]],
    ] {
        let mut desc = solid_box(ClothSolver::VBD, 1.0e5, 0.1);
        change_solid(&mut desc, change);
        assert!(Simulation::new(scene(desc, 2)).is_err());
    }
}

#[test]
fn a_resumed_solid_matches_one_run_straight_through() {
    use std::sync::atomic::AtomicBool;
    let setup = scene(solid_box(ClothSolver::VBD, 1.0e5, 0.3), 2 * SECOND);
    let straight = run(setup.clone(), 2 * SECOND);
    let mut half = Simulation::new(setup.clone()).unwrap();
    half.advance_to(SECOND, &AtomicBool::new(false), |_| {})
        .unwrap();
    let path = crate::opsim_tests::scratch("solid-resume").join("s.opsim");
    half.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, setup).unwrap();
    loaded
        .advance_to(2 * SECOND, &AtomicBool::new(false), |_| {})
        .unwrap();
    for f in [SECOND + 3, 2 * SECOND] {
        assert_eq!(cloth(&straight, f), cloth(&loaded, f), "frame {f}");
    }
}

/// A solid dropped on a light box on the ground pushes it into the
/// ground and leans on it, like any cloth with Push Bodies.
#[test]
fn a_solid_lands_on_a_dynamic_box_and_pushes_it() {
    const BOX: BodyId = BodyId(50);
    let mut desc = solid_box(ClothSolver::VBD, 1.0e5, 0.6);
    // Off the box's middle, so the box tips or slides.
    for p in &mut desc.points {
        p[0] += 0.15;
    }
    desc.push_bodies = true;
    let mut setup = scene(desc, SECOND);
    let mut b = crate::test_scenes::body(BOX.0, BodyKind::Dynamic, [0.0, 0.1, 0.0]);
    b.mass = MassSpec::Density(100.0);
    setup.bodies.push(b);
    let half_extents = [0.1; 3];
    setup.colliders.push(crate::test_scenes::collider(
        BOX,
        ColliderShape::Box { half_extents },
    ));
    let sim = run(setup.clone(), SECOND);
    let moved = sim.frame(SECOND).unwrap().state.body(BOX).unwrap().pose;
    let still = moved.position == [0.0, 0.1, 0.0] && moved.rotation == IDENTITY_QUAT;
    assert!(!still, "the box felt the solid: {moved:?}");
    let c = cloth(&sim, SECOND);
    let low = c
        .positions
        .iter()
        .map(|p| p[1])
        .fold(f32::INFINITY, f32::min);
    assert!(low > -0.02, "the solid stays above the ground: {low}");
}

/// The points' `stiffness` value scales the tetrahedra like it scales a
/// skin's springs, and `restScale` grows the solid's rest shape.
#[test]
fn values_soften_and_grow_a_solid() {
    let height_with = |values: Vec<(String, f32)>| {
        let mut desc = solid_box(ClothSolver::VBD, 1.0e5, 0.0);
        desc.damping = 2.0;
        desc.values = values;
        height(&settled(desc, SECOND))
    };
    let plain = height_with(Vec::new());
    let soft = height_with(vec![("stiffness".into(), 0.05)]);
    assert!(soft < plain - 0.02, "softer squats more: {soft} vs {plain}");
    let grown = height_with(vec![("restScale".into(), 1.25)]);
    assert!(
        grown > plain + 0.05,
        "a bigger rest shape stands taller: {grown} vs {plain}"
    );
}

/// A detailed ball carried by a coarse cage falls, lands, keeps its
/// shape and rests its own surface on the ground (the cage's corners
/// reach past it and go through), at a fraction of the cost of simulating every point.
#[test]
fn a_caged_ball_lands_and_keeps_its_shape() {
    let (points, triangles) = crate::solid_fill_tests::ball(0.25, [0.0, 0.5, 0.0], 4);
    let n = points.len();
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles.clone());
    let mut solid = SolidDesc::new(0.1);
    solid.cage = true;
    desc.extensions.push(solid.extension());
    desc.solver = ClothSolver::VBD;
    desc.substeps = 10;
    desc.damping = 1.0;
    let c = settled(desc.clone(), SECOND);
    assert!(c.positions.len() < n + n / 4, "the cage adds few points");
    let low = c.positions[..n]
        .iter()
        .map(|p| p[1])
        .fold(f32::INFINITY, f32::min);
    assert!(low > -0.005 && low < 0.03, "it rests on the ground: {low}");
    let v = volume(&c.positions[..n], &triangles);
    let rest = volume(&desc.points, &triangles);
    assert!(
        (v / rest - 1.0).abs() < 0.1,
        "keeps its volume: {v} of {rest}"
    );
}

/// A caged bar pinned at one end holds itself out: the pins carry the
/// cage's corners round them.
#[test]
fn a_pinned_caged_bar_holds_itself_out() {
    let (points, triangles) = boxed(10, [1.0, 0.2, 0.2], [0.5, 1.0, 0.0]);
    let pinned: Vec<u32> = (0..points.len() as u32)
        .filter(|&i| points[i as usize][0] < 1.0e-4)
        .collect();
    let tip = (0..points.len())
        .max_by(|&a, &b| points[a][0].total_cmp(&points[b][0]))
        .unwrap();
    let mut desc = ClothDesc::new(ClothId(CLOTH), points.clone(), triangles);
    let mut solid = SolidDesc::new(0.1);
    solid.cage = true;
    solid.stiffness = 1.0e7;
    desc.extensions.push(solid.extension());
    desc.solver = ClothSolver::VBD;
    desc.pinned = pinned;
    desc.damping = 2.0;
    desc.substeps = 40;
    let c = settled(desc, SECOND);
    let dropped = points[tip][1] - c.positions[tip][1];
    assert!(
        dropped > 0.0 && dropped < 0.2,
        "the tip droops a little: {dropped} m"
    );
}

/// The caged ball thrown at a Mesh floor at 6 m/s with a Thickness of
/// 4 mm: it goes further than that in a substep, and a Mesh has no
/// inside, so its carried points must stop where they crossed it, as a
/// cloth's own points do.
#[test]
fn a_fast_caged_ball_stops_on_a_thin_mesh_floor() {
    let (points, triangles) = crate::solid_fill_tests::ball(0.25, [0.0, 0.5, 0.0], 4);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    let mut solid = SolidDesc::new(0.1);
    solid.cage = true;
    desc.extensions.push(solid.extension());
    desc.solver = ClothSolver::VBD;
    desc.thickness = 0.004;
    desc.start_velocity = [0.0, -6.0, 0.0];
    let n = desc.points.len();
    let mut setup = crate::cloth_tests::scene(desc, 24);
    setup.colliders[0].offset = Default::default();
    setup.colliders[0].shape = ColliderShape::TriMesh {
        points: vec![
            [-3.0, 0.5, -3.0],
            [3.0, 0.5, -3.0],
            [3.0, 0.5, 3.0],
            [-3.0, 0.5, 3.0],
        ],
        triangles: vec![[0, 2, 1], [0, 3, 2]],
    };
    let sim = crate::cloth_tests::run(setup, 24);
    for f in 1..=24 {
        let c = &sim.frame(f).unwrap().state.cloths[0];
        let low = c.positions[..n]
            .iter()
            .map(|p| p[1])
            .fold(f32::MAX, f32::min);
        assert!(low > -0.02, "frame {f}: through the floor, {low}");
    }
}

/// A ball of rings and sides around the vertical, the same to all sides.
fn round_ball(radius: f32, y: f32, rings: u32, sides: u32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let mut points = vec![[0.0, y + radius, 0.0]];
    for r in 1..rings {
        let (out, up) = (r as f32 / rings as f32 * std::f32::consts::PI).sin_cos();
        for s in 0..sides {
            let (z, x) = (s as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
            points.push([radius * out * x, y + radius * up, radius * out * z]);
        }
    }
    points.push([0.0, y - radius, 0.0]);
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

/// A stiff caged ball dropped straight down on a flat floor bounces
/// straight up. With the cage's diagonals all one way, or with the first
/// point to land taking the whole blow, it went off to one side.
#[test]
fn a_caged_ball_dropped_straight_bounces_straight() {
    const FRAMES: i32 = 10;
    let (points, triangles) = round_ball(0.15, 0.3, 12, 24);
    let n = points.len();
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    let mut solid = SolidDesc::new(0.05);
    solid.cage = true;
    solid.stiffness = 1.0e6;
    desc.extensions.push(solid.extension());
    desc.solver = ClothSolver::VBD;
    desc.substeps = 40;
    desc.thickness = 0.004;
    desc.start_velocity = [0.0, -4.0, 0.0];
    let sim = crate::cloth_tests::run(crate::cloth_tests::scene(desc, FRAMES), FRAMES);
    let mean = |f: i32, axis: usize| {
        let c = &sim.frame(f).unwrap().state.cloths[0];
        c.positions[..n].iter().map(|p| p[axis]).sum::<f32>() / n as f32
    };
    let (x, y, z) = (mean(FRAMES, 0), mean(FRAMES, 1), mean(FRAMES, 2));
    println!("caged ball after its bounce: {x:.4} {y:.4} {z:.4}");
    assert!(y > 0.3, "it bounced: {y}");
    assert!(x.hypot(z) < 0.01, "straight up: {x} {z}");
}
