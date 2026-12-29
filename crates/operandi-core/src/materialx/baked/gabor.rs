//! Gabor Noise as a repeating tile.
//!
//! The noise is a sum of kernels strewn over square cells, each cell's by
//! the hash of its place, and a kernel reaches one cell at most. Take a
//! cell's random numbers from its place modulo a period and the noise
//! repeats after that many cells, without a seam. The cells round the
//! pattern's origin keep their own numbers, so for half a period each way
//! (all but the last cell) the tile is the pattern itself.
//!
//! This is the look of `Pattern::value`, the viewport's. Renders use
//! Cycles' own Gabor Texture with other random numbers and another height,
//! so they match neither in detail nor in how dark the specks are.
use super::{Baker, Digest, Unbaked, number};
use crate::bake::for_each_pixel;
use crate::procedural::{
    GABOR_FREQUENCY, GABOR_SCALE, GABOR_SPECK, Pattern, gabor_at, gabor_shift, smoothstep,
};
use crate::shader_eval::{Expr, PatternLookup};
use crate::texture_locator::Tiling;

/// Pixels across one wave of the noise. The specks follow its size, not its
/// sign, so they come twice a wave, with edges a pixel or two wide at this.
const PIXELS_PER_WAVE: f64 = 32.;
/// Fewest pixels per wave: four to a speck, the least that keeps lines
/// apart when read between pixels.
const MIN_PIXELS_PER_WAVE: f64 = 8.;
/// Fewest pixels across a cell: a kernel's own round shape, about half a
/// cell wide, for the lowest frequencies.
const PIXELS_PER_CELL: f64 = 32.;
/// Cells before the tile repeats: at least enough that it isn't one motif
/// over and over, at most what gives a picture its even spread of specks.
const PERIODS: (u32, u32) = (8, 64);
/// The largest tile, for fine noise.
pub(super) const MAX_TILE: u32 = 4096;

const KIND: &str = "Gabor Noise";

/// The tile's cells and pixels a side for noise of `waves` per cell in a
/// picture meant to be `size`; `None` when its lines are too fine for the
/// largest tile.
pub(super) fn tile_size(waves: f64, size: u32) -> Option<(u32, u32)> {
    let waves = waves.abs();
    let cell = (waves * PIXELS_PER_WAVE).max(PIXELS_PER_CELL);
    let (few, many) = PERIODS;
    let fits = (f64::from(size) / cell) as u32;
    if fits >= few {
        return Some((fits.min(many), size));
    }
    let largest = f64::from(MAX_TILE.max(size));
    let wanted = (f64::from(few) * cell).ceil().min(largest);
    let sharp = wanted / f64::from(few) >= (waves * MIN_PIXELS_PER_WAVE).max(PIXELS_PER_CELL / 2.);
    sharp.then_some((few, wanted as u32))
}

/// The tile's value at `[s, t]` (it repeats each whole number):
/// `Pattern::value` of the same settings at `[s, t]` × `period` cells,
/// wrapped.
pub(super) fn tile_value(pattern: &Pattern, period: u32, [s, t]: [f64; 2]) -> f64 {
    let Pattern::Gabor {
        orientation,
        frequency,
        bandwidth,
        random_offset,
        ..
    } = pattern
    else {
        return pattern.value(2, [s, t, 0.]);
    };
    let n = f64::from(period);
    let shift = gabor_shift(*random_offset);
    let first = shift.map(|v| v.floor() - (n / 2.).floor());
    let wrap =
        |cell: [f64; 2]| [0, 1].map(|k: usize| first[k] + (cell[k] - first[k]).rem_euclid(n));
    let at = [s * n + shift[0], t * n + shift[1]];
    let g = gabor_at(at, *orientation, *frequency, *bandwidth, wrap);
    1. - smoothstep(GABOR_SPECK.0, GABOR_SPECK.1, g.abs())
}

impl Baker<'_> {
    pub(super) fn gabor(&mut self, l: &PatternLookup) -> Result<Option<Expr>, Unbaked> {
        let Pattern::Gabor {
            orientation,
            frequency,
            bandwidth,
            random_offset,
            ..
        } = &l.pattern
        else {
            return Ok(None);
        };
        let Some((period, size)) = tile_size(frequency * GABOR_FREQUENCY, self.store.size) else {
            return Err(format!(
                "Gabor Noise at frequency {frequency} has lines too fine for a picture"
            ));
        };
        let mut d = Digest::new(KIND);
        for v in [orientation, frequency, bandwidth, random_offset] {
            d.number(*v);
        }
        d.word(u64::from(period));
        d.word(u64::from(size));
        let id = match self.store.found(KIND, d, size) {
            Some(id) => id,
            None => {
                let made = self
                    .store
                    .made(KIND, d, size, || pixels(&l.pattern, period, size));
                match made? {
                    Some(id) => id,
                    None => return Ok(None),
                }
            }
        };
        let repeat = GABOR_SCALE / f64::from(period);
        let vector = Expr::Planar {
            of: Box::new(self.value(&l.vector)),
            axis: l.axis,
            centre: 0.,
            repeat: [repeat; 2],
            mirror: 0,
        };
        Ok(Some(number(id, vector, Tiling::Repeat)))
    }
}

fn pixels(pattern: &Pattern, period: u32, size: u32) -> Vec<f32> {
    let side = size as usize;
    let mut out = vec![0f32; side * side];
    for_each_pixel(&mut out, |i, v| {
        let at = |k: usize| (k as f64 + 0.5) / f64::from(size);
        *v = tile_value(pattern, period, [at(i % side), 1. - at(i / side)]) as f32;
    });
    out
}
