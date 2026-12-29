//! Surface shaders as one set of OpenPBR inputs. Principled and Emission
//! have an exact counterpart; Glass, Diffuse and the other single-lobe
//! shaders are an OpenPBR with the rest turned off; Mix and Add Shader mix
//! or add the inputs of their two sides (`openpbr_mix`).
use super::{Conv, MIDDLE, Src};
use crate::materialx::constants::value;
use crate::materialx::doc::Port;
use crate::materialx::graph_surface::black;
use crate::materialx::openpbr_mix::{self, constant, input_type};
use crate::node_graph::FlatValue;
use crate::openpbr::{DEFAULT_LENGTH_IN_METRES, NANOMETRES_PER_MICROMETRE, STRENGTH_PER_NIT};

/// How deep Mix and Add Shaders may nest.
const MAX_CLOSURES: usize = 64;

/// What kind of surface a shader is, to tell which mixes are exact.
#[derive(Clone, Debug, PartialEq)]
enum Kind {
    /// Gives light or nothing: mixes with anything exactly.
    Light,
    /// Lets the light straight through: likewise.
    Clear,
    /// Reflects; the shader's Cycles name.
    Solid(&'static str),
}

struct Closure {
    inputs: Vec<Port>,
    kind: Kind,
}
impl Closure {
    fn nothing() -> Self {
        Closure {
            inputs: black(),
            kind: Kind::Light,
        }
    }
}

/// Principled sockets that are an OpenPBR input as they are, with Cycles'
/// own default where it isn't OpenPBR's.
const PRINCIPLED: &[(&str, &str, Option<f64>)] = &[
    ("Metallic", "base_metalness", None),
    ("Diffuse Roughness", "base_diffuse_roughness", None),
    ("Specular Tint", "specular_color", None),
    ("Roughness", "specular_roughness", Some(0.5)),
    ("IOR", "specular_ior", None),
    ("Anisotropic", "specular_roughness_anisotropy", None),
    ("Transmission Weight", "transmission_weight", None),
    ("Subsurface Weight", "subsurface_weight", None),
    ("Subsurface Radius", "subsurface_radius_scale", None),
    (
        "Subsurface Anisotropy",
        "subsurface_scatter_anisotropy",
        None,
    ),
    ("Sheen Weight", "fuzz_weight", None),
    ("Sheen Tint", "fuzz_color", None),
    ("Sheen Roughness", "fuzz_roughness", None),
    ("Coat Weight", "coat_weight", None),
    ("Coat Tint", "coat_color", None),
    ("Coat Roughness", "coat_roughness", Some(0.03)),
    ("Coat IOR", "coat_ior", Some(1.5)),
    ("Emission Color", "emission_color", None),
    ("Alpha", "geometry_opacity", None),
];

impl Conv<'_> {
    /// The graph's surface as OpenPBR inputs; one that gives nothing when
    /// no surface shader feeds the output, as Cycles draws it.
    pub(super) fn graph_inputs(&mut self) -> Vec<Port> {
        if self.flat.feeding("Displacement").is_some() {
            self.notes.insert("its displacement".into());
        }
        let Some((node, _)) = self.flat.feeding("Surface") else {
            self.notes.insert("nothing feeds the surface".into());
            return black();
        };
        self.closure(node, 0).inputs
    }

    /// Sets OpenPBR input `name` to `src`.
    fn put(&mut self, out: &mut Vec<Port>, l: &str, name: &str, src: Src) {
        let ty = input_type(name);
        let src = self.cast(l, src, super::static_type(ty));
        out.retain(|p| p.name != name);
        out.push(Self::port(name, ty, &src));
    }

    /// Sets OpenPBR input `name` from `socket` of `node` when it is set.
    fn put_socket(&mut self, out: &mut Vec<Port>, node: usize, socket: &str, name: &str) {
        let ty = super::static_type(input_type(name));
        if let Some(src) = self.input(node, socket, ty) {
            let l = self.label(node);
            self.put(out, &l, name, src);
        }
    }

    /// Sets the normals and tangents that are linked.
    fn directions(&mut self, out: &mut Vec<Port>, node: usize) {
        for (socket, name) in [
            ("Normal", "geometry_normal"),
            ("Coat Normal", "geometry_coat_normal"),
            ("Tangent", "geometry_tangent"),
        ] {
            if self.flat.is_linked(node, socket) {
                self.put_socket(out, node, socket, name);
            }
        }
    }

