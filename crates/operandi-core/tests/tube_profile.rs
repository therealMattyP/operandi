//! A profile along a Tube (#1457), against the measured tables of
//! TUBE-PROFILE (TP-01..32).
use glam::{DVec2, DVec3};
use operandi_core::*;
use std::sync::Arc;

/// The profile the measurements used: (along, across).
const MEASURED: [(f64, f64); 4] = [(0., 0.), (0.25, 0.4), (0.6, 0.1), (1., 0.)];

fn profile(points: &[(f64, f64)], source: Option<ProfileSource>) -> Profile {
    Profile::Custom(Arc::new(CustomProfile {
        name: "Test".into(),
        label: String::new(),
        caption: String::new(),
        dimension: ProfileDimension::OneD,
        axis: ProfileAxis::Z,
        closed: false,
        points: points.iter().map(|&(x, y)| DVec2::new(x, y)).collect(),
        size: DVec2::ONE,
        source,
    }))
}
/// A straight 4-sided tube up Y, its control points at `heights`.
fn tube(heights: &[f64], segments: u32) -> TubeParameters {
    TubeParameters {
        points: heights.iter().map(|&y| DVec3::Y * y).collect(),
        sides: 4,
        segments,
        radius: 0.25,
        profile: TubeProfile {
            shape: Some(profile(&MEASURED, None)),
            ..Default::default()
        },
        ..Default::default()
    }
}
/// (height, radius) of every ring of 4.
fn rings(p: &TubeParameters) -> Vec<(f64, f64)> {
    let mesh = tube_geometry(p).unwrap();
    mesh.validate().unwrap();
    mesh.vertices
        .chunks(4)
        .map(|r| (r[0].y, r[0].with_y(0.).length()))
        .collect()
}
fn close(p: &TubeParameters, expected: &[(f64, f64)], height_tolerance: f64) {
    let got = rings(p);
    assert_eq!(got.len(), expected.len(), "{got:?}");
    for (g, e) in got.iter().zip(expected) {
        assert!(
            (g.0 - e.0).abs() < height_tolerance && (g.1 - e.1).abs() < 2e-6,
            "{g:?} should be {e:?} in {got:?}"
        );
    }
}
fn radii(p: &TubeParameters) -> Vec<f64> {
    rings(p).into_iter().map(|r| r.1).collect()
}

#[test]
fn one_span_matches_the_measured_rings() {
    close(
        &tube(&[0., 2.], 10),
        &[
            (0., 0.125),
            (0.07812, 0.144531),
            (0.25, 0.1875),
            (0.42188, 0.230469),
            (0.5, 0.25),
            (0.68148, 0.225694),
            (1.01852, 0.180556),
            (1.2, 0.15625),
            (1.40741, 0.148148),
            (1.79259, 0.133102),
            (2., 0.125),
        ],
        2e-5,
    );
}

const REPEAT_RADII: [f64; 9] = [
    0.125, 0.1875, 0.25, 0.15625, 0.125, 0.1875, 0.25, 0.15625, 0.125,
];
const ONCE_RADII: [f64; 9] = [
    0.125, 0.157407, 0.217593, 0.25, 0.225694, 0.180556, 0.15625, 0.140625, 0.125,
];

#[test]
fn several_spans_match_with_repeat_and_by_length() {
    // By Length: the plain tube already differs from the reference by a few
    // millimetres (NPR-Q08).
    let cases = [
        (
            true,
            false,
            [0., 0.12044, 0.23438, 0.552, 1., 1.18073, 1.3875, 2.0784, 3.],
            2e-5,
        ),
        (
            true,
            true,
            [
                0., 0.18895, 0.37578, 0.90082, 1.50193, 1.68947, 1.87691, 2.40129, 3.,
            ],
            0.006,
        ),
        (
            false,
            false,
            [
                0., 0.12475, 0.34158, 0.45833, 0.63217, 1.02501, 1.30187, 2.0784, 3.,
            ],
            2e-5,
        ),
        (
            false,
            true,
            [
                0., 0.19586, 0.5561, 0.75062, 1.02328, 1.52972, 1.80194, 2.40129, 3.,
            ],
            0.006,
        ),
    ];
    for (repeat, by_length, heights, tolerance) in cases {
        let mut p = tube(&[0., 1., 3.], 4);
        p.profile.repeat = repeat;
        p.by_length = by_length;
        let radii = if repeat { REPEAT_RADII } else { ONCE_RADII };
        let expected: Vec<_> = heights.into_iter().zip(radii).collect();
        close(&p, &expected, tolerance);
    }
}

