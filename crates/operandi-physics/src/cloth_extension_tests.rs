//! The cloth extension point (`cloth_extension.rs`), proved with the test
//! kind in `test_worlds.rs`: an extension can add points, hold points
//! after the constraints each substep, add an energy to VBD's sweeps
//! (with or without Chebyshev acceleration), leave out the cloth's own
//! springs, give the masses, lose parts when points burn, and a run with
//! one resumes from a saved file exactly.

use std::sync::atomic::AtomicBool;

use crate::cloth_extension::ClothExtensionDesc;
use crate::cloth_tests::{CLOTH, SECOND, cloth, grid, run, scene};
use crate::opsim_tests::scratch;
use crate::rules::{RuleDesc, RuleTarget};
use crate::test_worlds::{CLOTH_KIND, Tug};
use crate::values::REMOVE;
use crate::*;

const N: u32 = 11;

/// A 1 m curtain in the XY plane from y = 1.5 to 2.5, its top row pinned.
fn curtain(solver: ClothSolver) -> ClothDesc {
    let (points, triangles) = grid(N, 1.0, [0.0, 2.0, 0.0], true);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.pinned = (0..N).collect();
    desc.solver = solver;
    desc.substeps = 10;
    desc
}

/// The bottom-left corner.
const CORNER: u32 = N * (N - 1);

fn tugged(solver: ClothSolver, tug: Tug) -> ClothDesc {
    let mut desc = curtain(solver);
    desc.extensions = vec![ClothExtensionDesc::new(CLOTH_KIND, &tug)];
    desc
}

fn corner_at(desc: ClothDesc, frame: i32) -> [f32; 3] {
    cloth(&run(scene(desc, frame), frame), frame).positions[CORNER as usize]
}

#[test]
fn a_cloth_without_extensions_writes_none() {
    let json = serde_json::to_string(&curtain(ClothSolver::Xpbd)).unwrap();
    assert!(!json.contains("extensions"), "old setups keep their hash");
}

#[test]
fn an_extension_of_unknown_kind_is_refused() {
    let mut desc = curtain(ClothSolver::Xpbd);
    desc.extensions = vec![ClothExtensionDesc::new("no_such_kind", &())];
    let err = Simulation::new(scene(desc, 10)).err().expect("refused");
    assert!(err.to_string().contains("no_such_kind"), "{err}");
}

#[test]
fn an_extension_adds_a_point_that_hangs_on_its_line() {
    let below = [-0.5, 1.3, 0.0];
    let tug = Tug {
        add: Some(below),
        link: CORNER,
        ..Tug::default()
    };
    let sim = run(scene(tugged(ClothSolver::Xpbd, tug), SECOND), SECOND);
    let c = cloth(&sim, SECOND);
    assert_eq!(c.positions.len(), (N * N + 1) as usize);
    let (added, corner) = (c.positions[(N * N) as usize], c.positions[CORNER as usize]);
    assert!(added[1] < corner[1], "it hangs below: {added:?} {corner:?}");
    let length = crate::cloth_tests::length(added, corner);
    assert!((length - 0.2).abs() < 0.05, "on its line: {length}");
}

#[test]
fn after_the_constraints_an_extension_holds_a_point() {
    for solver in [ClothSolver::Xpbd, ClothSolver::VBD] {
        let free = corner_at(curtain(solver), SECOND);
        let tug = Tug {
            floor: Some((CORNER, 2.2)),
            ..Tug::default()
        };
        let held = corner_at(tugged(solver, tug), SECOND);
        assert!(free[1] < 1.6, "{solver:?}: it hangs: {free:?}");
        assert!(held[1] > 2.19, "{solver:?}: held up: {held:?}");
    }
}

fn anchored(chebyshev: Option<f32>) -> Tug {
    Tug {
        anchor: Some((CORNER, [2.0, 1.5, 0.0], 1.0e3)),
        chebyshev,
        ..Tug::default()
    }
}

#[test]
fn an_extensions_energy_joins_the_vbd_sweeps() {
    let plain = corner_at(tugged(ClothSolver::VBD, anchored(None)), SECOND);
    assert!(plain[0] > 0.3, "pulled toward x = 2: {plain:?}");
    // XPBD has no energies: the corner just hangs.
    let xpbd = corner_at(tugged(ClothSolver::Xpbd, anchored(None)), SECOND);
    assert!(xpbd[0] < -0.4, "{xpbd:?}");
    let fast = corner_at(tugged(ClothSolver::VBD, anchored(Some(0.5))), SECOND);
    assert!(fast.iter().all(|v| v.is_finite()));
    let apart = crate::cloth_tests::length(fast, plain);
    assert!(
        apart < 0.1,
        "accelerated, about the same: {fast:?} {plain:?}"
    );
}

#[test]
fn an_extension_can_replace_the_springs_and_the_masses() {
    let frames = SECOND / 2;
    for solver in [ClothSolver::Xpbd, ClothSolver::VBD] {
        let start = curtain(solver).points[CORNER as usize];
        let hung = corner_at(curtain(solver), frames);
        let replace = Tug {
            replace: true,
            ..Tug::default()
        };
        let fell = corner_at(tugged(solver, replace), frames);
        // Free fall over half a second is 1.2 m; held by the cloth it
        // swings down by far less.
        assert!(
            start[1] - fell[1] > 1.0,
            "{solver:?}: falls freely: {fell:?}"
        );
        assert!(start[1] - hung[1] < 0.6, "{solver:?}: hangs: {hung:?}");
        let weightless = Tug {
            mass: Some(0.0),
            ..Tug::default()
        };
        let still = corner_at(tugged(solver, weightless), frames);
        assert_eq!(still, start, "{solver:?}: no mass, no move");
    }
}

