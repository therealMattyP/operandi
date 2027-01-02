//! The mesh a UV view draws and picks on (#3190). With a Mesh Stack that is
//! the level the 3D view shows, never the Ghosted Mesh (MSU-01, MSU-10), and
//! the selection is the one made there (MSU-20, MSU-21). Otherwise, Edit
//! Base Mesh included, it is the mesh itself.
use super::uv_cache::{self, UvData};
use super::*;
use operandi_core::{Item, Selection};
use std::borrow::Cow;
use std::rc::Rc;

pub(super) struct Shown<'a> {
    pub item: Cow<'a, Item>,
    pub selection: Cow<'a, Selection>,
    /// The content stamp `item`'s mesh is known by in the memo.
    stamp: u64,
}

impl Shown<'_> {
    pub fn data(&self, map: &str) -> Rc<UvData> {
        uv_cache::uv_data_stamped(&self.item, self.stamp, map)
    }
}

impl Operandi {
    /// The active mesh as the UV views show it.
    pub(super) fn uv_shown(&self) -> Option<Shown<'_>> {
        let own = self.editor.scene.active()?;
        let Some((mesh, selection)) = self.editor.active_on_stack() else {
            return Some(Shown {
                item: Cow::Borrowed(own),
                selection: Cow::Borrowed(&self.editor.scene.selection),
                stamp: own.mesh.stamp(),
            });
        };
        let mut item = own.clone();
        item.mesh = mesh.clone().into();
        // Lock and hide sets number the Base Mesh (SAFE-06).
        item.elements = Default::default();
        Some(Shown {
            stamp: uv_cache::level_stamp(&mesh, &item.mesh),
            item: Cow::Owned(item),
            selection: Cow::Owned(selection),
        })
    }

    /// What is selected in the UV views: the scene's selection, or the one
    /// made on the Mesh Stack's level (MSU-21).
    pub(super) fn uv_selection(&self) -> Cow<'_, Selection> {
        self.uv_shown().map_or_else(
            || Cow::Borrowed(&self.editor.scene.selection),
            |shown| shown.selection,
        )
    }

    /// The map a UV view shows on the active mesh, `None` without one.
    pub(super) fn uv_view_map(&self, _view: &UvView) -> Option<String> {
        self.uv_map_on(&self.uv_shown()?)
    }

    /// The map a UV view shows on `shown`: its selected map (UVE-1 section
    /// 1), or the one an open UV tool edits.
    pub(super) fn uv_map_on(&self, shown: &Shown) -> Option<String> {
        let live = self.editor.session.live.as_ref();
        if let Some(space) = live.and_then(|l| l.params.uv.as_ref()) {
            return Some(space.map.clone());
        }
        let own = &self.editor.scene.active()?.mesh;
        let relax_map = live
            .filter(|live| live.tool == Tool::UvRelax)
            .and_then(|live| live.params.uv_relax.uv_map.as_deref());
        if let Some(map) = relax_map {
            return (!own.uv_maps.is_empty()).then(|| target_uv_map(own, Some(map)));
        }
        let mesh = &shown.item.mesh;
        match operandi_core::uv_maps::selected_map(own) {
            // A step can drop the map, or bring maps of its own.
            Some(map) if mesh.uv_maps.contains_key(&map) => Some(map),
            // CUM-27: no map is selected, so none shows.
            None if !own.uv_maps.is_empty() => None,
            _ => operandi_core::uv_maps::selected_map(mesh),
        }
    }

    /// MSU-30: Move doesn't turn on for a stack's result; the status line
    /// says why (MSS-109). Returns whether it was closed. The other tools
    /// aren't measured: they stay open and their edits are refused.
    pub(super) fn uv_refuse_move_on_stack(&mut self) -> bool {
        let live = self.editor.session.live.as_ref();
        let moves_elements = live.is_some_and(|live| {
            live.tool == Tool::Move
                && matches!(
                    live.base.selection.mode,
                    Mode::Vertex | Mode::Edge | Mode::Polygon
                )
        });
        if !moves_elements || self.editor.active_on_stack().is_none() {
            return false;
        }
        self.run(Command::Cancel);
        self.status = operandi_core::mesh_stack_editor::DIRECT_EDIT_REFUSED.into();
        true
    }
}
