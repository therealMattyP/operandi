//! Where Curve Extrude and Curve Clone in a Mesh Stack put their sections
//! (CURVE-EXTRUDE-SECTIONS): equal lengths along the path, off by up to
//! 0.65 % in the reference's own way (CES-01..07), or Automatic
//! (CES-20..25), and how Curve Extrude holds its polygons there: Angle,
//! Pivot and several polygons at once (CES-40..45).
use crate::mesh_stack_tools::{add, ok, with_base};
use glam::DVec3;
use operandi_core::{CurveKind, Face, Mesh, PolygonRepresentation};
use serde_json::{Value, json};

const CURVE: CurveKind = CurveKind::Curve {
    start_control: false,
    end_control: false,
};
/// A bent path of three spans.
const BENT: [[f64; 3]; 4] = [[0., 0., 0.], [0., 1., 0.], [1., 2., 0.], [2., 2., 0.5]];

fn mesh(points: &[[f64; 3]]) -> Mesh {
    let mut m = Mesh {
        vertices: points.iter().map(|&p| p.into()).collect(),
        ..Default::default()
    };
    m.faces.push(Face {
        vertices: (0..points.len() as u32).collect(),
        uv: None,
        material: "M".into(),
        material_label: None,
        smooth: false,
        part: None,
    });
    m
}

/// The mesh the step `id` makes of `source` along the curve through
/// `points`, on an item of its own.
fn stepped(id: &str, source: Mesh, line: (&[[f64; 3]], bool, CurveKind), values: Value) -> Mesh {
    let (points, closed, curve) = line;
    let (mut e, item) = with_base(source);
    e.scene.new_mesh().unwrap();
    let path = e.scene.items.last().unwrap().id;
    let mut line = mesh(points);
    line.attributes.representations = vec![PolygonRepresentation::Polyline { closed, curve }];
    e.scene.item_mut(path).unwrap().mesh = line.into();
    let mut all = json!({ "curveItem": path, "auto": false });
    all.as_object_mut()
        .unwrap()
        .extend(values.as_object().unwrap().clone());
    add(&mut e, item, id, all);
    ok(&e, item)
}

/// The middle of every section (or copy) the step `id` makes of a small
/// square along the open path through `points`.
fn centres(id: &str, points: &[[f64; 3]], curve: CurveKind, values: Value) -> Vec<DVec3> {
    let square = [[0., 0., 0.], [0., 0., 0.2], [0.3, 0., 0.2], [0.3, 0., 0.]];
    let made = stepped(id, mesh(&square), (points, false, curve), values);
    // The clones leave the square itself where it was.
    let skip = if id == "curve.clone.item" { 4 } else { 0 };
    middles(&made.vertices[skip..])
}
fn middles(points: &[DVec3]) -> Vec<DVec3> {
    points
        .chunks(4)
        .map(|c| c.iter().sum::<DVec3>() / 4.)
        .collect()
}

fn near(ours: &[DVec3], measured: &[[f64; 3]]) {
    assert_eq!(ours.len(), measured.len());
    for (a, &b) in ours.iter().zip(measured) {
        assert!(a.distance(b.into()) < 1.2e-4, "{a} instead of {b:?}");
    }
}

/// CES-03 on a Curve of three spans; plain equal lengths are 0.003 off.
#[test]
fn sections_stand_where_measured_on_a_curve() {
    let four = json!({ "number": 4 });
    near(
        &centres("curve.extrude.item", &BENT, CURVE, four),
        &[
            [0., 0., 0.],
            [-0.04156, 0.8869, 0.],
            [0.47505, 1.6168, -0.03755],
            [1.21956, 2.0735, 0.07304],
            [2., 2., 0.5],
        ],
    );
    let many = json!({ "number": 24 });
    let ours = centres("curve.extrude.item", &BENT, CURVE, many);
    assert_eq!(ours.len(), 25);
    near(
        &[ours[1], ours[10], ours[20]],
        &[
            [-0.04259, 0.14678, 0.],
            [0.26773, 1.39952, -0.02263],
            [1.49191, 2.10036, 0.19578],
        ],
    );
}

/// CES-04b: Start, End and Slide take their part of the same list.
#[test]
fn start_end_and_slide_use_the_same_lengths() {
    let part = json!({ "number": 4, "start": 0.2, "end": 0.8 });
    near(
        &centres("curve.extrude.item", &BENT, CURVE, part),
        &[
            [-0.08365, 0.71141, 0.],
            [0.11942, 1.20986, -0.0084],
            [0.47505, 1.6168, -0.03756],
            [0.89864, 1.94754, -0.02198],
            [1.38382, 2.09786, 0.14298],
        ],
    );
    let slid = json!({ "number": 4, "slide": 0.3 });
    near(
        &centres("curve.extrude.item", &BENT, CURVE, slid),
        &[
            [0.02542, 1.055, -0.00076],
            [0.41072, 1.55374, -0.0339],
            [0.89864, 1.94754, -0.02198],
            [1.46506, 2.10068, 0.18218],
            [2., 2., 0.5],
        ],
    );
}

