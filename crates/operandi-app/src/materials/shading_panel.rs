//! The Shading tab: the scene's shader tree (ST-1,
//! specifications/shader-tree-2026-11-05). The tree and every edit live in
//! `operandi_core::shader_tree`; this file draws the panel and turns clicks
//! into `Command::ShaderTree` edits, so undo, save and the MCP bridge see
//! the same operations.
//!
//! Provisional in this slice: the Materials view and Filter on Selection
//! show the full tree; Library, Nodes, Bake Items and FX are empty fixed
//! rows; Lights lists the scene's lights (a click selects one); nothing renders
//! from the tree yet (ST-4).
use crate::tree_list::{
    self, Cell, Column, DropAt, Heading, RowIcon, Selected, TreeEvent, TreeHooks, TreeRow, TreeSpec,
};
use crate::unavailable::Gate;
use crate::*;
use operandi_core::scaffold::ChannelValue;
use operandi_core::shader_layer_menu::ShaderClipboard;
use operandi_core::shader_tree::{
    BlendMode, Channel, Drop as TreeDrop, ItemMask, NewLayer, Node, NodeId, NodeKind, OutputEffect,
    Projection, ShaderChannels, ShaderEffect, ShaderTreeEdit, TagMask, TagType, TextureEffect,
};
use operandi_core::texture_locator::{
    FalloffType, FrontCulling, RandomOffsets, TangentType, Tiling, uses_axis,
};
use std::collections::BTreeSet;
use theme::workspace as palette;

/// An item picker: "(none)" plus `list` (id, name); a missing id shows
/// "(missing)".
/// "(mixed)" while several selected layers disagree (MLE-04).
fn item_combo(ui: &mut Ui, salt: &str, slot: &mut Option<u64>, list: &[(u64, String)]) {
    let shown = slot.map_or("(none)".to_owned(), |id| {
        list.iter()
            .find(|(i, _)| *i == id)
            .map_or("(missing)".to_owned(), |(_, n)| n.clone())
    });
    let choices = std::iter::once((None, "(none)"))
        .chain(list.iter().map(|(id, name)| (Some(*id), name.as_str())));
    properties::mixed_pick(ui, salt, shown, slot, choices);
}

const BLEND: f32 = 34.;
const PERCENT: f32 = 40.;
const EFFECT: f32 = 92.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ShadingView {
    #[default]
    ShaderTree,
    /// Stub: shows the same tree for now (ST-3).
    Materials,
}

/// The Filter dropdown (§4.1). Filtering only hides rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ShadingFilter {
    #[default]
    None,
    Material,
    Texture,
    Group,
    Shader,
    RenderOutput,
    FurMaterials,
    /// Stub: shows every row for now.
    OnSelection,
}
impl ShadingFilter {
    const ALL: [ShadingFilter; 8] = [
        Self::None,
        Self::Material,
        Self::Texture,
        Self::Group,
        Self::Shader,
        Self::RenderOutput,
        Self::FurMaterials,
        Self::OnSelection,
    ];
    fn label(self) -> &'static str {
        match self {
            Self::None => "(none)",
            Self::Material => "Material",
            Self::Texture => "Texture",
            Self::Group => "Group",
            Self::Shader => "Shader",
            Self::RenderOutput => "Render Output",
            Self::FurMaterials => "Fur Materials",
            Self::OnSelection => "Filter on Selection",
        }
    }
    pub(super) fn shows(self, node: &Node) -> bool {
        match self {
            Self::None | Self::OnSelection => true,
            Self::Material => matches!(node.kind, NodeKind::Material(_)),
            Self::Texture => matches!(node.kind, NodeKind::Texture(_)),
            Self::Group => matches!(node.kind, NodeKind::Group(_) | NodeKind::Folder),
            Self::Shader => matches!(node.kind, NodeKind::Shader(_)),
            Self::RenderOutput => matches!(node.kind, NodeKind::RenderOutput(_)),
            // No fur materials exist yet.
            Self::FurMaterials => false,
        }
    }
}

