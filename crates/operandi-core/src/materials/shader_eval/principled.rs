//! Mapping folded channels onto Cycles' principled surface inputs.
use super::*;

/// Inputs of Cycles' principled surface, in the order the C bridge names
/// them (operandi_cycles.h, `OC_INPUT_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    BaseColor,
    Metallic,
    Roughness,
    Ior,
    Alpha,
    DiffuseRoughness,
    SubsurfaceWeight,
    SubsurfaceRadius,
    SubsurfaceScale,
    SpecularIorLevel,
    SpecularTint,
    Anisotropic,
    TransmissionWeight,
    SheenWeight,
    CoatWeight,
    CoatRoughness,
    EmissionColor,
    EmissionStrength,
    /// Subsurface Phase as Cycles' anisotropy (XQ-4).
    SubsurfaceAnisotropy,
    // The OpenPBR inputs (OPM-03, native v41, Cycles ABI 19). Each is
    // only given when it differs from Cycles' own default, so surfaces
    // that don't use them translate as before.
    CoatTint,
    CoatIor,
    SheenTint,
    SheenRoughness,
    /// Nanometres.
    ThinFilmThickness,
    ThinFilmIor,
    DispersionScale,
    DispersionAbbe,
}
impl Input {
    pub const COUNT: usize = 27;
    /// Cycles' Principled BSDF socket (OC_INPUT_* order in
    /// operandi_cycles.h, checked against the pinned Cycles, OPM-Q07).
    pub fn socket(self) -> &'static str {
        use Input::*;
        match self {
            BaseColor => "Base Color",
            Metallic => "Metallic",
            Roughness => "Roughness",
            Ior => "IOR",
            Alpha => "Alpha",
            DiffuseRoughness => "Diffuse Roughness",
            SubsurfaceWeight => "Subsurface Weight",
            SubsurfaceRadius => "Subsurface Radius",
            SubsurfaceScale => "Subsurface Scale",
            SpecularIorLevel => "Specular IOR Level",
            SpecularTint => "Specular Tint",
            Anisotropic => "Anisotropic",
            TransmissionWeight => "Transmission Weight",
            SheenWeight => "Sheen Weight",
            CoatWeight => "Coat Weight",
            CoatRoughness => "Coat Roughness",
            EmissionColor => "Emission Color",
            EmissionStrength => "Emission Strength",
            SubsurfaceAnisotropy => "Subsurface Anisotropy",
            CoatTint => "Coat Tint",
            CoatIor => "Coat IOR",
            SheenTint => "Sheen Tint",
            SheenRoughness => "Sheen Roughness",
            ThinFilmThickness => "Thin Film Thickness",
            ThinFilmIor => "Thin Film IOR",
            DispersionScale => "Transmission Dispersion Scale",
            DispersionAbbe => "Transmission Dispersion Abbe Number",
        }
    }
    /// Inputs that are colours: their pictures are read as sRGB. Every
    /// other input is a number (roughness, metal, alpha...) whose pictures
    /// are read as plain data, as Blender's Non-Color does.
    pub fn is_colour(self) -> bool {
        matches!(
            self,
            Input::BaseColor
                | Input::SubsurfaceRadius
                | Input::SpecularTint
                | Input::EmissionColor
                | Input::CoatTint
                | Input::SheenTint
        )
    }
}

