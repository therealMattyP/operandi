//! Bake items: baking render outputs into textures, with settings a scene
//! remembers so the same bake can be repeated (bake items spec v2,
//! sections 2 to 4 and 7).
//!
//! An item lists the meshes baked into (targets), the meshes whose look is
//! baked (sources) and the Render Outputs, and says where the pictures go.
//! A texture bake item lists textures of the Shader Tree instead of outputs
//! and bakes into their images (`textures.rs`). [`BakePlan`] is what one
//! item bakes in a scene; the app hands it to Cycles. What's wrong with an item is `checks.rs`' business, the names of
//! its files `files.rs`', the commands `commands.rs`'.
use crate::render_outputs::RenderOutput;
use crate::shader_tree::{NodeId, NodeKind, OutputEffect};
use crate::{Item, Scene};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub mod checks;
pub mod commands;
pub mod files;
pub mod textures;

/// The first UDIM tile: U and V 0 to 1.
pub const FIRST_TILE: u32 = 1001;
/// The last tile a UDIM number can name.
pub const LAST_TILE: u32 = 9999;
/// How far a bake's border reaches: the pixels past the last one painted,
/// as the preference counts them, so one less is filled.
pub const DEFAULT_BORDER: u32 = 32;
/// The tangent space normal map's name, in lists and file names.
pub const TANGENT_NORMAL: &str = "Tangent Normal";
/// Width and height of a new item's pictures.
const DEFAULT_SIDE: u32 = 1024;

/// The file types a bake writes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BakeFormat {
    #[default]
    Png8,
    Png16,
    Jpeg,
    Tiff8,
    Tiff16,
    Exr,
    /// Every output in one file, a layer each.
    ExrLayered,
    Hdr,
    Tga,
    Bmp,
}

impl BakeFormat {
    pub const ALL: [Self; 10] = [
        Self::Png8,
        Self::Png16,
        Self::Jpeg,
        Self::Tiff8,
        Self::Tiff16,
        Self::Exr,
        Self::ExrLayered,
        Self::Hdr,
        Self::Tga,
        Self::Bmp,
    ];

    /// The name the Render window's Save As uses for the same format.
    pub fn label(self) -> &'static str {
        match self {
            Self::Png8 => "PNG (8-bit)",
            Self::Png16 => "PNG (16-bit)",
            Self::Jpeg => "JPEG",
            Self::Tiff8 => "TIFF (8-bit)",
            Self::Tiff16 => "TIFF (16-bit)",
            Self::Exr => "OpenEXR (float)",
            Self::ExrLayered => "OpenEXR Multilayer",
            Self::Hdr => "Radiance HDR",
            Self::Tga => "Targa",
            Self::Bmp => "BMP",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Png8 | Self::Png16 => "png",
            Self::Jpeg => "jpg",
            Self::Tiff8 | Self::Tiff16 => "tif",
            Self::Exr | Self::ExrLayered => "exr",
            Self::Hdr => "hdr",
            Self::Tga => "tga",
            Self::Bmp => "bmp",
        }
    }
}

/// What a bake item bakes into; it keeps the kind it was made with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BakeKind {
    /// Render Outputs into pictures of their own.
    #[default]
    Outputs,
    /// The images of textures in the Shader Tree.
    Textures,
}

impl BakeKind {
    pub const ALL: [Self; 2] = [Self::Outputs, Self::Textures];

    /// The word commands use.
    pub fn word(self) -> &'static str {
        match self {
            Self::Outputs => "outputs",
            Self::Textures => "textures",
        }
    }

    fn is_outputs(&self) -> bool {
        *self == Self::Outputs
    }
}

