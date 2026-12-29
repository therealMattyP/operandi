//! A MaterialX graph's surface as standard nodes and `open_pbr_surface`
//! inputs, for a graph layer mixed over the shader tree's surface
//! (`tree_graph_layer`). The surface shaders are read as
//! `materialx::cycles` reads them for the renderer: `standard_surface`
//! through MaterialX's published translation graph, `gltf_pbr` and
//! `UsdPreviewSurface` input by input, a `mix` of two surfaces as a mix of
//! their inputs.
use super::constants::value;
use super::doc::{Document, Element, Port};
use super::expand::Expand;
use super::openpbr_mix::{self, constant};
use super::{import, stdlib};
use crate::openpbr::{DEFAULT_LENGTH_IN_METRES, Param, STRENGTH_PER_NIT};
use std::path::Path;

/// How deep `mix`es of surfaces may nest.
const MAX_MIXES: usize = 64;

/// A graph's surface: the nodes it needs and the `open_pbr_surface`
/// inputs it sets (the others are OpenPBR's defaults).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphSurface {
    pub elements: Vec<Element>,
    pub inputs: Vec<Port>,
    /// What is approximated or left out, one line each.
    pub notes: Vec<String>,
}

/// Material `material` of `doc`, its element names starting with `prefix`
/// and its pictures read from `folder`.
pub fn surface(doc: &Document, material: &str, folder: &Path, prefix: &str) -> GraphSurface {
    let mut x = Expand::new(doc, folder, prefix);
    let mat = doc
        .all("surfacematerial")
        .find(|m| m.name == material)
        .or_else(|| doc.all("surfacematerial").next());
    let shader = mat
        .and_then(|m| m.input("surfaceshader"))
        .and_then(|p| x.shader(0, p))
        .or_else(|| {
            let e = doc
                .elements
                .iter()
                .find(|e| e.ty == "surfaceshader" && e.category != "nodedef")?;
            Some((0, e))
        });
    let inputs = match shader {
        Some((at, el)) => shader_inputs(&mut x, at, el, 0),
        None => {
            x.notes.insert("the graph has no surface shader".into());
            Vec::new()
        }
    };
    if mat.is_some_and(|m| m.input("displacementshader").is_some()) {
        x.notes.insert("the graph's displacement".into());
    }
    GraphSurface {
        elements: x.elements,
        inputs,
        notes: x.notes.into_iter().collect(),
    }
}

fn shader_inputs<'a>(x: &mut Expand<'a>, at: usize, el: &'a Element, depth: usize) -> Vec<Port> {
    match el.category.as_str() {
        "open_pbr_surface" => {
            let mut out = Vec::new();
            for p in &el.inputs {
                let Some(param) = Param::from_name(&p.name) else {
                    continue;
                };
                if let Some(q) = x.port(at, p) {
                    out.push(if param.is_length() { length(x, q) } else { q });
                }
            }
            out
        }
        "standard_surface" => standard_surface(x, at, el),
        "gltf_pbr" => gltf(x, at, el),
        "UsdPreviewSurface" => usd_preview(x, at, el),
        "surface_unlit" => unlit(x, at, el),
        "mix" if depth < MAX_MIXES => {
            let side = |x: &mut Expand<'a>, k: &str| {
                el.input(k)
                    .and_then(|p| x.shader(at, p))
                    .map(|(f, e)| shader_inputs(x, f, e, depth + 1))
                    .unwrap_or_else(black)
            };
            let bg = side(x, "bg");
            let fg = side(x, "fg");
            let f = el
                .input("mix")
                .and_then(|p| x.port(at, p))
                .unwrap_or_else(|| openpbr_mix::constant_float(0.));
            x.notes.insert(format!(
                "{}: a mix of two surfaces is one surface with mixed inputs (approximate)",
                el.name
            ));
            let Expand {
                names, elements, ..
            } = x;
            openpbr_mix::mix(
                &bg,
                &fg,
                &f,
                &mut openpbr_mix::Sink {
                    elements,
                    fresh: &mut |b| names.fresh(b),
                },
            )
        }
        _ => {
            x.notes.insert(format!(
                "{} ({}) has no OpenPBR form; drawn as a plain surface",
                el.name, el.category
            ));
            Vec::new()
        }
    }
}

/// A surface that gives nothing.
pub(super) fn black() -> Vec<Port> {
    vec![
        constant("base_weight", &[0.]),
        constant("specular_weight", &[0.]),
    ]
}

/// A length in its own unit as OpenPBR's centimetres.
fn length(x: &mut Expand, mut p: Port) -> Port {
    let factor = p
        .unit
        .as_deref()
        .and_then(import::metres_per)
        .map_or(1., |m| m / DEFAULT_LENGTH_IN_METRES);
    p.unit = None;
    p.unittype = None;
    if factor == 1. {
        return p;
    }
    match value(&p) {
        Some(v) => constant(&p.name, &v.iter().map(|v| v * factor).collect::<Vec<_>>()),
        None => {
            let scaled = node(
                x,
                &p.name,
                ("multiply", "float"),
                vec![
                    named(&p, "in1"),
                    named(&openpbr_mix::constant_float(factor), "in2"),
                ],
            );
            named(&scaled, &p.name)
        }
    }
}

fn named(p: &Port, name: &str) -> Port {
    Port {
        name: name.into(),
        ..p.clone()
    }
}

fn node(x: &mut Expand, base: &str, (category, ty): (&str, &str), inputs: Vec<Port>) -> Port {
    let name = x.names.fresh(base);
    x.elements.push(Element {
        category: category.into(),
        name: name.clone(),
        ty: ty.into(),
        inputs,
        ..Element::default()
    });
    Port {
        ty: ty.into(),
        nodename: Some(name),
        ..Port::default()
    }
}

