//! Curve Sweep's Scale and Twist keys (CSW-70..88), against the measured
//! ring sizes and turns: a 2 m straight curve, 13 rings.
use crate::mesh_stack_tools::{add, curve_squares, ok, with_base};
use glam::DVec3;
use operandi_core::*;
use serde_json::{Value, json};

const RINGS: usize = 13;
/// The step's size, so a ring's radius is half of its percentage.
const SIZE: f64 = 0.2;

/// A curve through `points`.
fn curve(points: &[DVec3]) -> Mesh {
    let m = Mesh {
        vertices: points.to_vec(),
        ..Default::default()
    };
    let all: Vec<u32> = (0..points.len() as u32).collect();
    curve_commands::make_curve(&m, &all, false).unwrap().0
}

/// Keys from (position %, value %, shape).
fn keys(list: &[(f64, f64, &str)]) -> Value {
    list.iter()
        .map(|(at, out, shape)| json!({"at": at / 100., "out": out / 100., "shape": shape}))
        .collect()
}

fn swept(base: Mesh, values: Value) -> Mesh {
    let (mut e, id) = with_base(base);
    let mut all = json!({ "steps": RINGS - 1, "size": SIZE });
    for (k, v) in values.as_object().unwrap() {
        all[k] = v.clone();
    }
    add(&mut e, id, "curve.sweep", all);
    ok(&e, id)
}

fn straight() -> Mesh {
    curve(&[DVec3::ZERO, DVec3::Y * 2.])
}

/// The tube's rings on [`straight`], first to last.
fn rings(m: &Mesh) -> Vec<Vec<DVec3>> {
    (0..RINGS)
        .map(|k| {
            let y = 2. * k as f64 / (RINGS - 1) as f64;
            let ring: Vec<DVec3> = m.vertices[2..]
                .iter()
                .copied()
                .filter(|p| (p.y - y).abs() < 1e-6)
                .collect();
            assert_eq!(ring.len(), 8, "ring {k} keeps its points");
            ring
        })
        .collect()
}

/// Each ring's size in percent of the profile's own.
fn sizes(scale: Value) -> Vec<f64> {
    let m = swept(straight(), json!({ "scale": scale }));
    rings(&m)
        .iter()
        .map(|r| (r[0] - DVec3::Y * r[0].y).length() / (SIZE / 2.) * 100.)
        .collect()
}

fn assert_sizes(what: &str, got: &[f64], want: &[f64]) {
    assert_eq!(got.len(), want.len(), "{what}");
    for (k, (g, w)) in got.iter().zip(want).enumerate() {
        assert!((g - w).abs() < 0.06, "{what}, ring {k}: {g} not {w}");
    }
}

