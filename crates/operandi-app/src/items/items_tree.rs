//! The Items list on the shared tree-list component (UIC-150; IL-00..08,
//! MULTI-SCENE). Every open scene is a root row (the current one bold, with
//! "*" while it has unsaved changes); the current scene's items sit under
//! it, filtered and sorted by the core's `item_list::list_rows`, and the
//! other scenes' items under theirs. This file only builds rows and turns
//! the list's events into the same commands as before.
use crate::app_menu::{Action, Entry, action_line, line_action};
use crate::render::item_icons::{has_stack, row_icon};
use crate::tree_list::{
    self, Badge, Cell, ClickHow, Column, DropAt, Heading, NameStyle, RowIcon, Selected, TreeEvent,
    TreeHooks, TreeRow, TreeSpec,
};
use crate::unavailable::Gate;
use crate::*;
use operandi_core::item_list::ListRow;

/// A row of the Items list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ItemKey {
    /// A scene's root row, by scene tab id.
    Scene(u64),
    /// An item, by scene tab id and item id.
    Item(u64, u64),
    /// The "(new scene)" row at the end.
    NewScene,
    /// A rig piece under its item (RG-01, IK-02), by scene and piece id.
    Rig(u64, u64),
    /// A skin under its mesh (SK-36), by scene, mesh and op id.
    Skin(u64, u64, u64),
    /// One joint influence under a skin, by scene, mesh and joint.
    Influence(u64, u64, u64),
    /// A mesh's Stack Helpers row (MSS-51), by scene and mesh.
    Helpers(u64, u64),
    /// One selection item under Stack Helpers, by scene, mesh and
    /// selection item id.
    Helper(u64, u64, u64),
    /// A falloff item only this mesh's stack uses, under its Stack
    /// Helpers row (MSS-51), by scene, mesh and falloff item id.
    HelperFalloff(u64, u64, u64),
}

/// Column indexes.
pub(crate) const EYE: usize = 0;
pub(crate) const EDIT: usize = 1;
pub(crate) const NAME: usize = 2;

/// UIC-150: visibility and edit-mode state columns, then Name; no value
/// columns. The world/local space column is left out until reference
/// spaces exist (UIC-117; TREE-Q01). In Items mode the edit column is the
/// transform target (#146): a cross on every item, lit on the one the
/// tools move and turn about.
pub(crate) fn spec(mode: Mode) -> TreeSpec {
    let target = if mode.is_item_selection() {
        Column::state(
            Heading::Cross,
            "Transform target: the item the tools move and turn about. \
             Click to make an item the target; the other selected items stay selected",
        )
    } else {
        Column::state(
            Heading::Icon(crate::icons::Icon::MeshEditMono),
            "Edit mode: the active mesh, the one component tools work on. \
             Click to make an item the active mesh",
        )
    };
    TreeSpec {
        id: "items-tree",
        columns: vec![
            Column::state(
                Heading::Eye,
                "Visibility · click to show or hide, drag down to set several, \
                 Alt+click to show only this one",
            ),
            target,
            Column::name(),
        ],
        own_search: true,
        last_fills: false,
    }
}

/// A parked scene's item, depth, child presence and fold state.
type ParkedRow<'a> = (&'a operandi_core::Item, usize, bool, bool);

impl Operandi {
    /// The Items panel: tool row, then the tree (UIC-131).
    pub(crate) fn items_body(&mut self, ui: &mut Ui, area: Rect) {
        // The core's IL-07 filter holds the search; the list's search row
        // edits it.
        // A popover copy beside the docked list (panel_popover.rs) keeps
        // its own scroll, drag and rename state; the rows are the same.
        let copy = tree_list::drawing_copy(ui.ctx());
        if copy {
            std::mem::swap(&mut self.items_tree, &mut self.items_tree_copy);
        }
        {
            let f = &self.item_list.filter;
            let s = &mut self.items_tree.search;
            s.open = f.text.is_some();
            s.text = f.text.clone().unwrap_or_default();
            s.flat = f.text_flat;
            s.wildcard = f.text_pattern;
            s.match_case = f.text_case;
        }
        self.item_list_header(ui);
        if self.items_tree.search.open != self.item_list.filter.text.is_some() {
            // The funnel was clicked: off clears the search (IL-07).
            self.item_list.filter.text = self.items_tree.search.open.then(String::new);
            self.items_tree.search.text.clear();
        }
        let spec = spec(self.editor.scene.selection.mode);
        // O10: rebuilt only when something the rows show changed.
        let (rows, fresh) = self.cached_item_rows();
        // #447: a cancelled or finished rename forgets its targets.
        if self.rename_item.is_none() && self.items_tree.rename.is_none() {
            self.item_list.rename_many.clear();
        }
        if let Some(id) = self.rename_item.take() {
            let here = self.scenes.active_tab().id;
            let name = self.name.clone();
            self.items_tree.start_rename(ItemKey::Item(here, id), &name);
        }
        let focused = self.scene_list_focused(ui, crate::panel_registry::PanelKind::Items);
        // UIC-39 (#1581): the pointer also routes Enter to the Items list.
        // Text fields, menus and dialogs keep their own Enter handling.
        let hover_shortcut = ui.rect_contains_pointer(area)
            && !self.editor_owned_input
            && !self.layout_owned_input
            && self.layouts.switcher.is_none()
            && !self.text_editor_focused(ui.ctx())
            && self.editor_input_allowed(ui.ctx());
        self.items_tree
            .enter_renames(ui, &rows, focused || hover_shortcut);
        let mut state = std::mem::take(&mut self.items_tree);
        let mut editors = std::mem::take(&mut self.text_editors);
        let mut hooks = ItemsHooks {
            app: self,
            action: None,
        };
        let events = tree_list::show(ui, &spec, &mut state, &rows, &mut hooks, &mut editors);
        // #188: dragged items can be let go over a pass group in Groups.
        if let Some(keys) = state.dragged() {
            let ids: Vec<u64> = keys
                .iter()
                .filter_map(|k| match k {
                    ItemKey::Item(_, id) => Some(*id),
                    _ => None,
                })
                .collect();
            if !ids.is_empty() {
                egui::DragAndDrop::set_payload(ui.ctx(), crate::pass_group_tree_ui::ItemsDrag(ids));
            }
        }
        let menu_action = hooks.action.take();
        self.text_editors = editors;
        // Write the search row back into the filter.
        if state.search.open {
            let f = &mut self.item_list.filter;
            f.text = Some(state.search.text.clone());
            f.text_flat = state.search.flat;
            f.text_pattern = state.search.wildcard;
            f.text_case = state.search.match_case;
        }
        // Where the list's own keys work (key_dispatch.rs).
        crate::input_devices::key_dispatch::note_items_list_rect(ui.ctx(), ui.clip_rect());
        // Rects for tests and the drag code elsewhere: the copy the
        // pointer is over (the docked one unless it is over the popover).
        let here = self.scenes.active_tab().id;
        let pointer_here = ui
            .ctx()
            .pointer_hover_pos()
            .is_some_and(|p| ui.clip_rect().contains(p));
        if !copy || pointer_here {
            self.scene_rows.clear();
            self.scene_root_rect = None;
            self.scenes.drop_rects.clear();
        }
        for (key, _) in state.rects.iter().filter(|_| !copy || pointer_here) {
            let cell = state.cells.get(&(*key, NAME)).copied();
            match (*key, cell) {
                (ItemKey::Item(s, id), Some(cell)) if s == here => {
                    self.scene_rows.insert(id, cell);
                }
                (ItemKey::Scene(s), Some(cell)) if s == here => self.scene_root_rect = Some(cell),
                // Other scenes' rows: where a drop moves items across.
                (ItemKey::Scene(s), Some(cell)) => self.scenes.drop_rects.push((cell, s, None)),
                (ItemKey::Item(s, id), Some(cell)) => {
                    self.scenes.drop_rects.push((cell, s, Some(id)));
                }
                _ => {}
            }
        }
        self.items_tree = state;
        if copy {
            std::mem::swap(&mut self.items_tree, &mut self.items_tree_copy);
        }
        if fresh {
            self.items_drawn_rows = rows.to_vec();
        }
        let order: Vec<u64> = rows
            .iter()
            .filter_map(|r| match r.key {
                ItemKey::Item(s, id) if s == here => Some(id),
                _ => None,
            })
            .collect();
        let mut action = menu_action;
        for event in events {
            action = action.or(self.item_event(ui, event, &order));
        }
        if let Some(action) = self.scenes.pending.take().or(action) {
            self.scene_row_action(action);
        }
    }