/// A surface as the principled shader's inputs, plus the shader settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Principled {
    pub inputs: Vec<(Input, Expr)>,
    pub shader: ShaderChannels,
    /// The surface relief (G-07): what the renderer's Bump node reads as its
    /// height, in scene units (folded bump height × Bump Amplitude), with
    /// Distance 1 and Strength 1. `None` when the height has no slope.
    pub bump: Option<Expr>,
    /// The folded tangent-space normal colour, `None` when flat. It needs
    /// UVs ([`Principled::without_uvs`] drops it).
    pub normal_map: Option<Expr>,
    /// How far the surface moves along its normal, in scene units:
    /// clamp(folded displacement, −1, 1) × Displacement Distance. `None`
    /// when it is 0 everywhere.
    pub displacement: Option<Expr>,
    /// How much of the bump and normal map the clear coat follows (G-03,
    /// Clearcoat Bump, 0..1).
    pub coat_bump: f64,
    /// The see-through part, `None` when Transparent Amount is 0
    /// everywhere. The output is then a Mix Shader of the principled
    /// surface (factor 0) and this (factor 1), and the principled Alpha
    /// becomes an outer mix with a clear Transparent BSDF instead.
    pub see_through: Option<SeeThrough>,
    /// Rounded Edge Width in metres (Cycles' Bevel normal), `None` for 0.
    pub rounded_edge: Option<f64>,
    /// Absorption Distance on a see-through Glass: Beer's-law absorption
    /// as Cycles' Volume Absorption (colour, density per metre).
    pub absorption: Option<([f64; 3], f64)>,
    /// OpenPBR transmission_scatter inside a see-through Glass (OPM-03):
    /// Cycles' Volume Scatter (colour, density per metre, anisotropy).
    pub scatter: Option<([f64; 3], f64, f64)>,
    /// geometry_thin_walled: Cycles' Thin Wall, and the see-through part
    /// is a thin principled glass with no inside.
    pub thin_walled: bool,
    /// The see-through Glass is built as a principled transmission (for
    /// dispersion or a thin wall, which Cycles' Glass BSDF lacks).
    pub glass_principled: bool,
    /// A Node Material mixed over the whole surface (NM-31).
    pub node: Option<NodeUse>,
    /// The graphs with the layers above them mixed in: rendered in the
    /// place of `node` when there is one (GST-01..08). Not part of the saved
    /// MaterialX form, which holds the layers alone.
    pub stack: Option<std::sync::Arc<GraphStack>>,
    /// The kit shader chosen as the Shading Model, for the kit's renderer.
    pub kit: Option<std::sync::Arc<KitShader>>,
    /// Material values the render's outputs write (material_values.rs),
    /// empty unless asked for with [`Surface::principled_with_values`].
    pub values: Vec<(crate::material_values::MaterialValue, Expr)>,
}

/// What the see-through part of a transparent surface is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeeThroughKind {
    /// Refractive Index 1.0: a Transparent BSDF (no bending).
    Transparent,
    /// Refractive Index above 1.0 (or textured): a Glass BSDF.
    Glass,
}

/// The see-through part of a transparent surface (translation map v0.1,
/// fix 3).
#[derive(Clone, Debug, PartialEq)]
pub struct SeeThrough {
    pub kind: SeeThroughKind,
    /// Transparent Amount: the Mix Shader's factor.
    pub amount: Expr,
    /// Transparent Color; Diffuse Color never tints this part.
    pub color: Expr,
    /// Refractive Index (Glass only).
    pub ior: Expr,
    /// Refraction Roughness (Glass only).
    pub roughness: Expr,
}

/// The IOR every surface reflects with; Specular IOR Level then scales its
/// straight-on reflectance (0.04 at level 0.5) in a straight line.
pub const SPECULAR_IOR: f64 = 1.5;
/// The straight-on reflectance [`SPECULAR_IOR`] gives at Specular IOR
/// Level 1: what a Principled material reflects at Specular Amount 100 %.
pub const PRINCIPLED_F0: f64 = 0.08;
/// The most an index can reflect straight on in Cycles (`ior_from_F0`).
const MAX_F0: f64 = 0.99;

/// The index of refraction reflecting `f0` straight on, up to 99 %.
pub fn index_for_reflectance(f0: f64) -> f64 {
    let s = f0.clamp(0., MAX_F0).sqrt();
    (1. + s) / (1. - s)
}

