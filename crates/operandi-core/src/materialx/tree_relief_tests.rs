//! The relief nodes, worked out here at a point with
//! `heighttonormal`'s own sums (mx_heighttonormal_vector3.glsl), against
//! what Cycles' Bump node does with the same height.
use super::super::tree_standard::{document, document_for_renderer};
use super::super::{doc, stdlib};
use crate::Scene;
use crate::shader_eval::{Expr, Input, Principled};
use glam::{DVec2, DVec3};

fn bumped(coat: Option<f64>) -> Principled {
    let mut inputs = vec![(Input::Roughness, Expr::scalar(0.3))];
    if coat.is_some() {
        inputs.push((Input::CoatWeight, Expr::scalar(1.)));
    }
    let ctx = crate::shader_eval::Context {
        item: 0,
        ancestors: &[],
        material: crate::material::DEFAULT_MATERIAL,
        part: None,
        sets: &[],
        locators: &[],
    };
    let plain = crate::shader_tree::ShaderTree::default().evaluate(&ctx);
    Principled {
        inputs,
        bump: Some(Expr::times(Expr::DistanceTo([0.; 3]), Expr::scalar(0.2))),
        coat_bump: coat.unwrap_or(0.),
        ..plain.principled()
    }
}

fn written(p: &Principled) -> (doc::Document, Vec<String>) {
    let (text, notes) = document_for_renderer(p, &Scene::default(), "Relief").unwrap();
    (doc::parse(&text).unwrap(), notes)
}

/// A flat surface's pixel: the shading normal, the way to the next pixel
/// across and up, and the height anywhere.
struct Pixel<'a> {
    d: &'a doc::Document,
    at: DVec3,
    normal: DVec3,
    map: DVec3,
    across: DVec3,
    up: DVec3,
    height: &'a dyn Fn(DVec3) -> f64,
}

impl Pixel<'_> {
    /// The world normal OpenPBR's `input` gets.
    fn normal_of(&self, input: &str) -> DVec3 {
        let surface = self.d.element("surface").unwrap();
        self.port(surface, input, self.at)
    }
    /// A node's input at `at`; one number fills all three.
    fn port(&self, el: &doc::Element, name: &str, at: DVec3) -> DVec3 {
        let p = el.input(name).unwrap_or_else(|| panic!("no {name}"));
        match &p.nodename {
            Some(n) => self.node(self.d.element(n).unwrap(), at),
            None => match doc::numbers(p.value.as_deref().unwrap()).unwrap()[..] {
                [v] => DVec3::splat(v),
                [x, y, z] => DVec3::new(x, y, z),
                _ => panic!("{name}"),
            },
        }
    }
    fn node(&self, el: &doc::Element, at: DVec3) -> DVec3 {
        assert!(stdlib::standard_nodedef(el).is_some(), "{}", el.category);
        let p = |name: &str| self.port(el, name, at);
        let one = DVec3::splat;
        match el.category.as_str() {
            "position" => at,
            "normal" => self.normal,
            "normalmap" => self.map,
            "extract" => one(p("in")[p("index").x as usize]),
            "combine2" => DVec3::new(p("in1").x, p("in2").x, 0.),
            "combine3" => DVec3::new(p("in1").x, p("in2").x, p("in3").x),
            "multiply" => p("in1") * p("in2"),
            "divide" => p("in1") / p("in2"),
            "add" => p("in1") + p("in2"),
            "subtract" => p("in1") - p("in2"),
            "max" => p("in1").max(p("in2")),
            "absval" => p("in").abs(),
            "normalize" => p("in").normalize(),
            "dotproduct" => one(p("in1").dot(p("in2"))),
            "mix" => p("bg").lerp(p("fg"), p("mix").x),
            "crossproduct" => p("in1").cross(p("in2")),
            // Row by row, as MaterialX's vectors meet its matrices.
            "transformmatrix" => {
                let mat = el.input("mat").unwrap().nodename.as_deref().unwrap();
                let mat = self.d.element(mat).unwrap();
                let v = p("in").to_array();
                [("in1", v[0]), ("in2", v[1]), ("in3", v[2])]
                    .map(|(row, by)| self.port(mat, row, at) * by)
                    .into_iter()
                    .sum()
            }
            "ifgreatereq" if p("value1").x >= p("value2").x => p("in1"),
            "ifgreatereq" => p("in2"),
            "heighttonormal" => {
                let scale = p("scale").x / 16.;
                let step = |by: DVec3| {
                    let uv = |at| self.port(el, "texcoord", at).truncate();
                    let d: DVec2 = uv(at + by) - uv(at);
                    d.extend(((self.height)(at + by) - (self.height)(at)) * scale)
                };
                let n = step(self.across).cross(step(self.up));
                assert!(n.length() > 1e-8, "taken for no step at all: {n}");
                (n * n.z.signum()).normalize() * 0.5 + 0.5
            }
            other => panic!("the relief has no {other}"),
        }
    }
}

