//! Stitch Mesh (spec STM-01..STM-14): a Stitch Generator lays copies of a
//! small mesh along curves or edges, resting on an alignment mesh.
//! Acceptance criteria:
//!
//! 1. The four Placement Modes space stitches as measured, on open, bent
//!    and closed curves (STM-02, STM-03).
//! 2. A stitch lies along the curve, up from the surface, and Surface
//!    Offset pushes it in (STM-03).
//! 3. Cross, V, Baseball and Double give the measured counts, places and
//!    turns (STM-04, STM-09..STM-11); wrong pairs are refused.
//! 4. The clean rules: moved once, variation a share of one step, variants
//!    turn back, a freeze hides the live stitches, both sets follow the
//!    mode, the stitch's length is that of its smooth shape.
//! 5. The commands set stitches up from the selection, in one undo step,
//!    and say what is missing (STM-06, STM-08).
//! 6. Edits to the curves, edges, surface and stitch mesh show at once
//!    (STM-07, STM-12).
//! 7. Save, reopen, undo, redo and duplicating keep the stitches.
//! 8. Stitch Holes dent the measured depth at both ends of every stitch, in
//!    any surface they reach, and follow the stitches (STM-14).
use glam::{DMat4, DQuat, DVec3};
use operandi_core::curves::CurveKind;
use operandi_core::duplication::generator::{self, Generator};
use operandi_core::duplication::stitch::{self, Double, Pattern, Placement, Stitch};
use operandi_core::evaluate::Purpose;
use operandi_core::item_list::AddItemKind;
use operandi_core::*;

const SMOOTH: CurveKind = CurveKind::Curve {
    start_control: false,
    end_control: false,
};
/// The spec's stitch: 0.1 m along Y.
const STITCH: DVec3 = DVec3::new(0.02, 0.1, 0.02);

fn at(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn meter() -> Mesh {
    curve_edit::curve_mesh(vec![DVec3::ZERO, at(1., 0., 0.)], false, SMOOTH)
}

/// A 20 m square facing up.
fn floor() -> Mesh {
    let mut m = Mesh {
        vertices: vec![
            at(-10., 0., 10.),
            at(10., 0., 10.),
            at(10., 0., -10.),
            at(-10., 0., -10.),
        ],
        ..Default::default()
    };
    let mut face = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().faces[0].clone();
    face.vertices = vec![0, 1, 2, 3];
    face.uv = None;
    m.faces.push(face);
    m
}

struct Ids {
    curve: u64,
    surface: u64,
    shape: u64,
    stitches: u64,
    instancer: u64,
}

fn add_mesh(e: &mut Editor, name: &str, mesh: Mesh) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let id = e.scene.selection.item.unwrap();
    let item = e.scene.item_mut(id).unwrap();
    item.name = name.into();
    item.mesh = mesh.into();
    id
}

/// The curves, the floor and the spec's stitch, picked in that order.
fn picked(curve: Mesh, surface: Mesh) -> (Editor, [u64; 3]) {
    let mut e = Editor::default();
    let ids = [
        add_mesh(&mut e, "Seam", curve),
        add_mesh(&mut e, "Sofa", surface),
        add_mesh(
            &mut e,
            "Thread",
            Mesh::box_mesh(DVec3::ZERO, STITCH, 0).unwrap(),
        ),
    ];
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    // The first id is the last picked.
    e.dispatch(Command::SelectItems(vec![ids[2], ids[0], ids[1]]))
        .unwrap();
    e.history.undo.clear();
    (e, ids)
}

fn line(e: &mut Editor, text: &str) -> Result<()> {
    command_line::run_line(e, text)
        .expect("a headless command line")
        .map(|_| ())
}

fn on(curve: Mesh, surface: Mesh, change: impl FnOnce(&mut Generator)) -> (Editor, Ids) {
    let (mut e, [curve, surface, shape]) = picked(curve, surface);
    line(&mut e, "stitchPtGen.addNew").unwrap();
    let stitches = e.scene.selection.item.unwrap();
    let ids = Ids {
        curve,
        surface,
        shape,
        stitches,
        instancer: instancer(&e, stitches),
    };
    set(&mut e, &ids, change).unwrap();
    (e, ids)
}

fn meter_with(change: impl FnOnce(&mut Stitch)) -> (Editor, Ids) {
    on(meter(), floor(), |g| change(g.stitch.as_mut().unwrap()))
}

fn instancer(e: &Editor, stitches: u64) -> u64 {
    let reads = |i: &&Item| {
        i.replicator
            .as_ref()
            .is_some_and(|r| r.point_source == stitches)
    };
    e.scene.items.iter().find(reads).unwrap().id
}

fn settings(e: &Editor, id: u64) -> &Generator {
    e.scene.item(id).unwrap().generator.as_deref().unwrap()
}

fn set(e: &mut Editor, ids: &Ids, change: impl FnOnce(&mut Generator)) -> Result<()> {
    let mut g = settings(e, ids.stitches).clone();
    change(&mut g);
    e.dispatch(Command::SetGenerator {
        item: ids.stitches,
        settings: Box::new(g),
    })
}

fn change(e: &mut Editor, ids: &Ids, change: impl FnOnce(&mut Stitch)) {
    set(e, ids, |g| change(g.stitch.as_mut().unwrap())).unwrap();
}

/// The stitches as the view and a render show them (they must agree with
/// each other and with the count in Properties).
fn shown(e: &Editor, ids: &Ids) -> Vec<DMat4> {
    let of = |purpose| {
        let s = e.evaluated(purpose);
        let copy = |i: &&Item| replicator::copy_replicator(i.id) == Some(ids.instancer);
        let places = s.items.iter().filter(copy);
        places
            .map(|i| s.world_matrix(i.id).unwrap())
            .collect::<Vec<_>>()
    };
    let view = of(Purpose::Display { base_edit: None });
    let render = of(Purpose::Final);
    assert_eq!(view.len(), render.len());
    for (a, b) in view.iter().zip(&render) {
        assert!(a.abs_diff_eq(*b, 1e-9), "{a} vs {b}");
    }
    let before = e.before_replicators(Purpose::Final);
    assert_eq!(
        generator::generated_count(&before, ids.stitches),
        view.len() as u64
    );
    view
}

