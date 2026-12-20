//! Position-based MPM (stage 8, [`crate::MpmSolver::PositionBased`]):
//! the material laws as constraints on each point's deformation
//! displacement, after Chris Lewin, "A Position-Based Material Point
//! Method" (SIGGRAPH 2024 Talks) and EA SEED's reference implementation
//! (github.com/electronicarts/pbmpm), ported from 2D to 3D and to this
//! crate's materials.
//!
//! A point's deformation displacement is `D = C·dt`, its velocity
//! gradient over one substep. Each iteration of a substep moves `D`
//! toward what the material allows (`constrain`), hands it to the grid
//! and reads it back; once a substep's iterations are done, `settle`
//! folds `D` into the deformation and applies plasticity. Nothing here
//! needs the material's stiffness, so a substep may be as long as the
//! material's motion allows rather than its sound speed.
//!
//! Portions adapted from EA SEED's pbmpm (commit
//! 61749b6c2d2631ed243f86882752ba43196f2de7, `shaders/g2p2g.wgsl`), used
//! under its BSD-3-Clause licence (full text in
//! `LICENSES/BSD-3-Clause-pbmpm.txt`):
//!
//! Copyright (c) 2024 Electronic Arts Inc. All rights reserved.
//!
//! Redistribution and use in source and binary forms, with or without
//! modification, are permitted provided that the following conditions are
//! met:
//!
//! 1. Redistributions of source code must retain the above copyright
//!    notice, this list of conditions and the following disclaimer.
//! 2. Redistributions in binary form must reproduce the above copyright
//!    notice, this list of conditions and the following disclaimer in the
//!    documentation and/or other materials provided with the distribution.
//! 3. Neither the name of Electronic Arts, Inc. ("EA") nor the names of
//!    its contributors may be used to endorse or promote products derived
//!    from this software without specific prior written permission.
//!
//! THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
//! "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
//! LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A
//! PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
//! OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
//! SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED
//! TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR
//! PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF
//! LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING
//! NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
//! SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

use parry3d::math::{Matrix, Vector};

use crate::mpm_material::{Law, svd3, trace};

/// How far one iteration moves a solid's displacement toward its target
/// (over-relaxed, as in the reference).
const ELASTIC_RELAXATION: f32 = 1.5;
/// The same for a liquid's volume.
const LIQUID_RELAXATION: f32 = 1.5;
/// The share of a granular point's symmetric displacement taken off each
/// iteration, which calms grains that would otherwise jitter.
const GRAIN_DAMPING: f32 = 0.01;
/// A liquid's volume ratio stays at least this (a safety clamp).
const MIN_LIQUID_J: f32 = 0.05;
/// A liquid's volume ratio stays at most this.
const MAX_LIQUID_J: f32 = 5.0;
/// Principal stretches stay in here once a substep is folded in, so no
/// point is crushed flat or pulled without bound.
const STRETCH_RANGE: (f32, f32) = (0.1, 1.0e4);
/// Grains squeezed further than this forget the rest. What a substep keeps,
/// the next one pushes back out at once, so grains caught between a moving
/// body and a wall would shoot away at many times the body's speed.
const GRAIN_MIN_STRETCH: f32 = 0.6;
/// Snow's plastic volume ratio stays in here, as with MLS-MPM.
const SNOW_JP_RANGE: (f32, f32) = (0.6, 20.0);
/// The reference's (λ + 2μ)/2μ stand-in in the cone test (its elasticity
/// ratio plus one). The material's own ratio would leave a free-standing
/// column inside the cone in 3D, so it would never slump.
const CONE_SCALE: f32 = 2.0;
/// Smallest principal stretch taken into a logarithm.
const MIN_STRETCH: f32 = 1.0e-6;

/// What a substep's constraints need besides the point.
#[derive(Clone, Copy)]
pub(crate) struct Constants {
    /// The share of a liquid's symmetric displacement viscosity takes off
    /// each iteration.
    pub viscous: f32,
}

impl Constants {
    /// For substep length `dt` on cells `dx` wide: the liquid's viscosity
    /// as the share a substep diffuses across a cell, ν·dt/dx².
    pub fn new(law: &Law, density: f32, dt: f32, dx: f32) -> Constants {
        let nu = law.viscosity() / density.max(f32::EPSILON);
        Constants {
            viscous: (nu * dt / (dx * dx)).clamp(0.0, 1.0),
        }
    }
}

/// The longest substep a material may take, s: what the iterations
/// leave unsolved in a long substep turns into slow creep in grains, lost
/// volume in liquids and, as snow forgets compression beyond a few
/// percent, into packing for good. Provisional, measured with the default
/// iterations on the test scenes (`mpm_pb_tests.rs`) and the speed
/// probe's column: 1/96 s lets a sand pile come to rest and a dropped
/// liquid keep about MLS-MPM's volume; snow needs 1/300 s to keep a
/// column standing.
pub(crate) fn longest_step(law: &Law) -> f32 {
    match law {
        Law::Snow { .. } => SNOW_LONGEST_STEP,
        _ => LONGEST_STEP,
    }
}