    fn closure(&mut self, node: usize, depth: usize) -> Closure {
        if depth > MAX_CLOSURES {
            return Closure::nothing();
        }
        let cycles = self.flat.nodes[node].cycles;
        let (inputs, kind) = match cycles {
            "mix_closure" => return self.mix_closure(node, depth),
            "add_closure" => return self.add_closure(node, depth),
            "emission" => (self.emission(node), Kind::Light),
            "transparent_bsdf" => (self.transparent(node), Kind::Clear),
            "principled_bsdf" => (self.principled(node), Kind::Solid(cycles)),
            "glass_bsdf" | "refraction_bsdf" => (
                self.glass(node, cycles == "glass_bsdf"),
                Kind::Solid(cycles),
            ),
            _ => (self.single(node, cycles), Kind::Solid(cycles)),
        };
        Closure { inputs, kind }
    }

    /// The shader on `socket` of a Mix or Add Shader; nothing linked gives
    /// no light.
    fn side(&mut self, node: usize, socket: &str, depth: usize) -> Closure {
        let from = self
            .flat
            .links
            .iter()
            .find(|l| l.to == node && l.to_socket == socket)
            .map(|l| l.from);
        match from {
            Some(n) => self.closure(n, depth + 1),
            None => Closure::nothing(),
        }
    }

    fn mix_inputs(&mut self, a: &[Port], b: &[Port], factor: &Port) -> Vec<Port> {
        let Conv {
            names, elements, ..
        } = self;
        openpbr_mix::mix(
            a,
            b,
            factor,
            &mut openpbr_mix::Sink {
                elements,
                fresh: &mut |base| names.fresh(base),
            },
        )
    }

    fn mix_closure(&mut self, node: usize, depth: usize) -> Closure {
        let l = &self.label(node);
        let fac = self.number(node, "Fac", MIDDLE);
        let fac = self.within(l, fac, 0., 1.);
        // Only the side that shows is converted, so its notes are too.
        if fac.is_all(0.) {
            return self.side(node, "Closure1", depth);
        }
        if fac.is_all(1.) {
            return self.side(node, "Closure2", depth);
        }
        let a = self.side(node, "Closure1", depth);
        let b = self.side(node, "Closure2", depth);
        if let (Kind::Solid(x), Kind::Solid(y)) = (&a.kind, &b.kind)
            && x != y
        {
            self.note(
                node,
                "a mix of two kinds of surface is one surface with mixed inputs (approximate)",
            );
        }
        let kind = match (&a.kind, &b.kind) {
            (Kind::Solid(_), _) => a.kind.clone(),
            (_, Kind::Solid(_)) => b.kind.clone(),
            // Light behind a cut-out: no longer only one of them.
            (x, y) if x != y => Kind::Solid("mix_closure"),
            _ => a.kind.clone(),
        };
        let factor = Self::port("", "float", &fac);
        Closure {
            inputs: self.mix_inputs(&a.inputs, &b.inputs, &factor),
            kind,
        }
    }

    fn add_closure(&mut self, node: usize, depth: usize) -> Closure {
        let a = self.side(node, "Closure1", depth);
        let b = self.side(node, "Closure2", depth);
        // Light adds to anything exactly.
        let (body, light) = match (&a.kind, &b.kind) {
            (_, Kind::Light) => (a, b),
            (Kind::Light, _) => (b, a),
            _ => {
                self.note(
                    node,
                    "two surfaces added are drawn as an even mix of them (approximate)",
                );
                let inputs =
                    self.mix_inputs(&a.inputs, &b.inputs, &openpbr_mix::constant_float(MIDDLE));
                return Closure {
                    inputs,
                    kind: Kind::Solid("add_closure"),
                };
            }
        };
        let l = &self.label(node);
        let mut out = body.inputs.clone();
        // Emission given through a see-through surface isn't dimmed by it
        // in Cycles; OpenPBR's opacity dims it.
        if body.kind == Kind::Clear {
            self.note(node, "light added to a transparent shader is dimmed by it");
        }
        let (one, two) = (self.glow(l, &body.inputs), self.glow(l, &light.inputs));
        let glow = self.plus(l, one, two);
        self.put(&mut out, l, "emission_color", glow);
        self.put(&mut out, l, "emission_luminance", Src::float(1.));
        Closure {
            inputs: out,
            kind: body.kind,
        }
    }

