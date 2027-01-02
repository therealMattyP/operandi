//! What the UV view draws, worked out once per mesh version instead of on
//! every frame. A user's ~486k-quad mesh made every pointer move in the UV
//! layout take seconds (2026-12-02): each frame rebuilt the UV polygons,
//! the seam map and the overlays from scratch.
//!
//! Entries are keyed on the item, its mesh's content stamp
//! (`MeshSlot::stamp`, which changes on every edit), the subdivision settings
//! and the map, so a hit
//! always holds exactly what recomputing would. The overlays (Overlap,
//! Distortion, Flipped) and the coverage figure are worked out the first
//! time a frame asks for them. The memo is per thread, like core's
//! topology memo, so tests running side by side never share it.
use super::*;
use operandi_core::shared::WeakShared;
use operandi_core::subdivision::SubdivisionSettings;
use operandi_core::{Mesh, Shared};
use std::cell::{OnceCell, RefCell};
use std::rc::Rc;

/// Which mesh version and map an entry describes.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct UvKey {
    pub item: u64,
    pub stamp: u64,
    pub map: String,
    subdivision: Option<SubdivisionSettings>,
    /// What is hidden on the mesh (#3210).
    hidden: operandi_core::element_state::ElementMask,
}

/// One mesh version's UV map, ready to draw and pick.
pub(super) struct UvData {
    pub key: UvKey,
    preview: Option<operandi_core::mesh_slot::UvChanges>,
    faces: operandi_core::shared::WeakShared<Vec<operandi_core::Face>>,
    pub geometry: UvGeometry,
    /// Each polygon's UV bounds (low, high), in `geometry.polygons` order.
    pub bounds: Vec<(DVec2, DVec2)>,
    overlap: OnceCell<Vec<bool>>,
    islands: OnceCell<Vec<usize>>,
    distortion: OnceCell<Vec<Color32>>,
    flipped: OnceCell<Vec<bool>>,
    coverage: OnceCell<f64>,
    point_copies: OnceCell<Vec<(u32, DVec2)>>,
    /// Points on a seam whose other UV positions are all hidden, sorted.
    split: OnceCell<Vec<u32>>,
    smooth_wire: OnceCell<Vec<(DVec2, DVec2)>>,
    /// The GPU layers made from this version (uv_layers.rs).
    pub gpu: super::uv_layers::GpuLayers,
}

impl UvData {
    fn new(key: UvKey, mesh: &operandi_core::MeshSlot) -> Self {
        let state = operandi_core::element_state::ElementState {
            hidden: key.hidden.clone(),
            ..Default::default()
        };
        let protection = operandi_core::Protection::of(mesh, &state);
        let geometry = uv_geometry(
            mesh,
            &key.map,
            protection.map_or_else(Vec::new, |p| p.face_hidden),
        );
        let bounds: Vec<(DVec2, DVec2)> = geometry
            .polygons
            .iter()
            .map(|(_, _, q)| super::uv_patch::bounds(q))
            .collect();
        Self {
            key,
            preview: mesh.uv_changes().cloned(),
            faces: mesh.faces.downgrade(),
            geometry,
            bounds,
            overlap: OnceCell::new(),
            islands: OnceCell::new(),
            distortion: OnceCell::new(),
            flipped: OnceCell::new(),
            coverage: OnceCell::new(),
            point_copies: OnceCell::new(),
            split: OnceCell::new(),
            smooth_wire: OnceCell::new(),
            gpu: Default::default(),
        }
    }

    /// Both previews are absolute edits of their own base. Include the
    /// former edit as well, since a later preview can put a corner back.
    fn changed_faces(&self, mesh: &operandi_core::MeshSlot) -> Option<Vec<usize>> {
        let map = &self.key.map;
        let old = self.preview.as_ref().filter(|p| &p.map == map);
        let new = mesh.uv_changes().filter(|p| &p.map == map);
        let base = old.map_or(self.key.stamp, |p| p.base);
        if new.map_or(mesh.stamp(), |p| p.base) != base {
            return None;
        }
        let mut faces: Vec<_> = old
            .into_iter()
            .chain(new)
            .flat_map(|p| p.faces.iter().copied())
            .collect();
        faces.sort_unstable();
        faces.dedup();
        Some(faces)
    }

