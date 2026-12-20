//! Stack Helpers in the Items list (BEHAVIOR-MESHOP-SELECTIONS MSS-50,
//! MSS-51; step 8 of the selections plan).
//!
//! Selection items are not scene items (MSS-Q01): they have no transform
//! and never render, so they never get an Items row of their own (MSS-50).
//! Instead a mesh whose operations use selections gets a **Stack Helpers**
//! row after its operations, closed by default. Opened, it lists each
//! selection item the mesh's operations use, once, in the order the stack
//! first uses them (bottom op first, bottom row first, MSS-11). A click on
//! one selects the mesh, picks the first op that uses it and brings up
//! that row's Properties tab (MSS-03). An item other meshes' ops use too
//! says so (MSS-21).
//!
//! Groups (MSS-80) are listed too, each followed by the items it holds.
//!
//! Falloff items only this mesh's stack uses (directly or through
//! falloff groups) are listed after the selections and leave the top of
//! the list (MSS-51, `Scene::stack_owned_falloffs`); a click selects the
//! falloff item itself, so its tab shows. Shared ones stay top-level.
use crate::items_tree::ItemKey;
use crate::tree_list::{Selected, TreeRow};
use crate::*;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::meshop_selection_items::MAX_GROUP_DEPTH;

/// The Stack Helpers row's name (MSS-51).
pub(crate) const STACK_HELPERS: &str = "Stack Helpers";

/// Where a Stack Helpers entry is first used: an op's row, or a row of a
/// group (MSS-80) shown under that op.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FirstUse {
    pub(crate) op: OpRef,
    pub(crate) group: Option<u64>,
    pub(crate) row: usize,
}

/// The selection items and groups mesh `mesh`'s ops use, once each, in
/// first-use order (bottom op first, bottom row first, a group's rows
/// right after it), with where each is first used.
pub(crate) fn mesh_helpers(
    scene: &operandi_core::Scene,
    item: &operandi_core::Item,
) -> Vec<(u64, FirstUse)> {
    let mut out: Vec<(u64, FirstUse)> = Vec::new();
    let Some(stack) = item.mesh_stack.as_ref() else {
        return out;
    };
    for op in &stack.ops {
        let op_ref = OpRef {
            item: item.id,
            op: op.id,
        };
        for (n, link) in op.selection.iter().enumerate() {
            let at = FirstUse {
                op: op_ref,
                group: None,
                row: n,
            };
            walk(scene, link.item, at, 0, &mut out);
        }
    }
    out
}

/// The falloff items listed under mesh `item`'s Stack Helpers row; skips
/// the scene-wide count when no op of the mesh has a falloff.
pub(crate) fn helper_falloffs(
    scene: &operandi_core::Scene,
    item: &operandi_core::Item,
) -> Vec<u64> {
    let uses_falloffs = item
        .mesh_stack
        .as_ref()
        .is_some_and(|s| s.ops.iter().any(|o| !o.falloffs.is_empty()));
    if uses_falloffs {
        scene.stack_helper_falloffs(item.id)
    } else {
        Vec::new()
    }
}

/// Adds `id` (first used at `at`) and, for a group, its rows.
fn walk(
    scene: &operandi_core::Scene,
    id: u64,
    at: FirstUse,
    depth: usize,
    out: &mut Vec<(u64, FirstUse)>,
) {
    use operandi_core::meshop_selection::SelKind;
    if out.iter().any(|(i, _)| *i == id) || depth > MAX_GROUP_DEPTH {
        return;
    }
    out.push((id, at));
    if let Some(SelKind::Group { rows, .. }) = scene.selection_items.get(id).map(|i| &i.kind) {
        for (n, l) in rows.iter().enumerate() {
            let inner = FirstUse {
                op: at.op,
                group: Some(id),
                row: n,
            };
            walk(scene, l.item, inner, depth + 1, out);
        }
    }
}