/// The name of a texture layer's second Properties tab (UIC-100: it sits
/// in the panel's vertical strip, after the layer's own tab; #140).
pub(crate) const LOCATOR_TAB: &str = "Texture Locator";

/// A row of the Shader Tree list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ShaderKey {
    /// A fixed top-level row: Render, Library, Nodes, Lights,
    /// Environments, Bake Items, FX.
    Section(&'static str),
    Layer(NodeId),
    /// A texture layer's Texture Locator attribute row.
    Locator(NodeId),
    /// A light under the Lights section, by item id (#279: a click
    /// selects it).
    Light(u64),
    /// An Environment item under Environments (ENV §6), by item id.
    Environment(u64),
    /// Its Environment Material row (by the environment's item id).
    EnvironmentMaterial(u64),
    /// A texture layer under an environment (item id, layer id).
    EnvironmentLayer(u64, NodeId),
    /// A node graph under Nodes (NM-04), by its id.
    Graph(u64),
    /// A Material Group's "Nodes (N)" row: its free nodes (NE-11).
    Nodes(NodeId),
}

const COLUMNS: usize = 5;

/// UIC-152: the enable eye, Name, then blend mode, opacity and effect.
pub(crate) fn shading_spec() -> TreeSpec {
    TreeSpec {
        id: "shader-tree",
        columns: vec![
            Column::state(
                Heading::Eye,
                "Enable · drag down to change several, Alt+click for only this one",
            ),
            Column::name(),
            Column::value("B", BLEND, "Blend mode"),
            Column::value("%", PERCENT, "Opacity"),
            Column::value("Effect", EFFECT, "What the layer drives"),
        ],
        own_search: false,
        // #1121: Name's divider drags left too (UIC-41), with Effect taking
        // what Name gives up; until then Name takes the spare width
        // (UIC-135). Without this, B couldn't move left of where the
        // panel's width put it.
        last_fills: true,
    }
}

/// The custom value cells and right-click menus.
struct ShadingHooks<'a> {
    app: &'a mut Operandi,
    file_pointer: Option<Pos2>,
    file_drop: &'a mut Option<FileDrop>,
}

impl TreeHooks<ShaderKey> for ShadingHooks<'_> {
    fn file_drag_pointer(&self) -> Option<Pos2> {
        self.file_pointer
    }

    fn file_drop_target(
        &mut self,
        at: DropAt<ShaderKey>,
        center: Option<ShaderKey>,
    ) -> Option<DropAt<ShaderKey>> {
        let (at, target) = self.app.shader_file_drop_target(at, center)?;
        *self.file_drop = Some(FileDrop::Insert(target));
        Some(at)
    }

    fn cell(&mut self, ui: &mut Ui, column: usize, key: ShaderKey, rect: Rect) {
        let ShaderKey::Layer(id) = key else {
            return;
        };
        let Some(node) = self.app.editor.scene.shader_tree.get(id).cloned() else {
            return;
        };
        match column {
            2 => self.app.blend_cell(ui, rect, &node),
            3 => self.app.opacity_cell(ui, rect, &node),
            4 => self.app.effect_cell(ui, rect, &node),
            _ => {}
        }
    }
    fn has_row_menu(&self, key: ShaderKey) -> bool {
        matches!(
            key,
            ShaderKey::Layer(_)
                | ShaderKey::Section("Render")
                | ShaderKey::Section("Environments")
                | ShaderKey::Environment(_)
                | ShaderKey::EnvironmentMaterial(_)
        )
    }
    fn row_menu(&mut self, ui: &mut Ui, key: ShaderKey, rename: &mut dyn FnMut()) {
        match key {
            ShaderKey::Layer(id) => {
                // #299: a Material Group's own item, above Rename… (provisional).
                self.app.rename_material_menu_item(ui, id);
                self.app.layer_menu(ui, id, rename)
            }
            ShaderKey::Environment(id) => self.app.environment_menu(ui, Some(id), rename),
            // EP §Save: the Environment Material's menu saves a preset.
            ShaderKey::EnvironmentMaterial(id) => {
                self.app.menu_owned_input = true;
                if ui.button("Save Environment Preset…").clicked() {
                    ui.close();
                    self.app.execute(&format!("preset.saveAs item:{id}"));
                }
            }
            ShaderKey::Section("Environments") => self.app.environment_menu(ui, None, rename),
            // PB-42: right-click the Render item to save its settings.
            ShaderKey::Section(_) => {
                self.app.menu_owned_input = true;
                if ui.button("Save Preset…").clicked() {
                    self.app
                        .request_save_preset(operandi_core::preset::PresetSource::RenderSettings);
                    ui.close();
                }
            }
            ShaderKey::Locator(_)
            | ShaderKey::Light(_)
            | ShaderKey::Graph(_)
            | ShaderKey::Nodes(_)
            | ShaderKey::EnvironmentLayer(..) => {}
        }
    }
}