#[test]
fn scale_and_the_reverse_switches() {
    // TP-02: 0 is plain, below 0 pushes out.
    let mut p = tube(&[0., 2.], 3);
    p.profile.scale = 0.;
    assert!(radii(&p).iter().all(|r| (r - 0.25).abs() < 1e-12));
    p.profile.scale = -0.5;
    assert!((radii(&p)[0] - 0.375).abs() < 1e-12);
    // TP-03.
    p.profile.scale = 0.5;
    p.profile.reverse_inset = true;
    close(
        &p,
        &[(0., 0.25), (0.5, 0.125), (1.2, 0.21875), (2., 0.25)],
        1e-9,
    );
    // TP-07: 10 steps read 3, 3, 4 from the start.
    let mut p = tube(&[0., 2.], 10);
    p.profile.reverse_direction = true;
    let got = rings(&p);
    assert!((got[3].0 - 0.8).abs() < 1e-9 && (got[6].0 - 1.5).abs() < 1e-9);
    assert!((got[6].1 - 0.25).abs() < 1e-9);
}

#[test]
fn few_segments_keep_the_first_points_and_the_end() {
    let heights = |n| -> Vec<f64> { rings(&tube(&[0., 2.], n)).iter().map(|r| r.0).collect() };
    // TP-11, TP-09, TP-16.
    assert_eq!(heights(0), [0., 2.]);
    assert_eq!(heights(1), [0., 2.]);
    assert_eq!(heights(2), [0., 0.5, 2.]);
    let three = heights(3);
    assert!((three[1] - 0.5).abs() < 1e-12 && (three[2] - 1.2).abs() < 1e-12);
}

#[test]
fn a_joint_takes_the_next_spans_start_and_size_does_not_matter() {
    // TP-24, TP-15: shifted, larger, ends at its widest.
    let mut p = tube(&[0., 1., 2.], 2);
    p.profile.shape = Some(profile(&[(3., -2.), (5., 0.), (7., 2.)], None));
    let got = radii(&p);
    let expected = [0.125, 0.1875, 0.125, 0.1875, 0.25];
    for (g, e) in got.iter().zip(expected) {
        assert!((g - e).abs() < 1e-12, "{got:?}");
    }
    assert_eq!(got.len(), 5);
}

#[test]
fn closed_tubes_make_no_zero_size_faces() {
    // TP-18 and TP-19 (Repeat off: our tidy version).
    for repeat in [true, false] {
        let p = TubeParameters {
            points: vec![DVec3::ZERO, DVec3::X * 2., DVec3::new(1., 0., 2.)],
            closed: true,
            profile: TubeProfile {
                repeat,
                ..tube(&[], 4).profile
            },
            ..tube(&[], 4)
        };
        let mesh = tube_geometry(&p).unwrap();
        assert_eq!((mesh.vertices.len(), mesh.faces.len()), (48, 48));
        assert!(mesh.attributes.degenerate_faces.is_empty());
    }
}

#[test]
fn full_scale_closes_to_points_without_caps() {
    // TP-28, our tidy version: at the ends, and in the middle.
    let mut p = tube(&[0., 1., 2.], 3);
    p.profile.scale = 1.;
    let mesh = tube_geometry(&p).unwrap();
    mesh.validate().unwrap();
    assert!(mesh.attributes.degenerate_faces.is_empty());
    // Seven rings: 0, 3 and 6 are single points.
    assert_eq!(mesh.vertices.len(), 3 + 4 * 4);
    assert_eq!(mesh.faces.len(), 4 * 6);
    // A long stretch at nothing leaves no stray points.
    p.points.pop();
    p.segments = 9;
    p.profile.shape = Some(profile(&[(0., 1.), (0.4, 0.), (0.6, 0.), (1., 1.)], None));
    let mesh = tube_geometry(&p).unwrap();
    let used: std::collections::BTreeSet<u32> =
        (mesh.faces.iter().flat_map(|f| f.vertices.iter().copied())).collect();
    assert_eq!(used.len(), mesh.vertices.len());
}