fn places(e: &Editor, ids: &Ids) -> Vec<DVec3> {
    shown(e, ids).iter().map(|m| m.w_axis.truncate()).collect()
}

fn count(e: &Editor, ids: &Ids) -> usize {
    shown(e, ids).len()
}

/// `got` in order against `want`, to the spec's four decimals.
fn near(got: &[DVec3], want: &[DVec3]) {
    within(got, want, 2e-4);
}

fn within(got: &[DVec3], want: &[DVec3], most: f64) {
    assert_eq!(got.len(), want.len(), "{got:?}");
    for (g, w) in got.iter().zip(want) {
        assert!(g.abs_diff_eq(*w, most), "{got:?} vs {want:?}");
    }
}

fn along_x(xs: impl IntoIterator<Item = f64>) -> Vec<DVec3> {
    xs.into_iter().map(|x| at(x, 0., 0.)).collect()
}

fn y_axis(m: &DMat4) -> DVec3 {
    m.y_axis.truncate().normalize()
}

// ---------------------------------------------------------- 1, 2

#[test]
fn defaults_are_the_measured_ones() {
    let g = Generator::of(generator::GeneratorKind::Stitch);
    let s = g.stitch.as_deref().unwrap();
    assert_eq!((s.placement, s.count), (Placement::StitchSize, 20));
    assert_eq!((g.spacing, g.seed, s.offset), (0.5, 1234, 0.));
    assert_eq!((s.gap_scale, s.turn), (100., 45.));
    assert_eq!(
        (s.vary_placement, s.vary_rotation, s.vary_scale),
        (0., 0., 0.)
    );
    let d = Double::default();
    assert_eq!(d.radius, 0.001);
    assert!(d.remove_center && d.positive && d.negative);
}

#[test]
fn placement_modes_space_a_straight_meter_as_measured() {
    let (mut e, ids) = meter_with(|_| {});
    let step = |n: usize, d: f64| along_x((0..n).map(move |k| k as f64 * d));
    near(&places(&e, &ids), &step(11, 0.1));
    change(&mut e, &ids, |s| s.gap_scale = 200.);
    near(&places(&e, &ids), &step(6, 0.2));
    set(&mut e, &ids, |g| {
        g.spacing = 0.3;
        g.stitch.as_mut().unwrap().placement = Placement::SpacingDistance;
    })
    .unwrap();
    near(&places(&e, &ids), &step(4, 0.3));
    for (n, want) in [(5, step(5, 0.25)), (1, step(1, 0.)), (0, vec![])] {
        change(&mut e, &ids, |s| {
            s.placement = Placement::StitchCount;
            s.count = n;
        });
        near(&places(&e, &ids), &want);
    }
    for (n, want) in [(1, 39), (4, 157)] {
        change(&mut e, &ids, |s| {
            s.placement = Placement::StitchesPerInch;
            s.count = n;
        });
        let got = places(&e, &ids);
        assert_eq!(got.len(), want);
        near(&got[want - 1..], &along_x([1.]));
    }
    for d in [0., -1.] {
        set(&mut e, &ids, |g| {
            g.spacing = d;
            g.stitch.as_mut().unwrap().placement = Placement::SpacingDistance;
        })
        .unwrap();
        assert_eq!(count(&e, &ids), 0);
    }
}

#[test]
fn bent_and_closed_curves_match_the_measured_places() {
    // The measured places are up to 1 in 1,000 of the curve's length along it
    // from exactly even ones (a coarser length than ours); across it they
    // agree.
    const BENT: f64 = 1e-3;
    const SQUARE: f64 = 5e-3;
    let five = |s: &mut Generator| {
        let s = s.stitch.as_mut().unwrap();
        s.placement = Placement::StitchCount;
        s.count = 5;
    };
    let bent = vec![
        DVec3::ZERO,
        at(0.3, 0., 0.),
        at(0.6, 0., -0.3),
        at(0.6, 0., -0.6),
    ];
    let (e, ids) = on(curve_edit::curve_mesh(bent, false, SMOOTH), floor(), five);
    within(
        &places(&e, &ids),
        &[
            DVec3::ZERO,
            at(0.2571, 0., 0.0152),
            at(0.4727, 0., -0.1288),
            at(0.6153, 0., -0.3432),
            at(0.6, 0., -0.6),
        ],
        BENT,
    );
    // The spec gives the places, not which corner the square starts at or
    // which way round it runs: the first place is the start.
    let square = vec![
        at(0., 0., -1.),
        DVec3::ZERO,
        at(1., 0., 0.),
        at(1., 0., -1.),
    ];
    let (e, ids) = on(curve_edit::curve_mesh(square, true, SMOOTH), floor(), five);
    within(
        &places(&e, &ids),
        &[
            at(0., 0., -1.),
            at(-0.0891, 0., -0.1843),
            at(0.6087, 0., 0.1212),
            at(1.122, 0., -0.3983),
            at(0.8105, 0., -1.09),
        ],
        SQUARE,
    );
}

#[test]
fn each_curve_and_the_seam_of_a_closed_one_count_alone() {
    let square = vec![
        DVec3::ZERO,
        at(1., 0., 0.),
        at(1., 0., -1.),
        at(0., 0., -1.),
    ];
    let square = curve_edit::curve_mesh(square, true, CurveKind::Line);
    let (mut e, ids) = on(square, floor(), |g| {
        g.stitch.as_mut().unwrap().placement = Placement::SpacingDistance;
        g.spacing = 0.3;
    });
    // 4 m / 0.3 m, rounded down.
    assert_eq!(count(&e, &ids), 13);
    change(&mut e, &ids, |s| {
        s.placement = Placement::StitchCount;
        s.count = 8;
    });
    let corners = places(&e, &ids);
    near(&corners[..3], &along_x([0., 0.5, 1.]).to_vec());
    assert_eq!(corners.len(), 8);
    let mut two = meter();
    append_mesh(
        &mut two,
        curve_edit::curve_mesh(vec![at(0., 0., 2.), at(3., 0., 2.)], false, SMOOTH),
    )
    .unwrap();
    let (e, ids) = on(two, floor(), |_| {});
    assert_eq!(count(&e, &ids), 11 + 31);
}

