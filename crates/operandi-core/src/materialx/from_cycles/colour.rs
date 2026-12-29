//! Colour nodes: Mix Color's blends, Hue/Saturation/Value, Separate and
//! Combine Color, Gamma, Brightness/Contrast and the Color Ramp, with the
//! sums of `shader_eval::Mix` and `shader_func`.
use super::{Conv, Src};
use crate::materialx::constants;
use crate::materialx::doc::{self, Element};
use crate::materialx::tree_library;
use crate::node_graph::FlatValue;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// The blends the shader tree has too, by Cycles' name and the tree's: the
/// tree's own standard nodes for them (`tree_library`) are used.
const TREE_BLENDS: &[(&str, &str)] = &[
    ("burn", "burn"),
    ("divide", "divide"),
    ("dodge", "dodge"),
    ("overlay", "overlay"),
    ("screen", "screen"),
    ("soft_light", "soft_light"),
];
/// How far a ramp's straight pieces may be from its table (a step of an
/// 8-bit picture is about twice this).
const RAMP_TOLERANCE: f64 = 1. / 512.;
/// Most pieces a ramp is drawn with; past it the tolerance doubles.
const MAX_RAMP_PIECES: usize = 64;

/// The standard-node graph of tree blend `mode`.
fn tree_blend(mode: &str) -> Option<&'static Element> {
    static GRAPHS: OnceLock<BTreeMap<String, Element>> = OnceLock::new();
    GRAPHS
        .get_or_init(|| {
            TREE_BLENDS
                .iter()
                .filter_map(|(_, m)| {
                    let definition = tree_library::definition(&format!("operandi_mix_{m}"))?;
                    let d = doc::parse(&format!(
                        "<materialx version=\"1.39\">{definition}</materialx>"
                    ))
                    .ok()?;
                    let graph = d.all("nodegraph").next()?.clone();
                    Some(((*m).to_string(), graph))
                })
                .collect()
        })
        .get(mode)
}

