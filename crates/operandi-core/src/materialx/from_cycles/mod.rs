//! Blender (Cycles) node graphs as standard MaterialX nodes, onto an
//! open_pbr_surface, so other programs see the graph rather than a Preview
//! Surface average.
//!
//! Built from the public node definitions on both sides: Cycles' own node
//! sockets (the flattened graph Operandi renders) with the sums Operandi
//! draws them with (`shader_func`, `cycles_noise`), and MaterialX 1.39's
//! standard library. The Principled BSDF is the inverse of the OpenPBR
//! mapping `materialx::cycles` uses, so a graph that maps reads back as
//! the same Cycles nodes.
//!
//! No graph is refused: a node with no standard form gives a plausible
//! constant (or passes its colour through), a surface shader with no
//! OpenPBR form the nearest one, and the notes name both.
//!
//! - `sums`: arithmetic in nodes, folded on constants
//! - `math`: Math, Vector Math, Map Range, Clamp, Mapping
//! - `colour`: blends, colour modes, the Color Ramp
//! - `textures`: Noise, Voronoi, Wave, Checker, Brick...; `picture`: images
//! - `geometry`: coordinates, facing, bump and normal maps
//! - `surface`: the surface shaders
use super::constants::{text, width};
use super::doc::{Document, Element, Port, numbers};
use super::expand::Names;
use super::graph_surface::GraphSurface;
use super::tree_graph_layer::Generated;
use crate::node_graph::{FlatGraph, FlatValue};
use std::collections::{BTreeMap, BTreeSet};

mod colour;
mod geometry;
mod math;
mod picture;
mod sums;
mod surface;
mod textures;

/// What an input reads when the node feeding it has no standard form: the
/// middle of the 0..1 most outputs span.
const MIDDLE: f64 = 0.5;
/// Rec. 709 luminance, as Cycles reads a colour as a number.
const LUMA: [f64; 3] = [0.2126, 0.7152, 0.0722];

/// A MaterialX name: letters, digits and underscores, not starting with
/// a digit.
pub fn safe(name: &str) -> String {
    let mut s: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    if s.is_empty() || s.starts_with(|c: char| c.is_ascii_digit()) {
        s.insert(0, 'n');
    }
    s
}

/// What a graph is converted for.
#[derive(Clone, Copy, Debug, Default)]
pub struct Options<'a> {
    /// Starts every element name, so the graph can join a document.
    pub prefix: &'a str,
    /// What drives the graph's exposed inputs (`FlatValue::Driven`
    /// indexes them): values, or wires to the document's own nodes.
    pub drivers: &'a [Port],
    /// The mesh the Generated coordinates fit, when it is known.
    pub generated: Generated,
}

/// A value in the graph: a node's output, or a constant.
#[derive(Clone, Debug, PartialEq)]
enum Src {
    Node { name: String, ty: &'static str },
    Value { v: Vec<f64>, ty: &'static str },
}
impl Src {
    fn ty(&self) -> &'static str {
        match self {
            Src::Node { ty, .. } | Src::Value { ty, .. } => ty,
        }
    }
    fn float(v: f64) -> Self {
        Self::all(v, "float")
    }
    /// `v` in every component of a `ty`.
    fn all(v: f64, ty: &'static str) -> Self {
        Src::Value {
            v: vec![v; width(ty)],
            ty,
        }
    }
    fn vector(v: [f64; 3]) -> Self {
        Src::Value {
            v: v.to_vec(),
            ty: "vector3",
        }
    }
    /// Whether every component is the constant `x`.
    fn is_all(&self, x: f64) -> bool {
        matches!(self, Src::Value { v, .. } if v.iter().all(|c| *c == x))
    }
    /// A constant's (first) number.
    fn number(&self) -> Option<f64> {
        match self {
            Src::Value { v, .. } => v.first().copied(),
            Src::Node { .. } => None,
        }
    }
}

/// `ty` as one of the types converted values have.
fn static_type(ty: &str) -> &'static str {
    ["vector2", "vector3", "vector4", "color3", "color4"]
        .into_iter()
        .find(|t| *t == ty)
        .unwrap_or("float")
}