    /// Every row of the list, top to bottom.
    pub(crate) fn item_rows(&self) -> Vec<TreeRow<ItemKey>> {
        let columns = 3;
        let mut rows = Vec::new();
        let here = self.scenes.active;
        for i in 0..self.scenes.tabs.len() {
            let id = self.scenes.tabs[i].id;
            let current = i == here;
            let (has_items, collapsed, dirty) = if current {
                (
                    !self.editor.scene.items.is_empty(),
                    self.scene_collapsed,
                    self.dirty(),
                )
            } else {
                match self.scenes.tabs[i].parked.as_ref() {
                    Some(s) => (
                        !s.editor.scene.items.is_empty(),
                        s.scene_collapsed,
                        s.dirty(),
                    ),
                    None => (false, true, false),
                }
            };
            let mut root = TreeRow::new(ItemKey::Scene(id), 0, self.scene_row_name(i), columns);
            root.icon = RowIcon::Icon(icons::Icon::Scene);
            root.disclosure = has_items.then_some(!collapsed);
            // UIC-141: the current scene's row is bold, "*" when unsaved.
            root.style.bold = current;
            root.style.unsaved = dirty;
            root.accepts_children = true;
            root.fixed = true;
            // The current scene renames in place (the tester, 2026-11-30).
            root.renamable = current && self.editor.session.live.is_none();
            root.tip = Some(if current {
                "The current scene. Drop an item here to unparent it.".into()
            } else {
                "Click to make this scene current".into()
            });
            rows.push(root);
            if collapsed {
                continue;
            }
            if current {
                self.current_item_rows(id, &mut rows);
            } else {
                self.parked_item_rows(i, &mut rows);
            }
        }
        let mut new = TreeRow::new(ItemKey::NewScene, 0, "(new scene)", columns);
        new.style.empty = true;
        new.fixed = true;
        new.tip = Some("Click to create a new scene".into());
        rows.push(new);
        rows
    }

    fn current_item_rows(&self, scene: u64, rows: &mut Vec<TreeRow<ItemKey>>) {
        let list = operandi_core::item_list::list_rows(
            &self.editor.scene,
            &self.item_list.filter,
            &self.collapsed_items,
        );
        let items: std::collections::HashMap<u64, &operandi_core::Item> =
            self.editor.scene.items.iter().map(|i| (i.id, i)).collect();
        let s = &self.editor.scene.selection;
        // A set: searching `also` per row cost the square of the item count
        // with thousands selected (panel_speed_tests.rs).
        let also: operandi_core::fxhash::FxHashSet<u64> = s.also.iter().copied().collect();
        // Visit shared ancestors only once, even for a large selection.
        let mut ancestors = operandi_core::fxhash::FxHashSet::default();
        if !self.collapsed_items.is_empty() {
            for id in s.item.iter().chain(&s.also) {
                let mut parent = items.get(id).and_then(|item| item.parent);
                while let Some(id) = parent {
                    if !ancestors.insert(id) {
                        break;
                    }
                    parent = items.get(&id).and_then(|item| item.parent);
                }
            }
        }
        let render_camera = self.editor.scene.render_camera();
        let highlighted_camera = self.editor.scene.highlighted_render_camera();
        for ListRow {
            id,
            depth,
            dots,
            greyed,
            has_children,
        } in list
        {
            let Some(item) = items.get(&id) else {
                continue;
            };
            // Flatten: one dot per nesting level (IL-06).
            let name = if dots > 0 {
                format!("{} {}", "·".repeat(dots), item.name)
            } else {
                item.name.clone()
            };
            let rig = operandi_core::rig_list::rows(&self.editor.scene, id);

            let mut row = TreeRow::new(ItemKey::Item(scene, id), depth, name, 3);
            // EFX-04, MOL-11: operators aren't listed here (the Mesh Ops
            // list shows them); the gear still marks a mesh with a stack.
            row.disclosure =
                (has_children || !rig.is_empty()).then_some(!self.collapsed_items.contains(&id));
            row.icon = row_icon(item);
            let plain_mesh = item.backdrop.is_none()
                && item.camera.is_none()
                && item.light.is_none()
                && item.texture.is_none()
                && item.locator.is_none()
                && item.environment.is_none()
                && item.falloff.is_none()
                && item.kit.is_none();
            row.style = NameStyle {
                // CL-21: the render camera's row is bold, with its marker.
                bold: render_camera == Some(id),
                render_camera: highlighted_camera == Some(id),
                italic: item.instance_of.is_some(),
                empty: plain_mesh && item.mesh.point_count() == 0,
                // Kept only to place a shown child (IL-06/08), or hidden.
                dimmed: greyed || !item.visible,
                ..NameStyle::default()
            };
            row.selected = if s.item == Some(id) {
                Selected::Primary
            } else if also.contains(&id) {
                Selected::Yes
            } else {
                Selected::No
            };
            row.delete_tip = Some("Delete this item");
            // Lit, not selected: a drag of other rows leaves the group alone.
            row.ancestor_highlight = item.is_group_locator()
                && self.collapsed_items.contains(&id)
                && ancestors.contains(&id);
            if render_camera == Some(id) {
                row.badges.push(Badge::RenderCamera);
            }
            if item.is_locked() {
                row.badges.push(Badge::Locked);
            }
            // #162: a mesh with operations shows the gear.
            if row.icon != RowIcon::Icon(icons::Icon::ListMeshStack) && has_stack(item) {
                row.badges.push(Badge::MeshStack);
            }
            // KIT-1: an item whose kit isn't installed loads, shows here
            // with its badge, and saves back unchanged.
            if item.kit.as_ref().is_some_and(|k| !k.installed()) {
                row.badges.push(Badge::MissingKit);
            }
            // GV-05: a child hidden by a hidden parent keeps its own eye,
            // drawn faded.
            let under_hidden = self.editor.scene.hidden_by_parent_eye(item);
            // UIC-138: an item the isolate hides keeps its eye, faded too.
            let isolated_out = self.isolate.is_some() && self.editor.scene.isolated_out(item);
            row.cells[EYE] = Cell::Toggle {
                on: item.visible,
                tip: match (item.visible, under_hidden, isolated_out) {
                    (_, _, true) => "Outside the isolate · Shift+click: add it · Alt+click: end",
                    (_, true, _) => "Hidden by its parent · Alt+click: isolate",
                    (true, false, _) => "Hide · Alt+click: isolate",
                    (false, false, _) => "Show · Alt+click: isolate",
                }
                .into(),
                dimmed: under_hidden || isolated_out,
            };
            // #146: in Items mode any item can be the transform target.
            if s.mode.is_item_selection() {
                row.cells[EDIT] = Cell::Toggle {
                    on: s.item == Some(id),
                    tip: "The transform target".into(),
                    dimmed: false,
                };
            // N18: only meshes can be the active (editable) mesh.
            } else if item.is_mesh() {
                row.cells[EDIT] = Cell::Toggle {
                    on: s.item == Some(id),
                    tip: "The active mesh (edit mode)".into(),
                    dimmed: false,
                };
            }
            row.tint = item.common.editor_color.map(theme::editor_color);
            // EP §Apply: the only place the "from preset" marker shows.
            if let Some(name) = &item.common.from_preset {
                row.tip = Some(format!("From preset: {name}"));
            }
            if let Some(kit) = item.kit.as_ref().filter(|k| !k.installed()) {
                row.tip = Some(kit.needs_text());
            }
            row.accepts_children = true;
            // #979: a live transform tool doesn't block a drag; the drop
            // keeps the tool and re-targets it, as a row click does.
            row.draggable =
                self.editor.session.live.is_none() || self.editor.selection_keeps_tool();
            row.renamable = self.editor.session.live.is_none();
            rows.push(row);
            if !self.collapsed_items.contains(&id) {
                self.rig_rows(scene, id, depth + 1, rig, rows);
                self.stack_helper_rows(scene, item, depth + 1, rows);
            }
        }
    }