#[test]
fn a_stitch_lies_back_along_the_curve_and_up_from_the_surface() {
    let (mut e, ids) = meter_with(|s| s.offset = 0.03);
    let m = shown(&e, &ids)[4];
    let axes = [m.x_axis, m.y_axis, m.z_axis].map(|a| a.truncate());
    for (got, want) in axes
        .iter()
        .zip([at(0., 0., -1.), at(-1., 0., 0.), at(0., 1., 0.)])
    {
        assert!(got.abs_diff_eq(want, 1e-9), "{axes:?}");
    }
    // Into the surface.
    assert!((m.w_axis.y + 0.03).abs() < 1e-9);
    // On the nearest point of the surface, not on the curve, and up along
    // the face it is on, whichever side the curve is.
    change(&mut e, &ids, |s| s.offset = 0.);
    for y in [0.4, -0.4] {
        e.scene.item_mut(ids.curve).unwrap().transform.translation.y = y;
        let m = shown(&e, &ids)[4];
        assert!(m.w_axis.y.abs() < 1e-9 && m.z_axis.y > 0.999);
    }
    // Past the border they pile up on it.
    e.scene.item_mut(ids.curve).unwrap().transform.translation.x = 50.;
    assert!(places(&e, &ids).iter().all(|p| (p.x - 10.).abs() < 1e-9));
}

#[test]
fn corners_take_the_direction_in_on_curves_and_out_on_edges() {
    let corner = at(1., 0., 0.);
    let points = vec![DVec3::ZERO, corner, corner, at(1., 0., -1.)];
    // A stitch each metre: the second is on the corner.
    let meters = |g: &mut Generator| {
        g.stitch.as_mut().unwrap().placement = Placement::SpacingDistance;
        g.spacing = 1.;
    };
    let (e, ids) = on(
        curve_edit::curve_mesh(points, false, SMOOTH),
        floor(),
        meters,
    );
    assert!(y_axis(&shown(&e, &ids)[1]).abs_diff_eq(at(-1., 0., 0.), 1e-6));
    let points = vec![DVec3::ZERO, corner, at(1., 0., -1.)];
    let straight = curve_edit::curve_mesh(points, false, CurveKind::Line);
    let (e, ids) = on(straight, floor(), meters);
    assert!(y_axis(&shown(&e, &ids)[1]).abs_diff_eq(at(0., 0., 1.), 1e-6));
}

// ---------------------------------------------------------- 3

const LEAN: f64 = std::f64::consts::FRAC_1_SQRT_2;

#[test]
fn cross_lays_two_sets_on_the_same_places() {
    let (mut e, ids) = meter_with(|s| {
        s.pattern = Pattern::Cross;
        s.insets = [0.01, 0.03];
        // No effect on Cross and V.
        s.gap_scale = 200.;
    });
    let all = shown(&e, &ids);
    assert_eq!(all.len(), 30);
    for (k, (a, b)) in all[..15].iter().zip(&all[15..]).enumerate() {
        let x = k as f64 * 0.1 * LEAN;
        assert!(a.w_axis.truncate().abs_diff_eq(at(x, -0.01, 0.), 1e-9));
        assert!(b.w_axis.truncate().abs_diff_eq(at(x, -0.03, 0.), 1e-9));
        assert!(y_axis(a).abs_diff_eq(at(-LEAN, 0., -LEAN), 1e-9));
        assert!(y_axis(b).abs_diff_eq(at(-LEAN, 0., LEAN), 1e-9));
    }
    change(&mut e, &ids, |s| s.turn = 30.);
    let step = places(&e, &ids)[1].x;
    assert!((step - 0.0866).abs() < 1e-4);
}

#[test]
fn v_and_baseball_match_the_measured_table() {
    let (mut e, ids) = meter_with(|s| s.pattern = Pattern::V);
    let all = shown(&e, &ids);
    let xs: Vec<f64> = all.iter().map(|m| m.w_axis.x).collect();
    assert_eq!(xs.len(), 8 + 7);
    for (k, x) in xs.iter().enumerate() {
        let (k, start) = if k < 8 { (k, 0.) } else { (k - 8, 0.0707) };
        assert!((x - (start + k as f64 * 0.1414)).abs() < 5e-4, "{xs:?}");
    }
    assert!(y_axis(&all[0]).z < 0. && y_axis(&all[8]).z > 0.);

    change(&mut e, &ids, |s| s.pattern = Pattern::Baseball);
    let all = shown(&e, &ids);
    assert_eq!(all.len(), 22);
    let (left, right): (Vec<&DMat4>, Vec<&DMat4>) = all.iter().partition(|m| m.w_axis.z < 0.);
    assert_eq!((left.len(), right.len()), (11, 11));
    for (k, (l, r)) in left.iter().zip(&right).enumerate() {
        assert!((l.w_axis.x - k as f64 * 0.1).abs() < 1e-9);
        assert!((l.w_axis.z + 0.0354).abs() < 1e-4 && (r.w_axis.z - 0.0354).abs() < 1e-4);
        assert!(y_axis(r).abs_diff_eq(at(-LEAN, 0., -LEAN), 1e-6));
        assert!(y_axis(l).abs_diff_eq(at(-LEAN, 0., LEAN), 1e-6));
    }
    change(&mut e, &ids, |s| s.gap_scale = 50.);
    assert_eq!(count(&e, &ids), 42);
}

/// Clean rule: both sets follow the Placement Mode.
#[test]
fn both_sets_follow_the_placement_mode() {
    let (mut e, ids) = meter_with(|s| {
        s.placement = Placement::StitchCount;
        s.count = 5;
        s.pattern = Pattern::Cross;
    });
    assert_eq!(count(&e, &ids), 10);
    change(&mut e, &ids, |s| s.pattern = Pattern::Baseball);
    assert_eq!(count(&e, &ids), 10);
    // V's second set is half a step on, so its last falls off the end.
    change(&mut e, &ids, |s| s.pattern = Pattern::V);
    let xs = [0., 0.25, 0.5, 0.75, 1., 0.125, 0.375, 0.625, 0.875];
    near(&places(&e, &ids), &along_x(xs));
}

