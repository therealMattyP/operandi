//! What Loop Slice leaves selected (spec selection-after-slicing-2027-01-01,
//! SAS-01..12): with Select New Polygon on, every new point, the new loops
//! and every piece of the cut polygons are added to what was selected, each
//! in its own mode's list, so a switch of mode shows them. Off, nothing new
//! is selected and what was cut drops out.
use super::slice::{FacesAfter, LoopSlice, LoopSliceCut, keep_valid_selection};
use crate::topology::edge_key;
use crate::{Mode, Result, Scene};
use std::collections::BTreeSet;

/// Puts the sliced mesh in the scene and selects what the slice made.
pub(super) fn publish(scene: &mut Scene, o: &LoopSlice, made: LoopSliceCut) -> Result<()> {
    let item = scene.active_mut().ok_or("Select a mesh")?;
    let old_points = item.mesh.vertices.len() as u32;
    let edges = new_loop_edges(o, &made, old_points);
    let points = old_points..made.mesh.vertices.len() as u32;
    item.mesh = made.mesh.into();
    if let Some(after) = &made.faces_after {
        scene.selection.faces = renumbered(&scene.selection.faces, after).into();
    }
    // An old edge the cut split is gone from the mesh, and from here (SAS-06).
    keep_valid_selection(scene);
    let s = &mut scene.selection;
    if o.select_new && !edges.is_empty() && matches!(s.mode, Mode::Edge | Mode::Polygon) {
        s.vertices = added(&s.vertices, points).into();
        s.edges = added(&s.edges, edges).into();
        s.faces = added(&s.faces, made.pieces).into();
    } else if !o.select_new && !s.faces.is_empty() {
        // SAS-12: off, a cut polygon isn't selected any more, not even its
        // first piece, which keeps the polygon's number.
        let cut: BTreeSet<u32> = made.pieces.into_iter().collect();
        s.faces.retain(|f| !cut.contains(f));
    }
    Ok(())
}

/// The selected polygons under the numbers Split's removal gave them.
pub(super) fn renumbered(faces: &[u32], after: &FacesAfter) -> Vec<u32> {
    (faces.iter())
        .filter_map(|&f| after.get(f as usize).copied().flatten())
        .collect()
}

/// The new edges to select: those with both ends new (SAS-04), so the loops
/// and the short pieces between two of them, but not Keep Quads' edge to an
/// old corner (SAS-09). With Split, both sides of every gap and no pieces
/// between (SAS-08, our choice).
fn new_loop_edges(o: &LoopSlice, made: &LoopSliceCut, old_points: u32) -> Vec<(u32, u32)> {
    let is_new = |&(a, b): &(u32, u32)| a >= old_points && b >= old_points;
    if o.split {
        return made.new_edges.iter().copied().filter(is_new).collect();
    }
    let mut edges = BTreeSet::new();
    for &f in &made.pieces {
        let corners = &made.mesh.faces[f as usize].vertices;
        let next = corners.iter().cycle().skip(1);
        edges.extend(corners.iter().zip(next).map(|(&a, &b)| edge_key(a, b)));
    }
    edges.into_iter().filter(is_new).collect()
}

/// `old` in its pick order, then what `new` adds to it.
pub(super) fn added<T: Copy + Ord>(old: &[T], new: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut seen: BTreeSet<T> = old.iter().copied().collect();
    let mut all = old.to_vec();
    all.extend(new.into_iter().filter(|&x| seen.insert(x)));
    all
}

/// The selected polygons with every piece cut from one of them, from
/// `sources`, (new piece, the polygon it came from) in the order of the cuts.
pub(super) fn with_pieces(selected: &[u32], sources: &[(u32, u32)]) -> Vec<u32> {
    let mut seen: BTreeSet<u32> = selected.iter().copied().collect();
    let mut all = selected.to_vec();
    for &(piece, source) in sources {
        if seen.contains(&source) && seen.insert(piece) {
            all.push(piece);
        }
    }
    all
}