    /// The rig rows under item `item` (RG-01, IK-02, SK-36): its pieces,
    /// then its skin and, opened, the skin's joint influences.
    fn rig_rows(
        &self,
        scene: u64,
        item: u64,
        depth: usize,
        rig: Vec<operandi_core::rig_list::RigRow>,
        rows: &mut Vec<TreeRow<ItemKey>>,
    ) {
        use operandi_core::rig_list::RigRow;
        let selected = |key: ItemKey| {
            if self.rig_row == Some(key) {
                Selected::Primary
            } else {
                Selected::No
            }
        };
        let eye = |on: bool, what: &str| Cell::Toggle {
            on,
            tip: format!("{} {what}", if on { "Disable" } else { "Enable" }),
            dimmed: false,
        };
        for r in rig {
            match r {
                RigRow::Piece {
                    id,
                    kind,
                    name,
                    enabled,
                    missing,
                } => {
                    let key = ItemKey::Rig(scene, id);
                    let mut row = TreeRow::new(key, depth, name, 3);
                    row.icon = RowIcon::Icon(rig_icon(&kind));
                    row.style.dimmed = !enabled || missing;
                    row.cells[EYE] = eye(enabled, "this rig piece");
                    row.selected = selected(key);
                    row.renamable = self.editor.session.live.is_none();
                    row.fixed = true;
                    row.tip = Some(if missing {
                        format!("{kind}: made by another Operandi; kept as it is")
                    } else {
                        "A rig piece: right-click for its menu, double-click to rename".into()
                    });
                    rows.push(row);
                }
                RigRow::Skin {
                    op,
                    enabled,
                    influences,
                } => {
                    let key = ItemKey::Skin(scene, item, op);
                    let open = self.open_skins.contains(&(item, op));
                    let mut row = TreeRow::new(key, depth, "Skin", 3);
                    row.icon = RowIcon::Icon(icons::Icon::SkinMesh);
                    row.disclosure = (!influences.is_empty()).then_some(open);
                    row.style.dimmed = !enabled;
                    row.cells[EYE] = eye(enabled, "the skin");
                    row.selected = selected(key);
                    row.fixed = true;
                    row.tip = Some(format!("{} influences", influences.len()));
                    rows.push(row);
                    if !open {
                        continue;
                    }
                    for inf in influences {
                        let key = ItemKey::Influence(scene, item, inf.joint);
                        let mut row = TreeRow::new(key, depth + 1, inf.name, 3);
                        // MU-65: a joint's icon, or the item's own.
                        row.icon = influence_icon(self.editor.scene.item(inf.joint));
                        row.style.dimmed = !inf.enabled || inf.missing;
                        row.cells[EYE] = eye(inf.enabled, "this influence");
                        row.selected = selected(key);
                        row.fixed = true;
                        row.tip = Some(format!("Weight map {}", inf.map));
                        rows.push(row);
                    }
                }
            }
        }
    }

    /// Another open scene's items, in the same order and indentation as
    /// the current scene's.
    fn parked_item_rows(&self, i: usize, rows: &mut Vec<TreeRow<ItemKey>>) {
        let tab = &self.scenes.tabs[i];
        let Some(s) = tab.parked.as_ref() else {
            return;
        };
        for (item, depth, children, folded) in parked_rows(s) {
            let mut row = TreeRow::new(ItemKey::Item(tab.id, item.id), depth, item.name.clone(), 3);
            row.disclosure = children.then_some(!folded);
            row.icon = row_icon(item);
            row.style.italic = item.instance_of.is_some();
            row.style.dimmed = !item.visible;
            row.accepts_children = true;
            row.draggable = true;
            rows.push(row);
        }
    }

    /// One list event; scene-level requests come back as an action.
    fn item_event(
        &mut self,
        ui: &Ui,
        event: TreeEvent<ItemKey>,
        order: &[u64],
    ) -> Option<scenes::SceneRowAction> {
        let here = self.scenes.active_tab().id;
        match event {
            TreeEvent::Click { key, how } => return self.item_click(ui, key, how, order),
            // UIC-38: a parent's double-click selects its children too.
            TreeEvent::DoubleClick(ItemKey::Item(s, id)) if s == here => {
                let mut family = vec![id];
                let mut at = 0;
                while let Some(&parent) = family.get(at) {
                    at += 1;
                    family.extend(
                        self.editor
                            .scene
                            .items
                            .iter()
                            .filter(|i| i.parent == Some(parent))
                            .map(|i| i.id),
                    );
                }
                if family.len() > 1 {
                    self.run(Command::SelectItems(family));
                }
            }
            // Double-clicking the current scene's name renames it.
            TreeEvent::DoubleClick(ItemKey::Scene(s)) if s == here => {
                let name = self.scene_row_name(self.scenes.active);
                self.items_tree.start_rename(ItemKey::Scene(s), &name);
            }
            TreeEvent::DoubleClick(_) => {}
            TreeEvent::Disclosure { key, subtree } => self.item_disclosure(key, subtree),
            TreeEvent::Attributes(_) => {}
            TreeEvent::Rename {
                key: ItemKey::Rig(_, piece),
                name,
            } => {
                self.execute(&format!(
                    "operandi.rig.rename piece:{piece} name:{}",
                    quoted(&name)
                ));
            }
            TreeEvent::Rename {
                key: ItemKey::Scene(s),
                name,
            } if s == here => self.rename_scene(&name),
            TreeEvent::Rename { key, name } => {
                if let ItemKey::Item(s, id) = key
                    && s == here
                {
                    // #447: Rename… on a multi-selection renames them all.
                    let many = std::mem::take(&mut self.item_list.rename_many);
                    if many.len() > 1 && many.contains(&id) {
                        self.name = name.clone();
                        self.run(Command::RenameItems { items: many, name });
                        return None;
                    }
                    self.run(Command::SelectItem(Some(id)));
                    self.name = name.clone();
                    self.rename_active(name);
                }
            }
            TreeEvent::Toggle { .. } => self.item_toggle(event),
            TreeEvent::Sweep { column, keys, on } if column == EYE => {
                let items: Vec<u64> = keys
                    .into_iter()
                    .filter_map(|k| match k {
                        ItemKey::Item(s, id) if s == here => Some(id),
                        _ => None,
                    })
                    .collect();
                if !items.is_empty() {
                    self.run(Command::SetItemsVisible {
                        items,
                        visible: on,
                        hides_children: self.mesh_items_preferences.auto_hide_children,
                    });
                }
            }
            TreeEvent::Sweep { .. } => {}
            TreeEvent::Drop { keys, at, alt } => return self.item_drop(&keys, at, alt),
            TreeEvent::Delete(ItemKey::Item(s, id)) if s == here => self.delete_item_row(id),
            TreeEvent::Delete(_) => {}
        }
        None
    }

    /// A click on a row's x (UIC-147): deletes that item alone and keeps
    /// what else is selected. When Delete Item would ask something first
    /// (children, the last mesh), the item is selected and it asks.
    fn delete_item_row(&mut self, id: u64) {
        if !self.confirm_fields() {
            return;
        }
        self.rig_row = None;
        let scene = &self.editor.scene;
        let children = operandi_core::item_delete::ChildrenOnDelete::default();
        if scene.any_has_children(&[id]) || scene.removes_last_mesh(&[id], children) {
            self.run(Command::SelectItem(Some(id)));
            self.request_delete();
        } else {
            self.run(Command::DeleteGivenItems {
                items: vec![id],
                children,
            });
        }
    }

    /// A click on a row of the Items list; scene-level requests come
    /// back as an action.
    /// A plain click on an item's row; Find picks an item the same way.
    pub(crate) fn pick_item_row(&mut self, id: u64) {
        self.rig_row = None;
        self.rig_node = None;
        self.select_item_row(id);
        self.schematics
            .list_picked(self.editor.scene.selection.item);
    }

    fn select_item_row(&mut self, id: u64) {
        self.run(Command::SelectItem(Some(id)));
        // UIC-30/101: the item row takes Properties back from
        // either kind of operation row, even on the same mesh.
        if self.editor.scene.selection.item == Some(id)
            && (self.editor.meshop_row.is_some_and(|row| row.op.is_some())
                || self.editor.picked_sel_row().is_some())
        {
            self.mesh_stack_falloff = None;
            self.run(Command::MeshOpSelect(None));
        }
    }

