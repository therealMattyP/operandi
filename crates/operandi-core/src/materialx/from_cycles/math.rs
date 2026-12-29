//! Math, Vector Math, Map Range, Clamp and Mapping: the sums of
//! `shader_func` (Cycles' `svm_math`, `svm_vector_math`,
//! `svm_node_map_range` and `svm_mapping`) as MaterialX nodes.
use super::{Conv, Src};

/// Math operations that are one MaterialX node on both inputs.
const PAIRS: &[(&str, &str)] = &[
    ("add", "add"),
    ("subtract", "subtract"),
    ("multiply", "multiply"),
    ("minimum", "min"),
    ("maximum", "max"),
];
/// Operations that are one MaterialX node on the first input.
const SINGLES: &[(&str, &str)] = &[
    ("absolute", "absval"),
    ("sine", "sin"),
    ("cosine", "cos"),
    ("tangent", "tan"),
    ("floor", "floor"),
    ("ceil", "ceil"),
    ("sign", "sign"),
    ("exponent", "exp"),
];
/// The least difference Cycles' Compare tells apart (`FLT_EPSILON`).
const COMPARE_EPSILON: f64 = f32::EPSILON as f64;

impl Conv<'_> {
    pub(super) fn math(&mut self, node: usize) -> Option<Src> {
        let l = self.label(node);
        let op = self.word(node, "Type");
        let a = self.number(node, "Value1", 0.5);
        let b = self.number(node, "Value2", 0.5);
        let c = self.number(node, "Value3", 0.);
        let out = self.math_op(&l, if op.is_empty() { "add" } else { &op }, a, b, c)?;
        Some(if self.flag(node, "Use Clamp") {
            self.within(&l, out, 0., 1.)
        } else {
            out
        })
    }

    /// `svm_math` on numbers, or on every component of colours and
    /// vectors where MaterialX has the nodes for it.
    pub(super) fn math_op(&mut self, l: &str, op: &str, a: Src, b: Src, c: Src) -> Option<Src> {
        if let Some((_, node)) = PAIRS.iter().find(|(o, _)| *o == op) {
            return Some(self.bin(l, node, a, b));
        }
        if let Some((_, node)) = SINGLES.iter().find(|(o, _)| *o == op) {
            return Some(self.un(l, node, a));
        }
        Some(match op {
            "divide" => self.over(l, a, b),
            "power" => self.power(l, a, b),
            "sqrt" => {
                let a = self.at_least(l, a, 0.);
                self.un(l, "sqrt", a)
            }
            "multiply_add" => {
                let m = self.times(l, a, b);
                self.plus(l, m, c)
            }
            "round" => {
                let a = self.shift(l, a, 0.5);
                self.un(l, "floor", a)
            }
            "trunc" => self.trunc(l, a),
            "fraction" => self.fraction(l, a),
            // C's fmod: the first input's sign.
            "modulo" => {
                let q = self.over(l, a.clone(), b.clone());
                let q = self.trunc(l, q);
                let whole = self.times(l, q, b.clone());
                let left = self.minus(l, a, whole);
                self.zero_without(l, left, b)
            }
            "wrap" => {
                let range = self.minus(l, b, c.clone());
                if range.is_all(0.) {
                    return Some(c);
                }
                let from = self.minus(l, a.clone(), c);
                let n = self.over(l, from, range.clone());
                let n = self.un(l, "floor", n);
                let whole = self.times(l, range, n);
                self.minus(l, a, whole)
            }
            "snap" => {
                let q = self.over(l, a, b.clone());
                let q = self.un(l, "floor", q);
                self.times(l, q, b)
            }
            _ => return self.scalar_op(l, op, a, b, c),
        })
    }

    /// `v` where `b` isn't 0, else 0.
    fn zero_without(&mut self, l: &str, v: Src, b: Src) -> Src {
        let s = self.un(l, "sign", b);
        let on = self.un(l, "absval", s);
        self.times(l, v, on)
    }

    fn trunc(&mut self, l: &str, a: Src) -> Src {
        let s = self.un(l, "sign", a.clone());
        let v = self.un(l, "absval", a);
        let v = self.un(l, "floor", v);
        self.times(l, v, s)
    }

    /// The rest of `svm_math`, which only the Math node has.
    fn scalar_op(&mut self, l: &str, op: &str, a: Src, b: Src, c: Src) -> Option<Src> {
        let (zero, one) = (Src::float(0.), Src::float(1.));
        Some(match op {
            "greater_than" => self.pick(l, ("ifgreater", a, b), one, zero),
            "less_than" => self.pick(l, ("ifgreater", b, a), one, zero),
            "compare" => {
                let d = self.minus(l, a, b);
                let d = self.un(l, "absval", d);
                let c = self.at_least(l, c, COMPARE_EPSILON);
                self.pick(l, ("ifgreatereq", c, d), one, zero)
            }
            "inversesqrt" => {
                let r = self.at_least(l, a, 0.);
                let r = self.un(l, "sqrt", r);
                self.over(l, one, r)
            }
            "logarithm" => {
                // Cycles gives 0 outside the domain.
                let low = self.bin(l, "min", a.clone(), b.clone());
                let a = self.at_least(l, a, f64::from(f32::MIN_POSITIVE));
                let b = self.at_least(l, b, f64::from(f32::MIN_POSITIVE));
                let a = self.un(l, "ln", a);
                let b = self.un(l, "ln", b);
                let q = self.over(l, a, b);
                self.pick(l, ("ifgreater", low, zero.clone()), q, zero)
            }
            "smoothmin" => self.smooth_min(l, a, b, c),
            "smoothmax" => {
                let a = self.scale(l, a, -1.);
                let b = self.scale(l, b, -1.);
                let m = self.smooth_min(l, a, b, c);
                self.scale(l, m, -1.)
            }
            "floored_modulo" => {
                let q = self.over(l, a.clone(), b.clone());
                let q = self.un(l, "floor", q);
                let whole = self.times(l, q, b.clone());
                let left = self.minus(l, a, whole);
                self.zero_without(l, left, b)
            }
            "pingpong" => {
                let from = self.minus(l, a, b.clone());
                let twice = self.scale(l, b.clone(), 2.);
                let f = self.over(l, from, twice.clone());
                let f = self.fraction(l, f);
                let f = self.times(l, f, twice);
                let f = self.minus(l, f, b);
                self.un(l, "absval", f)
            }
            "arcsine" | "arccosine" => {
                let a = self.within(l, a, -1., 1.);
                self.un(l, if op == "arcsine" { "asin" } else { "acos" }, a)
            }
            "arctangent" => self.atan2(l, a, one),
            "arctan2" => self.atan2(l, a, b),
            "sinh" | "cosh" | "tanh" => {
                let up = self.un(l, "exp", a.clone());
                let down = self.scale(l, a, -1.);
                let down = self.un(l, "exp", down);
                let sinh = self.minus(l, up.clone(), down.clone());
                let cosh = self.plus(l, up, down);
                match op {
                    "sinh" => self.scale(l, sinh, 0.5),
                    "cosh" => self.scale(l, cosh, 0.5),
                    _ => self.bin(l, "divide", sinh, cosh),
                }
            }
            "radians" => self.scale(l, a, 1f64.to_radians()),
            "degrees" => self.scale(l, a, 1f64.to_degrees()),
            _ => return None,
        })
    }

    pub(super) fn atan2(&mut self, l: &str, y: Src, x: Src) -> Src {
        if let (Some(y), Some(x)) = (y.number(), x.number()) {
            return Src::float(y.atan2(x));
        }
        self.add(
            l,
            "atan2",
            "float",
            vec![("iny", "float", Some(y)), ("inx", "float", Some(x))],
        )
    }

    /// Cycles' `smoothminf`.
    fn smooth_min(&mut self, l: &str, a: Src, b: Src, k: Src) -> Src {
        let low = self.bin(l, "min", a.clone(), b.clone());
        if k.number() == Some(0.) {
            return low;
        }
        let d = self.minus(l, a, b);
        let d = self.un(l, "absval", d);
        let h = self.minus(l, k.clone(), d);
        let h = self.at_least(l, h, 0.);
        let h = self.over(l, h, k.clone());
        let h2 = self.times(l, h.clone(), h.clone());
        let h3 = self.times(l, h2, h);
        let dip = self.times(l, h3, k);
        let dip = self.scale(l, dip, 1. / 6.);
        self.minus(l, low, dip)
    }

    /// `svm_vector_math`: output `Value` or `Vector`.
    pub(super) fn vector_math(&mut self, node: usize, socket: &str) -> Option<Src> {
        let l = &self.label(node);
        let op = self.word(node, "Type");
        let zero = Src::all(0., "vector3");
        let mut get = |s: &str| self.input(node, s, "vector3").unwrap_or(zero.clone());
        let (a, b, c) = (get("Vector1"), get("Vector2"), get("Vector3"));
        let gives_value = matches!(op.as_str(), "dot_product" | "distance" | "length");
        if gives_value != (socket == "Value") {
            // The other output of an operation is 0.
            return Some(if gives_value { zero } else { Src::float(0.) });
        }
        Some(match op.as_str() {
            "dot_product" => self.dot(l, a, b),
            "distance" => {
                let d = self.minus(l, a, b);
                self.length(l, d)
            }
            "length" => self.length(l, a),
            "scale" => {
                let k = self.number(node, "Scale", 1.);
                self.times(l, a, k)
            }
            "normalize" => self.unit(l, a),
            "cross_product" => self.add(
                l,
                "crossproduct",
                "vector3",
                vec![("in1", "vector3", Some(a)), ("in2", "vector3", Some(b))],
            ),
            "project" => {
                let l2 = self.dot(l, b.clone(), b.clone());
                let d = self.dot(l, a, b.clone());
                let k = self.over(l, d, l2);
                self.times(l, b, k)
            }
            "reflect" => {
                let n = self.unit(l, b);
                self.reflect(l, a, n)
            }
            "refract" => {
                let n = self.unit(l, b);
                let eta = self.number(node, "Scale", 1.);
                self.refract(l, a, n, eta)
            }
            "faceforward" => {
                let d = self.dot(l, c, b);
                let back = self.scale(l, a.clone(), -1.);
                self.pick(l, ("ifgreater", Src::float(0.), d), a, back)
            }
            "" => self.plus(l, a, b),
            op => return self.math_op(l, op, a, b, c),
        })
    }

    /// `v` mirrored about unit vector `n`.
    pub(super) fn reflect(&mut self, l: &str, v: Src, n: Src) -> Src {
        let d = self.dot(l, n.clone(), v.clone());
        let d = self.scale(l, d, 2.);
        let along = self.times(l, n, d);
        self.minus(l, v, along)
    }

    fn refract(&mut self, l: &str, v: Src, n: Src, eta: Src) -> Src {
        let ni = self.dot(l, n.clone(), v.clone());
        let ni2 = self.times(l, ni.clone(), ni.clone());
        let side = self.one_minus(l, ni2);
        let eta2 = self.times(l, eta.clone(), eta.clone());
        let bent = self.times(l, eta2, side);
        let k = self.one_minus(l, bent);
        let root = self.at_least(l, k.clone(), 0.);
        let root = self.un(l, "sqrt", root);
        let along = self.times(l, eta.clone(), ni);
        let along = self.plus(l, along, root);
        let along = self.times(l, n, along);
        let straight = self.times(l, v, eta);
        let out = self.minus(l, straight, along);
        // Total internal reflection gives no direction.
        self.pick(
            l,
            ("ifgreater", Src::float(0.), k),
            Src::all(0., "vector3"),
            out,
        )
    }

    /// `svm_node_map_range` with the clamp Cycles adds after it.
    pub(super) fn map_range(&mut self, node: usize) -> Option<Src> {
        let l = &self.label(node);
        let kind = self.word(node, "Type");
        let v = self.number(node, "Value", 1.);
        let (a, b) = (
            self.number(node, "From Min", 0.),
            self.number(node, "From Max", 1.),
        );
        let (lo, hi) = (
            self.number(node, "To Min", 0.),
            self.number(node, "To Max", 1.),
        );
        if a == b {
            return Some(Src::float(0.));
        }
        let from = self.minus(l, v, a.clone());
        let span = self.minus(l, b, a);
        let f = self.over(l, from, span);
        let f = match kind.as_str() {
            "" | "linear" => f,
            "stepped" => {
                let steps = self.number(node, "Steps", 4.);
                let more = self.shift(l, steps.clone(), 1.);
                let n = self.times(l, f, more);
                let n = self.un(l, "floor", n);
                let n = self.over(l, n, steps.clone());
                self.pick(l, ("ifgreater", steps, Src::float(0.)), n, Src::float(0.))
            }
            // Turned-round ranges come out right by symmetry:
            // 1 − s(1 − t) = s(t).
            "smoothstep" => {
                let t = self.within(l, f, 0., 1.);
                self.smooth(l, t)
            }
            "smootherstep" => {
                let t = self.within(l, f, 0., 1.);
                let p = self.scale(l, t.clone(), 6.);
                let p = self.shift(l, p, -15.);
                let p = self.times(l, p, t.clone());
                let p = self.shift(l, p, 10.);
                let t2 = self.times(l, t.clone(), t.clone());
                let t3 = self.times(l, t2, t);
                self.times(l, t3, p)
            }
            _ => return None,
        };
        let out = self.lerp(l, lo.clone(), hi.clone(), f);
        if !self.flag(node, "Clamp") || kind.contains("smooth") {
            return Some(out);
        }
        Some(self.between(l, out, lo, hi))
    }

    /// `v` kept between `a` and `b`, whichever is lower.
    fn between(&mut self, l: &str, v: Src, a: Src, b: Src) -> Src {
        let low = self.bin(l, "min", a.clone(), b.clone());
        let high = self.bin(l, "max", a, b);
        let v = self.bin(l, "max", v, low);
        self.bin(l, "min", v, high)
    }

    /// t²(3 − 2t).
    pub(super) fn smooth(&mut self, l: &str, t: Src) -> Src {
        let k = self.scale(l, t.clone(), -2.);
        let k = self.shift(l, k, 3.);
        let t2 = self.times(l, t.clone(), t);
        self.times(l, t2, k)
    }

    /// The Clamp node.
    pub(super) fn clamp_node(&mut self, node: usize) -> Src {
        let l = &self.label(node);
        let v = self.number(node, "Value", 1.);
        let low = self.number(node, "Min", 0.);
        let high = self.number(node, "Max", 1.);
        if self.word(node, "Type") == "range" {
            return self.between(l, v, low, high);
        }
        let v = self.bin(l, "max", v, low);
        self.bin(l, "min", v, high)
    }

    /// Mapping: T · R · S for Point and Vector, its inverse for Texture,
    /// R · S⁻¹ at length 1 for Normal; R turns about X, then Y, then Z.
    pub(super) fn mapping(&mut self, node: usize) -> Option<Src> {
        let l = &self.label(node);
        let kind = self.word(node, "Type");
        let v = self
            .input(node, "Vector", "vector3")
            .unwrap_or(Src::all(0., "vector3"));
        let scale = self
            .input(node, "Scale", "vector3")
            .unwrap_or(Src::all(1., "vector3"));
        let loc = self
            .input(node, "Location", "vector3")
            .unwrap_or(Src::all(0., "vector3"));
        let turns = self
            .input(node, "Rotation", "vector3")
            .unwrap_or(Src::all(0., "vector3"));
        Some(match kind.as_str() {
            "" | "point" | "vector" => {
                let mut out = self.times(l, v, scale);
                for axis in 0..3 {
                    out = self.turn(l, out, &turns, axis, 1.);
                }
                if kind == "vector" {
                    out
                } else {
                    self.plus(l, out, loc)
                }
            }
            "texture" => {
                let mut out = self.minus(l, v, loc);
                for axis in (0..3).rev() {
                    out = self.turn(l, out, &turns, axis, -1.);
                }
                self.over(l, out, scale)
            }
            "normal" => {
                let mut out = self.over(l, v, scale);
                for axis in 0..3 {
                    out = self.turn(l, out, &turns, axis, 1.);
                }
                self.unit(l, out)
            }
            _ => return None,
        })
    }

    /// `v` turned about axis `axis` by component `axis` of `turns`
    /// (radians, right-handed) times `sign`.
    fn turn(&mut self, l: &str, v: Src, turns: &Src, axis: usize, sign: f64) -> Src {
        let angle = self.part(l, turns, axis);
        // MaterialX's rotate3d turns the other way: its GLSL and OSL
        // both apply the transposed rotation matrix (mx_rotate_vector3).
        let amount = self.scale(l, angle, -sign * 1f64.to_degrees());
        if amount.is_all(0.) {
            return v;
        }
        let mut a = vec![0.; 3];
        a[axis] = 1.;
        self.add(
            &format!("{l}_rot{}", ["x", "y", "z"][axis]),
            "rotate3d",
            "vector3",
            vec![
                ("in", "vector3", Some(v)),
                ("amount", "float", Some(amount)),
                (
                    "axis",
                    "vector3",
                    Some(Src::Value {
                        v: a,
                        ty: "vector3",
                    }),
                ),
            ],
        )
    }
}
