//! The UV view's GPU layers (uv_gpu.rs), in the order the shapes they
//! replace were drawn: Distortion, the selected polygons' fill, Overlap,
//! Flipped, the wireframe, seams, then the selected edges or the points.
//!
//! Layers that depend only on the map are made once per mesh version and
//! kept with its `UvData`; the ones the selection colours are made again
//! only when the selection or the selection mode changes. Colours come
//! from the viewport palette, so a layer remembers the colours it was made
//! with and a theme change makes it again.
use super::uv_cache::UvData;
use super::uv_gpu::{Fills, Layer, Segments};
use super::uv_partners::selection_marks;
use super::*;
use operandi_core::SharedList;
use operandi_core::uv_copy_selection::{Corner, UvEdgePicks};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The wire's, seams', selected edges' widths and the points' radii in
/// points, as the shapes drew them.
const WIRE_WIDTH: f32 = 1.0;
pub(super) const SEAM_WIDTH: f32 = 1.5;
pub(super) const SELECTED_EDGE_WIDTH: f32 = 2.5;
pub(super) const POINT_RADIUS: f32 = 2.;
pub(super) const SELECTED_POINT_RADIUS: f32 = 3.5;

/// One memoised layer: the inputs it was made from, and the layer.
type Memo<K> = RefCell<Option<(K, Arc<Layer>)>>;

fn memo<K: PartialEq>(cell: &Memo<K>, key: K, make: impl FnOnce() -> Arc<Layer>) -> Arc<Layer> {
    let mut slot = cell.borrow_mut();
    if let Some((k, layer)) = slot.as_ref()
        && *k == key
    {
        return layer.clone();
    }
    let layer = make();
    *slot = Some((key, layer.clone()));
    layer
}

/// What the selection layers were made from.
#[derive(Clone, PartialEq)]
struct SelectionKey {
    components: SelectedComponents,
    colours: [Color32; 3],
    edge_picks: Option<Arc<UvEdgePicks>>,
}

#[derive(Clone, PartialEq)]
enum SelectedComponents {
    Faces(SharedList<u32>),
    Edges(SharedList<(u32, u32)>),
    Points(SharedList<u32>),
    Item,
}

type PointPicks = BTreeMap<u32, BTreeSet<Corner>>;

/// The layers kept with one mesh version's `UvData`.
#[derive(Default)]
pub(super) struct GpuLayers {
    distortion: Memo<()>,
    overlap: Memo<()>,
    flipped: Memo<()>,
    wire: Memo<Color32>,
    smooth_wire: Memo<Color32>,
    seams: Memo<Color32>,
    borders: Memo<Color32>,
    islands: Memo<()>,
    points: Memo<[Color32; 2]>,
    selection: Memo<(SelectionKey, Option<PointPicks>)>,
}

impl GpuLayers {
    pub(super) fn patch_wire(
        &mut self,
        geometry: &UvGeometry,
        changes: &super::uv_patch::WireChanges,
    ) {
        let mut fresh = Self::default();
        for (current, next, segments, ranges) in [
            (
                &mut self.wire,
                &mut fresh.wire,
                &geometry.wire,
                &changes.wire,
            ),
            (
                &mut self.seams,
                &mut fresh.seams,
                &geometry.seams,
                &changes.seams,
            ),
            (
                &mut self.borders,
                &mut fresh.borders,
                &geometry.borders,
                &changes.borders,
            ),
        ] {
            let Some((colour, mut layer)) = current.get_mut().take() else {
                continue;
            };
            if !ranges.is_empty() {
                let Some(exclusive) = Arc::get_mut(&mut layer) else {
                    continue;
                };
                exclusive.patch_segments(segments, ranges);
            }
            *next.get_mut() = Some((colour, layer));
        }
        *self = fresh;
    }
}

/// Every layer a UV view shows this frame, bottom first.
pub(super) fn layers(
    data: &UvData,
    mesh: &operandi_core::Mesh,
    uv: &UvView,
    sel: &operandi_core::Selection,
) -> Vec<Arc<Layer>> {
    use theme::viewport as palette;
    let g = &data.gpu;
    let polygons = &data.geometry.polygons;
    let tinted = |flags: &mut dyn Iterator<Item = Option<Color32>>| {
        let mut f = Fills::default();
        for ((face, _, q), c) in polygons.iter().zip(flags) {
            if let Some(c) = c.filter(|_| !data.geometry.is_hidden(*face)) {
                f.polygon(q, c);
            }
        }
        f.finish()
    };
    let mut out = Vec::new();
    if uv.show_distortion {
        out.push(memo(&g.distortion, (), || {
            tinted(&mut data.distortion(mesh).iter().map(|&c| Some(c)))
        }));
    }
    if uv.show_islands {
        out.push(memo(&g.islands, (), || {
            let islands = data.islands();
            tinted(
                &mut islands
                    .iter()
                    .map(|&n| Some(super::uv_islands::island_tint(n))),
            )
        }));
    }
    let selection = selection_layers(data, sel);
    if sel.mode == Mode::Polygon {
        out.push(selection.clone());
    }
    if uv.show_overlap {
        out.push(memo(&g.overlap, (), || {
            tinted(&mut data.overlap().iter().map(|&o| o.then_some(OVERLAP)))
        }));
    }
    if uv.show_flipped {
        out.push(memo(&g.flipped, (), || {
            tinted(&mut data.flipped().iter().map(|&o| o.then_some(FLIPPED)))
        }));
    }
    let wire = palette::wireframe();
    if !data.smooth_wire().is_empty() {
        let colour = smooth_wire_colour();
        out.push(memo(&g.smooth_wire, colour, || {
            let mut s = Segments::default();
            for &(a, b) in data.smooth_wire() {
                s.line(a, b, WIRE_WIDTH, colour);
            }
            s.finish()
        }));
    }
    out.push(memo(&g.wire, wire, || {
        let mut s = Segments::default();
        for &(a, b) in &data.geometry.wire {
            s.line(a, b, WIRE_WIDTH, wire);
        }
        s.finish()
    }));
    out.push(memo(&g.borders, wire, || {
        let mut s = Segments::default();
        for &(a, b) in &data.geometry.borders {
            s.line(a, b, super::uv_islands::BORDER_WIDTH, wire);
        }
        s.finish()
    }));
    let seam = palette::uv_discontinuity();
    out.push(memo(&g.seams, seam, || {
        let mut s = Segments::default();
        for &(a, b) in &data.geometry.seams {
            s.line(a, b, SEAM_WIDTH, seam);
        }
        s.finish()
    }));
    match sel.mode {
        Mode::Edge => out.push(selection),
        Mode::Vertex => {
            out.push(memo(&g.points, [wire, seam], || {
                points_layer(data, wire, seam)
            }));
            out.push(selection);
        }
        _ => {}
    }
    out.retain(|l| !l.is_empty());
    out
}

