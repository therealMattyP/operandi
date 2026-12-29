// SPDX-FileCopyrightText: 2011-2022 Blender Foundation
// SPDX-FileCopyrightText: 2026 Operandi contributors
//
// SPDX-License-Identifier: Apache-2.0
//
// The Brick texture's sums follow Cycles' `svm_brick`
// (src/kernel/svm/brick.h, Apache-2.0); see docs/DEPENDENCIES.md.

//! Procedural textures, with the sums of `cycles_noise` and
//! `cycles_voronoi`. MaterialX's `noise2d`/`noise3d` are Cycles' Perlin
//! noise (same hash, gradients and scale: `tests.rs` works both
//! out), so Noise and Wave come out the same picture. Its cell noises hash
//! their cells differently: White Noise, Voronoi and Brick tints give the
//! same kind of pattern with the cells in other places.
use super::{Conv, Src};
use crate::cycles_noise::{GradientKind, NoiseKind, random_offset};
use crate::cycles_voronoi::{Voronoi, VoronoiFeature, VoronoiMetric, VoronoiOut};
use std::f64::consts::{FRAC_PI_2, TAU};

/// Detail a texture is drawn with when a node drives it: Cycles' default
/// (the number of octaves is fixed in a MaterialX graph).
const DRIVEN_DETAIL: f64 = 2.;
/// Cycles' highest Detail.
const MAX_DETAIL: f64 = 15.;
/// The nudge Cycles gives Checker and Wave coordinates off whole numbers.
const NUDGE: (f64, f64) = (0.000001, 0.999999);
/// How finely White Noise tells positions apart here (Cycles hashes the
/// exact number; MaterialX's cell noise a whole one).
const WHITE_NOISE_CELLS: f64 = 4096.;
/// Past this a Hybrid Multifractal octave no longer counts (Cycles).
const LEAST_WEIGHT: f64 = 0.001;
/// Where 1D noise reads the other two axes of the 3D pattern.
const LINE: [f64; 2] = [0.37, 0.71];
/// Points per axis a Voronoi feature's average is taken over.
const SAMPLES: usize = 12;

/// Fractal noise settings, in Cycles' order.
struct Fractal {
    detail: f64,
    roughness: Src,
    lacunarity: Src,
    offset: Src,
    gain: Src,
}

/// A coordinate in the 2D or 3D noise pattern.
#[derive(Clone)]
struct At {
    p: Src,
    flat: bool,
}