#[test]
fn scale_keys_give_the_measured_ring_sizes() {
    let (s, l) = ("Smooth", "Linear");
    let there_and_back = |half: &[f64]| -> Vec<f64> {
        let back = half.iter().rev().skip(1);
        half.iter().chain(back).copied().collect()
    };
    let cases = [
        (
            "two linear",
            keys(&[(0., 100., l), (100., 50., l)]),
            vec![
                100., 95.8, 91.7, 87.5, 83.3, 79.2, 75., 70.8, 66.7, 62.5, 58.3, 54.2, 50.,
            ],
        ),
        (
            "two smooth",
            keys(&[(0., 100., s), (100., 50., s)]),
            vec![
                100., 99., 96.3, 92.2, 87., 81.2, 75., 68.8, 63., 57.8, 53.7, 51., 50.,
            ],
        ),
        (
            "low point, linear",
            keys(&[(0., 100., l), (50., 40., l), (100., 100., l)]),
            there_and_back(&[100., 90., 80., 70., 60., 50., 40.]),
        ),
        (
            "low point, smooth",
            keys(&[(0., 100., s), (50., 40., s), (100., 100., s)]),
            there_and_back(&[100., 95.6, 84.4, 70., 55.6, 44.4, 40.]),
        ),
        (
            "smooth key on a slope",
            keys(&[(0., 100., s), (50., 80., s), (100., 0., s)]),
            vec![
                100., 99.91, 99.26, 97.5, 94.07, 88.43, 80., 67.13, 50.37, 32.5, 16.3, 4.54, 0.,
            ],
        ),
        (
            "smooth key early on a slope",
            keys(&[(0., 100., s), (25., 80., s), (100., 0., s)]),
            vec![
                100., 97.59, 90.74, 80., 67.38, 54.78, 42.59, 31.21, 21.02, 12.41, 5.78, 1.51, 0.,
            ],
        ),
        (
            "the slope's limit",
            keys(&[(0., 100., s), (25., 20., s), (100., 0., s)]),
            vec![
                100., 80.74, 43.7, 20., 14.05, 9.41, 5.93, 3.43, 1.76, 0.74, 0.22, 0.03, 0.,
            ],
        ),
        (
            "linear between smooth",
            keys(&[(0., 100., s), (50., 80., l), (100., 0., s)]),
            vec![
                100., 98.98, 96.3, 92.5, 88.15, 83.8, 80., 64.81, 47.41, 30., 14.81, 4.07, 0.,
            ],
        ),
        (
            "smooth between linear",
            keys(&[(0., 100., l), (50., 80., s), (100., 0., l)]),
            vec![
                100., 97.59, 96.3, 95., 92.59, 87.96, 80., 68.98, 56.3, 42.5, 28.15, 13.8, 0.,
            ],
        ),
        (
            "held outside the keys",
            keys(&[(25., 100., l), (75., 50., l)]),
            vec![
                100., 100., 100., 100., 91.67, 83.33, 75., 66.67, 58.33, 50., 50., 50., 50.,
            ],
        ),
        (
            "stepped: the new value is there at its key",
            keys(&[(0., 100., s), (50., 40., "Stepped")]),
            [vec![100.; 6], vec![40.; 7]].concat(),
        ),
        ("one key", keys(&[(70., 50., s)]), vec![50.; RINGS]),
    ];
    for (what, scale, want) in cases {
        assert_sizes(what, &sizes(scale), &want);
    }
}

/// CSW-85..87: one full turn at 100 %, clockwise looking back along the
/// path from its end; the same curve between keys as Scale.
#[test]
fn twist_keys_turn_the_rings_as_measured() {
    let twist = keys(&[(0., 0., "Smooth"), (100., 100., "Smooth")]);
    let plain = rings(&swept(straight(), json!({})));
    let turned = rings(&swept(straight(), json!({ "twist": twist })));
    let want = [
        0., 7.08, 26.67, 56.25, 93.33, 135.42, 180., 224.58, 266.67, 303.75, 333.33, 352.92, 360.,
    ];
    for (k, want) in want.iter().enumerate() {
        // The path runs along +Y: a positive twist turns +X towards +Z.
        let angle = |p: DVec3| p.z.atan2(p.x).to_degrees();
        let by = (angle(turned[k][0]) - angle(plain[k][0])).rem_euclid(360.);
        let off = (by - want).rem_euclid(360.);
        assert!(off.min(360. - off) < 0.01, "ring {k}: {by} not {want}");
    }
}

/// CSW-72: positions go by the curve's length, not its points.
#[test]
fn keys_follow_the_curves_length() {
    let mut line = curve(&[DVec3::ZERO, DVec3::Y * 0.5, DVec3::Y * 2.]);
    line.attributes.representations[0] = PolygonRepresentation::Polyline {
        closed: false,
        curve: CurveKind::Line,
    };
    let scale = keys(&[(0., 100., "Linear"), (100., 0., "Linear")]);
    let m = swept(line, json!({ "scale": scale }));
    let middle: Vec<_> = m.vertices[3..]
        .iter()
        .filter(|p| (p.y - 0.5).abs() < 1e-9)
        .collect();
    assert_eq!(middle.len(), 8);
    let radius = (*middle[0] - DVec3::Y * 0.5).length();
    assert!((radius - 0.75 * SIZE / 2.).abs() < 1e-9, "{radius}");
}