struct Conv<'a> {
    flat: &'a FlatGraph,
    options: Options<'a>,
    elements: Vec<Element>,
    names: Names,
    memo: BTreeMap<(usize, String), Option<Src>>,
    /// Components already read off a node (`sums::part`).
    parts: BTreeMap<String, Src>,
    notes: BTreeSet<String>,
}

/// `flat` as a MaterialX document with one material, `name`, and notes on
/// what doesn't map.
pub fn document(flat: &FlatGraph, name: &str) -> (Document, Vec<String>) {
    document_with(flat, name, Options::default())
}

/// [`document`] for `options`.
pub fn document_with(
    flat: &FlatGraph,
    name: &str,
    options: Options<'_>,
) -> (Document, Vec<String>) {
    let mut c = Conv::new(flat, options);
    let material = safe(name);
    c.names.take(&material);
    let inputs = c.graph_inputs();
    let base = flat
        .feeding("Surface")
        .map_or("surface", |(n, _)| flat.nodes[n].name.as_str());
    let shader = c.names.fresh(base);
    c.elements.push(Element {
        category: "open_pbr_surface".into(),
        name: shader.clone(),
        ty: "surfaceshader".into(),
        inputs,
        ..Element::default()
    });
    c.elements.push(Element {
        category: "surfacematerial".into(),
        name: material,
        ty: "material".into(),
        inputs: vec![Port {
            name: "surfaceshader".into(),
            ty: "surfaceshader".into(),
            nodename: Some(shader),
            ..Port::default()
        }],
        ..Element::default()
    });
    (
        Document {
            version: "1.39".into(),
            colorspace: Some("lin_rec709".into()),
            elements: c.elements,
        },
        c.notes.into_iter().collect(),
    )
}

/// `flat`'s surface as nodes and OpenPBR inputs, to join another document.
pub fn surface(flat: &FlatGraph, options: Options<'_>) -> GraphSurface {
    let mut c = Conv::new(flat, options);
    let inputs = c.graph_inputs();
    GraphSurface {
        elements: c.elements,
        inputs,
        notes: c.notes.into_iter().collect(),
    }
}

/// Output `at` of `flat` as nodes that give a colour, the name of the last
/// one, and notes on what doesn't map. Mid grey when it doesn't at all.
pub fn output(
    flat: &FlatGraph,
    (node, socket): (usize, &str),
    options: Options<'_>,
) -> (Vec<Element>, String, Vec<String>) {
    let mut c = Conv::new(flat, options);
    let base = c.label(node);
    let src = c.output(node, socket).unwrap_or(Src::float(MIDDLE));
    let name = match c.cast(&base, src, "color3") {
        Src::Node { name, .. } => name,
        value => {
            let port = Conv::port("value", "color3", &value);
            match c.push(&base, "constant", "color3", vec![port]) {
                Src::Node { name, .. } => name,
                Src::Value { .. } => unreachable!("push adds a node"),
            }
        }
    };
    (c.elements, name, c.notes.into_iter().collect())
}

impl<'a> Conv<'a> {
    fn new(flat: &'a FlatGraph, options: Options<'a>) -> Self {
        Conv {
            flat,
            options,
            elements: Vec::new(),
            names: Names::new(options.prefix),
            memo: BTreeMap::new(),
            parts: BTreeMap::new(),
            notes: BTreeSet::new(),
        }
    }
}