impl Principled {
    /// The inputs that change the render: subsurface radius and scale go
    /// when there is no subsurface, coat roughness when there is no coat.
    /// Two surfaces that normalise the same render the same.
    pub fn normalized(&self) -> Principled {
        let zero = |input: Input| {
            self.inputs
                .iter()
                .any(|(i, e)| *i == input && *e == Expr::scalar(0.))
        };
        let no_subsurface = zero(Input::SubsurfaceWeight);
        let no_coat = zero(Input::CoatWeight);
        let no_sheen = zero(Input::SheenWeight);
        Principled {
            inputs: self
                .inputs
                .iter()
                .filter(|(i, _)| match i {
                    Input::SubsurfaceRadius | Input::SubsurfaceScale => !no_subsurface,
                    Input::CoatRoughness | Input::CoatTint | Input::CoatIor => !no_coat,
                    Input::SheenTint | Input::SheenRoughness => !no_sheen,
                    _ => true,
                })
                .cloned()
                .collect(),
            shader: self.shader.clone(),
            bump: self.bump.clone(),
            normal_map: self.normal_map.clone(),
            displacement: self.displacement.clone(),
            // Only matters when something tilts the normal.
            coat_bump: if self.bump.is_some() || self.normal_map.is_some() {
                self.coat_bump
            } else {
                1.
            },
            see_through: self.see_through.clone(),
            rounded_edge: self.rounded_edge,
            absorption: self.absorption,
            scatter: self.scatter,
            thin_walled: self.thin_walled,
            glass_principled: self.glass_principled,
            node: self.node.clone(),
            stack: self.stack.clone(),
            kit: self.kit.clone(),
            values: self.values.clone(),
        }
    }
    /// The surface as its MaterialX form holds it: without the graphs'
    /// stack, which is made again from the layers, and a kit's shader,
    /// which only its renderer knows.
    pub fn without_stack(mut self) -> Principled {
        self.stack = None;
        self.kit = None;
        self
    }
    /// The surface on a mesh without UVs: a normal map has no tangent
    /// space there, so it does nothing (G-07). Bump and displacement stay.
    pub fn without_uvs(mut self) -> Principled {
        self.normal_map = None;
        self
    }
    /// Normalised surfaces that render as the studio clay (ST-Q11): the
    /// default tree's, and the default before Tier 1 changed the Base
    /// Material's starting values, so older files keep their clay.
    pub fn clay_surfaces() -> Vec<Principled> {
        let ctx = Context {
            item: 0,
            ancestors: &[],
            material: crate::material::DEFAULT_MATERIAL,
            part: None,
            sets: &[],
            locators: &[],
        };
        let mut old = ShaderTree::default();
        for node in &mut old.nodes {
            if let NodeKind::Material(m) = &mut node.kind {
                **m = MaterialChannels::before_tier1();
            }
        }
        [ShaderTree::default(), old]
            .iter()
            .map(|t| t.evaluate(&ctx).principled().normalized())
            .collect()
    }
}

