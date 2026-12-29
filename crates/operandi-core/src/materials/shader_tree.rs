//! Shader tree, first slice (ST-1, specifications/shader-tree-2026-11-05).
//!
//! One tree per scene holds every surfacing, shading and render-output
//! layer. This slice is the data model only: item types, their channels,
//! order and parenting, the default tree, and the edits the Shading panel
//! makes. Nothing here renders yet; compiling the tree into Cycles shaders
//! is ST-4 (TODO in `operandi-cycles`).
//!
//! Layout: `nodes` is one flat list. A node's `parent` is `None` when it
//! sits directly under the Render root, else the id of a Group or Folder.
//! Siblings keep their list order, top row first; the future evaluator
//! reads them bottom to top, so order is preserved exactly.
//!
//! Materials: `Scene::materials` (material.rs) stays the table the viewport
//! and the Cycles bridge read. The tree mirrors it: each material tag gets
//! a Material Group holding a Material, and Set Material copies its colour,
//! Diffuse, Specular and Smoothing into that Material. Other tree channels
//! are stored only until ST-4.
use serde::{Deserialize, Serialize};

pub type NodeId = u64;

/// Most nodes a tree may hold (a sanity budget, like the item limit).
const MAX_SHADER_TREE_NODES: usize = 1_000_000;

pub(crate) fn check_node_count(count: usize) -> crate::Result<()> {
    if count > MAX_SHADER_TREE_NODES {
        return Err(format!(
            "A Shader Tree can have at most {MAX_SHADER_TREE_NODES} nodes"
        ));
    }
    Ok(())
}

macro_rules! labelled_enum {
    ($(#[$meta:meta])* $name:ident { $($variant:ident => $label:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum $name { $($variant),+ }
        impl $name {
            pub const ALL: &[$name] = &[$($name::$variant),+];
            /// The labels, in `ALL`'s order (channel enums).
            pub const LABELS: &[&str] = &[$($label),+];
            pub fn label(self) -> &'static str {
                match self { $($name::$variant => $label),+ }
            }
        }
    };
}

labelled_enum! {
    /// Blend modes, in menu order. A blend only combines
    /// layers of the same effect and only affects layers below it.
    BlendMode {
        Normal => "Normal",
        Add => "Add",
        Subtract => "Subtract",
        Difference => "Difference",
        NormalMultiply => "Normal Multiply",
        Divide => "Divide",
        Multiply => "Multiply",
        Screen => "Screen",
        Overlay => "Overlay",
        SoftLight => "Soft Light",
        HardLight => "Hard Light",
        Lighten => "Lighten",
        Darken => "Darken",
        ColorDodge => "Color Dodge",
        ColorBurn => "Color Burn",
        NormalMapBlend => "Normal Map Blend",
    }
}
// The enum comes from a macro, so the default is spelled out.
#[allow(clippy::derivable_impls)]
impl Default for BlendMode {
    fn default() -> Self {
        Self::Normal
    }
}

labelled_enum! {
    /// What a Render Output writes (render outputs v1 §3, first batch; the
    /// later types aren't listed yet).
    OutputEffect {
        FinalColor => "Final Color",
        Alpha => "Alpha",
        Depth => "Depth",
        // Cycles placement spec CP-37: Cycles' Mist pass (its Start,
        // Depth and Falloff are Cycles' film defaults until the
        // Environment rows, CP-37a..c).
        Mist => "Mist",
        ShadingNormal => "Shading Normal",
        GeometricNormal => "Geometric Normal",
        DiffuseShadingTotal => "Diffuse Shading (Total)",
        DiffuseShadingDirect => "Diffuse Shading (Direct)",
        DiffuseShadingIndirect => "Diffuse Shading (Indirect)",
        SpecularShading => "Specular Shading",
        ReflectionShading => "Reflection Shading",
        TransparentShading => "Transparent Shading",
        SubsurfaceShading => "Subsurface Shading",
        LuminousShading => "Luminous Shading",
        DiffuseColor => "Diffuse Color",
        AmbientOcclusion => "Ambient Occlusion",
        ObjectCoordinates => "Object Coordinates",
        // CP-38: Cycles' Position pass, beside Object Coordinates.
        WorldCoordinates => "World Coordinates",
        MotionVector => "Motion Vector",
        ShadingIncidence => "Shading Incidence",
        // Material values (material_values.rs, MV-Q01..Q08): a material's
        // own values at the first camera hit, not light.
        DiffuseAmount => "Diffuse Amount",
        DiffuseCoefficient => "Diffuse Coefficient",
        DiffuseEnergyConservation => "Diffuse Energy Conservation",
        DiffuseRoughness => "Diffuse Roughness",
        SpecularCoefficient => "Specular Coefficient",
        ReflectionCoefficient => "Reflection Coefficient",
        Roughness => "Roughness",
        SubsurfaceAmount => "Subsurface Amount",
        SubsurfaceColor => "Subsurface Color",
        TransparentAmount => "Transparent Amount",
        TransparentColor => "Transparent Color",
        Dpdu => "dPdu",
        Dpdv => "dPdv",
        // #1192: a gradient or mask kept in a Driver, as a soft mask for
        // compositing.
        DriverA => "Driver A",
        DriverB => "Driver B",
        DriverC => "Driver C",
        DriverD => "Driver D",
        // Cycles built-in outputs, group A (2026-11-20).
        IlluminationDirect => "Illumination (Direct)",
        IlluminationIndirect => "Illumination (Indirect)",
        IlluminationTotal => "Illumination (Total)",
        UvCoordinates => "UV Coordinates",
        SegmentId => "Segment ID",
        Cryptomatte => "Cryptomatte",
        // Render outputs group D (2026-11-20, RO-Q18..RO-Q31).
        IlluminationUnshadowed => "Illumination (Unshadowed)",
        DiffuseShadingUnshadowed => "Diffuse Shading (Unshadowed)",
        LightPathExpressions => "Light Path Expressions",
        ShadedAaSamples => "Shaded AA Samples",
        // CP-39, CP-40: the denoiser's guide pictures, for denoising later
        // in compositing.
        DenoisingAlbedo => "Denoising Albedo",
        DenoisingNormal => "Denoising Normal",
    }
}

