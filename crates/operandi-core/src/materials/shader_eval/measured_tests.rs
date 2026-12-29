//! Textures as measured (LTL-12..95), and that layers without the marker
//! keep the look they were saved with.
use super::*;
use crate::procedural::{Pattern, Procedural, ProceduralKind, yarn_height};
use crate::shader_tree::{ImageSettings, Projection as P};
use crate::texture_locator::{LocatorFrame, TextureLocator};

const FACES: [[f64; 3]; 6] = [
    [1., 0., 0.],
    [-1., 0., 0.],
    [0., 1., 0.],
    [0., -1., 0.],
    [0., 0., 1.],
    [0., 0., -1.],
];
const POINT: [f64; 3] = [0.1, 0.2, 0.3];
const LOCATOR: u64 = 5;

fn layer(source: TextureSource) -> TextureLayer {
    TextureLayer {
        source,
        effect: TextureEffect::DiffuseColor,
        locator: Some(LOCATOR),
        legacy_projection: None,
        legacy_axis: None,
        ignore_scale_group: false,
        node_input: None,
    }
}
fn picture(settings: ImageSettings) -> TextureLayer {
    layer(TextureSource::ImageMap {
        image: Some(1),
        settings: Box::new(settings),
    })
}
fn at(position: [f64; 3], normal: [f64; 3], uv: [f64; 2]) -> ShadingPoint {
    ShadingPoint {
        position,
        uv,
        normal,
    }
}
/// Where a picture placed by `l` is read, seen from a face.
fn lands(l: &TextureLocator, p: &ShadingPoint) -> [f64; 2] {
    let frames = [LocatorFrame::unplaced(LOCATOR, l.clone())];
    let ctx = Context {
        item: 1,
        ancestors: &[],
        material: "",
        part: None,
        sets: &[],
        locators: &frames,
    };
    let t = picture(ImageSettings::default());
    let none = |_: &ImageLookup, _: [f64; 2]| [0.; 4];
    let read = |e: &Expr| e.eval_at(p, &none);
    let v = match Placement::of_picture(&t, &ctx) {
        Placement::Solid { .. } => panic!("no picture"),
        Placement::Coords { image, .. } => read(&image),
        Placement::Faces { faces, .. } => {
            let f = faces.iter().find(|f| read(&f.weight)[0] == 1.);
            read(&f.expect("a face").image)
        }
    };
    [v[0], v[1]]
}
fn locator(projection: P, axis: u8) -> TextureLocator {
    TextureLocator {
        axis,
        ..TextureLocator::new(projection)
    }
}
fn assert_near(got: [f64; 2], want: [f64; 2], what: &str) {
    assert!(
        (0..2).all(|k| (got[k] - want[k]).abs() < 1e-9),
        "{what}: {got:?}, not {want:?}"
    );
}

/// LTL-12, 14, 90, 91, 95: the turn comes first, both about the middle.
#[test]
fn repeats_and_turns_go_about_the_middle() {
    let read = |repeat, uv_rotation, uv| {
        let l = TextureLocator {
            repeat,
            uv_rotation,
            ..locator(P::UvMap, 2)
        };
        lands(&l, &at([0.; 3], FACES[4], uv))
    };
    assert_near(read([2., 1.], 0., [0.05, 0.3]), [-0.4, 0.3], "count 2");
    assert_near(read([1.5, 1.], 0., [0.05, 0.3]), [-0.175, 0.3], "count 1.5");
    // The picture's bottom left lands top left.
    assert_near(read([1., 1.], 90., [0., 1.]), [0., 0.], "a quarter turn");
    let (a, b) = (0.7 - 0.5, 0.2 - 0.5);
    let (s, c) = 30f64.to_radians().sin_cos();
    let want = [(c * a - s * b) * 2. + 0.5, (s * a + c * b) + 0.5];
    assert_near(read([2., 1.], 30., [0.7, 0.2]), want, "both");
}