    fn item_click(
        &mut self,
        ui: &Ui,
        key: ItemKey,
        how: ClickHow,
        order: &[u64],
    ) -> Option<scenes::SceneRowAction> {
        use scenes::SceneRowAction as A;
        let here = self.scenes.active_tab().id;
        let index_of = |app: &Self, scene: u64| app.scenes.tabs.iter().position(|t| t.id == scene);
        match key {
            ItemKey::NewScene => return Some(A::New),
            ItemKey::Scene(s) if s != here => return index_of(self, s).map(A::Switch),
            ItemKey::Scene(_) => {}
            ItemKey::Item(s, id) if s != here => {
                return index_of(self, s).map(|i| A::SelectItem(i, id));
            }
            // A rig row selects the item it belongs to (an influence,
            // its joint) and stays marked.
            ItemKey::Rig(_, piece) => {
                if let Some(p) = self.editor.scene.animation.rig.piece(piece) {
                    let owner = p.item;
                    self.run(Command::SelectItem(Some(owner)));
                    self.rig_row = Some(key);
                }
            }
            ItemKey::Skin(_, item, _) => {
                self.run(Command::SelectItem(Some(item)));
                self.rig_row = Some(key);
            }
            ItemKey::Helpers(..) | ItemKey::Helper(..) | ItemKey::HelperFalloff(..) => {
                if !self.confirm_fields() {
                    return None;
                }
                self.stack_helper_click(key);
            }
            ItemKey::Influence(_, _, joint) => {
                if self.editor.scene.item(joint).is_some() {
                    self.run(Command::SelectItem(Some(joint)));
                }
                self.rig_row = Some(key);
            }
            ItemKey::Item(_, id) => {
                if !self.confirm_fields() {
                    return None;
                }
                self.rig_row = None;
                self.rig_node = None;
                match how {
                    ClickHow::Only => self.select_item_row(id),
                    ClickHow::Toggle => self.run(Command::ToggleItemSelection(id)),
                    ClickHow::Range => {
                        let mut selected = self.editor.scene.selected_items();
                        let mut anchor = self
                            .items_tree
                            .anchor
                            .and_then(|k| match k {
                                ItemKey::Item(s, a) if s == here => Some(a),
                                _ => None,
                            })
                            .or(self.editor.scene.selection.item);
                        tree_list::click_select(
                            &mut selected,
                            &mut anchor,
                            order,
                            id,
                            ClickHow::Range,
                        );
                        // Pick order: the anchor first, the range, and
                        // the clicked end last, which becomes primary
                        // (SelectItems takes the primary first).
                        if let Some(clicked) = selected.pop() {
                            selected.insert(0, clicked);
                        }
                        self.run(Command::SelectItems(selected));
                    }
                }
                // NG-451: the Schematic's unpinned stack tab follows the
                // list's pick, not picks made elsewhere.
                let picked = self.editor.scene.selection.item;
                self.schematics.list_picked(picked);
                self.focus_scene_list(ui, crate::panel_registry::PanelKind::Items);
            }
        }
        None
    }

    /// A click in a state column of the Items list (an eye, the edit or
    /// transform-target cross).
    fn item_toggle(&mut self, event: TreeEvent<ItemKey>) {
        let here = self.scenes.active_tab().id;
        match event {
            TreeEvent::Toggle {
                key: ItemKey::Item(s, id),
                column,
                solo,
                add,
            } if s == here => {
                if column == EDIT && self.editor.scene.selection.mode.is_item_selection() {
                    self.make_transform_target(id);
                } else if column == EDIT {
                    self.run(Command::SelectItem(Some(id)));
                } else if solo {
                    self.item_isolate(id);
                } else if add && self.isolate.is_some() {
                    self.isolate_add_or_take(id);
                } else if self.gpu_memory.unloaded(id)
                    && self.editor.scene.item(id).is_some_and(|item| item.visible)
                {
                    self.execute(&format!("operandi.item.gpuUnload item:{id} state:false"));
                } else {
                    // GV-01..04, 06: any item's eye; Ctrl/Cmd+click is the
                    // same as a plain click. With Auto Hide Child Items on,
                    // hiding also hides the subtree through this item (the
                    // children keep their own eyes); off, only the item.
                    let visible = self
                        .editor
                        .scene
                        .items
                        .iter()
                        .any(|i| i.id == id && i.visible);
                    self.run(Command::SetItemsVisible {
                        items: vec![id],
                        visible: !visible,
                        hides_children: self.mesh_items_preferences.auto_hide_children,
                    });
                }
            }
            TreeEvent::Toggle {
                key: ItemKey::Rig(_, piece),
                ..
            } => {
                if let Some(p) = self.editor.scene.animation.rig.piece(piece) {
                    let on = p.flag("enable");
                    self.execute(&format!(
                        "operandi.rig.set piece:{piece} channel:enable value:{}",
                        if on { 0 } else { 1 }
                    ));
                }
            }
            TreeEvent::Toggle {
                key: ItemKey::Skin(_, item, op),
                ..
            } => {
                let on = self
                    .editor
                    .scene
                    .item(item)
                    .and_then(|i| i.mesh_stack.as_ref())
                    .and_then(|st| st.ops.iter().find(|o| o.id == op))
                    .is_some_and(|o| o.eye());
                self.execute(&format!(
                    "deformer.enable deformer:op:{item}:{op} enable:{}",
                    !on
                ));
            }
            TreeEvent::Toggle {
                key: ItemKey::Influence(_, item, joint),
                ..
            } => {
                let on = operandi_core::rig_list::rows(&self.editor.scene, item)
                    .into_iter()
                    .find_map(|r| match r {
                        operandi_core::rig_list::RigRow::Skin { influences, .. } => influences
                            .into_iter()
                            .find(|i| i.joint == joint)
                            .map(|i| i.enabled),
                        _ => None,
                    })
                    .unwrap_or(true);
                self.execute(&format!(
                    "operandi.skin.set item:{item} joint:{joint} enable:{}",
                    !on
                ));
            }
            TreeEvent::Toggle { .. } => {}
            _ => {}
        }
    }

    fn item_disclosure(&mut self, key: ItemKey, subtree: bool) {
        let here = self.scenes.active_tab().id;
        match key {
            ItemKey::Scene(s) if s == here => self.scene_collapsed = !self.scene_collapsed,
            ItemKey::Scene(s) => {
                if let Some(p) = self
                    .scenes
                    .tabs
                    .iter_mut()
                    .find(|t| t.id == s)
                    .and_then(|t| t.parked.as_mut())
                {
                    p.scene_collapsed = !p.scene_collapsed;
                }
            }
            ItemKey::Item(s, id) if s == here => {
                let close = !self.collapsed_items.contains(&id);
                let items = &self.editor.scene.items;
                let mut branch = vec![id];
                if subtree {
                    // UIC-37: Shift opens or closes the whole subtree.
                    let mut at = 0;
                    while let Some(&parent) = branch.get(at) {
                        at += 1;
                        branch.extend(
                            items
                                .iter()
                                .filter(|i| i.parent == Some(parent))
                                .map(|i| i.id),
                        );
                    }
                }
                for id in branch {
                    if close {
                        self.collapsed_items.insert(id);
                    } else {
                        self.collapsed_items.remove(&id);
                    }
                }
            }
            ItemKey::Item(s, id) => {
                if let Some(p) = self
                    .scenes
                    .tabs
                    .iter_mut()
                    .find(|t| t.id == s)
                    .and_then(|t| t.parked.as_mut())
                    && !p.collapsed_items.remove(&id)
                {
                    p.collapsed_items.insert(id);
                }
            }
            ItemKey::Skin(_, item, op) => {
                if !self.open_skins.remove(&(item, op)) {
                    self.open_skins.insert((item, op));
                }
            }
            ItemKey::Helpers(_, mesh) => self.toggle_stack_helpers(mesh),
            ItemKey::NewScene
            | ItemKey::Rig(..)
            | ItemKey::Influence(..)
            | ItemKey::Helper(..)
            | ItemKey::HelperFalloff(..) => {}
        }
    }

