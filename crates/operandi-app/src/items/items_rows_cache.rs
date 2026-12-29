//! The Items list builds its rows only when something they show changes
//! (GPU memory review O10). Building them for a 1,859-item scene took most
//! of the list's time every frame, with nothing changed; the list itself
//! already lays out only the rows on screen (`tree_list::body`).
//!
//! The rows are kept with a fingerprint of everything `item_rows` reads:
//! per item the few fields a row shows, plus the selection, the list's
//! filter and fold state, the open scenes and the editor's revision (which
//! covers rig pieces, skins and Stack Helpers). Hashing those is a few
//! hundred times cheaper than building the rows.
//!
//! Debug test builds also build the rows fresh on every cache hit and fail when
//! they differ, so any test that changes something the fingerprint misses
//! catches it. (Release test builds skip that, so the timing probe in
//! `panel_speed_tests.rs` measures the cache.)
use crate::items_tree::ItemKey;
use crate::tree_list::TreeRow;
use crate::*;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

/// The Items list's rows as last built, and what they were built from.
#[derive(Default)]
pub(crate) struct RowsCache {
    fingerprint: u64,
    filter: operandi_core::item_list::ListFilter,
    rows: Option<Rc<Vec<TreeRow<ItemKey>>>>,
}

impl Operandi {
    /// Every row of the Items list, built again only when something it
    /// shows has changed since the last call; `true` with rows just built.
    pub(crate) fn cached_item_rows(&mut self) -> (Rc<Vec<TreeRow<ItemKey>>>, bool) {
        let fingerprint = self.item_rows_fingerprint();
        let cache = &self.item_list.rows;
        if let Some(rows) = cache.rows.as_ref()
            && cache.fingerprint == fingerprint
            && cache.filter == self.item_list.filter
        {
            let rows = Rc::clone(rows);
            #[cfg(all(test, debug_assertions))]
            assert!(
                *rows == self.item_rows(),
                "the Items list kept stale rows: item_rows_fingerprint misses \
                 something they show"
            );
            return (rows, false);
        }
        let rows = Rc::new(self.item_rows());
        self.item_list.rows = RowsCache {
            fingerprint,
            filter: self.item_list.filter.clone(),
            rows: Some(Rc::clone(&rows)),
        };
        (rows, true)
    }

    /// A hash of everything `item_rows` reads, except the list filter
    /// (compared as it is, since it has no hash).
    fn item_rows_fingerprint(&self) -> u64 {
        let mut h = operandi_core::fxhash::FxHasher::default();
        self.list_state_fingerprint(&mut h);
        self.scene_tabs_fingerprint(&mut h);
        let scene = &self.editor.scene;
        for item in &scene.items {
            item_fingerprint(scene, item, &mut h);
        }
        for piece in &scene.animation.rig.pieces {
            (piece.id, piece.item, &piece.kind).hash(&mut h);
        }
        h.finish()
    }

    /// The editor and list state the rows show: selection, mode, folds,
    /// the clicked rig or op row.
    fn list_state_fingerprint(&self, h: &mut impl Hasher) {
        let editor = &self.editor;
        let s = &editor.scene.selection;
        editor.revision.hash(h);
        std::mem::discriminant(&s.mode).hash(h);
        (s.item, &s.also).hash(h);
        editor.scene.render_camera().hash(h);
        editor.session.live.is_none().hash(h);
        editor.meshop_row.map(|r| (r.item, r.op)).hash(h);
        self.rig_row.hash(h);
        (&self.collapsed_items, &self.open_skins).hash(h);
        self.isolate.hash(h);
        let mut open: Vec<u64> = self
            .mesh_stack_toggled
            .open_helpers
            .iter()
            .copied()
            .collect();
        open.sort_unstable();
        open.hash(h);
    }

    /// Every open scene's root row, and the items of the parked ones.
    fn scene_tabs_fingerprint(&self, h: &mut impl Hasher) {
        (self.scenes.active, self.scene_collapsed, self.dirty()).hash(h);
        self.path.hash(h);
        for (i, tab) in self.scenes.tabs.iter().enumerate() {
            (tab.id, tab.untitled, self.scene_row_name(i)).hash(h);
            let Some(parked) = tab.parked.as_ref() else {
                continue;
            };
            (
                parked.scene_collapsed,
                parked.dirty(),
                &parked.collapsed_items,
            )
                .hash(h);
            for item in &parked.editor.scene.items {
                (item.id, item.parent, &item.name, item.visible).hash(h);
                item.in_item_list().hash(h);
            }
        }
    }
}

/// What one item's row (and its op rows) show.
fn item_fingerprint(scene: &operandi_core::Scene, item: &operandi_core::Item, h: &mut impl Hasher) {
    (item.id, item.parent, &item.name).hash(h);
    (item.visible, item.hides_children, item.in_item_list()).hash(h);
    (
        item.is_locked(),
        item.is_mesh(),
        item.mesh.point_count() == 0,
    )
        .hash(h);
    // Kinds: the icon, glyph, "empty" style and the filter's type ticks.
    (
        item.backdrop.is_some(),
        item.camera.is_some(),
        item.light.as_ref().map(|l| std::mem::discriminant(&l.kind)),
        item.texture.as_ref().map(std::mem::discriminant),
        item.locator.is_some(),
        item.environment.is_some(),
        item.falloff.is_some(),
    )
        .hash(h);
    (item.is_group_locator(), item.is_plain_locator()).hash(h);
    operandi_core::item_list::ItemType::of(item).hash(h);
    operandi_core::muscle::is_muscle(item).hash(h);
    item.kit
        .as_ref()
        .map(|k| (&k.kit, &k.kind, k.version, k.installed()))
        .hash(h);
    item.common.editor_color.map(theme::editor_color).hash(h);
    item.common.from_preset.hash(h);
    // GV-05: a parent's eye fades the child's.
    scene.hidden_by_parent_eye(item).hash(h);
    if let Some(stack) = item.mesh_stack.as_ref() {
        for op in &stack.ops {
            (op.id, op.enabled, op.kind.type_id()).hash(h);
            // Stack Helpers rows: the selection items the ops use.
            for link in &op.selection {
                link.item.hash(h);
                let used = scene.selection_items.get(link.item);
                used.map(|i| (&i.name, std::mem::discriminant(&i.kind)))
                    .hash(h);
            }
        }
    }
}