impl Conv<'_> {
    /// Mix Color (MixRGB `mix`, or Mix in colour mode).
    pub(super) fn mix(&mut self, node: usize, old: bool) -> Option<Src> {
        let l = &self.label(node);
        let (fs, s1, s2) = if old {
            ("Fac", "Color1", "Color2")
        } else {
            ("Factor", "A", "B")
        };
        let mode = self.word(node, "Type");
        let fac = self.number(node, fs, 0.5);
        // MixRGB always keeps its factor in 0..1; its "clamp" is the
        // result's.
        let fac = if old || self.flag_or(node, "Use Clamp", true) {
            self.within(l, fac, 0., 1.)
        } else {
            fac
        };
        let a = self.colour(node, s1, 0.);
        let b = self.colour(node, s2, 0.);
        let out = self.blend(l, &mode, fac, a, b)?;
        let clamp = if old { "Use Clamp" } else { "Use Clamp Result" };
        Some(if self.flag(node, clamp) {
            self.within(l, out, 0., 1.)
        } else {
            out
        })
    }

    fn blend(&mut self, l: &str, mode: &str, t: Src, a: Src, b: Src) -> Option<Src> {
        let step = &format!("{l}_{mode}");
        let blended = match mode {
            "" | "mix" => b,
            "add" => self.plus(step, a.clone(), b),
            "multiply" => self.times(step, a.clone(), b),
            "subtract" => self.minus(step, a.clone(), b),
            "darken" => self.bin(step, "min", a.clone(), b),
            "lighten" => self.bin(step, "max", a.clone(), b),
            "difference" => {
                let d = self.minus(step, a.clone(), b);
                self.un(step, "absval", d)
            }
            "divide" if matches!(&b, Src::Value { v, .. } if v.iter().all(|x| *x != 0.)) => {
                self.bin(step, "divide", a.clone(), b)
            }
            "exclusion" => {
                let both = self.plus(step, a.clone(), b.clone());
                let twice = self.times(step, a.clone(), b);
                let twice = self.scale(step, twice, 2.);
                let e = self.minus(step, both, twice);
                let out = self.lerp(l, a, e, t);
                return Some(self.at_least(l, out, 0.));
            }
            "linear_light" => {
                let b = self.scale(step, b, 2.);
                let b = self.shift(step, b, -1.);
                let b = self.times(step, b, t);
                return Some(self.plus(l, a, b));
            }
            "hue" | "saturation" | "value" | "color" => {
                return Some(self.hsv_blend(l, mode, t, a, b));
            }
            _ => {
                let graph = TREE_BLENDS
                    .iter()
                    .find(|(m, _)| *m == mode)
                    .and_then(|(_, m)| tree_blend(m))?;
                let t = self.cast(l, t, "color3");
                return self.inline(step, graph, &[("bg", a), ("fg", b), ("mix", t)]);
            }
        };
        Some(self.lerp(l, a, blended, t))
    }

    /// Mix Color's Hue, Saturation, Value and Color modes.
    fn hsv_blend(&mut self, l: &str, mode: &str, t: Src, a: Src, b: Src) -> Src {
        let [h, s, v] = self.hsv_parts(l, a.clone());
        let [h2, s2, v2] = self.hsv_parts(l, b);
        let zero = Src::float(0.);
        match mode {
            "value" => {
                let v = self.lerp(l, v, v2, t);
                self.hsv_colour(l, [h, s, v])
            }
            "saturation" => {
                let mixed = self.lerp(l, s.clone(), s2, t);
                let c = self.hsv_colour(l, [h, mixed, v]);
                self.pick(l, ("ifgreater", s, zero), c, a)
            }
            _ => {
                let s = if mode == "color" { s2.clone() } else { s };
                let c = self.hsv_colour(l, [h2, s, v]);
                let c = self.lerp(l, a.clone(), c, t);
                // A grey has no hue to give.
                self.pick(l, ("ifgreater", s2, zero), c, a)
            }
        }
    }

    fn hsv_parts(&mut self, l: &str, c: Src) -> [Src; 3] {
        let hsv = self.colour_node(l, "rgbtohsv", c);
        [0, 1, 2].map(|k| self.part(l, &hsv, k))
    }
    fn hsv_colour(&mut self, l: &str, hsv: [Src; 3]) -> Src {
        let c = self.join(l, hsv, "color3");
        self.colour_node(l, "hsvtorgb", c)
    }
    fn colour_node(&mut self, l: &str, category: &str, c: Src) -> Src {
        self.add(l, category, "color3", vec![("in", "color3", Some(c))])
    }

    /// The Hue/Saturation/Value node.
    pub(super) fn hue_sat_val(&mut self, node: usize) -> Src {
        let l = &self.label(node);
        let hue = self.number(node, "Hue", 0.5);
        let sat = self.number(node, "Saturation", 1.);
        let val = self.number(node, "Value", 1.);
        let fac = self.number(node, "Fac", 1.);
        let c = self.colour(node, "Color", 0.);
        let [h, s, v] = self.hsv_parts(l, c.clone());
        let turn = self.shift(l, hue, 0.5);
        let h = self.plus(l, h, turn);
        let h = self.fraction(l, h);
        let s = self.times(l, s, sat);
        let s = self.within(l, s, 0., 1.);
        let v = self.times(l, v, val);
        let out = self.hsv_colour(l, [h, s, v]);
        let out = self.lerp(l, c, out, fac);
        self.at_least(l, out, 0.)
    }

    pub(super) fn separate_colour(&mut self, node: usize, socket: &str) -> Option<Src> {
        let l = &self.label(node);
        let k = ["Red", "Green", "Blue"].iter().position(|s| *s == socket)?;
        let c = self.colour(node, "Color", 0.);
        match self.word(node, "Type").as_str() {
            "hsv" => {
                let hsv = self.hsv_parts(l, c);
                hsv.into_iter().nth(k)
            }
            "hsl" => Some(self.hsl_part(l, c, k)),
            _ => Some(self.part(l, &c, k)),
        }
    }

    /// Cycles' `rgb_to_hsl` from the colour's hue, saturation and value.
    fn hsl_part(&mut self, l: &str, c: Src, k: usize) -> Src {
        let [h, s, max] = self.hsv_parts(l, c);
        if k == 0 {
            return h;
        }
        let spread = self.times(l, max.clone(), s);
        let min = self.minus(l, max.clone(), spread.clone());
        let sum = self.plus(l, max, min);
        let half = self.scale(l, sum.clone(), 0.5);
        let light = self.bin(l, "min", half, Src::float(1.));
        if k == 2 {
            return light;
        }
        let rest = self.minus(l, Src::float(2.), sum.clone());
        let under = self.pick(l, ("ifgreater", light, Src::float(0.5)), rest, sum);
        self.over(l, spread, under)
    }

    pub(super) fn combine_colour(&mut self, node: usize) -> Src {
        let l = &self.label(node);
        let parts = ["Red", "Green", "Blue"].map(|s| self.number(node, s, 0.));
        match self.word(node, "Type").as_str() {
            "hsv" => self.hsv_colour(l, parts),
            "hsl" => {
                let [h, s, light] = parts;
                // Cycles' `hsl_to_rgb`: the pure hue's red, green and blue
                // as straight ramps of the hue.
                let turns = self.scale(l, h, 6.);
                let turns = self.cast(l, turns, "color3");
                let far = |v: [f64; 3]| Src::Value {
                    v: v.to_vec(),
                    ty: "color3",
                };
                let pure = self.minus(l, turns, far([3., 2., 4.]));
                let pure = self.un(l, "absval", pure);
                let pure = self.times(l, pure, far([1., -1., -1.]));
                let pure = self.plus(l, pure, far([-1., 2., 2.]));
                let pure = self.within(l, pure, 0., 1.);
                let away = self.scale(l, light.clone(), 2.);
                let away = self.shift(l, away, -1.);
                let away = self.un(l, "absval", away);
                let chroma = self.one_minus(l, away);
                let chroma = self.times(l, chroma, s);
                let c = self.shift(l, pure, -0.5);
                let c = self.times(l, c, chroma);
                self.plus(l, c, light)
            }
            _ => self.join(l, parts, "color3"),
        }
    }

    /// The Gamma node: components at or below 0 stay as they are.
    pub(super) fn gamma(&mut self, node: usize) -> Src {
        let l = &self.label(node);
        let c = self.colour(node, "Color", 0.);
        let g = self.number(node, "Gamma", 1.);
        if g.number() == Some(0.) {
            return Src::all(1., "color3");
        }
        let above = self.at_least(l, c.clone(), 0.);
        let p = self.bin(l, "power", above, g);
        let below = self.bin(l, "min", c, Src::float(0.));
        self.plus(l, p, below)
    }

    /// Brightness/Contrast (Cycles' `svm_brightness_contrast`).
    pub(super) fn brightness(&mut self, node: usize) -> Src {
        let l = &self.label(node);
        let c = self.colour(node, "Color", 0.);
        let bright = self.number(node, "Bright", 0.);
        let contrast = self.number(node, "Contrast", 0.);
        let a = self.shift(l, contrast.clone(), 1.);
        let half = self.scale(l, contrast, 0.5);
        let b = self.minus(l, bright, half);
        let c = self.times(l, c, a);
        let c = self.plus(l, c, b);
        self.at_least(l, c, 0.)
    }

    /// The Color Ramp from its table: straight pieces laid over each
    /// other from the bottom up, or steps where it doesn't interpolate.
    pub(super) fn ramp(&mut self, node: usize, socket: &str) -> Option<Src> {
        let l = &self.label(node);
        let Some(FlatValue::Ramp(table)) = self.setting(node, "Ramp") else {
            return None;
        };
        let rows: Vec<Vec<f64>> = table
            .iter()
            .map(|c| {
                if socket == "Alpha" {
                    vec![c[3]]
                } else {
                    c[..3].to_vec()
                }
            })
            .collect();
        let ty = if socket == "Alpha" { "float" } else { "color3" };
        let x = self.number(node, "Fac", 0.);
        let last = rows.len().checked_sub(1).filter(|n| *n > 0)? as f64;
        let row = |i: usize| Src::Value {
            v: rows[i].clone(),
            ty,
        };
        let mut out = row(0);
        if self.flag_or(node, "Interpolate", true) {
            for (from, to) in pieces(&rows) {
                let t = self.shift(l, x.clone(), -(from as f64) / last);
                let t = self.scale(l, t, last / (to - from) as f64);
                let t = self.within(l, t, 0., 1.);
                out = self.lerp(l, out, row(to), t);
            }
        } else {
            for i in (1..rows.len()).filter(|i| rows[*i] != rows[*i - 1]) {
                let edge = Src::float(i as f64 / last);
                out = self.pick(l, ("ifgreatereq", x.clone(), edge), row(i), out);
            }
        }
        Some(out)
    }

    /// The output of `graph` (standard nodes on an interface), written
    /// for the values in `args`.
    fn inline(&mut self, l: &str, graph: &Element, args: &[(&str, Src)]) -> Option<Src> {
        let out = graph.outputs.first()?.nodename.as_deref()?;
        let mut done = BTreeMap::new();
        self.inline_node(l, graph, out, args, &mut done)
    }

    fn inline_node(
        &mut self,
        l: &str,
        graph: &Element,
        name: &str,
        args: &[(&str, Src)],
        done: &mut BTreeMap<String, Src>,
    ) -> Option<Src> {
        if let Some(s) = done.get(name) {
            return Some(s.clone());
        }
        let el = graph.child(name)?;
        let mut inputs = Vec::new();
        for p in &el.inputs {
            let src = if let Some(i) = &p.interfacename {
                args.iter().find(|(n, _)| n == i)?.1.clone()
            } else if let Some(n) = &p.nodename {
                self.inline_node(l, graph, n, args, done)?
            } else {
                Src::Value {
                    v: doc::numbers(p.value.as_deref()?)?,
                    ty: super::static_type(&p.ty),
                }
            };
            inputs.push(Self::port(&p.name, &p.ty, &src));
        }
        let mut new = Element {
            category: el.category.clone(),
            ty: el.ty.clone(),
            inputs,
            ..Element::default()
        };
        let ty = super::static_type(&el.ty);
        let src = match constants::element(&new) {
            Some(v) => Src::Value { v, ty },
            None => {
                new.name = self.names.fresh(&format!("{l}_{name}"));
                self.elements.push(new.clone());
                Src::Node { name: new.name, ty }
            }
        };
        done.insert(name.into(), src.clone());
        Some(src)
    }
}

/// The straight pieces of a ramp's table, as (first, last) rows.
fn pieces(rows: &[Vec<f64>]) -> Vec<(usize, usize)> {
    let mut tolerance = RAMP_TOLERANCE;
    loop {
        let out = pieces_within(rows, tolerance);
        if out.len() <= MAX_RAMP_PIECES {
            return out;
        }
        tolerance *= 2.;
    }
}

fn pieces_within(rows: &[Vec<f64>], tolerance: f64) -> Vec<(usize, usize)> {
    let straight = |a: usize, b: usize| {
        (a + 1..b).all(|i| {
            let t = (i - a) as f64 / (b - a) as f64;
            (0..rows[a].len()).all(|k| {
                (rows[a][k] + (rows[b][k] - rows[a][k]) * t - rows[i][k]).abs() <= tolerance
            })
        })
    };
    let mut out = Vec::new();
    let mut from = 0;
    while from + 1 < rows.len() {
        let mut to = from + 1;
        while to + 1 < rows.len() && straight(from, to + 1) {
            to += 1;
        }
        // Flat pieces need no nodes: the colour below holds.
        if rows[from] != rows[to] {
            out.push((from, to));
        }
        from = to;
    }
    out
}