impl Surface {
    /// The colour the viewport draws: Diffuse Color × Diffuse Amount, but
    /// Diffuse Color alone on a Principled material, as in renders
    /// (DFA-01; Jason, 2026-12-23). Layers on Diffuse Amount don't count
    /// there either.
    pub fn viewport_base(&self) -> Expr {
        let colour = self.get(Ch::DiffuseColor).clone();
        match self.shading_model {
            ShadingModel::Principled => colour,
            ShadingModel::PhysicallyBased
            | ShadingModel::Traditional
            | ShadingModel::EnergyConserving => {
                Expr::times(colour, self.get(Ch::DiffuseAmount).clone())
            }
        }
    }
    /// Maps the folded channels onto Cycles (research hand-off "shader
    /// settings -> Cycles translation map v0.1", 2026-11-06, fixes 1-4):
    /// - Base Color = Diffuse Color; Diffuse Amount is ignored, except by
    ///   the Physically Based model (Diffuse Color × Diffuse Amount).
    /// - Specular Amount is a straight line. Principled reflects 0.04
    ///   straight on at 50 % and 0.08 at 100 %; the other models reflect
    ///   the amount itself (SPA-01, [`Surface::specular_index`]).
    /// - With Match Specular on (the default), Reflection Amount, Color and
    ///   Fresnel do nothing. Off (provisional, ST-Q27): Reflection Amount
    ///   splits by Reflection Fresnel (G-02) into Metallic and the Coat.
    /// - Transparent Amount mixes in a see-through BSDF ([`SeeThrough`]);
    ///   it never feeds the principled Transmission.
    /// - Specular Fresnel isn't used: the principled shader is always
    ///   Fresnel-weighted (100 %, the default).
    /// - Alpha = 1 − Dissolve, × 0 where Stencil or an RGBA layer cuts, × a
    ///   Layer Mask under the shader. The shader's Alpha Type Constant is
    ///   not in it: the renderer holds the surface out instead (it stays
    ///   visible, only the picture's alpha changes).
    /// - Luminous Color × Luminous Intensity is the emission.
    /// - Traditional and Energy Conserving otherwise translate as
    ///   Principled (provisional, ST-Q28).
    pub fn principled(&self) -> Principled {
        use Input::*;
        let c = |ch: Ch| self.get(ch).clone();
        let base = match self.shading_model {
            ShadingModel::PhysicallyBased => Expr::times(c(Ch::DiffuseColor), c(Ch::DiffuseAmount)),
            ShadingModel::Principled
            | ShadingModel::Traditional
            | ShadingModel::EnergyConserving => c(Ch::DiffuseColor),
        };
        // OpenPBR subsurface_color (OPM-Q01): Cycles scatters with the
        // Base Color, so it leans toward the albedo by Subsurface Amount
        // (exact at 0 and 100 %). Older files keep the Diffuse Color.
        let base = if self.subsurface_uses_diffuse {
            base
        } else {
            Expr::mix(
                Mix::Blend,
                c(Ch::SubsurfaceAmount),
                base,
                c(Ch::SubsurfaceAlbedo),
            )
        };
        let (metallic, coat) = self.metallic_and_coat();
        let (ior, level) = self.specular_index();
        let mut inputs = vec![
            (BaseColor, base),
            (Metallic, metallic),
            (Roughness, c(Ch::Roughness)),
            (DiffuseRoughness, c(Ch::DiffuseRoughness)),
            (SubsurfaceWeight, c(Ch::SubsurfaceAmount)),
            (SubsurfaceRadius, c(Ch::SubsurfaceColor)),
            (SubsurfaceScale, c(Ch::SubsurfaceDistance)),
            (SpecularTint, c(Ch::SpecularColor)),
            (Anisotropic, c(Ch::Anisotropy)),
            (SheenWeight, c(Ch::Sheen)),
            (CoatWeight, coat),
            (CoatRoughness, c(Ch::ClearcoatRoughness)),
            (EmissionColor, c(Ch::LuminousColor)),
            (EmissionStrength, c(Ch::LuminousIntensity)),
            (Ior, ior),
            (SpecularIorLevel, level),
        ];
        let amount = c(Ch::TransparentAmount);
        let see_through = (amount != Expr::scalar(0.)).then(|| {
            let ior = c(Ch::RefractiveIndex);
            // A textured index may bend somewhere, so it takes the Glass.
            let kind = match ior.constant() {
                Some(n) if n[0] <= 1. => SeeThroughKind::Transparent,
                _ => SeeThroughKind::Glass,
            };
            SeeThrough {
                kind,
                amount,
                color: c(Ch::TransparentColor),
                ior,
                roughness: c(Ch::RefractionRoughness),
            }
        });
        let see_through = shader_effect_only(self.shader.effect, &mut inputs, see_through);
        // Cut-out effects v1: Dissolve keeps 1 − v; Stencil above 50 % and
        // RGBA cuts remove the whole surface (SQ-2: for every ray).
        let mut alpha = Expr::one_minus(c(Ch::Dissolve));
        for cut in [Ch::Stencil, Ch::RgbaCut] {
            if c(cut) != Expr::scalar(0.) {
                alpha = Expr::times(alpha, Expr::one_minus(Expr::step_above(c(cut), 0.5)));
            }
        }
        if let Some(m) = &self.shader_mask {
            alpha = Expr::times(alpha, m.clone());
        }
        inputs.push((Alpha, alpha));
        crate::openpbr::cycles_extras(&c, &mut inputs);
        // XQ-4: anisotropy = 2 (phase − 0.5); left out at 0 (even).
        let phase = Expr::times(
            Expr::mix(
                Mix::Subtract,
                Expr::scalar(1.),
                c(Ch::SubsurfacePhase),
                Expr::scalar(0.5),
            ),
            Expr::scalar(2.),
        );
        if phase != Expr::scalar(0.) {
            inputs.push((SubsurfaceAnisotropy, phase));
        }
        let rounded_edge = c(Ch::RoundedEdge)
            .constant()
            .map(|v| v[0])
            .filter(|&w| w > 0.);
        // Beer's law inside a see-through part (OPM-03, OpenPBR
        // transmission_depth/scatter; Absorption Distance spec AD-01..03):
        // light keeps T^(x/D) after x metres inside. Index 1 surfaces
        // (a Transparent BSDF) absorb too (AD-01 uses one); a thin wall
        // has no inside.
        let (absorption, scatter) = match (&see_through, c(Ch::AbsorptionDistance).constant()) {
            (Some(st), Some(d)) if d[0] > 0. && !self.thin_walled => {
                match (st.color.constant(), c(Ch::TransmissionScatter).constant()) {
                    (Some(t), Some(sc)) => {
                        let aniso = c(Ch::ScatterAnisotropy).constant().map_or(0., |v| v[0]);
                        crate::openpbr::interior_volume(t, sc, aniso, d[0])
                    }
                    _ => (None, None),
                }
            }
            _ => (None, None),
        };
        // With an inside that tints, the surface itself passes light
        // untinted: the Transparent Color is reached only after the
        // Absorption Distance, not at every crossing (spec "Above 0").
        let mut see_through = see_through;
        if absorption.is_some()
            && let Some(st) = &mut see_through
        {
            st.color = Expr::scalar(1.);
        }
        // Render fix F4 (AD-02): at Absorption Distance 0 a solid takes on
        // the Transparent Color once, whatever its thickness. Light crosses
        // a closed object's surface twice (in and out), so each crossing
        // passes the square root. A thin wall is crossed once and keeps the
        // full colour. Provisional: a textured colour still tints at each
        // crossing (no square root in the expression set yet), and an open
        // single-sided sheet passes the root (AD-Q7).
        let at_zero = c(Ch::AbsorptionDistance)
            .constant()
            .is_some_and(|d| d[0] <= 0.);
        if at_zero
            && !self.thin_walled
            && let Some(st) = &mut see_through
            && let Some(t) = st.color.constant()
        {
            st.color = Expr::Const(t.map(|v| v.max(0.).sqrt()));
        }
        let thin_walled = self.thin_walled;
        let dispersion = inputs.iter().any(|(i, _)| *i == Input::DispersionScale);
        let film = inputs.iter().any(|(i, _)| *i == Input::ThinFilmThickness);
        // Dispersion, a thin wall or a film on the see-through part need
        // Cycles' principled transmission; a Transparent BSDF (index 1)
        // has no reflection for a film to colour (OpenPBR soap bubble).
        let glass_principled = see_through.is_some()
            && (dispersion
                || thin_walled
                || (film
                    && see_through
                        .as_ref()
                        .is_some_and(|st| st.kind == SeeThroughKind::Transparent)));
        if glass_principled && let Some(st) = &mut see_through {
            st.kind = SeeThroughKind::Glass;
        }
        Principled {
            inputs,
            shader: self.shader.clone(),
            bump: self.bump(),
            normal_map: self.normal_map(),
            displacement: self.displacement(),
            coat_bump: self
                .get(Ch::ClearcoatBump)
                .constant()
                .map_or(1., |v| v[0].clamp(0., 1.)),
            see_through,
            rounded_edge,
            absorption,
            scatter,
            thin_walled,
            glass_principled,
            // A Node Material nothing shows of renders as the layers.
            node: self.node.clone().filter(|n| n.coverage != Expr::scalar(0.)),
            stack: self.stack.clone(),
            kit: self.kit.as_ref().map(|k| {
                std::sync::Arc::new(KitShader {
                    inputs: crate::openpbr::kit_inputs(self, k),
                    ..(**k).clone()
                })
            }),
            values: Vec::new(),
        }
    }