/// Panel state that isn't part of the document (not undone, not saved).
#[derive(Default)]
pub(crate) struct ShadingPanel {
    /// Insertion point under the OS file drag in this frame.
    pub(crate) file_drop: Option<FileDrop>,
    /// Texture rows whose locator row is shown (the small expander).
    pub(crate) locator_open: BTreeSet<NodeId>,
    /// The open Rename Material… dialog (#299).
    pub(crate) rename_material:
        Option<crate::materials::material_rename_dialog::RenameMaterialDialog>,
    /// Selected rows, in click order.
    pub(crate) selected: Vec<NodeId>,
    pub(crate) anchor: Option<NodeId>,
    collapsed: BTreeSet<NodeId>,
    pub(super) render_collapsed: bool,
    /// The Render row is selected (RI-02); it counts only while no layer
    /// or environment row is (`Operandi::render_item_selected`).
    pub(crate) render_selected: bool,
    /// The undo gesture of a Render item field drag (one step per drag).
    pub(crate) render_gesture: Option<u64>,
    /// The last edit of the linked Frame Width and Height.
    pub(crate) frame_link: Option<crate::render::frame_size_link::LinkedEdit>,
    /// Expanded section rows (Lights, Environments).
    pub(crate) open_sections: BTreeSet<&'static str>,
    /// The selected Environment or Environment Material row (ENV §7); a
    /// layer selection clears it and it clears the layer selection.
    pub(crate) environment: Option<crate::environment_ui::EnvironmentRow>,
    /// Environment rows closed with their triangle (open by default).
    environments_closed: BTreeSet<u64>,
    /// The Shift-click anchor among Environment rows (§3.3).
    pub(crate) environment_anchor: Option<u64>,
    /// The Lights rows' Shift+click anchor (UIC-31, #279).
    pub(crate) light_anchor: Option<u64>,
    /// The list's view state (tree_list.rs): rename, drags, eye sweeps,
    /// search, column widths.
    pub(crate) tree: Box<tree_list::TreeState<ShaderKey>>,
    /// An Alt+click "only this layer" and the layers it turned off.
    solo: Option<(NodeId, Vec<NodeId>)>,
    /// The layer whose % is being dragged, for one undo step per drag.
    opacity_drag: Option<NodeId>,
    /// The Gradient layer the Edit Gradient window edits (GR-Q03 v2).
    pub(crate) gradient_window: Option<NodeId>,
    /// Curves the Edit Gradient window used before, newest first, for its
    /// Recent group (this session only, GR-Q09).
    pub(crate) gradient_recent: Vec<operandi_core::gradient::Gradient>,
    /// Each layer row's cells from the last frame (tests and drags).
    pub(crate) row_rects: std::collections::BTreeMap<NodeId, [Rect; 5]>,
    /// The Properties Name field while it is being typed in.
    name_draft: Option<(NodeId, String)>,
    pub(crate) view: ShadingView,
    pub(crate) filter: ShadingFilter,
    /// Operandi's own shader clipboard (layer menu §5).
    pub(crate) clipboard: Option<Box<ShaderClipboard>>,
    /// Layers waiting on the delete confirmation (deleting a source takes
    /// its instances, layer menu §3).
    pub(crate) confirm_delete: Option<Vec<NodeId>>,
    /// The selected graph row under Nodes (NM-04); a layer selection
    /// clears it.
    pub(crate) graph: Option<u64>,
    /// The graph whose shared default is being dragged (one undo step).
    pub(crate) graph_drag: Option<u64>,
    /// Rows Esc dropped, for Undo and Redo (ESC-10).
    dropped_rows: Vec<DroppedRows>,
}