labelled_enum! {
    /// What a Shader passes on (§7).
    ShaderEffect {
        FullShading => "Full Shading",
        DiffuseShading => "Diffuse Shading",
        SpecularShading => "Specular Shading",
        ReflectionShading => "Reflection Shading",
        TransparentShading => "Transparent Shading",
        SubsurfaceShading => "Subsurface Shading",
        LuminousShading => "Luminous Shading",
        FogShading => "Fog Shading",
    }
}

labelled_enum! {
    /// The one channel a texture layer drives (§7, surface items).
    TextureEffect {
        DiffuseColor => "Diffuse Color",
        DiffuseAmount => "Diffuse Amount",
        DiffuseRoughness => "Diffuse Roughness",
        SpecularColor => "Specular Color",
        SpecularAmount => "Specular Amount",
        SpecularFresnel => "Specular Fresnel",
        ReflectionColor => "Reflection Color",
        ReflectionAmount => "Reflection Amount",
        ReflectionFresnel => "Reflection Fresnel",
        Roughness => "Roughness",
        ClearcoatAmount => "Clearcoat Amount",
        TransparentColor => "Transparent Color",
        TransparentAmount => "Transparent Amount",
        RefractionRoughness => "Refraction Roughness",
        SubsurfaceColor => "Subsurface Color",
        SubsurfaceAmount => "Subsurface Amount",
        LuminousColor => "Luminous Color",
        LuminousAmount => "Luminous Amount",
        Dissolve => "Dissolve",
        Flatness => "Flatness",
        Metallic => "Metallic",
        Sheen => "Sheen",
        SheenTint => "Sheen Tint",
        SpecularTint => "Specular Tint",
        DriverA => "Driver A",
        DriverB => "Driver B",
        DriverC => "Driver C",
        DriverD => "Driver D",
        GroupMask => "Group Mask",
        LayerMask => "Layer Mask",
        TextureOffset => "Texture Offset",
        AnisotropyDirection => "Anisotropy Direction",
        Rgba => "RGBA",
        Stencil => "Stencil",
        Bump => "Bump",
        Displacement => "Displacement",
        Normal => "Normal",
        ObjectNormal => "Object Normal",
        VectorDisplacement => "Vector Displacement",
        // Environments (environments-2026-11-09 §5): a texture layer under
        // an environment sets its colour.
        EnvironmentColor => "Environment Color",
    }
}
impl OutputEffect {
    /// A new output layer's name and its Add Layer entry.
    pub fn layer_name(self) -> &'static str {
        use OutputEffect::*;
        match self {
            FinalColor => "Final Color Output",
            Alpha => "Alpha Output",
            Depth => "Depth Output",
            Mist => "Mist Output",
            ShadingNormal => "Shading Normal Output",
            GeometricNormal => "Geometric Normal Output",
            DiffuseShadingTotal => "Diffuse Shading (Total) Output",
            DiffuseShadingDirect => "Diffuse Shading (Direct) Output",
            DiffuseShadingIndirect => "Diffuse Shading (Indirect) Output",
            SpecularShading => "Specular Shading Output",
            ReflectionShading => "Reflection Shading Output",
            TransparentShading => "Transparent Shading Output",
            SubsurfaceShading => "Subsurface Shading Output",
            LuminousShading => "Luminous Shading Output",
            DiffuseColor => "Diffuse Color Output",
            AmbientOcclusion => "Ambient Occlusion Output",
            ObjectCoordinates => "Object Coordinates Output",
            WorldCoordinates => "World Coordinates Output",
            MotionVector => "Motion Vector Output",
            ShadingIncidence => "Shading Incidence Output",
            DiffuseAmount => "Diffuse Amount Output",
            DiffuseCoefficient => "Diffuse Coefficient Output",
            DiffuseEnergyConservation => "Diffuse Energy Conservation Output",
            DiffuseRoughness => "Diffuse Roughness Output",
            SpecularCoefficient => "Specular Coefficient Output",
            ReflectionCoefficient => "Reflection Coefficient Output",
            Roughness => "Roughness Output",
            SubsurfaceAmount => "Subsurface Amount Output",
            SubsurfaceColor => "Subsurface Color Output",
            TransparentAmount => "Transparent Amount Output",
            TransparentColor => "Transparent Color Output",
            Dpdu => "dPdu Output",
            Dpdv => "dPdv Output",
            DriverA => "Driver A Output",
            DriverB => "Driver B Output",
            DriverC => "Driver C Output",
            DriverD => "Driver D Output",
            IlluminationDirect => "Illumination (Direct) Output",
            IlluminationIndirect => "Illumination (Indirect) Output",
            IlluminationTotal => "Illumination (Total) Output",
            UvCoordinates => "UV Coordinates Output",
            SegmentId => "Segment ID Output",
            Cryptomatte => "Cryptomatte Output",
            IlluminationUnshadowed => "Illumination (Unshadowed) Output",
            DiffuseShadingUnshadowed => "Diffuse Shading (Unshadowed) Output",
            LightPathExpressions => "Light Path Expressions Output",
            ShadedAaSamples => "Shaded AA Samples Output",
            DenoisingAlbedo => "Denoising Albedo Output",
            DenoisingNormal => "Denoising Normal Output",
        }
    }
    /// The material value this output writes, `None` for the others.
    pub fn material_value(self) -> Option<crate::material_values::MaterialValue> {
        use crate::material_values::MaterialValue as V;
        use OutputEffect::*;
        Some(match self {
            DiffuseAmount => V::DiffuseAmount,
            DiffuseCoefficient => V::DiffuseCoefficient,
            DiffuseEnergyConservation => V::DiffuseEnergyConservation,
            DiffuseRoughness => V::DiffuseRoughness,
            SpecularCoefficient => V::SpecularCoefficient,
            ReflectionCoefficient => V::ReflectionCoefficient,
            Roughness => V::Roughness,
            SubsurfaceAmount => V::SubsurfaceAmount,
            SubsurfaceColor => V::SubsurfaceColor,
            TransparentAmount => V::TransparentAmount,
            TransparentColor => V::TransparentColor,
            Dpdu => V::Dpdu,
            Dpdv => V::Dpdv,
            DriverA => V::DriverA,
            DriverB => V::DriverB,
            DriverC => V::DriverC,
            DriverD => V::DriverD,
            _ => return None,
        })
    }
    /// The material-value outputs, in menu order (Add Layer ▸ Special ▸
    /// Render Output ▸ Material Values, UIC-10).
    pub const MATERIAL_VALUES: &[OutputEffect] = {
        use OutputEffect::*;
        &[
            DiffuseAmount,
            DiffuseCoefficient,
            DiffuseEnergyConservation,
            DiffuseRoughness,
            SpecularCoefficient,
            ReflectionCoefficient,
            Roughness,
            SubsurfaceAmount,
            SubsurfaceColor,
            TransparentAmount,
            TransparentColor,
            Dpdu,
            Dpdv,
            DriverA,
            DriverB,
            DriverC,
            DriverD,
        ]
    };
    /// One plain line on what a material-value output writes (UIC-04).
    pub fn material_value_tip(self) -> Option<&'static str> {
        use OutputEffect::*;
        Some(match self {
            DiffuseAmount => "Writes each surface's Diffuse Amount.",
            DiffuseCoefficient => "Writes Diffuse Color times Diffuse Amount.",
            DiffuseEnergyConservation => {
                "Writes the diffuse colour left after transparency, subsurface and metal."
            }
            DiffuseRoughness => "Writes each surface's Diffuse Roughness.",
            SpecularCoefficient => "Writes Specular Color times Specular Amount.",
            ReflectionCoefficient => {
                "Writes Reflection Color times Reflection Amount (specular with Match Specular)."
            }
            Roughness => "Writes each surface's Roughness.",
            SubsurfaceAmount => "Writes each surface's Subsurface Amount.",
            SubsurfaceColor => "Writes each surface's Subsurface Color.",
            TransparentAmount => "Writes each surface's Transparent Amount.",
            TransparentColor => "Writes each surface's Transparent Color.",
            Dpdu => "Writes the surface direction of increasing U, from the first UV map.",
            Dpdv => "Writes the surface direction of increasing V, from the first UV map.",
            DriverA => "Writes what the layers with the Driver A effect add up to.",
            DriverB => "Writes what the layers with the Driver B effect add up to.",
            DriverC => "Writes what the layers with the Driver C effect add up to.",
            DriverD => "Writes what the layers with the Driver D effect add up to.",
            _ => return None,
        })
    }
}
impl TextureEffect {
    /// The effect menu's sections, in the hand-off's order (Q-24).
    pub const MENU: &[(&str, &[TextureEffect])] = {
        use TextureEffect::*;
        &[
            (
                "Basic Channels",
                &[
                    DiffuseColor,
                    DiffuseAmount,
                    DiffuseRoughness,
                    SpecularColor,
                    SpecularAmount,
                    SpecularFresnel,
                    ReflectionColor,
                    ReflectionAmount,
                    ReflectionFresnel,
                    Roughness,
                    ClearcoatAmount,
                    TransparentColor,
                    TransparentAmount,
                    RefractionRoughness,
                    SubsurfaceColor,
                    SubsurfaceAmount,
                    LuminousColor,
                    LuminousAmount,
                    Dissolve,
                ],
            ),
            (
                "Principled",
                &[Flatness, Metallic, Sheen, SheenTint, SpecularTint],
            ),
            (
                "Shader Control",
                &[
                    DriverA,
                    DriverB,
                    DriverC,
                    DriverD,
                    GroupMask,
                    LayerMask,
                    TextureOffset,
                ],
            ),
            ("Special Effects", &[AnisotropyDirection, Rgba, Stencil]),
            (
                "Surface Shading",
                &[Bump, Displacement, Normal, ObjectNormal, VectorDisplacement],
            ),
        ]
    };
}

