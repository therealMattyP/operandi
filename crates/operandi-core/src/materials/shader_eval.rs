//! Evaluates the shader tree for one surface context, as a first step to
//! rendering it (shader tree hand-off v0.2, §8; slice ST-4).
//!
//! A *context* is what decides which layers apply to a polygon: its item
//! and its polygon tags. For a context the tree folds bottom to top into one
//! value per material channel. A value is an [`Expr`]: a constant, an image
//! lookup, or a mix of two values. Constants fold as they are built, so a
//! tree of plain materials and Constant textures gives plain numbers; image
//! maps keep a small expression the renderer turns into nodes.
//!
//! The renderer then reads the result through [`Principled`], the inputs of
//! Cycles' principled surface. How Operandi's channels map onto those inputs
//! is our own choice (provisional, see `PRINCIPLED` notes below).
use crate::shader_tree::{
    BlendMode, Filtering, GroupMask, ImageAlpha, ImageSettings, ItemMask, MaterialChannels, NodeId,
    NodeKind, Scope, ShaderChannels, ShaderTree, ShadingModel, Swizzle, TagMask, TagType,
    TextureEffect, TextureLayer, TextureSource, TwoZone,
};
use crate::texture_locator::{LocatorFrame, Tiling};

/// Material channels the evaluator folds, in a fixed order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Ch {
    DiffuseColor,
    DiffuseAmount,
    DiffuseRoughness,
    SpecularColor,
    SpecularAmount,
    Fresnel,
    Roughness,
    Anisotropy,
    ReflectionColor,
    ReflectionAmount,
    ClearcoatAmount,
    ClearcoatRoughness,
    Metallic,
    Sheen,
    SheenTint,
    SpecularTint,
    Flatness,
    TransparentColor,
    TransparentAmount,
    RefractiveIndex,
    RefractionRoughness,
    Dissolve,
    SubsurfaceColor,
    SubsurfaceAmount,
    SubsurfaceDistance,
    LuminousColor,
    LuminousIntensity,
    ReflectionFresnel,
    BumpAmplitude,
    DisplacementDistance,
    ClearcoatBump,
    /// The folded bump height (texture layers only; flat 0 to start).
    Bump,
    /// The folded displacement value, before the clamp to ±1.
    Displacement,
    /// The folded tangent-space normal colour; flat (0.5, 0.5, 1) to start.
    NormalMap,
    /// The folded Stencil value (cut-out effects v1): above 50 % the
    /// surface is gone. Materials start it at 0.
    Stencil,
    /// RGBA layers' cut-out: 1 where the image's alpha is below 50 %.
    RgbaCut,
    /// Driver A–D (gradient family §2): hidden channels only texture
    /// layers fold into, read by Gradients; 0 to start.
    DriverA,
    DriverB,
    DriverC,
    DriverD,
    /// Material extras (group extras §3): Absorption Distance (metres),
    /// Subsurface Phase (raw 0..1) and Rounded Edge Width (metres).
    AbsorptionDistance,
    SubsurfacePhase,
    RoundedEdge,
    /// The OpenPBR slots of native v41 (OPM-02, `OpenPbrChannels`).
    CoatColor,
    CoatIor,
    FuzzColor,
    FuzzRoughness,
    ThinFilmWeight,
    /// Micrometres.
    ThinFilmThickness,
    ThinFilmIor,
    /// Dispersion scale (Material "Dispersion", 0..1).
    Dispersion,
    DispersionAbbe,
    TransmissionScatter,
    ScatterAnisotropy,
    SubsurfaceAlbedo,
}
impl Ch {
    pub const ALL: [Ch; 55] = {
        use Ch::*;
        [
            DiffuseColor,
            DiffuseAmount,
            DiffuseRoughness,
            SpecularColor,
            SpecularAmount,
            Fresnel,
            Roughness,
            Anisotropy,
            ReflectionColor,
            ReflectionAmount,
            ClearcoatAmount,
            ClearcoatRoughness,
            Metallic,
            Sheen,
            SheenTint,
            SpecularTint,
            Flatness,
            TransparentColor,
            TransparentAmount,
            RefractiveIndex,
            RefractionRoughness,
            Dissolve,
            SubsurfaceColor,
            SubsurfaceAmount,
            SubsurfaceDistance,
            LuminousColor,
            LuminousIntensity,
            ReflectionFresnel,
            BumpAmplitude,
            DisplacementDistance,
            ClearcoatBump,
            Bump,
            Displacement,
            NormalMap,
            Stencil,
            RgbaCut,
            DriverA,
            DriverB,
            DriverC,
            DriverD,
            AbsorptionDistance,
            SubsurfacePhase,
            RoundedEdge,
            CoatColor,
            CoatIor,
            FuzzColor,
            FuzzRoughness,
            ThinFilmWeight,
            ThinFilmThickness,
            ThinFilmIor,
            Dispersion,
            DispersionAbbe,
            TransmissionScatter,
            ScatterAnisotropy,
            SubsurfaceAlbedo,
        ]
    };
    /// Channels only texture layers drive: a Material layer has no value
    /// of its own there, so it leaves what is below untouched (G-07).
    pub fn is_texture_only(self) -> bool {
        matches!(
            self,
            Ch::Bump
                | Ch::Displacement
                | Ch::NormalMap
                | Ch::DriverA
                | Ch::DriverB
                | Ch::DriverC
                | Ch::DriverD
        )
    }
    /// Whether a surface shows it: not a hidden Driver (gradient family §2).
    pub fn shows(self) -> bool {
        !matches!(self, Ch::DriverA | Ch::DriverB | Ch::DriverC | Ch::DriverD)
    }
    pub fn is_color(self) -> bool {
        use Ch::*;
        matches!(
            self,
            DiffuseColor
                | SpecularColor
                | ReflectionColor
                | TransparentColor
                | SubsurfaceColor
                | LuminousColor
                | NormalMap
                | CoatColor
                | FuzzColor
                | TransmissionScatter
                | SubsurfaceAlbedo
        )
    }
    /// The channel a texture effect drives, `None` for effects this first
    /// version doesn't render (drivers, stencil, vector displacement...).
    pub fn of_effect(effect: TextureEffect) -> Option<Ch> {
        use TextureEffect as E;
        Some(match effect {
            E::DiffuseColor => Ch::DiffuseColor,
            E::DiffuseAmount => Ch::DiffuseAmount,
            E::DiffuseRoughness => Ch::DiffuseRoughness,
            E::SpecularColor => Ch::SpecularColor,
            E::SpecularAmount => Ch::SpecularAmount,
            E::SpecularFresnel => Ch::Fresnel,
            E::ReflectionColor => Ch::ReflectionColor,
            E::ReflectionAmount => Ch::ReflectionAmount,
            E::ReflectionFresnel => Ch::ReflectionFresnel,
            E::Roughness => Ch::Roughness,
            E::ClearcoatAmount => Ch::ClearcoatAmount,
            E::TransparentColor => Ch::TransparentColor,
            E::TransparentAmount => Ch::TransparentAmount,
            E::RefractionRoughness => Ch::RefractionRoughness,
            E::SubsurfaceColor => Ch::SubsurfaceColor,
            E::SubsurfaceAmount => Ch::SubsurfaceAmount,
            E::LuminousColor => Ch::LuminousColor,
            E::LuminousAmount => Ch::LuminousIntensity,
            E::Dissolve => Ch::Dissolve,
            E::Flatness => Ch::Flatness,
            E::Metallic => Ch::Metallic,
            E::Sheen => Ch::Sheen,
            E::SheenTint => Ch::SheenTint,
            E::SpecularTint => Ch::SpecularTint,
            E::Bump => Ch::Bump,
            E::Displacement => Ch::Displacement,
            E::Normal => Ch::NormalMap,
            E::Stencil => Ch::Stencil,
            E::DriverA => Ch::DriverA,
            E::DriverB => Ch::DriverB,
            E::DriverC => Ch::DriverC,
            E::DriverD => Ch::DriverD,
            _ => return None,
        })
    }
}

