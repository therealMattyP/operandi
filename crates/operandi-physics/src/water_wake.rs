//! Wakes: the small waves floating bodies make as they bob and move, on
//! top of the water they float on (ocean or flat water).
//!
//! A height field over a square of the water (`WakeDesc`), the linear
//! deep-water waves of Tessendorf's iWave ("Interactive Water Surfaces",
//! Game Programming Gems 4, 2004) stepped exactly per wave in Fourier
//! space instead of with his convolution kernel: each wave of number k
//! turns at ω = √(g·k) (h' = 2d·cos(ω·dt)·h − d²·h₋, d the damping over
//! half a step), so every wavelength runs at its own speed whatever the
//! step, and a moving body leaves a V-shaped wake behind it and a bow wave
//! in front. The bodies make the waves by what they push down:
//! each frame the water each body holds under is taken from the field
//! where it went in and given back where it came out.
//!
//! The field is kept as a [`Grid`] (`wake`, `wake_before`,
//! `wake_held`), so a frame resumes from its own grid. The same grid
//! carries the water's whole height there (`water_height`, ocean plus
//! wake), so any world that reads water surfaces sees the wakes too.
//!
//! Own design after the paper's method. The border fades the waves out
//! (a sponge) so they neither bounce back off the edge nor come round the
//! other side (the transform wraps).

use serde::{Deserialize, Serialize};

use crate::ocean::fft::{Complex, Fft};
use crate::setup::Vec3;
use crate::solver_world::{Grid, WATER_HEIGHT};
use crate::values::Values;
use crate::water_surface::WaterSurface;

/// The wake's height, m, per cell.
pub const WAKE: &str = "wake";
/// The wake's height a step before (the wave equation's second state).
const WAKE_BEFORE: &str = "wake_before";
/// How deep the bodies held the water down last frame, m, per cell.
const WAKE_HELD: &str = "wake_held";

/// Cells over which waves fade out at the box's edge.
const SPONGE_CELLS: usize = 8;
/// The most cells a side (a power of two), so a field stays a few MB.
pub const MAX_WAKE_CELLS: u32 = 1024;
/// The fewest cells a side.
const MIN_WAKE_CELLS: u32 = 16;

/// Where the wake is worked out and how it behaves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WakeDesc {
    /// The box's middle, world XZ.
    pub center: [f32; 2],
    /// The square's side, m, at least: it grows to a power of two cells.
    pub size: f32,
    /// A cell's edge, m: the shortest wake wave is two cells long.
    pub cell: f32,
    /// How quickly waves die away, per second.
    pub damping: f32,
    /// Times the waves the bodies make.
    pub strength: f32,
}

impl Default for WakeDesc {
    fn default() -> Self {
        WakeDesc {
            center: [0.0; 2],
            size: 40.0,
            cell: 0.25,
            damping: 0.3,
            strength: 1.0,
        }
    }
}

impl WakeDesc {
    pub(crate) fn validate(&self) -> std::result::Result<(), String> {
        let finite = self.center.iter().all(|v| v.is_finite()) && self.size.is_finite();
        if !finite || self.size <= 0.0 {
            return Err("the wake's square needs a size above 0".into());
        }
        if !(self.cell.is_finite() && self.cell > 0.0) {
            return Err("the wake's cell size is above 0".into());
        }
        if (self.size / self.cell) > MAX_WAKE_CELLS as f32 {
            return Err(format!(
                "the wake has more than {MAX_WAKE_CELLS} cells a side; make its cells larger"
            ));
        }
        if !(self.damping.is_finite() && self.damping >= 0.0) || !self.strength.is_finite() {
            return Err("the wake's damping is 0 or more and its strength a number".into());
        }
        Ok(())
    }

    /// Cells a side: a power of two, for the transform.
    fn side(&self) -> u32 {
        let n = (self.size / self.cell)
            .ceil()
            .clamp(1.0, MAX_WAKE_CELLS as f32) as u32;
        n.next_power_of_two().clamp(MIN_WAKE_CELLS, MAX_WAKE_CELLS)
    }

