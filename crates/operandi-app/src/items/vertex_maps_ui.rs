//! The Vertex Maps panel (#147): every vertex map of the selected meshes as
//! one list (SPEC-VMAP-LIST VML-01), one group per kind (Weight, UV, Morph, Color, Normal, Other),
//! built on the shared tree list (UI bible §10, UIC-130).
//!
//! - A click selects a map. A weight map becomes the selected weight map
//!   (`SelectWeightMap`, what Vertex Map falloffs and weight tools read); a
//!   UV map becomes the current UV map, as in the UV Maps panel.
//! - A double-click on a UV map opens the UV Editor on it (UIC-207).
//! - Rename (click-pause-click or the menu, UIC-39) and Delete run the
//!   Statistics panel's commands (`operandi.statistics.rename` / `.delete`
//!   with a `vertices.map:` row), so the History, macros and scripts see
//!   the same lines.
//! - Maps list in their kept order (VMO-01: the file's order, or where a
//!   person moved them). Dragging a map up or down within its group, or
//!   the menu's Move Up / Move Down, runs `operandi.statistics.move`
//!   (VMO-04, UIC-143); the order is undoable and saved with the scene.
//! - Morph maps (SPEC-MORPHS v1.1): a click picks the morph (MRF-13), so
//!   the views draw it and point edits write it; Ctrl-click adds or takes
//!   one out of the pick, and edits go to the first picked. The tool row's
//!   New Map… adds weight and morph maps (MRF-10); a morph's menu has
//!   Apply Morph… and Set Value… (vertex_map_forms.rs); every map's menu
//!   has Clear, which removes its values (MRF-31).
//! - A weight map's menu has Edit Values: Clamp, Quantize, Jitter, Cull,
//!   Normalize, Smooth and Math (weight_map_forms.rs, WX-xx).
//! - Colour maps (SPEC-COLOUR-MAPS, CLR-10): a click picks the one that
//!   colour edits write and the views' Vertex Map style shows; its menu
//!   has Set Value… (CLR-30) and Edit Values (color_map_forms.rs).
//! - Each group ends in a "(new map)" row (VML-03): New Map… with that kind
//!   chosen. Groups you can add to show even while empty.
//! - Picks are per kind (VML-10): a plain click replaces the pick in its
//!   own group only. With several picked, edits go to the first (VML-14).
//! - Rename, Delete, Clear and new maps reach every selected mesh
//!   (VML-20..24).
use crate::controls::unavailable::Gate;
use crate::items::vertex_map_forms::NewMapType;
use crate::tree_list::{self, Cell, ClickHow, Column, RowIcon, Selected, TreeEvent, TreeHooks};
use crate::tree_list::{DropAt, TreeRow, TreeSpec};
use crate::*;
use operandi_core::statistics::{MapKind, Row};
use operandi_core::uv_maps::{UvMapEdit, current_map};
use operandi_core::vertex_map_names::combined;
use std::collections::BTreeSet;

/// The panel's view state (not part of the document, not undone).
#[derive(Default)]
pub(crate) struct VertexMapsPanel {
    pub tree: tree_list::TreeState<usize>,
    /// Kinds whose group is closed.
    pub closed: BTreeSet<MapKind>,
    /// Maps picked in the list, beyond the selected weight and UV maps
    /// (morphs and colour maps are picked in the editor,
    /// `Editor::picked_morphs` and `Editor::picked_color_maps`).
    pub picked: Vec<(MapKind, String)>,
    /// The selected weight and UV maps `picked` was made with: once another
    /// is selected elsewhere, that kind's `picked` is out of date.
    pub picked_with: [Option<String>; 2],
    /// New Map…'s popup, for the "(new map)" rows to open.
    pub new_form: Option<egui::Id>,
    /// The New Map…, Apply Morph… and Set Value… fields.
    pub drafts: crate::items::vertex_map_forms::VertexMapDrafts,
}