/// A Material layer's own value for a channel.
pub fn material_value(m: &MaterialChannels, ch: Ch) -> [f64; 3] {
    let s = |v: f64| [v; 3];
    match ch {
        Ch::DiffuseColor => m.diffuse_color,
        Ch::DiffuseAmount => s(m.diffuse_amount),
        Ch::DiffuseRoughness => s(m.diffuse_roughness),
        Ch::SpecularColor => m.specular_color,
        Ch::SpecularAmount => s(m.specular_amount),
        Ch::Fresnel => s(m.fresnel),
        Ch::Roughness => s(m.roughness),
        Ch::Anisotropy => s(m.anisotropy),
        Ch::ReflectionColor => m.reflection_color,
        Ch::ReflectionAmount => s(m.reflection_amount),
        Ch::ClearcoatAmount => s(m.clearcoat_amount),
        Ch::ClearcoatRoughness => s(m.clearcoat_roughness),
        Ch::Metallic => s(m.metallic),
        Ch::Sheen => s(m.sheen),
        Ch::SheenTint => s(m.sheen_tint),
        Ch::SpecularTint => s(m.specular_tint),
        Ch::Flatness => s(m.flatness),
        Ch::TransparentColor => m.transparent_color,
        Ch::TransparentAmount => s(m.transparent_amount),
        Ch::RefractiveIndex => s(m.refractive_index),
        Ch::RefractionRoughness => s(m.refraction_roughness),
        Ch::Dissolve => s(m.dissolve),
        Ch::SubsurfaceColor => m.subsurface_color,
        Ch::SubsurfaceAmount => s(m.subsurface_amount),
        Ch::SubsurfaceDistance => s(m.subsurface_distance),
        Ch::AbsorptionDistance => s(m.absorption_distance),
        Ch::SubsurfacePhase => s(m.more.subsurface_phase),
        Ch::RoundedEdge => s(m.more.rounded_edge_width),
        Ch::CoatColor => m.openpbr.coat_color,
        Ch::CoatIor => s(m.openpbr.coat_ior),
        Ch::FuzzColor => m.openpbr.fuzz_color,
        Ch::FuzzRoughness => s(m.openpbr.fuzz_roughness),
        Ch::ThinFilmWeight => s(m.openpbr.thin_film_weight),
        Ch::ThinFilmThickness => s(m.openpbr.thin_film_thickness),
        Ch::ThinFilmIor => s(m.openpbr.thin_film_ior),
        Ch::Dispersion => s(m.more.dispersion),
        Ch::DispersionAbbe => s(m.openpbr.dispersion_abbe_number),
        Ch::TransmissionScatter => m.openpbr.transmission_scatter,
        Ch::ScatterAnisotropy => s(m.openpbr.transmission_scatter_anisotropy),
        Ch::SubsurfaceAlbedo => m.openpbr.subsurface_albedo,
        Ch::LuminousColor => m.luminous_color,
        Ch::LuminousIntensity => s(m.luminous_intensity),
        Ch::ReflectionFresnel => s(m.reflection_fresnel),
        Ch::BumpAmplitude => s(m.bump_amplitude),
        Ch::DisplacementDistance => s(m.displacement_distance),
        Ch::ClearcoatBump => s(m.clearcoat_bump),
        Ch::Bump
        | Ch::Displacement
        | Ch::Stencil
        | Ch::RgbaCut
        | Ch::DriverA
        | Ch::DriverB
        | Ch::DriverC
        | Ch::DriverD => s(0.),
        Ch::NormalMap => FLAT_NORMAL,
    }
}

