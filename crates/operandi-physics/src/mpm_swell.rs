//! Material points that swell (`swell`, values.rs, PHYS-Q64). A point's
//! deformation stays against its size as made; the law sees it against
//! the size the point has swollen to, and its stress acts over the
//! swollen volume on the same mass, so a body grows (or shrinks) to the
//! size its points ask for and keeps its mass.
//!
//! A new `swell` is eased in over the frame from the size the last frame
//! reached (`swollen`, which the solver writes), so a jump in the value
//! doesn't strike the body all at once: an elastic block told at once to
//! be 0.7 of its size stored more energy than squeezing it flat takes,
//! and collapsed to a point. A body that swells far steps on a coarser
//! grid, so its points, spread apart, still hold together.

use parry3d::math::Matrix;

use crate::mpm::MpmFrame;
use crate::mpm_material::Law;
use crate::values::{SWELL, SWELL_RANGE, SWOLLEN};

/// The farthest apart, in cells, swollen points may be: as made, points
/// are half a cell apart.
const FAR: f32 = 0.75;

/// Each point's size over one frame, as times its size as made; all
/// empty when no point swells or the material is a liquid, which keeps no
/// shape to swell.
#[derive(Clone, Debug, Default)]
pub(crate) struct Swell {
    from: Vec<f32>,
    to: Vec<f32>,
    now: Vec<f32>,
}

impl Swell {
    /// The sizes `p`'s points start the frame at and are to reach by its
    /// end.
    pub(crate) fn of(p: &MpmFrame, law: &Law) -> Swell {
        let to: Vec<f32> = match p.values.get(SWELL) {
            Some(s) if law.keeps_deformation() => s.iter().map(|&v| held(v)).collect(),
            _ => return Swell::default(),
        };
        let from = match p.values.get(SWOLLEN) {
            Some(s) if s.len() == to.len() => s.iter().map(|&v| held(v)).collect(),
            _ => vec![1.0; to.len()],
        };
        Swell {
            now: from.clone(),
            from,
            to,
        }
    }

    /// Point `i`'s size now.
    pub(crate) fn at(&self, i: usize) -> f32 {
        self.now.get(i).copied().unwrap_or(1.0)
    }

    /// Point `i`'s deformation `f` (against its size as made) as its law
    /// sees it: against the size it has swollen to.
    pub(crate) fn seen(&self, i: usize, f: Matrix) -> Matrix {
        f / self.at(i)
    }

    /// Moves every point's size `t` (0 to 1) of the way through the frame.
    pub(crate) fn ease(&mut self, t: f32) {
        for ((now, from), to) in self.now.iter_mut().zip(&self.from).zip(&self.to) {
            *now = from + (to - from) * t;
        }
    }

    /// How many times the squared speed of a wave through the body at
    /// rest one may run this frame. A swollen point's stress acts over
    /// more volume on the same mass (its size cubed); a shrinking point
    /// is stretched against its new size until the body follows, and the
    /// elastic laws' volume term stiffens with the volume ratio J as
    /// J(2J − 1).
    pub(crate) fn wave_factor(&self) -> f32 {
        (self.from.iter().zip(&self.to)).fold(1.0f32, |most, (&a, &b)| {
            let j = (a / b).powi(3);
            most.max(a.max(b).powi(3) * (j * (2.0 * j - 1.0)).max(1.0))
        })
    }

    /// How many times its cell size as made a body's grid needs this frame,
    /// so that its most swollen points, `spacing` apart as made, stay at
    /// most `FAR` cells apart: farther apart they no longer hold together
    /// and the body falls into slabs.
    pub(crate) fn cell_scale(&self, spacing: f32, cell: f32) -> f32 {
        let most = (self.from.iter().chain(&self.to)).fold(0.0f32, |m, &s| m.max(s));
        (most * spacing / (FAR * cell)).max(1.0)
    }

    /// Records the sizes reached as the points' `swollen`.
    pub(crate) fn write(&self, p: &mut MpmFrame) {
        if !self.to.is_empty() {
            let n = self.to.len();
            p.values.channel_mut(SWOLLEN, n).copy_from_slice(&self.to);
        }
    }
}

/// A `swell` held to `SWELL_RANGE`; 1 when it isn't a number.
fn held(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(SWELL_RANGE.0, SWELL_RANGE.1)
    } else {
        1.0
    }
}