/// Half a circle of radius 1 as a finely drawn curve.
fn half_circle() -> Mesh {
    let points = (0..=64).map(|k| {
        let a = std::f64::consts::PI * f64::from(k) / 64.;
        at(-a.cos(), 0., -a.sin())
    });
    curve_edit::curve_mesh(points.collect(), false, SMOOTH)
}

#[test]
fn double_counts_each_side_by_its_own_length() {
    // Up is +Y and it runs clockwise seen from above, so left is outside.
    let (mut e, ids) = on(half_circle(), floor(), |g| {
        g.stitch.as_mut().unwrap().double = Some(Double {
            radius: 0.2,
            ..Default::default()
        });
    });
    let sides = |e: &Editor| {
        let far = places(e, &ids);
        let outer = far.iter().filter(|p| p.length() > 1.).count();
        assert!(
            far.iter()
                .all(|p| ((p.length() - 1.).abs() - 0.2).abs() < 1e-3)
        );
        (far.len() - outer, outer)
    };
    assert_eq!(sides(&e), (26, 38));
    set(&mut e, &ids, |g| {
        g.spacing = 0.3;
        g.stitch.as_mut().unwrap().placement = Placement::SpacingDistance;
    })
    .unwrap();
    assert_eq!(sides(&e), (9, 13));
    change(&mut e, &ids, |s| {
        s.placement = Placement::StitchCount;
        s.count = 5;
    });
    assert_eq!(sides(&e), (5, 5));
    change(&mut e, &ids, |s| {
        s.placement = Placement::StitchesPerInch;
        s.count = 1;
    });
    // Measured 99 and 147; the outer length is 3.77 m here, 148.4 inches.
    let (inner, outer) = sides(&e);
    assert!((98..=99).contains(&inner) && (147..=148).contains(&outer));
    // Positive is left, which is outside here; the center can stay.
    change(&mut e, &ids, |s| {
        let d = s.double.as_mut().unwrap();
        d.negative = false;
        d.remove_center = false;
        s.placement = Placement::StitchCount;
        s.count = 5;
    });
    let far = places(&e, &ids);
    assert_eq!(far.iter().filter(|p| p.length() > 1.1).count(), 5);
    assert_eq!(
        far.iter()
            .filter(|p| (p.length() - 1.).abs() < 1e-3)
            .count(),
        5
    );
}

#[test]
fn a_double_line_is_mitred_on_edges_and_laid_on_a_ridge_only_by_its_stitches() {
    let corner = vec![DVec3::ZERO, at(1., 0., 0.), at(1., 0., -1.)];
    let corner = curve_edit::curve_mesh(corner, false, CurveKind::Line);
    let (e, ids) = on(corner, floor(), |g| {
        let s = g.stitch.as_mut().unwrap();
        s.placement = Placement::StitchCount;
        s.count = 3;
        s.double = Some(Double {
            radius: 0.1,
            ..Default::default()
        });
    });
    near(
        &places(&e, &ids),
        &[
            at(0., 0., -0.1),
            at(0.9, 0., -0.1),
            at(0.9, 0., -1.),
            at(0., 0., 0.1),
            at(1.1, 0., 0.1),
            at(1.1, 0., -1.),
        ],
    );
    // A ridge along X of radius 1, its top at y = 1.
    let mut ridge = Mesh::default();
    let face = floor().faces[0].clone();
    for k in 0..=90u32 {
        let a = std::f64::consts::PI * f64::from(k) / 90.;
        for x in [-1., 2.] {
            ridge.vertices.push(at(x, a.sin(), a.cos()));
        }
        if k > 0 {
            let mut f = face.clone();
            f.vertices = vec![2 * k - 2, 2 * k - 1, 2 * k + 1, 2 * k];
            ridge.faces.push(f);
        }
    }
    let top = curve_edit::curve_mesh(vec![at(0., 1., 0.), at(1., 1., 0.)], false, SMOOTH);
    let (e, ids) = on(top, ridge, |g| {
        g.stitch.as_mut().unwrap().double = Some(Double {
            radius: 0.5,
            ..Default::default()
        });
    });
    let side = places(&e, &ids)[3];
    assert!(
        (side.y - 0.89).abs() < 0.02 && (side.z.abs() - 0.45).abs() < 0.02,
        "{side}"
    );
}

#[test]
fn wrong_pairs_are_refused_and_leave_things_as_they_were() {
    let (mut e, ids) = meter_with(|_| {});
    let plain = shown(&e, &ids);
    line(&mut e, "stitchPtGen.addCross").unwrap();
    let steps = e.history.undo.len();
    for no in ["addV", "addBBall"] {
        assert!(line(&mut e, &format!("stitchPtGen.{no}")).is_err());
    }
    line(&mut e, "stitchPtGen.addDouble").unwrap();
    assert_eq!(count(&e, &ids), 60);
    line(&mut e, "stitchPtGen.remCross").unwrap();
    assert!(line(&mut e, "stitchPtGen.addBBall").is_err());
    assert!(
        set(&mut e, &ids, |g| g.stitch.as_mut().unwrap().pattern =
            Pattern::Baseball)
        .is_err()
    );
    line(&mut e, "stitchPtGen.remDouble").unwrap();
    assert_eq!(e.history.undo.len(), steps + 3);
    // Clean rule: taken off, the stitches turn back.
    for variant in ["Cross", "V", "BBall"] {
        line(&mut e, &format!("stitchPtGen.add{variant}")).unwrap();
        assert_ne!(shown(&e, &ids), plain);
        line(&mut e, &format!("stitchPtGen.rem{variant}")).unwrap();
        assert_eq!(shown(&e, &ids), plain);
    }
}

// ---------------------------------------------------------- 4