/// How steeply [`Expr::step_above`] rises past its edge.
const STEP_SLOPE: f64 = 1e6;

/// A tangent-space normal colour that leaves the surface normal as it is.
pub const FLAT_NORMAL: [f64; 3] = [0.5, 0.5, 1.];

/// The renderer's mix operations (Cycles' Mix Color modes). Every one is
/// `lerp(a, f(a, b), fac)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mix {
    Blend,
    Add,
    Multiply,
    Subtract,
    Screen,
    Divide,
    Difference,
    Darken,
    Lighten,
    Overlay,
    Dodge,
    Burn,
    SoftLight,
}
impl Mix {
    /// Cycles' own `NodeMix` number for this mode.
    pub fn cycles_code(self) -> u32 {
        match self {
            Mix::Blend => 0,
            Mix::Add => 1,
            Mix::Multiply => 2,
            Mix::Subtract => 3,
            Mix::Screen => 4,
            Mix::Divide => 5,
            Mix::Difference => 6,
            Mix::Darken => 7,
            Mix::Lighten => 8,
            Mix::Overlay => 9,
            Mix::Dodge => 10,
            Mix::Burn => 11,
            Mix::SoftLight => 16,
        }
    }
    /// One component, the same sums Cycles' Mix Color node does.
    pub fn apply(self, a: f64, b: f64, t: f64) -> f64 {
        let t = t.clamp(0., 1.);
        let lerp = |x: f64| a + (x - a) * t;
        match self {
            Mix::Blend => lerp(b),
            Mix::Add => a + t * b,
            Mix::Multiply => a * (1. - t + t * b),
            Mix::Subtract => a - t * b,
            Mix::Screen => 1. - (1. - t + t * (1. - b)) * (1. - a),
            Mix::Divide => {
                if b != 0. {
                    a * (1. - t) + t * a / b
                } else {
                    a
                }
            }
            Mix::Difference => lerp((a - b).abs()),
            Mix::Darken => lerp(a.min(b)),
            Mix::Lighten => lerp(a.max(b)),
            Mix::Overlay => {
                if a < 0.5 {
                    a * (1. - t + 2. * t * b)
                } else {
                    1. - (1. - t + 2. * t * (1. - b)) * (1. - a)
                }
            }
            Mix::Dodge => {
                if a == 0. {
                    a
                } else {
                    let tmp = 1. - t * b;
                    if tmp <= 0. { 1. } else { (a / tmp).min(1.) }
                }
            }
            Mix::Burn => {
                let tmp = 1. - t + t * b;
                if tmp <= 0. {
                    0.
                } else {
                    (1. - (1. - a) / tmp).clamp(0., 1.)
                }
            }
            Mix::SoftLight => {
                let screen = 1. - (1. - b) * (1. - a);
                lerp((1. - a) * b * a + a * screen)
            }
        }
    }
}