    /// The index and Specular IOR Level the surface reflects with.
    ///
    /// Use Refractive Index (group extras §3): the material's own index;
    /// Specular Amount is then unused. Principled: IOR 1.5 at level
    /// Specular Amount. The other models reflect Specular Amount itself
    /// (SPA-01): the index that does, or for a textured amount the highest
    /// index, scaled down by the level, so that every value stays in the
    /// range other renderers and file formats take.
    fn specular_index(&self) -> (Expr, Expr) {
        let half = Expr::scalar(0.5);
        if self.use_refractive_index {
            return (self.get(Ch::RefractiveIndex).clone(), half);
        }
        let amount = self.get(Ch::SpecularAmount).clone();
        if self.shading_model == ShadingModel::Principled {
            return (Expr::scalar(SPECULAR_IOR), amount);
        }
        match amount.constant() {
            Some(f0) => (Expr::scalar(index_for_reflectance(f0[0])), half),
            None => (
                Expr::scalar(index_for_reflectance(MAX_F0)),
                Expr::times(amount, Expr::scalar(0.5 / MAX_F0)),
            ),
        }
    }

    /// The reflectance straight on per unit of Specular Amount (SPA-01).
    pub(crate) fn specular_scale(&self) -> f64 {
        match self.shading_model {
            ShadingModel::Principled => PRINCIPLED_F0,
            ShadingModel::Traditional
            | ShadingModel::EnergyConserving
            | ShadingModel::PhysicallyBased => 1.,
        }
    }

