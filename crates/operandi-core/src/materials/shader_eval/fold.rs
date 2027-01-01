//! Folding the shader tree, bottom to top, into one value per channel.
use super::*;

/// The folded channels plus the shader that won (§8).
#[derive(Clone, Debug, PartialEq)]
pub struct Surface {
    pub channels: Vec<Expr>,
    pub shader: ShaderChannels,
    /// An enabled Curvature occlusion layer reaches this polygon context.
    pub viewport_curvature: bool,
    /// A Layer Mask sitting directly under the winning Shader (§8 item 4):
    /// it masks the whole surface.
    pub shader_mask: Option<Expr>,
    /// The topmost applied Material's settings that aren't channels
    /// (provisional: a material layer's shading model and Match Specular
    /// replace the ones below it, whatever its opacity).
    pub shading_model: ShadingModel,
    pub match_specular: bool,
    /// The topmost applied Material's Use Refractive Index (group extras §3).
    pub use_refractive_index: bool,
    /// The topmost applied Material's Thin Walled and Subsurface Uses
    /// Diffuse Color (OpenPBR switches, native v41).
    pub thin_walled: bool,
    pub subsurface_uses_diffuse: bool,
    /// The topmost applied Material's kit shader (Shading Model), if any.
    pub kit: Option<std::sync::Arc<KitShader>>,
    /// The enclosing groups' Scale factors while folding (group extras
    /// §1), in [`ScaleOf`] order; 1 outside any scaled group. Only the UV
    /// and Size factors are read (texture placement); the distances are
    /// scaled on the group's result.
    pub scale: [f64; 6],
    /// The topmost Node Material showing in this context (NM-11), if any.
    pub node: Option<NodeUse>,
    /// The Node Materials showing below it, bottom to top (GST-06).
    pub under: Vec<NodeUse>,
    /// What the layers above `node` cover of it, `None` without a graph.
    pub cover: Option<Cover>,
    /// The channels are one graph's with the layers above it, not the
    /// whole surface's (`Fold::look`).
    pub(super) alone: bool,
    /// The graphs with the layers above them mixed in, for the renderer;
    /// `None` when nothing covers a graph (`graph_stack.rs`).
    pub stack: Option<std::sync::Arc<GraphStack>>,
    /// The value a texture bake takes from here (baked_value.rs).
    pub baked: Option<BakedValue>,
}

/// A Shading Model a kit adds, on its way to the kit's renderer. Every other
/// renderer shades the Material's Principled settings.
#[derive(Clone, Debug, PartialEq)]
pub struct KitShader {
    /// `<kit id>.<name>`.
    pub kind: String,
    pub version: u32,
    /// The values the layer stores; the kind has the defaults of the rest.
    pub values: serde_json::Value,
    /// Material settings that aren't channels.
    pub coat_darkening: f64,
    pub coat_anisotropy: f64,
    /// A layer mixes it with another Material: there is no single shader to
    /// hand over, so its renderer shades the Principled settings too.
    pub mixed: bool,
    /// What Principled leaves out or folds together, as OpenPBR's own inputs
    /// (`Surface::principled` fills it).
    pub inputs: Vec<(crate::openpbr::Param, Expr)>,
}
impl KitShader {
    /// `top` laid over `below`, covering the `whole` surface or not.
    fn over(
        below: Option<std::sync::Arc<Self>>,
        top: Option<std::sync::Arc<Self>>,
        whole: bool,
    ) -> Option<std::sync::Arc<Self>> {
        if whole {
            return top;
        }
        top.or(below).map(|k| {
            std::sync::Arc::new(Self {
                mixed: true,
                ..(*k).clone()
            })
        })
    }
}

/// A Node Material over the folded surface (NM-11..13, NM-31): the
/// renderer mixes the graph's surface over the principled one by
/// `coverage`.
#[derive(Clone, Debug, PartialEq)]
pub struct NodeUse {
    /// The Node Material layer.
    pub layer: NodeId,
    /// Its graph (`ShaderTree::node_graphs`).
    pub graph: u64,
    /// Opacity × the masks and groups around it (NM-12).
    pub coverage: Expr,
    /// Exposed input values: the layer's overrides, else the graph's
    /// defaults (NM-04).
    pub values: std::collections::BTreeMap<String, Vec<f64>>,
    /// Exposed inputs texture layers above drive (NM-13), by name.
    pub drivers: Vec<(String, Expr)>,
}
impl NodeUse {
    pub fn driver(&self, name: &str) -> Option<&Expr> {
        self.drivers.iter().find(|(n, _)| n == name).map(|(_, e)| e)
    }
}

/// What a group's Scale resizes, as indices into `Surface::scale`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScaleOf {
    Uv,
    Size,
    BumpAmplitude,
    AbsorptionDistance,
    DisplacementDistance,
    SubsurfaceDistance,
}
impl Surface {
    pub fn get(&self, ch: Ch) -> &Expr {
        &self.channels[ch as usize]
    }
    pub(super) fn start() -> Self {
        let m = MaterialChannels::default();
        Self {
            channels: Ch::ALL
                .iter()
                .map(|c| Expr::Const(material_value(&m, *c)))
                .collect(),
            shader: ShaderChannels::default(),
            viewport_curvature: false,
            shader_mask: None,
            shading_model: m.shading_model,
            match_specular: m.match_specular,
            use_refractive_index: m.more.use_refractive_index,
            thin_walled: m.openpbr.thin_walled,
            subsurface_uses_diffuse: m.openpbr.subsurface_uses_diffuse,
            kit: None,
            scale: [1.; 6],
            node: None,
            under: Vec::new(),
            cover: None,
            alone: false,
            stack: None,
            baked: None,
        }
    }
}

pub(crate) fn mask_matches(mask: &GroupMask, ctx: &Context) -> bool {
    if mask.scope == Scope::Fur {
        return false;
    }
    let item = match mask.item {
        ItemMask::All => true,
        ItemMask::Item(id) => id == ctx.item,
        ItemMask::ItemGroup(id) => id == ctx.item || ctx.ancestors.contains(&id),
    };
    let tag = match &mask.tag {
        TagMask::All => true,
        TagMask::None => false,
        TagMask::Name(name) => match mask.tag_type {
            TagType::Material => {
                name == ctx.material
                    || (crate::material::is_default_name(name)
                        && crate::material::is_default_name(ctx.material))
            }
            TagType::Part => ctx.part.unwrap_or(crate::material::DEFAULT_MATERIAL) == name,
            // A polygon may be in any number of sets; each group tests its
            // own (G-01).
            TagType::SelectionSet => ctx.sets.contains(&name.as_str()),
        },
    };
    item && tag
}

/// A texture's value and alpha for a channel kind, placed by its locator.
/// One texture layer's fold, kept for a Process layer directly above.
struct Folded {
    ch: Ch,
    below: Expr,
    value: Expr,
    coverage: Expr,
    blend: BlendMode,
}

/// What a Gradient may read from the layers below it (GQ-3): the folded
/// surface so far and the channel of the layer's own effect, if any.
#[derive(Clone, Copy)]
struct Below<'a> {
    state: &'a Surface,
    own: Option<Ch>,
    /// The layer's settings free nodes drive (node editing, NE-03), by
    /// `node_view_settings` key.
    drives: &'a [(&'static str, Expr)],
}

impl Below<'_> {
    fn drive(&self, key: &str) -> Option<Expr> {
        self.drives
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, e)| e.clone())
    }
}

impl ShaderTree {
    /// What free nodes drive among texture layer `node`'s settings
    /// (node editing, NE-03); empty for most layers.
    fn texture_drives(&self, node: &crate::shader_tree::Node) -> Vec<(&'static str, Expr)> {
        let NodeKind::Texture(t) = &node.kind else {
            return Vec::new();
        };
        if self.node_views.is_empty() {
            return Vec::new();
        }
        crate::node_view_settings::settings(t)
            .into_iter()
            .filter_map(|(key, _, _, _)| Some((key, self.driven_setting(node.id, key)?)))
            .collect()
    }
}

