//! Layer kinds: texture layers and their settings, node layers, new-layer recipes.
use super::*;

/// An Image Map's adjustments (Tier 1 G-05), with the reference starting
/// values. Fractions are 0 to 1 (shown as percent).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageSettings {
    /// Black maps to Low, white to High (scalar effects only without
    /// `measured`).
    pub low_value: f64,
    pub high_value: f64,
    pub invert_red: bool,
    pub invert_green: bool,
    pub invert_blue: bool,
    pub gamma: f64,
    pub brightness: f64,
    pub contrast: f64,
    pub clamp: bool,
    pub swizzle: Swizzle,
    pub alpha: ImageAlpha,
    pub filtering: Filtering,
    /// Stored only (provisional): Cycles filters by `filtering` alone.
    pub antialiasing: bool,
    pub antialiasing_strength: f64,
    pub minimum_spot: f64,
    /// PSD Layer (PNT-302): which layer of a Photoshop image the map shows,
    /// by name; `None` is the Composite. Absent from files without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub psd_layer: Option<String>,
    /// Adjusts as the reference was measured to (LTL-33, 94): Low and High
    /// Value on every effect, before Contrast, and Brightness added last.
    /// Off in scenes saved before the marker, which keep their look.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub measured: bool,
}
impl Default for ImageSettings {
    fn default() -> Self {
        Self {
            low_value: 0.,
            high_value: 1.,
            invert_red: false,
            invert_green: false,
            invert_blue: false,
            gamma: 1.,
            brightness: 1.,
            contrast: 1.,
            clamp: false,
            swizzle: Swizzle::Rgba,
            alpha: ImageAlpha::Use,
            filtering: Filtering::Bilinear,
            antialiasing: true,
            antialiasing_strength: 1.,
            minimum_spot: 1.,
            psd_layer: None,
            measured: true,
        }
    }
}
/// What an Image Map saved without settings has: the defaults, and the look
/// from before the measurements.
fn settings_before_version_15() -> Box<ImageSettings> {
    Box::new(ImageSettings {
        measured: false,
        ..ImageSettings::default()
    })
}
impl ImageSettings {
    pub fn channels(&mut self) -> Vec<(&'static str, Channel<'_>)> {
        use Channel::*;
        vec![
            ("Low Value", PercentIn(&mut self.low_value, -10., 10.)),
            ("High Value", PercentIn(&mut self.high_value, -10., 10.)),
            ("Invert Red", Bool(&mut self.invert_red)),
            ("Invert Green", Bool(&mut self.invert_green)),
            ("Invert Blue", Bool(&mut self.invert_blue)),
            ("Gamma", Number(&mut self.gamma, 0.01, 10.)),
            ("Brightness", PercentIn(&mut self.brightness, 0., 10.)),
            ("Contrast", PercentIn(&mut self.contrast, 0., 10.)),
            ("Clamp", Bool(&mut self.clamp)),
            ("Antialiasing", Bool(&mut self.antialiasing)),
            (
                "Antialiasing Strength",
                Percent(&mut self.antialiasing_strength),
            ),
            ("Minimum Spot", Number(&mut self.minimum_spot, 0.01, 1e3)),
        ]
    }
}