    /// The straight-on reflectance the principled surface's specular
    /// layer has (no angle dependence): Specular Amount ×
    /// [`Surface::specular_scale`], or ((n − 1) / (n + 1))² with Use
    /// Refractive Index on (Specular IOR Level 0.5 there).
    pub(crate) fn specular_f0(&self) -> Expr {
        if self.use_refractive_index {
            let n = self.get(Ch::RefractiveIndex).clone();
            let ratio = Expr::mix(
                Mix::Divide,
                Expr::scalar(1.),
                Expr::mix(Mix::Subtract, Expr::scalar(1.), n.clone(), Expr::scalar(1.)),
                Expr::plus(n, Expr::scalar(1.)),
            );
            Expr::times(ratio.clone(), ratio)
        } else {
            Expr::times(
                self.get(Ch::SpecularAmount).clone(),
                Expr::scalar(self.specular_scale()),
            )
        }
    }

    /// The principled Metallic and Coat Weight: the channels themselves
    /// with Match Specular on; off (ST-Q27), Reflection Amount split by
    /// Reflection Fresnel into the two.
    pub(crate) fn metallic_and_coat(&self) -> (Expr, Expr) {
        let c = |ch: Ch| self.get(ch).clone();
        if self.match_specular {
            (c(Ch::Metallic), c(Ch::ClearcoatAmount))
        } else {
            (
                Expr::plus(
                    c(Ch::Metallic),
                    Expr::times(
                        c(Ch::ReflectionAmount),
                        Expr::one_minus(c(Ch::ReflectionFresnel)),
                    ),
                ),
                Expr::plus(
                    c(Ch::ClearcoatAmount),
                    Expr::times(c(Ch::ReflectionAmount), c(Ch::ReflectionFresnel)),
                ),
            )
        }
    }

    /// One height from every bump layer, scaled by Bump Amplitude (G-07):
    /// the tilt grows with both. A constant height has no slope.
    pub(super) fn bump(&self) -> Option<Expr> {
        let height = self.get(Ch::Bump).clone();
        if height.constant().is_some() {
            return None;
        }
        let amplitude = self.get(Ch::BumpAmplitude).clone();
        if amplitude == Expr::scalar(0.) {
            return None;
        }
        Some(Expr::times(height, amplitude))
    }

    pub(super) fn normal_map(&self) -> Option<Expr> {
        let n = self.get(Ch::NormalMap);
        (*n != Expr::Const(FLAT_NORMAL)).then(|| n.clone())
    }

    /// The folded displacement clamped to ±1 (the clamp applies to the
    /// result, not to each layer), times Displacement Distance.
    pub(super) fn displacement(&self) -> Option<Expr> {
        let d = self.get(Ch::Displacement).clone();
        let distance = self.get(Ch::DisplacementDistance).clone();
        if d == Expr::scalar(0.) || distance == Expr::scalar(0.) {
            return None;
        }
        let low = Expr::mix(Mix::Lighten, Expr::scalar(1.), d, Expr::scalar(-1.));
        let clamped = Expr::mix(Mix::Darken, Expr::scalar(1.), low, Expr::scalar(1.));
        let out = Expr::times(clamped, distance);
        (out != Expr::scalar(0.)).then_some(out)
    }
}

impl crate::Scene {
    /// The tree renders use: the scene's own, or for a scene whose tree was
    /// never edited (older files), the default tree with the scene's
    /// materials mapped in, so those files render as before.
    pub fn render_shader_tree(&self) -> std::borrow::Cow<'_, ShaderTree> {
        match self.mapped_default_tree() {
            Ok(Some(tree)) => std::borrow::Cow::Owned(tree),
            _ => std::borrow::Cow::Borrowed(&self.shader_tree),
        }
    }
    /// Makes the tree renders use the scene's own, so an edit starts from
    /// what they already show. A tree that is already its own stays shared.
    pub(crate) fn adopt_render_tree(&mut self) {
        if let Ok(Some(tree)) = self.mapped_default_tree() {
            self.shader_tree = tree.into();
        }
    }
    /// An item's id followed by the ids of the items above it.
    pub fn item_ancestors(&self, item: u64) -> Vec<u64> {
        let mut out = Vec::new();
        let mut at = self.item(item).and_then(|i| i.parent);
        while let Some(id) = at {
            if out.contains(&id) {
                break;
            }
            out.push(id);
            at = self.item(id).and_then(|i| i.parent);
        }
        out
    }
}
