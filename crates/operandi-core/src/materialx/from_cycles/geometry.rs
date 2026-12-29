//! Coordinates, how the surface faces the viewer, and the nodes that turn
//! its normal: Texture Coordinate, Geometry, Fresnel, Layer Weight, Bump
//! and Normal Map.
use super::{Conv, Src};

/// The least refractive index Cycles' Fresnel nodes work with.
const LEAST_IOR: f64 = 1e-5;
/// MaterialX's heighttonormal takes a height's slope with a Sobel filter
/// it divides by 16 (mx_normal_from_samples_sobel); this puts the slope
/// back.
const SOBEL: f64 = 16.;

impl Conv<'_> {
    /// `category` (position, normal, viewdirection...) in space `space`.
    fn directed(&mut self, l: &str, category: &str, space: &str) -> Src {
        // One node each: a graph asks for them often.
        let key = format!("{category} {space}");
        if let Some(s) = self.parts.get(&key) {
            return s.clone();
        }
        let inputs = vec![Self::typed("space", "string", space.into())];
        let s = self.push(&format!("{l}_{category}"), category, "vector3", inputs);
        self.parts.insert(key, s.clone());
        s
    }

    /// 0..1 across the mesh's bounding box, as Cycles' Generated.
    pub(super) fn generated(&mut self, node: usize) -> Src {
        let l = &format!("{}_generated", self.label(node));
        let p = self.directed(l, "position", "object");
        let Some(m) = self.options.generated.matrix else {
            self.note(
                node,
                "its Generated coordinates are the object's own (the mesh's size isn't known here)",
            );
            return p;
        };
        if self.options.generated.several {
            self.note(
                node,
                "its Generated coordinates fit the first object with this material",
            );
        }
        // Generated coordinates only scale and move.
        let p = self.times(l, p, Src::vector([m[0], m[5], m[10]]));
        self.plus(l, p, Src::vector([m[3], m[7], m[11]]))
    }

    pub(super) fn coordinate(&mut self, node: usize, socket: &str) -> Option<Src> {
        let l = &self.label(node);
        Some(match socket {
            "Generated" => self.generated(node),
            "UV" => {
                let uv = self.add(&format!("{l}_uv"), "texcoord", "vector2", vec![]);
                self.cast(l, uv, "vector3")
            }
            "Object" => self.directed(l, "position", "object"),
            "Normal" => self.directed(l, "normal", "object"),
            "Reflection" => {
                let v = self.directed(l, "viewdirection", "world");
                let n = self.directed(l, "normal", "world");
                self.reflect(l, v, n)
            }
            _ => return None,
        })
    }

    pub(super) fn geometry(&mut self, node: usize, socket: &str) -> Option<Src> {
        let l = &self.label(node);
        Some(match socket {
            "Position" => self.directed(l, "position", "world"),
            "Normal" | "True Normal" => self.directed(l, "normal", "world"),
            "Tangent" => self.directed(l, "tangent", "world"),
            // MaterialX's direction goes from the viewer to the surface.
            "Incoming" => {
                let v = self.directed(l, "viewdirection", "world");
                self.scale(l, v, -1.)
            }
            "Backfacing" => {
                self.note(node, "Backfacing reads 0 (no standard node tells)");
                Src::float(0.)
            }
            _ => return None,
        })
    }

    /// The cosine of the angle to the viewer, on either side.
    fn facing(&mut self, node: usize) -> Src {
        let l = &self.label(node);
        let n = match self.input(node, "Normal", "vector3") {
            Some(n) if self.flat.is_linked(node, "Normal") => n,
            _ => self.directed(l, "normal", "world"),
        };
        let v = self.directed(l, "viewdirection", "world");
        let d = self.dot(l, n, v);
        self.un(l, "absval", d)
    }

    /// Cycles' `fresnel_dielectric_cos`.
    fn fresnel(&mut self, l: &str, cos: Src, eta: Src) -> Src {
        let c2 = self.times(l, cos.clone(), cos.clone());
        let g2 = self.times(l, eta.clone(), eta);
        let g2 = self.shift(l, g2, -1.);
        let g2 = self.plus(l, g2, c2);
        let g = self.at_least(l, g2.clone(), 0.);
        let g = self.un(l, "sqrt", g);
        let less = self.minus(l, g.clone(), cos.clone());
        let more = self.plus(l, g, cos.clone());
        let a = self.over(l, less.clone(), more.clone());
        let top = self.times(l, cos.clone(), more);
        let top = self.shift(l, top, -1.);
        let bottom = self.times(l, cos, less);
        let bottom = self.shift(l, bottom, 1.);
        let b = self.over(l, top, bottom);
        let a2 = self.times(l, a.clone(), a);
        let b2 = self.times(l, b.clone(), b);
        let b2 = self.shift(l, b2, 1.);
        let f = self.times(l, a2, b2);
        let f = self.scale(l, f, 0.5);
        self.pick(l, ("ifgreater", g2, Src::float(0.)), f, Src::float(1.))
    }

    /// The Fresnel node, on a front face.
    pub(super) fn fresnel_node(&mut self, node: usize) -> Src {
        let l = &self.label(node);
        let eta = self.number(node, "IOR", 1.5);
        let eta = self.at_least(l, eta, LEAST_IOR);
        let cos = self.facing(node);
        self.fresnel(l, cos, eta)
    }

    /// The Layer Weight node, on a front face.
    pub(super) fn layer_weight(&mut self, node: usize, socket: &str) -> Src {
        let l = &self.label(node);
        let blend = self.number(node, "Blend", 0.5);
        let cos = self.facing(node);
        if socket != "Facing" {
            let eta = self.one_minus(l, blend);
            let eta = self.at_least(l, eta, LEAST_IOR);
            let eta = self.bin(l, "divide", Src::float(1.), eta);
            return self.fresnel(l, cos, eta);
        }
        let b = self.within(l, blend, 0., 1. - LEAST_IOR);
        let low = self.scale(l, b.clone(), 2.);
        let high = self.one_minus(l, b.clone());
        let high = self.bin(l, "divide", Src::float(0.5), high);
        let power = self.pick(l, ("ifgreater", Src::float(0.5), b), low, high);
        let f = self.power(l, cos, power);
        self.one_minus(l, f)
    }

    /// The Bump node, as MaterialX's own.
    pub(super) fn bump(&mut self, node: usize) -> Src {
        let l = &self.label(node);
        let below = if self.flat.is_linked(node, "Normal") {
            self.input(node, "Normal", "vector3")
        } else {
            None
        };
        if !self.flat.is_linked(node, "Height") {
            return below.unwrap_or_else(|| self.directed(l, "normal", "world"));
        }
        self.note(
            node,
            "its bump reads the height along the UVs, one UV tile as one metre",
        );
        let height = self.number(node, "Height", 1.);
        let strength = self.number(node, "Strength", 1.);
        let distance = self.number(node, "Distance", 0.1);
        let scale = self.times(l, strength, distance);
        let sign = if self.flag(node, "Invert") { -1. } else { 1. };
        let scale = self.scale(l, scale, sign * SOBEL);
        self.add(
            l,
            "bump",
            "vector3",
            vec![
                ("height", "float", Some(height)),
                ("scale", "float", Some(scale)),
                ("normal", "vector3", below),
            ],
        )
    }

    /// The Normal Map node.
    pub(super) fn normal_map(&mut self, node: usize) -> Option<Src> {
        let l = &self.label(node);
        let space = self.word(node, "Space");
        let strength = self.number(node, "Strength", 1.);
        let mut colour = self.input(node, "Color", "vector3");
        if self.word(node, "Convention") == "directx"
            && let Some(c) = colour.take()
        {
            // Its green points down.
            let c = self.times(l, c, Src::vector([1., -1., 1.]));
            colour = Some(self.plus(l, c, Src::vector([0., 1., 0.])));
        }
        if matches!(space.as_str(), "" | "tangent") {
            return Some(self.add(
                l,
                "normalmap",
                "vector3",
                vec![
                    ("in", "vector3", colour),
                    ("scale", "float", Some(strength)),
                ],
            ));
        }
        let object = match space.as_str() {
            "object" | "blender_object" => true,
            "world" | "blender_world" => false,
            _ => return None,
        };
        let c = colour.unwrap_or(Src::vector([0.5, 0.5, 1.]));
        let n = self.scale(l, c, 2.);
        let mut n = self.shift(l, n, -1.);
        if space.starts_with("blender_") {
            // Blender's baked maps have Y and Z the other way.
            n = self.times(l, n, Src::vector([1., -1., -1.]));
        }
        if object {
            let inputs = vec![
                Self::port("in", "vector3", &n),
                Self::typed("fromspace", "string", "object".into()),
                Self::typed("tospace", "string", "world".into()),
            ];
            n = self.push(l, "transformnormal", "vector3", inputs);
        }
        let n = self.unit(l, n);
        let own = self.directed(l, "normal", "world");
        let n = self.lerp(l, own, n, strength);
        Some(self.unit(l, n))
    }
}