impl Operandi {
    /// The Stack Helpers row under mesh `item`, and its children when open.
    pub(crate) fn stack_helper_rows(
        &self,
        scene: u64,
        item: &operandi_core::Item,
        depth: usize,
        rows: &mut Vec<TreeRow<ItemKey>>,
    ) {
        let helpers = mesh_helpers(&self.editor.scene, item);
        let falloffs = helper_falloffs(&self.editor.scene, item);
        if helpers.is_empty() && falloffs.is_empty() {
            return;
        }
        let key = ItemKey::Helpers(scene, item.id);
        let open = self.mesh_stack_toggled.open_helpers.contains(&item.id);
        let mut row = TreeRow::new(key, depth, STACK_HELPERS, 3);
        row.icon = tree_list::RowIcon::Icon(icons::Icon::TreeGroup);
        row.disclosure = Some(open);
        row.style.dimmed = true;
        row.fixed = true;
        row.tip = Some(format!(
            "The selections ({}) and falloffs ({}) this mesh's operations use",
            helpers.len(),
            falloffs.len()
        ));
        rows.push(row);
        if !open {
            return;
        }
        let scene_data = &self.editor.scene;
        for (id, ..) in helpers {
            let key = ItemKey::Helper(scene, item.id, id);
            let name = scene_data
                .selection_items
                .get(id)
                .map_or_else(|| "(missing selection)".to_owned(), |i| i.name.clone());
            let others = scene_data
                .selection_item_users(id)
                .iter()
                .filter(|u| u.item != item.id)
                .count();
            let name = if others > 0 {
                format!("{name} · shared")
            } else {
                name
            };
            let mut row = TreeRow::new(key, depth + 1, name, 3);
            let group = scene_data.selection_items.get(id).is_some_and(|i| {
                matches!(
                    i.kind,
                    operandi_core::meshop_selection::SelKind::Group { .. }
                )
            });
            row.icon = tree_list::RowIcon::Icon(if group {
                icons::Icon::TreeGroup
            } else {
                icons::Icon::TagSelectionSet
            });
            row.selected = if self.rig_row == Some(key) {
                Selected::Primary
            } else {
                Selected::No
            };
            row.fixed = true;
            row.tip = Some(if others > 0 {
                format!("A selection, also used by {others} operation(s) on other meshes")
            } else {
                "A selection: its values show in Properties".into()
            });
            rows.push(row);
        }
        self.helper_falloff_rows(scene, item.id, depth + 1, &falloffs, rows);
    }

    /// The falloff rows under an open Stack Helpers row (MSS-51).
    fn helper_falloff_rows(
        &self,
        scene: u64,
        mesh: u64,
        depth: usize,
        falloffs: &[u64],
        rows: &mut Vec<TreeRow<ItemKey>>,
    ) {
        let scene_data = &self.editor.scene;
        for &id in falloffs {
            let Some(falloff) = scene_data.item(id) else {
                continue;
            };
            let key = ItemKey::HelperFalloff(scene, mesh, id);
            let mut row = TreeRow::new(key, depth, falloff.name.clone(), 3);
            row.icon = crate::render::item_icons::row_icon(falloff);
            row.selected = if scene_data.selection.item == Some(id) {
                Selected::Primary
            } else {
                Selected::No
            };
            row.fixed = true;
            row.tip = Some("A falloff only this mesh uses: its values show in Properties".into());
            rows.push(row);
        }
    }

    /// Opens or closes mesh `mesh`'s Stack Helpers row.
    pub(crate) fn toggle_stack_helpers(&mut self, mesh: u64) {
        let open = &mut self.mesh_stack_toggled.open_helpers;
        if !open.remove(&mesh) {
            open.insert(mesh);
        }
    }

    /// A click on a Stack Helpers row (selects the mesh) or one of its
    /// selections (also picks the first op row that uses it, MSS-51).
    pub(crate) fn stack_helper_click(&mut self, key: ItemKey) {
        let (mesh, helper) = match key {
            ItemKey::Helpers(_, mesh) => (mesh, None),
            ItemKey::Helper(_, mesh, id) => (mesh, Some(id)),
            // MSS-51: selects the falloff item, so its tab shows.
            ItemKey::HelperFalloff(_, _, id) => {
                self.run(Command::SelectItem(Some(id)));
                self.rig_row = Some(key);
                return;
            }
            _ => return,
        };
        self.run(Command::SelectItem(Some(mesh)));
        self.rig_row = Some(key);
        let Some(id) = helper else {
            return;
        };
        let first = self
            .editor
            .scene
            .item(mesh)
            .map(|i| mesh_helpers(&self.editor.scene, i))
            .and_then(|h| h.into_iter().find(|(i, _)| *i == id));
        match first {
            Some((
                _,
                FirstUse {
                    op,
                    group: None,
                    row,
                },
            )) => self.pick_op_selection(op, row),
            Some((
                _,
                FirstUse {
                    op,
                    group: Some(g),
                    row,
                },
            )) => self.pick_group_row(op, g, row),
            None => {}
        }
    }
}