    /// The light a surface gives: its emission colour times luminance.
    fn glow(&mut self, l: &str, inputs: &[Port]) -> Src {
        let get = |name: &str, unset: f64| {
            let ty = super::static_type(input_type(name));
            match inputs.iter().find(|p| p.name == name) {
                Some(Port {
                    nodename: Some(n), ..
                }) => Src::Node {
                    name: n.clone(),
                    ty,
                },
                Some(p) => value(p).map_or(Src::all(unset, ty), |v| Src::Value { v, ty }),
                None => Src::all(unset, ty),
            }
        };
        let colour = get("emission_color", 1.);
        self.times(l, colour, get("emission_luminance", 0.))
    }

    fn emission(&mut self, node: usize) -> Vec<Port> {
        let l = &self.label(node);
        let mut out = black();
        self.put_socket(&mut out, node, "Color", "emission_color");
        let strength = self.number(node, "Strength", 1.);
        let strength = self.scale(l, strength, 1. / STRENGTH_PER_NIT);
        self.put(&mut out, l, "emission_luminance", strength);
        out
    }

    fn principled(&mut self, node: usize) -> Vec<Port> {
        let l = &self.label(node);
        let mut out = Vec::new();
        let on = |c: &mut Self, socket: &str| {
            c.input(node, socket, "float")
                .is_some_and(|s| !s.is_all(0.))
        };
        if let Some(base) = self.input(node, "Base Color", "color3") {
            self.put(&mut out, l, "base_color", base.clone());
            // Cycles' transmission and subsurface take the base colour.
            if on(self, "Transmission Weight") {
                self.put(&mut out, l, "transmission_color", base.clone());
            }
            if on(self, "Subsurface Weight") {
                self.put(&mut out, l, "subsurface_color", base);
            }
        }
        for (socket, name, factor) in [
            ("Specular IOR Level", "specular_weight", 2.),
            (
                "Emission Strength",
                "emission_luminance",
                1. / STRENGTH_PER_NIT,
            ),
            (
                "Subsurface Scale",
                "subsurface_radius",
                1. / DEFAULT_LENGTH_IN_METRES,
            ),
        ] {
            if let Some(v) = self.input(node, socket, "float") {
                let v = self.scale(l, v, factor);
                self.put(&mut out, l, name, v);
            }
        }
        for (socket, name, default) in PRINCIPLED {
            self.put_socket(&mut out, node, socket, name);
            if let Some(d) = default
                && !out.iter().any(|p| p.name == *name)
            {
                out.push(constant(name, &[*d]));
            }
        }
        self.directions(&mut out, node);
        if on(self, "Thin Film Thickness") {
            let t = self.number(node, "Thin Film Thickness", 0.);
            let t = self.scale(l, t, 1. / NANOMETRES_PER_MICROMETRE);
            self.put(&mut out, l, "thin_film_thickness", t);
            self.put(&mut out, l, "thin_film_weight", Src::float(1.));
            let ior = self.number(node, "Thin Film IOR", 1.33);
            self.put(&mut out, l, "thin_film_ior", ior);
        }
        out
    }

    /// Glass, and Refraction (glass that doesn't reflect).
    fn glass(&mut self, node: usize, reflects: bool) -> Vec<Port> {
        let l = &self.label(node);
        let colour = self.colour(node, "Color", 0.8);
        let mut out = vec![constant("transmission_weight", &[1.])];
        self.put(&mut out, l, "transmission_color", colour.clone());
        if reflects {
            // Cycles' Glass tints what it reflects too.
            self.put(&mut out, l, "specular_color", colour);
        } else {
            self.note(node, "refraction alone is glass with a black reflection");
            out.push(constant("specular_color", &[0.; 3]));
        }
        let roughness = self.number(node, "Roughness", 0.);
        self.put(&mut out, l, "specular_roughness", roughness);
        let ior = self.number(node, "IOR", 1.5);
        self.put(&mut out, l, "specular_ior", ior);
        self.directions(&mut out, node);
        out
    }