/// Where an image is read: the image, its filtering, the coordinate vector
/// (an [`Expr`] giving u, v) and what the image does outside 0..1.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageLookup {
    /// `Scene::images` id.
    pub image: u64,
    pub filtering: Filtering,
    pub vector: Expr,
    /// The renderer's image extension: Repeat, Mirror, Edge (extend) or
    /// Reset (clip: transparent black outside).
    pub extension: Tiling,
}
impl ImageLookup {
    /// The mesh's first UV map, repeated: how every image read before
    /// Texture Locators.
    pub fn uv(image: u64, filtering: Filtering) -> Self {
        Self {
            image,
            filtering,
            vector: Expr::mesh_uv(None, [1., 1.], 0.),
            extension: Tiling::Repeat,
        }
    }
}

/// A procedural pattern read at a coordinate vector; 2D patterns use the
/// plane perpendicular to `axis`.
#[derive(Clone, Debug, PartialEq)]
pub struct PatternLookup {
    pub pattern: crate::procedural::Pattern,
    pub axis: u8,
    pub vector: Expr,
}

/// How a projection face is weighted (`Expr::FaceWeight`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FaceKind {
    /// Box: faces 0..6 are +X, +Y, +Z, -X, -Y, -Z; 1 on the face the
    /// normal points out of most, else 0.
    Signed,
    /// Cubic: faces 0..3 are X, Y, Z; 1 for the largest normal component.
    Dominant,
    /// Triplanar: |n_face|^k / Σ |n_i|^k.
    Power(f64),
}

/// The dominant axis of a normal: X on ties with Y or Z, Y on ties with Z.
pub fn dominant_axis(n: [f64; 3]) -> usize {
    let a = n.map(f64::abs);
    if a[0] >= a[1] && a[0] >= a[2] {
        0
    } else if a[1] >= a[2] {
        1
    } else {
        2
    }
}

/// A face weight (see [`FaceKind`]).
pub fn face_weight(n: [f64; 3], face: u8, kind: FaceKind) -> f64 {
    let face = usize::from(face);
    match kind {
        FaceKind::Signed => {
            let axis = face % 3;
            let positive = face < 3;
            let on = dominant_axis(n) == axis && (n[axis] >= 0.) == positive;
            if on { 1. } else { 0. }
        }
        FaceKind::Dominant => {
            if dominant_axis(n) == face {
                1.
            } else {
                0.
            }
        }
        FaceKind::Power(k) => {
            let w = n.map(|c| c.abs().powf(k));
            let total: f64 = w.iter().sum();
            if total > 0. {
                w[face.min(2)] / total
            } else {
                1. / 3.
            }
        }
    }
}