/// Cycles' Bump node (kernel/svm/displace.h) with Distance 1, on a
/// surface whose next pixels are `across` and `up`.
fn cycles_bump(n: DVec3, p: &Pixel, strength: f64) -> DVec3 {
    let dh = |by: DVec3| (p.height)(p.at + by) - (p.height)(p.at);
    let (rx, ry) = (p.up.cross(n), n.cross(p.across));
    let det = p.across.dot(rx);
    let slope = rx * dh(p.across) + ry * dh(p.up);
    let bumped = (n * det.abs() - slope * det.signum()).normalize();
    (bumped * strength + n * (1. - strength)).normalize()
}

#[test]
fn the_nodes_tilt_the_normal_as_cycles_bump_does() {
    let p = bumped(Some(0.4));
    let (d, notes) = written(&p);
    assert!(notes.is_empty(), "{notes:?}");
    let height = |p: DVec3| 0.2 * p.x - 0.35 * p.y + 0.1 * p.z;
    let ways = [
        DVec3::X,
        -DVec3::Y,
        DVec3::Z,
        DVec3::new(1., 1., 1.),
        DVec3::new(-0.3, 0.8, 0.5),
        DVec3::new(0.7, -0.1, -0.7),
    ];
    for normal in ways.map(DVec3::normalize) {
        // Pixels from a tenth of a millimetre to ten centimetres.
        for size in [1e-4, 1e-2, 0.1] {
            let across = normal.any_orthonormal_vector() * size;
            let pixel = Pixel {
                d: &d,
                at: DVec3::new(3., -1., 2.),
                normal,
                map: normal,
                across,
                up: normal.cross(across) * 0.7 + across * 0.2,
                height: &height,
            };
            let near = |a: DVec3, b: DVec3| assert!((a - b).length() < 1e-6, "{normal}: {a} {b}");
            near(
                pixel.normal_of("geometry_normal"),
                cycles_bump(normal, &pixel, 1.),
            );
            near(
                pixel.normal_of("geometry_coat_normal"),
                cycles_bump(normal, &pixel, 0.4),
            );
        }
    }
}

#[test]
fn a_bump_goes_on_top_of_the_normal_map() {
    let mut p = bumped(None);
    p.normal_map = Some(Expr::Const([0.6, 0.5, 0.9]));
    let (d, _) = written(&p);
    let pixel = Pixel {
        d: &d,
        at: DVec3::ONE,
        normal: DVec3::Z,
        map: DVec3::new(0.3, 0.1, 0.9).normalize(),
        across: DVec3::X * 1e-3,
        up: DVec3::Y * 1e-3,
        height: &|p| 0.3 * p.x + 0.1 * p.y,
    };
    let want = cycles_bump(pixel.map, &pixel, 1.);
    let got = pixel.normal_of("geometry_normal");
    assert!((got - want).length() < 1e-6, "{got} {want}");
}

/// How often everything under node `name` is worked through when each
/// input that reads it does so again, as OpenUSD does.
fn reads(d: &doc::Document, from: &doc::Element, name: &str) -> usize {
    let inputs = from.inputs.iter().filter_map(|p| p.nodename.as_deref());
    inputs
        .map(|n| usize::from(n == name) + reads(d, d.element(n).unwrap(), name))
        .sum()
}

#[test]
fn the_layers_under_a_bump_are_read_a_few_times_only() {
    let count = |p: &Principled, input: &str| {
        let (d, _) = written(p);
        let height = d.all("heighttonormal").next().unwrap();
        let height = height.input("in").unwrap().nodename.clone().unwrap();
        let mut surface = d.element("surface").unwrap().clone();
        surface.inputs.retain(|i| i.name == input);
        reads(&d, &surface, &height)
    };
    let mut p = bumped(None);
    assert_eq!(count(&p, "geometry_normal"), 3);
    p.normal_map = Some(Expr::Const([0.6, 0.5, 0.9]));
    assert_eq!(count(&p, "geometry_normal"), 6);
}

#[test]
fn the_clear_coat_follows_as_far_as_it_is_told() {
    let reads = |coat: Option<f64>| {
        let (d, _) = written(&bumped(coat));
        let read = |input: &str| d.element("surface")?.input(input)?.nodename.clone();
        (read("geometry_normal"), read("geometry_coat_normal"))
    };
    let (normal, coat) = reads(Some(1.));
    assert!(normal.is_some() && normal == coat);
    let (normal, coat) = reads(Some(0.5));
    assert!(coat.is_some() && normal != coat);
    assert_eq!(reads(Some(0.)).1, None);
    assert_eq!(reads(None).1, None);
}

#[test]
fn files_still_say_bump_is_left_out() {
    let (text, notes) = document(&bumped(None), &Scene::default(), "Relief").unwrap();
    assert_eq!(notes, ["bump heights"]);
    assert!(!text.contains("heighttonormal"));
    // A height that is the same everywhere tilts nothing.
    let mut p = bumped(None);
    p.bump = Some(Expr::scalar(0.1));
    let (d, notes) = written(&p);
    assert!(notes.is_empty() && d.all("heighttonormal").next().is_none());
}
