//! One OpenPBR surface over another by a factor, as one set of
//! `open_pbr_surface` inputs. MaterialX has a `mix` of two surface
//! shaders, but not every Hydra renderer is known to take it, so the
//! inputs are mixed instead: a Mix Shader (`from_cycles`), a `mix` of
//! surfaces in a MaterialX graph (`graph_surface`) and a Node Material
//! layer over the layers below it (`tree_graph_layer`).
//!
//! An input that changes nothing on one side (the emission colour of a
//! surface that gives no light, everything on a see-through one) takes
//! the other side's value whole. Mixing such leftovers in would tint the
//! result: Cycles mixes what the surfaces reflect, not their settings.
use super::constants::{text, value, width};
use super::doc::{Element, Port, numbers};
use super::stdlib;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// The `open_pbr_surface` inputs and their defaults.
fn defaults() -> &'static BTreeMap<String, Port> {
    static DEFAULTS: OnceLock<BTreeMap<String, Port>> = OnceLock::new();
    DEFAULTS.get_or_init(|| stdlib::defaults("open_pbr_surface"))
}

/// The type of OpenPBR input `name`.
pub(super) fn input_type(name: &str) -> &'static str {
    defaults().get(name).map_or("float", |p| p.ty.as_str())
}

/// OpenPBR input `name` set to `v`.
pub(super) fn constant(name: &str, v: &[f64]) -> Port {
    let ty = input_type(name);
    Port {
        name: name.into(),
        ty: ty.into(),
        value: Some(if ty == "boolean" {
            (v.first().is_some_and(|x| *x != 0.)).to_string()
        } else {
            text(v)
        }),
        ..Port::default()
    }
}

/// `port` as OpenPBR input `name`.
fn renamed(port: &Port, name: &str) -> Port {
    Port {
        name: name.into(),
        ..port.clone()
    }
}

/// One side of the mix: the inputs it sets.
#[derive(Clone, Copy)]
struct Side<'a>(&'a [Port]);
impl<'a> Side<'a> {
    fn port(self, name: &str) -> Option<&'a Port> {
        self.0.iter().find(|p| p.name == name)
    }
    /// The input's number when it is constant (set or OpenPBR's default).
    fn number(self, name: &str) -> Option<f64> {
        let v = match self.port(name) {
            Some(p) => value(p)?,
            None => numbers(defaults().get(name)?.value.as_deref()?)?,
        };
        v.first().copied()
    }
    fn is(self, name: &str, x: f64) -> bool {
        self.number(name) == Some(x)
    }
    /// Whether OpenPBR input `name` changes nothing on this surface.
    fn idle(self, name: &str) -> bool {
        if name == "geometry_opacity" {
            return false;
        }
        if self.is("geometry_opacity", 0.) {
            return true;
        }
        let off = |weight: &str| name != weight && self.is(weight, 0.);
        let metal = self.is("base_metalness", 1.);
        let glass = self.is("transmission_weight", 1.) && self.is("base_metalness", 0.);
        match name {
            "base_diffuse_roughness" => off("base_weight") || glass || metal,
            "base_color" | "base_weight" => off("base_weight") || glass,
            // specular_weight dims the metal too (OpenPBR 1.1).
            "specular_color"
            | "specular_roughness"
            | "specular_roughness_anisotropy"
            | "specular_ior" => {
                self.is("specular_weight", 0.) && self.is("transmission_weight", 0.)
                    || metal && name == "specular_ior"
            }
            n if n.starts_with("transmission_") => off("transmission_weight") || metal,
            n if n.starts_with("subsurface_") => off("subsurface_weight") || metal || glass,
            n if n.starts_with("fuzz_") => off("fuzz_weight"),
            n if n.starts_with("coat_") || n == "geometry_coat_normal" => off("coat_weight"),
            n if n.starts_with("thin_film_") => off("thin_film_weight"),
            "emission_color" => off("emission_luminance"),
            _ => false,
        }
    }
    /// A surface that reflects and lets through nothing (only emission,
    /// or no closure at all).
    fn black(self) -> bool {
        [
            "base_weight",
            "specular_weight",
            "transmission_weight",
            "subsurface_weight",
        ]
        .iter()
        .all(|w| self.is(w, 0.))
    }
}