#[test]
fn curve_clone_uses_the_same_places() {
    let part = json!({ "number": 4, "start": 0.2, "end": 0.8 });
    near(
        &centres("curve.clone.item", &BENT, CURVE, part),
        &[
            [-0.08365, 0.71142, 0.],
            [0.22891, 1.35356, -0.01903],
            [0.74977, 1.84883, -0.03787],
            [1.38382, 2.09786, 0.14298],
        ],
    );
}

/// CES-03 on a Bezier of one span whose speed varies.
#[test]
fn sections_stand_where_measured_on_a_bezier() {
    let along_x = [[0., 0., 0.], [0.2, 0., 0.], [1.5, 0., 0.], [4., 0., 0.]];
    let many = json!({ "number": 24 });
    let ours = centres("curve.extrude.item", &along_x, CurveKind::Bezier, many);
    assert_eq!(ours.len(), 25);
    near(
        &[ours[1], ours[2], ours[12], ours[24]],
        &[
            [0.17159, 0., 0.],
            [0.33976, 0., 0.],
            [2.00685, 0., 0.],
            [4., 0., 0.],
        ],
    );
}

/// CES-07: a closed path has as many sections as Number, joined in a ring
/// without caps.
#[test]
fn a_closed_curve_makes_a_ring() {
    let points = [
        [0., 0., 0.],
        [1., -0.3, 0.],
        [2.6, 0.4, 0.],
        [1.8, 1.5, 0.],
        [0.3, 0.9, 0.],
    ];
    let square = [[0., 0., 0.], [0., 0., 0.2], [0.3, 0., 0.2], [0.3, 0., 0.]];
    let eight = json!({ "number": 8 });
    let made = stepped(
        "curve.extrude.item",
        mesh(&square),
        (&points, true, CURVE),
        eight,
    );
    assert_eq!(made.faces.len(), 8 * 4);
    near(
        &middles(&made.vertices),
        &[
            [0., 0., 0.],
            [0.79186, -0.30059, 0.],
            [1.64916, -0.15361, 0.],
            [2.435, 0.20699, 0.],
            [2.41239, 0.96706, 0.],
            [1.75783, 1.5095, 0.],
            [0.91991, 1.30113, 0.],
            [0.21951, 0.80479, 0.],
        ],
    );
}

/// A quarter circle, and a straight line of the same kind.
const QUARTER: [[f64; 3]; 4] = [
    [0., 0., 0.],
    [0.5523, 0., 0.],
    [1., 0.4477, 0.],
    [1., 1., 0.],
];
const STRAIGHT: [[f64; 3]; 4] = [[0., 0., 0.], [1.333, 0., 0.], [2.667, 0., 0.], [4., 0., 0.]];

fn automatic(id: &str, points: &[[f64; 3]], smooth: f64, part: (f64, f64)) -> Vec<DVec3> {
    let values = json!({ "auto": true, "smooth": smooth, "start": part.0, "end": part.1 });
    centres(id, points, CurveKind::Bezier, values)
}

/// CES-20..22, 25: as many steps as measured, for each Smoothing Angle.
#[test]
fn automatic_makes_the_measured_number_of_steps() {
    let steps = |points: &[[f64; 3]], smooth, part| {
        automatic("curve.extrude.item", points, smooth, part).len() - 1
    };
    let bend = [(0.02, 18), (0.03, 15), (0.05, 12), (0.087, 9), (0.15, 5)];
    for (smooth, measured) in bend.into_iter().chain([(0.3, 3), (0.5, 2), (2., 2)]) {
        assert_eq!(steps(&QUARTER, smooth, (0., 1.)), measured, "{smooth}");
    }
    for (smooth, measured) in [(0.05, 12), (0.087, 12), (0.3, 8)] {
        assert_eq!(steps(&STRAIGHT, smooth, (0., 1.)), measured, "{smooth}");
    }
    for (smooth, measured) in [(0.05, 6), (0.087, 5), (0.3, 2)] {
        assert_eq!(steps(&QUARTER, smooth, (0.25, 0.75)), measured, "{smooth}");
    }
}

/// CES-20: Automatic doesn't look at Number.
#[test]
fn automatic_ignores_number() {
    let made = |number: u32| {
        let values = json!({ "auto": true, "smooth": 0.087, "number": number });
        centres("curve.extrude.item", &BENT, CURVE, values)
    };
    assert_eq!(made(4), made(100));
}

