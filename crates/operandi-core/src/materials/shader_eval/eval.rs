//! Evaluating shader expressions at a shading point, and blending layers.
use super::*;

/// How a vector reads mesh UVs: repeated, turned, stretched, then moved.
#[derive(Clone, Debug, PartialEq)]
pub struct UvRead {
    /// `None` is the mesh's first UV map.
    pub map: Option<String>,
    pub repeat: [f64; 2],
    /// Degrees about (0, 0).
    pub rotation: f64,
    /// A second repeat after the turn, about (0, 0): only where the two
    /// differ, which most formats have no place for.
    pub stretch: [f64; 2],
    pub offset: [f64; 2],
}

impl Default for UvRead {
    fn default() -> Self {
        Self {
            map: None,
            repeat: [1., 1.],
            rotation: 0.,
            stretch: [1., 1.],
            offset: [0., 0.],
        }
    }
}

impl UvRead {
    pub fn apply(&self, uv: [f64; 2]) -> [f64; 2] {
        let turned = crate::texture_locator::uv_transform(uv, self.repeat, self.rotation);
        [0, 1].map(|k| turned[k] * self.stretch[k] + self.offset[k])
    }
    /// Whether reading UVs with `repeat`, then `degrees`, then `offset`
    /// (what other formats store) is a repeat and a turn about the middle.
    pub fn is_about_middle(repeat: [f64; 2], degrees: f64, offset: [f64; 2]) -> bool {
        const NEAR: f64 = 1e-5;
        Expr::mesh_uv_about_middle(None, repeat, degrees)
            .uv_read()
            .is_some_and(|r| {
                r.stretch == [1., 1.] && (0..2).all(|k| (r.offset[k] - offset[k]).abs() < NEAR)
            })
    }
}