/// A bake item. The settings of outputs and files are read only for
/// [`BakeKind::Outputs`], `textures` only for [`BakeKind::Textures`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BakeItem {
    /// From the scene's id counter, so renames keep links.
    pub id: u64,
    pub name: String,
    /// Saved from native version 186 on, like `textures`.
    #[serde(skip_serializing_if = "BakeKind::is_outputs")]
    pub kind: BakeKind,
    /// The Image Map layers baked into, one after another.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub textures: Vec<NodeId>,
    /// The meshes baked into; empty: every mesh that has the UV map.
    pub targets: Vec<u64>,
    /// The meshes whose look is baked; empty: every mesh without the UV
    /// map. Read only with `from_source`.
    pub sources: Vec<u64>,
    /// The Render Outputs (Shader Tree layers); empty, and no tangent
    /// normal either: every enabled one.
    pub outputs: Vec<NodeId>,
    /// Bakes a tangent space normal map too. Only a bake can make one: it
    /// needs the UV map, so it is no Render Output of the scene's.
    pub tangent_normal: bool,
    pub uv_map: String,
    /// A morph map of the targets that says how far to look for sources.
    pub cage: String,
    /// How far to look for sources, in metres, on both sides.
    pub distance: f64,
    pub from_source: bool,
    pub hidden_targets: bool,
    pub hidden_sources: bool,
    pub hidden_outputs: bool,
    pub save: bool,
    pub width: u32,
    pub height: u32,
    /// The file name without its extension (`item_files.rs`).
    pub pattern: String,
    pub folder: String,
    pub format: BakeFormat,
    pub udim: bool,
    pub udim_start: u32,
    pub udim_end: u32,
}

impl Default for BakeItem {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            kind: BakeKind::default(),
            textures: Vec::new(),
            targets: Vec::new(),
            sources: Vec::new(),
            outputs: Vec::new(),
            tangent_normal: false,
            uv_map: String::new(),
            cage: String::new(),
            distance: 0.0,
            from_source: false,
            hidden_targets: false,
            hidden_sources: false,
            hidden_outputs: false,
            save: false,
            width: DEFAULT_SIDE,
            height: DEFAULT_SIDE,
            pattern: String::new(),
            folder: String::new(),
            format: BakeFormat::default(),
            udim: false,
            udim_start: FIRST_TILE,
            udim_end: FIRST_TILE,
        }
    }
}

impl BakeItem {
    /// Whether nothing is listed to bake: every enabled Render Output is.
    pub fn bakes_every_output(&self) -> bool {
        self.outputs.is_empty() && !self.tangent_normal
    }

    /// Whether other meshes' look is baked. With no distance and no cage
    /// there is nowhere to look, and the targets' own look is.
    pub fn looks_at_sources(&self) -> bool {
        self.from_source && (self.distance > 0.0 || !self.cage.is_empty())
    }

    /// The meshes baked into, among those of `scene`. A listed mesh
    /// without the UV map stays in; it adds nothing to the picture.
    pub fn target_meshes<'a>(&self, scene: &'a Scene) -> Vec<&'a Item> {
        let has_map = |i: &&Item| {
            i.mesh.uv_maps.contains_key(&self.uv_map)
                && crate::replicator::copy_replicator(i.id).is_none()
        };
        match self.targets.is_empty() {
            true => meshes(scene).filter(has_map).collect(),
            false => meshes(scene)
                .filter(|i| self.targets.contains(&i.id))
                .collect(),
        }
    }

    /// The meshes whose look is baked onto the targets.
    pub fn source_meshes<'a>(&self, scene: &'a Scene) -> Vec<&'a Item> {
        let no_map = |i: &&Item| !i.mesh.uv_maps.contains_key(&self.uv_map);
        match self.sources.is_empty() {
            true => meshes(scene).filter(no_map).collect(),
            false => meshes(scene)
                .filter(|i| self.sources.contains(&i.id))
                .collect(),
        }
    }

    /// The folder it saves in, when that isn't there.
    pub fn missing_folder(&self) -> Option<&Path> {
        let folder = Path::new(&self.folder);
        (self.save && !self.folder.is_empty() && !folder.is_dir()).then_some(folder)
    }

    /// The UDIM tiles it bakes, one set of pictures each.
    pub fn tiles(&self) -> std::ops::RangeInclusive<u32> {
        match self.udim {
            true => self.udim_start..=self.udim_end,
            false => FIRST_TILE..=FIRST_TILE,
        }
    }
}