/// Clean rule: the Stitch item moves its stitches once.
#[test]
fn moving_the_stitch_item_moves_the_stitches_once() {
    let (mut e, ids) = meter_with(|_| {});
    let still = places(&e, &ids);
    let item = e.scene.item_mut(ids.stitches).unwrap();
    item.transform.translation = at(0., 2., 3.);
    let moved: Vec<DVec3> = still.iter().map(|p| *p + at(0., 2., 3.)).collect();
    near(&places(&e, &ids), &moved);
    // Everything in one group moves as one.
    e.scene.item_mut(ids.stitches).unwrap().transform = Default::default();
    e.dispatch(Command::AddItem(AddItemKind::GroupLocator))
        .unwrap();
    let group = e.scene.selection.item.unwrap();
    for id in [ids.curve, ids.surface, ids.stitches] {
        e.scene.set_parent(id, Some(group), true).unwrap();
    }
    e.scene.item_mut(group).unwrap().transform.translation = at(0., 2., 3.);
    near(&places(&e, &ids), &moved);
}

/// Clean rule: Variation Placement is a share of one step in every mode.
#[test]
fn variation_repeats_and_stays_within_its_amounts() {
    let (mut e, ids) = meter_with(|s| {
        s.vary_placement = 10.;
        s.vary_rotation = 20.;
        s.vary_scale = 30.;
    });
    let first = shown(&e, &ids);
    let mut slid = 0f64;
    for (k, m) in first.iter().enumerate() {
        let (scale, turn, place) = m.to_scale_rotation_translation();
        let off = (place.x - k as f64 * 0.1).abs();
        slid = slid.max(off);
        assert!(off <= 0.01 + 1e-9, "a share of the 0.1 m step");
        assert!((scale - DVec3::splat(scale.x)).length() < 1e-9);
        assert!((0.7..=1.3).contains(&scale.x));
        let even = DQuat::from_mat4(&meter_place());
        assert!(even.angle_between(turn).to_degrees() <= 20. + 1e-6);
        assert!(
            m.z_axis.truncate().normalize().y > 0.999_999,
            "about up only"
        );
    }
    assert!(slid > 0.001);
    // The same stitches when there are more of them, and after a change
    // back.
    change(&mut e, &ids, |s| {
        s.placement = Placement::StitchCount;
        s.count = 5;
    });
    let five = shown(&e, &ids);
    assert_eq!(
        five[3].to_scale_rotation_translation().0,
        first[3].to_scale_rotation_translation().0
    );
    change(&mut e, &ids, |s| s.placement = Placement::StitchSize);
    assert_eq!(shown(&e, &ids), first);
    set(&mut e, &ids, |g| g.seed = 7).unwrap();
    assert_ne!(shown(&e, &ids), first);
}

/// A plain stitch's turn on the 1 m curve.
fn meter_place() -> DMat4 {
    DMat4::from_cols(
        at(0., 0., -1.).extend(0.),
        at(-1., 0., 0.).extend(0.),
        at(0., 1., 0.).extend(0.),
        DVec3::ZERO.extend(1.),
    )
}

/// Clean rule: both smooth kinds are measured as they look. The spec's 0.4 m
/// cube is 0.3056 m as Subdivs and 0.3514 m as Catmull-Clark.
#[test]
fn a_smooth_stitch_is_measured_as_it_looks() {
    let kinds = [
        (PolygonRepresentation::Subdivs, 0.3056),
        (PolygonRepresentation::CatmullClark, 0.3514),
    ];
    for (kind, want) in kinds {
        let (mut e, ids) = meter_with(|_| {});
        let mut cube = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(0.4), 0).unwrap();
        cube.attributes.representations = vec![kind; cube.faces.len()];
        e.scene.item_mut(ids.shape).unwrap().mesh = cube.into();
        let step = places(&e, &ids)[1].x;
        assert!((step - want).abs() < 1e-3, "{kind:?}: {step}");
    }
}

#[test]
fn freeze_makes_one_mesh_and_hides_the_live_stitches() {
    let (mut e, ids) = meter_with(|s| s.pattern = Pattern::Cross);
    e.scene
        .item_mut(ids.stitches)
        .unwrap()
        .transform
        .translation = at(0., 0., 1.);
    let mut shape = Mesh::box_mesh(DVec3::ZERO, STITCH, 0).unwrap();
    shape.faces[0].material = "Thread".into();
    e.scene.item_mut(ids.shape).unwrap().mesh = shape.into();
    let live = shown(&e, &ids);
    let before = e.scene.clone();
    line(&mut e, "stitchPtGen.freeze").unwrap();
    let made = e.scene.active().unwrap().clone();
    assert_eq!(made.name, "Stitches_Sofa");
    assert_eq!(made.parent, None);
    assert_eq!(made.mesh.faces.len(), 6 * live.len());
    let threads = made.mesh.faces.iter().filter(|f| f.material == "Thread");
    assert_eq!(threads.count(), live.len());
    let corner = live[7].transform_point3(e.scene.item(ids.shape).unwrap().mesh.vertices[0]);
    assert!(
        made.mesh
            .vertices
            .iter()
            .any(|v| v.abs_diff_eq(corner, 1e-9))
    );
    let world = e.evaluated(Purpose::Final);
    let copies = world.items.iter();
    assert_eq!(
        copies
            .filter(|i| replicator::copy_replicator(i.id).is_some())
            .count(),
        0
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
    line(&mut e, "stitchPtGen.freeze name:Seams").unwrap();
    assert_eq!(e.scene.active().unwrap().name, "Seams");
}

// ---------------------------------------------------------- 5

#[test]
fn new_stitches_come_from_the_selection_in_one_step() {
    let (mut e, [curve, surface, shape]) = picked(meter(), floor());
    let before = e.scene.clone();
    line(&mut e, "stitchPtGen.addNew").unwrap();
    assert_eq!(e.history.undo.len(), 1);
    let item = e.scene.active().unwrap().clone();
    assert_eq!(item.name, "Sofa_StitchItem");
    let g = item.generator.as_deref().unwrap();
    let s = g.stitch.as_deref().unwrap();
    assert_eq!((g.source, s.surface, s.mesh), (curve, surface, shape));
    let below = e.scene.item(instancer(&e, item.id)).unwrap();
    assert_eq!(below.parent, Some(item.id));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);

    // Without a stitch mesh, one of the built-in ones, hidden.
    e.dispatch(Command::SelectItems(vec![surface, curve]))
        .unwrap();
    line(&mut e, "stitchPtGen.addNew shape:twisted").unwrap();
    let id = e.scene.selection.item.unwrap();
    let mesh = settings(&e, id).stitch.as_ref().unwrap().mesh;
    let shape = e.scene.item(mesh).unwrap();
    assert_eq!(
        (shape.name.as_str(), shape.visible),
        ("Twisted Stitch", false)
    );
    let ids = Ids {
        curve,
        surface,
        shape: mesh,
        stitches: id,
        instancer: instancer(&e, id),
    };
    // 8 mm stitches end to end.
    assert_eq!(count(&e, &ids), 126);
    // Another shape takes its place.
    line(&mut e, "operandi.stitch.shape shape:flat").unwrap();
    let mesh = settings(&e, id).stitch.as_ref().unwrap().mesh;
    assert_eq!(e.scene.item(mesh).unwrap().name, "Flat Stitch");
    let copies = e.scene.item(ids.instancer).unwrap();
    assert_eq!(copies.replicator.as_ref().unwrap().prototype, mesh);
}