/// A Gradient's input at the shading point (gradient family §1).
fn gradient_input(
    g: &crate::gradient::Gradient,
    t: &TextureLayer,
    below: Below,
    ctx: &Context,
) -> Expr {
    use crate::gradient::GradientInput as I;
    let ch = |c: Ch| below.state.get(c).clone();
    let scalar = |e: Expr| match e {
        Expr::Const(c) => Expr::scalar(c[0]),
        e => e,
    };
    match g.input {
        I::DiffuseAmount => ch(Ch::DiffuseAmount),
        I::DiffuseRoughness => ch(Ch::DiffuseRoughness),
        I::SpecularAmount => ch(Ch::SpecularAmount),
        I::SpecularFresnel => ch(Ch::Fresnel),
        I::ReflectionAmount => ch(Ch::ReflectionAmount),
        I::ReflectionFresnel => ch(Ch::ReflectionFresnel),
        I::Roughness => ch(Ch::Roughness),
        I::ClearcoatAmount => ch(Ch::ClearcoatAmount),
        I::TransparentAmount => ch(Ch::TransparentAmount),
        I::RefractionRoughness => ch(Ch::RefractionRoughness),
        I::SubsurfaceAmount => ch(Ch::SubsurfaceAmount),
        I::LuminousAmount => ch(Ch::LuminousIntensity),
        I::Dissolve => ch(Ch::Dissolve),
        I::Stencil => ch(Ch::Stencil),
        I::DriverA => ch(Ch::DriverA),
        I::DriverB => ch(Ch::DriverB),
        I::DriverC => ch(Ch::DriverC),
        I::DriverD => ch(Ch::DriverD),
        // The folded value of this layer's own channel below it; colour
        // channels by brightness (GQ-4).
        I::TextureValue => match below.own {
            Some(c) if c.is_color() => Expr::luma(ch(c)),
            Some(c) => scalar(ch(c)),
            None => Expr::scalar(0.),
        },
        I::BumpHeight => Expr::times(ch(Ch::Bump), ch(Ch::BumpAmplitude)),
        I::DisplacementHeight => Expr::times(ch(Ch::Displacement), ch(Ch::DisplacementDistance)),
        I::Incidence => Expr::Geometry(GeometryInput::Incidence),
        I::Slope => Expr::Geometry(GeometryInput::Slope),
        I::DistanceToCamera => Expr::Geometry(GeometryInput::CameraDistance),
        I::BackFacing => Expr::Geometry(GeometryInput::BackFacing),
        I::ScreenX => Expr::Geometry(GeometryInput::ScreenX),
        I::ScreenY => Expr::Geometry(GeometryInput::ScreenY),
        I::ScreenR => Expr::Geometry(GeometryInput::ScreenR),
        // Renders don't put the bump into the normal a Gradient reads, so
        // Bumpless Incident is Incidence (GR-Q10, provisional).
        I::BumplessIncident => Expr::Geometry(GeometryInput::Incidence),
        I::LocatorIncidence => Expr::LocatorIncidence(locator_origin(t, ctx)),
        // The largest of |x|, |y|, |z| in the locator's own space (its Size
        // scales it): a box-shaped distance (GR-Q10, provisional).
        I::XyzDistanceToLocator => {
            let l = t
                .locator
                .and_then(|id| ctx.locators.iter().find(|f| f.id == id))
                .map_or(
                    Expr::Locator(Box::new([1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.])),
                    |f| Expr::Locator(Box::new(rows3x4(&f.world_to_locator))),
                );
            let abs = |k: u8| {
                Expr::mix(
                    Mix::Difference,
                    Expr::scalar(1.),
                    Expr::channel(l.clone(), k),
                    Expr::scalar(0.),
                )
            };
            let max = |a, b| Expr::mix(Mix::Lighten, Expr::scalar(1.), a, b);
            max(max(abs(0), abs(1)), abs(2))
        }
        // Metres of material behind the point, up to 1 m: 1 m × the share of
        // rays fired into the surface that leave it within 1 m (GR-Q10,
        // provisional; the viewport reads 1 m).
        I::Thickness => Expr::times(
            Expr::Occlusion {
                rays: 16,
                distance: 1.,
                same_surface: true,
                inside: true,
                toward: AoToward::Normal,
            },
            Expr::scalar(1.),
        ),
        I::DistanceToLocator => Expr::DistanceTo(locator_origin(t, ctx)),
        // The UVs 0 → 1 (no repeat or rotation): the map the layer's UV Map
        // projection names, else the mesh's first map (GR-Q04). A mesh
        // without UVs reads 0, and the render notes say so.
        I::TextureU | I::TextureV => {
            let map = t
                .locator
                .and_then(|id| ctx.locators.iter().find(|f| f.id == id))
                .map(|f| &f.settings)
                .filter(|l| l.rendered_projection() == crate::shader_tree::Projection::UvMap)
                .and_then(|l| l.uv_map.clone());
            let k = if g.input == I::TextureU { 0 } else { 1 };
            Expr::channel(Expr::mesh_uv(map, [1., 1.], 0.), k)
        }
        // Stored only: a constant 0 until built (GR-Q02).
        _ => Expr::scalar(0.),
    }
}

/// A layer's locator origin in world space; the world origin without one.
fn locator_origin(t: &TextureLayer, ctx: &Context) -> [f64; 3] {
    t.locator
        .and_then(|id| ctx.locators.iter().find(|f| f.id == id))
        .map(|f| {
            f.world_to_locator
                .inverse()
                .transform_point3(glam::DVec3::ZERO)
                .to_array()
        })
        .filter(|p| p.iter().all(|v| v.is_finite()))
        .unwrap_or([0.; 3])
}

/// A Gradient's value and alpha: the Value curve for scalar effects, the
/// Color curve and its alpha for colour effects.
fn gradient_value(
    g: &crate::gradient::Gradient,
    t: &TextureLayer,
    color: bool,
    below: Below,
    ctx: &Context,
) -> (Expr, Expr) {
    // NE-03: a wired Input is the number the curves look up.
    let input = below
        .drive("texture.gradient_input")
        .map(|e| Expr::channel(e, 0))
        .unwrap_or_else(|| gradient_input(g, t, below, ctx));
    curve_value(input, &g.value, &g.color, color)
}

/// An attribute's colour or alpha.
fn attribute(name: String, alpha: bool) -> Expr {
    Expr::Attribute { name, alpha }
}

/// A Vertex Map Texture (gradient family §3): a weight through the
/// two-zone block (Invert flips the weight), or a colour map's own colour
/// with its alpha. A mesh without the map exports alpha 0: no effect.
fn vertex_map_value(
    map: &crate::vertex_map_texture::VertexMapRef,
    zones: &crate::shader_tree::TwoZone,
    color: bool,
    invert: bool,
    below: &Below,
) -> (Expr, Expr) {
    use crate::gradient::RAMP_SAMPLES;
    use crate::vertex_map_texture::{VertexMapKind, attribute_name};
    let name = attribute_name(map);
    let present = attribute(name.clone(), true);
    match map.kind {
        VertexMapKind::Color => {
            let c = attribute(name, false);
            let v = if color { c } else { Expr::luma(c) };
            let v = if invert { Expr::one_minus(v) } else { v };
            (v, present)
        }
        VertexMapKind::Weight => {
            let mut w = Expr::channel(attribute(name, false), 0);
            if invert {
                w = Expr::one_minus(w);
            }
            let stops: Vec<[f64; 4]> = (0..RAMP_SAMPLES)
                .map(|k| {
                    let (v, c, a) = zones.sample(k as f64 / (RAMP_SAMPLES - 1) as f64);
                    if color {
                        [c[0], c[1], c[2], a]
                    } else {
                        [v, v, v, a]
                    }
                })
                .collect();
            let alpha_varies = stops.iter().any(|s| s[3] != stops[0][3]);
            let stops = std::sync::Arc::new(stops);
            let ramp = |alpha: bool| Expr::Ramp {
                input: Box::new(w.clone()),
                lo: 0.,
                hi: 1.,
                stops: stops.clone(),
                alpha,
            };
            let zone_alpha = if alpha_varies {
                ramp(true)
            } else {
                Expr::scalar(stops[0][3])
            };
            let value = driven_zones(&w, zones, color, below).unwrap_or_else(|| ramp(false));
            (value, Expr::times(present, zone_alpha))
        }
    }
}