/// LTL-15, 92: x, y, z to u, v along each axis; no repeats (LTL-14).
#[test]
fn planar_lands_as_measured() {
    let wants = [[0.8, 0.7], [0.6, 0.8], [0.6, 0.7]];
    for (axis, want) in wants.into_iter().enumerate() {
        let mut l = locator(P::Planar, axis as u8);
        l.repeat = [3., 2.];
        let got = lands(&l, &at(POINT, FACES[axis * 2], [0.; 2]));
        assert_near(got, want, &format!("axis {axis}"));
    }
}

/// LTL-15.
#[test]
fn cylinder_and_sphere_turn_as_measured() {
    let [x, y, z] = POINT;
    let turn = |a: f64, b: f64| 0.5 + a.atan2(b) / std::f64::consts::TAU;
    let us = [turn(z, y), turn(x, z), turn(x, y)];
    let length = (x * x + y * y + z * z).sqrt();
    for axis in 0..3u8 {
        let k = usize::from(axis);
        let p = at(POINT, FACES[4], [0.; 2]);
        let got = lands(&locator(P::Cylindrical, axis), &p);
        assert_near(got, [us[k], POINT[k] + 0.5], &format!("cylinder {axis}"));
        let got = lands(&locator(P::Spherical, axis), &p);
        let v = 0.5 + (POINT[k] / length).asin() / std::f64::consts::PI;
        assert_near(got, [us[k], v], &format!("sphere {axis}"));
    }
}

/// LTL-16, 17, 93: +X, -X, +Y, -Y, +Z, -Z.
#[test]
fn cubic_solid_box_and_triplanar_land_as_measured() {
    let [x, y, z] = POINT.map(|c| c + 0.5);
    let back = |c: f64| 1. - c;
    let cubic = [
        [back(z), y],
        [z, y],
        [x, back(z)],
        [x, z],
        [x, y],
        [back(x), y],
    ];
    let boxed = [
        [y, z],
        [back(y), z],
        [back(x), z],
        [x, z],
        [x, y],
        [x, back(y)],
    ];
    let triplanar = [[z, y], [z, y], [x, z], [x, z], [x, y], [x, y]];
    for (projection, wants) in [
        (P::Cubic, cubic),
        (P::Solid, cubic),
        (P::Box, boxed),
        (P::Triplanar, triplanar),
    ] {
        for (normal, want) in FACES.into_iter().zip(wants) {
            let got = lands(&locator(projection, 0), &at(POINT, normal, [0.; 2]));
            assert_near(got, want, &format!("{projection:?} {normal:?}"));
        }
    }
}

/// LTL-121: the flat projections ignore the repeats and turn about the
/// middle; cylinder and sphere repeat from 0, then turn, a cylinder's
/// height about the middle.
#[test]
fn repeats_and_turns_on_every_projection() {
    let turn = |[u, v]: [f64; 2]| {
        let (s, c) = 30f64.to_radians().sin_cos();
        let (a, b) = (u - 0.5, v - 0.5);
        [c * a - s * b + 0.5, s * a + c * b + 0.5]
    };
    let p = at(POINT, FACES[0], [0.; 2]);
    for projection in [P::Planar, P::Cubic, P::Box, P::Triplanar, P::Solid] {
        let plain = locator(projection, 1);
        assert!(!plain.reads_repeats());
        let changed = TextureLocator {
            repeat: [2., 3.],
            uv_rotation: 30.,
            ..plain.clone()
        };
        let what = format!("{projection:?}");
        assert_near(lands(&changed, &p), turn(lands(&plain, &p)), &what);
    }
    for projection in [P::Cylindrical, P::Spherical] {
        let plain = locator(projection, 1);
        assert!(plain.reads_repeats());
        let changed = TextureLocator {
            repeat: [2., 3.],
            uv_rotation: 30.,
            ..plain.clone()
        };
        let [u, v] = lands(&plain, &p);
        let v = if projection == P::Cylindrical {
            (v - 0.5) * 3. + 0.5
        } else {
            v * 3.
        };
        let what = format!("{projection:?}");
        assert_near(lands(&changed, &p), turn([u * 2., v]), &what);
    }
}