    /// UIC-138 Alt+click: isolate. With none on, the 3D views show only
    /// the selected items when this one is among them, else only this
    /// one, each with its subtree; the eyes aren't touched, so the layer
    /// only hides. With one on, Alt+click on any eye ends it and the views
    /// show what the eyes say again, whatever was done in between.
    fn item_isolate(&mut self, id: u64) {
        if self.isolate.take().is_some() {
            self.status = "Isolate off".into();
        } else {
            let selected = self.editor.scene.selected_items();
            let items = if selected.contains(&id) {
                selected.into_iter().collect()
            } else {
                [id].into()
            };
            self.isolate = Some(items);
            self.status =
                "Isolate: Shift+click an eye to add or take an item, Alt+click to end".into();
        }
        self.sync_isolate();
    }

    /// UIC-138 Shift+click with an isolate on: the item joins it, or
    /// leaves it when it's in. A plain click on an eye still shows or
    /// hides the item itself and leaves the isolate as it is.
    fn isolate_add_or_take(&mut self, id: u64) {
        if let Some(items) = self.isolate.as_mut()
            && !items.remove(&id)
        {
            items.insert(id);
        }
        self.sync_isolate();
    }

    /// Puts the isolate the Items list keeps into the scene the views
    /// read (`Scene::isolated`), after an undo or a tab switch too. It isn't
    /// part of the items, so what the views and clicks keep between frames
    /// is told here.
    pub(crate) fn sync_isolate(&mut self) {
        if self.editor.scene.isolated.items() != self.isolate.as_ref() {
            self.editor.scene.isolated =
                operandi_core::item_common::Isolated::new(self.isolate.as_ref());
            self.editor.revision = self.editor.revision.wrapping_add(1);
            self.surface_cache.forget_shown();
        }
    }

    /// #55 (UIC-75): items dragged from the 3D view and let go over the
    /// Items list land as a drag inside the list would: on a row they're
    /// parented to it, between rows they're put there. True when `pos` was
    /// over a row and the selected items moved.
    pub(crate) fn drop_items_from_view(&mut self, pos: Pos2) -> bool {
        let here = self.scenes.active_tab().id;
        let keys: Vec<ItemKey> = self
            .editor
            .scene
            .selected_items()
            .into_iter()
            .map(|id| ItemKey::Item(here, id))
            .collect();
        if keys.is_empty() {
            return false;
        }
        // The docked list's rows, or an Items popover's (panel_popover.rs).
        let popover = self
            .panel_popover_open(&crate::panel_popover::PopPanel::Kind(
                crate::panel_registry::PanelKind::Items,
            ))
            .then_some(&self.items_tree_copy.rects);
        let Some((key, rect)) = popover
            .into_iter()
            .chain([&self.items_tree.rects])
            .flatten()
            .find(|(_, r)| r.contains(pos))
            .copied()
        else {
            return false;
        };
        let Some(index) = self.items_drawn_rows.iter().position(|r| r.key == key) else {
            return false;
        };
        let t = ((pos.y - rect.top()) / rect.height().max(1.)).clamp(0., 1.);
        let Some((at, _)) = tree_list::drop_zone(&self.items_drawn_rows, index, t, &keys) else {
            self.status = "Can't drop an item into itself".into();
            return true;
        };
        self.item_drop(&keys, at, false);
        true
    }

    /// UIC-143: dropping on a row parents the items to it (as its first
    /// children, ILD-04); between rows puts them there, at that row's level; below
    /// the last row or on a scene row makes them the last top-level items.
    /// Within a scene that is one `MoveItems` (one undo step, "Reorder"
    /// or "Parent"/"Unparent"); between scenes it copies or moves
    /// (scenes.rs). Reparented items keep their world position.
    fn item_drop(
        &mut self,
        keys: &[ItemKey],
        at: DropAt<ItemKey>,
        alt: bool,
    ) -> Option<scenes::SceneRowAction> {
        let here = self.scenes.active_tab().id;
        let dragged: Vec<(u64, u64)> = keys
            .iter()
            .filter_map(|k| match *k {
                ItemKey::Item(s, id) => Some((s, id)),
                _ => None,
            })
            .collect();
        let &(source, first) = dragged.first()?;
        let parent_in = |app: &Self, scene: u64, id: u64| -> Option<u64> {
            if scene == here {
                app.editor.scene.item(id).and_then(|i| i.parent)
            } else {
                app.scenes
                    .tabs
                    .iter()
                    .find(|t| t.id == scene)
                    .and_then(|t| t.parked.as_ref())
                    .and_then(|p| p.editor.scene.item(id))
                    .and_then(|i| i.parent)
            }
        };
        let (scene, parent) = match at {
            DropAt::On(ItemKey::Item(s, id)) => (s, Some(id)),
            DropAt::On(ItemKey::Scene(s))
            | DropAt::Before(ItemKey::Scene(s))
            | DropAt::After(ItemKey::Scene(s)) => (s, None),
            DropAt::Before(ItemKey::Item(s, id)) | DropAt::After(ItemKey::Item(s, id)) => {
                (s, parent_in(self, s, id))
            }
            DropAt::On(ItemKey::NewScene)
            | DropAt::Before(ItemKey::NewScene)
            | DropAt::After(ItemKey::NewScene)
            | DropAt::End => (source, None),
            // Rig rows take no drops.
            DropAt::On(
                ItemKey::Rig(..)
                | ItemKey::Skin(..)
                | ItemKey::Influence(..)
                | ItemKey::Helpers(..)
                | ItemKey::Helper(..)
                | ItemKey::HelperFalloff(..),
            )
            | DropAt::Before(
                ItemKey::Rig(..)
                | ItemKey::Skin(..)
                | ItemKey::Influence(..)
                | ItemKey::Helpers(..)
                | ItemKey::Helper(..)
                | ItemKey::HelperFalloff(..),
            )
            | DropAt::After(
                ItemKey::Rig(..)
                | ItemKey::Skin(..)
                | ItemKey::Influence(..)
                | ItemKey::Helpers(..)
                | ItemKey::Helper(..)
                | ItemKey::HelperFalloff(..),
            ) => {
                return None;
            }
        };
        if scene != source {
            // A plain drop moves, Option copies (scenes::DRAG_COPIES).
            return Some(scenes::SceneRowAction::Transfer {
                from: source,
                item: first,
                to: scene,
                parent,
                moving: alt == scenes::DRAG_COPIES,
            });
        }
        if source != here {
            return None;
        }
        let items: Vec<u64> = dragged
            .iter()
            .filter(|(s, _)| *s == here)
            .map(|&(_, id)| id)
            .collect();
        let before = match at {
            DropAt::On(ItemKey::Item(_, id)) => self
                .editor
                .scene
                .items
                .iter()
                .find(|i| i.parent == Some(id) && i.in_item_list() && !items.contains(&i.id))
                .map(|i| i.id),
            DropAt::Before(ItemKey::Item(s, id)) if s == here => Some(id),
            DropAt::After(ItemKey::Item(s, id)) if s == here => {
                item_drop_after(&self.editor.scene, id, parent)
            }
            _ => None,
        };
        self.run(Command::MoveItems {
            items,
            parent,
            before,
        });
        None
    }