/// Falloff opacity at locator-space point `l` (spec §6): linear from 1 at
/// the centre to 0 at |L| = 1 / f per axis (f = 0 is off).
pub fn falloff(kind: crate::texture_locator::FalloffType, f: [f64; 3], l: [f64; 3]) -> f64 {
    use crate::texture_locator::FalloffType as F;
    let d = [0, 1, 2].map(|i| (l[i] * f[i]).abs());
    let reach = match kind {
        F::Cubic => d[0].max(d[1]).max(d[2]),
        F::Spherical => (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt(),
        F::LinearX => d[0],
        F::LinearY => d[1],
        F::LinearZ => d[2],
    };
    (1. - reach).clamp(0., 1.)
}

/// Whether a falloff type with amounts `f` fades anything.
pub fn falloff_on(kind: crate::texture_locator::FalloffType, f: [f64; 3]) -> bool {
    use crate::texture_locator::FalloffType as F;
    match kind {
        F::Cubic | F::Spherical => f.iter().any(|&v| v > 0.),
        F::LinearX => f[0] > 0.,
        F::LinearY => f[1] > 0.,
        F::LinearZ => f[2] > 0.,
    }
}

/// Cylindrical / Spherical raw coordinates (u0, v0) of a locator point:
/// the angle runs from the next axis toward the one after (axis Y: from
/// +Z toward +X).
pub fn wrap_coords(axis: u8, l: [f64; 3], spherical: bool) -> [f64; 2] {
    let axis = usize::from(axis.min(2));
    let (from, toward) = ((axis + 1) % 3, (axis + 2) % 3);
    let u0 = l[toward].atan2(l[from]) / std::f64::consts::TAU;
    let v0 = if spherical {
        l[axis].atan2(l[from].hypot(l[toward])) / std::f64::consts::PI
    } else {
        l[axis]
    };
    [u0, v0]
}

/// Light Probe raw coordinates (u, v) in 0..1 of a locator point (TL-Q31,
/// provisional): the direction from the locator's centre read off a
/// mirror-ball photo exactly as an environment Light Probe reads it
/// (`environment::environment_probe_uv`, through `pole_frame`): the
/// Projection Axis is the picture's up, the ball's centre reflects the axis
/// after it (Y: +Z) and its rim the opposite way. v runs up the picture
/// (image UV convention), so v = 1 − the environment's top-down v.
pub fn probe_coords(axis: u8, l: [f64; 3]) -> [f64; 2] {
    // Image frame (`pole_frame`): right, up (the axis), toward the viewer.
    let a = usize::from(axis.min(2));
    let (r, u, z) = ((a + 2) % 3, a, (a + 1) % 3);
    let len = (l[0] * l[0] + l[1] * l[1] + l[2] * l[2]).sqrt();
    if len <= 0. {
        return [0.5, 0.5];
    }
    let d = [l[r] / len, l[u] / len, l[z] / len + 1.];
    let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if n <= 1e-12 {
        // Straight away from the viewer: the rim.
        return [0.5, 0.];
    }
    [0.5 + 0.5 * d[0] / n, 0.5 + 0.5 * d[1] / n]
}

/// `Expr::HsvVary`, as the renderer's Hue/Saturation/Value node does it.
pub fn hsv_vary(c: [f64; 3], r: [f64; 3], a: [f64; 3]) -> [f64; 3] {
    if a == [0.; 3] {
        return c;
    }
    let (h, s, v) = rgb_to_hsv(c);
    let h = {
        let x = h + a[1] * (r[1] - 0.5);
        x - x.floor()
    };
    let s = (s * (1. - a[2] * r[2])).clamp(0., 1.);
    let v = (v * (1. - a[0] * r[0])).max(0.);
    hsv_to_rgb(h, s, v)
}

fn rgb_to_hsv(c: [f64; 3]) -> (f64, f64, f64) {
    let max = c[0].max(c[1]).max(c[2]);
    let min = c[0].min(c[1]).min(c[2]);
    let d = max - min;
    let s = if max > 0. { d / max } else { 0. };
    let h = if d <= 0. {
        0.
    } else if max == c[0] {
        ((c[1] - c[2]) / d).rem_euclid(6.) / 6.
    } else if max == c[1] {
        ((c[2] - c[0]) / d + 2.) / 6.
    } else {
        ((c[0] - c[1]) / d + 4.) / 6.
    };
    (h, s, max)
}

fn hsv_to_rgb(h: f64, s: f64, v: f64) -> [f64; 3] {
    let h6 = (h - h.floor()) * 6.;
    let i = h6.floor();
    let f = h6 - i;
    let (p, q, t) = (v * (1. - s), v * (1. - s * f), v * (1. - s * (1. - f)));
    match i as i64 % 6 {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

/// One shading point, for [`Expr::eval_at`]: its world position and the
/// mesh UVs there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShadingPoint {
    pub position: [f64; 3],
    pub uv: [f64; 2],
    /// The world surface normal (Cubic, Box, Triplanar, Front Culling).
    pub normal: [f64; 3],
}

/// One channel's value. Scalars carry the same number in all three slots;
/// coordinate vectors (Locator, Planar, MeshUv, Tile) carry x, y, z.
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Const([f64; 3]),
    /// The colour of a scene image at a lookup.
    ImageColor(Box<ImageLookup>),
    /// That image's alpha.
    ImageAlpha(Box<ImageLookup>),
    /// The shading point in a Texture Locator's space: `xform` (row-major
    /// 3×4) applied to the world position.
    Locator(Box<[f64; 12]>),
    /// Planar coordinates of a locator-space vector `of` (spec §4):
    /// ((in-plane coordinate + `centre`) × `repeat`) per axis, depth 0.
    Planar {
        of: Box<Expr>,
        axis: u8,
        centre: f64,
        repeat: [f64; 2],
        /// Bit 0 mirrors the in-plane u, bit 1 v (before centring): Box's
        /// negative faces, Front Culling's flips.
        mirror: u8,
    },
    /// Cylindrical (or Spherical) coordinates of a locator-space vector
    /// (spec §4): u0 = angle / 360° around `axis`, v0 = L along it
    /// (Spherical: latitude / 180°); out = ((u0, v0) + centre) × repeat.
    Wrap {
        of: Box<Expr>,
        axis: u8,
        spherical: bool,
        centre: f64,
        repeat: [f64; 2],
    },
    /// Light Probe coordinates of a locator-space vector (TL-Q31): the
    /// mirror-ball picture's (u, v) for the direction from the locator's
    /// centre, the Projection Axis toward the viewer of the ball
    /// (`probe_coords`), × `repeat`; depth 0.
    Probe {
        of: Box<Expr>,
        axis: u8,
        repeat: [f64; 2],
    },
    /// The world normal through a 3×3 matrix (row-major), normalised.
    Normal(Box<[f64; 9]>),
    /// A projection face's weight from a normal vector.
    FaceWeight {
        normal: Box<Expr>,
        face: u8,
        kind: FaceKind,
    },
    /// 1 where the normal's `axis` component is > 0 (the face looks toward
    /// the projection), else 0.
    Facing(Box<Expr>, u8),
    /// Falloff opacity (spec §6) of a locator-space point.
    Falloff {
        of: Box<Expr>,
        kind: crate::texture_locator::FalloffType,
        amount: [f64; 3],
    },
    /// The mesh's UVs (`map`, else its first map) × `repeat`, then rotated
    /// `rotation` degrees about (0, 0); depth 0.
    MeshUv {
        map: Option<String>,
        repeat: [f64; 2],
        rotation: f64,
    },
    /// A coordinate vector tiled per axis (Reset leaves the axis as it is).
    Tile(Box<Expr>, [Tiling; 2]),
    /// 1 where a coordinate vector lies in 0..1 on every clipped axis, else
    /// 0: the coverage of a Reset tile.
    Inside(Box<Expr>, [bool; 2]),
    /// A procedural pattern's value t (0..1) at a coordinate vector
    /// (procedural.rs).
    Pattern(Box<PatternLookup>),
    /// Perlin bias then gain of a value in 0..1 (`TwoZone::bias`/`gain`).
    BiasGain(Box<Expr>, f64, f64),
    /// Three random numbers (value, hue, saturation) for the pattern cell
    /// at a coordinate vector (`Pattern::cell_random`).
    CellRandom(Box<PatternLookup>),
    /// A colour's brightness, hue and saturation varied by random numbers
    /// `random` (value, hue, saturation) by up to `amounts` (the same
    /// order): value × (1 − a·r), hue + a·(r − ½), saturation × (1 − a·r).
    HsvVary {
        color: Box<Expr>,
        random: Box<Expr>,
        amounts: [f64; 3],
    },
    /// Luminance of a colour, for scalar channels driven by an image.
    Luma(Box<Expr>),
    /// One component (0 red, 1 green, 2 blue) of a colour, as a grey.
    Channel(Box<Expr>, u8),
    /// Each component raised to a power (Cycles' Gamma node: components
    /// at or below 0 stay as they are).
    Gamma(Box<Expr>, f64),
    Mix {
        mode: Mix,
        fac: Box<Expr>,
        a: Box<Expr>,
        b: Box<Expr>,
    },
    /// A value of the shading point's geometry (gradient inputs).
    Geometry(GeometryInput),
    /// Metres from the shading point to a world position.
    DistanceTo([f64; 3]),
    /// Degrees between the shading normal and the direction to a world
    /// position: 0 facing it, 180 facing away (Locator Incidence).
    LocatorIncidence([f64; 3]),
    /// The colour in HSV: hue × `hue_scale` + `hue_shift` degrees (wrapped),
    /// saturation × `saturation_scale` (clamped), value kept (Process).
    Hsv {
        of: Box<Expr>,
        hue_scale: f64,
        hue_shift: f64,
        saturation_scale: f64,
    },
    /// The fraction of `rays` from the point that escape within `distance`
    /// metres (1 = open); fired into the surface with `inside`, against the
    /// same object only with `same_surface` (Occlusion texture).
    Occlusion {
        rays: u32,
        distance: f64,
        same_surface: bool,
        inside: bool,
        /// Which way the rays' hemisphere faces (Occlusion Type, PQ-5).
        toward: AoToward,
    },
    /// A per-corner RGBA attribute the renderer exports for the mesh
    /// (vertex_map_texture.rs): its colour, or with `alpha` its alpha.
    Attribute {
        name: String,
        alpha: bool,
    },
    /// A Gradient curve (gradient.rs) sampled `stops` times evenly from
    /// input `lo` to `hi`, read at `input` (held at the ends): its colour,
    /// or with `alpha` its alpha as a grey.
    Ramp {
        input: Box<Expr>,
        lo: f64,
        hi: f64,
        stops: std::sync::Arc<Vec<[f64; 4]>>,
        alpha: bool,
    },
    /// How strong the nearest of some soft dots in space is (0..1) at a
    /// world position (Stitch Holes, STM-14).
    Dots {
        of: Box<Expr>,
        field: std::sync::Arc<crate::materials::dot_field::DotField>,
    },
    /// A Cycles node sum the tree itself never makes (a graph layer's Math,
    /// Noise texture...: `shader_func`, MaterialX stage 5).
    Func(Box<FuncCall>),
    /// A free node's output driving a channel (node editing, NE-03;
    /// node_view.rs): renders through its MaterialX nodes, draws through
    /// their lowered expression.
    Nodes(std::sync::Arc<crate::node_view::NodeOut>),
}

/// A [`shader_func::Func`](crate::shader_func::Func) with its arguments.
#[derive(Clone, Debug, PartialEq)]
pub struct FuncCall {
    pub func: crate::shader_func::Func,
    pub args: Vec<Expr>,
}
impl Expr {
    /// `func` of `args`, folded to a constant when every argument is one.
    pub fn func(func: crate::shader_func::Func, args: Vec<Expr>) -> Expr {
        let consts: Option<Vec<[f64; 3]>> = args.iter().map(Expr::constant).collect();
        if let Some(c) = consts {
            return Expr::Const(func.eval(&c));
        }
        Expr::Func(Box::new(FuncCall { func, args }))
    }
}

/// The direction an Occlusion texture's ray hemisphere faces (PQ-5,
/// provisional): the surface normal; world up (Up); halfway between the
/// normal and straight down (Down Slope); the view's mirror direction
/// (Reflection).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AoToward {
    #[default]
    Normal,
    Up,
    DownSlope,
    Reflection,
}
impl AoToward {
    /// `OC_AO_*` in the C bridge (mode bits 2-3).
    pub fn code(self) -> u32 {
        match self {
            AoToward::Normal => 0,
            AoToward::Up => 1,
            AoToward::DownSlope => 2,
            AoToward::Reflection => 3,
        }
    }
}