/// Distinguish the evaluated UV wire from the editable cage.
pub(super) fn smooth_wire_colour() -> Color32 {
    theme::viewport::wireframe().gamma_multiply(0.7)
}

/// Every UV point once (a point's corners in several polygons share a
/// spot unless a seam splits it), as the unselected dots.
fn points_layer(data: &UvData, wire: Color32, seam: Color32) -> Arc<Layer> {
    let mut s = Segments::default();
    for copies in data.point_copies().chunk_by(|a, b| a.0 == b.0) {
        let colour = if copies.len() > 1 || data.is_split(copies[0].0) {
            seam
        } else {
            wire
        };
        for &(_, uv) in copies {
            s.dot(uv, POINT_RADIUS, colour);
        }
    }
    s.finish()
}

/// The selection's layer for the mode: polygon fills, edge strokes or dots.
fn selection_layers(data: &UvData, sel: &operandi_core::Selection) -> Arc<Layer> {
    use theme::viewport as palette;
    let key = SelectionKey {
        components: match sel.mode {
            Mode::Polygon => SelectedComponents::Faces(sel.faces.clone()),
            Mode::Edge => SelectedComponents::Edges(sel.edges.clone()),
            Mode::Vertex => SelectedComponents::Points(sel.vertices.clone()),
            Mode::Item | Mode::Center | Mode::Pivot => SelectedComponents::Item,
        },
        colours: [
            palette::uv_selection_dots(),
            palette::selection(),
            palette::uv_seam_partner(),
        ],
        edge_picks: sel.uv_edge_picks(&data.key.map).cloned(),
    };
    // The selected point IDs can stay the same when the picked corners change.
    // Compare the corner record by reference and copy it only on a cache miss.
    let point_picks = sel.uv_copy_picks();
    let mut slot = data.gpu.selection.borrow_mut();
    if let Some(((old_key, old_picks), layer)) = slot.as_ref()
        && *old_key == key
        && old_picks.as_ref() == point_picks
    {
        return layer.clone();
    }
    let layer = draw_selection(data, sel, key.edge_picks.as_deref(), key.colours);
    *slot = Some(((key, point_picks.cloned()), layer.clone()));
    layer
}

fn draw_selection(
    data: &UvData,
    sel: &operandi_core::Selection,
    picks: Option<&UvEdgePicks>,
    [fill, selected, partner]: [Color32; 3],
) -> Arc<Layer> {
    if sel.mode == Mode::Polygon {
        let polygons = &data.geometry.polygons;
        let mut f = Fills::default();
        // Geometry is sorted by face ID, even when some polygons are
        // unmapped. Keep polygon order for overlapping selected fills.
        if sel
            .faces
            .len()
            .saturating_mul(polygons.len().max(2).ilog2() as usize)
            < polygons.len()
        {
            let mut ids = sel.faces.to_vec();
            ids.sort_unstable();
            ids.dedup();
            for id in ids {
                if !data.geometry.is_hidden(id)
                    && let Ok(i) = polygons.binary_search_by_key(&id, |p| p.0)
                {
                    f.polygon(&polygons[i].2, fill);
                }
            }
        } else {
            let faces: std::collections::HashSet<u32> = sel.faces.iter().copied().collect();
            for (id, _, q) in data.geometry.shown() {
                if faces.contains(id) {
                    f.polygon(q, fill);
                }
            }
        }
        return f.finish_dots();
    }
    let points = if sel.mode == Mode::Vertex {
        data.point_copies()
    } else {
        &[]
    };
    let mut s = Segments::default();
    selection_marks(&data.geometry, points, sel, picks, |mark, paired| {
        let colour = if paired { partner } else { selected };
        match mark {
            UvMark::Point(p) => s.dot(p, SELECTED_POINT_RADIUS, colour),
            UvMark::Edge((a, b)) => s.line(a, b, SELECTED_EDGE_WIDTH, colour),
        }
    });
    s.finish()
}