/// CES-21, 24: no step but the last is outside the smallest and the largest
/// for its angle, and the last is at least half the smallest.
#[test]
fn automatic_steps_stay_within_their_limits() {
    for (smooth, most, fewest) in [(0.05, 12., 4.), (0.15, 8., 3.), (0.5, 7., 2.)] {
        let ours = automatic("curve.extrude.item", &QUARTER, smooth, (0., 1.));
        let length = std::f64::consts::FRAC_PI_2;
        for (k, w) in ours.windows(2).enumerate() {
            // The arc over a chord of a circle with radius 1.
            let step = 2. * (w[0].distance(w[1]) / 2.).asin() / length;
            let least = if k + 2 == ours.len() { 0.5 } else { 1. };
            let within = step > least / most - 0.01 && step < 1. / fewest + 0.01;
            assert!(within, "{smooth}: step {k} is {step}");
        }
        assert!(ours.last().unwrap().distance(DVec3::new(1., 1., 0.)) < 1e-6);
    }
}

#[test]
fn curve_clone_follows_automatic_too() {
    let extruded = automatic("curve.extrude.item", &QUARTER, 0.05, (0., 1.));
    let copies = automatic("curve.clone.item", &QUARTER, 0.05, (0., 1.));
    assert_eq!(copies.len(), extruded.len());
}

/// A path straight up Z, away from the origin.
const UP: [[f64; 3]; 4] = [
    [2., 0., 1.],
    [2., 0., 5. / 3.],
    [2., 0., 7. / 3.],
    [2., 0., 3.],
];

/// The first section of a Curve Extrude of `polygons` along [`UP`].
fn first_section(polygons: &[[[f64; 3]; 4]], values: Value) -> Vec<DVec3> {
    let mut source = Mesh::default();
    for polygon in polygons {
        let one = mesh(polygon);
        let first = source.vertices.len() as u32;
        source.vertices.extend(one.vertices);
        source.faces.extend(one.faces.into_iter().map(|mut f| {
            f.vertices.iter_mut().for_each(|v| *v += first);
            f
        }));
    }
    let line = (&UP[..], false, CurveKind::Bezier);
    let made = stepped("curve.extrude.item", source, line, values);
    let near_start = |v: &DVec3| (v.z - 1.).abs() < 0.2;
    made.vertices.into_iter().filter(near_start).collect()
}
fn same_places(ours: &[DVec3], measured: &[[f64; 3]]) {
    assert_eq!(ours.len(), measured.len(), "{ours:?}");
    for &m in measured {
        let found = ours.iter().any(|p| p.distance(m.into()) < 1.2e-4);
        assert!(found, "{m:?} is missing in {ours:?}");
    }
}
const FLAT: [[f64; 3]; 4] = [
    [0.5, 0., 0.4],
    [0.8, 0., 0.4],
    [0.8, 0., 0.6],
    [0.5, 0., 0.6],
];

/// CES-40, 41: Angle turns about the mesh's origin, and Pivot names what sits
/// on the path.
#[test]
fn angle_turns_about_the_origin_and_pivot_shifts() {
    let left_top = 1;
    same_places(
        &first_section(&[FLAT], json!({ "number": 4, "angle": 0.5 })),
        &[
            [1.9806, 0.3887, 1.],
            [2.2438, 0.5325, 1.],
            [2.3397, 0.357, 1.],
            [2.0764, 0.2132, 1.],
        ],
    );
    let values = json!({ "number": 4, "angle": 0.5, "pivot": left_top });
    same_places(
        &first_section(&[FLAT], values),
        &[
            [1.8969, 0.229, 1.],
            [2.1601, 0.3728, 1.],
            [2.256, 0.1973, 1.],
            [1.9928, 0.0535, 1.],
        ],
    );
}

/// CES-45: polygons that aren't joined keep their distance and lie about the
/// middle of the box round all of them.
#[test]
fn several_polygons_move_as_one_piece() {
    let other = [
        [1.6, 0., 0.3],
        [2.1, 0., 0.3],
        [2.1, 0., 0.7],
        [1.6, 0., 0.7],
    ];
    same_places(
        &first_section(&[FLAT, other], json!({ "number": 4 })),
        &[
            [1.2, 0.1, 1.],
            [1.5, 0.1, 1.],
            [1.5, -0.1, 1.],
            [1.2, -0.1, 1.],
            [2.3, 0.2, 1.],
            [2.8, 0.2, 1.],
            [2.8, -0.2, 1.],
            [2.3, -0.2, 1.],
        ],
    );
}
