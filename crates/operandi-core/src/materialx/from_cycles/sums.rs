//! Sums in MaterialX nodes for the converter: each call writes the nodes
//! for one operation, or works it out when its inputs are values.
use super::{Conv, Src};
use crate::materialx::constants;

impl Conv<'_> {
    /// One-input node `category` on `a`, whose type it keeps.
    pub(super) fn un(&mut self, l: &str, category: &str, a: Src) -> Src {
        let ty = a.ty();
        if let Src::Value { v, .. } = &a
            && let Some(v) = v.iter().map(|x| constants::one(category, *x)).collect()
        {
            return Src::Value { v, ty };
        }
        self.add(l, category, ty, vec![("in", ty, Some(a))])
    }

    /// Two-input node `category` on `a` and `b`; a number goes with a
    /// colour or vector on every component.
    pub(super) fn bin(&mut self, l: &str, category: &str, a: Src, b: Src) -> Src {
        let ty = if a.ty() == "float" { b.ty() } else { a.ty() };
        if let (Src::Value { v: x, .. }, Src::Value { v: y, .. }) = (&a, &b)
            && let Some(v) = constants::broadcast(x, y, |x, y| constants::two(category, x, y))
        {
            return Src::Value { v, ty };
        }
        // What leaves the other input as it is needs no node.
        let same = match category {
            "add" if b.is_all(0.) => Some(&a),
            "add" if a.is_all(0.) => Some(&b),
            "subtract" if b.is_all(0.) => Some(&a),
            "multiply" | "divide" if b.is_all(1.) => Some(&a),
            "multiply" if a.is_all(1.) => Some(&b),
            _ => None,
        };
        if let Some(s) = same {
            let s = s.clone();
            return self.cast(l, s, ty);
        }
        if category == "multiply" && (a.is_all(0.) || b.is_all(0.)) {
            return Src::Value {
                v: vec![0.; constants::width(ty)],
                ty,
            };
        }
        let b_ty = if b.ty() == "float" { "float" } else { ty };
        self.add(
            l,
            category,
            ty,
            vec![("in1", ty, Some(a)), ("in2", b_ty, Some(b))],
        )
    }

    pub(super) fn plus(&mut self, l: &str, a: Src, b: Src) -> Src {
        self.bin(l, "add", a, b)
    }
    pub(super) fn minus(&mut self, l: &str, a: Src, b: Src) -> Src {
        self.bin(l, "subtract", a, b)
    }
    pub(super) fn times(&mut self, l: &str, a: Src, b: Src) -> Src {
        self.bin(l, "multiply", a, b)
    }
    /// `v` times a plain number.
    pub(super) fn scale(&mut self, l: &str, v: Src, k: f64) -> Src {
        self.times(l, v, Src::float(k))
    }
    /// `v` plus a plain number.
    pub(super) fn shift(&mut self, l: &str, v: Src, k: f64) -> Src {
        self.plus(l, v, Src::float(k))
    }
    /// 1 − `v`.
    pub(super) fn one_minus(&mut self, l: &str, v: Src) -> Src {
        let one = Src::all(1., v.ty());
        self.minus(l, one, v)
    }

    /// a / b, 0 where b is 0, as Cycles divides.
    pub(super) fn over(&mut self, l: &str, a: Src, b: Src) -> Src {
        if let Src::Value { v, .. } = &b
            && v.iter().all(|x| *x != 0.)
        {
            return self.bin(l, "divide", a, b);
        }
        // The divisor's size as 0 or 1: a·on / (b + 1 − on).
        let sign = self.un(l, "sign", b.clone());
        let on = self.un(l, "absval", sign);
        let ty = if a.ty() == "float" { b.ty() } else { a.ty() };
        let a = self.cast(l, a, ty);
        let top = self.times(l, a, on.clone());
        let off = self.one_minus(l, on);
        let bottom = self.plus(l, b, off);
        self.bin(l, "divide", top, bottom)
    }

    /// `v` kept within `low`..`high` on every component.
    pub(super) fn within(&mut self, l: &str, v: Src, low: f64, high: f64) -> Src {
        let ty = v.ty();
        if let Src::Value { v, .. } = &v {
            return Src::Value {
                v: v.iter().map(|x| x.clamp(low, high)).collect(),
                ty,
            };
        }
        let mut inputs = vec![("in", ty, Some(v))];
        if low != 0. {
            inputs.push(("low", "float", Some(Src::float(low))));
        }
        if high != 1. {
            inputs.push(("high", "float", Some(Src::float(high))));
        }
        self.add(&format!("{l}_clamp"), "clamp", ty, inputs)
    }

    /// `a` where `t` is 0, `b` where it is 1 (Cycles' lerp, unclamped).
    /// `t` is a number or has a value per component.
    pub(super) fn lerp(&mut self, l: &str, a: Src, b: Src, t: Src) -> Src {
        if a == b || t.is_all(0.) {
            return a;
        }
        if t.is_all(1.) {
            return b;
        }
        let ty = if a.ty() == "float" { b.ty() } else { a.ty() };
        if let (Src::Value { v: x, .. }, Src::Value { v: y, .. }, Src::Value { v: k, .. }) =
            (&a, &b, &t)
        {
            let at = |v: &[f64], i: usize| v.get(i).or(v.first()).copied().unwrap_or(0.);
            return Src::Value {
                v: (0..constants::width(ty))
                    .map(|i| at(x, i) + (at(y, i) - at(x, i)) * at(k, i))
                    .collect(),
                ty,
            };
        }
        let t_ty = if t.ty() == "float" { "float" } else { ty };
        self.add(
            l,
            "mix",
            ty,
            vec![
                ("bg", ty, Some(a)),
                ("fg", ty, Some(b)),
                ("mix", t_ty, Some(t)),
            ],
        )
    }

    /// `yes` where `a` compares to `b` as `category` says (`ifgreater`,
    /// `ifgreatereq`, `ifequal`), else `no`. `a` and `b` are numbers.
    pub(super) fn pick(
        &mut self,
        l: &str,
        (category, a, b): (&str, Src, Src),
        yes: Src,
        no: Src,
    ) -> Src {
        if let (Some(x), Some(y)) = (a.number(), b.number()) {
            let on = match category {
                "ifgreater" => x > y,
                "ifgreatereq" => x >= y,
                _ => x == y,
            };
            return if on { yes } else { no };
        }
        let ty = if yes.ty() == "float" {
            no.ty()
        } else {
            yes.ty()
        };
        self.add(
            l,
            category,
            ty,
            vec![
                ("value1", "float", Some(a)),
                ("value2", "float", Some(b)),
                ("in1", ty, Some(yes)),
                ("in2", ty, Some(no)),
            ],
        )
    }

    /// Component `k` of a colour or vector.
    pub(super) fn part(&mut self, l: &str, v: &Src, k: usize) -> Src {
        match v {
            Src::Value { v, .. } => Src::float(v.get(k).or(v.first()).copied().unwrap_or(0.)),
            Src::Node { ty: "float", .. } => v.clone(),
            Src::Node { name, .. } => {
                // Asked for often (x, y and z of one coordinate): once each.
                let key = format!("{name}[{k}]");
                if let Some(s) = self.parts.get(&key) {
                    return s.clone();
                }
                let s = self.extract(l, v.clone(), k as i64);
                self.parts.insert(key, s.clone());
                s
            }
        }
    }

    /// Three numbers as a `ty` (color3 or vector3).
    pub(super) fn join(&mut self, l: &str, [x, y, z]: [Src; 3], ty: &'static str) -> Src {
        if let (Some(x), Some(y), Some(z)) = (x.number(), y.number(), z.number()) {
            return Src::Value {
                v: vec![x, y, z],
                ty,
            };
        }
        self.add(
            l,
            "combine3",
            ty,
            vec![
                ("in1", "float", Some(x)),
                ("in2", "float", Some(y)),
                ("in3", "float", Some(z)),
            ],
        )
    }

    /// a · b of two vectors.
    pub(super) fn dot(&mut self, l: &str, a: Src, b: Src) -> Src {
        if let (Src::Value { v: x, .. }, Src::Value { v: y, .. }) = (&a, &b) {
            return Src::float(x.iter().zip(y).map(|(a, b)| a * b).sum());
        }
        self.add(
            l,
            "dotproduct",
            "float",
            vec![("in1", "vector3", Some(a)), ("in2", "vector3", Some(b))],
        )
    }

    /// A vector's length.
    pub(super) fn length(&mut self, l: &str, v: Src) -> Src {
        if let Src::Value { v, .. } = &v {
            return Src::float(v.iter().map(|x| x * x).sum::<f64>().sqrt());
        }
        self.add(l, "magnitude", "float", vec![("in", "vector3", Some(v))])
    }

    /// A vector at length 1; 0 stays 0, as in Cycles.
    pub(super) fn unit(&mut self, l: &str, v: Src) -> Src {
        let n = self.length(l, v.clone());
        self.over(l, v, n)
    }

    /// a to the power b, as Cycles' `safe_powf`: 0 for a negative number
    /// to a fraction.
    pub(super) fn power(&mut self, l: &str, a: Src, b: Src) -> Src {
        match b.number() {
            Some(0.) => return Src::all(1., a.ty()),
            Some(1.) => return a,
            // Whole powers of negative numbers: the size, then the sign.
            Some(n) if n == n.trunc() && matches!(a, Src::Node { .. }) => {
                let size = self.un(l, "absval", a.clone());
                let p = self.bin(l, "power", size, b);
                if n % 2. == 0. {
                    return p;
                }
                let sign = self.un(l, "sign", a);
                return self.times(l, p, sign);
            }
            _ => {}
        }
        let a = self.at_least(l, a, 0.);
        if matches!(&b, Src::Value { v, .. } if v.iter().all(|x| *x >= 0.)) {
            return self.bin(l, "power", a, b);
        }
        // 0 to a negative power has no value: raise 1 there, give 0.
        let on = self.un(l, "sign", a.clone());
        let off = self.one_minus(l, on.clone());
        let a = self.plus(l, a, off);
        let p = self.bin(l, "power", a, b);
        self.times(l, p, on)
    }

    /// `v`, never below `low`.
    pub(super) fn at_least(&mut self, l: &str, v: Src, low: f64) -> Src {
        self.bin(l, "max", v, Src::float(low))
    }

    /// `v`'s part after the point (from its floor, never negative).
    pub(super) fn fraction(&mut self, l: &str, v: Src) -> Src {
        let whole = self.un(l, "floor", v.clone());
        self.minus(l, v, whole)
    }
}