    /// Duplicate (the tester, 2026-11-27): a submenu of the ways to copy
    /// item `id` (every selected item when it is selected).
    fn duplicate_submenu(&mut self, ui: &mut Ui, id: u64) {
        ui.menu_button("Duplicate", |ui| {
            for (title, command, tip) in [
                (
                    "Duplicate",
                    Command::DuplicateItem,
                    "A copy of the item in the same place",
                ),
                (
                    "Duplicate Hierarchy",
                    Command::DuplicateHierarchy,
                    "A copy of the item with all its children",
                ),
                (
                    "Instance",
                    Command::InstanceItems,
                    "An instance of the mesh: it shares the original's geometry",
                ),
            ] {
                // UIC-307: with a tool on, its work settles first.
                if ui.button(title).on_hover_text(tip).clicked() {
                    if !self.editor.scene.selected_items().contains(&id) {
                        self.run(Command::SelectItem(Some(id)));
                    }
                    self.run(command);
                    ui.close();
                }
            }
        });
    }
    /// Export Selected Layers… for the selection, which item `id` becomes
    /// when it isn't in it.
    fn export_selected_entry(&mut self, ui: &mut Ui, id: u64) {
        if ui
            .button("Export Selected Layers…")
            .on_hover_text("Write only the selected items to a file, or one file each")
            .clicked()
        {
            if !self.editor.scene.selected_items().contains(&id) {
                self.run(Command::SelectItem(Some(id)));
            }
            self.execute(crate::files::export_selected_ui::COMMAND);
            ui.close();
        }
    }
    /// #447: the order a multi-item Rename… names `items` in: the edited
    /// row `clicked` takes the typed name, the others the numbered ones in
    /// item list order.
    pub(crate) fn rename_order(&self, mut items: Vec<u64>, clicked: u64) -> Vec<u64> {
        let scene = &self.editor.scene;
        items.sort_by_key(|id| (*id != clicked, scene.item_index(*id)));
        items
    }
    // UIC-144 / UIC-210: the clicked mesh supplies the form's residency
    // state. UIC-03: both labels describe an immediate action. UIC-315:
    // the form's tab separator puts the eye gesture in the shortcut column.
    fn mesh_row_menu_entries(&self, id: u64) -> Vec<Entry> {
        let mut entries = self.mesh_residency_entries(id);
        let selected = self.editor.scene.selected_items();
        if self
            .editor
            .scene
            .item(id)
            .is_some_and(|item| item.is_mesh())
        {
            let multiple = selected.contains(&id) && selected.len() >= 2;
            for (title, line, enabled) in [
                ("Merge Meshes", "layer.mergeMeshes", multiple),
                ("Unmerge Mesh", "layer.unmerge", true),
            ] {
                entries.push(Entry::Item(crate::app_menu::Item {
                    action: line_action(line),
                    title: title.into(),
                    enabled,
                    why: (!enabled).then(|| "Select two or more meshes".into()),
                    checked: false,
                    command_key: line.into(),
                }));
            }
        }
        entries
    }

    fn mesh_residency_entries(&self, id: u64) -> Vec<Entry> {
        if !self
            .editor
            .scene
            .item(id)
            .is_some_and(|item| item.is_mesh())
        {
            return Vec::new();
        }
        let hidden_state = if self.gpu_memory.unloaded(id) {
            "operandi.item.gpuUnload state:true"
        } else {
            "operandi.item.gpuUnload state:false"
        };
        let hidden = line_action(hidden_state);
        self.context_menu_entries("menu.items.row")
            .into_iter()
            .filter(|entry| !matches!(entry, Entry::Item(item) if item.action == hidden))
            .collect()
    }

    fn run_mesh_row_menu_action(&mut self, ctx: &Context, id: u64, action: Action) {
        if self.help_mode_takes_menu(&action) {
            return;
        }
        let Action::Line(index) = action else {
            return;
        };
        let Some(line) = action_line(index) else {
            return;
        };
        let unload = match line.as_str() {
            "operandi.item.gpuUnload state:true" => true,
            "operandi.item.gpuUnload state:false" => false,
            "layer.unmerge" if self.editor.scene.selection.item != Some(id) => {
                self.run(Command::SelectItem(Some(id)));
                return self.run_menu_line(ctx, index);
            }
            _ => return self.run_menu_line(ctx, index),
        };
        let targets: Vec<_> = self
            .menu_targets(id)
            .into_iter()
            .filter(|id| {
                self.editor
                    .scene
                    .item(*id)
                    .is_some_and(|item| item.is_mesh())
            })
            .collect();
        // Match the command's edit guard before changing any of the targets.
        if unload && self.scene_busy() {
            let active = self.editor.scene.shown_active_meshes();
            if let Some(id) = targets.iter().find(|id| active.contains(id)) {
                self.execute_from(operandi_core::Source::Menu, &format!("{line} item:{id}"));
                return;
            }
        }
        for id in targets {
            self.execute_from(operandi_core::Source::Menu, &format!("{line} item:{id}"));
        }
    }

    /// The right-click menu of one of the current scene's items.
    fn item_row_menu(&mut self, ui: &mut Ui, id: u64) {
        let Some(item) = self.editor.scene.item(id).cloned() else {
            return;
        };
        self.menu_owned_input = true;
        self.parent_menu(ui, item.id);
        // Note 10: every selected item when the clicked one is selected.
        if self.editor.session.live.is_none()
            && let Some(color) = crate::editor_color_ui::submenu(ui, item.common.editor_color)
        {
            let items = self.menu_targets(item.id);
            self.set_item_editor_color(items, color);
        }
        // HS-14.
        if self.editor.session.live.is_none() {
            self.change_type_menu(ui, &item);
        }
        let entries = self.mesh_row_menu_entries(item.id);
        if let Some(action) = self.in_window_entries(ui, &entries) {
            self.run_mesh_row_menu_action(ui.ctx(), item.id, action);
        }
        ui.separator();
        // LCK-01: every selected item when the clicked one is selected,
        // else just the clicked one; one undo step.
        let locked = item.is_locked();
        if ui
            .gated(None, Button::new(if locked { "Unlock" } else { "Lock" }))
            .clicked()
        {
            let mut items = self.editor.scene.selected_items();
            if !items.contains(&item.id) {
                items = vec![item.id];
            }
            self.run(Command::EditItemCommon {
                items,
                edit: operandi_core::item_common::ItemCommonEdit::Lock(if locked {
                    operandi_core::item_common::Choice::No
                } else {
                    operandi_core::item_common::Choice::Yes
                }),
            });
            ui.close();
        }
        // #447: Delete Item and Rename… take every selected item when the
        // clicked one is selected (as Lock above), else just the clicked one.
        if ui.gated(None, Button::new("Delete Item")).clicked() {
            if !self.editor.scene.selected_items().contains(&item.id) {
                self.run(Command::SelectItem(Some(item.id)));
            }
            // An item row's Delete Item deletes items, never a picked
            // mesh operation row (#162 is the Delete key's case).
            self.rig_row = None;
            self.request_delete();
            ui.close();
        }
        if ui.gated(None, Button::new("Rename…")).clicked() {
            let targets = self.menu_targets(item.id);
            if targets.len() == 1 {
                self.run(Command::SelectItem(Some(item.id)));
            }
            self.item_list.rename_many = self.rename_order(targets, item.id);
            self.name = item.name.clone();
            self.rename_item = Some(item.id);
            ui.close();
        }
        self.edit_base_mesh_entry(ui, &item);
        // RP-5: an Instancer row, or the group that holds one, freezes it.
        let instancer = if item.replicator.is_some() {
            Some(item.id)
        } else {
            self.group_replicator(item.id).map(|r| r.id)
        };
        // UIC-307: lit with a tool on; selecting the Instancer and freezing
        // it each settle the tool's work and start it again.
        if let Some(instancer) = instancer
            && ui
                .button("Freeze Instancer")
                .on_hover_text("Turn the copies into instance items in the group")
                .clicked()
        {
            self.run(Command::SelectItem(Some(instancer)));
            self.execute("Freeze Instancer");
            ui.close();
        }
        // CL-21 / CL-G12: a camera row can become the render camera, as
        // the camera's own panel button does.
        if item.camera.is_some() {
            let is_render = self.editor.scene.render_camera() == Some(item.id);
            if ui
                .gated(
                    crate::unavailable::unless(!is_render, "This is already the render camera"),
                    Button::new("Set as Render Camera"),
                )
                .on_hover_text("Cycles renders and Camera view look through the render camera")
                .clicked()
            {
                self.run(Command::SetRenderCamera(item.id));
                ui.close();
            }
        }
        self.duplicate_submenu(ui, item.id);
        self.export_selected_entry(ui, item.id);
        // PB-41: the selection (this row joins it if it wasn't in it) as an
        // item or assembly preset. UIC-03.
        ui.separator();
        ui.menu_button("Presets", |ui| {
            for (title, source) in [
                ("Save…", operandi_core::preset::PresetSource::Items),
                (
                    "Save Assembly…",
                    operandi_core::preset::PresetSource::Assembly,
                ),
            ] {
                if ui.button(title).clicked() {
                    if !self.editor.scene.selected_items().contains(&item.id) {
                        self.run(Command::SelectItem(Some(item.id)));
                    }
                    self.request_save_preset(source);
                    ui.close();
                }
            }
            // PR-51: a curve in this item becomes a user profile.
            let has_curve = item.is_mesh() && item.mesh.has_polylines();
            if ui
                .gated(
                    crate::unavailable::unless(has_curve, "This item holds no curve to save"),
                    Button::new("Save Profile Preset…"),
                )
                .on_hover_text(
                    "Save this item's curve as a profile for Bevel, Edge Bevel and Loop Slice",
                )
                .clicked()
            {
                if self.editor.scene.active().map(|i| i.id) != Some(item.id) {
                    self.run(Command::SelectItem(Some(item.id)));
                }
                self.request_save_profile(None);
                ui.close();
            }
        });
    }
}