    /// Transparent: a grey is how much is cut out; a colour tints what
    /// passes, which only a transmission can.
    fn transparent(&mut self, node: usize) -> Vec<Port> {
        let l = &self.label(node);
        let colour = self.colour(node, "Color", 1.);
        let mut out = black();
        if let Src::Value { v, .. } = &colour
            && v.iter().all(|c| *c == v[0])
        {
            out.push(constant("geometry_opacity", &[1. - v[0].clamp(0., 1.)]));
            return out;
        }
        self.note(
            node,
            "coloured transparency is a clear glass that doesn't bend light (approximate)",
        );
        out.push(constant("transmission_weight", &[1.]));
        self.put(&mut out, l, "transmission_color", colour);
        out.push(constant("specular_roughness", &[0.]));
        out.push(constant("specular_ior", &[1.]));
        out
    }

    /// The shaders that are one lobe of OpenPBR.
    fn single(&mut self, node: usize, cycles: &str) -> Vec<Port> {
        let l = &self.label(node);
        let mut out = Vec::new();
        let no_reflection = constant("specular_weight", &[0.]);
        match cycles {
            "diffuse_bsdf" => {
                out.push(no_reflection);
                let c = self.colour(node, "Color", 0.8);
                self.put(&mut out, l, "base_color", c);
                self.put_socket(&mut out, node, "Roughness", "base_diffuse_roughness");
            }
            "glossy_bsdf" | "metallic_bsdf" => {
                out.push(constant("base_metalness", &[1.]));
                let glossy = cycles == "glossy_bsdf";
                let c = self.colour(node, if glossy { "Color" } else { "Base Color" }, 0.8);
                self.put(&mut out, l, "base_color", c);
                self.note(
                    node,
                    if glossy {
                        "a metal, which reflects more at grazing angles (approximate)"
                    } else {
                        "read by its base colour and edge tint (approximate)"
                    },
                );
                if !glossy {
                    self.put_socket(&mut out, node, "Edge Tint", "specular_color");
                }
                let r = self.number(node, "Roughness", 0.5);
                self.put(&mut out, l, "specular_roughness", r);
                self.put_socket(
                    &mut out,
                    node,
                    "Anisotropy",
                    "specular_roughness_anisotropy",
                );
            }
            "translucent_bsdf" => {
                self.note(
                    node,
                    "translucency is a thin wall that scatters light through (approximate)",
                );
                out.push(no_reflection);
                out.push(constant("geometry_thin_walled", &[1.]));
                out.push(constant("subsurface_weight", &[1.]));
                // In a thin wall this sends all the light to the far side.
                out.push(constant("subsurface_scatter_anisotropy", &[1.]));
                let c = self.colour(node, "Color", 0.8);
                self.put(&mut out, l, "subsurface_color", c);
            }
            "subsurface_scattering" => self.scattering(node, &mut out),
            "sheen_bsdf" => {
                self.note(node, "sheen is OpenPBR's fuzz over black (approximate)");
                out = black();
                out.push(constant("fuzz_weight", &[1.]));
                let c = self.colour(node, "Color", 0.8);
                self.put(&mut out, l, "fuzz_color", c);
                let r = self.number(node, "Roughness", 0.5);
                self.put(&mut out, l, "fuzz_roughness", r);
            }
            _ => {
                self.notes.insert(format!(
                    "{l} ({cycles}) has no OpenPBR form; drawn as a plain surface of its colour"
                ));
                self.put_socket(&mut out, node, "Color", "base_color");
            }
        }
        self.directions(&mut out, node);
        out
    }

    fn scattering(&mut self, node: usize, out: &mut Vec<Port>) {
        let l = &self.label(node);
        out.push(constant("specular_weight", &[0.]));
        out.push(constant("subsurface_weight", &[1.]));
        let c = self.colour(node, "Color", 0.8);
        self.put(out, l, "subsurface_color", c);
        let scale = self.number(node, "Scale", 0.005);
        let scale = self.scale(l, scale, 1. / DEFAULT_LENGTH_IN_METRES);
        self.put(out, l, "subsurface_radius", scale);
        self.put_socket(out, node, "Radius", "subsurface_radius_scale");
        for socket in ["Subsurface Anisotropy", "Anisotropy"] {
            if matches!(self.setting(node, socket), Some(FlatValue::Float(_)))
                || self.flat.is_linked(node, socket)
            {
                self.put_socket(out, node, socket, "subsurface_scatter_anisotropy");
            }
        }
    }
}
