//! Refresh a small edit on a fully mapped mesh while its face list is shared.
//! Fresh map versions can change the seam classification even on the same
//! topology. Fall back to the full builder whenever wire ranges change.
use super::{UvGeometry, uv_positions_match};
use glam::DVec2;
use operandi_core::{Mesh, topology::edge_key};
use std::{collections::BTreeSet, ops::Range};

/// Segment ranges whose endpoints changed without changing the edge layout.
#[derive(Default)]
pub(super) struct WireChanges {
    pub wire: Vec<Range<usize>>,
    pub seams: Vec<Range<usize>>,
    pub borders: Vec<Range<usize>>,
}

/// A large selection is cheaper to rebuild in one pass than to visit edge
/// neighbourhoods individually. Limit the sparse path to one face in 64.
const SPARSE_FRACTION: usize = 64;

pub(super) fn bounds(corners: &[DVec2]) -> (DVec2, DVec2) {
    corners
        .iter()
        .fold((DVec2::MAX, DVec2::MIN), |(lo, hi), p| {
            (lo.min(*p), hi.max(*p))
        })
}

impl UvGeometry {
    /// A failed patch may have written some rows. The caller exclusively
    /// owns this entry and replaces it with a full rebuild on failure.
    pub(super) fn patch_rows(
        &mut self,
        mesh: &Mesh,
        map: &str,
        face_bounds: &mut [(DVec2, DVec2)],
        known_faces: Option<Vec<usize>>,
    ) -> Option<WireChanges> {
        let rows = mesh.uv_maps.get(map)?;
        // With every polygon mapped, row and geometry indices coincide.
        if self.polygons.len() != mesh.faces.len() || rows.len() != self.polygons.len() {
            return None;
        }
        let limit = (rows.len() / SPARSE_FRACTION).max(1);
        let dirty = if let Some(faces) = known_faces {
            if faces.len() > limit {
                return None;
            }
            faces
        } else {
            let mut dirty = Vec::new();
            for (face, (row, (_, _, uv))) in rows.iter().zip(&self.polygons).enumerate() {
                if row.len() != uv.len() {
                    return None;
                }
                if row.iter().zip(uv).any(|(p, q)| {
                    p.is_none_or(|p| {
                        p.to_array().map(f64::to_bits) != q.to_array().map(f64::to_bits)
                    })
                }) {
                    if dirty.len() == limit {
                        return None;
                    }
                    dirty.push(face);
                }
            }
            dirty
        };
        let mut changes = WireChanges::default();
        if dirty.is_empty() {
            return Some(changes);
        }
        let mut edges = BTreeSet::new();
        for face in dirty {
            let (_, vertices, corners) = &mut self.polygons[face];
            for (dest, src) in corners.iter_mut().zip(&rows[face]) {
                *dest = (*src)?;
            }
            face_bounds[face] = bounds(corners);
            for (&a, &b) in vertices.iter().zip(vertices.iter().cycle().skip(1)) {
                edges.insert(edge_key(a, b));
            }
        }
        let neighbours = mesh.point_faces();
        // High-valence poles and large n-gons can make a neighbourhood
        // search quadratic. Stop once it would read a full wire's worth.
        let mut remaining = self.wire.len();
        for edge in edges {
            self.patch_edge(edge, neighbours.of(edge.0), &mut remaining, &mut changes)?;
        }
        Some(changes)
    }

    fn patch_edge(
        &mut self,
        edge: (u32, u32),
        faces: &[u32],
        remaining: &mut usize,
        changes: &mut WireChanges,
    ) -> Option<()> {
        // The full builder stably sorts polygon sides. Visit users in the
        // same polygon order, including on non-manifold edges.
        let mut uses = Vec::new();
        for group in faces.chunk_by(|a, b| a == b) {
            let (_, points, uv) = self.polygons.get(group[0] as usize)?;
            let shown = !self.is_hidden(group[0]);
            *remaining = remaining.checked_sub(points.len())?;
            for i in 0..points.len() {
                let j = (i + 1) % points.len();
                let (a, b) = (points[i], points[j]);
                if edge_key(a, b) == edge {
                    uses.push(if a < b {
                        (uv[i], uv[j], shown)
                    } else {
                        (uv[j], uv[i], shown)
                    });
                }
            }
        }
        let first = *uses.first()?;
        let seam = uses
            .iter()
            .any(|u| !uv_positions_match(u.0, first.0) || !uv_positions_match(u.1, first.1));
        let border = uses.len() == 1;
        // What only hidden polygons have isn't in the lists.
        let uses: Vec<_> = uses.iter().filter(|u| u.2).map(|u| (u.0, u.1)).collect();
        let Some(&first) = uses.first() else {
            return Some(());
        };
        let seam_index = self.seam_starts.binary_search_by_key(&edge, |s| s.0).ok();
        if seam != seam_index.is_some() {
            return None;
        }
        let border_index = self.border_starts.binary_search_by_key(&edge, |s| s.0).ok();
        if border != border_index.is_some() {
            return None;
        }
        if let Some(i) = border_index {
            let offset = self.border_starts[i].1;
            changes.borders.push(offset..offset + 1);
            self.borders[offset] = first;
        }
        let i = self.wire_starts.binary_search_by_key(&edge, |s| s.0).ok()?;
        let start = self.wire_starts[i].1;
        if let Some(i) = seam_index {
            let offset = self.seam_starts[i].1;
            changes.seams.push(offset..offset + uses.len());
            changes.wire.push(start..start + uses.len());
            self.seams[offset..offset + uses.len()].copy_from_slice(&uses);
            self.wire[start..start + uses.len()].copy_from_slice(&uses);
        } else {
            changes.wire.push(start..start + 1);
            self.wire[start] = first;
        }
        Some(())
    }
}