/// A rig piece's row icon (the rig, IK and skin studio icons).
fn rig_icon(kind: &str) -> icons::Icon {
    use icons::Icon;
    match kind {
        "ik.twoBone" => Icon::IkTwoBone,
        "ik.chain" => Icon::IkChain,
        "ik.body" => Icon::IkFullBody,
        "dynamicParent" => Icon::AddParent,
        "link" => Icon::ChannelLinks,
        k if k.starts_with("mod.") => Icon::Schematic,
        _ => Icon::Constrain,
    }
}

/// MU-65: a skin influence keeps its item icon unless it is a joint or missing.
fn influence_icon(item: Option<&operandi_core::Item>) -> RowIcon {
    match item {
        Some(i) if !i.is_joint() => row_icon(i),
        _ => RowIcon::Icon(icons::Icon::SkeletonTool),
    }
}

/// "After `id`" as a `MoveItems` position: before its next sibling under
/// `parent`, or last when it is the last one.
pub(crate) fn item_drop_after(
    scene: &operandi_core::Scene,
    id: u64,
    parent: Option<u64>,
) -> Option<u64> {
    let at = scene.item_index(id)?;
    scene.items[at + 1..]
        .iter()
        .find(|i| i.parent == parent && i.in_item_list())
        .map(|i| i.id)
}

/// The parked scene's rows, depth-first, folded parents' children left out.
fn parked_rows(s: &scenes::SceneState) -> Vec<ParkedRow<'_>> {
    let items = &s.editor.scene.items;
    let mut out = Vec::new();
    // ENVIRONMENT-PLACEMENT §1: no environment rows here either.
    let mut stack: Vec<_> = items
        .iter()
        .rev()
        .filter(|it| it.parent.is_none() && it.in_item_list())
        .map(|it| (it, 1))
        .collect();
    while let Some((item, depth)) = stack.pop() {
        let folded = s.collapsed_items.contains(&item.id);
        let children = items.iter().any(|c| c.parent == Some(item.id));
        out.push((item, depth, children, folded));
        if !folded {
            stack.extend(
                items
                    .iter()
                    .rev()
                    .filter(|c| c.parent == Some(item.id))
                    .map(|c| (c, depth + 1)),
            );
        }
    }
    out
}

fn paint_unloaded_glyph(ui: &Ui, rect: Rect, dimmed: bool) {
    // UIC-138: a red box, not a closed eye, so it can't be mistaken for
    // hidden (the maintainer picked it, 2026-12-09).
    let tint = if dimmed {
        theme::error().gamma_multiply(0.4)
    } else {
        theme::error()
    };
    crate::icons::paint_in(ui, rect, crate::icons::Icon::BoundingBoxEye, tint);
}

/// The list's callbacks: row menus.
struct ItemsHooks<'a> {
    app: &'a mut Operandi,
    action: Option<scenes::SceneRowAction>,
}

impl TreeHooks<ItemKey> for ItemsHooks<'_> {
    // UIC-138 / UIC-325: card residency adds a gesture and a red box glyph (the maintainer, 2026-12-09).
    fn toggle_cell(
        &mut self,
        ui: &Ui,
        column: usize,
        key: ItemKey,
        hit: &egui::Response,
        on: bool,
        dimmed: bool,
    ) -> bool {
        let ItemKey::Item(scene, id) = key else {
            return false;
        };
        if column != EYE || scene != self.app.scenes.active_tab().id {
            return false;
        }
        let tip = self.app.gpu_memory.unload_eye_tip(id, on);
        if on && hit.middle_clicked() && self.app.editor.scene.item(id).is_some_and(|i| i.is_mesh())
        {
            let unload = !self.app.gpu_memory.unloaded(id);
            self.app
                .execute(&format!("operandi.item.gpuUnload item:{id} state:{unload}"));
        }
        if let Some(tip) = tip {
            paint_unloaded_glyph(ui, hit.rect.shrink(1.), dimmed);
            hit.clone().on_hover_text(tip);
        }
        tip.is_some()
    }

    fn has_row_menu(&self, key: ItemKey) -> bool {
        !matches!(key, ItemKey::NewScene)
    }
    fn row_menu(&mut self, ui: &mut Ui, key: ItemKey, _rename: &mut dyn FnMut()) {
        let here = self.app.scenes.active_tab().id;
        let index = |s: u64| self.app.scenes.tabs.iter().position(|t| t.id == s);
        match key {
            ItemKey::Scene(s) => {
                // The current scene's row renames (the tester, 2026-11-30).
                if s == here {
                    self.app.menu_owned_input = true;
                    // UIC-307: a tool is no reason to wait; renaming the
                    // scene renames its file and changes nothing in it.
                    if ui.button("Rename…").clicked() {
                        _rename();
                        ui.close();
                    }
                    ui.separator();
                }
                if let Some(i) = index(s) {
                    self.action = self.action.take().or(self.app.scene_row_menu_ui(ui, i));
                }
            }
            ItemKey::Item(s, id) if s == here => self.app.item_row_menu(ui, id),
            ItemKey::Item(s, id) => {
                let Some(i) = index(s) else {
                    return;
                };
                self.app.menu_owned_input = true;
                let Some(p) = self.app.scenes.tabs[i].parked.as_ref() else {
                    return;
                };
                let names: Vec<(u64, String)> = p
                    .editor
                    .scene
                    .items
                    .iter()
                    .filter(|it| it.in_item_list())
                    .map(|it| (it.id, it.name.clone()))
                    .collect();
                let parent = p.editor.scene.item(id).and_then(|it| it.parent);
                if let Some(entry) = scenes::other_item_menu(ui, id, parent, &names) {
                    self.action = Some(scenes::SceneRowAction::Item(i, id, entry));
                }
            }
            ItemKey::Rig(_, piece) => self.app.rig_piece_menu(ui, piece, _rename),
            ItemKey::Skin(_, item, op) => self.app.skin_row_menu(ui, item, op),
            ItemKey::Influence(_, item, joint) => self.app.influence_menu(ui, item, joint),
            ItemKey::Helpers(..) | ItemKey::Helper(..) | ItemKey::HelperFalloff(..) => {
                ui.label("Pick a selection or falloff to see its values in Properties");
            }
            ItemKey::NewScene => {}
        }
    }
}

/// `v` as one argument of a command line.
fn quoted(v: &str) -> String {
    if v.is_empty() || v.contains(char::is_whitespace) || v.contains('"') {
        format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        v.to_owned()
    }
}

impl Operandi {
    /// A rig piece's menu (UIC-60: never empty): rename, enable, delete,
    /// select its item.
    fn rig_piece_menu(&mut self, ui: &mut Ui, piece: u64, rename: &mut dyn FnMut()) {
        self.menu_owned_input = true;
        let Some(p) = self.editor.scene.animation.rig.piece(piece).cloned() else {
            ui.label("This rig piece is gone");
            return;
        };
        let mut line: Option<String> = None;
        if ui.button("Rename…").clicked() {
            rename();
            ui.close();
        }
        let on = p.flag("enable");
        if ui.button(if on { "Disable" } else { "Enable" }).clicked() {
            line = Some(format!(
                "operandi.rig.set piece:{piece} channel:enable value:{}",
                if on { 0 } else { 1 }
            ));
        }
        let delete = if operandi_core::ik::is_ik(&p.kind) {
            format!("operandi.ik.remove piece:{piece}")
        } else {
            format!("operandi.rig.remove piece:{piece}")
        };
        if ui.button("Delete").on_hover_text(&delete).clicked() {
            line = Some(delete);
        }
        ui.separator();
        if ui.button("Select Item").clicked() {
            self.run(Command::SelectItem(Some(p.item)));
            ui.close();
        }
        if let Some(l) = line {
            self.execute(&l);
            ui.close();
        }
    }

