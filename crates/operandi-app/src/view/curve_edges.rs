//! Curve edges where they show (#1442, CDE-11..14): each edge of a smooth
//! curve is its piece of the drawn curve, for picking and highlighting in
//! Edge mode, so no straight control line is ever picked or lit.
use operandi_core::Mesh;
use operandi_core::curve_edge_pieces::{EdgePiece, edge_pieces};
use std::collections::BTreeMap;

/// The curve pieces of `mesh`'s smooth-curve edges, keyed (low, high), in
/// the mesh's own space; `keep` picks which edges to work out. Edges of
/// plain polylines and polygons are not listed.
pub(crate) fn curve_edge_pieces(
    mesh: &Mesh,
    keep: impl Fn((u32, u32)) -> bool,
) -> BTreeMap<(u32, u32), EdgePiece> {
    let mut out = BTreeMap::new();
    if !mesh.has_polylines() {
        return out;
    }
    for f in (0..mesh.faces.len()).filter(|&f| operandi_core::freeze::is_curve(mesh, f)) {
        let spans: Vec<(u32, u32)> = mesh.element_spans(f).collect();
        if !spans.iter().any(|&(a, b)| keep((a.min(b), a.max(b)))) {
            continue;
        }
        let Some((kind, closed)) = operandi_core::curve_convert::curve_of(mesh, f) else {
            continue;
        };
        let points: Vec<_> = mesh.faces[f]
            .vertices
            .iter()
            .map(|&v| mesh.vertices[v as usize])
            .collect();
        let Some(pieces) = edge_pieces(&points, kind, closed) else {
            continue;
        };
        for (&(a, b), piece) in spans.iter().zip(pieces) {
            let key = (a.min(b), a.max(b));
            if keep(key) {
                out.insert(key, piece);
            }
        }
    }
    out
}

/// A piece as straight segments end to end.
pub(crate) fn piece_segments(points: &[glam::DVec3]) -> Vec<(glam::DVec3, glam::DVec3)> {
    points.windows(2).map(|w| (w[0], w[1])).collect()
}
