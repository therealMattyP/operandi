//! The icon of what a node stands for, before its name (NG-90a; Sylvain,
//! 2026-12-20; UIC-139: a list row reads type icon, then name, and a node
//! reads the same). The rig Schematic's item nodes and the Mesh Stack
//! level's nodes take the icon the rest of the app shows for the same
//! thing:
//!
//! - an item, its Items list icon (`render/item_icons.rs`, from the set
//!   that reads on the panel, light outlines on a dark theme): a mesh, a
//!   mesh with a Mesh Stack, a locator, a camera, each light, a falloff…;
//! - a mesh operation, its Mesh Stack list icon (`mesh_stack_ui::op_icon`);
//! - on a stack level, Base Mesh the mesh icon, Result the mesh with a
//!   stack, a linked mesh its own item's, a selection the selection set
//!   icon, a falloff the falloff icon.
//!
//! A piece (a constraint, a modifier), or a kind with no icon of its own
//! yet, shows none: never a stand-in drawn for the graph. The icon dims
//! with a disabled node and never takes the selection's colour.
use crate::controls::icons::Icon;
use crate::controls::tree_list::RowIcon;
use crate::node_canvas::model::{BoxIcon, CanvasModel, Display};
use eframe::egui::{Color32, Ui};
use operandi_core::Scene;
use operandi_core::rig_schematic::Schematic;
use operandi_core::stack_level::StackNode;

/// The icon's side on screen at zoom 1, in points (NG-90a: "at the
/// label's height, 16 points"); its texture follows the zoom.
const ICON_PT: f32 = 16.;
/// Texture sizes are rounded to these steps, in points, so zooming
/// doesn't load a new texture every frame.
const SIZE_STEP: f32 = 8.;
/// A disabled (off or unplugged) node's icon: the same art, faded like
/// its name (NG-100; the stack level's `OFF_TINT`).
const OFF_ALPHA: f32 = 0.45;

/// An item's Items list icon, when it has one of its own (a texture
/// locator's glyph isn't an icon).
pub(crate) fn item_icon(item: &operandi_core::Item) -> Option<Icon> {
    match crate::render::item_icons::row_icon(item) {
        RowIcon::Icon(icon) => Some(icon),
        _ => None,
    }
}

/// The icon a Mesh Stack level node shows (NG-90a), from its role.
pub(crate) fn stack_node_icon(scene: &Scene, n: &StackNode) -> Option<Icon> {
    let id = |key: &str| {
        key.split_once(':')
            .and_then(|(_, id)| id.parse::<u64>().ok())
    };
    match n.role {
        "base" => Some(Icon::ListMesh),
        "result" => Some(Icon::ListMeshStack),
        "step" => n
            .kind
            .as_deref()
            .and_then(crate::items::mesh_stack_ui::op_icon),
        "item" => id(&n.key).and_then(|i| scene.item(i)).and_then(item_icon),
        "selection" => Some(Icon::TagSelectionSet),
        "falloff" => Some(Icon::ListFalloff),
        _ => None,
    }
}

/// `icon` loaded for a box at `zoom`, dimmed when `faded`.
pub(crate) fn box_icon(ui: &Ui, icon: Icon, zoom: f32, faded: bool) -> Option<BoxIcon> {
    box_art(ui, icon, zoom, faded, false)
}
fn box_art(ui: &Ui, icon: Icon, zoom: f32, faded: bool, stack: bool) -> Option<BoxIcon> {
    let size = ((ICON_PT * zoom) / SIZE_STEP).ceil().max(1.) * SIZE_STEP;
    let texture = crate::controls::icons::texture_id(ui, icon, size, stack)?;
    let tint = if faded {
        Color32::WHITE.gamma_multiply(OFF_ALPHA)
    } else {
        Color32::WHITE
    };
    Some(BoxIcon { texture, tint })
}

/// The rig page's item nodes take their items' icons; pieces, groups,
/// pins and notes keep none.
pub(crate) fn add_rig_icons(
    ui: &Ui,
    scene: &Scene,
    schematic: &Schematic,
    zoom: f32,
    model: &mut CanvasModel,
) {
    for b in &mut model.boxes {
        if !matches!(b.display, Display::Compact | Display::Expanded) {
            continue;
        }
        let Some(n) = schematic.nodes.iter().find(|n| !n.piece && n.key == b.id.0) else {
            continue;
        };
        b.icon = scene
            .item(n.id)
            .and_then(item_icon)
            .and_then(|icon| box_icon(ui, icon, zoom, false));
    }
}

/// A Mesh Stack level's nodes take their icons (NG-90a), faded with a
/// step turned off or unplugged.
pub(crate) fn add_stack_icons(
    ui: &Ui,
    scene: &Scene,
    nodes: &[StackNode],
    zoom: f32,
    model: &mut CanvasModel,
) {
    for b in &mut model.boxes {
        let Some(n) = nodes.iter().find(|n| n.key == b.id.0) else {
            continue;
        };
        b.icon = stack_node_icon(scene, n)
            .and_then(|icon| box_art(ui, icon, zoom, !n.enabled || n.unplugged, n.role == "step"));
    }
}