/// The two-zone block every pattern texture shares (Tier 1 G-04): the
/// pattern's 0..1 value is shaped by Bias and Gain, then picks between
/// Zone 1 (at 0) and Zone 2 (at 1). Built ahead of the procedural
/// textures that will use it; no layer carries one yet (ST-Q13).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TwoZone {
    pub zone1_value: f64,
    pub zone1_color: [f64; 3],
    pub zone1_alpha: f64,
    pub zone2_value: f64,
    pub zone2_color: [f64; 3],
    pub zone2_alpha: f64,
    /// 0 to 1; 0.5 leaves the pattern alone.
    pub bias: f64,
    pub gain: f64,
}
impl Default for TwoZone {
    fn default() -> Self {
        Self {
            zone1_value: 0.,
            zone1_color: [0.; 3],
            zone1_alpha: 1.,
            zone2_value: 1.,
            zone2_color: [1.; 3],
            zone2_alpha: 1.,
            bias: 0.5,
            gain: 0.5,
        }
    }
}
impl TwoZone {
    /// The panel's rows.
    pub fn channels(&mut self) -> Vec<(&'static str, Channel<'_>)> {
        use Channel::*;
        vec![
            ("Value 1", Number(&mut self.zone1_value, -1e6, 1e6)),
            ("Color 1", Color(&mut self.zone1_color)),
            ("Alpha 1", Percent(&mut self.zone1_alpha)),
            ("Value 2", Number(&mut self.zone2_value, -1e6, 1e6)),
            ("Color 2", Color(&mut self.zone2_color)),
            ("Alpha 2", Percent(&mut self.zone2_alpha)),
            ("Bias", Percent(&mut self.bias)),
            ("Gain", Percent(&mut self.gain)),
        ]
    }
    /// Perlin's bias curve: `t^(ln b / ln 0.5)`; 0.5 is the identity,
    /// higher values push the pattern toward Zone 2 (provisional).
    pub fn bias(b: f64, t: f64) -> f64 {
        let b = b.clamp(1e-6, 1. - 1e-6);
        let t = t.clamp(0., 1.);
        if t == 0. {
            0.
        } else {
            t.powf(b.ln() / 0.5f64.ln())
        }
    }
    /// Perlin's gain curve: bias applied symmetrically about 0.5; 0.5 is
    /// the identity, higher values sharpen the change between the zones
    /// (provisional).
    pub fn gain(g: f64, t: f64) -> f64 {
        let t = t.clamp(0., 1.);
        let g = 1. - g.clamp(1e-6, 1. - 1e-6);
        if t < 0.5 {
            Self::bias(g, 2. * t) / 2.
        } else {
            1. - Self::bias(g, 2. - 2. * t) / 2.
        }
    }
    /// The zone blend for a pattern value `t` (0 = Zone 1, 1 = Zone 2):
    /// value, colour and alpha.
    pub fn sample(&self, t: f64) -> (f64, [f64; 3], f64) {
        let w = Self::gain(self.gain, Self::bias(self.bias, t));
        let lerp = |a: f64, b: f64| a + (b - a) * w;
        (
            lerp(self.zone1_value, self.zone2_value),
            [0, 1, 2].map(|i| lerp(self.zone1_color[i], self.zone2_color[i])),
            lerp(self.zone1_alpha, self.zone2_alpha),
        )
    }
}

/// What a texture layer samples.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum TextureSource {
    /// One colour, or one value for scalar effects (§6.6). Keeps its single
    /// colour and value (provisional, ST-Q13).
    Constant { color: [f64; 3], value: f64 },
    /// A scene image (`Scene::images` id), none until one is chosen, with
    /// its adjustments (G-05; absent before version 15: the defaults).
    ImageMap {
        image: Option<u64>,
        #[serde(default = "settings_before_version_15")]
        settings: Box<ImageSettings>,
    },
    /// A procedural pattern with two zones (procedural.rs). New in native
    /// version 20.
    Procedural(Box<crate::procedural::Procedural>),
    /// An input looked up on a curve (gradient.rs, new in native v22).
    Gradient(Box<crate::gradient::Gradient>),
    /// A mesh's weight or colour map (vertex_map_texture.rs, v22). A
    /// weight goes through the two-zone block.
    VertexMap {
        map: Option<crate::vertex_map_texture::VertexMapRef>,
        #[serde(default)]
        zones: TwoZone,
    },
    /// A random number per element looked up on curves (v22).
    Variation(Box<crate::vertex_map_texture::Variation>),
    /// An adjustment of the texture layer directly below (v22).
    Process(Box<crate::process_occlusion::Process>),
    /// How open the point is, through the two-zone block (v22).
    Occlusion(Box<crate::process_occlusion::Occlusion>),
    /// A dot at each end of a Stitch Generator's stitches (STM-14,
    /// v183).
    StitchHoles(crate::duplication::stitch_holes::StitchHoles),
}
impl TextureSource {
    pub fn label(&self) -> &'static str {
        match self {
            TextureSource::Constant { .. } => "Constant",
            TextureSource::ImageMap { .. } => "Image Map",
            TextureSource::Procedural(p) => p.kind().label(),
            TextureSource::Gradient(_) => "Gradient",
            TextureSource::VertexMap { .. } => "Vertex Map Texture",
            TextureSource::Variation(_) => "Variation Texture",
            TextureSource::Process(_) => "Process",
            TextureSource::Occlusion(_) => "Occlusion",
            TextureSource::StitchHoles(_) => "Stitch Holes",
        }
    }
}