    /// A skin row's menu (SK-36).
    fn skin_row_menu(&mut self, ui: &mut Ui, item: u64, op: u64) {
        self.menu_owned_input = true;
        let enabled = self
            .editor
            .scene
            .item(item)
            .and_then(|i| i.mesh_stack.as_ref())
            .and_then(|st| st.ops.iter().find(|o| o.id == op))
            .map(|o| o.eye());
        let Some(enabled) = enabled else {
            ui.label("This skin is gone");
            return;
        };
        let setup = self.editor.scene.animation.setup;
        let mut line: Option<String> = None;
        if ui
            .button(if enabled { "Disable" } else { "Enable" })
            .clicked()
        {
            line = Some(format!(
                "deformer.enable deformer:op:{item}:{op} enable:{}",
                !enabled
            ));
        }
        if ui.button("Bake Weights").clicked() {
            line = Some(format!("operandi.skin.bakeWeights item:{item}"));
        }
        if ui
            .button("Duplicate and Freeze")
            .on_hover_text("A new mesh with the deformed shape; this one stays bound")
            .clicked()
        {
            line = Some(format!(
                "deformer.freeze deformer:op:{item}:{op} duplicate:true"
            ));
        }
        if ui
            .gated(
                crate::unavailable::unless(setup, operandi_core::skin_bind::NEEDS_SETUP),
                Button::new("Delete (Unbind)"),
            )
            .clicked()
        {
            line = Some(format!("operandi.skin.unbind items:{item}"));
        }
        if let Some(l) = line {
            self.execute(&l);
            ui.close();
        }
    }

    /// MSS-107: a mesh with a Mesh Stack has Edit Base Mesh in its
    /// row's menu (Stop Editing Base Mesh while it is on).
    fn edit_base_mesh_entry(&mut self, ui: &mut Ui, item: &operandi_core::scene::Item) {
        if item.mesh_stack.is_none() || self.editor.session.live.is_some() {
            return;
        }
        let on = self.editor.base_edit == Some(item.id);
        let label = if on {
            "Stop Editing Base Mesh"
        } else {
            "Edit Base Mesh"
        };
        if ui
            .button(label)
            .on_hover_text("Direct tools edit the Base Mesh; the stack re-runs on top")
            .clicked()
        {
            self.run(Command::MeshOpEditBase {
                item: item.id,
                on: !on,
            });
            ui.close();
        }
    }

    /// A joint influence's menu (SK-35).
    fn influence_menu(&mut self, ui: &mut Ui, item: u64, joint: u64) {
        self.menu_owned_input = true;
        let on = operandi_core::rig_list::rows(&self.editor.scene, item)
            .into_iter()
            .find_map(|r| match r {
                operandi_core::rig_list::RigRow::Skin { influences, .. } => influences
                    .into_iter()
                    .find(|i| i.joint == joint)
                    .map(|i| i.enabled),
                _ => None,
            })
            .unwrap_or(true);
        let is_item = operandi_core::skin::is_item_influence(&self.editor.scene, joint);
        if ui.button(if on { "Disable" } else { "Enable" }).clicked() {
            self.execute(&format!(
                "operandi.skin.set item:{item} joint:{joint} enable:{}",
                !on
            ));
            ui.close();
        }
        if ui
            .gated(
                crate::unavailable::unless(
                    self.editor.scene.item(joint).is_some(),
                    "The item is gone",
                ),
                Button::new(if is_item {
                    "Select Item"
                } else {
                    "Select Joint"
                }),
            )
            .clicked()
        {
            self.run(Command::SelectItem(Some(joint)));
            ui.close();
        }
        ui.separator();
        // MU-62: an item has no bone, so its weights start from distance.
        if ui
            .gated(
                crate::unavailable::unless(
                    self.editor.scene.item(joint).is_some(),
                    "The item is gone",
                ),
                Button::new("Fill by Distance…"),
            )
            .on_hover_text("Weights from how near each point is · operandi.skin.fillByDistance")
            .clicked()
        {
            self.open_fill_by_distance(&format!("item:{item} influences:{joint}"));
            ui.close();
        }
        // MU-64. Setup mode only, like Bind (UIC-117: greyed with why).
        if ui
            .gated(
                crate::unavailable::unless(
                    self.editor.scene.animation.setup,
                    "Turn on Setup mode to change what is bound",
                ),
                Button::new("Remove Influence"),
            )
            .on_hover_text(
                "Out of the skin; its share goes back to the others · operandi.skin.removeInfluence",
            )
            .clicked()
        {
            self.execute(&format!(
                "operandi.skin.removeInfluence item:{item} influences:{joint}"
            ));
            ui.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_columns_follow_uic_150() {
        let s = spec(Mode::Polygon);
        s.check_shape().unwrap();
        assert_eq!(s.columns[EYE].heading, Heading::Eye);
        assert_eq!(s.columns[NAME].kind, tree_list::ColumnKind::Name);
        assert!(
            s.columns
                .iter()
                .all(|c| c.kind != tree_list::ColumnKind::Value),
            "no value columns"
        );
    }

    /// Item List cost per frame with 100,000 items (scene-budget). Opt-in:
    /// `cargo test --release -p operandi-app item_list_frame_cost -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn item_list_frame_cost_with_a_hundred_thousand_items() {
        let mut a = crate::Operandi::empty();
        let mut scene = operandi_core::Scene::default();
        for k in 0..100_000 {
            scene.new_mesh_named(Some(format!("ItemData {k}"))).unwrap();
        }
        a.editor.scene = scene;
        let t = std::time::Instant::now();
        let rows = a.item_rows();
        eprintln!(
            "item_rows: {} rows in {:.1} ms",
            rows.len(),
            t.elapsed().as_secs_f64() * 1e3
        );
        let ctx = egui::Context::default();
        for k in 0..std::env::var("FRAMES")
            .ok()
            .and_then(|f| f.parse().ok())
            .unwrap_or(4)
        {
            let t = std::time::Instant::now();
            crate::tests::draw(&mut a, &ctx, egui::vec2(1440., 900.), Vec::new());
            eprintln!("frame {k}: {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
        }
    }

    #[test]
    fn plain_item_rows_use_the_mesh_icon() {
        let mut scene = operandi_core::Scene::default();
        scene.new_mesh().unwrap();
        let mesh = scene
            .items
            .iter()
            .find(|i| camera_light_ui::LocatorGlyph::of(i).is_none())
            .expect("a mesh item");
        assert_eq!(row_icon(mesh), RowIcon::Icon(icons::Icon::ListMesh));
    }

    #[test]
    fn influence_rows_use_the_items_own_icon() {
        let mut scene = operandi_core::Scene::default();
        let muscle = operandi_core::muscle_commands::add_from_picked(&mut scene).unwrap();
        assert!(matches!(
            influence_icon(scene.item(muscle)),
            RowIcon::Icon(icons::Icon::ListMuscle)
        ));
        // A group locator shows its list glyph; a missing item reads as
        // the joint it most likely was.
        let start = scene.items.iter().find(|i| i.is_group_locator()).unwrap();
        assert!(!matches!(
            influence_icon(Some(start)),
            RowIcon::Icon(icons::Icon::SkeletonTool)
        ));
        assert!(matches!(
            influence_icon(None),
            RowIcon::Icon(icons::Icon::SkeletonTool)
        ));
    }

    #[test]
    fn muscle_rows_use_the_muscle_icon() {
        let mut scene = operandi_core::Scene::default();
        let muscle = operandi_core::muscle_commands::add_from_picked(&mut scene).unwrap();
        assert_eq!(
            row_icon(scene.item(muscle).unwrap()),
            RowIcon::Icon(icons::Icon::ListMuscle)
        );
    }
}

#[cfg(test)]
#[path = "panel_speed_tests.rs"]
mod panel_speed_tests;

#[cfg(test)]
#[path = "../rigging/items_rig_tests.rs"]
mod rig_tests;

#[cfg(test)]
#[path = "item_list_meshop_tests.rs"]
mod item_list_meshop_tests;

#[cfg(test)]
#[path = "item_menu_many_tests.rs"]
mod item_menu_many_tests;

#[cfg(test)]
#[path = "item_row_delete_tests.rs"]
mod item_row_delete_tests;

#[cfg(test)]
#[path = "items_tool_on_tests.rs"]
mod items_tool_on_tests;