labelled_enum! {
    /// Which kind of polygon tag a Material Group masks by (Q-6).
    TagType {
        Material => "Material",
        Part => "Part",
        SelectionSet => "Selection Set",
    }
}

labelled_enum! {
    /// What a Material Group's mask covers (Q-23: Surface by default).
    Scope {
        Surface => "Surface",
        Fur => "Fur",
        All => "All",
    }
}

labelled_enum! {
    /// Texture projection, set on the layer's Texture Locator
    /// (texture_locator.rs). Stage 1 renders Solid, Planar and UV Map.
    Projection {
        Solid => "Solid",
        Planar => "Planar",
        Cylindrical => "Cylindrical",
        Spherical => "Spherical",
        Cubic => "Cubic",
        Box => "Box",
        Front => "Front",
        UvMap => "UV Map",
        LightProbe => "Light Probe",
        Triplanar => "Triplanar",
        ImplicitUv => "Implicit UV",
    }
}

labelled_enum! {
    /// Shader Alpha Type (§6.4).
    AlphaType {
        Opacity => "Opacity",
        Constant => "Constant",
        ShadowCatcher => "Shadow Catcher",
    }
}

labelled_enum! {
    /// Material shading model (translation map v0.1, 2026-11-06). Only
    /// Principled and Physically Based translate differently; Traditional
    /// and Energy Conserving render as Principled for now (provisional,
    /// ST-Q28).
    ShadingModel {
        Principled => "Principled",
        PhysicallyBased => "Physically Based",
        Traditional => "Traditional",
        EnergyConserving => "Energy Conserving",
    }
}