impl VertexMapsPanel {
    /// Drops the extra weight or UV picks once another map of that kind was
    /// selected outside the list (a new map, a script, the UV view).
    fn forget_old_picks(&mut self, weight: &Option<String>, uv: &Option<String>) {
        let now = [weight.clone(), uv.clone()];
        for (n, kind) in [MapKind::Weight, MapKind::Uv].into_iter().enumerate() {
            if self.picked_with[n] != now[n] {
                self.picked.retain(|(k, _)| *k != kind);
            }
        }
        self.picked_with = now;
    }
}

/// One line of the list: a kind's group, or a map in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Entry {
    Group(MapKind),
    Map(MapKind, String),
    /// The group's "(new map)" row (VML-03).
    New(MapKind),
}

/// A kind's group name.
pub(crate) fn group_name(kind: MapKind) -> String {
    format!("{} Maps", kind.label())
}

/// The list's lines for `meshes`, active first: each map name once
/// (VML-01), in kind order (MapKind::ALL) and kept order within a kind
/// (VMO-01), then the kind's "(new map)" row. A closed group shows
/// neither. Kinds New Map… can't make are left out while they have none.
pub(crate) fn entries(meshes: &[&operandi_core::Mesh], closed: &BTreeSet<MapKind>) -> Vec<Entry> {
    if meshes.is_empty() {
        return Vec::new();
    }
    let maps = combined(meshes);
    let mut out = Vec::new();
    for kind in MapKind::ALL {
        let can_add = NewMapType::of(kind).is_some();
        let mut names = maps.iter().filter(|(k, _)| *k == kind).peekable();
        if names.peek().is_none() && !can_add {
            continue;
        }
        out.push(Entry::Group(kind));
        if !closed.contains(&kind) {
            out.extend(names.map(|(_, n)| Entry::Map(kind, n.clone())));
            if can_add {
                out.push(Entry::New(kind));
            }
        }
    }
    out
}

fn spec() -> TreeSpec {
    TreeSpec {
        id: "vertex-maps-tree",
        columns: vec![Column::name()],
        own_search: false,
        last_fills: false,
    }
}

/// Why a map of another selected mesh can't be reordered.
const NOT_ACTIVE: &str =
    "The active mesh doesn't have this map; select only the mesh that does to reorder it";

/// The list's right-click menu: Rename and Delete on a map.
struct Hooks<'a> {
    app: &'a mut Operandi,
    entries: Vec<Entry>,
    /// The picked UV maps (RVM-02).
    picked_uvs: Vec<String>,
}