/// TP-29..31.
#[test]
fn big_scales_raised_and_doubling_profiles() {
    let mut p = tube(&[0., 2.], 3);
    p.profile.scale = 1.5;
    let mesh = tube_geometry(&p).unwrap();
    mesh.validate().unwrap();
    // The first ring is half the Radius, on the other side of the path.
    let plain = tube_geometry(&tube(&[0., 2.], 3)).unwrap();
    let (flipped, first) = (mesh.vertices[0], plain.vertices[0]);
    assert!((flipped + first.with_y(0.)).length() < 1e-12, "{flipped}");
    assert_eq!(mesh.faces.len(), 3 * 4 + 2, "caps stay");

    let mut p = tube(&[0., 2.], 2);
    p.profile.shape = Some(profile(&[(0., 0.2), (0.5, 0.6), (1., 0.3)], None));
    close(&p, &[(0., 0.125), (1., 0.25), (2., 0.15625)], 1e-9);
    p.profile.reverse_inset = true;
    close(&p, &[(0., 0.25), (1., 0.125), (2., 0.21875)], 1e-9);

    let mut p = tube(&[0., 2.], 3);
    let points = [(0., 0.), (0.7, 0.5), (0.3, 1.), (1., 0.)];
    p.profile.shape = Some(profile(&points, None));
    close(
        &p,
        &[(0., 0.125), (1.4, 0.1875), (0.6, 0.25), (2., 0.125)],
        1e-9,
    );
}

fn drawn(curve: CurveKind, points: &[(f64, f64)]) -> Profile {
    profile(
        &MEASURED,
        Some(ProfileSource {
            curve,
            closed: false,
            points: points.iter().map(|&(x, y)| DVec3::new(x, y, 0.)).collect(),
        }),
    )
}

#[test]
fn a_single_bezier_piece_is_measured_by_its_handles() {
    // TP-26: peak 0.45 with handles at 0.6 gives 0.21875 at most.
    let mut p = tube(&[0., 2.], 10);
    let points = [(0., 0.), (0.25, 0.6), (0.75, 0.6), (1., 0.)];
    p.profile.shape = Some(drawn(CurveKind::Bezier, &points));
    let got = rings(&p);
    assert!((got[5].1 - 0.21875).abs() < 1e-9, "{got:?}");
    // Even steps of the curve's own parameter: 10 % along it.
    assert!((got[1].0 - 2. * 0.082).abs() < 1e-9, "{got:?}");
}

#[test]
fn profiles_nobody_measured_are_refused() {
    let refused = |shape: Profile| {
        let mut p = tube(&[0., 2.], 10);
        p.profile = TubeProfile {
            shape: Some(shape),
            ..Default::default()
        };
        tube_geometry(&p).unwrap_err()
    };
    let two_pieces: Vec<_> = (0..7).map(|k| (f64::from(k), f64::from(k % 3))).collect();
    let curve = drawn(CurveKind::Bezier, &two_pieces);
    assert!(refused(curve).contains("more than one piece"));
    let slot = refused(ProfileShape::TSlot.into());
    assert!(slot.contains("past its own ends"));
    let flat = profile(&[(0., 0.), (1., 0.)], None);
    assert!(refused(flat).contains("flat"));
}

#[test]
fn every_other_built_in_profile_makes_a_sound_tube() {
    for shape in ProfileShape::ALL {
        if shape == ProfileShape::TSlot {
            continue;
        }
        for reverse_inset in [false, true] {
            for scale in [0.5, 1.] {
                let mut p = tube(&[0., 1., 3.], 20);
                p.profile = TubeProfile {
                    shape: Some(shape.into()),
                    reverse_inset,
                    scale,
                    ..Default::default()
                };
                let mesh = tube_geometry(&p).unwrap_or_else(|e| panic!("{shape:?}: {e}"));
                mesh.validate().unwrap();
            }
        }
    }
}

/// Drop, undo, redo and save/reopen keep the tube; the profile is
/// remembered for the next one, and Reset clears it.
#[test]
fn the_tool_remembers_the_profile() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.dispatch(Command::ArmShape(ShapeKind::Tube)).unwrap();
    let p = tube(&[0., 1., 3.], 4);
    e.dispatch(Command::ConfigureShape(ShapeParameters::Tube(p.clone())))
        .unwrap();
    e.dispatch(Command::Drop).unwrap();
    let made = e.scene.active().unwrap().mesh.clone();
    assert_eq!(made.vertices.len(), 9 * 4);
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.active().unwrap().mesh.vertices.is_empty());
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh, made);
    e.dispatch(Command::ArmShape(ShapeKind::Tube)).unwrap();
    let requested = |e: &Editor| match &e.session.shape.as_ref().unwrap().requested {
        ShapeParameters::Tube(t) => t.clone(),
        _ => panic!("tube"),
    };
    assert_eq!(requested(&e).profile, p.profile);
    let text = serde_json::to_string(&p).unwrap();
    assert_eq!(serde_json::from_str::<TubeParameters>(&text).unwrap(), p);
    e.dispatch(Command::ResetShape).unwrap();
    assert_eq!(requested(&e).profile, TubeProfile::default());
}