/// The common "Layer" block (§6.1).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    /// The eye column. A disabled layer stays in the tree and is saved.
    pub enable: bool,
    pub invert: bool,
    pub blend: BlendMode,
    /// 0 to 1 (the panel shows percent).
    pub opacity: f64,
    /// Editor Color (note 10): marks the row; no effect on rendering.
    /// Native version 31.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "crate::editor_color::serde_name"
    )]
    pub editor_color: Option<crate::EditorColor>,
}
impl Default for Layer {
    fn default() -> Self {
        Self {
            enable: true,
            invert: false,
            blend: BlendMode::Normal,
            opacity: 1.,
            editor_color: None,
        }
    }
}

/// A Material Group's item mask (§6.2, v0.1).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ItemMask {
    /// "(all)": no item limit.
    #[default]
    All,
    /// One mesh item.
    Item(u64),
    /// Every current member of a group of items, live (Q-43). Operandi has
    /// no item groups yet, so the panel doesn't offer this; the variant
    /// keeps room for it in saved files.
    ItemGroup(u64),
}

/// A Material Group's polygon tag (§6.2, v0.1).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TagMask {
    /// "(all)": no tag limit.
    #[default]
    All,
    /// "(none)": covers nothing. Changing the tag type resets to this.
    None,
    Name(String),
}
impl TagMask {
    pub fn label(&self) -> &str {
        match self {
            TagMask::All => "(all)",
            TagMask::None => "(none)",
            TagMask::Name(n) => n,
        }
    }
    /// Whether this is the tag called `name`.
    pub fn is_named(&self, name: &str) -> bool {
        matches!(self, TagMask::Name(n) if n == name)
    }
}

/// Material Group mask and options (§6.2). The Scale block is not in this
/// slice.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroupMask {
    pub item: ItemMask,
    pub tag_type: TagType,
    pub tag: TagMask,
    pub scope: Scope,
    /// On an untagged group: its own layers apply only to surfaces a
    /// tagged group inside it matches (group extras §2).
    pub apply_to_sub_group: bool,
    /// Q-22 placeholder: on.
    pub apply_to_instances: bool,
    /// The Scale block (group extras §1; new in native v22).
    #[serde(default, skip_serializing_if = "GroupScale::is_default")]
    pub scale: GroupScale,
}
impl Default for GroupMask {
    fn default() -> Self {
        Self {
            item: ItemMask::All,
            tag_type: TagType::Material,
            tag: TagMask::All,
            scope: Scope::Surface,
            apply_to_sub_group: false,
            apply_to_instances: true,
            scale: GroupScale::default(),
        }
    }
}
impl GroupMask {
    /// No item and no polygon tag: the group covers everything.
    pub fn is_untagged(&self) -> bool {
        self.item == ItemMask::All && self.tag == TagMask::All
    }
}

/// A Material Group's Scale block (group extras §1): what the Scale
/// resizes, all on at start, and the Scale (1 = 100 %).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GroupScale {
    pub uv: bool,
    pub size: bool,
    pub bump_amplitude: bool,
    pub absorption_distance: bool,
    pub displacement_distance: bool,
    pub subsurface_distance: bool,
    pub scale: f64,
}
impl Default for GroupScale {
    fn default() -> Self {
        Self {
            uv: true,
            size: true,
            bump_amplitude: true,
            absorption_distance: true,
            displacement_distance: true,
            subsurface_distance: true,
            scale: 1.,
        }
    }
}
impl GroupScale {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShaderTree {
    pub nodes: LayerList,
    pub next_id: NodeId,
    /// Render Output settings by layer id (render_outputs.rs; native v22).
    /// Layers without an entry use the starting values.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub outputs: std::collections::BTreeMap<NodeId, crate::render_outputs::OutputSettings>,
    /// The Nodes section (NM-03, NM-04): node graphs that Node Material
    /// layers use. Native v38.
    #[serde(
        default,
        skip_serializing_if = "crate::node_graph::NodeSection::is_empty"
    )]
    pub node_graphs: crate::node_graph::NodeSection,
    /// Material Groups' node views: free nodes, wires, box places
    /// (node_view.rs, NE-09/10; native v55).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub node_views: std::collections::BTreeMap<NodeId, crate::node_view::GroupNodes>,
}

impl ShaderTree {
    /// Whether this tree gives the same picture as `other`: the same but for
    /// where the nodes of its MaterialX graphs sit, so tidying a graph
    /// doesn't restart a render.
    pub fn same_picture(&self, other: &Self) -> bool {
        let Self {
            nodes,
            next_id,
            outputs,
            node_graphs,
            node_views,
        } = self;
        *next_id == other.next_id
            && *nodes == other.nodes
            && *outputs == other.outputs
            && *node_views == other.node_views
            && node_graphs.same_picture(&other.node_graphs)
    }
}

impl Default for ShaderTree {
    /// The default new-scene tree (§3), top to bottom under Render.
    fn default() -> Self {
        let node = |id, name: &str, kind| Node {
            id,
            parent: None,
            name: name.into(),
            layer: Layer::default(),
            kind,
            extras: Default::default(),
        };
        Self {
            nodes: vec![
                node(
                    1,
                    "Alpha Output",
                    NodeKind::RenderOutput(OutputEffect::Alpha),
                ),
                node(
                    2,
                    "Final Color Output",
                    NodeKind::RenderOutput(OutputEffect::FinalColor),
                ),
                node(3, "Base Shader", NodeKind::Shader(Default::default())),
                node(4, "Base Material", NodeKind::Material(Box::default())),
            ]
            .into(),
            next_id: 5,
            outputs: Default::default(),
            node_graphs: Default::default(),
            node_views: Default::default(),
        }
    }
}