/// A texture layer (§6.6). Where it lands on a surface comes from its
/// Texture Locator item (texture_locator.rs); several layers may share one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextureLayer {
    pub source: TextureSource,
    pub effect: TextureEffect,
    /// The Texture Locator item (Locator setting). `None` only until the
    /// scene gives it one (older files, layers added outside the panel);
    /// such a layer, or one whose locator was deleted, renders as UV Map
    /// with repeat 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locator: Option<u64>,
    /// Before native version 19 the projection was stored on the layer
    /// (and never rendered). Read only, to convert.
    #[serde(default, rename = "projection", skip_serializing)]
    pub legacy_projection: Option<Projection>,
    #[serde(default, rename = "axis", skip_serializing)]
    pub legacy_axis: Option<u8>,
    /// Ignore Scale Group (group extras §1): enclosing groups' Scale
    /// leaves this layer's size alone. New in native v22.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ignore_scale_group: bool,
    /// NM-13: instead of `effect`, drive this exposed input of the Node
    /// Material below it (by exposed name). Native v38.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_input: Option<Box<String>>,
}

/// A Node Material layer (NM-10..16): a finished surface from a node graph
/// in the shader tree's Nodes section, blended over the result below by
/// its opacity. Native v38.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeMaterialLayer {
    /// The graph (`ShaderTree::node_graphs` id); `None` until one is picked.
    pub graph: Option<u64>,
    /// This layer's own values for exposed inputs, by exposed name; the
    /// others come from the graph's defaults (NM-04).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub overrides: std::collections::BTreeMap<String, Vec<f64>>,
}

/// Item types under Render (§2.2).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum NodeKind {
    RenderOutput(OutputEffect),
    Shader(ShaderChannels),
    Material(Box<MaterialChannels>),
    /// Material Group: container + mask + blend.
    Group(GroupMask),
    /// Pure organiser.
    Folder,
    Texture(TextureLayer),
    /// Node Material (NM-10).
    NodeMaterial(NodeMaterialLayer),
}

/// The types Add Layer offers in this slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewLayer {
    Folder,
    Group,
    Shader,
    RenderOutput(OutputEffect),
    Material,
    Constant,
    ImageMap,
    /// Add Layer > Textures.
    Procedural(crate::procedural::ProceduralKind),
    Gradient,
    VertexMap,
    Variation,
    Process,
    Occlusion,
    /// A Node Material (NM-10). The edit that adds it gives it a graph
    /// (`nodes/new_graph.rs`).
    NodeMaterial,
}
impl NewLayer {
    pub fn label(self) -> &'static str {
        match self {
            NewLayer::Folder => "Folder",
            NewLayer::Group => "Group",
            NewLayer::Shader => "Shader",
            NewLayer::RenderOutput(effect) => effect.layer_name(),
            NewLayer::Material => "Material",
            NewLayer::Constant => "Constant",
            NewLayer::ImageMap => "Image Map",
            NewLayer::Procedural(kind) => kind.label(),
            NewLayer::Gradient => "Gradient",
            NewLayer::VertexMap => "Vertex Map Texture",
            NewLayer::Variation => "Variation Texture",
            NewLayer::Process => "Process",
            NewLayer::Occlusion => "Occlusion",
            NewLayer::NodeMaterial => "Node Material",
        }
    }
    pub(crate) fn kind(self) -> NodeKind {
        // The layer's locator item is made by the editor (it needs the
        // scene); its projection depends on the source (texture_locator.rs).
        let texture = |source: TextureSource| {
            NodeKind::Texture(TextureLayer {
                source,
                effect: TextureEffect::DiffuseColor,
                locator: None,
                legacy_projection: None,
                legacy_axis: None,
                ignore_scale_group: false,
                node_input: None,
            })
        };
        match self {
            NewLayer::Folder => NodeKind::Folder,
            // G-20: a new Material Group covers All.
            NewLayer::Group => NodeKind::Group(GroupMask {
                scope: Scope::All,
                ..GroupMask::default()
            }),
            NewLayer::Shader => NodeKind::Shader(ShaderChannels::default()),
            NewLayer::RenderOutput(effect) => NodeKind::RenderOutput(effect),
            // G-20: as the Base Material, without bump or displacement.
            NewLayer::Material => NodeKind::Material(Box::new(MaterialChannels {
                bump_amplitude: 0.,
                displacement_distance: 0.,
                ..MaterialChannels::default()
            })),
            // G-20: black, value 100 %.
            NewLayer::Constant => texture(TextureSource::Constant {
                color: [0.; 3],
                value: 1.,
            }),
            NewLayer::ImageMap => texture(TextureSource::ImageMap {
                image: None,
                settings: Box::default(),
            }),
            NewLayer::Procedural(kind) => texture(TextureSource::Procedural(Box::new(
                crate::procedural::Procedural::new(kind),
            ))),
            NewLayer::Gradient => texture(TextureSource::Gradient(Box::default())),
            // [measured] no map, zones black 0 % to white 100 %, 50 / 50.
            NewLayer::VertexMap => texture(TextureSource::VertexMap {
                map: None,
                zones: TwoZone::default(),
            }),
            NewLayer::Variation => texture(TextureSource::Variation(Box::default())),
            NewLayer::Process => texture(TextureSource::Process(Box::default())),
            NewLayer::Occlusion => texture(TextureSource::Occlusion(Box::default())),
            NewLayer::NodeMaterial => NodeKind::NodeMaterial(NodeMaterialLayer::default()),
        }
    }
}