/// Where [`mix`] puts the nodes it needs.
pub(super) struct Sink<'a> {
    pub elements: &'a mut Vec<Element>,
    /// An unused element name from the one given.
    pub fresh: &'a mut dyn FnMut(&str) -> String,
}
impl Sink<'_> {
    pub fn add(&mut self, base: &str, category: &str, ty: &str, inputs: Vec<Port>) -> Port {
        let name = (self.fresh)(base);
        self.elements.push(Element {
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
    /// The surface's own direction where a side leaves one unset.
    fn geometry(&mut self, name: &str) -> Port {
        let category = if name.ends_with("tangent") {
            "tangent"
        } else {
            "normal"
        };
        let space = Port {
            name: "space".into(),
            ty: "string".into(),
            value: Some("world".into()),
            ..Port::default()
        };
        self.add(name, category, "vector3", vec![space])
    }
    /// `v` as it is when a value, else kept within 0..1.
    pub fn unit(&mut self, base: &str, v: &Port) -> Port {
        match value(v) {
            Some(n) => constant_float(n.first().copied().unwrap_or(0.).clamp(0., 1.)),
            None => self.add(base, "clamp", "float", vec![renamed(v, "in")]),
        }
    }
}

/// A plain number, unnamed.
pub(super) fn constant_float(v: f64) -> Port {
    Port {
        ty: "float".into(),
        value: Some(text(&[v])),
        ..Port::default()
    }
}

/// `fg` over `bg` by `factor` (a float port, 0..1): 0 gives `bg` and 1
/// gives `fg` as they are.
pub(super) fn mix(bg: &[Port], fg: &[Port], factor: &Port, sink: &mut Sink) -> Vec<Port> {
    let constant_factor = value(factor).and_then(|v| v.first().copied());
    match constant_factor {
        Some(f) if f <= 0. => return bg.to_vec(),
        Some(f) if f >= 1. => return fg.to_vec(),
        _ => {}
    }
    let (a, b) = (Side(bg), Side(fg));
    let mut names: Vec<&str> = Vec::new();
    for p in bg.iter().chain(fg) {
        if !names.contains(&p.name.as_str()) {
            names.push(&p.name);
        }
    }
    let mut out = Vec::new();
    for name in names {
        // specular_weight dims OpenPBR's metal too: a black side over
        // metal is told by base_weight alone, not by both.
        let metal_over_black = |black: Side, other: Side| {
            name == "specular_weight" && black.black() && other.is("base_metalness", 1.)
        };
        let idle_a =
            a.idle(name) || metal_over_black(a, b) || (name == "base_metalness" && a.black());
        let idle_b =
            b.idle(name) || metal_over_black(b, a) || (name == "base_metalness" && b.black());
        let (pa, pb) = (a.port(name), b.port(name));
        let whole = match (idle_a, idle_b) {
            (true, false) => Some(pb),
            // It shows on neither side: either will do.
            (false, true) | (true, true) => Some(pa),
            _ if pa == pb => Some(pa),
            _ if input_type(name) == "boolean" => {
                // A switch can't be half on: the stronger side's.
                Some(if constant_factor.is_some_and(|f| f >= 0.5) {
                    pb
                } else {
                    pa
                })
            }
            _ => None,
        };
        if let Some(p) = whole {
            out.extend(p.cloned());
            continue;
        }
        out.push(mixed(name, (pa, pb), factor, constant_factor, sink));
    }
    out
}

/// Input `name` between its two sides' values.
fn mixed(
    name: &str,
    (a, b): (Option<&Port>, Option<&Port>),
    factor: &Port,
    constant_factor: Option<f64>,
    sink: &mut Sink,
) -> Port {
    let ty = input_type(name);
    let mut side = |p: Option<&Port>| match p {
        Some(p) => p.clone(),
        None => match defaults().get(name).filter(|d| d.value.is_some()) {
            Some(d) => d.clone(),
            None => sink.geometry(name),
        },
    };
    let (a, b) = (side(a), side(b));
    if let (Some(x), Some(y), Some(f)) = (value(&a), value(&b), constant_factor) {
        let v: Vec<f64> = (0..width(ty))
            .map(|i| {
                let at = |v: &[f64]| v.get(i).or(v.first()).copied().unwrap_or(0.);
                at(&x) * (1. - f) + at(&y) * f
            })
            .collect();
        return constant(name, &v);
    }
    let over = sink.add(
        &format!("mix_{name}"),
        "mix",
        ty,
        vec![renamed(&a, "bg"), renamed(&b, "fg"), renamed(factor, "mix")],
    );
    let out = if ty == "vector3" {
        // Directions: the mix of two is shorter than either.
        sink.add(
            &format!("unit_{name}"),
            "normalize",
            "vector3",
            vec![renamed(&over, "in")],
        )
    } else {
        over
    };
    renamed(&out, name)
}