impl TreeHooks<usize> for Hooks<'_> {
    fn has_row_menu(&self, key: usize) -> bool {
        self.app.editor.session.live.is_none()
            && matches!(self.entries.get(key), Some(Entry::Map(..)))
    }
    fn row_menu(&mut self, ui: &mut Ui, key: usize, rename: &mut dyn FnMut()) {
        self.app.menu_owned_input = true;
        let Some(Entry::Map(kind, name)) = self.entries.get(key).cloned() else {
            return;
        };
        if ui.button("Rename…").clicked() {
            rename();
            ui.close();
        }
        if kind == MapKind::Morph {
            let picked = self.app.editor.picked_morphs.contains(&name);
            let (label, tip) = if picked {
                (
                    "Unpick",
                    "Stop drawing and editing this morph; edits go to the base mesh",
                )
            } else {
                ("Pick", "Draw this morph and send point edits to it")
            };
            if ui.button(label).on_hover_text(tip).clicked() {
                let mut names = self.app.editor.picked_morphs.clone();
                if picked {
                    names.retain(|n| *n != name);
                } else {
                    names = vec![name.clone()];
                }
                self.app.run(Command::PickMorphs(names));
                ui.close();
            }
            self.app.apply_morph_menu(ui, &name);
            self.app.mirror_map_menu(ui, kind, &name);
            if self.app.editor.picked_morphs.first() == Some(&name) {
                self.app.morph_set_value_menu(ui);
            }
        }
        if kind == MapKind::Uv
            && ui
                .button("Create Tangent Basis")
                .on_hover_text(
                    "operandi.tangentBasis.create · store each corner's tangents for this UV map, or for every picked one, in a map of the same name (MikkTSpace)",
                )
                .clicked()
        {
            let uvs = tangent_basis_uvs(&self.picked_uvs, &name);
            self.app.run(Command::CreateTangentBasis { uvs });
            ui.close();
        }
        if kind == MapKind::Weight {
            self.app.weight_map_values_menu(ui, &name);
            self.app.mirror_map_menu(ui, kind, &name);
        }
        if kind == MapKind::Color
            && self.app.editor.edit_color_map() == Some(name.as_str())
            && let Some(color) = (self.app.listed_meshes().iter())
                .find_map(|m| operandi_core::color_maps::kind_of(m, &name))
        {
            self.app.color_set_value_menu(ui, color);
            self.app.color_map_values_menu(ui, color);
        }
        // VMO-04: one place up or down among the kind's maps; greyed with
        // the reason at either end (UIC-07 via unavailable::Gate).
        let (place, count) = place_in_kind(&self.entries, key);
        let own = self.app.on_active_mesh(kind, &name);
        let up = place.checked_sub(1);
        let down = Some(place + 1).filter(|&p| p < count);
        for (label, tip, to, why) in [
            (
                "Move Up",
                "Move this map one place up in its list",
                up,
                "Already first",
            ),
            (
                "Move Down",
                "Move this map one place down in its list",
                down,
                "Already last",
            ),
        ] {
            let gate = crate::controls::unavailable::unless(own, NOT_ACTIVE)
                .or(crate::controls::unavailable::unless(to.is_some(), why));
            if ui
                .gated(gate, egui::Button::new(label))
                .on_hover_text(tip)
                .clicked()
            {
                if let Some(to) = to {
                    self.app.move_vertex_map(kind, &name, to);
                }
                ui.close();
            }
        }
        // MRF-31: Clear removes every value; the map stays, empty.
        if !matches!(kind, MapKind::Normal | MapKind::Other)
            && ui
                .button("Clear")
                .on_hover_text(
                    "Remove every value from this map on the selected meshes; the map stays, empty",
                )
                .clicked()
        {
            let row = Row::VertexMap(kind, name.clone());
            self.app
                .execute(&format!("operandi.statistics.clear row:{{{row}}}"));
            ui.close();
        }
        if ui
            .button("Delete")
            .on_hover_text("Remove this map from the selected meshes; their points stay")
            .clicked()
        {
            let row = Row::VertexMap(kind, name);
            self.app
                .execute(&format!("operandi.statistics.delete row:{{{row}}}"));
            ui.close();
        }
    }
}

/// The UV maps Create Tangent Basis runs on from the row of `name`: the
/// picked ones when it is one of them, else itself.
pub(crate) fn tangent_basis_uvs(picked: &[String], name: &str) -> Vec<String> {
    if picked.iter().any(|p| p == name) {
        picked.to_vec()
    } else {
        vec![name.to_owned()]
    }
}

