//! Bad edges: ones more than two polygons share, or whose two polygons face
//! opposite ways (GitHub #3109, BED-30..73). A mesh lists them in its
//! attributes (`extrude_edge_uses`), and `Mesh::validate` accepts no others.
use crate::Mesh;
use crate::topology::edge_key;
use std::collections::{BTreeMap, BTreeSet};

/// BED-71: what to do about polygons that face opposite ways.
pub(crate) const FACING_OPPOSITE_WAYS: &str =
    "the polygons there face opposite ways; use Flip or Align first";

/// The polygons on each bad edge, as `[polygon, from, to]`.
pub(crate) fn uses(mesh: &Mesh) -> impl Iterator<Item = &Vec<[u32; 3]>> {
    let ledger = &mesh.attributes.extrude_edge_uses;
    ledger.values().filter(|uses| !uses.is_empty())
}

/// The bad edges that end at one of `points`, and the polygons on each.
pub(crate) fn at_points<'a>(
    mesh: &'a Mesh,
    points: &BTreeSet<u32>,
) -> BTreeMap<(u32, u32), &'a [[u32; 3]]> {
    uses(mesh)
        .filter(|uses| points.contains(&uses[0][1]) || points.contains(&uses[0][2]))
        .map(|uses| (edge_key(uses[0][1], uses[0][2]), &uses[..]))
        .collect()
}