    /// The empty field: flat, still water.
    pub(crate) fn grid(&self) -> Grid {
        let (nx, nz) = (self.side(), self.side());
        let origin = [
            self.center[0] - nx as f32 * self.cell * 0.5,
            0.0,
            self.center[1] - nz as f32 * self.cell * 0.5,
        ];
        let mut values = Values::default();
        let n = (nx * nz) as usize;
        for name in [WAKE, WAKE_BEFORE, WAKE_HELD, WATER_HEIGHT] {
            values.channel_mut(name, n);
        }
        Grid {
            origin,
            cell: self.cell,
            dims: [nx, 1, nz],
            values,
        }
    }
}

/// The wake's field and what steps it.
#[derive(Clone)]
pub(crate) struct Wake {
    desc: WakeDesc,
    grid: Grid,
    fft: std::sync::Arc<Fft>,
    /// Per cell: 1 inside, falling to 0 at the edge.
    keep: Vec<f32>,
}

impl Wake {
    pub(crate) fn new(desc: &WakeDesc) -> Wake {
        let grid = desc.grid();
        let keep = sponge(&grid);
        Wake {
            desc: desc.clone(),
            fft: std::sync::Arc::new(Fft::new(grid.dims[0] as usize)),
            grid,
            keep,
        }
    }

    /// Takes up a frame's grid again (a resume); a grid of another size is
    /// left out and the field starts flat.
    pub(crate) fn resume(&mut self, grid: &Grid) {
        if grid.dims == self.grid.dims && grid.values.get(WAKE).is_some() {
            self.grid = grid.clone();
        }
    }

    pub(crate) fn grid(&self) -> &Grid {
        &self.grid
    }

    /// The wake's height at world `(x, z)`; 0 outside its box.
    #[cfg(test)]
    pub(crate) fn height(&self, x: f32, z: f32) -> f32 {
        self.grid.sample_xz(WAKE, x, z).unwrap_or(0.0)
    }

