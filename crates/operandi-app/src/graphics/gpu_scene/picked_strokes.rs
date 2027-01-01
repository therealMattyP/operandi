//! The selected polygons' outlines, drawn by the graphics card from the wire
//! it already holds.
//!
//! A big mesh's selection used to be a second wire (`ItemGeometry::
//! highlight_strokes`) with every selected polygon's sides, made and sent
//! again whenever the selection changed or a selected polygon moved: one
//! more polygon on half a million drew half a million outlines again.
//! Now each stroke of the wire of a mesh being edited says which of the
//! polygons it stands for are selected (`EdgeVertex::picked`), and the card
//! draws those strokes a second time as the outlines (gpu/picked_wire.rs).
//! A selection change rewrites the changed polygons' strokes, as it does
//! their fill, and a drag moves the outlines with the wire.
//!
//! Smaller meshes, and subdivision drawn as patches, whose wire isn't kept
//! as strokes, still have a list of outlines.
use super::EdgeVertex;
use operandi_core::topology_cache::SideMates;
use std::ops::Range;

/// `EdgeVertex::picked` of a stroke for two polygons, only the second of
/// them selected.
pub const PICKED_ACROSS: u8 = 3;
/// Strokes counted together. The card is sent only blocks with an outline
/// in them, so a few selected polygons don't cost the whole wire a second
/// time.
const BLOCK: usize = 512;
/// Blocks without outlines, between two with some, that are sent all the
/// same, so scattered polygons take few draw calls.
const JOIN: usize = 4;
/// From this many blocks to count again, every core counts a part.
const PARALLEL: usize = 256;

#[cfg(test)]
thread_local! {
    /// Tests: list the outlines, as smaller meshes do, to compare.
    static LISTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
/// Whether a big edited mesh's wire says which strokes are outlines (always,
/// outside tests that ask for the list).
pub(super) fn wanted() -> bool {
    #[cfg(test)]
    return !LISTED.with(std::cell::Cell::get);
    #[cfg(not(test))]
    true
}

/// How many of a wire's strokes are outlines, by block of the wire.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PickedStrokes(Vec<u16>);

impl PickedStrokes {
    pub(super) fn of(strokes: &[EdgeVertex]) -> Self {
        let blocks: Vec<usize> = (0..strokes.len().div_ceil(BLOCK)).collect();
        Self(counted(strokes, &blocks))
    }

    /// Counts again after polygons whose strokes are `ranges`, in order,
    /// changed.
    pub(super) fn recount(
        &mut self,
        strokes: &[EdgeVertex],
        ranges: impl Iterator<Item = Range<usize>>,
    ) {
        let mut blocks: Vec<usize> = ranges
            .filter(|r| !r.is_empty())
            .flat_map(|r| r.start / BLOCK..(r.end - 1) / BLOCK + 1)
            .collect();
        blocks.dedup();
        let counts = counted(strokes, &blocks);
        for (block, count) in blocks.into_iter().zip(counts) {
            self.0[block] = count;
        }
    }

    /// The outlines there are.
    pub fn count(&self) -> u32 {
        self.0.iter().map(|&n| u32::from(n)).sum()
    }

    /// The stretches of the wire's strokes that hold them, in order.
    pub fn runs(&self) -> Vec<Range<u32>> {
        let mut runs: Vec<Range<u32>> = Vec::new();
        for (block, _) in self.0.iter().enumerate().filter(|&(_, &n)| n > 0) {
            let [start, end] = [block, block + 1].map(|b| (b * BLOCK) as u32);
            match runs.last_mut() {
                Some(last) if start - last.end <= (JOIN * BLOCK) as u32 => last.end = end,
                _ => runs.push(start..end),
            }
        }
        runs
    }
}

/// The outlines in each of `blocks`.
fn counted(strokes: &[EdgeVertex], blocks: &[usize]) -> Vec<u16> {
    use rayon::prelude::*;
    let count = |&b: &usize| {
        let block = &strokes[b * BLOCK..strokes.len().min((b + 1) * BLOCK)];
        block.iter().filter(|e| e.picked > 0).count() as u16
    };
    if blocks.len() >= PARALLEL && super::all_cores() {
        blocks.par_iter().map(count).collect()
    } else {
        blocks.iter().map(count).collect()
    }
}

/// `changed` with the polygons across their sides: an edge two polygons
/// share is a stroke of one of them, whichever is selected.
pub(super) fn with_neighbours(
    changed: Vec<usize>,
    mates: &SideMates,
    mesh: &super::Mesh,
) -> Vec<usize> {
    let mut listed = vec![false; mesh.faces.len()];
    for &f in &changed {
        listed[f] = true;
    }
    let mut wider = changed;
    for k in 0..wider.len() {
        let f = wider[k];
        for side in 0..mesh.faces[f].vertices.len() {
            if let Some((g, _)) = mates.of(f, side)
                && !std::mem::replace(&mut listed[g], true)
            {
                wider.push(g);
            }
        }
    }
    wider
}

#[cfg(test)]
#[path = "picked_strokes_tests.rs"]
mod tests;