/// Where a pattern placed by `l`, Size `size`, is read.
fn pattern_lands(l: &TextureLocator, size: [f64; 2], p: &ShadingPoint) -> [f64; 2] {
    let frames = [LocatorFrame {
        size,
        ..LocatorFrame::unplaced(LOCATOR, l.clone())
    }];
    let ctx = Context {
        item: 1,
        ancestors: &[],
        material: "",
        part: None,
        sets: &[],
        locators: &frames,
    };
    let t = layer(TextureSource::Procedural(Box::new(Procedural::new(
        ProceduralKind::Checker,
    ))));
    let none = |_: &ImageLookup, _: [f64; 2]| [0.; 4];
    let v = Placement::of(&t, &ctx)
        .procedural_coords()
        .into_iter()
        .find(|(_, _, weight)| weight.eval_at(p, &none)[0] == 1.)
        .map(|(v, _, _)| v.eval_at(p, &none))
        .expect("a face");
    [v[0], v[1]]
}

/// LTL-122: a pattern reads where a picture does, after the tiling; on UV
/// it counts from the corner in the locator's Size.
#[test]
fn patterns_read_where_pictures_do() {
    let wrap = |uv: [f64; 2]| uv.map(|c| c - c.floor());
    for axis in 0..3 {
        let mut l = locator(P::Planar, axis);
        l.uv_rotation = 30.;
        let p = at([0.7, -1.2, 0.4], FACES[4], [0.; 2]);
        let want = wrap(lands(&l, &p));
        assert_near(pattern_lands(&l, [1., 1.], &p), want, "planar");
    }
    // The Size divides only UVs a second time (LTL-125).
    for projection in [P::Cylindrical, P::Spherical, P::Cubic, P::Box] {
        let mut l = locator(projection, 1);
        (l.repeat, l.uv_rotation) = ([2., 3.], 30.);
        for normal in FACES {
            let p = at([0.7, -1.2, 0.4], normal, [0.; 2]);
            let want = wrap(lands(&l, &p));
            let what = format!("{projection:?} {normal:?}");
            assert_near(pattern_lands(&l, [0.5, 0.25], &p), want, &what);
        }
    }
    let mut l = locator(P::UvMap, 2);
    l.repeat = [2., 1.];
    let p = at([0.; 3], FACES[4], [0.9, 0.3]);
    let want = [0.3 / 0.5, 0.3 / 0.25];
    assert_near(pattern_lands(&l, [0.5, 0.25], &p), want, "UV");
    // The end of the picture's edge stretches the pattern's too.
    l.tiling = [crate::texture_locator::Tiling::Edge; 2];
    let want = [1. / 0.5, 0.3 / 0.25];
    assert_near(pattern_lands(&l, [0.5, 0.25], &p), want, "UV, edge");
    // Reset leaves a pattern whole.
    l.tiling = [crate::texture_locator::Tiling::Reset; 2];
    let want = [1.3 / 0.5, 0.3 / 0.25];
    assert_near(pattern_lands(&l, [0.5, 0.25], &p), want, "UV, reset");
    // As before without the marker: no turn, tiling or Size.
    let old = l.placed_as_before();
    assert_near(pattern_lands(&old, [0.5, 0.25], &p), [1.8, 0.3], "older");
}

/// The value and coverage a picture of one flat `colour` gives.
fn adjusted(s: ImageSettings, colour: [f64; 3], color: bool) -> [f64; 3] {
    let lookup = ImageLookup::uv(1, crate::shader_tree::Filtering::Bilinear);
    let state = Surface::start();
    let below = Below {
        state: &state,
        own: None,
        drives: &[],
    };
    let (v, _) = image_value(lookup, &s, color, &below);
    v.eval(&|_, _| [colour[0], colour[1], colour[2], 1.])
}