impl Conv<'_> {
    /// A texture's Vector: its link, else the Generated coordinates
    /// Cycles links in by itself.
    fn coords(&mut self, node: usize) -> Src {
        if self.flat.is_linked(node, "Vector")
            && let Some(v) = self.input(node, "Vector", "vector3")
        {
            return v;
        }
        self.generated(node)
    }

    /// Detail as a number, the default with a note when a node drives it.
    fn detail(&mut self, node: usize, default: f64) -> f64 {
        match self.number(node, "Detail", default).number() {
            Some(d) => d.clamp(0., MAX_DETAIL),
            None => {
                self.note(node, "its Detail can't be driven; drawn at 2");
                DRIVEN_DETAIL
            }
        }
    }

    /// One octave of signed noise.
    fn snoise(&mut self, l: &str, at: &At) -> Src {
        let l = &format!("{l}_noise");
        if at.flat {
            let inputs = vec![("texcoord", "vector2", Some(at.p.clone()))];
            self.add(l, "noise2d", "float", inputs)
        } else {
            let inputs = vec![("position", "vector3", Some(at.p.clone()))];
            self.add(l, "noise3d", "float", inputs)
        }
    }

    fn scaled(&mut self, l: &str, at: &At, k: Src) -> At {
        At {
            p: self.times(l, at.p.clone(), k),
            flat: at.flat,
        }
    }

    /// Cycles' `noise_fbm`.
    fn fbm(&mut self, l: &str, at: &At, f: &Fractal, normalize: bool) -> Src {
        let octaves = f.detail.floor() as usize + 1;
        let (mut amp, mut max_amp) = (Src::float(1.), Src::float(0.));
        let mut scale = Src::float(1.);
        let mut sum = Src::float(0.);
        // One fractal3d is the same sum as an octave each.
        let whole = !at.flat && octaves > 1;
        if whole {
            let position = Self::port("position", "vector3", &at.p);
            let inputs = vec![
                Self::typed("octaves", "integer", octaves.to_string()),
                Self::port("lacunarity", "float", &f.lacunarity),
                Self::port("diminish", "float", &f.roughness),
                position,
            ];
            sum = self.push(&format!("{l}_noise"), "fractal3d", "float", inputs);
        }
        for _ in 0..octaves {
            if !whole {
                let q = self.scaled(l, at, scale.clone());
                let t = self.snoise(l, &q);
                let t = self.times(l, t, amp.clone());
                sum = self.plus(l, sum, t);
            }
            max_amp = self.plus(l, max_amp, amp.clone());
            amp = self.times(l, amp, f.roughness.clone());
            scale = self.times(l, scale, f.lacunarity.clone());
        }
        let level = |c: &mut Self, sum: Src, max: Src| {
            if !normalize {
                return sum;
            }
            let half = c.over(l, Src::float(0.5), max);
            let v = c.times(l, sum, half);
            c.shift(l, v, 0.5)
        };
        let part = f.detail - f.detail.floor();
        let out = level(self, sum.clone(), max_amp.clone());
        if part == 0. {
            return out;
        }
        let q = self.scaled(l, at, scale);
        let t = self.snoise(l, &q);
        let t = self.times(l, t, amp.clone());
        let more = self.plus(l, sum, t);
        let max = self.plus(l, max_amp, amp);
        let more = level(self, more, max);
        self.lerp(l, out, more, Src::float(part))
    }

    /// Cycles' `noise_multi_fractal`.
    fn multi_fractal(&mut self, l: &str, at: &At, f: &Fractal) -> Src {
        let (mut value, mut power) = (Src::float(1.), Src::float(1.));
        let mut at = at.clone();
        let part = f.detail - f.detail.floor();
        for octave in 0..=f.detail.ceil() as usize {
            let last = octave as f64 > f.detail.floor();
            let t = self.snoise(l, &at);
            let t = self.times(l, t, power.clone());
            let t = self.scale(l, t, if last { part } else { 1. });
            let t = self.shift(l, t, 1.);
            value = self.times(l, value, t);
            power = self.times(l, power, f.roughness.clone());
            at = self.scaled(l, &at, f.lacunarity.clone());
        }
        value
    }

    /// Cycles' `noise_hetero_terrain`.
    fn hetero_terrain(&mut self, l: &str, at: &At, f: &Fractal) -> Src {
        let mut power = f.roughness.clone();
        let first = self.snoise(l, at);
        let mut value = self.plus(l, first, f.offset.clone());
        let mut at = self.scaled(l, at, f.lacunarity.clone());
        let part = f.detail - f.detail.floor();
        for octave in 1..=f.detail.ceil() as usize {
            let last = octave as f64 > f.detail.floor();
            let t = self.snoise(l, &at);
            let t = self.plus(l, t, f.offset.clone());
            let t = self.times(l, t, power.clone());
            let t = self.times(l, t, value.clone());
            let t = self.scale(l, t, if last { part } else { 1. });
            value = self.plus(l, value, t);
            power = self.times(l, power, f.roughness.clone());
            at = self.scaled(l, &at, f.lacunarity.clone());
        }
        value
    }

    /// Cycles' `noise_hybrid_multi_fractal`.
    fn hybrid_multi_fractal(&mut self, l: &str, at: &At, f: &Fractal) -> Src {
        let (mut power, mut value, mut weight) = (Src::float(1.), Src::float(0.), Src::float(1.));
        let mut at = at.clone();
        let part = f.detail - f.detail.floor();
        for octave in 0..=f.detail.ceil() as usize {
            let last = octave as f64 > f.detail.floor();
            // Cycles stops at a small weight: 0 from there on is the same.
            let w = self.bin(l, "min", weight.clone(), Src::float(1.));
            let w = self.pick(
                l,
                ("ifgreater", weight, Src::float(LEAST_WEIGHT)),
                w,
                Src::float(0.),
            );
            let t = self.snoise(l, &at);
            let t = self.plus(l, t, f.offset.clone());
            let signal = self.times(l, t, power.clone());
            let t = self.times(l, signal.clone(), w.clone());
            let t = self.scale(l, t, if last { part } else { 1. });
            value = self.plus(l, value, t);
            let k = self.times(l, signal, f.gain.clone());
            weight = self.times(l, k, w);
            power = self.times(l, power, f.roughness.clone());
            at = self.scaled(l, &at, f.lacunarity.clone());
        }
        value
    }

    /// Cycles' `noise_ridged_multi_fractal`.
    fn ridged_multi_fractal(&mut self, l: &str, at: &At, f: &Fractal) -> Src {
        let ridge = |c: &mut Self, at: &At| {
            let t = c.snoise(l, at);
            let t = c.un(l, "absval", t);
            let t = c.minus(l, f.offset.clone(), t);
            c.times(l, t.clone(), t)
        };
        let mut power = f.roughness.clone();
        let mut signal = ridge(self, at);
        let mut value = signal.clone();
        let mut at = at.clone();
        for _ in 1..=f.detail.floor() as usize {
            at = self.scaled(l, &at, f.lacunarity.clone());
            let weight = self.times(l, signal, f.gain.clone());
            let weight = self.within(l, weight, 0., 1.);
            let r = ridge(self, &at);
            signal = self.times(l, r, weight);
            let t = self.times(l, signal.clone(), power.clone());
            value = self.plus(l, value, t);
            power = self.times(l, power, f.roughness.clone());
        }
        value
    }

    fn fractal(&mut self, l: &str, at: &At, f: &Fractal, kind: NoiseKind, normalize: bool) -> Src {
        match kind {
            NoiseKind::Fbm => self.fbm(l, at, f, normalize),
            NoiseKind::MultiFractal => self.multi_fractal(l, at, f),
            NoiseKind::HybridMultiFractal => self.hybrid_multi_fractal(l, at, f),
            NoiseKind::RidgedMultiFractal => self.ridged_multi_fractal(l, at, f),
            NoiseKind::HeteroTerrain => self.hetero_terrain(l, at, f),
        }
    }

    /// `at` moved by the offset Cycles gives `seed`.
    fn moved(&mut self, l: &str, at: &At, seed: usize) -> At {
        let dims = if at.flat { 2 } else { 3 };
        let o = random_offset(dims, seed as f32);
        let o = Src::vector([o[0], o[1], o[2]].map(f64::from));
        At {
            p: self.plus(l, at.p.clone(), o),
            flat: at.flat,
        }
    }

    /// The coordinate `p` of a texture with 1 to 4 dimensions. MaterialX
    /// has 2D and 3D patterns: 1D is a line and 4D a drift through 3D.
    fn space(&mut self, node: usize, scale: &Src) -> At {
        let l = &self.label(node);
        let dims = self.count(node, "Dimensions", 3).clamp(1, 4);
        if dims == 1 {
            self.note(node, "1D is drawn as a line through the 3D pattern");
            let w = self.number(node, "W", 0.);
            let w = self.times(l, w, scale.clone());
            let [y, z] = LINE.map(Src::float);
            return At {
                p: self.join(l, [w, y, z], "vector3"),
                flat: false,
            };
        }
        let mut p = self.coords(node);
        if dims == 4 {
            self.note(node, "4D is drawn as the 3D pattern moved along by W");
            let w = self.number(node, "W", 0.);
            p = self.plus(l, p, w);
        }
        At {
            p: self.times(l, p, scale.clone()),
            flat: dims == 2,
        }
    }

    /// The Noise texture.
    pub(super) fn noise(&mut self, node: usize, socket: &str) -> Option<Src> {
        let l = &self.label(node);
        let kind = match self.word(node, "Type").as_str() {
            "" => NoiseKind::Fbm,
            k => NoiseKind::from_name(k)?,
        };
        let normalize = self.flag_or(node, "Normalize", true);
        let scale = self.number(node, "Scale", 1.);
        let mut at = self.space(node, &scale);
        let roughness = self.number(node, "Roughness", 0.5);
        let f = Fractal {
            detail: self.detail(node, DRIVEN_DETAIL),
            roughness: self.at_least(l, roughness, 0.),
            lacunarity: self.number(node, "Lacunarity", 2.),
            offset: self.number(node, "Offset", 0.),
            gain: self.number(node, "Gain", 1.),
        };
        let distortion = self.number(node, "Distortion", 0.);
        if !distortion.is_all(0.) {
            let mut push = [Src::float(0.), Src::float(0.), Src::float(0.)];
            let dims = if at.flat { 2 } else { 3 };
            for (axis, d) in push.iter_mut().enumerate().take(dims) {
                let q = self.moved(l, &at, axis);
                let t = self.snoise(l, &q);
                *d = self.times(l, t, distortion.clone());
            }
            let push = self.join(l, push, "vector3");
            at.p = self.plus(l, at.p, push);
        }
        let value = self.fractal(l, &at, &f, kind, normalize);
        if socket != "Color" {
            return Some(value);
        }
        // The other two channels are the same noise elsewhere.
        let first = if at.flat { 2 } else { 3 };
        let [g, b] = [first, first + 1].map(|seed| {
            let q = self.moved(l, &at, seed);
            self.fractal(l, &q, &f, kind, normalize)
        });
        Some(self.join(l, [value, g, b], "color3"))
    }

    /// The White Noise texture.
    pub(super) fn white_noise(&mut self, node: usize, socket: &str) -> Src {
        let l = &self.label(node);
        self.note(node, "white noise with other random values");
        let dims = self.count(node, "Dimensions", 3).clamp(1, 4);
        let w = self.number(node, "W", 0.);
        let v = self.vector(node, "Vector", 0.);
        let p = match dims {
            1 => self.join(l, [w, Src::float(0.), Src::float(0.)], "vector3"),
            2 => self.times(l, v, Src::vector([1., 1., 0.])),
            3 => v,
            _ => self.plus(l, v, w),
        };
        let p = self.scale(l, p, WHITE_NOISE_CELLS);
        let p = self.shift(l, p, 0.5);
        let cell = |c: &mut Self, seed: usize| {
            let at = At {
                p: p.clone(),
                flat: false,
            };
            let q = if seed == 0 { at } else { c.moved(l, &at, seed) };
            let inputs = vec![("position", "vector3", Some(q.p))];
            c.add(l, "cellnoise3d", "float", inputs)
        };
        let value = cell(self, 0);
        if socket != "Color" {
            return value;
        }
        let g = cell(self, 1);
        let b = cell(self, 2);
        self.join(l, [value, g, b], "color3")
    }

    fn nudged(&mut self, l: &str, p: Src) -> Src {
        let p = self.shift(l, p, NUDGE.0);
        self.scale(l, p, NUDGE.1)
    }

    /// The Checker texture: 1 (Color1) on cells whose numbers add up odd.
    pub(super) fn checker(&mut self, node: usize, socket: &str) -> Src {
        let l = &self.label(node);
        let p = self.coords(node);
        let scale = self.number(node, "Scale", 1.);
        let p = self.times(l, p, scale);
        let p = self.nudged(l, p);
        let cell = self.un(l, "floor", p);
        let sum = self.dot(l, cell, Src::all(1., "vector3"));
        let on = self.bin(l, "modulo", sum, Src::float(2.));
        if socket != "Color" {
            return on;
        }
        let a = self.colour(node, "Color1", 0.);
        let b = self.colour(node, "Color2", 0.);
        self.lerp(l, b, a, on)
    }

    /// The Gradient texture.
    pub(super) fn gradient(&mut self, node: usize) -> Option<Src> {
        let l = &self.label(node);
        let kind = match self.word(node, "Type").as_str() {
            "" => GradientKind::Linear,
            k => GradientKind::from_name(k)?,
        };
        let p = self.coords(node);
        let x = self.part(l, &p, 0);
        let f = match kind {
            GradientKind::Linear => x,
            GradientKind::Quadratic => {
                let r = self.at_least(l, x, 0.);
                self.times(l, r.clone(), r)
            }
            GradientKind::Easing => {
                let r = self.within(l, x, 0., 1.);
                self.smooth(l, r)
            }
            GradientKind::Diagonal => {
                let y = self.part(l, &p, 1);
                let sum = self.plus(l, x, y);
                self.scale(l, sum, 0.5)
            }
            GradientKind::Radial => {
                let y = self.part(l, &p, 1);
                let a = self.atan2(l, y, x);
                let a = self.scale(l, a, 1. / TAU);
                self.shift(l, a, 0.5)
            }
            GradientKind::QuadraticSphere | GradientKind::Spherical => {
                let r = self.length(l, p);
                let r = self.minus(l, Src::float(NUDGE.1), r);
                let r = self.at_least(l, r, 0.);
                if kind == GradientKind::Spherical {
                    r
                } else {
                    self.times(l, r.clone(), r)
                }
            }
        };
        Some(self.within(l, f, 0., 1.))
    }

    /// The Wave texture.
    pub(super) fn wave(&mut self, node: usize) -> Src {
        let l = &self.label(node);
        let rings = self.word(node, "Type") == "rings";
        let direction = self.word(
            node,
            if rings {
                "Rings Direction"
            } else {
                "Bands Direction"
            },
        );
        let axis = match direction.as_str() {
            "" | "x" => Some(0),
            "y" => Some(1),
            "z" => Some(2),
            _ => None,
        };
        let p = self.coords(node);
        let scale = self.number(node, "Scale", 1.);
        let p = self.times(l, p, scale);
        let p = self.nudged(l, p);
        let mut n = match (rings, axis) {
            (false, Some(k)) => {
                let x = self.part(l, &p, k);
                self.scale(l, x, 20.)
            }
            (false, None) => self.dot(l, p.clone(), Src::all(10., "vector3")),
            (true, axis) => {
                let mut keep = [20.; 3];
                if let Some(k) = axis {
                    keep[k] = 0.;
                }
                let r = self.times(l, p.clone(), Src::vector(keep));
                self.length(l, r)
            }
        };
        let phase = self.number(node, "Phase Offset", 0.);
        n = self.plus(l, n, phase);
        let distortion = self.number(node, "Distortion", 0.);
        if !distortion.is_all(0.) {
            let k = self.number(node, "Detail Scale", 0.);
            let f = Fractal {
                detail: self.detail(node, DRIVEN_DETAIL),
                roughness: self.number(node, "Detail Roughness", 0.5),
                lacunarity: Src::float(2.),
                offset: Src::float(0.),
                gain: Src::float(1.),
            };
            let at = At {
                p: self.times(l, p, k),
                flat: false,
            };
            let t = self.fbm(l, &at, &f, true);
            let t = self.scale(l, t, 2.);
            let t = self.shift(l, t, -1.);
            let t = self.times(l, t, distortion);
            n = self.plus(l, n, t);
        }
        match self.word(node, "Profile").as_str() {
            "saw" => {
                let n = self.scale(l, n, 1. / TAU);
                self.fraction(l, n)
            }
            "tri" => {
                let n = self.scale(l, n, 1. / TAU);
                let near = self.shift(l, n.clone(), 0.5);
                let near = self.un(l, "floor", near);
                let d = self.minus(l, n, near);
                let d = self.un(l, "absval", d);
                self.scale(l, d, 2.)
            }
            _ => {
                let n = self.shift(l, n, -FRAC_PI_2);
                let s = self.un(l, "sin", n);
                let s = self.scale(l, s, 0.5);
                self.shift(l, s, 0.5)
            }
        }
    }

    /// One `worleynoise` node; `style` 0 gives distances (F1, F2), 1 the
    /// nearest cell's random values.
    fn cells(&mut self, l: &str, at: &At, jitter: &Src, solid: bool) -> Src {
        // Cycles moves points from the cell's corner, MaterialX from its
        // middle.
        let still = self.one_minus(l, jitter.clone());
        let by = self.scale(l, still, 0.5);
        let p = self.plus(l, at.p.clone(), by);
        let (category, place, place_ty) = if at.flat {
            ("worleynoise2d", "texcoord", "vector2")
        } else {
            ("worleynoise3d", "position", "vector3")
        };
        let p = self.cast(l, p, place_ty);
        let mut inputs = vec![
            Self::port(place, place_ty, &p),
            Self::port("jitter", "float", jitter),
        ];
        if solid {
            inputs.push(Self::typed("style", "integer", "1".into()));
        }
        let ty = if solid { "vector3" } else { "vector2" };
        self.push(&format!("{l}_cells"), category, ty, inputs)
    }

    /// The Voronoi texture.
    pub(super) fn voronoi(&mut self, node: usize, socket: &str) -> Option<Src> {
        let l = &self.label(node);
        let which = VoronoiOut::from_socket(socket)?;
        let word = |c: &Self, k: &str, default: &str| match c.word(node, k) {
            w if w.is_empty() => default.to_owned(),
            w => w,
        };
        let feature = VoronoiFeature::from_name(&word(self, "Feature", "f1"))?;
        let metric = VoronoiMetric::from_name(&word(self, "Distance Metric", "euclidean"))?;
        self.note(node, "Voronoi cells of the same kind in other places");
        let scale = self.number(node, "Scale", 5.);
        let at = self.space(node, &scale);
        let jitter = self.number(node, "Randomness", 1.);
        let jitter = self.within(l, jitter, 0., 1.);
        let constant = |c: &mut Self, k: &str, d: f64| c.number(node, k, d).number().unwrap_or(d);
        let set = Voronoi {
            dims: self.count(node, "Dimensions", 3).clamp(1, 4) as usize,
            feature,
            metric,
            normalize: false,
            scale: 1.,
            detail: 0.,
            roughness: 0.5,
            lacunarity: 2.,
            smoothness: constant(self, "Smoothness", 5.) as f32,
            exponent: constant(self, "Exponent", 0.5) as f32,
            randomness: jitter.number().unwrap_or(1.) as f32,
        };
        match which {
            VoronoiOut::Color => {
                if feature != VoronoiFeature::F1 {
                    self.note(node, "its colour is the nearest cell's");
                }
                let v = self.cells(l, &at, &jitter, true);
                return Some(self.cast(l, v, "color3"));
            }
            VoronoiOut::Position | VoronoiOut::W => {
                self.note(node, "its cell position is the point itself");
                return Some(match which {
                    VoronoiOut::W => self.number(node, "W", 0.),
                    _ => self.coords(node),
                });
            }
            VoronoiOut::Radius => {
                self.note(node, "its sphere radius is the average one");
                return Some(Src::float(average(&set, VoronoiOut::Radius)));
            }
            VoronoiOut::Distance => {}
        }
        Some(self.voronoi_distance(node, &at, &jitter, &set))
    }

    /// The Distance output, over the octaves of Detail
    /// (`fractal_voronoi_x_fx`).
    fn voronoi_distance(&mut self, node: usize, at: &At, jitter: &Src, set: &Voronoi) -> Src {
        let l = &self.label(node);
        let detail = self.detail(node, 0.);
        let roughness = self.number(node, "Roughness", 0.5);
        let roughness = self.within(l, roughness, 0., 1.);
        let lacunarity = self.number(node, "Lacunarity", 2.);
        let edge = set.feature == VoronoiFeature::DistanceToEdge;
        // What MaterialX's Euclidean F1 or F2 is multiplied by to be as
        // far on average as this feature and metric.
        let like = Voronoi {
            feature: if set.feature == VoronoiFeature::F2 {
                VoronoiFeature::F2
            } else {
                VoronoiFeature::F1
            },
            metric: VoronoiMetric::Euclidean,
            ..*set
        };
        let factor = if edge || (like.feature, like.metric) == (set.feature, set.metric) {
            1.
        } else {
            self.note(
                node,
                "its distance is Euclidean, brought to the same average",
            );
            average(set, VoronoiOut::Distance) / average(&like, VoronoiOut::Distance)
        };
        let octave = |c: &mut Self, at: &At| {
            let d = c.cells(l, at, jitter, false);
            let f1 = c.part(l, &d, 0);
            let d = match set.feature {
                VoronoiFeature::F2 => c.part(l, &d, 1),
                VoronoiFeature::DistanceToEdge => {
                    let f2 = c.part(l, &d, 1);
                    let gap = c.minus(l, f2, f1);
                    c.scale(l, gap, 0.5)
                }
                _ => f1,
            };
            c.scale(l, d, factor)
        };
        if edge {
            self.note(node, "distance to edge as half the gap between two cells");
        }
        let mut max_amp = Src::float(1.);
        let mut out = octave(self, at);
        if detail > 0. && !roughness.is_all(0.) && !edge {
            let mut amp = roughness.clone();
            let mut scale = lacunarity.clone();
            let part = detail - detail.floor();
            for k in 1..=detail.ceil() as usize {
                let share = if k as f64 > detail { part } else { 1. };
                let weight = self.scale(l, amp.clone(), share);
                let q = self.scaled(l, at, scale.clone());
                let d = octave(self, &q);
                let d = self.times(l, d, weight.clone());
                out = self.plus(l, out, d);
                max_amp = self.plus(l, max_amp, weight);
                amp = self.times(l, amp, roughness.clone());
                scale = self.times(l, scale, lacunarity.clone());
            }
        } else if detail > 0. && edge {
            self.note(node, "its Detail on distance to edge isn't drawn");
        }
        if !self.flag(node, "Normalize") {
            return out;
        }
        let max = self.scale(l, max_amp, farthest(set));
        self.over(l, out, max)
    }

    /// The Brick texture (Cycles' `svm_brick`).
    pub(super) fn brick(&mut self, node: usize, socket: &str) -> Src {
        let l = &self.label(node);
        let p = self.coords(node);
        let scale = self.number(node, "Scale", 5.);
        let p = self.times(l, p, scale);
        let (x, y) = (self.part(l, &p, 0), self.part(l, &p, 1));
        let mut width = self.number(node, "Brick Width", 0.5);
        let height = self.number(node, "Row Height", 0.25);
        let row = self.over(l, y.clone(), height.clone());
        let row = self.un(l, "floor", row);
        // Every nth row is moved along, every mth has its own width.
        let every = |c: &mut Self, n: i64| {
            let k = c.bin(l, "modulo", row.clone(), Src::float(n as f64));
            let k = c.shift(l, k, -0.5);
            let k = c.un(l, "sign", k);
            c.within(l, k, 0., 1.)
        };
        let (moved, squashed) = (
            self.count(node, "Offset Frequency", 2),
            self.count(node, "Squash Frequency", 2),
        );
        let mut start = x;
        if moved > 0 && squashed > 0 {
            let squash = self.number(node, "Squash", 1.);
            let plain = every(self, squashed);
            let k = self.lerp(l, squash, Src::float(1.), plain);
            width = self.times(l, width, k);
            let offset = self.number(node, "Offset", 0.5);
            let offset = self.times(l, offset, width.clone());
            let plain = every(self, moved);
            let offset = self.lerp(l, offset, Src::float(0.), plain);
            start = self.plus(l, start, offset);
        }
        let brick = self.over(l, start.clone(), width.clone());
        let brick = self.un(l, "floor", brick);
        let inside = |c: &mut Self, at: Src, n: &Src, size: &Src| {
            let from = c.times(l, n.clone(), size.clone());
            let near = c.minus(l, at, from);
            let far = c.minus(l, size.clone(), near.clone());
            c.bin(l, "min", near, far)
        };
        let across = inside(self, start, &brick, &width);
        let up = inside(self, y, &row, &height);
        let gap = self.bin(l, "min", across, up);
        let mortar = self.mortar(node, gap);
        if socket != "Color" {
            return mortar;
        }
        self.note(node, "its bricks' tints are other random values");
        let at = self.join(l, [brick, row.clone(), Src::float(0.)], "vector3");
        let at = self.shift(l, at, 0.5);
        let inputs = vec![("texcoord", "vector2", Some(at))];
        let tint = self.add(l, "cellnoise2d", "float", inputs);
        let bias = self.number(node, "Bias", 0.);
        let tint = self.plus(l, tint, bias);
        let tint = self.within(l, tint, 0., 1.);
        let a = self.colour(node, "Color1", 0.8);
        let b = self.colour(node, "Color2", 0.2);
        let c = self.lerp(l, a, b, tint);
        let m = self.colour(node, "Mortar", 0.);
        self.lerp(l, c, m, mortar)
    }

    /// How much mortar there is `gap` from a brick's edge.
    fn mortar(&mut self, node: usize, gap: Src) -> Src {
        let l = &self.label(node);
        let size = self.number(node, "Mortar Size", 0.02);
        let smooth = self.number(node, "Mortar Smooth", 0.);
        let depth = self.over(l, gap.clone(), size.clone());
        let depth = self.one_minus(l, depth);
        let soft = self.over(l, depth, smooth.clone());
        let soft = self.within(l, soft, 0., 1.);
        let soft = self.smooth(l, soft);
        let on = self.pick(
            l,
            ("ifgreater", smooth, Src::float(0.)),
            soft,
            Src::float(1.),
        );
        self.pick(l, ("ifgreatereq", gap, size), Src::float(0.), on)
    }
}