impl NodeKind {
    /// The starting values of a layer like this one (CH-Q1: what the
    /// channel status light compares with and Reset to Default restores).
    /// A texture keeps its source type, image or map; the Base Material
    /// (`base_material`) starts from the full material defaults, other
    /// materials as Add Layer makes them. `None` for a Folder.
    pub fn defaults(&self, base_material: bool) -> Option<NodeKind> {
        Some(match self {
            NodeKind::Folder => return None,
            NodeKind::RenderOutput(e) => NewLayer::RenderOutput(*e).kind(),
            NodeKind::Shader(_) => NewLayer::Shader.kind(),
            NodeKind::Material(_) if base_material => NodeKind::Material(Box::default()),
            NodeKind::Material(_) => NewLayer::Material.kind(),
            NodeKind::Group(_) => NodeKind::Group(GroupMask::default()),
            // Defaults keep the graph and drop the overrides.
            NodeKind::NodeMaterial(n) => NodeKind::NodeMaterial(NodeMaterialLayer {
                graph: n.graph,
                overrides: Default::default(),
            }),
            NodeKind::Texture(t) => {
                let fresh = match &t.source {
                    TextureSource::Constant { .. } => NewLayer::Constant.kind(),
                    TextureSource::ImageMap { image, .. } => NodeKind::Texture(TextureLayer {
                        source: TextureSource::ImageMap {
                            image: *image,
                            settings: Box::default(),
                        },
                        ..t.clone()
                    }),
                    TextureSource::Procedural(p) => NewLayer::Procedural(p.kind()).kind(),
                    TextureSource::Gradient(_) => NewLayer::Gradient.kind(),
                    TextureSource::VertexMap { map, .. } => NodeKind::Texture(TextureLayer {
                        source: TextureSource::VertexMap {
                            map: map.clone(),
                            zones: TwoZone::default(),
                        },
                        ..t.clone()
                    }),
                    TextureSource::Variation(_) => NewLayer::Variation.kind(),
                    TextureSource::Process(_) => NewLayer::Process.kind(),
                    TextureSource::Occlusion(_) => NewLayer::Occlusion.kind(),
                    TextureSource::StitchHoles(h) => NodeKind::Texture(TextureLayer {
                        source: TextureSource::StitchHoles(h.defaults()),
                        ..t.clone()
                    }),
                };
                match fresh {
                    NodeKind::Texture(f) => NodeKind::Texture(TextureLayer {
                        source: f.source,
                        ..t.clone()
                    }),
                    other => other,
                }
            }
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub id: NodeId,
    /// `None`: directly under Render. Otherwise a Group or Folder.
    pub parent: Option<NodeId>,
    pub name: String,
    pub layer: Layer,
    pub kind: NodeKind,
    /// Editor colour and the other menu state (shader_layer_menu.rs).
    #[serde(
        default,
        skip_serializing_if = "crate::shader_layer_menu::LayerExtras::is_empty"
    )]
    pub extras: crate::shader_layer_menu::LayerExtras,
}
impl Node {
    /// Groups and Folders hold other layers. Materials, Shaders and Render
    /// Outputs don't (Q-42).
    pub fn is_container(&self) -> bool {
        matches!(self.kind, NodeKind::Group(_) | NodeKind::Folder)
            && self.extras.reference.is_none()
    }
    /// Whether `child` may sit inside this layer: anything in a Group or
    /// Folder; only textures (its layer masks, which may have masks of
    /// their own) inside a texture (§5.4, v0.1). Dropping a texture onto a
    /// texture to make a mask comes with ST-3.
    pub fn can_hold(&self, child: &Node) -> bool {
        self.is_container()
            || (matches!(self.kind, NodeKind::Texture(_))
                && matches!(child.kind, NodeKind::Texture(_)))
    }
    /// The type's name, for tooltips and the Properties header.
    pub fn type_label(&self) -> &'static str {
        match &self.kind {
            NodeKind::RenderOutput(_) => "Render Output",
            NodeKind::Shader(_) => "Shader",
            NodeKind::Material(_) => "Material",
            NodeKind::Group(_) => "Material Group",
            NodeKind::Folder if self.extras.reference.is_some() => "Reference",
            NodeKind::Folder => "Folder",
            NodeKind::Texture(t) => t.source.label(),
            NodeKind::NodeMaterial(_) => "Node Material",
        }
    }
    /// The panel's B column: blank for Normal (Q-30).
    pub fn blend_label(&self) -> &'static str {
        match self.layer.blend {
            BlendMode::Normal => "",
            mode => mode.label(),
        }
    }
    /// Every channel the Properties panel edits besides the Layer block.
    pub fn channels(&mut self) -> Vec<(&'static str, Channel<'_>)> {
        match &mut self.kind {
            NodeKind::Material(m) => m.channels(),
            NodeKind::Shader(s) => s.channels(),
            NodeKind::Group(g) => vec![
                (
                    "Apply to Sub-Group",
                    Channel::Bool(&mut g.apply_to_sub_group),
                ),
                (
                    "Apply to Item Instances",
                    Channel::Bool(&mut g.apply_to_instances),
                ),
                ("UV Horizontal and Vertical", Channel::Bool(&mut g.scale.uv)),
                ("Size", Channel::Bool(&mut g.scale.size)),
                ("Bump Amplitude", Channel::Bool(&mut g.scale.bump_amplitude)),
                (
                    "Absorption Distance",
                    Channel::Bool(&mut g.scale.absorption_distance),
                ),
                (
                    "Displacement Distance",
                    Channel::Bool(&mut g.scale.displacement_distance),
                ),
                (
                    "Subsurface Distance",
                    Channel::Bool(&mut g.scale.subsurface_distance),
                ),
                ("Scale", Channel::PercentIn(&mut g.scale.scale, 1e-4, 1e4)),
            ],
            NodeKind::Texture(t) => match &mut t.source {
                TextureSource::Constant { color, value } => vec![
                    ("Color", Channel::Color(color)),
                    ("Value", Channel::Number(value, -1e6, 1e6)),
                ],
                TextureSource::ImageMap { settings, .. } => settings.channels(),
                TextureSource::Procedural(p) => p.channels(),
                // Curves are checked by `Gradient::valid` and edited in the
                // panel's strips.
                TextureSource::Gradient(_) | TextureSource::Variation(_) => vec![],
                TextureSource::VertexMap { zones, .. } => zones.channels(),
                TextureSource::Process(p) => p.channels(),
                TextureSource::Occlusion(o) => o.channels(),
                TextureSource::StitchHoles(h) => {
                    vec![("Hole Size", Channel::Distance(&mut h.size))]
                }
            },
            // Exposed inputs are edited through the graph (node_material.rs).
            NodeKind::RenderOutput(_) | NodeKind::Folder | NodeKind::NodeMaterial(_) => vec![],
        }
    }
    pub(crate) fn validate(&self) -> crate::Result<()> {
        if self.name.trim().is_empty()
            || self.name.len() > 1024
            || self.name.chars().any(char::is_control)
        {
            return Err("Invalid shader tree layer name".into());
        }
        let o = self.layer.opacity;
        if !o.is_finite() || !(0.0..=1.0).contains(&o) {
            return Err(format!(
                "{}: Opacity must be between 0% and 100%",
                self.name
            ));
        }
        match &self.kind {
            NodeKind::Texture(TextureLayer {
                source: TextureSource::Procedural(p),
                ..
            }) => p.validate().map_err(|e| format!("{}: {e}", self.name))?,
            NodeKind::Group(g) if matches!(&g.tag, TagMask::Name(t) if t.trim().is_empty()) => {
                return Err(format!("{}: empty polygon tag", self.name));
            }
            NodeKind::Texture(TextureLayer {
                source: TextureSource::Gradient(g),
                ..
            }) if !g.valid() => {
                return Err(format!("{}: invalid gradient keys", self.name));
            }
            NodeKind::Texture(TextureLayer {
                source: TextureSource::Variation(v),
                ..
            }) if !v.valid() => {
                return Err(format!("{}: invalid variation keys", self.name));
            }
            NodeKind::Texture(TextureLayer {
                source: TextureSource::Occlusion(o),
                ..
            }) if !o.valid() => {
                return Err(format!("{}: Occlusion Rays must be 1 to 1024", self.name));
            }
            _ => {}
        }
        let mut copy = self.clone();
        if let Some((name, _)) = copy.channels().into_iter().find(|(_, c)| !c.valid()) {
            return Err(format!("{}: {name} is out of range", self.name));
        }
        Ok(())
    }
}

/// Where dropped rows land: a parent (`None` = Render) and the position
/// among that parent's children before the move, 0 = top (so "below row
/// k" is k + 1 whether or not the moved rows were above it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drop {
    pub parent: Option<NodeId>,
    pub index: usize,
}