/// NE-03: a two-zone block whose zone colours or values free nodes drive
/// (a weight Vertex Map Texture, an Occlusion): the zone blend of `signal`
/// as a factor ramp, mixing the wired or own zone values. `None` with no
/// wire, so the unwired ramp stays exactly as it was. The zone values are
/// linear in the factor, so this matches the colour ramp when the wired
/// values equal the own ones.
fn driven_zones(
    signal: &Expr,
    zones: &crate::shader_tree::TwoZone,
    color: bool,
    below: &Below,
) -> Option<Expr> {
    use crate::gradient::RAMP_SAMPLES;
    let (k1, k2, own1, own2) = if color {
        (
            "texture.zone1_color",
            "texture.zone2_color",
            zones.zone1_color,
            zones.zone2_color,
        )
    } else {
        (
            "texture.zone1_value",
            "texture.zone2_value",
            [zones.zone1_value; 3],
            [zones.zone2_value; 3],
        )
    };
    let (d1, d2) = (below.drive(k1), below.drive(k2));
    if d1.is_none() && d2.is_none() {
        return None;
    }
    // The factor 0..1 between Zone 1 and Zone 2 after bias and gain.
    let factor = crate::shader_tree::TwoZone {
        zone1_value: 0.,
        zone2_value: 1.,
        ..zones.clone()
    };
    let stops: Vec<[f64; 4]> = (0..RAMP_SAMPLES)
        .map(|k| {
            let (w, _, _) = factor.sample(k as f64 / (RAMP_SAMPLES - 1) as f64);
            [w, w, w, 1.]
        })
        .collect();
    let ramp = Expr::Ramp {
        input: Box::new(signal.clone()),
        lo: 0.,
        hi: 1.,
        stops: std::sync::Arc::new(stops),
        alpha: false,
    };
    Some(Expr::mix(
        Mix::Blend,
        ramp,
        d1.unwrap_or(Expr::Const(own1)),
        d2.unwrap_or(Expr::Const(own2)),
    ))
}

/// A Variation Texture (§4): each element's random number on the curves.
fn variation_value(v: &crate::vertex_map_texture::Variation, color: bool) -> (Expr, Expr) {
    let input = match crate::vertex_map_texture::variation_attribute(v.source) {
        Some(name) => Expr::channel(attribute(name.into(), false), 0),
        // Particle: each Instancer copy's own random number (RP2-Q12).
        None if v.source == crate::vertex_map_texture::VariationSource::Particle => {
            Expr::Geometry(GeometryInput::ObjectRandom)
        }
        // Texture Particle: r = 0 (Operandi has no texture particles).
        None => Expr::scalar(0.),
    };
    curve_value(input, &v.value, &v.color, color)
}

/// `input` looked up on the Value curve (scalar effects) or the Color
/// curve and its alpha (colour effects).
fn curve_value(
    input: Expr,
    value: &crate::gradient::Curve<f64>,
    color_curve: &crate::gradient::Curve<[f64; 4]>,
    color: bool,
) -> (Expr, Expr) {
    let g = (value, color_curve);
    if let Some(x) = input.constant() {
        return if color {
            let c = g.1.sample(x[0]);
            (Expr::Const([c[0], c[1], c[2]]), Expr::scalar(c[3]))
        } else {
            (Expr::scalar(g.0.sample(x[0])), Expr::scalar(1.))
        };
    }
    let ramp = |stops: Vec<[f64; 4]>, lo: f64, hi: f64, alpha: bool| {
        // A curve without span is flat: no ramp.
        if hi <= lo {
            let v = stops[0];
            return if alpha {
                Expr::scalar(v[3])
            } else {
                Expr::Const([v[0], v[1], v[2]])
            };
        }
        Expr::Ramp {
            input: Box::new(input.clone()),
            lo,
            hi,
            stops: std::sync::Arc::new(stops),
            alpha,
        }
    };
    if color {
        let (lo, hi) = g.1.span().unwrap_or((0., 0.));
        let stops = g.1.table(lo, hi, g.1.ramp_samples());
        let alpha = if stops.iter().all(|s| s[3] == stops[0][3]) {
            Expr::scalar(stops[0][3])
        } else {
            ramp(stops.clone(), lo, hi, true)
        };
        (ramp(stops, lo, hi, false), alpha)
    } else {
        let (lo, hi) = g.0.span().unwrap_or((0., 0.));
        let stops =
            g.0.table(lo, hi, g.0.ramp_samples())
                .into_iter()
                .map(|v| [v, v, v, 1.])
                .collect();
        (ramp(stops, lo, hi, false), Expr::scalar(1.))
    }
}

/// A procedural texture's value and alpha: its pattern over the texture's
/// placement, through its zones and per-cell variation.
/// Bias, then Gain, of a value in 0..1 as the measured Weave takes them
/// (LTL-61): 0.5 leaves it as it is, more Gain is more contrast.
fn measured_bias_gain(mut v: Expr, bias: f64, gain: f64) -> Expr {
    const EDGE: f64 = 1e-6;
    let over = |a: Expr, b: Expr| Expr::mix(Mix::Divide, Expr::scalar(1.), a, b);
    let line =
        |v: Expr, k: f64, c: f64| Expr::plus(Expr::times(v, Expr::scalar(k)), Expr::scalar(c));
    if bias != 0.5 {
        // v / (k (1 - v) + 1)
        let k = 1. / bias.clamp(EDGE, 1. - EDGE) - 2.;
        v = over(v.clone(), line(v, -k, k + 1.));
    }
    if gain != 0.5 {
        // Below the middle v / (k (1 - 2v) + 1), above it the same turned
        // about the middle.
        let k = 1. / (1. - gain.clamp(EDGE, 1. - EDGE)) - 2.;
        let low = over(v.clone(), line(v.clone(), -2. * k, k + 1.));
        let high = over(
            line(v.clone(), -2. * k - 1., k),
            line(v.clone(), -2. * k, k - 1.),
        );
        let upper = Expr::Facing(Box::new(Expr::plus(v, Expr::scalar(-0.5))), 0);
        v = Expr::mix(Mix::Blend, upper, low, high);
    }
    v
}