#[test]
fn what_is_missing_is_said_and_nothing_changes() {
    let (mut e, [curve, surface, shape]) = picked(meter(), floor());
    let mut says = |pick: Vec<u64>, text: &str, want: &str| {
        e.dispatch(Command::SelectItems(pick)).unwrap();
        let before = e.scene.clone();
        let said = line(&mut e, text).unwrap_err();
        assert!(said.contains(want), "{said}");
        assert_eq!(e.scene, before);
    };
    says(vec![surface], "stitchPtGen.addNew", "mesh of curves");
    says(vec![curve], "stitchPtGen.addNew", "stitches rest on");
    let by_id = format!("stitchPtGen.addNew source:{surface} surface:{shape}");
    says(vec![curve], &by_id, "no curves");
    says(
        vec![curve],
        "stitchPtGen.addNew along:edges",
        "Select the edges",
    );
    says(vec![curve], "stitchPtGen.freeze", "Stitch Generator");
    says(vec![curve], "stitchPtGen.addNew shape:rope", "rope");

    // Added empty from Add Item: Properties says what to pick next.
    e.dispatch(Command::AddItem(AddItemKind::StitchGenerator))
        .unwrap();
    let id = e.scene.selection.item.unwrap();
    assert_eq!(e.scene.item(id).unwrap().name, "Stitch Generator");
    assert_eq!(e.scene.item(instancer(&e, id)).unwrap().parent, Some(id));
    let said = |e: &Editor| stitch::missing(&e.scene, settings(e, id));
    assert!(said(&e).unwrap().contains("Curve Source"));
    assert!(line(&mut e, "stitchPtGen.freeze").is_err());
    let mut g = settings(&e, id).clone();
    g.source = curve;
    g.stitch.as_mut().unwrap().surface = surface;
    let set = |e: &mut Editor, g: &Generator| {
        let settings = Box::new(g.clone());
        e.dispatch(Command::SetGenerator { item: id, settings })
    };
    set(&mut e, &g).unwrap();
    assert!(said(&e).unwrap().contains("Stitch Mesh"));
    g.stitch.as_mut().unwrap().mesh = shape;
    set(&mut e, &g).unwrap();
    assert_eq!(said(&e), None);
    // Its Instancer took the mesh too.
    let copies = e.scene.item(instancer(&e, id)).unwrap();
    assert_eq!(copies.replicator.as_ref().unwrap().prototype, shape);
}

// ---------------------------------------------------------- 6, edges

/// The floor's front edge, selected, and stitched along.
fn on_edge(text: &str) -> (Editor, Ids) {
    let (mut e, [curve, surface, shape]) = picked(meter(), floor());
    e.dispatch(Command::SelectItems(vec![surface, shape]))
        .unwrap();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    e.scene.selection.edges = [(0, 1), (1, 2)].into_iter().collect();
    line(&mut e, text).unwrap();
    let stitches = e.scene.selection.item.unwrap();
    let ids = Ids {
        curve,
        surface,
        shape,
        stitches,
        instancer: instancer(&e, stitches),
    };
    change(&mut e, &ids, |s| {
        s.placement = Placement::StitchCount;
        s.count = 3;
    });
    (e, ids)
}

#[test]
fn stitches_along_edges_follow_the_mesh() {
    let (mut e, ids) = on_edge("stitchPtGen.addNew");
    let s = settings(&e, ids.stitches).stitch.clone().unwrap();
    assert_eq!(s.edges.as_deref(), Some("Stitch Edges"));
    assert_eq!((s.surface, s.mesh), (ids.surface, ids.shape));
    let ends = [at(-10., 0., 10.), at(10., 0., 10.), at(10., 0., -10.)];
    let mut got = places(&e, &ids);
    if got[0].x > 0. {
        got.reverse();
    }
    near(&got, &ends);
    e.scene.item_mut(ids.surface).unwrap().mesh.vertices[0] = at(-10., 5., 10.);
    let moved = places(&e, &ids);
    assert!(moved.iter().any(|p| p.abs_diff_eq(at(-10., 5., 10.), 1e-6)));
    // The set can be emptied: the stitches go, and the reason is given.
    let mesh = &mut e.scene.item_mut(ids.surface).unwrap().mesh;
    mesh.attributes.edge_sets.clear();
    assert_eq!(count(&e, &ids), 0);
    let g = settings(&e, ids.stitches);
    assert!(
        stitch::missing(&e.scene, g)
            .unwrap()
            .contains("Stitch Edges")
    );
}

#[test]
fn unlinked_edges_become_a_curve_of_their_own() {
    let (mut e, ids) = on_edge("stitchPtGen.addNew along:unlinked");
    let source = settings(&e, ids.stitches).source;
    assert_eq!(e.scene.item(source).unwrap().name, "Sofa_CurveSource");
    let before = places(&e, &ids);
    let surface = &mut e.scene.item_mut(ids.surface).unwrap().mesh;
    surface.vertices[3] = at(-10., 0., -20.);
    near(&places(&e, &ids), &before);
}