/// LTL-33, 94 (white there is 0.955 of the light, here 1).
#[test]
fn adjustments_go_in_the_measured_order() {
    let s = |f: fn(&mut ImageSettings)| {
        let mut s = ImageSettings::default();
        f(&mut s);
        s
    };
    let close = |got: [f64; 3], want: f64| {
        assert!(
            got.iter().all(|v| (v - want).abs() < 1e-9),
            "{got:?}, not {want}"
        );
    };
    for color in [true, false] {
        let brighter = s(|s| s.brightness = 1.5);
        close(adjusted(brighter.clone(), [0.; 3], color), 0.5);
        close(adjusted(brighter, [1.; 3], color), 1.5);
        let lifted = s(|s| s.low_value = 0.25);
        close(adjusted(lifted, [0.; 3], color), 0.25);
        let both = s(|s| (s.low_value, s.contrast) = (0.25, 1.5));
        close(adjusted(both.clone(), [0.; 3], color), 0.125);
        close(adjusted(both, [1.; 3], color), 1.25);
        // Gamma before the inverts.
        let turned = s(|s| {
            s.gamma = 2.;
            (s.invert_red, s.invert_green, s.invert_blue) = (true, true, true);
        });
        close(adjusted(turned, [0.25; 3], color), 0.5);
    }
}

/// LTL-61.
#[test]
fn weave_has_two_yarns_with_the_upright_one_on_top_at_the_origin() {
    let (w, r) = (0.6, 0.6);
    // A crossing's middle: the top yarn at its highest.
    assert!((yarn_height(0.25, 0.25, w, r) - 1.).abs() < 1e-9);
    // Between yarns there is nothing.
    assert_eq!(yarn_height(0.5, 0.5, w, r), 0.);
    // Between two crossings the upright yarn is halfway down.
    assert!((yarn_height(0.25, 0.5, w, r) - 0.75).abs() < 1e-9);
    // Its edge has dropped by roundness x width, less the last of the curve.
    let near_edge = yarn_height(0.25 + 0.15 - 1e-9, 0.25, w, r);
    assert!((near_edge - (1. - r * w)).abs() < 1e-3, "{near_edge}");
    // The next cell along has the flat yarn on top, as high.
    assert!((yarn_height(0.75, 0.25, w, r) - 1.).abs() < 1e-9);
    // Zone 1 (the first color) is the top.
    let new = Procedural::new(ProceduralKind::Weave).pattern;
    assert!(matches!(new, Pattern::Weave { measured: true, .. }));
    assert!(new.value(2, [0.25, 0.25, 0.]).abs() < 1e-9);
}

/// LTL-61's Bias and Gain, against its formulas.
#[test]
fn weave_bias_then_gain() {
    let formula = |v: f64, b: f64, g: f64| {
        let v = v / ((1. / b - 2.) * (1. - v) + 1.);
        let k = 1. / (1. - g) - 2.;
        if v < 0.5 {
            v / (k * (1. - 2. * v) + 1.)
        } else {
            (k * (1. - 2. * v) - v) / (k * (1. - 2. * v) - 1.)
        }
    };
    for v in [0., 0.2, 0.45, 0.6, 0.9, 1.] {
        for (b, g) in [(0.5, 0.5), (0.3, 0.5), (0.5, 0.8), (0.7, 0.2)] {
            // Read off a picture so nothing folds away.
            let read = Expr::ImageColor(Box::new(ImageLookup::uv(
                1,
                crate::shader_tree::Filtering::Bilinear,
            )));
            let got = measured_bias_gain(read, b, g).eval(&|_, _| [v, v, v, 1.])[0];
            assert!((got - formula(v, b, g)).abs() < 1e-9, "{v} {b} {g}: {got}");
        }
    }
}