/// A procedural texture's value and coverage.
fn procedural_value(
    p: &crate::procedural::Procedural,
    color: bool,
    placement: &Placement,
    below: &Below,
) -> (Expr, Expr) {
    let raw = weighted_sum(
        placement
            .procedural_coords()
            .into_iter()
            .map(|(vector, axis, weight)| {
                (
                    weight,
                    Expr::Pattern(Box::new(PatternLookup {
                        pattern: p.pattern.clone(),
                        axis,
                        vector,
                    })),
                )
            })
            .collect(),
    );
    let z = &p.zones;
    let t = if let Some((brightness, contrast)) = p.brightness_contrast() {
        // Gabor and Poisson: (t − ½)(1 + contrast) + ½ + brightness,
        // clamped (provisional, PT-Q21).
        if brightness == 0. && contrast == 0. {
            raw
        } else {
            let centred = Expr::plus(raw, Expr::scalar(-0.5));
            let shaped = Expr::plus(
                Expr::times(centred, Expr::scalar(1. + contrast)),
                Expr::scalar(0.5 + brightness),
            );
            let low = Expr::mix(Mix::Lighten, Expr::scalar(1.), shaped, Expr::scalar(0.));
            Expr::mix(Mix::Darken, Expr::scalar(1.), low, Expr::scalar(1.))
        }
    } else if z.bias == 0.5 && z.gain == 0.5 {
        raw
    } else if matches!(
        p.pattern,
        crate::procedural::Pattern::Weave { measured: true, .. }
    ) {
        Expr::one_minus(measured_bias_gain(Expr::one_minus(raw), z.bias, z.gain))
    } else {
        Expr::BiasGain(Box::new(raw), z.bias, z.gain)
    };
    let zone =
        |a: [f64; 3], b: [f64; 3]| Expr::mix(Mix::Blend, t.clone(), Expr::Const(a), Expr::Const(b));
    // NE-03: wired zone colours or values replace their own.
    let driven = |key: &str, own: [f64; 3]| below.drive(key).unwrap_or(Expr::Const(own));
    let mut value = if color {
        Expr::mix(
            Mix::Blend,
            t.clone(),
            driven("texture.zone1_color", z.zone1_color),
            driven("texture.zone2_color", z.zone2_color),
        )
    } else {
        Expr::mix(
            Mix::Blend,
            t.clone(),
            driven("texture.zone1_value", [z.zone1_value; 3]),
            driven("texture.zone2_value", [z.zone2_value; 3]),
        )
    };
    // Tiling doesn't apply to procedurals.
    let mut alpha = zone([z.zone1_alpha; 3], [z.zone2_alpha; 3]);
    // Per-cell variations: brightness, hue and saturation for colour
    // effects; alpha for any.
    if let Some(var) = p.variation() {
        let amounts = [var.value, var.hue, var.saturation];
        let random = || {
            weighted_sum(
                placement
                    .procedural_coords()
                    .into_iter()
                    .map(|(vector, axis, weight)| {
                        (
                            weight,
                            Expr::CellRandom(Box::new(PatternLookup {
                                pattern: p.pattern.clone(),
                                axis,
                                vector,
                            })),
                        )
                    })
                    .collect(),
            )
        };
        if color && amounts.iter().any(|&a| a > 0.) {
            value = Expr::HsvVary {
                color: Box::new(value),
                random: Box::new(random()),
                amounts,
            };
        }
        if var.alpha > 0. {
            // Provisional (PT-Q15): the brightness number drives it.
            let fade = Expr::one_minus(Expr::times(
                Expr::scalar(var.alpha),
                Expr::channel(random(), 0),
            ));
            alpha = Expr::times(alpha, fade);
        }
    }
    (value, alpha)
}

fn texture_value(
    t: &TextureLayer,
    color: bool,
    invert: bool,
    ctx: &Context,
    below: Below,
) -> Option<(Expr, Expr)> {
    // Group Scale (group extras §1): the layer's locator as if its Size
    // were × Scale (or, for UV Map, its repeat counts ÷ Scale, LTL-130).
    let scaled: Option<Vec<crate::texture_locator::LocatorFrame>> = (!t.ignore_scale_group)
        .then(|| {
            let id = t.locator?;
            let frame = ctx.locators.iter().find(|f| f.id == id)?;
            let uv = frame.settings.reads_uvs();
            let k = below.state.scale[if uv { ScaleOf::Uv } else { ScaleOf::Size } as usize];
            let mut f = frame.clone();
            // A pattern on measured UVs gets both: Scale 2 makes it 4 times
            // as big (LTL-132).
            let size = below.state.scale[ScaleOf::Size as usize];
            let resized = uv && f.settings.measured && size > 0. && size.is_finite();
            if resized {
                f.size = f.size.map(|s| s * size);
            }
            if k <= 0. || !k.is_finite() || k == 1. {
                return resized.then_some(vec![f]);
            }
            if uv {
                f.settings.repeat = f.settings.repeat.map(|r| r / k);
            } else {
                f.world_to_locator =
                    glam::DMat4::from_scale(glam::DVec3::splat(1. / k)) * f.world_to_locator;
            }
            Some(vec![f])
        })
        .flatten();
    let place = if matches!(t.source, TextureSource::ImageMap { .. }) {
        Placement::of_picture
    } else {
        Placement::of
    };
    let placement = match &scaled {
        Some(frames) => place(
            t,
            &Context {
                locators: frames,
                ..ctx.clone()
            },
        ),
        None => place(t, ctx),
    };
    let (value, alpha) = match &t.source {
        TextureSource::Gradient(g) => gradient_value(g, t, color, below, ctx),
        TextureSource::VertexMap { map: None, .. } => return None,
        // Invert is part of the weight lookup here.
        TextureSource::VertexMap {
            map: Some(map),
            zones,
        } => return Some(vertex_map_value(map, zones, color, invert, &below)),
        TextureSource::Variation(v) => variation_value(v, color),
        TextureSource::Occlusion(o) => {
            let (v, a) = o.value(color);
            let v = driven_zones(&o.signal(), &o.zones, color, &below).unwrap_or(v);
            (v, a)
        }
        // Folded with the layer below it, not as a texture of its own.
        TextureSource::Process(_) => return None,
        TextureSource::Constant { color: c, value } => {
            // Reset tiles clip a Constant too.
            let coverage = placement.image_lookups().map(|lookups| {
                weighted_sum(
                    lookups
                        .into_iter()
                        .map(|(_, _, w, reset)| (w, reset.unwrap_or(Expr::scalar(1.))))
                        .collect(),
                )
            });
            let own = Expr::Const(if color { *c } else { [*value; 3] });
            let key = if color {
                "texture.color"
            } else {
                "texture.value"
            };
            (
                below.drive(key).unwrap_or(own),
                coverage.unwrap_or(Expr::scalar(1.)),
            )
        }
        TextureSource::ImageMap {
            image: Some(id),
            settings,
        } => {
            // A Solid from before the measurements shows no picture.
            let lookups = placement.image_lookups()?;
            let mut values = Vec::new();
            let mut alphas = Vec::new();
            for (vector, extension, weight, reset) in lookups {
                let (v, a) = image_value(
                    ImageLookup {
                        image: *id,
                        filtering: settings.filtering,
                        vector,
                        extension,
                    },
                    settings,
                    color,
                    &below,
                );
                // Reset: outside the tile the layer is fully transparent.
                let a = match reset {
                    Some(mask) => Expr::times(a, mask),
                    None => a,
                };
                values.push((weight.clone(), v));
                alphas.push((weight, a));
            }
            (weighted_sum(values), weighted_sum(alphas))
        }
        TextureSource::StitchHoles(h) => (Expr::scalar(1.), h.strength(ctx.locators)?),
        TextureSource::ImageMap { image: None, .. } => return None,
        TextureSource::Procedural(p) => procedural_value(p, color, &placement, &below),
    };
    let alpha = match locator_mask(t, ctx) {
        Some(mask) => Expr::times(alpha, mask),
        None => alpha,
    };
    let value = if invert {
        Expr::one_minus(value)
    } else {
        value
    };
    Some((value, alpha))
}