/// Curve Source New Mesh: an empty mesh, selected, whose curves are
/// stitched as soon as there are some.
#[test]
fn a_new_curve_mesh_is_made_to_draw_in() {
    let (mut e, [_, surface, shape]) = picked(meter(), floor());
    e.dispatch(Command::SelectItems(vec![shape, surface]))
        .unwrap();
    line(&mut e, "stitchPtGen.addNew along:new").unwrap();
    assert_eq!(e.history.undo.len(), 1);
    let curve = e.scene.selection.item.unwrap();
    let drawn = e.scene.item(curve).unwrap();
    assert_eq!(drawn.name, "Sofa_CurveSource");
    assert!(drawn.mesh.faces.is_empty());
    let stitches = (e.scene.items.iter())
        .find(|i| i.name == "Sofa_StitchItem")
        .map(|i| i.id)
        .unwrap();
    let g = settings(&e, stitches);
    let s = g.stitch.as_ref().unwrap();
    assert_eq!((g.source, s.surface, s.mesh), (curve, surface, shape));
    let ids = Ids {
        curve,
        surface,
        shape,
        stitches,
        instancer: instancer(&e, stitches),
    };
    assert_eq!(count(&e, &ids), 0);
    e.scene.item_mut(curve).unwrap().mesh = meter().into();
    assert!(count(&e, &ids) > 0);
    // Nothing to rest on: refused, and nothing is added.
    e.dispatch(Command::SelectItems(vec![])).unwrap();
    let before = e.scene.clone();
    let why = line(&mut e, "stitchPtGen.addNew along:new").unwrap_err();
    assert!(why.contains("rest on"), "{why}");
    assert_eq!(e.scene, before);
}

#[test]
fn edits_show_at_once() {
    let (mut e, ids) = meter_with(|_| {});
    e.scene.item_mut(ids.curve).unwrap().mesh.vertices[1] = at(2., 0., 0.);
    assert_eq!(count(&e, &ids), 21);
    // The surface's own shape and place.
    for v in &mut e.scene.item_mut(ids.surface).unwrap().mesh.vertices {
        v.y += 0.25;
    }
    e.scene
        .item_mut(ids.surface)
        .unwrap()
        .transform
        .translation
        .y = 1.;
    assert!(places(&e, &ids).iter().all(|p| (p.y - 1.25).abs() < 1e-9));
    // The stitch mesh's shape counts, its item's place, turn and size don't.
    let still = shown(&e, &ids);
    let shape = e.scene.item_mut(ids.shape).unwrap();
    shape.transform.translation.x = 5.;
    shape.transform.scale = DVec3::splat(3.);
    assert_eq!(shown(&e, &ids), still);
    for v in &mut e.scene.item_mut(ids.shape).unwrap().mesh.vertices {
        *v *= 2.;
    }
    assert_eq!(count(&e, &ids), 11);
}

/// STM-12: a smoothed alignment mesh is stitched as it looks.
#[test]
fn stitches_rest_on_the_smooth_surface() {
    let mut cube = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap();
    cube.attributes.representations = vec![PolygonRepresentation::CatmullClark; cube.faces.len()];
    let top = curve_edit::curve_mesh(vec![at(-0.1, 0.5, 0.), at(0.1, 0.5, 0.)], false, SMOOTH);
    let (e, ids) = on(top, cube, |g| {
        let s = g.stitch.as_mut().unwrap();
        s.placement = Placement::StitchCount;
        s.count = 3;
    });
    let middle = places(&e, &ids)[1];
    assert!((0.15..0.45).contains(&middle.y), "{middle}");
}

// ---------------------------------------------------------- 7

#[test]
fn stitches_save_reopen_undo_and_duplicate() {
    let (mut e, ids) = meter_with(|s| {
        s.pattern = Pattern::V;
        s.double = Some(Double::default());
        s.vary_rotation = 5.;
    });
    let live = shown(&e, &ids);
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 182);
    let reopened = Editor {
        scene: persistence::decode(&bytes).unwrap(),
        ..Default::default()
    };
    assert_eq!(reopened.scene, e.scene);
    assert_eq!(shown(&reopened, &ids), live);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(count(&e, &ids), 11);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(shown(&e, &ids), live);

    // A duplicated Stitch item has an Instancer that reads the copy.
    e.dispatch(Command::SelectItem(Some(ids.stitches))).unwrap();
    e.dispatch(Command::DuplicateHierarchy).unwrap();
    let copy = e.scene.selection.item.unwrap();
    assert_ne!(copy, ids.stitches);
    let second = Ids {
        stitches: copy,
        instancer: instancer(&e, copy),
        ..ids
    };
    assert_eq!(e.scene.item(second.instancer).unwrap().parent, Some(copy));
    assert_eq!(count(&e, &second), live.len());
    change(&mut e, &second, |s| s.pattern = Pattern::Straight);
    assert_ne!(count(&e, &second), live.len());
}

// ---------------------------------------------------------- holes (STM-14)

/// The generator's holes layer.
fn holes(e: &Editor, ids: &Ids) -> shader_tree::Node {
    let layer = duplication::stitch_holes::layer_of(&e.scene, ids.stitches);
    layer.expect("a holes layer").clone()
}

/// The surface of the floor's material as the renderer folds it, for the
/// scene as it is evaluated.
fn floor_surface(e: &Editor, ids: &Ids) -> shader_eval::Surface {
    let shown = e.before_replicators(Purpose::Final);
    let frames = shown.locator_frames(ids.surface);
    shown.shader_tree.evaluate(&shader_eval::Context {
        item: ids.surface,
        ancestors: &[],
        material: "",
        part: None,
        sets: &[],
        locators: &frames,
    })
}

/// How far the floor is dented, or its Diffuse Amount, at (x, y, z).
fn value_at(value: &shader_eval::Expr, x: f64, y: f64, z: f64) -> f64 {
    let point = shader_eval::ShadingPoint {
        position: [x, y, z],
        ..Default::default()
    };
    value.eval_at(&point, &|_, _| [0.; 4])[0]
}

fn dent(e: &Editor, ids: &Ids, x: f64, y: f64, z: f64) -> f64 {
    match floor_surface(e, ids).principled().bump {
        Some(bump) => value_at(&bump, x, y, z),
        None => 0.,
    }
}