impl Conv<'_> {
    fn label(&self, node: usize) -> String {
        self.flat.nodes[node].name.clone()
    }

    /// Notes `what` about `node`.
    fn note(&mut self, node: usize, what: &str) {
        let line = format!("{}: {what}", self.label(node));
        self.notes.insert(line);
    }

    /// Adds node `category` of type `ty` named after `base` with `inputs`
    /// (each converted to the type given), its output as a source.
    fn add(
        &mut self,
        base: &str,
        category: &str,
        ty: &'static str,
        inputs: Vec<(&str, &'static str, Option<Src>)>,
    ) -> Src {
        let mut ports = Vec::new();
        for (input, want, src) in inputs {
            let Some(src) = src else { continue };
            let src = self.cast(base, src, want);
            ports.push(Self::port(input, want, &src));
        }
        self.push(base, category, ty, ports)
    }

    /// Adds node `category` with `inputs` as they are.
    fn push(&mut self, base: &str, category: &str, ty: &'static str, inputs: Vec<Port>) -> Src {
        let name = self.names.fresh(base);
        self.elements.push(Element {
            category: category.into(),
            name: name.clone(),
            ty: ty.into(),
            inputs,
            ..Element::default()
        });
        Src::Node { name, ty }
    }

    fn port(name: &str, ty: &str, src: &Src) -> Port {
        let mut p = Port {
            name: name.into(),
            ty: ty.into(),
            ..Port::default()
        };
        match src {
            Src::Node { name, .. } => p.nodename = Some(name.clone()),
            Src::Value { v, .. } => p.value = Some(text(v)),
        }
        p
    }

    /// `src` as type `to`, the way Cycles converts sockets: a number fills
    /// every channel, a colour becomes its luminance, a vector the average
    /// of its parts.
    fn cast(&mut self, base: &str, src: Src, to: &'static str) -> Src {
        let from = src.ty();
        if from == to {
            return src;
        }
        if let Src::Value { v, .. } = &src {
            let n = width(to);
            let out = match (width(from), n) {
                (1, _) => vec![v[0]; n],
                (_, 1) if from.starts_with("color") => {
                    vec![v.iter().zip(LUMA).map(|(c, l)| c * l).sum()]
                }
                (_, 1) => vec![v.iter().take(3).sum::<f64>() / 3.],
                _ => (0..n).map(|i| v.get(i).copied().unwrap_or(0.)).collect(),
            };
            return Src::Value { v: out, ty: to };
        }
        match (from, to) {
            ("color3", "float") => {
                let coeffs = Src::Value {
                    v: LUMA.to_vec(),
                    ty: "color3",
                };
                let l = self.add(
                    &format!("{base}_luma"),
                    "luminance",
                    "color3",
                    vec![
                        ("in", "color3", Some(src)),
                        ("lumacoeffs", "color3", Some(coeffs)),
                    ],
                );
                self.extract(base, l, 0)
            }
            ("vector3", "float") => self.add(
                &format!("{base}_avg"),
                "dotproduct",
                "float",
                vec![
                    ("in1", "vector3", Some(src)),
                    ("in2", "vector3", Some(Src::all(1. / 3., "vector3"))),
                ],
            ),
            ("color4", "float") => self.extract(base, src, 3),
            _ => {
                // convert covers float to anything and the colour/vector
                // pairs.
                let mid = if from == "color4" && to != "color3" {
                    self.cast(base, src, "color3")
                } else {
                    src
                };
                let from = mid.ty();
                self.add(
                    &format!("{base}_to_{to}"),
                    "convert",
                    to,
                    vec![("in", from, Some(mid))],
                )
            }
        }
    }

    fn extract(&mut self, base: &str, src: Src, index: i64) -> Src {
        let ty = src.ty();
        let inputs = vec![
            Self::port("in", ty, &src),
            Self::typed("index", "integer", index.to_string()),
        ];
        self.push(&format!("{base}_{index}"), "extract", "float", inputs)
    }

    /// A port holding `value` as it is written.
    fn typed(name: &str, ty: &str, value: String) -> Port {
        Port {
            name: name.into(),
            ty: ty.into(),
            value: Some(value),
            ..Port::default()
        }
    }

    /// A node's constant setting.
    fn setting(&self, node: usize, socket: &str) -> Option<&FlatValue> {
        self.flat.value(node, socket)
    }
    fn word(&self, node: usize, socket: &str) -> String {
        match self.setting(node, socket) {
            Some(FlatValue::Text(t)) => t.to_ascii_lowercase(),
            _ => String::new(),
        }
    }
    fn flag_or(&self, node: usize, socket: &str, default: bool) -> bool {
        match self.setting(node, socket) {
            Some(FlatValue::Bool(b)) => *b,
            Some(FlatValue::Int(i)) => *i != 0,
            Some(FlatValue::Float(f)) => *f != 0.,
            _ => default,
        }
    }
    fn flag(&self, node: usize, socket: &str) -> bool {
        self.flag_or(node, socket, false)
    }
    fn count(&self, node: usize, socket: &str, default: i64) -> i64 {
        match self.setting(node, socket) {
            Some(FlatValue::Int(i)) => *i,
            Some(FlatValue::Float(f)) => *f as i64,
            _ => default,
        }
    }

    /// What feeds input `socket` of `node` as type `ty`: its link, else its
    /// value, else `None` (unset).
    fn input(&mut self, node: usize, socket: &str, ty: &'static str) -> Option<Src> {
        let link = self
            .flat
            .links
            .iter()
            .find(|l| l.to == node && l.to_socket == socket)
            .map(|l| (l.from, l.from_socket.clone()));
        if let Some((from, out)) = link {
            if let Some(src) = self.output(from, &out) {
                let base = format!("{}_{socket}", self.label(node));
                return Some(self.cast(&base, src, ty));
            }
            self.notes.insert(format!(
                "{}'s {socket} (its node has no MaterialX counterpart)",
                self.label(node)
            ));
            // Directions and coordinates have a default of their own.
            let placed = matches!(socket, "Normal" | "Coat Normal" | "Tangent" | "Vector");
            return (!placed).then(|| Src::all(MIDDLE, ty));
        }
        let v = match self.setting(node, socket)? {
            FlatValue::Float(x) => Src::float(*x),
            FlatValue::Vec3(v) => Src::Value {
                v: v.to_vec(),
                ty: if ty == "color3" { "color3" } else { "vector3" },
            },
            FlatValue::Int(i) => Src::float(*i as f64),
            FlatValue::Bool(b) => Src::float(f64::from(u8::from(*b))),
            FlatValue::Driven(i) => self.driver(*i)?,
            FlatValue::Text(_) | FlatValue::Ramp(_) => return None,
        };
        let base = format!("{}_{socket}", self.label(node));
        Some(self.cast(&base, v, ty))
    }

    /// Driver `i` as a source.
    fn driver(&self, i: usize) -> Option<Src> {
        let p = self.options.drivers.get(i)?;
        let ty = static_type(&p.ty);
        match &p.nodename {
            Some(name) => Some(Src::Node {
                name: name.clone(),
                ty,
            }),
            None => Some(Src::Value {
                v: numbers(p.value.as_deref()?)?,
                ty,
            }),
        }
    }

    /// A number input that is `default` when unset.
    fn number(&mut self, node: usize, socket: &str, default: f64) -> Src {
        self.input(node, socket, "float")
            .unwrap_or(Src::float(default))
    }
    /// A colour input, every channel `default` when unset.
    fn colour(&mut self, node: usize, socket: &str, default: f64) -> Src {
        self.input(node, socket, "color3")
            .unwrap_or(Src::all(default, "color3"))
    }
    /// A vector input, every part `default` when unset.
    fn vector(&mut self, node: usize, socket: &str, default: f64) -> Src {
        self.input(node, socket, "vector3")
            .unwrap_or(Src::all(default, "vector3"))
    }

    /// Output `socket` of `node`, written once; `None` when the node has
    /// no MaterialX counterpart.
    fn output(&mut self, node: usize, socket: &str) -> Option<Src> {
        let key = (node, socket.to_string());
        if let Some(s) = self.memo.get(&key) {
            return s.clone();
        }
        // Guards cycles (none after a flatten) and repeats.
        self.memo.insert(key.clone(), None);
        let mut s = self.build(node, socket);
        if s.is_none() {
            let n = &self.flat.nodes[node];
            self.notes
                .insert(format!("{} ({}) has no MaterialX node", n.name, n.cycles));
            // A colour or vector it would have changed passes through.
            for (through, ty) in [("Color", "color3"), ("Vector", "vector3")] {
                if s.is_none() && self.flat.is_linked(node, through) {
                    s = self.input(node, through, ty);
                }
            }
        }
        self.memo.insert(key, s.clone());
        s
    }

    fn build(&mut self, n: usize, socket: &str) -> Option<Src> {
        let l = self.label(n);
        Some(match self.flat.nodes[n].cycles {
            "value" => self.number(n, "Value", 0.),
            "color" => self.colour(n, "Value", 0.),
            "math" => self.math(n)?,
            "vector_math" => self.vector_math(n, socket)?,
            "map_range" => self.map_range(n)?,
            "clamp" => self.clamp_node(n),
            "mapping" => self.mapping(n)?,
            "mix" => self.mix(n, true)?,
            "mix_color" => self.mix(n, false)?,
            "mix_float" => self.mix_values(n, "float", "float"),
            "mix_vector" => self.mix_values(n, "vector3", "float"),
            "mix_vector_non_uniform" => self.mix_values(n, "vector3", "vector3"),
            "invert" => {
                let fac = self.number(n, "Fac", 1.);
                let c = self.colour(n, "Color", 0.);
                let inverse = self.one_minus(&format!("{l}_invert"), c.clone());
                self.lerp(&l, c, inverse, fac)
            }
            "hsv" => self.hue_sat_val(n),
            "gamma" => self.gamma(n),
            "brightness_contrast" => self.brightness(n),
            "rgb_to_bw" => {
                let c = self.colour(n, "Color", 0.);
                self.cast(&l, c, "float")
            }
            "rgb_ramp" => self.ramp(n, socket)?,
            "separate_color" => self.separate_colour(n, socket)?,
            "combine_color" => self.combine_colour(n),
            "separate_xyz" => {
                let v = self.vector(n, "Vector", 0.);
                let k = ["X", "Y", "Z"].iter().position(|s| *s == socket)?;
                self.part(&l, &v, k)
            }
            "combine_xyz" => {
                let parts = ["X", "Y", "Z"].map(|s| self.number(n, s, 0.));
                self.join(&l, parts, "vector3")
            }
            "image_texture" => self.image(n, socket)?,
            "noise_texture" => self.noise(n, socket)?,
            "white_noise_texture" => self.white_noise(n, socket),
            "voronoi_texture" => self.voronoi(n, socket)?,
            "wave_texture" => self.wave(n),
            "gradient_texture" => self.gradient(n)?,
            "checker_texture" => self.checker(n, socket),
            "brick_texture" => self.brick(n, socket),
            "texture_coordinate" => self.coordinate(n, socket)?,
            "geometry" => self.geometry(n, socket)?,
            "fresnel" => self.fresnel_node(n),
            "layer_weight" => self.layer_weight(n, socket),
            "bump" => self.bump(n),
            "normal_map" => self.normal_map(n)?,
            _ => return None,
        })
    }

    /// Mix in number and vector modes, by a factor of type `t`.
    fn mix_values(&mut self, n: usize, ty: &'static str, t: &'static str) -> Src {
        let l = &self.label(n);
        let fac = self.input(n, "Factor", t).unwrap_or(Src::all(MIDDLE, t));
        let fac = if self.flag_or(n, "Use Clamp", true) {
            self.within(l, fac, 0., 1.)
        } else {
            fac
        };
        let a = self.input(n, "A", ty).unwrap_or(Src::all(0., ty));
        let b = self.input(n, "B", ty).unwrap_or(Src::all(0., ty));
        self.lerp(l, a, b, fac)
    }
}

#[cfg(test)]
mod tests;