/// A layer mask's value and coverage. A colored picture counts by its
/// brightness, and its alpha is ignored (NMK-14); one from before the
/// measurements reads as it did.
fn mask_value(t: &TextureLayer, invert: bool, ctx: &Context, below: Below) -> Option<(Expr, Expr)> {
    let mut t = t.clone();
    let TextureSource::ImageMap { settings, .. } = &mut t.source else {
        return texture_value(&t, false, invert, ctx, below);
    };
    if !settings.measured {
        return texture_value(&t, false, invert, ctx, below);
    }
    if settings.alpha == ImageAlpha::Use {
        settings.alpha = ImageAlpha::Ignore;
    }
    let (color, cover) = texture_value(&t, true, invert, ctx, below)?;
    // `luma` weighs the channels its own way and reads the picture as plain
    // numbers; this turns its weights into a mask's.
    let weights = [0, 1, 2].map(|k| MASK_BRIGHTNESS[k] / LUMA[k]);
    Some((Expr::luma(Expr::times(color, Expr::Const(weights))), cover))
}

/// Decode a separately profiled coverage channel, leaving RGB alone.
/// Build ordinary shader operations so the CPU and renderer agree.
pub(crate) fn srgb_coverage(alpha: Expr) -> Expr {
    // Facing is the tree's exact >0 test on a component. Keep the
    // comparison as a tree operation so it survives MaterialX storage.
    let offset = Expr::mix(
        Mix::Subtract,
        Expr::scalar(1.),
        alpha.clone(),
        Expr::scalar(0.04045),
    );
    let upper = Expr::Facing(Box::new(offset), 0);
    let low = Expr::times(alpha.clone(), Expr::scalar(1. / 12.92));
    let scaled = Expr::times(
        Expr::plus(alpha, Expr::scalar(0.055)),
        Expr::scalar(1. / 1.055),
    );
    Expr::mix(Mix::Blend, upper, low, Expr::gamma(scaled, 2.4))
}

/// An Image Map's value and coverage after its adjustments (G-05), in
/// this order: swizzle, alpha mode, gamma, per-channel invert, Low and
/// High Value, contrast, brightness, clamp (LTL-33, 34, 94). Scalar effects
/// take the luminance. Settings from before the measurements keep theirs
/// (`adjusted_as_before`).
fn image_value(lookup: ImageLookup, s: &ImageSettings, color: bool, below: &Below) -> (Expr, Expr) {
    let rgb = Expr::ImageColor(Box::new(lookup.clone()));
    let image_alpha = Expr::ImageAlpha(Box::new(lookup));
    let mut c = match s.swizzle {
        Swizzle::Rgba | Swizzle::Rgb => rgb,
        Swizzle::Alpha => image_alpha.clone(),
        Swizzle::Red => Expr::channel(rgb, 0),
        Swizzle::Green => Expr::channel(rgb, 1),
        Swizzle::Blue => Expr::channel(rgb, 2),
    };
    let alpha = match s.alpha {
        // RGB swizzling leaves the image's alpha out.
        ImageAlpha::Use if s.swizzle == Swizzle::Rgb => Expr::scalar(1.),
        ImageAlpha::Use => image_alpha,
        ImageAlpha::Ignore => Expr::scalar(1.),
        ImageAlpha::PackedLinear | ImageAlpha::PackedSrgb => match s.swizzle {
            Swizzle::Red | Swizzle::Green | Swizzle::Blue => {
                if s.alpha == ImageAlpha::PackedSrgb {
                    srgb_coverage(image_alpha)
                } else {
                    image_alpha
                }
            }
            _ => Expr::scalar(1.),
        },
        // The alpha becomes the layer's value; the layer covers fully.
        ImageAlpha::AlphaOnly => {
            c = image_alpha;
            Expr::scalar(1.)
        }
    };
    if s.measured {
        c = gamma_corrected(c, s, below);
        c = channels_inverted(c, s);
        c = low_to_high(c, s, below);
        c = contrasted(c, s, below);
        let brightness = below.drive("texture.brightness");
        if brightness.is_some() || s.brightness != 1. {
            let b = brightness.unwrap_or(Expr::scalar(s.brightness));
            c = Expr::plus(c, Expr::plus(b, Expr::scalar(-1.)));
        }
        c = clamped(c, s);
        let value = if color { c } else { Expr::luma(c) };
        return (value, alpha);
    }
    adjusted_as_before(c, alpha, s, color, below)
}

/// The adjustments of scenes saved before they were measured: invert,
/// gamma, brightness (a multiplier), contrast, clamp; then Low and High
/// Value on scalar effects only.
fn adjusted_as_before(
    mut c: Expr,
    alpha: Expr,
    s: &ImageSettings,
    color: bool,
    below: &Below,
) -> (Expr, Expr) {
    c = channels_inverted(c, s);
    c = gamma_corrected(c, s, below);
    // NE-03: Gamma, Brightness and Contrast may come from free nodes.
    if let Some(b) = below.drive("texture.brightness") {
        c = Expr::times(c, b);
    } else if s.brightness != 1. {
        c = Expr::times(c, Expr::scalar(s.brightness));
    }
    c = contrasted(c, s, below);
    c = clamped(c, s);
    if color {
        return (c, alpha);
    }
    (low_to_high(Expr::luma(c), s, below), alpha)
}

fn channels_inverted(mut c: Expr, s: &ImageSettings) -> Expr {
    let flips = [s.invert_red, s.invert_green, s.invert_blue];
    if flips.iter().all(|&f| f) {
        c = Expr::one_minus(c);
    } else if flips.iter().any(|&f| f) {
        // c + m (1 - 2c), m = 1 on the inverted channels.
        let m = Expr::Const(flips.map(|f| if f { 1. } else { 0. }));
        let away = Expr::mix(
            Mix::Subtract,
            Expr::scalar(1.),
            Expr::one_minus(c.clone()),
            c.clone(),
        );
        c = Expr::plus(c, Expr::times(m, away));
    }
    c
}

fn gamma_corrected(mut c: Expr, s: &ImageSettings, below: &Below) -> Expr {
    let gamma = below.drive("texture.gamma");
    // Gamma brightens above 1, as a display gamma does.
    if let Some(g) = gamma {
        use crate::shader_func::{Func, MathOp};
        let math = |op| Func::Math { op, clamp: false };
        let power = Expr::func(
            math(MathOp::Divide),
            vec![Expr::scalar(1.), Expr::channel(g, 0), Expr::scalar(0.)],
        );
        c = Expr::func(Func::Gamma, vec![c, power]);
    } else if s.gamma > 0. {
        c = Expr::gamma(c, 1. / s.gamma);
    }
    c
}

fn contrasted(mut c: Expr, s: &ImageSettings, below: &Below) -> Expr {
    let contrast = below.drive("texture.contrast");
    if contrast.is_some() || s.contrast != 1. {
        let k = contrast.unwrap_or(Expr::scalar(s.contrast));
        let centred = Expr::mix(Mix::Subtract, Expr::scalar(1.), c, Expr::scalar(0.5));
        c = Expr::plus(Expr::times(centred, k), Expr::scalar(0.5));
    }
    c
}

fn clamped(mut c: Expr, s: &ImageSettings) -> Expr {
    if s.clamp {
        let low = Expr::mix(Mix::Lighten, Expr::scalar(1.), c, Expr::scalar(0.));
        c = Expr::mix(Mix::Darken, Expr::scalar(1.), low, Expr::scalar(1.));
    }
    c
}

/// Black to Low Value, white to High Value.
fn low_to_high(mut v: Expr, s: &ImageSettings, below: &Below) -> Expr {
    let low = below.drive("texture.low_value");
    let high = below.drive("texture.high_value");
    if low.is_some() || high.is_some() {
        // NE-03: black maps to the wired or own Low, white to High.
        let low = low.unwrap_or(Expr::scalar(s.low_value));
        let high = high.unwrap_or(Expr::scalar(s.high_value));
        let span = Expr::mix(Mix::Subtract, Expr::scalar(1.), high, low.clone());
        v = Expr::plus(Expr::times(v, span), low);
    } else if s.low_value != 0. || s.high_value != 1. {
        v = Expr::plus(
            Expr::times(v, Expr::scalar(s.high_value - s.low_value)),
            Expr::scalar(s.low_value),
        );
    }
    v
}