#[test]
fn a_burnt_point_cuts_an_extension() {
    let middle = N * (N / 2);
    let burn = RuleDesc {
        every_substep: false,
        name: REMOVE.into(),
        target: RuleTarget::Cloth(ClothId(CLOTH)),
        when: "frame <= 1 && abs(@y - 2.0) < 0.06 && @x < -0.45".into(),
        set: REMOVE.into(),
        to: "1".into(),
        points: Vec::new(),
        fields: Vec::new(),
    };
    let corner = |cut_with: Option<u32>| {
        let tug = Tug {
            cut_with,
            ..anchored(None)
        };
        let mut setup = scene(tugged(ClothSolver::VBD, tug), 2 * SECOND);
        setup.rules = vec![burn.clone()];
        let sim = run(setup, 2 * SECOND);
        let c = cloth(&sim, 2 * SECOND);
        assert!(
            c.removed()[middle as usize],
            "the middle row's first point burnt"
        );
        c.positions[CORNER as usize]
    };
    let kept = corner(None);
    let cut = corner(Some(middle));
    assert!(kept[0] > 0.3, "still pulled: {kept:?}");
    assert!(cut[0] < kept[0] - 0.3, "let go: {cut:?} vs {kept:?}");
}

#[test]
fn a_run_with_an_extension_resumes_exactly() {
    let end = SECOND;
    let tug = Tug {
        floor: Some((CORNER, 2.0)),
        ..anchored(Some(0.3))
    };
    let setup = scene(tugged(ClothSolver::VBD, tug), end);
    let straight = run(setup.clone(), end);
    let half = run(setup.clone(), end / 2);
    let path = scratch("cloth-extension").join("c.opsim");
    half.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, setup).unwrap();
    loaded
        .advance_to(end, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(cloth(&loaded, end), cloth(&straight, end));
}

#[test]
fn an_extension_follows_the_cloths_stiffness_value() {
    let pulled = |stiffness: Option<f32>| {
        let tug = Tug {
            driven_anchor: true,
            ..anchored(None)
        };
        let mut desc = tugged(ClothSolver::VBD, tug);
        if let Some(s) = stiffness {
            desc.values.push((crate::values::STIFFNESS.into(), s));
        }
        corner_at(desc, SECOND)
    };
    let (plain, full, off) = (pulled(None), pulled(Some(1.0)), pulled(Some(0.0)));
    assert!(
        plain[0] > 0.3 && full[0] > 0.3,
        "pulled: {plain:?} {full:?}"
    );
    assert!(off[0] < -0.4, "stiffness 0 lets go: {off:?}");
}

#[test]
fn a_carried_point_rides_on_its_carriers() {
    // The corner rides halfway between the top row's two ends.
    let tug = Tug {
        carry: Some((CORNER, [0, N - 1, 0, N - 1], [0.25; 4])),
        ..Tug::default()
    };
    for solver in [ClothSolver::Xpbd, ClothSolver::VBD] {
        let c = corner_at(tugged(solver, tug.clone()), SECOND);
        assert!(
            (c[0]).abs() < 1.0e-4 && (c[1] - 2.5).abs() < 1.0e-4,
            "{solver:?}: {c:?}"
        );
    }
}

#[test]
fn a_point_that_touches_no_bodies_falls_through_them() {
    // A sheet dropped on the ground.
    let (points, triangles) = grid(5, 0.4, [0.0, 0.3, 0.0], false);
    let sheet = || ClothDesc::new(ClothId(CLOTH), points.clone(), triangles.clone());
    let lowest = |desc: ClothDesc| {
        let c = cloth(&run(scene(desc, SECOND), SECOND), SECOND);
        c.positions
            .iter()
            .map(|p| p[1])
            .fold(f32::INFINITY, f32::min)
    };
    let mut through = sheet();
    let tug = Tug {
        untouched: true,
        ..Tug::default()
    };
    through.extensions = vec![ClothExtensionDesc::new(CLOTH_KIND, &tug)];
    assert!(lowest(sheet()) > -0.01, "it lands");
    assert!(lowest(through) < -0.5, "it falls through");
}

#[test]
fn liquid_lifts_a_cloth_by_the_volume_its_points_displace() {
    // A heavy sheet on water sinks; with each point displacing more than
    // its weight in water, it floats.
    let mean_y = |displaced: Option<f32>| {
        let mut flip = FlipDesc::new(FlipId(700), [0.0; 3], [0.6, 0.4, 0.25], 0.02);
        flip.fills = vec![crate::flip_tests::block_fill([0.0; 3], [0.6, 0.2, 0.25])];
        flip.push_bodies = true;
        let (points, triangles) = grid(6, 0.12, [0.3, 0.26, 0.125], false);
        let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
        desc.mass_per_area = 20.0;
        desc.push_bodies = true;
        let tug = Tug {
            displaced,
            ..Tug::default()
        };
        desc.extensions = vec![ClothExtensionDesc::new(CLOTH_KIND, &tug)];
        let mut setup = crate::flip_tests::scene(flip, SECOND);
        setup.cloths.push(desc);
        let c = cloth(&crate::flip_tests::run(setup, SECOND), SECOND);
        c.positions.iter().map(|p| p[1]).sum::<f32>() / c.positions.len() as f32
    };
    // 20 kg/m² over 0.0144 m² and 36 points: 8 g a point; 2e-5 m³ of
    // water is 20 g.
    let (sunk, afloat) = (mean_y(None), mean_y(Some(2.0e-5)));
    assert!(sunk < 0.1, "it sinks: {sunk}");
    assert!(afloat > 0.15, "it floats: {afloat}");
}