/// SH-2 (shader-tree-complete, provisional): a Shader whose Effect isn't
/// Full Shading makes its surfaces render only that part of their light,
/// by switching the other parts of the principled surface off. Diffuse:
/// no reflections (metal, gloss, coat), emission or see-through part.
/// Specular and Reflection (both Cycles' glossy light, RO-Q01): the base
/// colour kept only where metallic, no sheen, subsurface, emission or
/// see-through part. Transparent: only the see-through part. Subsurface:
/// no reflections, sheen, emission or see-through part (the share
/// Subsurface Amount leaves stays diffuse). Luminous: only the emission.
/// Fog: the surface black (fog still lies over it). Alpha and cut-outs
/// stay as they are.
fn shader_effect_only(
    effect: crate::shader_tree::ShaderEffect,
    inputs: &mut [(Input, Expr)],
    see_through: Option<SeeThrough>,
) -> Option<SeeThrough> {
    use crate::shader_tree::ShaderEffect as E;
    use Input::*;
    let off: &[Input] = match effect {
        E::FullShading => return see_through,
        E::DiffuseShading => &[Metallic, SpecularIorLevel, CoatWeight, EmissionStrength],
        E::SpecularShading | E::ReflectionShading => {
            &[SheenWeight, SubsurfaceWeight, EmissionStrength]
        }
        E::TransparentShading | E::LuminousShading | E::FogShading => &[
            BaseColor,
            Metallic,
            SpecularIorLevel,
            CoatWeight,
            SheenWeight,
            SubsurfaceWeight,
        ],
        E::SubsurfaceShading => &[
            Metallic,
            SpecularIorLevel,
            CoatWeight,
            SheenWeight,
            EmissionStrength,
        ],
    };
    let metallic = inputs
        .iter()
        .find(|(i, _)| *i == Metallic)
        .map(|(_, e)| e.clone());
    for (input, value) in inputs.iter_mut() {
        if off.contains(input) {
            *value = Expr::scalar(0.);
        } else if *input == BaseColor && matches!(effect, E::SpecularShading | E::ReflectionShading)
        {
            *value = Expr::times(value.clone(), metallic.clone().unwrap_or(Expr::scalar(0.)));
        }
    }
    if matches!(effect, E::LuminousShading) {
        // Emission is all there is; Fog and Transparent drop it too.
    } else if matches!(effect, E::FogShading | E::TransparentShading) {
        for (input, value) in inputs.iter_mut() {
            if *input == EmissionStrength {
                *value = Expr::scalar(0.);
            }
        }
    }
    match effect {
        E::TransparentShading => see_through,
        _ => None,
    }
}