/// The graph's own inputs of `el`, under their OpenPBR names; where the
/// graph sets none, the shader's default when it isn't OpenPBR's.
fn renamed<'a>(
    x: &mut Expand<'a>,
    at: usize,
    el: &'a Element,
    names: &[(&str, &str)],
) -> Vec<Port> {
    let defaults = stdlib::defaults(&el.category);
    let mut out = Vec::new();
    for (from, to) in names {
        let p = match el.input(from) {
            Some(p) => x.port(at, p),
            None => defaults.get(*from).filter(|p| p.value.is_some()).cloned(),
        };
        out.extend(p.map(|p| named(&p, to)));
    }
    out
}

/// MaterialX's published standard_surface -> open_pbr_surface graph.
fn standard_surface<'a>(x: &mut Expand<'a>, at: usize, el: &'a Element) -> Vec<Port> {
    let graph = stdlib::standard_to_openpbr();
    let Some(def) = graph
        .attrs
        .get("nodedef")
        .and_then(|d| stdlib::nodedef_named(d))
    else {
        return Vec::new();
    };
    let frame = x.enter(at, el, def, graph);
    let mut out = Vec::new();
    for o in &graph.outputs {
        let Some(name) = o
            .name
            .strip_suffix("_out")
            .filter(|n| Param::from_name(n).is_some())
        else {
            continue;
        };
        out.extend(x.port(frame, o).map(|p| named(&p, name)));
    }
    out.extend(renamed(
        x,
        at,
        el,
        &[
            ("normal", "geometry_normal"),
            ("coat_normal", "geometry_coat_normal"),
            ("tangent", "geometry_tangent"),
        ],
    ));
    out
}

fn gltf<'a>(x: &mut Expand<'a>, at: usize, el: &'a Element) -> Vec<Port> {
    let mut out = renamed(
        x,
        at,
        el,
        &[
            ("base_color", "base_color"),
            ("alpha", "geometry_opacity"),
            ("metallic", "base_metalness"),
            ("roughness", "specular_roughness"),
            ("transmission", "transmission_weight"),
            // glTF tints what passes through by the base colour.
            ("base_color", "transmission_color"),
            ("specular", "specular_weight"),
            ("specular_color", "specular_color"),
            ("ior", "specular_ior"),
            ("sheen_color", "fuzz_color"),
            ("sheen_roughness", "fuzz_roughness"),
            ("clearcoat", "coat_weight"),
            ("clearcoat_roughness", "coat_roughness"),
            ("emissive", "emission_color"),
            ("emissive_strength", "emission_luminance"),
            ("normal", "geometry_normal"),
            ("clearcoat_normal", "geometry_coat_normal"),
        ],
    );
    // The sheen's colour is its amount: black is none.
    let sheen = out
        .iter()
        .find(|p| p.name == "fuzz_color")
        .and_then(value)
        .is_none_or(|c| c.iter().any(|v| *v != 0.));
    out.push(constant("fuzz_weight", &[f64::from(u8::from(sheen))]));
    for left in ["iridescence", "dispersion", "attenuation_distance"] {
        if el.input(left).is_some() {
            x.notes.insert(format!("{}'s {left}", el.name));
        }
    }
    out
}

fn usd_preview<'a>(x: &mut Expand<'a>, at: usize, el: &'a Element) -> Vec<Port> {
    let mut out = renamed(
        x,
        at,
        el,
        &[
            ("diffuseColor", "base_color"),
            ("metallic", "base_metalness"),
            ("roughness", "specular_roughness"),
            ("ior", "specular_ior"),
            ("clearcoat", "coat_weight"),
            ("clearcoatRoughness", "coat_roughness"),
            ("opacity", "geometry_opacity"),
            ("emissiveColor", "emission_color"),
        ],
    );
    let glows = out
        .iter()
        .find(|p| p.name == "emission_color")
        .and_then(value)
        .is_none_or(|c| c.iter().any(|v| *v != 0.));
    if glows {
        out.push(constant("emission_luminance", &[1. / STRENGTH_PER_NIT]));
    }
    if let Some(n) = el.input("normal").and_then(|p| x.port(at, p))
        && n.nodename.is_some()
    {
        // USD's normals are -1..1; a normal map reads 0..1.
        let half = Port {
            name: "in2".into(),
            ty: "float".into(),
            value: Some("0.5".into()),
            ..Port::default()
        };
        let n = node(
            x,
            "normal_half",
            ("multiply", "vector3"),
            vec![named(&n, "in1"), half.clone()],
        );
        let n = node(
            x,
            "normal_colour",
            ("add", "vector3"),
            vec![named(&n, "in1"), half],
        );
        let n = node(
            x,
            "normal_map",
            ("normalmap", "vector3"),
            vec![named(&n, "in")],
        );
        out.push(named(&n, "geometry_normal"));
    }
    let on = |k: &str| el.input(k).is_some_and(|p| p.value.as_deref() != Some("0"));
    if on("useSpecularWorkflow") {
        x.notes.insert(format!(
            "{}: the specular workflow read as metalness",
            el.name
        ));
    }
    if on("displacement") {
        x.notes.insert(format!("{}'s displacement", el.name));
    }
    out
}

/// Light given and light let through, no reflection.
fn unlit<'a>(x: &mut Expand<'a>, at: usize, el: &'a Element) -> Vec<Port> {
    let mut out = black();
    out.extend(renamed(
        x,
        at,
        el,
        &[
            ("emission", "emission_luminance"),
            ("emission_color", "emission_color"),
            ("opacity", "geometry_opacity"),
        ],
    ));
    if el.input("transmission").is_some() {
        x.notes.insert(format!("{}'s transmission", el.name));
    }
    out
}