impl ShaderTree {
    /// A tree of just these layers, `next_id` being the first free id: what
    /// a preset's own small scene holds.
    pub(crate) fn of_nodes(nodes: Vec<Node>, next_id: NodeId) -> Self {
        Self {
            nodes: nodes.into(),
            next_id,
            outputs: Default::default(),
            node_graphs: Default::default(),
            node_views: Default::default(),
        }
    }

    /// The default layers. `next_id` doesn't count: a tree that only had
    /// layers added and deleted again saves like a new one. A Material
    /// with the pre-v41 OpenPBR values counts as untouched too: an older
    /// file's default tree stays the default tree (they render the same
    /// there: no coat or subsurface).
    pub fn is_default(&self) -> bool {
        if !self.outputs.is_empty() || !self.node_graphs.is_empty() || !self.node_views.is_empty() {
            return false;
        }
        let default = Self::default().nodes;
        self.nodes.len() == default.len()
            && self
                .nodes
                .iter()
                .zip(&default)
                .all(|(a, b)| match (&a.kind, &b.kind) {
                    (NodeKind::Material(m), NodeKind::Material(d)) if m.openpbr.is_legacy() => {
                        let mut m = (**m).clone();
                        m.openpbr = d.openpbr.clone();
                        Node {
                            kind: NodeKind::Material(Box::new(m)),
                            ..a.clone()
                        } == *b
                    }
                    _ => a == b,
                })
    }
    pub fn get(&self, id: NodeId) -> Option<&Node> {
        self.nodes.place(id).map(|i| &self.nodes[i])
    }
    pub(crate) fn index(&self, id: NodeId) -> Option<usize> {
        self.nodes.place(id)
    }
    /// A parent's children, top row first.
    pub fn children(&self, parent: Option<NodeId>) -> impl Iterator<Item = &Node> {
        self.nodes.children(parent)
    }
    pub fn has_children(&self, id: NodeId) -> bool {
        self.nodes.children(Some(id)).next().is_some()
    }
    /// The scene image (`Scene::images` id) layer `id` shows, if it is a
    /// layer with an image (an Image Map with one chosen).
    pub fn layer_image(&self, id: NodeId) -> Option<u64> {
        match &self.get(id)?.kind {
            NodeKind::Texture(TextureLayer {
                source: TextureSource::ImageMap { image, .. },
                ..
            }) => *image,
            _ => None,
        }
    }
    /// True when `id` is `ancestor` or lies inside it.
    pub fn is_within(&self, id: NodeId, ancestor: NodeId) -> bool {
        let mut at = Some(id);
        // The depth bound guards a corrupt parent loop.
        for _ in 0..=self.nodes.len() {
            match at {
                Some(a) if a == ancestor => return true,
                Some(a) => at = self.get(a).and_then(|n| n.parent),
                None => return false,
            }
        }
        false
    }
    /// The rows in panel order with their depth (0 = directly under
    /// Render), skipping the children of collapsed rows.
    pub fn rows(&self, collapsed: &dyn Fn(NodeId) -> bool) -> Vec<(&Node, usize)> {
        self.walk(collapsed).collect()
    }
    /// `rows`, one at a time, for a search that can stop early.
    pub(crate) fn walk(
        &self,
        collapsed: impl Fn(NodeId) -> bool,
    ) -> impl Iterator<Item = (&Node, usize)> {
        let mut stack: Vec<(&Node, usize)> = self.children(None).map(|n| (n, 0)).collect();
        stack.reverse();
        std::iter::from_fn(move || {
            let (node, depth) = stack.pop()?;
            if !collapsed(node.id) {
                let first = stack.len();
                stack.extend(self.children(Some(node.id)).map(|n| (n, depth + 1)));
                stack[first..].reverse();
            }
            Some((node, depth))
        })
    }
    /// The Effect column (§4.2, Q-29).
    pub fn effect_label(&self, node: &Node) -> String {
        match &node.kind {
            NodeKind::RenderOutput(e) => e.label().into(),
            NodeKind::Shader(s) => s.effect.label().into(),
            NodeKind::Texture(t) => match &t.node_input {
                Some(name) => name.to_string(),
                None => t.effect.label().into(),
            },
            NodeKind::NodeMaterial(m) => m
                .graph
                .and_then(|g| self.node_graphs.get(g))
                .map_or_else(|| "(no graph)".into(), |g| g.material.name.clone()),
            NodeKind::Folder => String::new(),
            NodeKind::Group(g) => g.tag.label().into(),
            // A material shows the mask of the group it ends up under.
            NodeKind::Material(_) => {
                let mut at = node.parent;
                while let Some(id) = at {
                    let Some(parent) = self.get(id) else { break };
                    if let NodeKind::Group(g) = &parent.kind
                        && g.tag != TagMask::All
                    {
                        return g.tag.label().into();
                    }
                    at = parent.parent;
                }
                "(all)".into()
            }
        }
    }
    pub fn validate(&self) -> crate::Result<()> {
        check_node_count(self.nodes.len())?;
        if self.next_id == 0 || self.next_id == u64::MAX {
            return Err("Shader tree is too large".into());
        }
        let mut ids = std::collections::BTreeSet::new();
        for n in &self.nodes {
            if n.id == 0 || n.id >= self.next_id || !ids.insert(n.id) {
                return Err("Invalid shader tree layer identity".into());
            }
        }
        for n in &self.nodes {
            if let Some(p) = n.parent {
                if !self.get(p).is_some_and(|parent| parent.can_hold(n)) {
                    return Err(format!("{}: that layer can't hold it", n.name));
                }
                if self.is_within(p, n.id) || !self.reaches_root(n.id) {
                    return Err("Shader tree parents form a loop".into());
                }
            }
            n.validate()?;
        }
        self.validate_library()?;
        for n in &self.nodes {
            if let Some(link) = &n.extras.instance {
                let ok = self
                    .get(link.source)
                    .is_some_and(|s| s.extras.instance.is_none() && s.id != n.id);
                if !ok || !crate::shader_instances::can_instance(n) {
                    return Err(format!("{}: invalid instance source", n.name));
                }
            }
        }
        for (id, settings) in &self.outputs {
            if !matches!(
                self.get(*id).map(|n| &n.kind),
                Some(NodeKind::RenderOutput(_))
            ) {
                return Err("Output settings for a missing Render Output".into());
            }
            if !settings.clone().valid() {
                return Err("A Render Output setting is out of range".into());
            }
        }
        self.validate_node_materials()?;
        self.validate_node_views()?;
        Ok(())
    }
    fn reaches_root(&self, id: NodeId) -> bool {
        let mut at = Some(id);
        for _ in 0..=self.nodes.len() {
            match at {
                None => return true,
                Some(a) => at = self.get(a).and_then(|n| n.parent),
            }
        }
        false
    }
    /// A name not used by another layer: `base`, else `base (2)`… (in the
    /// user's Item Index Style)
    pub(crate) fn unique_name(&self, base: &str) -> String {
        self.unique_name_with_style(base, crate::user_defaults::index_style())
    }