/// Shading-point values a Gradient reads (gradient family §1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeometryInput {
    /// Degrees between the shading normal and the direction to the
    /// viewer: 0 facing it, 90 edge-on.
    Incidence,
    /// Degrees between the shading normal and +Y: 0 facing up, 180 down
    /// (GQ-2).
    Slope,
    /// Straight-line metres from the camera.
    CameraDistance,
    /// 1 on a polygon's back side, else 0.
    BackFacing,
    /// Across the render frame: 0 at the left edge, 1 at the right
    /// (provisional range, GR-Q07).
    ScreenX,
    /// Up the render frame: 0 at the bottom edge, 1 at the top.
    ScreenY,
    /// From the frame's centre (0) to its corners (1): the distance in
    /// pixels over half the frame's diagonal.
    ScreenR,
    /// The rendered object's random number, 0..1: each Instancer copy has
    /// its own, an ordinary mesh 0 (Variation Texture, Particle; RP2-Q12).
    ObjectRandom,
}
impl GeometryInput {
    /// `OC_GEOMETRY_*` in the C bridge.
    pub fn code(self) -> u32 {
        match self {
            GeometryInput::Incidence => 0,
            GeometryInput::Slope => 1,
            GeometryInput::CameraDistance => 2,
            GeometryInput::BackFacing => 3,
            GeometryInput::ScreenX => 4,
            GeometryInput::ScreenY => 5,
            GeometryInput::ScreenR => 6,
            GeometryInput::ObjectRandom => 7,
        }
    }
}