fn meshes(scene: &Scene) -> impl Iterator<Item = &Item> {
    let has_polygons = |i: &&Item| i.is_mesh() && !i.mesh.faces.is_empty();
    scene.items.iter().filter(has_polygons)
}

/// What a bake item bakes in one scene.
#[derive(Clone, Debug)]
pub struct BakePlan {
    /// The scene to render: the item's outputs are its enabled ones, and
    /// hidden meshes the item bakes anyway are shown.
    pub scene: Scene,
    pub targets: Vec<u64>,
    /// `None`: the targets' own look.
    pub sources: Option<Vec<u64>>,
    /// The pictures to make, in Shader Tree order, the tangent space
    /// normal map last.
    pub outputs: Vec<RenderOutput>,
    /// Where in `outputs` the tangent space normal map is.
    pub tangent_normal: Option<usize>,
}

impl BakePlan {
    /// `item`'s bake of `scene` (the evaluated one, as renders use it).
    pub fn new(scene: &Scene, item: &BakeItem) -> Self {
        let ids = |items: Vec<&Item>| items.into_iter().map(|i| i.id).collect::<Vec<_>>();
        let targets = ids(item.target_meshes(scene));
        let sources = (item.looks_at_sources()).then(|| ids(item.source_meshes(scene)));
        let mut scene = scene.resolved_eyes();
        let mut show = |ids: &[u64]| {
            for i in scene.items.iter_mut().filter(|i| ids.contains(&i.id)) {
                i.visible = true;
            }
        };
        if item.hidden_targets {
            show(&targets);
        }
        if item.hidden_sources {
            show(sources.as_deref().unwrap_or_default());
        }
        keep_outputs(&mut scene, item);
        let mut outputs = scene.shading_tree().render_outputs();
        let tangent_normal = item.tangent_normal.then_some(outputs.len());
        if item.tangent_normal {
            outputs.push(tangent_normal_output());
        }
        Self {
            scene,
            targets,
            sources,
            outputs,
            tangent_normal,
        }
    }
}

/// Stands for the tangent space normal map among a bake's outputs. It reads
/// what a Shading Normal reads; the bake turns that into tangent space.
fn tangent_normal_output() -> RenderOutput {
    RenderOutput {
        // No Shader Tree layer.
        id: 0,
        name: TANGENT_NORMAL.into(),
        effect: OutputEffect::ShadingNormal,
        settings: Default::default(),
        in_group: false,
    }
}

/// Switches off the Render Outputs `item` doesn't bake, and on those it
/// bakes though they are off. Baked with a Final Color, an Alpha output
/// makes no picture of its own: every picture carries its alpha.
fn keep_outputs(scene: &mut Scene, item: &BakeItem) {
    let mut kinds = Vec::new();
    for node in &mut scene.shader_tree.nodes {
        let NodeKind::RenderOutput(effect) = node.kind else {
            continue;
        };
        let listed = item.outputs.contains(&node.id);
        node.layer.enable = match item.bakes_every_output() {
            true => node.layer.enable,
            false => listed && (node.layer.enable || item.hidden_outputs),
        };
        if node.layer.enable {
            kinds.push(effect);
        }
    }
    if !kinds.contains(&OutputEffect::FinalColor) {
        return;
    }
    for node in &mut scene.shader_tree.nodes {
        if matches!(node.kind, NodeKind::RenderOutput(OutputEffect::Alpha)) {
            node.layer.enable = false;
        }
    }
}

/// Bakes the app runs (it has Cycles).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BakeRequest {
    /// These items, in this order.
    Bake {
        items: Vec<u64>,
        /// Makes the folders the items save in when they aren't there.
        create_folders: bool,
    },
    Cancel,
}

impl Scene {
    pub fn bake_item(&self, id: u64) -> Option<&BakeItem> {
        self.bake_items.iter().find(|b| b.id == id)
    }
}