/// Cycles' normalising distance of a Voronoi feature: the farthest a
/// point can be.
fn farthest(v: &Voronoi) -> f64 {
    let reach = 0.5 + 0.5 * f64::from(v.randomness);
    if v.feature == VoronoiFeature::DistanceToEdge {
        return reach;
    }
    let n = v.dims as f64;
    let far = match v.metric {
        _ if v.dims == 1 => reach,
        VoronoiMetric::Euclidean => reach * n.sqrt(),
        VoronoiMetric::Manhattan => reach * n,
        VoronoiMetric::Chebychev => reach,
        VoronoiMetric::Minkowski => reach * n.powf(1. / f64::from(v.exponent)),
    };
    if v.feature == VoronoiFeature::F2 {
        2. * far
    } else {
        far
    }
}

/// Output `out`'s average over a spread of points.
fn average(v: &Voronoi, out: VoronoiOut) -> f64 {
    let mut sum = 0.;
    for i in 0..SAMPLES.pow(3) {
        // A step no cell size divides, so every part of a cell is met.
        let at = |k: usize| (i / SAMPLES.pow(k as u32) % SAMPLES) as f32 * 0.773 + 0.1;
        sum += f64::from(v.eval(out, [at(0), at(1), at(2)], at(0))[0]);
    }
    sum / SAMPLES.pow(3) as f64
}