    fn unique_name_with_style(
        &self,
        base: &str,
        style: crate::user_defaults::IndexStyle,
    ) -> String {
        crate::user_defaults::free_name_with_style(base, style, |name| {
            self.nodes.iter().any(|n| n.name == name)
        })
    }
    /// Where Add Layer puts a new layer (§5.1, Q-2).
    pub(crate) fn add_target(&self, layer: NewLayer, selected: Option<NodeId>) -> Drop {
        // Render outputs go to the very top so they see the whole tree; so
        // does a Shader with nothing selected (G-20, above the outputs).
        if matches!(layer, NewLayer::RenderOutput(_))
            || (layer == NewLayer::Shader && selected.is_none())
        {
            return Drop {
                parent: None,
                index: 0,
            };
        }
        // The selected Group/Folder, else the nearest one around the
        // selected layer (past any texture a mask sits in).
        let mut parent = selected;
        while let Some(n) = parent.and_then(|id| self.get(id)) {
            if n.is_container() {
                break;
            }
            parent = n.parent;
        }
        // A selected id the tree doesn't have (a closed scene's selection)
        // is no parent: the new layer would take that id and parent itself.
        let parent = parent.filter(|&id| self.get(id).is_some());
        if parent.is_some() {
            return Drop { parent, index: 0 };
        }
        // Top level: directly below the Base Shader, i.e. the lowest shader
        // directly under Render; the top when there is none.
        let index = self
            .children(None)
            .enumerate()
            .filter(|(_, n)| matches!(n.kind, NodeKind::Shader(_)))
            .map(|(i, _)| i + 1)
            .last()
            .unwrap_or(0);
        Drop {
            parent: None,
            index,
        }
    }
    /// Index in `nodes` where a node lands to be child `index` of `parent`.
    pub(crate) fn slot(&self, drop: Drop) -> usize {
        let siblings: Vec<usize> = self
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.parent == drop.parent)
            .map(|(i, _)| i)
            .collect();
        match siblings.get(drop.index) {
            Some(&i) => i,
            // Below the last sibling (after its whole branch is fine: the
            // flat order only matters among siblings), else after the parent.
            None => siblings
                .last()
                .map(|&i| i + 1)
                .or_else(|| drop.parent.and_then(|p| self.index(p)).map(|i| i + 1))
                .unwrap_or(self.nodes.len()),
        }
    }
    /// Add Layer: returns the new layer's id.
    pub fn add(&mut self, layer: NewLayer, selected: Option<NodeId>) -> crate::Result<NodeId> {
        let name = self.unique_name(layer.label());
        self.add_named(layer, selected, name)
    }

    fn add_named(
        &mut self,
        layer: NewLayer,
        selected: Option<NodeId>,
        name: String,
    ) -> crate::Result<NodeId> {
        let drop = self.add_target(layer, selected);
        self.add_named_at(layer, drop, name)
    }

    fn add_named_at(&mut self, layer: NewLayer, drop: Drop, name: String) -> crate::Result<NodeId> {
        check_node_count(self.nodes.len() + 1)?;
        if self.next_id >= u64::MAX - 1 {
            return Err("Shader tree is full".into());
        }
        let id = self.next_id;
        let node = Node {
            id,
            parent: drop.parent,
            name,
            layer: Layer::default(),
            kind: layer.kind(),
            extras: Default::default(),
        };
        let at = self.slot(drop);
        self.nodes.insert(at, node);
        self.next_id += 1;
        Ok(id)
    }
    /// Delete layers and everything inside them.
    pub fn remove(&mut self, ids: &[NodeId]) -> crate::Result<()> {
        if ids.is_empty() || ids.iter().any(|&id| self.get(id).is_none()) {
            return Err("Select shader tree layers to delete".into());
        }
        let gone: Vec<NodeId> = self
            .nodes
            .iter()
            .filter(|n| ids.iter().any(|&id| self.is_within(n.id, id)))
            .map(|n| n.id)
            .collect();
        self.nodes.retain(|n| !gone.contains(&n.id));
        self.outputs.retain(|id, _| !gone.contains(id));
        self.prune_node_views();
        Ok(())
    }
    /// Drag and drop: move layers (with their contents) to `drop`, keeping
    /// their relative order. Rows inside another moved row move with it.
    pub fn move_to(&mut self, ids: &[NodeId], drop: Drop) -> crate::Result<()> {
        if ids.is_empty() || ids.iter().any(|&id| self.get(id).is_none()) {
            return Err("Nothing to move".into());
        }
        if let Some(p) = drop.parent {
            let parent = self.get(p).ok_or("Drop target no longer exists")?;
            if let Some(id) = ids
                .iter()
                .find(|&&id| !parent.can_hold(self.get(id).expect("checked")))
            {
                let name = &self.get(*id).expect("checked").name;
                return Err(format!("{} can't hold {name}", parent.name));
            }
            if ids.iter().any(|&id| self.is_within(p, id)) {
                return Err("Can't move a group into itself".into());
            }
        }
        // Top-most moved rows only, in panel order.
        let order: Vec<NodeId> = self
            .rows(&|_| false)
            .into_iter()
            .map(|(n, _)| n.id)
            .filter(|&id| ids.contains(&id))
            .collect();
        let roots: Vec<NodeId> = order
            .iter()
            .copied()
            .filter(|&id| {
                !ids.iter()
                    .any(|&other| other != id && self.is_within(id, other))
            })
            .collect();
        // `drop.index` counts the parent's children as they are now; rows
        // that move out from above that spot don't count any more.
        let above = self
            .children(drop.parent)
            .take(drop.index)
            .filter(|n| roots.contains(&n.id))
            .count();
        let index = drop.index - above;
        let mut moved = Vec::new();
        for &id in &roots {
            let i = self.index(id).expect("checked above");
            let mut node = self.nodes.remove(i);
            node.parent = drop.parent;
            moved.push(node);
        }
        let count = self.children(drop.parent).count();
        let at = self.slot(Drop {
            parent: drop.parent,
            index: index.min(count),
        });
        self.nodes.splice(at..at, moved);
        Ok(())
    }
    /// Replace one layer's name, Layer block and channels. Its id, parent
    /// and type stay.
    pub fn replace(&mut self, node: Node) -> crate::Result<()> {
        let i = self
            .index(node.id)
            .ok_or("Shader tree layer no longer exists")?;
        let old = &self.nodes[i];
        if old.parent != node.parent
            || std::mem::discriminant(&old.kind) != std::mem::discriminant(&node.kind)
        {
            return Err("A layer edit can't change its type or parent".into());
        }
        node.validate()?;
        let mut node = node;
        node.name = node.name.trim().to_owned();
        self.nodes.replace_in_place(i, node);
        Ok(())
    }
    /// The nearest enclosing Material Group, through any folders. Report
    /// its own named material mask only, never a display name or a guess
    /// at which polygons the full stack shades.
    pub fn material_group_for_layer(&self, layer: NodeId) -> Option<(NodeId, Option<&str>)> {
        let node = self.get(layer)?;
        if !matches!(node.kind, NodeKind::Material(_)) {
            return None;
        }
        let mut parent = node.parent;
        // Bound the walk as in is_within, in case folders form a loop.
        for _ in 0..self.nodes.len() {
            let node = self.get(parent?)?;
            match &node.kind {
                NodeKind::Folder => parent = node.parent,
                NodeKind::Group(mask) => {
                    let tag = match &mask.tag {
                        TagMask::Name(name)
                            if mask.tag_type == TagType::Material
                                && !node.layer.invert
                                && !name.trim().is_empty() =>
                        {
                            Some(name.as_str())
                        }
                        _ => None,
                    };
                    return Some((node.id, tag));
                }
                _ => return None,
            }
        }
        None
    }

    /// The Material a material tag shades with: the lowest Material
    /// directly under Render for `Default`, else the first Material inside
    /// the first Material Group masked by that tag.
    pub fn material_for_tag(&self, tag: &str) -> Option<NodeId> {
        if crate::material::is_default_name(tag) {
            return self
                .children(None)
                .filter(|n| matches!(n.kind, NodeKind::Material(_)))
                .last()
                .map(|n| n.id);
        }
        let group = self.nodes.iter().find(|n| {
            matches!(&n.kind, NodeKind::Group(g)
                if g.tag_type == TagType::Material && g.tag.is_named(tag))
                && !self.in_library(n.id)
        })?;
        self.children(Some(group.id))
            .find(|n| matches!(n.kind, NodeKind::Material(_)))
            .map(|n| n.id)
    }
    /// Make sure a material tag has its Material Group and Material,
    /// creating them from `material` when missing (provisional naming: the
    /// group is named after the tag, its material "<tag> Material").
    /// Returns the Material's id.
    pub fn ensure_material(
        &mut self,
        tag: &str,
        material: &crate::Material,
    ) -> crate::Result<NodeId> {
        self.ensure_material_with_style(tag, material, crate::user_defaults::index_style())
    }

    fn ensure_material_with_style(
        &mut self,
        tag: &str,
        material: &crate::Material,
        style: crate::user_defaults::IndexStyle,
    ) -> crate::Result<NodeId> {
        if let Some(id) = self.material_for_tag(tag) {
            return Ok(id);
        }
        let (group, existing) = match self.nodes.iter().find(|n| {
            matches!(&n.kind, NodeKind::Group(g)
                if g.tag_type == TagType::Material && g.tag.is_named(tag))
                && !self.in_library(n.id)
        }) {
            Some(g) => (g.id, true),
            None if crate::material::is_default_name(tag) => {
                // No Base Material left: put one back under Render.
                (self.add(NewLayer::Material, None)?, false)
            }
            None => {
                let initial = self.unique_name_with_style(NewLayer::Group.label(), style);
                (self.add_named(NewLayer::Group, None, initial)?, false)
            }
        };
        if crate::material::is_default_name(tag) {
            let i = self.index(group).expect("just added");
            self.nodes[i].name = self.unique_name_with_style("Base Material", style);
            if let NodeKind::Material(m) = &mut self.nodes[i].kind {
                m.copy_from(material);
            }
            return Ok(group);
        }
        if !existing {
            let i = self.index(group).expect("just added");
            self.nodes[i].name = self.unique_name_with_style(tag, style);
            self.nodes[i].kind = NodeKind::Group(GroupMask {
                tag: TagMask::Name(tag.to_owned()),
                ..Default::default()
            });
        }
        let name = self.unique_name_with_style(&format!("{tag} Material"), style);
        let id = self.add_named(NewLayer::Material, Some(group), name)?;
        let i = self.index(id).expect("just added");
        if let NodeKind::Material(m) = &mut self.nodes[i].kind {
            m.copy_from(material);
        }
        Ok(id)
    }
    /// Auto Create Item Masks: a Group masked to mesh item `item`, named
    /// after it, at the top of the tree.
    pub(crate) fn add_item_mask(&mut self, item: u64, name: &str) -> crate::Result<NodeId> {
        let id = self.add(NewLayer::Group, None)?;
        let i = self.index(id).expect("just added");
        self.nodes[i].name = self.unique_name(name);
        self.nodes[i].kind = NodeKind::Group(GroupMask {
            item: ItemMask::Item(item),
            ..Default::default()
        });
        Ok(id)
    }
    /// Copy a material table entry into its tree Material (Set Material).
    pub fn mirror_material(&mut self, tag: &str, material: &crate::Material) -> crate::Result<()> {
        let id = self.ensure_material(tag, material)?;
        let i = self.index(id).expect("ensured");
        if let NodeKind::Material(m) = &mut self.nodes[i].kind {
            m.copy_from(material);
        }
        Ok(())
    }
}