impl Operandi {
    /// The Vertex Maps panel's body.
    pub(crate) fn vertex_maps_panel(&mut self, ui: &mut Ui, _area: Rect) {
        let idle = self.editor.session.live.is_none();
        let mut panel = std::mem::take(&mut self.vertex_maps);
        let meshes = self.listed_meshes();
        let list = entries(&meshes, &panel.closed);
        // Picks of maps that are gone (deleted, renamed, another mesh)
        // drop out; a closed group's picks stay.
        let all = entries(&meshes, &BTreeSet::new());
        let mesh_ok = !meshes.is_empty() && idle;
        panel
            .picked
            .retain(|p| all.contains(&Entry::Map(p.0, p.1.clone())));
        let current_uv = self.current_uv_name();
        let weight = self.editor.selected_weight_map.clone();
        panel.forget_old_picks(&weight, &current_uv);
        let morphs = self.editor.picked_morphs.clone();
        let color = self.editor.picked_color_maps.clone();
        if list.is_empty() {
            ui.weak("Select a mesh to see its vertex maps");
        }
        // MRF-10: the forms read and write the drafts through `self`.
        self.vertex_maps.drafts = std::mem::take(&mut panel.drafts);
        tree_list::tool_row(ui, &mut panel.tree, true, |ui, side| {
            if matches!(side, tree_list::Side::Left) && mesh_ok {
                panel.new_form = Some(self.new_vertex_map_button(ui));
            }
        });
        let rows: Vec<TreeRow<usize>> = list
            .iter()
            .enumerate()
            .map(|(k, entry)| match entry {
                Entry::Group(kind) => {
                    let mut row = TreeRow::new(k, 0, group_name(*kind), 1);
                    row.icon = RowIcon::Icon(crate::icons::Icon::TreeFolder);
                    row.disclosure = Some(!panel.closed.contains(kind));
                    row.draggable = false;
                    row.cells = vec![Cell::Empty];
                    row
                }
                Entry::Map(kind, name) => {
                    let mut row = TreeRow::new(k, 1, name.clone(), 1);
                    if *kind == MapKind::Uv {
                        row.icon = RowIcon::Icon(crate::icons::Icon::TreeUvMap);
                    }
                    let current = match kind {
                        MapKind::Weight => weight.as_deref() == Some(name.as_str()),
                        MapKind::Uv => current_uv.as_deref() == Some(name.as_str()),
                        // MRF-13: the first picked morph takes the edits.
                        MapKind::Morph => morphs.first() == Some(name),
                        MapKind::Color => color.first() == Some(name),
                        _ => false,
                    };
                    row.selected = if current {
                        Selected::Primary
                    } else if (*kind == MapKind::Morph && morphs.contains(name))
                        || (*kind == MapKind::Color && color.contains(name))
                        || panel.picked.contains(&(*kind, name.clone()))
                    {
                        Selected::Yes
                    } else {
                        Selected::No
                    };
                    row.renamable = idle;
                    // VMO-04 / UIC-143: drag within the group to reorder.
                    row.draggable = idle && self.on_active_mesh(*kind, name);
                    row.tip = Some(format!("{} map {name}", kind.label()));
                    row.cells = vec![Cell::Empty];
                    row
                }
                Entry::New(kind) => {
                    let mut row = TreeRow::new(k, 1, "(new map)".to_owned(), 1);
                    row.draggable = false;
                    row.renamable = false;
                    row.fixed = true;
                    let what = kind.label().to_lowercase();
                    row.tip = Some(format!("Add a {what} map to the selected meshes"));
                    row.cells = vec![Cell::Empty];
                    row
                }
            })
            .collect();
        let mut editors = std::mem::take(&mut self.text_editors);
        let mut hooks = Hooks {
            app: self,
            entries: list.clone(),
            picked_uvs: (panel.picked.iter())
                .filter(|(kind, _)| *kind == MapKind::Uv)
                .map(|(_, name)| name.clone())
                .collect(),
        };
        let events = tree_list::show(
            ui,
            &spec(),
            &mut panel.tree,
            &rows,
            &mut hooks,
            &mut editors,
        );
        self.text_editors = editors;
        panel.drafts = std::mem::take(&mut self.vertex_maps.drafts);
        for event in events {
            // VML-03: a "(new map)" row opens New Map… with its kind.
            if let TreeEvent::Click { key, .. } = &event
                && let Some(Entry::New(kind)) = list.get(*key)
            {
                if mesh_ok && let Some(id) = panel.new_form {
                    panel.drafts.start(*kind);
                    egui::Popup::open_id(ui.ctx(), id);
                }
                continue;
            }
            self.vertex_maps_event(&mut panel, &list, event);
        }
        self.vertex_maps = panel;
    }