/// Without the marker every projection keeps the formula it had.
#[test]
fn older_locators_land_where_they_did() {
    let [x, y, z] = POINT;
    let repeat = [2., 3.];
    let of = |u: f64, v: f64| [(u + 0.5) * 2., (v + 0.5) * 3.];
    let old = |projection, axis| {
        TextureLocator {
            repeat,
            ..locator(projection, axis)
        }
        .placed_as_before()
    };
    let seen = |l: &TextureLocator, normal| lands(l, &at(POINT, normal, [0.7, 0.2]));
    let planar = [of(-z, y), of(x, -z), of(x, y)];
    for (axis, want) in planar.into_iter().enumerate() {
        let l = old(P::Planar, axis as u8);
        assert_near(seen(&l, FACES[4]), want, "planar");
        for (side, mirror) in [(0, 1.), (1, -1.)] {
            let normal = FACES[axis * 2 + side];
            assert_near(seen(&old(P::Cubic, 0), normal), want, "cubic");
            // Box mirrors u on the negative faces.
            let u = (want[0] / 2. - 0.5) * mirror;
            let boxed = [(u + 0.5) * 2., want[1]];
            assert_near(seen(&old(P::Box, 0), normal), boxed, "box");
        }
    }
    let u = y.atan2(x) / std::f64::consts::TAU;
    assert_near(
        seen(&old(P::Cylindrical, 2), FACES[4]),
        of(u, z),
        "cylinder",
    );
    let mut turned = old(P::UvMap, 2);
    turned.uv_rotation = 90.;
    assert_near(seen(&turned, FACES[4]), [-0.2 * 3., 0.7 * 2.], "UV");
    // Solid showed no picture.
    let frames = [LocatorFrame::unplaced(LOCATOR, old(P::Solid, 0))];
    let ctx = Context {
        item: 1,
        ancestors: &[],
        material: "",
        part: None,
        sets: &[],
        locators: &frames,
    };
    let t = picture(ImageSettings::default());
    assert!(matches!(
        Placement::of_picture(&t, &ctx),
        Placement::Solid { .. }
    ));
}

/// Without the marker Brightness multiplies, before Contrast, and Low and
/// High Value come last, on single numbers only.
#[test]
fn older_pictures_adjust_as_they_did() {
    let s = ImageSettings {
        brightness: 1.5,
        contrast: 2.,
        low_value: 0.2,
        measured: false,
        ..ImageSettings::default()
    };
    let value = (0.4f64 * 1.5 - 0.5) * 2. + 0.5;
    let close = |got: [f64; 3], want: f64| {
        assert!(
            got.iter().all(|v| (v - want).abs() < 1e-9),
            "{got:?}, not {want}"
        );
    };
    close(adjusted(s.clone(), [0.4; 3], true), value);
    close(adjusted(s, [0.4; 3], false), value * 0.8 + 0.2);
}

/// Files from before the marker don't have it, and saving keeps it off.
#[test]
fn files_without_the_marker_stay_without_it() {
    fn round_trip<T: serde::Serialize + serde::de::DeserializeOwned>(value: &T) -> T {
        let mut json = serde_json::to_value(value).unwrap();
        fn strip(v: &mut serde_json::Value) {
            match v {
                serde_json::Value::Object(map) => {
                    map.remove("measured");
                    map.values_mut().for_each(strip);
                }
                serde_json::Value::Array(list) => list.iter_mut().for_each(strip),
                _ => {}
            }
        }
        strip(&mut json);
        serde_json::from_value(json).unwrap()
    }
    let l = round_trip(&TextureLocator::new(P::Planar));
    assert!(!l.measured);
    assert!(!serde_json::to_string(&l).unwrap().contains("measured"));
    let s = round_trip(&ImageSettings::default());
    assert!(!s.measured);
    assert!(!serde_json::to_string(&s).unwrap().contains("measured"));
    let w = round_trip(&Procedural::new(ProceduralKind::Weave));
    assert!(matches!(
        w.pattern,
        Pattern::Weave {
            measured: false,
            ..
        }
    ));
    assert!(!serde_json::to_string(&w).unwrap().contains("measured"));
    // New ones save it.
    let new = serde_json::to_string(&TextureLocator::new(P::Planar)).unwrap();
    assert!(new.contains("\"measured\":true"));
}