impl Expr {
    pub fn mesh_uv(map: Option<String>, repeat: [f64; 2], rotation: f64) -> Expr {
        Expr::MeshUv {
            map,
            repeat,
            rotation,
        }
    }
    /// Mesh UVs turned `degrees`, then repeated, both about the picture's
    /// middle (LTL-12, 14, 95).
    pub fn mesh_uv_about_middle(map: Option<String>, repeat: [f64; 2], degrees: f64) -> Expr {
        const MIDDLE: f64 = 0.5;
        // A turn and one repeat for both axes give the same in any order.
        let (turned, stretch) = if degrees == 0. || repeat[0] == repeat[1] {
            (Expr::mesh_uv(map, repeat, degrees), [1., 1.])
        } else {
            (Expr::mesh_uv(map, [1., 1.], degrees), repeat)
        };
        let read = UvRead {
            repeat: if stretch == [1., 1.] {
                repeat
            } else {
                [1., 1.]
            },
            rotation: degrees,
            stretch,
            ..UvRead::default()
        };
        let moved = read.apply([MIDDLE; 2]).map(|v| MIDDLE - v);
        // Whole numbers are what they were meant to be (a half turn's sine
        // isn't quite 0).
        let clean = |v: f64| {
            if (v - v.round()).abs() < 1e-12 {
                v.round()
            } else {
                v
            }
        };
        let [u, v] = moved.map(clean);
        let stretched = if stretch == [1., 1.] {
            turned
        } else {
            Expr::times(turned, Expr::Const([stretch[0], stretch[1], 1.]))
        };
        Expr::plus(stretched, Expr::Const([u, v, 0.]))
    }
    /// The UV map and transform this vector reads, when it is one: what
    /// `mesh_uv` and `mesh_uv_about_middle` build. Tiling is looked through.
    pub fn uv_read(&self) -> Option<UvRead> {
        match self {
            Expr::Tile(inner, _) => inner.uv_read(),
            Expr::MeshUv {
                map,
                repeat,
                rotation,
            } => Some(UvRead {
                map: map.clone(),
                repeat: *repeat,
                rotation: *rotation,
                ..UvRead::default()
            }),
            Expr::Mix { mode, fac, a, b } if fac.constant() == Some([1.; 3]) => {
                let by = b.constant()?;
                let mut read = a.uv_read()?;
                match mode {
                    Mix::Add => {
                        read.offset[0] += by[0];
                        read.offset[1] += by[1];
                    }
                    Mix::Multiply if read.offset == [0., 0.] => {
                        read.stretch[0] *= by[0];
                        read.stretch[1] *= by[1];
                    }
                    _ => return None,
                }
                Some(read)
            }
            _ => None,
        }
    }
    pub fn scalar(v: f64) -> Expr {
        Expr::Const([v; 3])
    }
    pub fn constant(&self) -> Option<[f64; 3]> {
        match self {
            Expr::Const(c) => Some(*c),
            _ => None,
        }
    }
    /// `lerp(a, mode(a, b), fac)`, folded when it can be.
    pub fn mix(mode: Mix, fac: Expr, a: Expr, b: Expr) -> Expr {
        if let Some(f) = fac.constant() {
            if f[0] <= 0. {
                return a;
            }
            if mode == Mix::Blend && f[0] >= 1. {
                return b;
            }
        }
        if let (Some(f), Some(x), Some(y)) = (fac.constant(), a.constant(), b.constant()) {
            return Expr::Const([0, 1, 2].map(|i| mode.apply(x[i], y[i], f[0])));
        }
        if mode == Mix::Blend && a == b {
            return a;
        }
        Expr::Mix {
            mode,
            fac: Box::new(fac),
            a: Box::new(a),
            b: Box::new(b),
        }
    }
    pub fn times(a: Expr, b: Expr) -> Expr {
        if a == Expr::scalar(1.) {
            return b;
        }
        if b == Expr::scalar(1.) {
            return a;
        }
        Expr::mix(Mix::Multiply, Expr::scalar(1.), a, b)
    }
    pub fn plus(a: Expr, b: Expr) -> Expr {
        if b == Expr::scalar(0.) {
            return a;
        }
        Expr::mix(Mix::Add, Expr::scalar(1.), a, b)
    }
    pub fn one_minus(a: Expr) -> Expr {
        Expr::mix(Mix::Subtract, Expr::scalar(1.), Expr::scalar(1.), a)
    }
    /// 1 where `a` is above `edge`, else 0: a hard cut-out test built from
    /// mixes, clamp((a − edge) × 10⁶, 0, 1). Values within a millionth
    /// above the edge come out partial; at the edge it is 0.
    pub fn step_above(a: Expr, edge: f64) -> Expr {
        let over = Expr::mix(Mix::Subtract, Expr::scalar(1.), a, Expr::scalar(edge));
        let steep = Expr::times(over, Expr::scalar(STEP_SLOPE));
        let low = Expr::mix(Mix::Lighten, Expr::scalar(1.), steep, Expr::scalar(0.));
        Expr::mix(Mix::Darken, Expr::scalar(1.), low, Expr::scalar(1.))
    }
    /// 1 where `a` is below `edge`, else 0 (see [`Expr::step_above`]).
    pub fn step_below(a: Expr, edge: f64) -> Expr {
        Expr::step_above(Expr::one_minus(a), 1. - edge)
    }
    pub fn luma(a: Expr) -> Expr {
        match a {
            Expr::Const(c) => Expr::scalar(luma(c)),
            other => Expr::Luma(Box::new(other)),
        }
    }
    pub fn channel(a: Expr, k: u8) -> Expr {
        match a {
            Expr::Const(c) => Expr::scalar(c[usize::from(k.min(2))]),
            other => Expr::Channel(Box::new(other), k.min(2)),
        }
    }
    pub fn gamma(a: Expr, power: f64) -> Expr {
        if power == 1. {
            return a;
        }
        match a {
            Expr::Const(c) => Expr::Const(c.map(|v| gamma(v, power))),
            other => Expr::Gamma(Box::new(other), power),
        }
    }
    /// The value with every image read at one spot, wherever the point
    /// is: `sample` gives an image's RGBA. For the viewport's averages.
    /// Procedural patterns read t = 0.5 there: the zones' average.
    pub fn eval(&self, sample: &dyn Fn(u64, Filtering) -> [f64; 4]) -> [f64; 3] {
        self.eval_inner(
            &ShadingPoint::default(),
            &|l, _| sample(l.image, l.filtering),
            &no_attribute,
            true,
        )
    }
    /// The value at one shading point, the same sums the renderer does.
    /// `sample` gives an image's RGBA at a lookup's raw coordinates (before
    /// its extension; [`extended`] applies one). For tests and CPU previews.
    pub fn eval_at(
        &self,
        at: &ShadingPoint,
        sample: &dyn Fn(&ImageLookup, [f64; 2]) -> [f64; 4],
    ) -> [f64; 3] {
        self.eval_inner(at, sample, &no_attribute, false)
    }
    /// [`Expr::eval_at`] on a mesh whose corner attributes are known:
    /// `attribute` gives the RGBA of a named one at the point.
    pub fn eval_with_attributes(
        &self,
        at: &ShadingPoint,
        sample: &dyn Fn(&ImageLookup, [f64; 2]) -> [f64; 4],
        attribute: &dyn Fn(&str) -> [f64; 4],
    ) -> [f64; 3] {
        self.eval_inner(at, sample, attribute, false)
    }
    fn eval_inner(
        &self,
        at: &ShadingPoint,
        sample: &dyn Fn(&ImageLookup, [f64; 2]) -> [f64; 4],
        attribute: &dyn Fn(&str) -> [f64; 4],
        average: bool,
    ) -> [f64; 3] {
        let ev = |e: &Expr| e.eval_inner(at, sample, attribute, average);
        match self {
            Expr::Pattern(_) if average => [0.5; 3],
            // Dots are far smaller than the surface: its average has none.
            Expr::Dots { .. } if average => [0.; 3],
            Expr::Dots { of, field } => [field.strength(ev(of)); 3],
            Expr::CellRandom(_) if average => [0.5; 3],
            Expr::CellRandom(p) => p
                .pattern
                .cell_random(p.axis, ev(&p.vector))
                .unwrap_or([0.5; 3]),
            Expr::HsvVary {
                color,
                random,
                amounts,
            } => hsv_vary(ev(color), ev(random), *amounts),
            Expr::BiasGain(a, _, _) if average => ev(a),
            Expr::Pattern(p) => [p.pattern.value(p.axis, ev(&p.vector)); 3],
            Expr::BiasGain(a, bias, gain) => {
                let t = ev(a)[0];
                [TwoZone::gain(*gain, TwoZone::bias(*bias, t)); 3]
            }
            Expr::Const(c) => *c,
            Expr::ImageColor(l) => {
                let v = ev(&l.vector);
                let [r, g, b, _] = sample(l, [v[0], v[1]]);
                [r, g, b]
            }
            Expr::ImageAlpha(l) => {
                let v = ev(&l.vector);
                [sample(l, [v[0], v[1]])[3]; 3]
            }
            Expr::Locator(_)
            | Expr::Planar { .. }
            | Expr::Wrap { .. }
            | Expr::Probe { .. }
            | Expr::Normal(_)
            | Expr::FaceWeight { .. }
            | Expr::Facing(..)
            | Expr::Falloff { .. }
            | Expr::MeshUv { .. }
            | Expr::Tile(..)
            | Expr::Inside(..) => self.eval_placement(at, &ev),
            Expr::Luma(a) => [luma(ev(a)); 3],
            Expr::Channel(a, k) => [ev(a)[usize::from(*k)]; 3],
            Expr::Gamma(a, p) => ev(a).map(|v| gamma(v, *p)),
            Expr::Mix { mode, fac, a, b } => {
                let t = ev(fac)[0];
                let (a, b) = (ev(a), ev(b));
                [0, 1, 2].map(|i| mode.apply(a[i], b[i], t))
            }
            // A CPU point has no view: facing the camera, at it.
            Expr::Geometry(_) => [0.; 3],
            Expr::Attribute { name, alpha } => {
                let [r, g, b, a] = attribute(name);
                if *alpha { [a; 3] } else { [r, g, b] }
            }
            // A CPU point sees nothing around it.
            Expr::Occlusion { .. } => [1.; 3],
            Expr::Hsv {
                of,
                hue_scale,
                hue_shift,
                saturation_scale,
            } => {
                use crate::process_occlusion::{hsv_to_rgb, rgb_to_hsv};
                let [h, s, v] = rgb_to_hsv(ev(of));
                hsv_to_rgb([
                    (h * hue_scale + hue_shift / 360.).rem_euclid(1.),
                    (s * saturation_scale).clamp(0., 1.),
                    v,
                ])
            }
            Expr::LocatorIncidence(p) => {
                let d: [f64; 3] = std::array::from_fn(|k| p[k] - at.position[k]);
                let (ld, ln) = (
                    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt(),
                    at.normal.iter().map(|v| v * v).sum::<f64>().sqrt(),
                );
                if ld <= 0. || ln <= 0. {
                    return [0.; 3];
                }
                let c = (0..3).map(|k| d[k] * at.normal[k]).sum::<f64>() / (ld * ln);
                [c.clamp(-1., 1.).acos().to_degrees(); 3]
            }
            Expr::DistanceTo(p) => {
                let d = (0..3)
                    .map(|k| (at.position[k] - p[k]).powi(2))
                    .sum::<f64>()
                    .sqrt();
                [d; 3]
            }
            Expr::Ramp {
                input,
                lo,
                hi,
                stops,
                alpha,
            } => {
                let v = ramp_at(stops, *lo, *hi, ev(input)[0]);
                if *alpha {
                    [v[3]; 3]
                } else {
                    [v[0], v[1], v[2]]
                }
            }
            // A procedural texture's average, like a pattern's: mid grey.
            Expr::Func(c) if average && c.func.procedural() => [0.5; 3],
            Expr::Func(c) => {
                let args: Vec<[f64; 3]> = c.args.iter().map(ev).collect();
                c.func.eval(&args)
            }
            Expr::Nodes(n) => ev(&n.lowered),
        }
    }
    /// Where a texture is looked up: positions, projections, tiling and
    /// what a face or falloff lets through. `ev` gives an input's value.
    fn eval_placement(&self, at: &ShadingPoint, ev: &dyn Fn(&Expr) -> [f64; 3]) -> [f64; 3] {
        match self {
            Expr::Locator(m) => {
                let p = at.position;
                [0, 1, 2].map(|r| {
                    m[r * 4] * p[0] + m[r * 4 + 1] * p[1] + m[r * 4 + 2] * p[2] + m[r * 4 + 3]
                })
            }
            Expr::Planar {
                of,
                axis,
                centre,
                repeat,
                mirror,
            } => {
                let l = ev(of);
                let [mut u, mut v] = crate::texture_locator::planar(*axis, l.into(), 0.);
                if mirror & 1 != 0 {
                    u = -u;
                }
                if mirror & 2 != 0 {
                    v = -v;
                }
                [(u + centre) * repeat[0], (v + centre) * repeat[1], 0.]
            }
            Expr::Wrap {
                of,
                axis,
                spherical,
                centre,
                repeat,
            } => {
                let [u, v] = wrap_coords(*axis, ev(of), *spherical);
                [(u + centre) * repeat[0], (v + centre) * repeat[1], 0.]
            }
            Expr::Probe { of, axis, repeat } => {
                let [u, v] = probe_coords(*axis, ev(of));
                [u * repeat[0], v * repeat[1], 0.]
            }
            Expr::Normal(m) => {
                let n = at.normal;
                let out =
                    [0, 1, 2].map(|r| m[r * 3] * n[0] + m[r * 3 + 1] * n[1] + m[r * 3 + 2] * n[2]);
                let len = (out[0] * out[0] + out[1] * out[1] + out[2] * out[2]).sqrt();
                if len > 0. { out.map(|c| c / len) } else { out }
            }
            Expr::FaceWeight { normal, face, kind } => [face_weight(ev(normal), *face, *kind); 3],
            Expr::Facing(normal, axis) => {
                [if ev(normal)[usize::from((*axis).min(2))] > 0. {
                    1.
                } else {
                    0.
                }; 3]
            }
            Expr::Falloff { of, kind, amount } => [falloff(*kind, *amount, ev(of)); 3],
            Expr::MeshUv {
                repeat, rotation, ..
            } => {
                let [u, v] = crate::texture_locator::uv_transform(at.uv, *repeat, *rotation);
                [u, v, 0.]
            }
            Expr::Tile(a, tiling) => {
                let v = ev(a);
                let t = |k: usize| match tiling[k] {
                    Tiling::Reset => v[k],
                    mode => crate::texture_locator::tile(v[k], mode).unwrap_or(v[k]),
                };
                [t(0), t(1), v[2]]
            }
            Expr::Inside(a, clip) => {
                let v = ev(a);
                let inside = (0..2).all(|k| !clip[k] || (0.0..=1.0).contains(&v[k]));
                [if inside { 1. } else { 0. }; 3]
            }
            _ => unreachable!("eval_inner sends placements only"),
        }
    }
    /// Whether the value changes from point to point by a procedural
    /// pattern (the viewport evaluates those per mesh point).
    pub fn varies_by_pattern(&self) -> bool {
        match self {
            Expr::Pattern(_) | Expr::CellRandom(_) | Expr::Dots { .. } => true,
            Expr::Func(c) => c.func.procedural() || c.args.iter().any(Expr::varies_by_pattern),
            Expr::Nodes(n) => n.lowered.varies_by_pattern(),
            Expr::Const(_)
            | Expr::Locator(_)
            | Expr::MeshUv { .. }
            | Expr::Normal(_)
            | Expr::ImageColor(_)
            | Expr::ImageAlpha(_)
            | Expr::Geometry(_)
            | Expr::DistanceTo(_)
            | Expr::LocatorIncidence(_)
            | Expr::Attribute { .. }
            | Expr::Occlusion { .. } => false,
            Expr::Hsv { of: a, .. } | Expr::Ramp { input: a, .. } => a.varies_by_pattern(),
            Expr::Planar { of: a, .. }
            | Expr::Wrap { of: a, .. }
            | Expr::Probe { of: a, .. }
            | Expr::Tile(a, _)
            | Expr::Inside(a, _)
            | Expr::BiasGain(a, _, _)
            | Expr::FaceWeight { normal: a, .. }
            | Expr::Facing(a, _)
            | Expr::Falloff { of: a, .. }
            | Expr::Luma(a)
            | Expr::Channel(a, _)
            | Expr::Gamma(a, _) => a.varies_by_pattern(),
            Expr::HsvVary { color, random, .. } => {
                color.varies_by_pattern() || random.varies_by_pattern()
            }
            Expr::Mix { fac, a, b, .. } => {
                fac.varies_by_pattern() || a.varies_by_pattern() || b.varies_by_pattern()
            }
        }
    }
    /// Whether `test` holds for this value or any value it is made of.
    pub fn any(&self, test: &dyn Fn(&Expr) -> bool) -> bool {
        if test(self) {
            return true;
        }
        match self {
            Expr::Const(_)
            | Expr::Locator(_)
            | Expr::MeshUv { .. }
            | Expr::Normal(_)
            | Expr::Geometry(_)
            | Expr::Attribute { .. }
            | Expr::Occlusion { .. }
            | Expr::LocatorIncidence(_)
            | Expr::DistanceTo(_) => false,
            Expr::ImageColor(l) | Expr::ImageAlpha(l) => l.vector.any(test),
            Expr::Pattern(p) | Expr::CellRandom(p) => p.vector.any(test),
            Expr::Hsv { of: a, .. }
            | Expr::Dots { of: a, .. }
            | Expr::Ramp { input: a, .. }
            | Expr::Planar { of: a, .. }
            | Expr::Wrap { of: a, .. }
            | Expr::Probe { of: a, .. }
            | Expr::FaceWeight { normal: a, .. }
            | Expr::Facing(a, _)
            | Expr::Falloff { of: a, .. }
            | Expr::Tile(a, _)
            | Expr::Inside(a, _)
            | Expr::BiasGain(a, _, _)
            | Expr::Luma(a)
            | Expr::Channel(a, _)
            | Expr::Gamma(a, _) => a.any(test),
            Expr::HsvVary { color, random, .. } => color.any(test) || random.any(test),
            Expr::Mix { fac, a, b, .. } => fac.any(test) || a.any(test) || b.any(test),
            Expr::Func(c) => c.args.iter().any(|a| a.any(test)),
            Expr::Nodes(n) => n.lowered.any(test),
        }
    }
    /// Images this value reads.
    pub fn images(&self, out: &mut Vec<u64>) {
        match self {
            Expr::Const(_)
            | Expr::Locator(_)
            | Expr::MeshUv { .. }
            | Expr::Normal(_)
            | Expr::Geometry(_)
            | Expr::Attribute { .. }
            | Expr::Occlusion { .. }
            | Expr::LocatorIncidence(_)
            | Expr::DistanceTo(_) => {}
            Expr::Hsv { of, .. } | Expr::Dots { of, .. } => of.images(out),
            Expr::Ramp { input, .. } => input.images(out),
            Expr::Wrap { of: a, .. }
            | Expr::Probe { of: a, .. }
            | Expr::FaceWeight { normal: a, .. }
            | Expr::Facing(a, _)
            | Expr::Falloff { of: a, .. } => a.images(out),
            Expr::ImageColor(l) | Expr::ImageAlpha(l) => {
                if !out.contains(&l.image) {
                    out.push(l.image)
                }
                l.vector.images(out);
            }
            Expr::Planar { of: a, .. }
            | Expr::Tile(a, _)
            | Expr::Inside(a, _)
            | Expr::BiasGain(a, _, _) => a.images(out),
            Expr::Pattern(p) | Expr::CellRandom(p) => p.vector.images(out),
            Expr::HsvVary { color, random, .. } => {
                color.images(out);
                random.images(out);
            }
            Expr::Luma(a) | Expr::Channel(a, _) | Expr::Gamma(a, _) => a.images(out),
            Expr::Mix { fac, a, b, .. } => {
                fac.images(out);
                a.images(out);
                b.images(out);
            }
            Expr::Func(c) => c.args.iter().for_each(|a| a.images(out)),
            Expr::Nodes(n) => n.lowered.images(out),
        }
    }
}

