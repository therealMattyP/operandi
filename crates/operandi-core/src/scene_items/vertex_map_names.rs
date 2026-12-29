//! Vertex maps by name across the selected meshes (SPEC-VMAP-LIST):
//!
//! - VML-01 [`combined`]: the maps of several meshes as one list, a name
//!   once per kind.
//! - VML-21 [`free_name`]: a new map whose name is taken on any of the
//!   meshes gets " (2)", " (3)" ... on all of them, so the copies share one
//!   name. Names are unique per kind only.
//! - VML-13, VML-24: a renamed map is no longer picked, and once a picked
//!   map is deleted nothing of its kind is ([`Editor::unpick_renamed`],
//!   [`Editor::unpick_deleted`]). A mesh's current UV map is saved with the
//!   mesh and isn't touched here.
use crate::scene_items::vertex_map_order::ordered_map_names;
use crate::statistics::{MapKind, map_names};
use crate::{Editor, Mesh};

/// Every vertex map of `meshes` by kind (`MapKind::ALL` order), each name
/// once: the first mesh's in its kept order, then those only later meshes
/// have, in theirs.
pub fn combined(meshes: &[&Mesh]) -> Vec<(MapKind, String)> {
    let lists: Vec<_> = meshes.iter().map(|m| ordered_map_names(m)).collect();
    let mut out: Vec<(MapKind, String)> = Vec::new();
    for kind in MapKind::ALL {
        for map in lists.iter().flatten().filter(|(k, _)| *k == kind) {
            if !out.contains(map) {
                out.push(map.clone());
            }
        }
    }
    out
}

/// `name`, or the first free "name (2)", "name (3)" ... when a mesh of
/// `meshes` has a map of `kind` by that name. A number already in `name` is
/// left as it is (VML-21b): a used "W (2)" gives "W (2) (2)".
pub fn free_name<'a>(
    meshes: impl IntoIterator<Item = &'a Mesh>,
    kind: MapKind,
    name: &str,
) -> String {
    let taken: Vec<String> = (meshes.into_iter().flat_map(map_names))
        .filter(|(k, _)| *k == kind)
        .map(|(_, n)| n)
        .collect();
    let mut free = name.to_owned();
    let mut n = 2;
    while taken.contains(&free) {
        free = format!("{name} ({n})");
        n += 1;
    }
    free
}

impl Editor {
    /// [`free_name`] on the meshes `ids`.
    pub(crate) fn free_map_name(&self, ids: &[u64], kind: MapKind, name: &str) -> String {
        let items = ids.iter().filter_map(|&id| self.scene.item(id));
        free_name(items.map(|i| &*i.mesh), kind, name)
    }

    /// VML-13: a renamed map leaves the pick; others of its kind stay.
    pub(crate) fn unpick_renamed(&mut self, kind: MapKind, name: &str) {
        match kind {
            MapKind::Weight if self.selected_weight_map.as_deref() == Some(name) => {
                self.selected_weight_map = None;
            }
            MapKind::Morph => self.picked_morphs.retain(|n| n != name),
            MapKind::Color => {
                self.picked_color_maps.retain(|n| n != name);
                self.color_map_shown &= !self.picked_color_maps.is_empty();
            }
            _ => {}
        }
    }

    /// VML-24: once a picked map is deleted, no map of its kind is picked.
    pub(crate) fn unpick_deleted(&mut self, kind: MapKind, name: &str) {
        let picks = match kind {
            MapKind::Morph => &mut self.picked_morphs,
            MapKind::Color => &mut self.picked_color_maps,
            _ => return self.unpick_renamed(kind, name),
        };
        if picks.iter().any(|n| n == name) {
            picks.clear();
        }
        self.color_map_shown &= !self.picked_color_maps.is_empty();
    }
}