    pub(crate) fn vertex_maps_event(
        &mut self,
        panel: &mut VertexMapsPanel,
        list: &[Entry],
        event: TreeEvent<usize>,
    ) {
        match event {
            TreeEvent::Disclosure { key, .. } => {
                if let Some(Entry::Group(kind)) = list.get(key)
                    && !panel.closed.remove(kind)
                {
                    panel.closed.insert(*kind);
                }
            }
            TreeEvent::Click { key, how } => {
                let Some(Entry::Map(kind, name)) = list.get(key).cloned() else {
                    return;
                };
                if kind == MapKind::Morph {
                    self.pick_morph_click(&name, how);
                    return;
                }
                if kind == MapKind::Color {
                    let mut names = self.editor.picked_color_maps.clone();
                    pick_click(&mut names, &name, how);
                    self.run(Command::PickColorMaps(names));
                    return;
                }
                self.pick_listed_map(panel, kind, &name, how);
            }
            // UIC-207: a double-click on a UV map opens the UV Editor on it.
            TreeEvent::DoubleClick(key) => {
                if let Some(Entry::Map(MapKind::Uv, name)) = list.get(key) {
                    self.select_vertex_map(MapKind::Uv, name);
                    self.open_uv_editor();
                }
            }
            TreeEvent::Rename { key, name } => {
                let Some(Entry::Map(kind, from)) = list.get(key).cloned() else {
                    return;
                };
                let name = name.trim();
                if name.is_empty() || name == from {
                    return;
                }
                let row = Row::VertexMap(kind, from);
                self.execute(&format!(
                    "operandi.statistics.rename row:{{{row}}} name:{{{name}}}"
                ));
            }
            TreeEvent::Drop { keys, at, .. } => {
                if let [key] = keys[..]
                    && let Some((kind, name, to)) = drop_place(list, key, &at)
                {
                    self.move_vertex_map(kind, &name, to);
                }
            }
            _ => {}
        }
    }

    /// A click on a map whose kind has no list of picks in the editor: a
    /// weight or UV map (the first picked is the selected one, VML-14), or
    /// a kind that is only picked here. Other kinds' picks stay (VML-10).
    fn pick_listed_map(
        &mut self,
        panel: &mut VertexMapsPanel,
        kind: MapKind,
        name: &str,
        how: ClickHow,
    ) {
        let selected = |app: &Self| match kind {
            MapKind::Weight => app.editor.selected_weight_map.clone(),
            MapKind::Uv => app.current_uv_name(),
            _ => None,
        };
        let before = selected(self);
        let mut names: Vec<String> = before.iter().cloned().collect();
        for (k, n) in &panel.picked {
            if *k == kind && !names.contains(n) {
                names.push(n.clone());
            }
        }
        pick_click(&mut names, name, how);
        match names.first() {
            Some(first) if before.as_ref() != Some(first) => self.select_vertex_map(kind, first),
            // Ctrl-click on the only picked weight map lets go of it. A
            // mesh always has a current UV map.
            None if kind == MapKind::Weight => self.run(Command::SelectWeightMap(None)),
            _ => {}
        }
        panel.picked.retain(|(k, _)| *k != kind);
        panel.picked.extend(names.into_iter().map(|n| (kind, n)));
        panel.picked_with = [
            self.editor.selected_weight_map.clone(),
            self.current_uv_name(),
        ];
    }

    /// The meshes the list shows and its commands change: the selected
    /// ones, active first (VML-01), or a hidden active mesh by itself.
    pub(crate) fn listed_meshes(&self) -> Vec<&operandi_core::Mesh> {
        let scene = &self.editor.scene;
        let ids = scene.active_meshes().into_iter();
        let mut meshes: Vec<_> = ids
            .filter_map(|id| scene.item(id))
            .map(|i| &*i.mesh)
            .collect();
        if meshes.is_empty() {
            let active = scene.active().filter(|i| i.is_mesh());
            meshes.extend(active.map(|i| &*i.mesh));
        }
        meshes
    }

    /// The active mesh's current UV map.
    fn current_uv_name(&self) -> Option<String> {
        let item = self.editor.scene.active().filter(|i| i.is_mesh())?;
        current_map(&item.mesh)
    }

    /// Whether the active mesh has the map: Move Up, Move Down and dragging
    /// count places in its order.
    fn on_active_mesh(&self, kind: MapKind, name: &str) -> bool {
        let active = self.editor.scene.active().filter(|i| i.is_mesh());
        active.is_some_and(|i| {
            let maps = operandi_core::statistics::map_names(&i.mesh);
            maps.iter().any(|(k, n)| *k == kind && n == name)
        })
    }