/// Redoes the texture layer just folded, `prev`, with its value adjusted by
/// Process layer `p` above it.
fn fold_process(
    p: &crate::process_occlusion::Process,
    layer: &crate::shader_tree::Layer,
    prev: Folded,
    ch: Ch,
    state: &mut Surface,
    coverage: &dyn Fn(Expr) -> Expr,
) {
    if prev.ch != ch {
        return;
    }
    let adjusted = blend(prev.blend, prev.below, p.expr(prev.value), prev.coverage);
    let adjusted = if layer.invert {
        Expr::one_minus(adjusted)
    } else {
        adjusted
    };
    let i = ch as usize;
    let unadjusted = std::mem::replace(&mut state.channels[i], Expr::scalar(0.));
    state.channels[i] = blend(
        layer.blend,
        unadjusted,
        adjusted,
        coverage(Expr::scalar(1.)),
    );
}

/// Blends texture `t`'s value over `below` in `ch`. A stitch hole takes its
/// opacity times its strength off (STM-18), where Subtract otherwise fades
/// towards the full difference. That stops at 0, but as a dent it goes on
/// down from a flat surface (STM-14).
fn blend_texture(
    t: &TextureLayer,
    mode: BlendMode,
    ch: Ch,
    below: Expr,
    value: Expr,
    coverage: Expr,
) -> Expr {
    if !matches!(t.source, TextureSource::StitchHoles(_)) || mode != BlendMode::Subtract {
        return blend(mode, below, value, coverage);
    }
    let taken = Expr::mix(Mix::Subtract, coverage, below, value);
    if matches!(ch, Ch::Bump | Ch::Displacement) {
        taken
    } else {
        Expr::mix(Mix::Lighten, Expr::scalar(1.), taken, Expr::scalar(0.))
    }
}

