//! Ocean foam: where the chop squeezes the surface together (its Jacobian
//! drops below `threshold`) the waves break and foam forms. Foam made now
//! is a function of the time alone; lasting foam, which stays behind a
//! breaking crest and fades, is stepped frame by frame on the largest
//! tile's grid in calm-sea coordinates (the water itself goes round in
//! place under linear waves, so the foam needs no carrying), with the
//! shared `foam_field.rs`.

use serde::{Deserialize, Serialize};

use super::{Ocean, OceanId};
use crate::foam_field::{FoamField, FoamGrid, FoamSettings, FoamStep};

/// How foam forms and lasts.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OceanFoam {
    /// Foam starts where the Jacobian drops below this (1 is a flat sea;
    /// higher: more foam).
    pub threshold: f32,
    /// How far below the threshold the foam is full.
    pub softness: f32,
    /// Seconds lasting foam takes to fade to half; 0: no lasting foam.
    pub half_life: f32,
    /// How fast breaking crests fill the lasting foam (per second).
    pub gain: f32,
}

impl Default for OceanFoam {
    fn default() -> OceanFoam {
        OceanFoam {
            threshold: 0.5,
            softness: 0.4,
            half_life: 3.0,
            gain: 3.0,
        }
    }
}

impl OceanFoam {
    /// Foam the waves make now at a Jacobian, 0 to 1.
    pub fn source(&self, jacobian: f32) -> f32 {
        ((self.threshold - jacobian) / self.softness.max(1e-4)).clamp(0.0, 1.0)
    }

    fn settings(&self) -> FoamSettings {
        FoamSettings {
            half_life: self.half_life,
            gain: self.gain,
            wrap: true,
        }
    }
}

/// An ocean's lasting foam at the end of a frame: its whole state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OceanFoamFrame {
    pub ocean: OceanId,
    pub field: FoamField,
}

impl OceanFoamFrame {
    /// No foam yet, on the ocean's largest tile.
    pub fn new(ocean: &Ocean) -> OceanFoamFrame {
        let d = ocean.desc();
        let n = d.resolution as usize;
        OceanFoamFrame {
            ocean: d.id,
            field: FoamField::new(FoamGrid {
                origin: [0.0, 0.0],
                cell: d.size / n as f32,
                nx: n,
                nz: n,
            }),
        }
    }

    /// Moves the foam on from `from` to `to` seconds, in `steps` steps,
    /// each fed by the waves at its end.
    pub fn advance(&mut self, ocean: &Ocean, from: f32, to: f32, steps: u32) {
        let foam = ocean.desc().foam;
        if foam.half_life <= 0.0 || to <= from {
            return;
        }
        let steps = steps.max(1);
        let dt = (to - from) / steps as f32;
        let grid = self.field.grid;
        let still = vec![[0.0f32; 2]; grid.len()];
        for s in 1..=steps {
            let tile = ocean.tile_at(from + dt * s as f32);
            let source: Vec<f32> = (0..grid.len())
                .map(|c| {
                    let [x, z] = grid.centre(c % grid.nx, c / grid.nx);
                    foam.source(tile.at_rest(x, z).jacobian)
                })
                .collect();
            self.field.step(
                &foam.settings(),
                &FoamStep {
                    dt,
                    source: &source,
                    velocity: &still,
                    wet: None,
                },
            );
        }
    }
}