    fn patch(&mut self, key: &UvKey, mesh: &operandi_core::MeshSlot) -> bool {
        if self.key.item != key.item
            || self.key.map != key.map
            || self.key.subdivision != key.subdivision
            || self.key.hidden != key.hidden
            || !self.faces.is(&mesh.faces)
        {
            return false;
        }
        let faces = self.changed_faces(mesh);
        let Some(changes) = self
            .geometry
            .patch_rows(mesh, &key.map, &mut self.bounds, faces)
        else {
            return false;
        };
        self.gpu.patch_wire(&self.geometry, &changes);
        self.preview = mesh.uv_changes().cloned();
        self.key.stamp = key.stamp;
        self.overlap.take();
        self.islands.take();
        self.distortion.take();
        self.flipped.take();
        self.coverage.take();
        self.point_copies.take();
        self.split.take();
        self.smooth_wire.take();
        true
    }

    /// The smooth surface's traced edges are a display overlay. The cage
    /// still supplies the editable points, edges and polygon selection.
    pub fn prepare_smooth_wire(
        &self,
        item: &operandi_core::Item,
        cache: &crate::subdivision_view::SubdivisionCache,
    ) {
        self.smooth_wire.get_or_init(|| {
            let settings = self.key.subdivision.clone().unwrap_or_default();
            if settings.linear_uvs
                || !operandi_core::subdivision::slot_has_smooth(&item.mesh)
                || (settings.subdivision_level == 0 && settings.catmull_clark_level == 0)
            {
                return Vec::new();
            }
            // Share the evaluated surface with the 3D view, including
            // its UV boundary rules, seams and display levels.
            cache.get(item).map_or_else(Vec::new, |surface| {
                traced_uv_wire(&surface, &self.key.map, |f| self.geometry.is_hidden(f))
            })
        });
    }

    pub fn smooth_wire(&self) -> &[(DVec2, DVec2)] {
        self.smooth_wire.get().map_or(&[], Vec::as_slice)
    }

    pub fn point_copies(&self) -> &[(u32, DVec2)] {
        self.point_copies
            .get_or_init(|| super::uv_partners::point_copies(self.geometry.shown()))
    }

    /// Whether hidden polygons hold another UV position of `point`: it is
    /// on a seam, though only one of its dots shows (UVH-05).
    pub fn is_split(&self, point: u32) -> bool {
        let split = self.split.get_or_init(|| {
            if self.geometry.hidden.is_empty() {
                return Vec::new();
            }
            let all = super::uv_partners::point_copies(self.geometry.polygons.iter());
            let copies = all.chunk_by(|a, b| a.0 == b.0);
            copies.filter(|c| c.len() > 1).map(|c| c[0].0).collect()
        });
        split.binary_search(&point).is_ok()
    }

    /// UVV-02: per polygon, whether its UVs overlap another polygon's.
    pub fn overlap(&self) -> &[bool] {
        self.overlap
            .get_or_init(|| overlapping(&self.geometry.polygons, |f| self.geometry.is_hidden(f)))
    }

    /// Per polygon, its island's number (uv_islands.rs).
    pub fn islands(&self) -> &[usize] {
        self.islands
            .get_or_init(|| super::uv_islands::island_of_polygons(&self.geometry))
    }

    /// UVV-03: per polygon, its distortion colour. `mesh` must be the mesh
    /// this entry was made from (the caller looked it up by the same key).
    pub fn distortion(&self, mesh: &operandi_core::Mesh) -> &[Color32] {
        self.distortion
            .get_or_init(|| distortion_colours(mesh, &self.geometry.polygons))
    }

    /// UVT-110: per polygon, whether its UVs wind clockwise.
    pub fn flipped(&self) -> &[bool] {
        self.flipped.get_or_init(|| {
            self.geometry
                .polygons
                .iter()
                .map(|(_, _, q)| {
                    let area: f64 = (0..q.len())
                        .map(|i| q[i].perp_dot(q[(i + 1) % q.len()]))
                        .sum();
                    area < 0.
                })
                .collect()
        })
    }

    /// UVT-111: the share of the 0-1 tile under UV polygons.
    pub fn coverage(&self) -> f64 {
        *self
            .coverage
            .get_or_init(|| coverage(&self.geometry.polygons))
    }

