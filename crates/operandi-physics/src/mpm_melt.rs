//! Melting (stage 8): a solid material body whose strength depends on
//! each point's temperature. Hot points lose their shape like a thick
//! liquid, and once they cool they set again in the shape they flowed
//! into (wax, chocolate, metal, butter).
//!
//! Each point carries its temperature as the simulation value
//! [`crate::values::TEMPERATURE`] (kelvin above the ambient air, like smoke's), so rules
//! can read and set it too. Every frame a point takes on some of the
//! temperature of the smoke or fire around it (0, the ambient air, where
//! there is none) and shares heat with the points next to it.
//!
//! The melt is a Maxwell model: the point's solid share `φ` goes from 1
//! below the softening range to 0 above it, and the shape part of its
//! deformation (what the stiffness pulls back) relaxes at the rate
//! `(1 − φ) μ / η`, while a viscosity `(1 − φ) η` resists flow. Its
//! volume stays elastic, so melt keeps its volume. Fully molten, the
//! shape relaxes within a substep and the point is a viscous liquid; once
//! it cools, nothing relaxes and the shape it has is its rest shape.
//!
//! Names and defaults are Operandi's own and *provisional* (PHYS-Q63).

use std::collections::HashMap;

use parry3d::math::{Matrix, Vector};
use serde::{Deserialize, Serialize};

use crate::rule_fields::Fields;

/// How a material body melts: when it softens, how thick it flows, and
/// how fast it takes up and spreads heat.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MpmMelting {
    /// Kelvin above the ambient air: the middle of the softening range,
    /// where a point is half molten.
    pub melting_point: f32,
    /// Kelvin: how wide the softening range is; below it the point is
    /// solid, above it fully molten. 0 melts at once.
    pub softening: f32,
    /// Pa·s: the melt's viscosity (water 0.001, honey 10, wax 0.01).
    pub viscosity: f32,
    /// Per second: how fast a point takes on the temperature of the air,
    /// smoke or fire around it (the ambient air cools it).
    pub heat_exchange: f32,
    /// Per second: how fast neighbouring points even out their
    /// temperatures (about a grid cell apart).
    pub conduction: f32,
}

impl Default for MpmMelting {
    fn default() -> MpmMelting {
        MpmMelting {
            melting_point: 300.0,
            softening: 40.0,
            viscosity: 1.0,
            heat_exchange: 1.0,
            conduction: 2.0,
        }
    }
}

impl MpmMelting {
    /// The solid share of a point at `temperature`: 1 below the softening
    /// range, 0 above it, smooth in between.
    pub fn solid(&self, temperature: f32) -> f32 {
        let half = 0.5 * self.softening;
        if half <= 0.0 {
            return if temperature < self.melting_point {
                1.0
            } else {
                0.0
            };
        }
        let u = ((temperature - (self.melting_point - half)) / self.softening).clamp(0.0, 1.0);
        1.0 - u * u * (3.0 - 2.0 * u)
    }

    pub(crate) fn validate(&self) -> Result<(), &'static str> {
        let all = [
            self.melting_point,
            self.softening,
            self.viscosity,
            self.heat_exchange,
            self.conduction,
        ];
        if all.iter().any(|v| !v.is_finite())
            || self.softening < 0.0
            || self.viscosity < 0.0
            || self.heat_exchange < 0.0
            || self.conduction < 0.0
        {
            return Err(
                "melting: softening, viscosity, heat exchange and conduction are 0 or more",
            );
        }
        Ok(())
    }
}

/// One point's melt for a substep.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Melt {
    /// 0 (molten) to 1 (solid).
    pub solid: f32,
    /// The melt's viscosity, Pa·s.
    pub viscosity: f32,
}

impl Melt {
    /// A solid point: nothing relaxes.
    pub const SOLID: Melt = Melt {
        solid: 1.0,
        viscosity: 0.0,
    };

    pub fn is_solid(&self) -> bool {
        self.solid >= 1.0
    }

