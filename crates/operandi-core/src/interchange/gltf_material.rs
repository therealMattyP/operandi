//! glTF export, stage 1: a shader tree surface (the renderer's Principled
//! inputs, `shader_eval`) as a glTF 2.0 material.
//!
//! An input is a constant, or a picture read through a mesh UV map times a
//! scale plus a bias (the same reading as the USD exporter's
//! UsdPreviewSurface inputs, `operandi-usd/src/materials.rs`). glTF reads
//! fixed channels (metallic from blue and roughness from green of one
//! picture, alpha from the base colour's alpha ...) and multiplies by a
//! factor, with no bias, so a picture that already fits is used as it is
//! and anything else is baked into a new PNG that does (`Bake`). Procedural
//! patterns, gradients and layered mixes are written as their average and
//! noted.
//!
//! The material channels follow the public glTF 2.0 specification and its
//! Khronos extensions; the order of decisions follows glTFKit's exporter
//! (MIT, © 2026 Leonard Billeke, ported to Rust; docs/DEPENDENCIES.md).
use crate::shader_eval::{Expr, ImageLookup, Input, Mix, Principled};
use crate::texture_locator::Tiling;
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// A picture read: one channel or all of them, times `scale` plus `bias`.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Read {
    pub image: u64,
    /// The UV map (`None` = the mesh's first).
    pub uv: Option<String>,
    pub repeat: [f64; 2],
    /// Degrees, as the locator stores it.
    pub rotation: f64,
    /// Added after both.
    pub offset: [f64; 2],
    pub wrap: Tiling,
    /// The alpha channel.
    pub alpha: bool,
    /// Some(k): only component k.
    pub component: Option<u8>,
    pub scale: [f64; 3],
    pub bias: [f64; 3],
}
impl Read {
    /// Whether two reads look up the same pixels.
    pub fn same_place(&self, other: &Read) -> bool {
        self.uv == other.uv
            && self.repeat == other.repeat
            && self.rotation == other.rotation
            && self.offset == other.offset
            && self.wrap == other.wrap
    }
    /// The channel a one-value read takes (0..3 = R, G, B, A).
    pub fn channel(&self) -> u8 {
        if self.alpha {
            3
        } else {
            self.component.unwrap_or(0)
        }
    }
}

/// An input's value.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Flat {
    Const([f64; 3]),
    Picture(Read),
}

/// The picture an expression reads, through channels and constant
/// scales (a layer's Brightness): what a layer blended by its own alpha
/// looks up.
fn lookup_of(e: &Expr) -> Option<&ImageLookup> {
    match e {
        Expr::ImageColor(l) => Some(l),
        Expr::Channel(inner, _) | Expr::Luma(inner) | Expr::Gamma(inner, _) => lookup_of(inner),
        Expr::Mix { fac, a, b, .. } if fac.constant().is_some() => {
            match (a.constant(), b.constant()) {
                (Some(_), None) => lookup_of(b),
                (None, Some(_)) => lookup_of(a),
                _ => None,
            }
        }
        _ => None,
    }
}

fn read_of(l: &ImageLookup, alpha: bool) -> Option<Read> {
    let read = l.vector.uv_read()?;
    // KHR_texture_transform has no second repeat after the turn.
    if read.stretch != [1.; 2] {
        return None;
    }
    Some(Read {
        image: l.image,
        uv: read.map,
        repeat: read.repeat,
        rotation: read.rotation,
        offset: read.offset,
        wrap: l.extension,
        alpha,
        component: None,
        scale: [1.; 3],
        bias: [0.; 3],
    })
}

