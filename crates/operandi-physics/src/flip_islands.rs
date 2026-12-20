//! Separate liquid in separate boxes (stage 10), with the boxes of
//! `smoke_islands.rs`: two pools, or drops flung far from the rest, are
//! each stepped in a box of their own when the air between them is worth
//! saving. The pressure in the air is zero, so liquid in separate boxes
//! has nothing to tell the rest and the split changes no physics. Boxes
//! keep the same air around them as one box would, and liquid that comes
//! nearer than that shares a box.
//!
//! A narrow band holds the volume of the whole domain, so it keeps one
//! box.

use crate::flip::FlipFrame;
use crate::flip_grid::cell_of;
use crate::smoke_advect::Dims;
use crate::smoke_islands::Busy;
use crate::smoke_window::Window;

/// Voxels of air a split must save for each particle before it is worth
/// it. Cutting the particles apart and stepping small boxes one by one
/// costs time too: measured, two boxes that saved only a few voxels per
/// particle were a fifth slower than one.
const WORTH_SPLITTING: usize = 4;

/// The boxes a step works in, with `reach` voxels of air around the liquid
/// in each: one around all of it, or one per separate piece when that
/// saves enough air ([`WORTH_SPLITTING`]). Never split under a narrow band
/// (`narrow`). None without any liquid.
pub(crate) fn boxes(d: &Dims, particles: &FlipFrame, narrow: bool, reach: usize) -> Vec<Window> {
    let mut busy = Busy::default();
    for p in &particles.positions {
        busy.add(d.ijk(cell_of(d, *p)));
    }
    for c in &particles.interior {
        busy.add(d.ijk(c.cell as usize));
    }
    let Some((lo, hi)) = busy.range() else {
        return Vec::new();
    };
    let one = Window::around(d, lo, hi, reach);
    if !narrow {
        let pieces = busy.windows(d, reach);
        let cells: usize = pieces.iter().map(Window::cells).sum();
        if one.cells().saturating_sub(cells) > WORTH_SPLITTING * particles.len() {
            return pieces;
        }
    }
    vec![one]
}

/// Which particles each box holds, in their order. Every particle is in
/// one box.
pub(crate) fn members(d: &Dims, particles: &FlipFrame, boxes: &[Window]) -> Vec<Vec<usize>> {
    let mut members = vec![Vec::new(); boxes.len()];
    // Neighbours in the list are mostly in the same box.
    let mut last = 0;
    for (i, p) in particles.positions.iter().enumerate() {
        let at = d.ijk(cell_of(d, *p));
        if !boxes[last].holds(at) {
            last = boxes.iter().position(|w| w.holds(at)).unwrap_or(last);
        }
        members[last].push(i);
    }
    members
}

/// One liquid again from the boxes' parts, its particles in the order of
/// their ids (the order they have without boxes).
pub(crate) fn rejoin(parts: Vec<FlipFrame>) -> Option<FlipFrame> {
    let all = parts.into_iter().reduce(|mut all, part| {
        all.next_id = part.next_id;
        all.append(part);
        all
    })?;
    let mut order: Vec<usize> = (0..all.len()).collect();
    order.sort_unstable_by_key(|&i| all.ids[i]);
    Some(all.part(&order))
}