    /// A click on a morph (MRF-13): a plain click picks only it,
    /// Ctrl-click adds it to the pick or takes it out, Shift-click adds it.
    pub(crate) fn pick_morph_click(&mut self, name: &str, how: ClickHow) {
        let mut names = self.editor.picked_morphs.clone();
        pick_click(&mut names, name, how);
        self.run(Command::PickMorphs(names));
    }

    /// Runs `operandi.statistics.move` for one map (VMO-04).
    pub(crate) fn move_vertex_map(&mut self, kind: MapKind, name: &str, to: usize) {
        let row = Row::VertexMap(kind, name.to_owned());
        self.execute(&format!(
            "operandi.statistics.move row:{{{row}}} index:{to}"
        ));
    }

    /// Picks one map as a plain click on its row does, its group open.
    pub(crate) fn pick_vertex_map(&mut self, kind: MapKind, name: &str) {
        let mut panel = std::mem::take(&mut self.vertex_maps);
        panel.closed.remove(&kind);
        let list = entries(&self.listed_meshes(), &panel.closed);
        let map = Entry::Map(kind, name.to_owned());
        if let Some(key) = list.iter().position(|e| *e == map) {
            let how = ClickHow::Only;
            self.vertex_maps_event(&mut panel, &list, TreeEvent::Click { key, how });
            panel.tree.scroll_to = Some(key);
        }
        self.vertex_maps = panel;
    }

    /// Makes a weight map the selected one, or a UV map the current one;
    /// other kinds have no editor-wide choice and are only picked.
    pub(crate) fn select_vertex_map(&mut self, kind: MapKind, name: &str) {
        match kind {
            MapKind::Weight => self.run(Command::SelectWeightMap(Some(name.to_owned()))),
            MapKind::Uv => self.run(Command::UvMap(UvMapEdit::Select(name.to_owned()))),
            _ => {}
        }
    }
}

/// A click on map `name` in the pick `names`, first-picked first: a plain
/// click picks only it, Ctrl-click adds it or takes it out, Shift-click
/// adds it (MRF-13, CLR-29b).
fn pick_click(names: &mut Vec<String>, name: &str, how: ClickHow) {
    let picked = names.iter().any(|n| n == name);
    match how {
        ClickHow::Only => *names = vec![name.to_owned()],
        ClickHow::Toggle if picked => names.retain(|n| n != name),
        ClickHow::Toggle | ClickHow::Range if !picked => names.push(name.to_owned()),
        _ => {}
    }
}

/// The map at `key`'s place among its kind's maps, and how many there are.
fn place_in_kind(list: &[Entry], key: usize) -> (usize, usize) {
    let Some(Entry::Map(kind, _)) = list.get(key) else {
        return (0, 0);
    };
    let same = |e: &Entry| matches!(e, Entry::Map(k, _) if k == kind);
    let place = list[..key].iter().filter(|e| same(e)).count();
    (place, list.iter().filter(|e| same(e)).count())
}

/// Where a map dragged from `key` lands: its kind, name and new place
/// among its kind's maps (`operandi.statistics.move`'s index). `None` for
/// a drop outside its own group or one that leaves it where it was.
pub(crate) fn drop_place(
    list: &[Entry],
    key: usize,
    at: &DropAt<usize>,
) -> Option<(MapKind, String, usize)> {
    let Some(Entry::Map(kind, name)) = list.get(key) else {
        return None;
    };
    let (target, after) = match at {
        DropAt::Before(k) => (*k, false),
        DropAt::After(k) | DropAt::On(k) => (*k, true),
        DropAt::End => return None,
    };
    if !matches!(list.get(target), Some(Entry::Map(k, _)) if k == kind) {
        return None;
    }
    let (from, _) = place_in_kind(list, key);
    let (onto, _) = place_in_kind(list, target);
    // The move takes the map out first, so places after it shift up.
    let to = match (after, from < onto) {
        (false, true) => onto - 1,
        (false, false) => onto,
        (true, true) => onto,
        (true, false) => onto + 1,
    };
    (to != from).then(|| (*kind, name.clone(), to))
}