/// A point on no mesh in particular: every attribute reads 0.
fn no_attribute(_: &str) -> [f64; 4] {
    [0.; 4]
}

/// A lookup's raw coordinates after an image extension, `None` where a
/// Reset (clip) image is transparent black: for `eval_at` samplers.
pub fn extended(uv: [f64; 2], extension: Tiling) -> Option<[f64; 2]> {
    crate::texture_locator::tile_uv(uv, [extension; 2])
}

fn luma(c: [f64; 3]) -> f64 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn gamma(v: f64, power: f64) -> f64 {
    if v > 0. { v.powf(power) } else { v }
}

/// A Modo-style layer blend of `layer` over `below` at `coverage` (§8 item
/// 2), in the renderer's mix modes.
///
/// Tier 1 G-06: every mode is `lerp(below, f(below, layer), coverage)`.
/// Subtract clamps at 0, Color Dodge at 1 and Color Burn at 0 before the
/// lerp (Cycles' own Dodge/Burn/Subtract fold the coverage in first, so the
/// full-strength result is built and then mixed). Overlay keys on the layer
/// below, Hard Light on the layer. Soft Light and Divide (spec v0.4) differ
/// from Cycles' built-ins, so they are built from plain mixes and a square
/// root (Gamma 0.5), the same expression in the eval fold and in Cycles.
pub fn blend(mode: BlendMode, below: Expr, layer: Expr, coverage: Expr) -> Expr {
    use BlendMode as B;
    let full =
        |m: Mix, below: &Expr, layer: Expr| Expr::mix(m, Expr::scalar(1.), below.clone(), layer);
    let m = match mode {
        B::Subtract => {
            let d = full(Mix::Subtract, &below, layer);
            let d = Expr::mix(Mix::Lighten, Expr::scalar(1.), d, Expr::scalar(0.));
            return Expr::mix(Mix::Blend, coverage, below, d);
        }
        // Cycles' Dodge at full strength is min(B / (1 - L), 1) and its
        // Burn max(1 - (1 - B) / L, 0), clamped.
        B::ColorDodge => {
            let d = full(Mix::Dodge, &below, layer);
            return Expr::mix(Mix::Blend, coverage, below, d);
        }
        B::ColorBurn => {
            let d = full(Mix::Burn, &below, layer);
            return Expr::mix(Mix::Blend, coverage, below, d);
        }
        // B + (2L - 1) D, with D = B (1 - B) for L up to 0.5 and
        // √B - B above. Only one of min(2L - 1, 0) and max(2L - 1, 0) is
        // not zero, so no per-channel test is needed.
        B::SoftLight => {
            let one = || Expr::scalar(1.);
            let zero = || Expr::scalar(0.);
            let t = Expr::mix(
                Mix::Subtract,
                one(),
                Expr::times(layer, Expr::scalar(2.)),
                one(),
            );
            let low = Expr::mix(Mix::Darken, one(), t.clone(), zero());
            let high = Expr::mix(Mix::Lighten, one(), t, zero());
            let d_low = Expr::times(below.clone(), Expr::one_minus(below.clone()));
            let d_high = Expr::mix(
                Mix::Subtract,
                one(),
                Expr::gamma(below.clone(), 0.5),
                below.clone(),
            );
            let soft = Expr::plus(
                below.clone(),
                Expr::plus(Expr::times(low, d_low), Expr::times(high, d_high)),
            );
            return Expr::mix(Mix::Blend, coverage, below, soft);
        }
        // (1 - B + 2L) / (3 (1 + B)), fitted to every measured point.
        B::Divide => {
            let top = Expr::plus(
                Expr::one_minus(below.clone()),
                Expr::times(layer, Expr::scalar(2.)),
            );
            let bottom = Expr::times(
                Expr::plus(below.clone(), Expr::scalar(1.)),
                Expr::scalar(3.),
            );
            let d = Expr::mix(Mix::Divide, Expr::scalar(1.), top, bottom);
            return Expr::mix(Mix::Blend, coverage, below, d);
        }
        B::Normal => Mix::Blend,
        B::Add => Mix::Add,
        B::Difference => Mix::Difference,
        B::Multiply => Mix::Multiply,
        B::Screen => Mix::Screen,
        B::Overlay => Mix::Overlay,
        B::Lighten => Mix::Lighten,
        B::Darken => Mix::Darken,
        // Hard Light is Overlay with the two sides swapped.
        B::HardLight => {
            let hard = Expr::mix(Mix::Overlay, Expr::scalar(1.), layer, below.clone());
            return Expr::mix(Mix::Blend, coverage, below, hard);
        }
        // Normal-map blends: Normal for now (Q-12, ST-Q22).
        B::NormalMultiply | B::NormalMapBlend => Mix::Blend,
    };
    Expr::mix(m, coverage, below, layer)
}
