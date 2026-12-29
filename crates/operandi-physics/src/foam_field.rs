//! Foam on a water surface that lasts: made where a solver says (a
//! breaking crest, fast or churning water), carried along by the water's
//! surface velocity and fading with a half-life.
//!
//! Shared by every water surface solver (the ocean, shallow water): each
//! feeds it its own source. A 2D grid of cells in the XZ plane, the foam
//! held at each cell's centre, 0 to 1. Semi-Lagrangian advection (Stam
//! 1999), so any time step is stable. Own design.

use serde::{Deserialize, Serialize};

/// Where a foam grid lies.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FoamGrid {
    /// World X and Z of the corner of cell (0, 0), m.
    pub origin: [f32; 2],
    /// Cell size, m.
    pub cell: f32,
    pub nx: usize,
    pub nz: usize,
}

impl FoamGrid {
    pub fn len(&self) -> usize {
        self.nx * self.nz
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// World X and Z of cell `(i, k)`'s centre.
    pub fn centre(&self, i: usize, k: usize) -> [f32; 2] {
        [
            self.origin[0] + (i as f32 + 0.5) * self.cell,
            self.origin[1] + (k as f32 + 0.5) * self.cell,
        ]
    }
}

/// How foam fades and moves.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FoamSettings {
    /// Seconds for foam to fade to half.
    pub half_life: f32,
    /// How much of the source a second becomes foam (1: a source of 1
    /// fills a cell in a second).
    pub gain: f32,
    /// Wrap at the grid's sides (a tiling ocean); otherwise foam carried
    /// past a side is gone and none comes in.
    pub wrap: bool,
}

impl Default for FoamSettings {
    fn default() -> FoamSettings {
        FoamSettings {
            half_life: 2.0,
            gain: 4.0,
            wrap: false,
        }
    }
}

/// The foam on one grid.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FoamField {
    pub grid: FoamGrid,
    /// Per cell, `i + k * nx`, 0 to 1.
    pub foam: Vec<f32>,
}

/// One step's inputs, each per cell (`i + k * nx`).
pub struct FoamStep<'a> {
    /// Seconds.
    pub dt: f32,
    /// How strongly each cell makes foam now, 0 and up (1 is a full
    /// source).
    pub source: &'a [f32],
    /// The surface velocity at each cell's centre, X and Z, m/s.
    pub velocity: &'a [[f32; 2]],
    /// Cells without water hold no foam (`false`); all wet when `None`.
    pub wet: Option<&'a [bool]>,
}

impl FoamField {
    pub fn new(grid: FoamGrid) -> FoamField {
        FoamField {
            foam: vec![0.0; grid.len()],
            grid,
        }
    }

    /// Moves the foam on by one step: carried, faded, then fed.
    pub fn step(&mut self, s: &FoamSettings, step: &FoamStep<'_>) {
        let g = self.grid;
        let n = g.len();
        if n == 0 || step.dt <= 0.0 {
            return;
        }
        let fade = if s.half_life > 0.0 {
            (0.5f32).powf(step.dt / s.half_life)
        } else {
            0.0
        };
        let mut next = vec![0.0f32; n];
        for k in 0..g.nz {
            for i in 0..g.nx {
                let c = i + k * g.nx;
                if step.wet.is_some_and(|w| !w[c]) {
                    continue;
                }
                let v = step.velocity.get(c).copied().unwrap_or([0.0; 2]);
                // Back along the flow, in cells.
                let x = i as f32 - v[0] * step.dt / g.cell;
                let z = k as f32 - v[1] * step.dt / g.cell;
                let carried = self.at(x, z, s.wrap);
                let fed = step.source.get(c).copied().unwrap_or(0.0).max(0.0) * s.gain * step.dt;
                next[c] = (carried * fade + fed).clamp(0.0, 1.0);
            }
        }
        self.foam = next;
    }

    /// The foam at a world point, blended between cell centres; 0 outside.
    pub fn sample(&self, x: f32, z: f32, wrap: bool) -> f32 {
        let g = self.grid;
        if g.is_empty() {
            return 0.0;
        }
        self.at(
            (x - g.origin[0]) / g.cell - 0.5,
            (z - g.origin[1]) / g.cell - 0.5,
            wrap,
        )
    }

    /// Bilinear at cell coordinates (cell centres at whole numbers).
    fn at(&self, x: f32, z: f32, wrap: bool) -> f32 {
        let g = self.grid;
        let (x0, z0) = (x.floor(), z.floor());
        let (fx, fz) = (x - x0, z - z0);
        let cell = |i: i64, k: i64| -> f32 {
            let (nx, nz) = (g.nx as i64, g.nz as i64);
            let (i, k) = if wrap {
                (i.rem_euclid(nx), k.rem_euclid(nz))
            } else if i < 0 || k < 0 || i >= nx || k >= nz {
                return 0.0;
            } else {
                (i, k)
            };
            self.foam[(i + k * nx) as usize]
        };
        let (i, k) = (x0 as i64, z0 as i64);
        let a = cell(i, k) * (1.0 - fx) + cell(i + 1, k) * fx;
        let b = cell(i, k + 1) * (1.0 - fx) + cell(i + 1, k + 1) * fx;
        a * (1.0 - fz) + b * fz
    }
}
