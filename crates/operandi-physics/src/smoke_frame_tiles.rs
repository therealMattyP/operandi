//! Smoke frames kept in tiles (physics plan section 12, a finer grid): a
//! domain whose boxes follow the smoke (`smoke_islands.rs`) can be far
//! finer and wider than one dense box holds, as long as the smoke in it
//! stays within the solver's budget. When the box around all of a frame's
//! smoke would hold more than [`MAX_VOXELS`], the frame keeps only the
//! [`FRAME_TILE`]³ tiles with anything in them ([`SmokeFrame::tiles`]), so
//! two plumes at opposite ends of a fine domain cost what they hold, not
//! the air between them.
//!
//! The tiles are the islands' own (`smoke_islands.rs` gathers busy voxels
//! in tiles of the same size), so a tile is kept exactly when a voxel in
//! it holds anything. The result depends only on the smoke: tiles are in
//! voxel order and every voxel belongs to one box at most.

use std::collections::HashMap;

use crate::smoke::{FRAME_TILE, FRAME_TILE_VOXELS, MAX_VOXELS, SmokeFrame, in_tile, tile_order};
use crate::smoke_advect::Dims;
use crate::smoke_world::{SmokeGrid, cell_velocities};

/// Frames whose box holds more voxels than this are kept in tiles.
pub(crate) const DENSE_FRAME_VOXELS: usize = MAX_VOXELS as usize;

/// Fills `frame` (its box already set) with the tiles `near` (each by its
/// near voxel) from `boxes` on the lattice `d`; with the voxels' velocity
/// when `velocity`.
pub(crate) fn fill_tiles(
    frame: &mut SmokeFrame,
    d: &Dims,
    boxes: &[SmokeGrid],
    mut near: Vec<[u32; 3]>,
    velocity: bool,
) {
    near.sort_by_key(|t| tile_order(*t));
    near.dedup();
    let slot: HashMap<[u32; 3], usize> = near.iter().enumerate().map(|(i, t)| (*t, i)).collect();
    let len = near.len() * FRAME_TILE_VOXELS;
    frame.density = vec![0.0; len];
    frame.temperature = vec![0.0; len];
    frame.fuel = vec![0.0; len];
    frame.flame = vec![0.0; len];
    frame.velocity = vec![[0.0; 3]; if velocity { len } else { 0 }];
    for grid in boxes {
        let w = grid.window;
        let centres = velocity.then(|| cell_velocities(&w.dims(d), grid));
        // Voxels come in rows, so most share the tile of the one before.
        let mut last: Option<([u32; 3], Option<usize>)> = None;
        for c in 0..w.cells() {
            let at = [c % w.n[0], (c / w.n[0]) % w.n[1], c / (w.n[0] * w.n[1])];
            let voxel = [0, 1, 2].map(|a| (at[a] + w.lo[a]) as u32);
            let tile = voxel.map(|v| v - v % FRAME_TILE);
            let found = match last {
                Some((t, found)) if t == tile => found,
                _ => slot.get(&tile).copied(),
            };
            last = Some((tile, found));
            let Some(t) = found else {
                continue;
            };
            let i = t * FRAME_TILE_VOXELS + in_tile(voxel);
            frame.density[i] = grid.density[c];
            frame.temperature[i] = grid.temperature[c];
            frame.fuel[i] = grid.fuel[c];
            frame.flame[i] = grid.flame[c];
            if let Some(centres) = &centres {
                frame.velocity[i] = centres[c];
            }
        }
    }
    frame.tiles = near;
}