/// Folds an RGBA texture layer: its colour as Diffuse Color, and a hard cut
/// by its alpha.
fn fold_rgba(
    t: &TextureLayer,
    layer: &crate::shader_tree::Layer,
    ctx: &Context,
    drives: &[(&'static str, Expr)],
    state: &mut Surface,
    coverage: &dyn Fn(Expr) -> Expr,
) {
    let below = Below {
        state,
        own: Some(Ch::DiffuseColor),
        drives,
    };
    let Some((v, a)) = texture_value(t, true, layer.invert, ctx, below) else {
        return;
    };
    let i = Ch::DiffuseColor as usize;
    let below = std::mem::replace(&mut state.channels[i], Expr::scalar(0.));
    state.channels[i] = blend(layer.blend, below, v, coverage(a.clone()));
    let i = Ch::RgbaCut as usize;
    let below = std::mem::replace(&mut state.channels[i], Expr::scalar(0.));
    state.channels[i] = blend(
        BlendMode::Normal,
        below,
        Expr::step_below(a, 0.5),
        coverage(Expr::scalar(1.)),
    );
}

impl ShaderTree {
    /// Folds the whole tree for one polygon context (§8).
    pub fn evaluate(&self, ctx: &Context) -> Surface {
        let mut left_out = self.above_winning_shader(ctx);
        left_out.extend(self.over_baked(ctx));
        let mut surface = self.fold(None, Surface::start(), ctx, &Fold::plain(&left_out));
        self.stack_graphs(ctx, &left_out, &mut surface);
        surface.baked = self.baked_value();
        surface
    }

    /// Fold viewport material values and resolve the Curvature layer opt-in.
    pub fn evaluate_for_viewport(&self, ctx: &Context) -> Surface {
        let above = self.above_winning_shader(ctx);
        let mut surface = self.fold(None, Surface::start(), ctx, &Fold::plain(&above));
        surface.viewport_curvature = self.nodes.iter().any(|node| {
            matches!(
                &node.kind,
                NodeKind::Texture(TextureLayer { source: TextureSource::Occlusion(o), .. })
                    if o.kind == crate::process_occlusion::OcclusionType::Curvature
            ) && !above.contains(&node.id)
                && self.layer_reaches(node.id, ctx)
        });
        surface
    }

    /// Whether the topmost Material that reaches a polygon is Double Sided.
    /// Only texture bakes from other meshes ask: renders show both sides.
    pub fn double_sided(&self, ctx: &Context) -> bool {
        self.top_material(ctx).is_some_and(|m| m.double_sided)
    }

    /// Whether Section Cuts cut a polygon: Clip Enable of the topmost
    /// Material that reaches it.
    pub fn clip_enable(&self, ctx: &Context) -> bool {
        self.top_material(ctx).is_none_or(|m| m.more.clip_enable)
    }

    fn top_material(&self, ctx: &Context) -> Option<&MaterialChannels> {
        let above = self.above_winning_shader(ctx);
        self.rows(&|_| false)
            .into_iter()
            .find_map(|(node, _)| match &node.kind {
                NodeKind::Material(m)
                    if !above.contains(&node.id) && self.layer_reaches(node.id, ctx) =>
                {
                    Some(&**m)
                }
                _ => None,
            })
    }

    /// Whether layer `id` and everything around it is on and reaches a
    /// polygon.
    pub(super) fn layer_reaches(&self, id: NodeId, ctx: &Context) -> bool {
        let mut at = Some(id);
        for _ in 0..=self.nodes.len() {
            let Some(node) = at.and_then(|id| self.get(id)) else {
                return true;
            };
            if !node.layer.enable || node.layer.opacity <= 0. {
                return false;
            }
            if let NodeKind::Group(group) = &node.kind
                && (!mask_matches(group, ctx)
                    || (group.apply_to_sub_group
                        && group.is_untagged()
                        && !self.tagged_group_inside_matches(node.id, ctx)))
            {
                return false;
            }
            at = node.parent;
        }
        false
    }

    /// Whether layer `id` reaches a polygon: every Material Group around
    /// it matches the context (Auto Size uses this).
    pub fn layer_applies(&self, id: NodeId, ctx: &Context) -> bool {
        let mut at = self.get(id).and_then(|n| n.parent);
        for _ in 0..=self.nodes.len() {
            let Some(node) = at.and_then(|a| self.get(a)) else {
                return true;
            };
            if let NodeKind::Group(g) = &node.kind
                && !mask_matches(g, ctx)
            {
                return false;
            }
            at = node.parent;
        }
        false
    }

    /// Tier 1 G-19: Material and texture layers above the topmost
    /// applicable Shader (in panel order) don't surface the polygon; only
    /// layers below it count. Masks keep working wherever they sit, and
    /// Groups/Folders still blend what they hold below the shader.
    pub(super) fn above_winning_shader(&self, ctx: &Context) -> std::collections::HashSet<NodeId> {
        // A shader applies when it and every layer around it are enabled
        // and every Material Group around it matches.
        let applies = |id: NodeId| {
            let mut at = Some(id);
            for _ in 0..=self.nodes.len() {
                let Some(node) = at.and_then(|a| self.get(a)) else {
                    return true;
                };
                if !node.layer.enable {
                    return false;
                }
                if let NodeKind::Group(g) = &node.kind
                    && !mask_matches(g, ctx)
                {
                    return false;
                }
                at = node.parent;
            }
            false
        };
        // Stops at the shader, usually the top row: this runs for every
        // material whenever one changes.
        let mut above = std::collections::HashSet::new();
        for (n, _) in self.walk(|_| false) {
            let surfaces = match &n.kind {
                NodeKind::Shader(_) if applies(n.id) => return above,
                NodeKind::Material(_) | NodeKind::NodeMaterial(_) => true,
                NodeKind::Texture(t) => !matches!(
                    t.effect,
                    TextureEffect::LayerMask | TextureEffect::GroupMask
                ),
                _ => false,
            };
            if surfaces {
                above.insert(n.id);
            }
        }
        Default::default()
    }

    /// Folds `parent`'s children bottom to top onto `state`, as `how` says.
    pub(super) fn fold(
        &self,
        parent: Option<NodeId>,
        mut state: Surface,
        ctx: &Context,
        how: &Fold,
    ) -> Surface {
        let children: Vec<_> = self.children(parent).collect();
        // A Layer Mask waiting for the layer directly above it.
        let mut pending: Option<Expr> = None;
        // The texture layer just folded, for a Process layer above it.
        let mut last: Option<Folded> = None;
        for node in children.into_iter().rev() {
            if !node.layer.enable {
                continue;
            }
            let below_layer = last.take();
            let drives = self.texture_drives(node);
            let layer = &node.layer;
            // A nested mask counts instead of the one below (NMK-26).
            let below_mask = pending.take();
            let mask = self.nested_layer_mask(node.id, ctx, &state).or(below_mask);
            if how.skip.contains(&node.id) {
                continue;
            }
            let coverage = |extra: Expr| {
                let c = Expr::times(Expr::scalar(layer.opacity), extra);
                match &mask {
                    Some(m) => Expr::times(c, m.clone()),
                    None => c,
                }
            };
            match &node.kind {
                NodeKind::RenderOutput(_) => {}
                // Process (process / occlusion §1): redo the texture layer
                // directly below with its value adjusted, then blend that
                // over the unadjusted result with the Process layer's own
                // mode, opacity and invert. Nothing below: nothing (PQ-3).
                NodeKind::Texture(TextureLayer {
                    source: TextureSource::Process(p),
                    effect,
                    ..
                }) => {
                    if let (Some(prev), Some(ch)) = (below_layer, Ch::of_effect(*effect)) {
                        fold_process(p, layer, prev, ch, &mut state, &coverage);
                    }
                }
                // NM-13: a texture layer driving a Node Material's exposed
                // input below it; nothing below with that input: nothing.
                NodeKind::Texture(t) if t.node_input.is_some() => {
                    self.fold_node_input(t, layer, ctx, &drives, &mut state, &coverage);
                }
                NodeKind::NodeMaterial(m) => {
                    if let Some(used) = self.node_use(node.id, m, coverage(Expr::scalar(1.))) {
                        state.show_graph(used, how);
                    }
                }
                NodeKind::Texture(t) => match t.effect {
                    TextureEffect::LayerMask => {
                        pending = self.layer_mask(node, t, mask.clone(), ctx, &state);
                    }
                    // Folded by the enclosing group (§8 item 6).
                    TextureEffect::GroupMask => {}
                    // Cut-out effects v1: Diffuse Color from the layer's
                    // colour, as a Diffuse Color layer would fold it, and a
                    // hard cut where its alpha is below 50 % (SQ-1).
                    TextureEffect::Rgba => {
                        fold_rgba(t, layer, ctx, &drives, &mut state, &coverage);
                        state.cover_graph(&coverage(Expr::scalar(1.)), false);
                    }
                    effect => {
                        let Some(ch) = Ch::of_effect(effect) else {
                            continue;
                        };
                        let below = Below {
                            state: &state,
                            own: Some(ch),
                            drives: &drives,
                        };
                        let Some((v, a)) =
                            texture_value(t, ch.is_color(), layer.invert, ctx, below)
                        else {
                            continue;
                        };
                        let i = ch as usize;
                        let below = std::mem::replace(&mut state.channels[i], Expr::scalar(0.));
                        let cov = coverage(a);
                        if ch.shows() {
                            state.cover_graph(&cov, false);
                        }
                        last = Some(Folded {
                            ch,
                            below: below.clone(),
                            value: v.clone(),
                            coverage: cov.clone(),
                            blend: layer.blend,
                        });
                        state.channels[i] = blend_texture(t, layer.blend, ch, below, v, cov);
                    }
                },
                NodeKind::Material(m) => {
                    self.fold_material(node.id, m, layer, &mut state, coverage(Expr::scalar(1.)));
                }
                NodeKind::Shader(s) => {
                    // Topmost applicable shader wins (§8 item 8), section
                    // by section: a switched-off section comes from the
                    // shader below (SH-1).
                    state.shader = s.over(&state.shader);
                    state.shader_mask = mask;
                }
                NodeKind::Group(_) | NodeKind::Folder => {
                    if let NodeKind::Group(g) = &node.kind
                        && !mask_matches(g, ctx)
                    {
                        continue;
                    }
                    // Apply to Sub-Group (group extras §2): an untagged group
                    // applies only where a tagged group inside it matches.
                    if let NodeKind::Group(g) = &node.kind
                        && g.apply_to_sub_group
                        && g.is_untagged()
                        && !self.tagged_group_inside_matches(node.id, ctx)
                    {
                        continue;
                    }
                    self.fold_group(node, ctx, how, &mut state, &coverage);
                }
            }
        }
        state
    }

    /// What texture layer `t` lets through as a layer mask: laid over an
    /// open mask with its own blend mode and opacity, like any layer.
    /// `under` is the Layer Mask directly below it, which masks this one
    /// (NMK-12, 23, 24).
    fn layer_mask(
        &self,
        node: &crate::shader_tree::Node,
        t: &TextureLayer,
        under: Option<Expr>,
        ctx: &Context,
        state: &Surface,
    ) -> Option<Expr> {
        let layer = &node.layer;
        let drives = self.texture_drives(node);
        let below = Below {
            state,
            own: None,
            drives: &drives,
        };
        let (v, a) = mask_value(t, layer.invert, ctx, below)?;
        let mut cover = Expr::times(Expr::scalar(layer.opacity), a);
        if let Some(under) = under {
            cover = Expr::times(cover, under);
        }
        let stronger = can_pass_one(&cover);
        let mask = blend(layer.blend, Expr::scalar(1.), v, cover);
        // Over a mask that is stronger than full it can fall below 0,
        // which counts as 0 (NMK-24).
        Some(if stronger {
            Expr::mix(Mix::Lighten, Expr::scalar(1.), mask, Expr::scalar(0.))
        } else {
            mask
        })
    }

    /// The mask nested in layer `id`: the same as a Layer Mask directly
    /// below it, whatever its own effect (NMK-03, NMK-10).
    fn nested_layer_mask(&self, id: NodeId, ctx: &Context, state: &Surface) -> Option<Expr> {
        let node = self.nested_mask(id).filter(|n| n.layer.enable)?;
        let NodeKind::Texture(t) = &node.kind else {
            return None;
        };
        let t = TextureLayer {
            effect: TextureEffect::LayerMask,
            ..t.clone()
        };
        self.layer_mask(node, &t, None, ctx, state)
    }

    /// Folds Material layer `m` over every channel it has.
    fn fold_material(
        &self,
        id: NodeId,
        m: &MaterialChannels,
        layer: &crate::shader_tree::Layer,
        state: &mut Surface,
        c: Expr,
    ) {
        state.rescale_specular(m.shading_model);
        state.cover_graph(&c, true);
        let own = self.kit_shader(id, m);
        let whole = layer.blend == BlendMode::Normal && c == Expr::scalar(1.);
        state.kit = KitShader::over(state.kit.take(), own, whole);
        for ch in Ch::ALL {
            if ch.is_texture_only() {
                continue;
            }
            let i = ch as usize;
            let below = std::mem::replace(&mut state.channels[i], Expr::scalar(0.));
            // NE-03: a wire from a free node drives the channel;
            // the layer's own value stays stored.
            let value = self
                .driven_value(id, ch)
                .unwrap_or_else(|| Expr::Const(material_value(m, ch)));
            state.channels[i] = blend(layer.blend, below, value, c.clone());
        }
        state.shading_model = m.shading_model;
        state.match_specular = m.match_specular;
        state.use_refractive_index = m.more.use_refractive_index;
        state.thin_walled = m.openpbr.thin_walled;
        state.subsurface_uses_diffuse = m.openpbr.subsurface_uses_diffuse;
    }

    /// The shader a kit adds to Material layer `id`, if it has one.
    fn kit_shader(&self, id: NodeId, m: &MaterialChannels) -> Option<std::sync::Arc<KitShader>> {
        let kit = self.get(id)?.extras.kit.as_deref()?;
        Some(std::sync::Arc::new(KitShader {
            kind: kit.kind.clone(),
            version: kit.version,
            values: kit.values.clone(),
            coat_darkening: m.openpbr.coat_darkening,
            coat_anisotropy: m.openpbr.coat_roughness_anisotropy,
            mixed: false,
            inputs: Vec::new(),
        }))
    }

    /// Node Material layer `layer` as it covers the surface; `None` when it
    /// shows nothing, so the one below stays.
    fn node_use(
        &self,
        layer: NodeId,
        m: &crate::shader_tree::NodeMaterialLayer,
        coverage: Expr,
    ) -> Option<NodeUse> {
        let g = self.node_graphs.get(m.graph?)?;
        // Unknown nodes (NM-03) don't render: the layers below show.
        if !g.unsupported().is_empty() || coverage == Expr::scalar(0.) {
            return None;
        }
        Some(NodeUse {
            layer,
            graph: g.id,
            coverage,
            values: g
                .material
                .exposed
                .iter()
                .map(|e| (e.name.clone(), ShaderTree::exposed_value(m, e)))
                .collect(),
            drivers: Vec::new(),
        })
    }

    /// Folds what is inside group or folder `node` as one layer over every
    /// channel of `state` (§8 item 7).
    fn fold_group(
        &self,
        node: &crate::shader_tree::Node,
        ctx: &Context,
        how: &Fold,
        state: &mut Surface,
        coverage: &dyn Fn(Expr) -> Expr,
    ) {
        let layer = &node.layer;
        let group_mask = self.group_mask(node.id, ctx, state);
        let mut start = state.clone();
        if let NodeKind::Group(g) = &node.kind {
            // Nested Scales multiply (XQ-2).
            let sc = &g.scale;
            let on = [
                sc.uv,
                sc.size,
                sc.bump_amplitude,
                sc.absorption_distance,
                sc.displacement_distance,
                sc.subsurface_distance,
            ];
            for (k, on) in on.into_iter().enumerate() {
                if on {
                    start.scale[k] *= sc.scale;
                }
            }
        }
        let mut inner = self.fold(Some(node.id), start, ctx, how);
        // The material distances of the surfaces in the group
        // (group extras §1), wherever their material sits.
        if let NodeKind::Group(g) = &node.kind
            && g.scale.scale != 1.
        {
            let sc = &g.scale;
            for (on, ch) in [
                (sc.bump_amplitude, Ch::BumpAmplitude),
                (sc.absorption_distance, Ch::AbsorptionDistance),
                (sc.displacement_distance, Ch::DisplacementDistance),
                (sc.subsurface_distance, Ch::SubsurfaceDistance),
            ] {
                if on {
                    let i = ch as usize;
                    let v = std::mem::replace(&mut inner.channels[i], Expr::scalar(0.));
                    let scale = inner.material_scale(ch, sc.scale);
                    inner.channels[i] = Expr::times(v, scale);
                }
            }
        }
        // The group acts as one layer over every channel (§8 item 7); a
        // graph shown alone from inside it isn't mixed with what lies
        // under the group: its coverage does that.
        let c = coverage(group_mask);
        let alone = inner.shows_alone() && !state.shows_alone();
        for (i, value) in std::mem::take(&mut inner.channels).into_iter().enumerate() {
            let below = std::mem::replace(&mut state.channels[i], Expr::scalar(0.));
            state.channels[i] = if alone {
                value
            } else {
                blend(layer.blend, below, value, c.clone())
            };
        }
        if inner.shader != state.shader || inner.shader_mask != state.shader_mask {
            state.shader = inner.shader.clone();
            state.shader_mask = inner.shader_mask.take();
        }
        state.take_graphs(&mut inner, &c, alone);
        state.shading_model = inner.shading_model;
        if inner.kit != state.kit {
            let whole = alone || (layer.blend == BlendMode::Normal && c == Expr::scalar(1.));
            state.kit = KitShader::over(state.kit.take(), inner.kit.take(), whole);
        }
        state.match_specular = inner.match_specular;
        state.use_refractive_index = inner.use_refractive_index;
        state.thin_walled = inner.thin_walled;
        state.subsurface_uses_diffuse = inner.subsurface_uses_diffuse;
    }

    /// Blends texture layer `t` into the driver of the Node Material input
    /// it names (NM-13).
    fn fold_node_input(
        &self,
        t: &TextureLayer,
        layer: &crate::shader_tree::Layer,
        ctx: &Context,
        drives: &[(&'static str, Expr)],
        state: &mut Surface,
        coverage: &dyn Fn(Expr) -> Expr,
    ) {
        let name = t.node_input.as_deref().map_or("", String::as_str);
        let Some(kind) = state.node.as_ref().and_then(|n| {
            self.node_graphs
                .get(n.graph)
                .and_then(|g| g.exposed(name))
                .map(|e| e.value_kind())
        }) else {
            return;
        };
        let color = kind != crate::node_graph::ValueKind::Float;
        let below = Below {
            state,
            own: None,
            drives,
        };
        let Some((v, a)) = texture_value(t, color, layer.invert, ctx, below) else {
            return;
        };
        let cov = coverage(a);
        let node = state.node.as_mut().expect("checked");
        let under = node.driver(name).cloned().unwrap_or_else(|| {
            let v = kind.fit(node.values.get(name).map_or(&[][..], |v| v));
            if color {
                Expr::Const([v[0], v[1], v[2]])
            } else {
                Expr::scalar(v[0])
            }
        });
        let value = blend(layer.blend, under, v, cov);
        node.drivers.retain(|(n, _)| n != name);
        node.drivers.push((name.to_string(), value));
    }

    /// Whether a group with a tag (item or polygon tag) somewhere inside
    /// `group` matches this context.
    fn tagged_group_inside_matches(&self, group: NodeId, ctx: &Context) -> bool {
        self.nodes.iter().any(|n| {
            n.id != group
                && self.is_within(n.id, group)
                && matches!(&n.kind, NodeKind::Group(g) if !g.is_untagged() && mask_matches(g, ctx))
        })
    }

    /// A group's Group Mask layers folded with their own blend modes,
    /// starting from full coverage (§8 item 6).
    fn group_mask(&self, group: NodeId, ctx: &Context, state: &Surface) -> Expr {
        let mut m = Expr::scalar(1.);
        let masks: Vec<_> = self.children(Some(group)).collect();
        for node in masks.into_iter().rev() {
            let NodeKind::Texture(t) = &node.kind else {
                continue;
            };
            if !node.layer.enable || t.effect != TextureEffect::GroupMask {
                continue;
            }
            let drives = self.texture_drives(node);
            let below = Below {
                state,
                own: None,
                drives: &drives,
            };
            if let Some((v, a)) = texture_value(t, false, node.layer.invert, ctx, below) {
                let c = Expr::times(Expr::scalar(node.layer.opacity), a);
                m = blend(node.layer.blend, m, v, c);
            }
        }
        m
    }
}

#[cfg(test)]
#[path = "measured_tests.rs"]
mod measured_tests;
