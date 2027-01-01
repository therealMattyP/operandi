//! Which item's UV distortion colours (HT-6) the graphics card looks up by
//! polygon number (gpu/point_values.rs), and what it looks them up in.
//!
//! A polygon's colour compares it with the whole map, so any edit can
//! recolour every polygon. While corners carried the colours, each step of
//! any drag therefore built and sent the whole mesh again. The item being
//! edited names its polygons instead: an edit rewrites the polygons it
//! touched, as without the display, and sends the list of colours.
use super::{KeyMesh, Resident, Tints};
use crate::gpu::point_values::PointValues;
use eframe::egui::Color32;
use operandi_core::{Item, Mesh, Scene, uv_maps::current_map};

/// Numbers a tint's three colour bytes hold.
const MOST: usize = 1 << 24;

/// Polygon `f`'s number as a corner's distortion tint.
pub(super) fn numbered(f: usize) -> [u8; 4] {
    let [r, g, b, _] = (f as u32).to_le_bytes();
    [r, g, b, super::Tint::OF_DISTORTION]
}

/// The tint of each of `mesh`'s polygons in UV map `map`; alpha 0 for one
/// without UVs there.
pub(crate) fn polygon_colours(mesh: &Mesh, map: &str) -> Vec<[u8; 4]> {
    use rayon::prelude::*;
    let tint = |c: Option<Color32>| c.map_or([0; 4], super::Tint::colour);
    (crate::uv_view::polygon_distortion(mesh, map).into_par_iter())
        .map(tint)
        .collect()
}

/// The item whose corners name their polygons for UV distortion.
pub(crate) fn listed_item() -> Option<u64> {
    super::TINTS.with(|c| c.borrow().distortion_looked_up)
}

impl Resident {
    /// `Tints::distortion_looked_up`: the item whose distortion colours are
    /// looked up. `active` once it is edited while they show, which used to
    /// build it again at every step and now does once; then until another
    /// mesh is. A mesh nobody edits carries its colours, which lets
    /// polygons of one colour share corners.
    pub(crate) fn distortion_looked_up(
        &self,
        active: Option<&Item>,
        scene: &Scene,
        shown: &Tints,
    ) -> Option<u64> {
        #[cfg(test)]
        if CARRIED.get() {
            return None;
        }
        if !shown.distortion {
            return None;
        }
        // A falloff covers its item's distortion.
        let open = |id: u64| shown.falloff != Some(id);
        if let Some(item) = active.filter(|item| open(item.id) && self.distortion_edited(item)) {
            return Some(item.id);
        }
        let id = self.polygon_colours.weighed().filter(|id| open(*id))?;
        let stays = |item: &Item| {
            let entry = self.items.get(&id);
            entry.is_some_and(|e| e.key.tints.distortion_looked_up.is_some())
                && (item.mesh.is_packed() || has_colours(&item.mesh))
        };
        scene.item(id).is_some_and(stays).then_some(id)
    }

    /// Whether `item`'s mesh changed since it was drawn with distortion
    /// colours.
    fn distortion_edited(&self, item: &Item) -> bool {
        // A packed mesh isn't being edited, and reading it would open it.
        if item.mesh.has_packed() {
            return false;
        }
        let Some(drawn) = self.items.get(&item.id).map(|e| &e.key) else {
            return false;
        };
        let had = &drawn.tints;
        (had.distortion_looked_up.is_some() || had.distortion && drawn.mesh != KeyMesh::of(item))
            && has_colours(&item.mesh)
    }

    /// The colour per polygon the card looks up for `item`, the
    /// `listed_item` as it is drawn. While its corners still name an older
    /// mesh's polygons the list stays the one made for that
    /// (`point_values`).
    pub(crate) fn distortion_colours(&mut self, item: Option<&Item>) -> Option<PointValues> {
        let Some(item) = item else {
            self.polygon_colours.clear();
            return None;
        };
        let drawn = self.items.get(&item.id).map(|e| &e.key);
        if drawn.is_some_and(|key| !key.mesh.numbered_as(item))
            && let Some(last) = self.polygon_colours.last()
        {
            return Some(last);
        }
        self.polygon_colours.distortion(item)
    }
}

/// Whether `mesh` has a UV map to show, and polygons a tint can number.
fn has_colours(mesh: &Mesh) -> bool {
    mesh.faces.len() <= MOST && current_map(mesh).is_some()
}

#[cfg(test)]
thread_local! {
    /// Tests: corners carry their colours, as every mesh's did before.
    static CARRIED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
#[path = "looked_up_distortion_tests.rs"]
mod tests;