    /// The stretches `s` after one substep `dt` of relaxing toward their
    /// volume (`mu`: the material's shear modulus): their geometric mean
    /// keeps the volume, and the shape part shrinks at `(1 − φ) μ / η`.
    pub fn relax(&self, s: Vector, mu: f32, dt: f32) -> Vector {
        if self.is_solid() {
            return s;
        }
        let rate = if self.viscosity > 0.0 {
            (1.0 - self.solid) * mu / self.viscosity
        } else {
            f32::INFINITY
        };
        let keep = (-rate * dt).exp();
        let j = (s.x * s.y * s.z).max(f32::MIN_POSITIVE);
        let mean = j.cbrt();
        Vector::new(
            mean * (s.x / mean).powf(keep),
            mean * (s.y / mean).powf(keep),
            mean * (s.z / mean).powf(keep),
        )
    }

    /// The viscous Kirchhoff stress of the molten share, velocity
    /// gradient `c`, volume ratio `j`.
    pub fn viscous(&self, c: Matrix, j: f32) -> Matrix {
        if self.is_solid() || self.viscosity <= 0.0 {
            return Matrix::ZERO;
        }
        (c + c.transpose()) * ((1.0 - self.solid) * self.viscosity * j)
    }
}

/// Each point's melt from its temperature; empty when the body doesn't
/// melt.
pub(crate) fn melts(
    melting: Option<&MpmMelting>,
    temperature: Option<&[f32]>,
    n: usize,
) -> Vec<Melt> {
    let Some(m) = melting else {
        return Vec::new();
    };
    (0..n)
        .map(|i| Melt {
            solid: m.solid(temperature.and_then(|t| t.get(i)).copied().unwrap_or(0.0)),
            viscosity: m.viscosity,
        })
        .collect()
}

/// One frame of heat for a melting body's points: each takes on some of
/// the temperature around it (`fields`: a warm body it touches, else the
/// hottest smoke or fire), and neighbours about
/// `cell` apart even out. `temperature` is its channel, `positions` the
/// points'.
/// Grid cells: how near a body's surface a point counts as touching it.
/// Material comes to rest up to about a cell from a body (the grid holds
/// it there), so a little more than one.
const TOUCH_CELLS: f32 = 1.5;

pub(crate) fn exchange_heat(
    m: &MpmMelting,
    (positions, temperature): (&[[f32; 3]], &mut [f32]),
    (fields, cell): (&Fields, f32),
    seconds: f32,
) {
    let take = 1.0 - (-m.heat_exchange * seconds).exp();
    if take > 0.0 {
        for (p, t) in positions.iter().zip(temperature.iter_mut()) {
            let air = fields.surroundings(*p, TOUCH_CELLS * cell);
            *t += (air - *t) * take;
        }
    }
    let share = 1.0 - (-m.conduction * seconds).exp();
    if share > 0.0 {
        conduct(positions, temperature, cell, share);
    }
}

/// Moves each point's temperature `share` of the way to the mean of the
/// points around it: a trilinear splat onto a lattice `cell` apart and a
/// read back. Sums go in point order, so the result is the same every time.
fn conduct(positions: &[[f32; 3]], temperature: &mut [f32], cell: f32, share: f32) {
    let corners = |p: &[f32; 3]| {
        let g = p.map(|v| v / cell);
        let base = g.map(|v| v.floor());
        let f = [0, 1, 2].map(|a| g[a] - base[a]);
        let base = base.map(|v| v as i32);
        (0..8).map(move |k| {
            let o = [k & 1, (k >> 1) & 1, (k >> 2) & 1];
            let w: f32 = (0..3)
                .map(|a| if o[a] == 1 { f[a] } else { 1.0 - f[a] })
                .product();
            ([base[0] + o[0], base[1] + o[1], base[2] + o[2]], w)
        })
    };
    let mut nodes: HashMap<[i32; 3], (f32, f32)> = HashMap::new();
    for (p, t) in positions.iter().zip(temperature.iter()) {
        for (at, w) in corners(p) {
            let node = nodes.entry(at).or_insert((0.0, 0.0));
            node.0 += w * t;
            node.1 += w;
        }
    }
    for (p, t) in positions.iter().zip(temperature.iter_mut()) {
        let (mut sum, mut weight) = (0.0, 0.0);
        for (at, w) in corners(p) {
            if let Some((nt, nw)) = nodes.get(&at).filter(|n| n.1 > 0.0) {
                sum += w * nt / nw;
                weight += w;
            }
        }
        if weight > 0.0 {
            *t += (sum / weight - *t) * share;
        }
    }
}