/// A ramp table read at `x` between `lo` and `hi` (linear between stops).
pub fn ramp_at(stops: &[[f64; 4]], lo: f64, hi: f64, x: f64) -> [f64; 4] {
    let n = stops.len();
    if n == 0 {
        return [0.; 4];
    }
    let t = if hi > lo {
        ((x - lo) / (hi - lo)).clamp(0., 1.)
    } else {
        0.
    };
    let f = t * (n - 1) as f64;
    let i = (f.floor() as usize).min(n - 1);
    let j = (i + 1).min(n - 1);
    let w = f - i as f64;
    std::array::from_fn(|k| stops[i][k] + (stops[j][k] - stops[i][k]) * w)
}

#[path = "shader_eval/eval.rs"]
mod eval;
pub use eval::*;

#[path = "shader_eval/placement.rs"]
mod placement;
pub use placement::*;

#[path = "shader_eval/fold.rs"]
mod fold;
pub use fold::*;

#[path = "shader_eval/graph_layers.rs"]
mod graph_layers;
pub use graph_layers::*;

#[path = "shader_eval/graph_stack.rs"]
mod graph_stack;
pub use graph_stack::*;

mod baked_value;
pub use baked_value::*;

mod map;

#[path = "shader_eval/principled.rs"]
mod principled;
pub use principled::*;

#[cfg(test)]
#[path = "shader_eval/tests.rs"]
mod tests;