/// The Shader Tree's selected rows of every kind.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ShaderRows {
    layers: Vec<NodeId>,
    render: bool,
    environment: Option<crate::environment_ui::EnvironmentRow>,
    graph: Option<u64>,
}

impl ShaderRows {
    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// The rows one undo step dropped: the step's mark in that scene tab.
struct DroppedRows {
    scene: u64,
    mark: u64,
    rows: ShaderRows,
}

impl ShadingPanel {
    pub(crate) fn selected_rows(&self) -> ShaderRows {
        ShaderRows {
            layers: self.selected.clone(),
            render: self.render_selected,
            environment: self.environment,
            graph: self.graph,
        }
    }
    fn select_rows(&mut self, rows: ShaderRows) {
        self.selected = rows.layers;
        self.render_selected = rows.render;
        self.environment = rows.environment;
        self.graph = rows.graph;
    }
    pub(crate) fn has_selected_rows(&self) -> bool {
        !self.selected_rows().is_empty()
    }
    /// Deselects every row and remembers them under the undo step `mark` of
    /// the scene tab `scene`, for `follow_dropped_rows`.
    pub(crate) fn drop_rows(&mut self, scene: u64, mark: Option<u64>) {
        let rows = self.selected_rows();
        self.select_rows(ShaderRows::default());
        if let Some(mark) = mark {
            // A new step replaces any undone one with the same mark.
            self.dropped_rows
                .retain(|d| (d.scene, d.mark) != (scene, mark));
            self.dropped_rows.push(DroppedRows { scene, mark, rows });
        }
    }
    /// The step `mark` was just undone or redone: its rows come back, or go
    /// again.
    pub(crate) fn follow_dropped_rows(&mut self, scene: u64, mark: Option<u64>, undone: bool) {
        let Some(dropped) = self
            .dropped_rows
            .iter()
            .find(|d| d.scene == scene && Some(d.mark) == mark)
        else {
            return;
        };
        let rows = if undone {
            dropped.rows.clone()
        } else {
            ShaderRows::default()
        };
        self.select_rows(rows);
    }
    pub(crate) fn environments_closed_contains(&self, id: u64) -> bool {
        self.environments_closed.contains(&id)
    }
    /// Open every folder and group above the layers `ids`, so the rows show
    /// (#1230: a material picked in the viewport was hidden in a collapsed
    /// parent).
    pub(crate) fn reveal_layers(
        &mut self,
        tree: &operandi_core::shader_tree::ShaderTree,
        ids: &[NodeId],
    ) {
        for &id in ids {
            let mut at = tree.get(id).and_then(|n| n.parent);
            while let Some(parent) = at {
                self.collapsed.remove(&parent);
                at = tree.get(parent).and_then(|n| n.parent);
            }
        }
    }
    #[cfg(test)]
    pub(crate) fn collapsed_for_test(&mut self, id: NodeId) {
        self.collapsed.insert(id);
    }
    #[cfg(test)]
    pub(crate) fn is_collapsed(&self, id: NodeId) -> bool {
        self.collapsed.contains(&id)
    }
    /// Makes a node graph under Nodes the selected row.
    pub(crate) fn pick_graph(&mut self, id: u64) {
        self.environment = None;
        self.selected.clear();
        self.anchor = None;
        self.graph = Some(id);
    }
    /// Show environment `id`'s rows (section open, row expanded).
    pub(crate) fn environments_open(&mut self, id: u64) {
        self.open_sections.insert("Environments");
        self.environments_closed.remove(&id);
    }
}

impl Operandi {
    /// The Shader Tree panel (UIC-152) on the shared tree list: two tool
    /// rows, then the Render trunk with the layers, then the fixed
    /// top-level sections (§2.1).
    pub(crate) fn shading_section(&mut self, ui: &mut Ui, area: Rect) {
        crate::input_devices::key_dispatch::note_shader_tree_rect(ui.ctx(), area);
        self.shading_prune();
        self.shading_header(ui);
        let spec = shading_spec();
        let rows = self.shading_tree_rows();
        let order: Vec<NodeId> = rows
            .iter()
            .filter_map(|r| match r.key {
                ShaderKey::Layer(id) => Some(id),
                _ => None,
            })
            .collect();
        let focused = self.scene_list_focused(ui, crate::panel_registry::PanelKind::ShaderTree);
        self.shading.tree.enter_renames(ui, &rows, focused);
        let mut state = std::mem::take(&mut self.shading.tree);
        let mut editors = std::mem::take(&mut self.text_editors);
        let file_pointer = self.shader_file_drag_pointer(ui, area);
        let mut file_drop = file_pointer.map(|_| FileDrop::NoInsertion);
        let events = tree_list::show(
            ui,
            &spec,
            &mut state,
            &rows,
            &mut ShadingHooks {
                app: self,
                file_pointer,
                file_drop: &mut file_drop,
            },
            &mut editors,
        );
        self.text_editors = editors;
        self.shading.row_rects.clear();
        for (key, _) in &state.rects {
            if let ShaderKey::Layer(id) = *key {
                let cell = |c: usize| {
                    state
                        .cells
                        .get(&(*key, c))
                        .copied()
                        .unwrap_or(Rect::NOTHING)
                };
                self.shading
                    .row_rects
                    .insert(id, [cell(0), cell(1), cell(2), cell(3), cell(4)]);
            }
        }
        // Item 7: the group row a dragged material would fill, outlined
        // in the drop indicator colour (UIC-23).
        if self.preset_browser.drag.is_some()
            && let Some(group) = self.preset_browser.tree_drop
            && let Some((_, rect)) = state
                .rects
                .iter()
                .find(|(k, _)| *k == ShaderKey::Layer(group))
        {
            ui.painter().rect_stroke(
                rect.shrink(1.),
                2.,
                egui::Stroke::new(2_f32, theme::workspace::drop_indicator()),
                egui::StrokeKind::Inside,
            );
        }
        self.shading.tree = state;
        for event in events {
            self.shading_event(ui, event, &order);
        }
        if let Some(target) = file_drop {
            if ui.ctx().viewport_id() == ViewportId::ROOT {
                self.shading.file_drop = Some(target);
            } else {
                self.route_os_file_drop(ui.ctx(), Some(target));
            }
        }
    }
}

#[path = "shading_panel/events.rs"]
mod events;

mod file_drop;
pub(crate) use file_drop::FileDrop;

mod image_colorspace_row;

#[path = "shading_panel/menus.rs"]
mod menus;
#[cfg(test)]
pub(crate) use menus::effect_cell_text;

mod channel_rows;
mod gang;
mod kit_shading;
mod locator_rows;
mod multi_layer;

#[path = "shading_panel/layer_rows.rs"]
mod layer_rows;

#[path = "shading_panel/output_rows.rs"]
mod output_rows;

#[path = "shading_panel/properties.rs"]
mod properties;

#[path = "shading_panel/widgets.rs"]
mod widgets;
pub(crate) use widgets::*;

#[path = "shading_panel/commands.rs"]
mod commands;
pub(crate) use commands::*;

#[cfg(test)]
#[path = "shading_panel/channel_light_tests.rs"]
mod channel_light_tests;