    /// The polygons (indices into `geometry.polygons`) whose UV bounds
    /// meet the UV box `lo..hi`, without the hidden ones: what a view showing that box can see.
    pub fn visible(&self, lo: DVec2, hi: DVec2) -> impl Iterator<Item = usize> + '_ {
        self.bounds
            .iter()
            .enumerate()
            .filter(|(k, _)| !self.geometry.is_hidden(self.geometry.polygons[*k].0))
            .filter(move |(_, (a, b))| a.x <= hi.x && b.x >= lo.x && a.y <= hi.y && b.y >= lo.y)
            .map(|(k, _)| k)
    }
}

/// Only the refined sides of cage edges, with both UV copies of a seam.
fn traced_uv_wire(
    surface: &crate::subdivision_view::Evaluated,
    map: &str,
    hidden: impl Fn(u32) -> bool,
) -> Vec<(DVec2, DVec2)> {
    let Some(rows) = surface.mesh.uv_maps.get(map) else {
        return Vec::new();
    };
    let mut wire = Vec::new();
    let mut seen = operandi_core::fxhash::FxHashSet::default();
    for (f, row) in rows.iter().enumerate() {
        let source = surface.sources[f];
        if surface.blocks[source].len() <= 1 || hidden(source as u32) {
            continue;
        }
        let vertices = &surface.mesh.faces[f].vertices;
        for (c, side) in surface.cage_edges[f].iter().enumerate() {
            if side.is_none() {
                continue;
            }
            let next = (c + 1) % row.len();
            let (Some(mut a), Some(mut b)) = (row[c], row[next]) else {
                continue;
            };
            if vertices[c] > vertices[next] {
                std::mem::swap(&mut a, &mut b);
            }
            let key = [a.x.to_bits(), a.y.to_bits(), b.x.to_bits(), b.y.to_bits()];
            if seen.insert(key) {
                wire.push((a, b));
            }
        }
    }
    wire
}

thread_local! {
    /// The last entry asked for. One is enough: the UV views all show the
    /// active mesh's map, and a new mesh version replaces the old one.
    static LAST: RefCell<Option<Rc<UvData>>> = const { RefCell::new(None) };
}

thread_local! {
    /// The Mesh Stack level shown last and the content stamp it got, so
    /// each frame finds the same `UvData` (a new slot has a new stamp).
    static LEVEL: RefCell<Option<(WeakShared<Mesh>, u64)>> = const { RefCell::new(None) };
}

/// The content stamp for `mesh`, a Mesh Stack's level put in `slot`.
pub(super) fn level_stamp(mesh: &Shared<Mesh>, slot: &operandi_core::MeshSlot) -> u64 {
    LEVEL.with(|level| {
        let mut level = level.borrow_mut();
        if let Some((_, stamp)) = level.as_ref().filter(|(last, _)| last.is(mesh)) {
            return *stamp;
        }
        *level = Some((mesh.downgrade(), slot.stamp()));
        slot.stamp()
    })
}

/// The UV data of `item`'s mesh in `map`, from the memo when the mesh hasn't
/// changed since it was made.
pub(super) fn uv_data(item: &operandi_core::Item, map: &str) -> Rc<UvData> {
    uv_data_stamped(item, item.mesh.stamp(), map)
}

/// [`uv_data`] of a mesh known by `stamp` (see [`level_stamp`]).
pub(super) fn uv_data_stamped(item: &operandi_core::Item, stamp: u64, map: &str) -> Rc<UvData> {
    let key = UvKey {
        item: item.id,
        stamp,
        map: map.to_owned(),
        subdivision: item.subdivision.clone(),
        hidden: item.elements.hidden.clone(),
    };
    LAST.with(|last| {
        let mut last = last.borrow_mut();
        if let Some(hit) = last.as_ref().filter(|d| d.key == key) {
            return hit.clone();
        }
        if let Some(entry) = last.as_mut()
            && let Some(data) = Rc::get_mut(entry)
            && data.patch(&key, &item.mesh)
        {
            return entry.clone();
        }
        let made = Rc::new(UvData::new(key, &item.mesh));
        *last = Some(made.clone());
        made
    })
}