    /// Cell centres, world XZ, in cell order.
    pub(crate) fn centres(&self) -> impl Iterator<Item = [f32; 2]> + '_ {
        let [nx, _, nz] = self.grid.dims.map(|d| d as usize);
        let (o, c) = (self.grid.origin, self.grid.cell);
        (0..nz).flat_map(move |k| {
            (0..nx).map(move |i| [o[0] + (i as f32 + 0.5) * c, o[2] + (k as f32 + 0.5) * c])
        })
    }

    /// Adds `volume` m³ of water held down at world `(x, z)` to `held`
    /// (one value a cell), spread over the four nearest cells.
    pub(crate) fn hold(&self, held: &mut [f32], at: Vec3, volume: f32) {
        let g = &self.grid;
        let [nx, _, nz] = g.dims.map(|d| d as usize);
        let fx = (at[0] - g.origin[0]) / g.cell - 0.5;
        let fz = (at[2] - g.origin[2]) / g.cell - 0.5;
        if !(fx >= 0.0 && fz >= 0.0 && fx < (nx - 1) as f32 && fz < (nz - 1) as f32) {
            return;
        }
        let (i, k) = (fx as usize, fz as usize);
        let (tx, tz) = (fx - i as f32, fz - k as f32);
        let depth = volume / (g.cell * g.cell);
        for (di, dk, w) in [
            (0, 0, (1.0 - tx) * (1.0 - tz)),
            (1, 0, tx * (1.0 - tz)),
            (0, 1, (1.0 - tx) * tz),
            (1, 1, tx * tz),
        ] {
            held[(k + dk) * nx + i + di] += depth * w;
        }
    }

    /// Takes `held` as what the bodies hold down already, making no waves
    /// (the start frame).
    pub(crate) fn set_held(&mut self, held: &[f32]) {
        let n = self.grid.len();
        *self.grid.values.channel_mut(WAKE_HELD, n) = held.to_vec();
    }

    /// Steps the field through `seconds`: the water `held` down now
    /// against last frame's goes out of the field (down where a body went
    /// in, up where it came out), then the waves run on.
    pub(crate) fn step(&mut self, held: &[f32], seconds: f32, gravity: f32) {
        let n = self.grid.len();
        let before_held = self.grid.values.get(WAKE_HELD).map(<[f32]>::to_vec);
        let before_held = before_held.unwrap_or_else(|| vec![0.0; n]);
        // The water moves out of the way at once: a change of height, not
        // of speed, so it goes into both states of the wave equation.
        let pushed: Vec<f32> = (0..n)
            .map(|i| (held[i] - before_held[i]) * self.desc.strength)
            .collect();
        for name in [WAKE, WAKE_BEFORE] {
            let h = self.grid.values.channel_mut(name, n);
            for (h, p) in h.iter_mut().zip(&pushed) {
                *h -= p;
            }
        }
        *self.grid.values.channel_mut(WAKE_HELD, n) = held.to_vec();
        self.wave_step(seconds, gravity);
    }

    /// One step of every wave, exactly: h' = 2d·cos(ω·dt)·h − d²·h₋.
    fn wave_step(&mut self, dt: f32, gravity: f32) {
        let n = self.grid.len();
        let h = self
            .grid
            .values
            .get(WAKE)
            .map(<[f32]>::to_vec)
            .unwrap_or_default();
        let before = (self.grid.values.get(WAKE_BEFORE))
            .map(<[f32]>::to_vec)
            .unwrap_or_else(|| vec![0.0; n]);
        let d = (-0.5 * self.desc.damping * dt).exp();
        let turned = self.turn(&h, dt, gravity, d);
        let next: Vec<f32> = (0..n)
            .map(|i| (turned[i] - d * d * before[i]) * self.keep[i])
            .collect();
        *self.grid.values.channel_mut(WAKE_BEFORE, n) = h;
        *self.grid.values.channel_mut(WAKE, n) = next;
    }

    /// `h` with each of its waves times 2d·cos(ω·dt): forward transform
    /// (the inverse of the conjugate; `h` is real), scale, inverse.
    fn turn(&self, h: &[f32], dt: f32, gravity: f32, d: f32) -> Vec<f32> {
        let side = self.grid.dims[0] as usize;
        let mut data: Vec<Complex> = h.iter().map(|&v| [v, 0.0]).collect();
        self.fft.grid(&mut data);
        let unit = std::f32::consts::TAU / (side as f32 * self.grid.cell);
        let number = |j: usize| {
            let j = if j < side / 2 {
                j as f32
            } else {
                j as f32 - side as f32
            };
            j * unit
        };
        for (c, v) in data.iter_mut().enumerate() {
            let (kx, kz) = (number(c % side), number(c / side));
            let omega = (gravity * (kx * kx + kz * kz).sqrt()).sqrt();
            let m = 2.0 * d * (omega * dt).cos();
            // Conjugate (the forward transform) and scale.
            *v = [v[0] * m, -v[1] * m];
        }
        self.fft.grid(&mut data);
        let norm = 1.0 / (side * side) as f32;
        data.iter().map(|v| v[0] * norm).collect()
    }

    /// Writes the water's whole height over the box (`water`'s plus the
    /// wake), for others that read water surfaces.
    pub(crate) fn set_surface(&mut self, water: &dyn WaterSurface) {
        let n = self.grid.len();
        let heights: Vec<f32> = (self.centres())
            .enumerate()
            .map(|(i, [x, z])| {
                let wake = self.grid.values.get(WAKE).map_or(0.0, |w| w[i]);
                water.sample(x, z).map_or(wake, |w| w.height + wake)
            })
            .collect();
        *self.grid.values.channel_mut(WATER_HEIGHT, n) = heights;
    }
}

/// 1 inside, easing to 0 over the last [`SPONGE_CELLS`] at each edge.
fn sponge(grid: &Grid) -> Vec<f32> {
    let [nx, _, nz] = grid.dims.map(|d| d as usize);
    let edge = |i: usize, n: usize| {
        let from = i.min(n - 1 - i) as f32;
        let t = (from / SPONGE_CELLS as f32).min(1.0);
        t * t * (3.0 - 2.0 * t)
    };
    (0..nz)
        .flat_map(|k| (0..nx).map(move |i| edge(i, nx).min(edge(k, nz))))
        .collect()
}