fn with_effect(e: &mut Editor, ids: &Ids, effect: shader_tree::TextureEffect, opacity: f64) {
    let mut node = holes(e, ids);
    node.layer.opacity = opacity;
    if let shader_tree::NodeKind::Texture(t) = &mut node.kind {
        t.effect = effect;
    }
    e.dispatch(Command::ShaderTree(shader_tree::ShaderTreeEdit::Replace {
        node,
        continuing: false,
    }))
    .unwrap();
}

/// The measured dents: 0.1 mm at 2 % and 5 mm at 100 % of the default
/// Bump Amplitude, at both ends of the stitch at 0.5 m, half as deep at
/// half the hole's radius, in any surface the ball in space reaches.
#[test]
fn holes_dent_the_surface_at_both_ends_of_every_stitch() {
    use shader_tree::{BlendMode, TextureEffect};
    let (mut e, ids) = meter_with(|_| {});
    line(&mut e, "stitchPtGen.addEyes").unwrap();
    let layer = holes(&e, &ids);
    assert_eq!(layer.layer.blend, BlendMode::Subtract);
    assert_eq!(layer.layer.opacity, 0.02);
    // The stitches run end to end: holes at 0.45, 0.55...
    let ends: Vec<f64> = shown(&e, &ids)
        .iter()
        .flat_map(|m| [-0.05, 0.05].map(|y| m.transform_point3(at(0., y, 0.)).x))
        .collect();
    for (opacity, deep) in [(0.02, -1e-4), (1., -5e-3)] {
        with_effect(&mut e, &ids, TextureEffect::Bump, opacity);
        for &x in &ends {
            assert!((dent(&e, &ids, x, 0., 0.) - deep).abs() < 1e-9, "{x}");
        }
        assert!((dent(&e, &ids, ends[0], 0., 0.00025) - deep / 2.).abs() < 1e-9);
        assert!((dent(&e, &ids, ends[0], 0.00025, 0.) - deep / 2.).abs() < 1e-9);
        assert_eq!(dent(&e, &ids, ends[0], 0., 0.0006), 0.);
        assert_eq!(dent(&e, &ids, ends[0] + 0.05, 0., 0.), 0.);
    }
    for (opacity, deep) in [(0.02, -4e-4), (1., -0.02)] {
        with_effect(&mut e, &ids, TextureEffect::Displacement, opacity);
        let moved = floor_surface(&e, &ids).principled().displacement.unwrap();
        assert!((value_at(&moved, ends[0], 0., 0.) - deep).abs() < 1e-9);
    }
    // Diffuse Amount loses opacity times strength, never below nothing
    // (STM-18).
    let amount = |e: &Editor, z: f64| {
        let surface = floor_surface(e, &ids);
        value_at(surface.get(shader_eval::Ch::DiffuseAmount), ends[0], 0., z)
    };
    let plain = amount(&e, 0.1);
    assert!(plain > 0.5 && plain < 1., "{plain}");
    for (opacity, at_centre) in [(0.02, plain - 0.02), (1., 0.)] {
        with_effect(&mut e, &ids, TextureEffect::DiffuseAmount, opacity);
        assert!((amount(&e, 0.) - at_centre).abs() < 1e-9);
        assert!((amount(&e, 0.00025) - (plain - opacity / 2.)).abs() < 1e-9);
        assert_eq!(amount(&e, 0.1), plain);
    }
}

/// Every set of every variant has its holes, and they follow the curve,
/// the settings and the item live.
#[test]
fn holes_follow_the_stitches() {
    let (mut e, ids) = meter_with(|_| {});
    line(&mut e, "stitchPtGen.addEyes").unwrap();
    with_effect(&mut e, &ids, shader_tree::TextureEffect::Bump, 1.);
    let all_dented = |e: &Editor| {
        let stitches = shown(e, &ids);
        assert!(!stitches.is_empty());
        for m in stitches {
            for y in [-0.05, 0.05] {
                let p = m.transform_point3(at(0., y, 0.));
                assert!(dent(e, &ids, p.x, p.y, p.z) < -4.9e-3, "{p}");
            }
        }
    };
    for pattern in Pattern::ALL {
        change(&mut e, &ids, |s| s.pattern = pattern);
        all_dented(&e);
    }
    change(&mut e, &ids, |s| {
        s.pattern = Pattern::Straight;
        s.double = Some(Double {
            radius: 0.1,
            ..Default::default()
        });
        s.vary_scale = 30.;
        s.vary_rotation = 20.;
    });
    all_dented(&e);
    e.scene.item_mut(ids.curve).unwrap().transform.translation.z = 0.7;
    all_dented(&e);
    e.scene
        .item_mut(ids.stitches)
        .unwrap()
        .transform
        .translation
        .x = 0.33;
    all_dented(&e);
    // Undo and redo, save and reopen.
    let layer = holes(&e, &ids);
    line(&mut e, "stitchPtGen.remEyes").unwrap();
    assert!(floor_surface(&e, &ids).principled().bump.is_none());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(holes(&e, &ids), layer);
    all_dented(&e);
    let saved = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(doc["version"], 189);
    let opened = persistence::decode(&saved).unwrap();
    assert_eq!(opened.shader_tree, e.scene.shader_tree);
    // The layer needs no Texture Locator, now or on opening.
    assert!(opened.items.iter().all(|i| i.texture.is_none()));
}

/// Holes are added once, taken off once, and say so.
#[test]
fn holes_are_added_and_removed_once() {
    let (mut e, ids) = meter_with(|_| {});
    let before = e.scene.clone();
    assert!(line(&mut e, "stitchPtGen.remEyes").is_err());
    let steps = e.history.undo.len();
    line(&mut e, "stitchPtGen.addEyes").unwrap();
    assert_eq!(e.history.undo.len(), steps + 1);
    let once = e.scene.clone();
    assert!(line(&mut e, "stitchPtGen.addEyes").is_err());
    assert_eq!(e.scene, once);
    // Just above the Base Material.
    let nodes = &e.scene.shader_tree.nodes;
    let i = nodes.iter().position(|n| n.name == "Stitch Holes").unwrap();
    assert_eq!(nodes[i + 1].name, "Base Material");
    line(
        &mut e,
        &format!("stitchPtGen.remEyes item:{}", ids.instancer),
    )
    .unwrap();
    assert_eq!(e.scene.shader_tree.nodes, before.shader_tree.nodes);
}