/// CSW-76, CSW-77: a size of 0 keeps the ring's points and the cap, and a
/// negative size comes out on the other side.
#[test]
fn sizes_of_zero_and_below_are_kept() {
    let scale = keys(&[(0., 100., "Linear"), (100., 0., "Linear")]);
    let m = swept(straight(), json!({ "scale": scale, "capMode": 3 }));
    assert_eq!(m.faces.len(), 1 + (RINGS - 1) * 8 + 2);
    assert_eq!(m.vertices.len(), 2 + RINGS * 8);
    m.validate().unwrap();
    let scale = keys(&[(0., 0., "Smooth")]);
    let m = swept(straight(), json!({ "scale": scale, "capMode": 3 }));
    assert_eq!(m.faces.len(), 1 + (RINGS - 1) * 8 + 2);
    let through = keys(&[(0., 100., "Linear"), (100., -100., "Linear")]);
    let ends = rings(&swept(straight(), json!({ "scale": through })));
    let (first, last) = (ends[0][0], ends[RINGS - 1][0] - DVec3::Y * 2.);
    assert!((first + last).length() < 1e-9, "{first} {last}");
}

/// CSW-78: a closed curve doesn't blend at its seam: the last ring before
/// it is 1/12 short of the end value, then the tube jumps back to the first.
#[test]
fn a_closed_curve_jumps_at_its_seam() {
    let scale = keys(&[(0., 100., "Linear"), (100., 50., "Linear")]);
    let base = curve_squares(&[DVec3::ZERO], false);
    let points = base.vertices.len();
    let m = swept(base, json!({ "scale": scale }));
    assert_eq!(m.vertices.len(), points + 12 * 8);
    assert_eq!(m.faces.len(), 1 + 12 * 8);
    let ring = |k: usize| {
        let r = &m.vertices[points + k * 8..points + (k + 1) * 8];
        let centre = r.iter().sum::<DVec3>() / 8.;
        (r[0] - centre).length() / (SIZE / 2.)
    };
    assert!((ring(0) - 1.).abs() < 1e-6, "{}", ring(0));
    let last = ring(11);
    assert!((0.53..0.56).contains(&last), "{last}");
}

/// Undo, save and reopen keep the keys; a step saved before there were any
/// reads as unchanged; bad keys are refused and change nothing.
#[test]
fn keys_are_kept_checked_and_optional() {
    let (mut e, id) = with_base(straight());
    let op = add(&mut e, id, "curve.sweep", json!({}));
    let plain = ok(&e, id);
    let mut set = |values: Value| {
        let values = values.as_object().unwrap().clone();
        e.dispatch(Command::MeshOpSet { op, values })
    };
    assert!(set(json!({ "scale": [] })).is_err());
    let backwards = keys(&[(50., 1., "Smooth"), (0., 1., "Smooth")]);
    assert!(set(json!({ "twist": backwards })).is_err());
    set(json!({ "scale": keys(&[(0., 100., "Linear"), (100., 20., "Linear")]) })).unwrap();
    let tapered = ok(&e, id);
    assert_ne!(tapered, plain);
    let bytes = persistence::encode(&e.scene).unwrap();
    let reopened = Editor {
        scene: persistence::decode(&bytes).unwrap(),
        ..Default::default()
    };
    assert_eq!(ok(&reopened, id), tapered);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(ok(&e, id), plain);
    let def = meshop_types::op_def("curve.sweep").unwrap();
    let mut old = def.defaults();
    let map = old.as_object_mut().unwrap();
    map.remove("scale");
    map.remove("twist");
    assert_eq!(def.read(1, &old).unwrap(), def.defaults());
}
