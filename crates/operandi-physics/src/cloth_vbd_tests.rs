//! Vertex Block Descent cloth (`cloth_vbd.rs`): it hangs and drapes like
//! XPBD, stays stiffer at few substeps, falls freely at the right rate and
//! gives the same frames every run.

use crate::cloth_tests::*;
use crate::*;

/// A 1 m curtain hanging from its two top corners, `n` points a side.
fn curtain(n: u32, solver: ClothSolver, substeps: u32) -> ClothDesc {
    let (points, triangles) = grid(n, 1.0, [0.0, 2.0, 0.0], true);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.pinned = vec![0, n - 1];
    desc.solver = solver;
    desc.substeps = substeps;
    desc
}

/// The largest stretch of any edge, as a share of its rest length.
fn worst_stretch(desc: &ClothDesc, c: &ClothFrame) -> f32 {
    let mut worst = 0.0f32;
    for t in &desc.triangles {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            let (a, b) = (a as usize, b as usize);
            let rest = length(desc.points[a], desc.points[b]);
            let now = length(c.positions[a], c.positions[b]);
            worst = worst.max(now / rest - 1.0);
        }
    }
    worst
}

#[test]
fn a_vbd_curtain_hangs_from_its_pins() {
    let desc = curtain(12, ClothSolver::VBD, 10);
    let sim = run(scene(desc.clone(), 2 * SECOND), 2 * SECOND);
    let c = cloth(&sim, 2 * SECOND);
    for &p in &desc.pinned {
        assert_eq!(c.positions[p as usize], desc.points[p as usize], "pin {p}");
    }
    assert!(c.positions.iter().flatten().all(|v| v.is_finite()));
    let bottom = c.positions[12 * 12 - 1];
    assert!(bottom[1] < 1.6, "the free corner dropped: {bottom:?}");
    assert!(c.positions.iter().all(|p| p[1] > 0.0), "above the ground");
    assert!(worst_stretch(&desc, &c) < 0.1);
}

/// The reason for VBD: at few substeps an inextensible cloth stays much
/// closer to its rest lengths than with one XPBD projection a substep.
#[test]
fn vbd_stays_stiffer_than_xpbd_at_few_substeps() {
    let frames = SECOND;
    let stretch = |solver| {
        let desc = curtain(16, solver, 4);
        let sim = run(scene(desc.clone(), frames), frames);
        worst_stretch(&desc, &cloth(&sim, frames))
    };
    let (xpbd, vbd) = (stretch(ClothSolver::Xpbd), stretch(ClothSolver::VBD));
    assert!(vbd < 0.5 * xpbd, "VBD {vbd} vs XPBD {xpbd}");
}

/// With nothing holding it a cloth falls as gravity says: the springs
/// only push points against each other.
#[test]
fn a_free_vbd_cloth_falls_at_gravity() {
    let (points, triangles) = grid(8, 1.0, [0.0, 5.0, 0.0], false);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.solver = ClothSolver::VBD;
    desc.damping = 0.0;
    desc.drag_normal = 0.0;
    desc.drag_tangent = 0.0;
    let frames = 10;
    let sim = run(scene(desc, frames), frames);
    let c = cloth(&sim, frames);
    let t = (frames - 1) as f32 / 24.0;
    let expected = 5.0 - 0.5 * 9.81 * t * t;
    for p in &c.positions {
        assert!((p[1] - expected).abs() < 0.02, "{} vs {expected}", p[1]);
    }
}

#[test]
fn the_same_vbd_cloth_gives_the_same_frames() {
    let desc = curtain(10, ClothSolver::VBD, 6);
    let a = run(scene(desc.clone(), SECOND), SECOND);
    let b = run(scene(desc, SECOND), SECOND);
    assert_eq!(cloth(&a, SECOND), cloth(&b, SECOND));
}

/// A sheet dropped on a box settles on it and stays there, whichever
/// way its quads are split and however few the passes (the case that
/// once flew off: stiff springs folding over the box edge).
#[test]
fn a_vbd_sheet_settles_on_a_box() {
    for fan in [false, true] {
        for passes in [1, 2, 4, 8, 12] {
            settles(passes, fan);
        }
    }
}

fn settles(passes: u32, fan: bool) {
    let n = 9;
    let (points, mut triangles) = grid(n, 1.0, [0.0, 0.8, 0.0], false);
    if fan {
        triangles.clear();
        for j in 0..n - 1 {
            for i in 0..n - 1 {
                let a = j * n + i;
                triangles.push([a, a + n, a + n + 1]);
                triangles.push([a, a + n + 1, a + 1]);
            }
        }
    }
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.solver = ClothSolver::Vbd { passes };
    let mut setup = scene(desc.clone(), 36);
    setup.bodies.push(crate::test_scenes::body(
        10,
        BodyKind::Static,
        [0.0, 0.25, 0.0],
    ));
    setup.colliders.push(crate::test_scenes::collider(
        BodyId(10),
        ColliderShape::Box {
            half_extents: [0.25, 0.25, 0.25],
        },
    ));
    let sim = run(setup, 36);
    for f in [12, 24, 36] {
        let c = cloth(&sim, f);
        let m = c.positions[(n * n / 2) as usize];
        let case = format!("{passes} passes, fan {fan}, frame {f}");
        assert!(m[1] > 0.5 && m[1] < 0.56, "{case}: on the box {m:?}");
        assert!(
            m[0].abs() < 0.05 && m[2].abs() < 0.05,
            "{case}: centred {m:?}"
        );
        let stretch = worst_stretch(&desc, &c);
        assert!(stretch < 0.05, "{case}: stretch {stretch}");
    }
}