/// An expression as a constant or one picture read; `None` when it is
/// neither (a pattern, a gradient, two pictures).
pub(super) fn flat(e: &Expr) -> Option<Flat> {
    match e {
        Expr::Const(c) => Some(Flat::Const(*c)),
        Expr::ImageColor(l) => read_of(l, false).map(Flat::Picture),
        Expr::ImageAlpha(l) => read_of(l, true).map(Flat::Picture),
        Expr::Channel(inner, k) => component(inner, *k),
        Expr::Luma(inner) => component(inner, 0),
        // A picture over what's below it, blended by its own alpha: the
        // picture (exact for opaque pictures).
        Expr::Mix {
            mode: Mix::Blend,
            fac,
            a,
            b,
        } if matches!(&**fac, Expr::ImageAlpha(x) if lookup_of(b) == Some(&**x))
            && a.constant().is_some() =>
        {
            flat(b)
        }
        Expr::Mix { mode, fac, a, b } => {
            let t = fac.constant()?[0].clamp(0., 1.);
            let (a, b) = (flat(a)?, flat(b)?);
            let affine = |v: Flat, s: [f64; 3], o: [f64; 3]| match v {
                Flat::Picture(mut r) => {
                    r.scale = [0, 1, 2].map(|i| r.scale[i] * s[i]);
                    r.bias = [0, 1, 2].map(|i| r.bias[i] * s[i] + o[i]);
                    Some(Flat::Picture(r))
                }
                Flat::Const(_) => None,
            };
            match (mode, a, b) {
                (_, Flat::Const(x), Flat::Const(y)) => {
                    Some(Flat::Const([0, 1, 2].map(|i| mode.apply(x[i], y[i], t))))
                }
                (Mix::Blend, Flat::Const(c), p) => affine(p, [t; 3], c.map(|c| c * (1. - t))),
                (Mix::Blend, p, Flat::Const(c)) => affine(p, [1. - t; 3], c.map(|c| c * t)),
                (Mix::Multiply, Flat::Const(c), p) => {
                    affine(p, c.map(|c| c * t), c.map(|c| c * (1. - t)))
                }
                (Mix::Multiply, p, Flat::Const(c)) => {
                    affine(p, [0, 1, 2].map(|i| 1. - t + t * c[i]), [0.; 3])
                }
                (Mix::Add, Flat::Const(c), p) => affine(p, [t; 3], c),
                (Mix::Add, p, Flat::Const(c)) => affine(p, [1.; 3], c.map(|c| c * t)),
                (Mix::Subtract, Flat::Const(c), p) => affine(p, [-t; 3], c),
                (Mix::Subtract, p, Flat::Const(c)) => affine(p, [1.; 3], c.map(|c| -c * t)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// A base colour with one channel of a picture multiplied over it (by
/// the picture's own alpha, or fully): the rest, and that channel's read.
/// A gamma on the channel (a data map read as colour) is left out: glTF's
/// occlusion is read as plain numbers.
fn split_occlusion(e: &Expr) -> Option<(&Expr, Read)> {
    let Expr::Mix {
        mode: Mix::Multiply,
        fac,
        a,
        b,
    } = e
    else {
        return None;
    };
    let mut over = &**b;
    if let Expr::Gamma(inner, _) = over {
        over = inner;
    }
    let Expr::Channel(img, k) = over else {
        return None;
    };
    let Expr::ImageColor(l) = &**img else {
        return None;
    };
    let full = fac.constant().is_some_and(|f| f[0] >= 1.)
        || matches!(&**fac, Expr::ImageAlpha(x) if **x == **l);
    if !full {
        return None;
    }
    let mut read = read_of(l, false)?;
    read.component = Some((*k).min(2));
    Some((a, read))
}

fn component(inner: &Expr, k: u8) -> Option<Flat> {
    match flat(inner)? {
        Flat::Picture(mut r) if !r.alpha && r.component.is_none() => {
            let i = usize::from(k.min(2));
            r.component = Some(k.min(2));
            r.scale = [r.scale[i]; 3];
            r.bias = [r.bias[i]; 3];
            Some(Flat::Picture(r))
        }
        grey @ Flat::Picture(Read {
            alpha: false,
            component: Some(_),
            ..
        }) => Some(grey),
        Flat::Const(c) => Some(Flat::Const([c[usize::from(k.min(2))]; 3])),
        _ => None,
    }
}

/// One channel of a baked picture.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Channel {
    Const(f64),
    /// The read's channel, times its scale plus its bias.
    Read(Read),
}

/// A picture to write: one that exists as it is, or one to bake.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Source {
    Image(u64),
    Bake(Box<[Channel; 4]>),
}

/// Where a material's pictures go (the writer's texture list).
pub(super) trait Textures {
    /// The glTF texture index for a picture read at `place`'s UVs, or
    /// `None` when it couldn't be written.
    fn texture(&mut self, source: Source, place: &Read) -> Option<usize>;
    /// The TEXCOORD set of a UV map on the mesh being written.
    fn texcoord(&self, uv: Option<&str>) -> usize;
}

/// What a material couldn't carry, for the export report.
#[derive(Default, Debug)]
pub(super) struct Notes {
    pub flattened: BTreeSet<String>,
    pub dropped: BTreeSet<&'static str>,
}
impl Notes {
    pub fn into_lines(self) -> Vec<String> {
        let mut out = Vec::new();
        if !self.flattened.is_empty() {
            let names: Vec<&str> = self.flattened.iter().map(String::as_str).collect();
            out.push(format!(
                "Procedural or layered textures written as plain values in {}",
                names.join(", ")
            ));
        }
        if !self.dropped.is_empty() {
            let names: Vec<&str> = self.dropped.iter().copied().collect();
            out.push(format!("Not in glTF materials: {}", names.join(", ")));
        }
        out
    }
}

fn get(p: &Principled, which: Input) -> Option<&Expr> {
    p.inputs.iter().find(|(i, _)| *i == which).map(|(_, e)| e)
}

/// An input as a constant or a read; patterns become their average.
fn value(p: &Principled, which: Input, default: [f64; 3], name: &str, notes: &mut Notes) -> Flat {
    value_of(get(p, which), default, name, notes)
}

fn value_of(e: Option<&Expr>, default: [f64; 3], name: &str, notes: &mut Notes) -> Flat {
    match e {
        None => Flat::Const(default),
        Some(e) => flat(e).unwrap_or_else(|| {
            notes.flattened.insert(name.to_owned());
            Flat::Const(average(e))
        }),
    }
}

/// An input that is no constant or picture, with every picture mid grey.
pub(super) fn average(e: &Expr) -> [f64; 3] {
    let [r, g, b, _] = {
        let v = e.eval(&|_, _| [0.5; 4]);
        [v[0], v[1], v[2], 1.]
    };
    [r, g, b]
}

/// A glTF textureInfo for a picture read at `place`.
fn info(t: usize, place: &Read, textures: &dyn Textures) -> Value {
    let mut i = json!({"index": t});
    let set = textures.texcoord(place.uv.as_deref());
    if set > 0 {
        i["texCoord"] = json!(set);
    }
    if let Some(tt) = texture_transform(place.repeat, place.rotation, place.offset) {
        i["extensions"] = json!({ "KHR_texture_transform": tt });
    }
    i
}

/// Repeat, Rotation (degrees) and what is added after them as
/// KHR_texture_transform, the inverse of the import's reading
/// (`gltf_scene::uv_transform`).
pub(super) fn texture_transform(repeat: [f64; 2], degrees: f64, moved: [f64; 2]) -> Option<Value> {
    if repeat == [1., 1.] && degrees == 0. && moved == [0., 0.] {
        return None;
    }
    let rotation = -degrees.to_radians();
    let (s, c) = rotation.sin_cos();
    // Import: u = ou − s·sv, v = 1 − (ov + c·sv); both `moved` here.
    let offset = [moved[0] + s * repeat[1], 1. - c * repeat[1] - moved[1]];
    let clean = |x: f64| if x.abs() < 1e-12 { 0. } else { x };
    let mut t = json!({"scale": repeat});
    if rotation != 0. {
        t["rotation"] = json!(rotation);
    }
    if offset.iter().any(|o| clean(*o) != 0.) {
        t["offset"] = json!(offset.map(clean));
    }
    Some(t)
}

/// A colour input: factor (and picture). Returns (factor, textureInfo).
fn colour(v: &Flat, gain: f64, textures: &mut dyn Textures) -> ([f64; 3], Option<Value>) {
    match v {
        Flat::Const(c) => (c.map(|c| c * gain), None),
        Flat::Picture(r) if r.component.is_none() && !r.alpha && r.bias == [0.; 3] => {
            match textures.texture(Source::Image(r.image), r) {
                Some(t) => (r.scale.map(|s| s * gain), Some(info(t, r, textures))),
                None => ([0.5 * gain; 3], None),
            }
        }
        Flat::Picture(r) => {
            // A grey from one channel, or a picture with an offset: baked.
            let chans = if r.component.is_some() || r.alpha {
                [0, 1, 2].map(|_| Channel::Read(r.clone()))
            } else {
                [0u8, 1, 2].map(|k| {
                    let mut one = r.clone();
                    one.component = Some(k);
                    one.scale = [r.scale[usize::from(k)]; 3];
                    one.bias = [r.bias[usize::from(k)]; 3];
                    Channel::Read(one)
                })
            };
            let [a, b, c] = chans;
            match textures.texture(Source::Bake(Box::new([a, b, c, Channel::Const(1.)])), r) {
                Some(t) => ([gain; 3], Some(info(t, r, textures))),
                None => ([0.5 * gain; 3], None),
            }
        }
    }
}

/// One-value inputs read from fixed channels of one glTF picture
/// (`slots`: (value, channel)). Returns the factors and the textureInfo.
fn packed(slots: &[(&Flat, u8)], textures: &mut dyn Textures) -> (Vec<f64>, Option<Value>) {
    let reads: Vec<&Read> = slots
        .iter()
        .filter_map(|(v, _)| match v {
            Flat::Picture(r) => Some(r),
            Flat::Const(_) => None,
        })
        .collect();
    let consts: Vec<f64> = slots
        .iter()
        .map(|(v, _)| match v {
            Flat::Const(c) => c[0],
            Flat::Picture(_) => 1.,
        })
        .collect();
    let Some(first) = reads.first().copied() else {
        return (consts, None);
    };
    // The picture as it is: every textured slot reads its own channel of
    // one picture with no bias, and every constant slot is 0 (a factor of
    // 0 hides whatever that channel holds).
    let fits = slots.iter().all(|(v, ch)| match v {
        Flat::Picture(r) => {
            r.image == first.image && r.same_place(first) && r.channel() == *ch && r.bias[0] == 0.
        }
        Flat::Const(c) => c[0] == 0.,
    });
    if fits && let Some(t) = textures.texture(Source::Image(first.image), first) {
        let factors = slots
            .iter()
            .map(|(v, _)| match v {
                Flat::Picture(r) => r.scale[0],
                Flat::Const(c) => c[0],
            })
            .collect();
        return (factors, Some(info(t, first, textures)));
    }
    let mut chans = [
        Channel::Const(1.),
        Channel::Const(1.),
        Channel::Const(1.),
        Channel::Const(1.),
    ];
    for (v, ch) in slots {
        chans[usize::from(*ch)] = match v {
            Flat::Picture(r) => Channel::Read(r.clone()),
            Flat::Const(c) => Channel::Const(c[0]),
        };
    }
    match textures.texture(Source::Bake(Box::new(chans)), first) {
        Some(t) => (vec![1.; slots.len()], Some(info(t, first, textures))),
        None => (
            slots
                .iter()
                .map(|(v, _)| match v {
                    Flat::Const(c) => c[0],
                    Flat::Picture(_) => 0.5,
                })
                .collect(),
            None,
        ),
    }
}

fn scalar(v: &Flat) -> Option<f64> {
    match v {
        Flat::Const(c) => Some(c[0]),
        Flat::Picture(_) => None,
    }
}

/// A surface as a glTF material named `name`; the extensions it uses are
/// added to `used`.
pub(super) fn material(
    p: &Principled,
    name: &str,
    textures: &mut dyn Textures,
    used: &mut BTreeSet<&'static str>,
    notes: &mut Notes,
) -> Value {
    let mut m = json!({"name": name});
    // An occlusion picture multiplied over the base colour (how a glTF
    // or texture set import layers it) goes back to glTF's own slot.
    let (base_expr, occlusion) = match get(p, Input::BaseColor) {
        Some(e) => match split_occlusion(e) {
            Some((rest, ao)) => (Some(rest), Some(ao)),
            None => (Some(e), None),
        },
        None => (None, None),
    };
    let base = value_of(base_expr, [0.8; 3], name, notes);
    let (base_factor, base_tex) = colour(&base, 1., textures);
    let metal = value(p, Input::Metallic, [0.; 3], name, notes);
    let rough = value(p, Input::Roughness, [0.5; 3], name, notes);
    let (mr, mr_tex) = packed(&[(&rough, 1), (&metal, 2)], textures);
    // Opacity: Alpha (a picture's alpha rides on the base colour's).
    let alpha = value(p, Input::Alpha, [1.; 3], name, notes);
    let mut alpha_factor = scalar(&alpha).unwrap_or(1.).clamp(0., 1.);
    let mut pbr = json!({
        "baseColorFactor": [base_factor[0], base_factor[1], base_factor[2], 1.0],
        "metallicFactor": mr[1].clamp(0., 1.),
        "roughnessFactor": mr[0].clamp(0., 1.),
    });
    let mut base_info = base_tex;
    if let Flat::Picture(a) = &alpha {
        // The base colour and alpha in one picture: as it is when the
        // alpha is the base colour picture's own, else baked together.
        let own = matches!(&base, Flat::Picture(b) if b.image == a.image && b.same_place(a) && b.component.is_none() && !b.alpha && b.bias == [0.; 3])
            && a.alpha
            && a.bias[0] == 0.;
        if own {
            alpha_factor = a.scale[0];
        } else {
            let rgb = |k: usize| match &base {
                Flat::Const(_) => Channel::Const(1.),
                Flat::Picture(b) => {
                    let mut one = b.clone();
                    if one.component.is_none() && !one.alpha {
                        one.component = Some(k as u8);
                        one.scale = [b.scale[k]; 3];
                        one.bias = [b.bias[k]; 3];
                    }
                    Channel::Read(one)
                }
            };
            let place = match &base {
                Flat::Picture(b) => b.clone(),
                Flat::Const(_) => a.clone(),
            };
            if let Some(t) = textures.texture(
                Source::Bake(Box::new([rgb(0), rgb(1), rgb(2), Channel::Read(a.clone())])),
                &place,
            ) {
                base_info = Some(info(t, &place, textures));
                if let Flat::Picture(_) = &base {
                    pbr["baseColorFactor"] = json!([1.0, 1.0, 1.0, 1.0]);
                }
                alpha_factor = 1.;
            }
        }
        m["alphaMode"] = json!("BLEND");
    } else if alpha_factor < 1. {
        m["alphaMode"] = json!("BLEND");
    }
    pbr["baseColorFactor"][3] = json!(alpha_factor);
    if let Some(t) = base_info {
        pbr["baseColorTexture"] = t;
    }
    if let Some(t) = mr_tex {
        pbr["metallicRoughnessTexture"] = t;
    }
    m["pbrMetallicRoughness"] = pbr;
    if let Some(ao) = occlusion {
        let (_, t) = packed(&[(&Flat::Picture(ao), 0)], textures);
        if let Some(t) = t {
            m["occlusionTexture"] = t;
        }
    }
    // Tangent-space normal map: a picture as it is.
    if let Some(n) = &p.normal_map {
        match flat(n) {
            Some(Flat::Picture(r)) if r.component.is_none() && !r.alpha => {
                if let Some(t) = textures.texture(Source::Image(r.image), &r) {
                    m["normalTexture"] = info(t, &r, textures);
                }
            }
            _ => {
                notes.dropped.insert("procedural normal maps");
            }
        }
    }
    // Emission: colour × strength; above 1 the strength goes to
    // KHR_materials_emissive_strength.
    let strength = match get(p, Input::EmissionStrength).map(flat) {
        None => 0.,
        Some(Some(Flat::Const(c))) => c[0].max(0.),
        Some(_) => {
            notes.flattened.insert(name.to_owned());
            1.
        }
    };
    if strength > 0. {
        let e = value(p, Input::EmissionColor, [0.; 3], name, notes);
        let (factor, tex) = colour(&e, strength, textures);
        let peak = factor.iter().copied().fold(0., f64::max);
        if peak > 0. || tex.is_some() {
            let (factor, extra) = if peak > 1. {
                (factor.map(|f| f / peak), peak)
            } else {
                (factor, 1.)
            };
            m["emissiveFactor"] = json!(factor);
            if let Some(t) = tex {
                m["emissiveTexture"] = t;
            }
            if extra > 1. {
                ext(
                    &mut m,
                    used,
                    "KHR_materials_emissive_strength",
                    json!({"emissiveStrength": extra}),
                );
            }
        }
    }
    if let Some(Flat::Const(ior)) = get(p, Input::Ior).and_then(flat)
        && (ior[0] - 1.5).abs() > 1e-6
    {
        ext(
            &mut m,
            used,
            "KHR_materials_ior",
            json!({"ior": ior[0].max(1.)}),
        );
    }
    // Specular IOR Level 0.5 is glTF's plain specular; Tint is its colour.
    let level = value(p, Input::SpecularIorLevel, [0.5; 3], name, notes);
    let tint = value(p, Input::SpecularTint, [1.; 3], name, notes);
    if level != Flat::Const([0.5; 3]) || tint != Flat::Const([1.; 3]) {
        let mut s = json!({});
        match &level {
            Flat::Const(c) => s["specularFactor"] = json!((2. * c[0]).clamp(0., 1.)),
            Flat::Picture(r) => {
                let mut r2 = r.clone();
                r2.scale = r.scale.map(|v| 2. * v);
                r2.bias = r.bias.map(|v| 2. * v);
                let (f, t) = packed(&[(&Flat::Picture(r2), 3)], textures);
                s["specularFactor"] = json!(f[0].clamp(0., 1.));
                if let Some(t) = t {
                    s["specularTexture"] = t;
                }
            }
        }
        let (c, t) = colour(&tint, 1., textures);
        s["specularColorFactor"] = json!(c);
        if let Some(t) = t {
            s["specularColorTexture"] = t;
        }
        ext(&mut m, used, "KHR_materials_specular", s);
    }
    // Transmission: the principled weight, or a see-through glass's
    // amount (with its absorption as a volume).
    let mut transmission = value(p, Input::TransmissionWeight, [0.; 3], name, notes);
    if let Some(see) = &p.see_through {
        match flat(&see.amount) {
            Some(v) if scalar(&transmission) == Some(0.) => transmission = v,
            _ => {}
        }
    }
    if scalar(&transmission) != Some(0.) {
        let (f, t) = packed(&[(&transmission, 0)], textures);
        let mut x = json!({"transmissionFactor": f[0].clamp(0., 1.)});
        if let Some(t) = t {
            x["transmissionTexture"] = t;
        }
        ext(&mut m, used, "KHR_materials_transmission", x);
        if !p.thin_walled
            && let Some((colour, density)) = p.absorption
            && density > 0.
        {
            ext(
                &mut m,
                used,
                "KHR_materials_volume",
                json!({"thicknessFactor": 1.0, "attenuationDistance": 1. / density, "attenuationColor": colour}),
            );
        }
    }
    // Clear coat.
    let coat = value(p, Input::CoatWeight, [0.; 3], name, notes);
    if scalar(&coat) != Some(0.) {
        let coat_rough = value(p, Input::CoatRoughness, [0.03; 3], name, notes);
        let (f, t) = packed(&[(&coat, 0)], textures);
        let (r, rt) = packed(&[(&coat_rough, 1)], textures);
        let mut x = json!({"clearcoatFactor": f[0].clamp(0., 1.), "clearcoatRoughnessFactor": r[0].clamp(0., 1.)});
        if let Some(t) = t {
            x["clearcoatTexture"] = t;
        }
        if let Some(t) = rt {
            x["clearcoatRoughnessTexture"] = t;
        }
        ext(&mut m, used, "KHR_materials_clearcoat", x);
    }
    // Sheen: weight × tint as glTF's sheen colour.
    let sheen = value(p, Input::SheenWeight, [0.; 3], name, notes);
    if let Some(w) = scalar(&sheen).filter(|w| *w > 0.) {
        let tint = match value(p, Input::SheenTint, [1.; 3], name, notes) {
            Flat::Const(c) => c,
            Flat::Picture(_) => {
                notes.flattened.insert(name.to_owned());
                [1.; 3]
            }
        };
        let rough = scalar(&value(p, Input::SheenRoughness, [0.5; 3], name, notes)).unwrap_or(0.5);
        ext(
            &mut m,
            used,
            "KHR_materials_sheen",
            json!({"sheenColorFactor": tint.map(|c| (c * w).clamp(0., 1.)), "sheenRoughnessFactor": rough.clamp(0., 1.)}),
        );
    } else if scalar(&sheen).is_none() {
        notes.dropped.insert("textured sheen");
    }
    // Thin film as iridescence (thickness in nanometres).
    if let Some(Flat::Const(t)) = get(p, Input::ThinFilmThickness).and_then(flat)
        && t[0] > 0.
    {
        let ior = scalar(&value(p, Input::ThinFilmIor, [1.33; 3], name, notes)).unwrap_or(1.33);
        ext(
            &mut m,
            used,
            "KHR_materials_iridescence",
            json!({"iridescenceFactor": 1.0, "iridescenceIor": ior, "iridescenceThicknessMinimum": t[0], "iridescenceThicknessMaximum": t[0]}),
        );
    }
    if let Some(Flat::Const(a)) = get(p, Input::Anisotropic).and_then(flat)
        && a[0] > 0.
    {
        ext(
            &mut m,
            used,
            "KHR_materials_anisotropy",
            json!({"anisotropyStrength": a[0].clamp(0., 1.)}),
        );
    }
    if get(p, Input::SubsurfaceWeight).is_some_and(|e| e.constant().is_none_or(|c| c[0] > 0.)) {
        notes.dropped.insert("subsurface");
    }
    if p.bump.is_some() {
        notes.dropped.insert("bump");
    }
    if p.displacement.is_some() {
        notes.dropped.insert("displacement");
    }
    m
}

fn ext(m: &mut Value, used: &mut BTreeSet<&'static str>, name: &'static str, value: Value) {
    if m.get("extensions").is_none() {
        m["extensions"] = json!({});
    }
    m["extensions"][name] = value;
    used.insert(name);
}