impl ShaderTree {
    /// Older files (before native version 15) stored Specular Amount as the
    /// reflectance itself; turn every stored value into the amount that
    /// renders the same: Materials, and Constant layers driving Specular
    /// Amount. Image-driven Specular Amount can't be converted and reads
    /// on the new curve (ST-Q05).
    pub(crate) fn convert_specular_from_reflectance(&mut self) {
        for node in &mut self.nodes {
            match &mut node.kind {
                NodeKind::Material(m) => {
                    m.specular_amount =
                        crate::material::specular_amount_for_reflectance(m.specular_amount);
                }
                NodeKind::Texture(TextureLayer {
                    source: TextureSource::Constant { value, .. },
                    effect: TextureEffect::SpecularAmount,
                    ..
                }) => {
                    *value = crate::material::specular_amount_for_reflectance(*value);
                }
                _ => {}
            }
        }
    }
}

impl crate::Scene {
    /// See [`ShaderTree::convert_specular_from_reflectance`]; the material
    /// table too.
    pub(crate) fn convert_specular_from_reflectance(&mut self) {
        for m in self.materials.values_mut() {
            m.specular = crate::material::specular_amount_for_reflectance(m.specular);
        }
        // A default tree wasn't in the file (it holds today's values).
        if !self.shader_tree.is_default() {
            self.shader_tree.convert_specular_from_reflectance();
        }
    }
    /// Map the scene's materials into a tree that was never saved (older
    /// files, imports): every material tag gets its group, and a stored
    /// `Default` fills the Base Material. Trees that were saved stay as
    /// they are.
    pub fn map_materials_into_default_tree(&mut self) -> crate::Result<()> {
        if let Some(tree) = self.mapped_default_tree()? {
            self.shader_tree = tree.into();
        }
        Ok(())
    }
    /// The default tree with the scene's materials mapped in, or `None`
    /// when the tree was edited or saved (it is then used as it is).
    pub(crate) fn mapped_default_tree(&self) -> crate::Result<Option<ShaderTree>> {
        // Before collecting the names, which visits every mesh.
        if !self.shader_tree.is_default() {
            return Ok(None);
        }
        self.map_names_into_default_tree(self.material_names())
    }
    /// `mapped_default_tree` with only the stored materials mapped in: no
    /// pass over every polygon's tag, so the viewport can afford it. A tag
    /// with no stored material gets default values there, which the
    /// viewport shows as the plain fill without needing its group.
    pub fn stored_materials_tree(&self) -> crate::Result<Option<ShaderTree>> {
        let names = std::iter::once(crate::material::DEFAULT_MATERIAL.to_owned())
            .chain(
                self.materials
                    .keys()
                    .filter(|n| !crate::material::is_default_name(n))
                    .cloned(),
            )
            .collect();
        self.map_names_into_default_tree(names)
    }
    fn map_names_into_default_tree(&self, names: Vec<String>) -> crate::Result<Option<ShaderTree>> {
        if !self.shader_tree.is_default() {
            return Ok(None);
        }
        let mut tree = self.shader_tree.to_owned_value();
        for name in names {
            let material = self.material_or_default(&name);
            if crate::material::is_default_name(&name) {
                if self.material(&name).is_some() {
                    tree.mirror_material(&name, &material)?;
                }
            } else {
                // Derived legacy groups must be the same on query, edit and replay.
                tree.ensure_material_with_style(&name, &material, Default::default())?;
            }
        }
        Ok(Some(tree))
    }
}

#[path = "shader_tree/channels.rs"]
mod channels;
pub use channels::*;

#[path = "shader_tree/layer_list.rs"]
mod layer_list;
pub use layer_list::*;

#[path = "shader_tree/layers.rs"]
mod layers;
pub use layers::*;

#[path = "shader_tree/edits.rs"]
mod edits;
pub use edits::*;

#[path = "shader_tree/clip_edits.rs"]
mod clip_edits;
pub use clip_edits::ClipEdit;

#[path = "shader_tree/image_names.rs"]
mod image_names;
pub use image_names::{NameEffect, effect_for_name, image_layer_name};

#[cfg(test)]
#[path = "shader_tree/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "shader_tree/editor_tests.rs"]
mod editor_tests;

#[cfg(test)]
#[path = "shader_tree/image_name_tests.rs"]
mod image_name_tests;

#[cfg(test)]
#[path = "shader_tree/mask_tests.rs"]
mod mask_tests;