const SNOW_LONGEST_STEP: f32 = 1.0 / 300.0;
const LONGEST_STEP: f32 = 1.0 / 96.0;

/// Moves a point's deformation displacement `d` toward what its material
/// allows, with `f` its deformation and `plastic` its plastic number at the
/// substep's start.
pub(crate) fn constrain(law: &Law, k: Constants, f: Matrix, plastic: f32, d: Matrix) -> Matrix {
    match *law {
        Law::Liquid { .. } => {
            // Viscosity takes off part of the symmetric displacement;
            // then a pressure-like αI keeps the volume: we want
            // (1 + tr(D + αI))·J = 1 once the substep is folded in.
            let d = d - (d + d.transpose()) * (0.5 * k.viscous);
            let alpha = (1.0 / plastic - trace(d) - 1.0) / 3.0;
            d + Matrix::from_diagonal(Vector::splat(LIQUID_RELAXATION * alpha))
        }
        Law::Snow { .. } => {
            // Back toward the nearest rotation of where it would be.
            let trial = (Matrix::IDENTITY + d) * f;
            let (u, _, v) = svd3(trial);
            relax_toward(u * v.transpose(), f, d)
        }
        Law::DruckerPrager { .. } => {
            // Grains resist being squeezed but not being pulled apart:
            // the target keeps every stretch at or above rest.
            let trial = (Matrix::IDENTITY + d) * f;
            let (u, s, v) = svd3(trial);
            let s = if plastic == 1.0 {
                s.max(Vector::ONE)
            } else {
                s
            };
            let target = u * Matrix::from_diagonal(s) * v.transpose();
            let d = relax_toward(target, f, d);
            d - (d + d.transpose()) * (0.5 * GRAIN_DAMPING)
        }
    }
}

/// `d` moved toward the displacement that takes `f` to `target`.
fn relax_toward(target: Matrix, f: Matrix, d: Matrix) -> Matrix {
    let wanted = target * f.inverse() - Matrix::IDENTITY;
    d + (wanted - d) * ELASTIC_RELAXATION
}

/// Folds a substep's displacement `d` into a point's deformation and
/// plastic number and applies plasticity; returns both.
pub(crate) fn settle(law: &Law, f: Matrix, plastic: f32, d: Matrix) -> (Matrix, f32) {
    if let Law::Liquid { .. } = *law {
        // det((I + D)F) ≈ (1 + tr D)·det F, which keeps volume better
        // than integrating F.
        let j = (plastic * (1.0 + trace(d))).clamp(MIN_LIQUID_J, MAX_LIQUID_J);
        return (Matrix::IDENTITY, j);
    }
    let (u, s, v) = svd3((Matrix::IDENTITY + d) * f);
    let smallest = match law {
        Law::DruckerPrager { .. } => GRAIN_MIN_STRETCH,
        _ => STRETCH_RANGE.0,
    };
    let s = s.clamp(Vector::splat(smallest), Vector::splat(STRETCH_RANGE.1));
    let (s, plastic) = match *law {
        Law::Snow {
            compression,
            stretch,
            ..
        } => {
            let clamped = s.clamp(
                Vector::splat(1.0 - compression),
                Vector::splat(1.0 + stretch),
            );
            let ratio = (s.x * s.y * s.z) / (clamped.x * clamped.y * clamped.z);
            let jp = (plastic * ratio).clamp(SNOW_JP_RANGE.0, SNOW_JP_RANGE.1);
            (clamped, jp)
        }
        Law::DruckerPrager { .. } => drucker_prager(law, s),
        Law::Liquid { .. } => unreachable!("handled above"),
    };
    (u * Matrix::from_diagonal(s) * v.transpose(), plastic)
}

/// Klár et al.'s Drucker-Prager projection as the reference applies it,
/// in 3D: stretches pulled apart are forgotten (and their volume kept as
/// the plastic number, exp of half the log volume), stretches outside the
/// friction cone go back onto it.
fn drucker_prager(law: &Law, s: Vector) -> (Vector, f32) {
    let Law::DruckerPrager {
        alpha, cohesion, ..
    } = *law
    else {
        return (s, 1.0);
    };
    let e = Vector::new(
        s.x.abs().max(MIN_STRETCH).ln(),
        s.y.abs().max(MIN_STRETCH).ln(),
        s.z.abs().max(MIN_STRETCH).ln(),
    ) - Vector::splat(cohesion);
    let tr = e.x + e.y + e.z;
    if tr >= 0.0 {
        let back = Vector::splat(cohesion);
        return (
            Vector::new(back.x.exp(), back.y.exp(), back.z.exp()),
            (0.5 * tr).exp(),
        );
    }
    let dev = e - Vector::splat(tr / 3.0);
    let dev_len = dev.length();
    let gamma = dev_len + CONE_SCALE * tr * alpha;
    let e = if gamma > 0.0 && dev_len > 0.0 {
        e - dev * (gamma / dev_len)
    } else {
        e
    } + Vector::splat(cohesion);
    (Vector::new(e.x.exp(), e.y.exp(), e.z.exp()), 1.0)
}
