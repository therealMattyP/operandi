//! What liquid does to sand, snow and the other materials (both with
//! Push Bodies on; `flip_matter.rs` has the liquid's side): under water
//! a point weighs less by the water it displaces, so sand sinks more
//! slowly than it falls and snow floats, and the water drags it towards
//! its own velocity, so a current washes the top of a heap away.
//!
//! The material steps before the liquid, so it meets the water as it was
//! at the frame's start. A point is under water as deep as the highest
//! water particle in the columns of voxels around it is above it (so the
//! points inside a heap under water are buoyed too, though the water is
//! kept out of the heap); it is dragged towards the velocity of the water
//! around it, or towards rest where none is.
//!
//! A point the water touches gets wet (its `wet` value) and stays so;
//! sand and soil lose that share of their cohesion (`Law::wetted`), so a
//! wave washes a damp sandcastle down while its dry top holds together.
//! The water touching a point is looked for just outside the voxels the
//! point keeps it out of (`Water::touching`): at the point itself there
//! is next to none, so before, no point ever got wet. Inside a heap the
//! water doesn't reach the points, so they stay as damp as they were.
//!
//! Own design, provisional: the drag rate and the soaking time are
//! guesses, a wet point never dries and water doesn't seep into a heap
//! from point to point (only the points the water reaches soak), the water doesn't feel the drag back, and water
//! above a dry heap that a wall holds up would buoy the heap too.

use std::collections::HashMap;

use parry3d::math::Vector;
use rayon::prelude::*;

use super::{MpmRun, MpmWorld, POINTS_PER_TASK, State};
use crate::cloth_liquid::{LiquidField, LiquidOf, Wet};
use crate::flip::FlipFrame;
use crate::flip_matter::REACH;

/// Water's density, kg/m³ (until a liquid has its own).
const WATER_DENSITY: f32 = 1000.0;
/// How far around a point (in voxels, along x and z) the water level is
/// looked for.
const LEVEL_COLUMNS: i32 = 4;
/// How fast water drags a point under it to its own velocity, 1/s.
/// Provisional: sand then settles at about 0.3 m/s.
const WATER_DRAG: f32 = 12.0;

/// How long a point takes to soak through where water covers it all
/// round, seconds. Provisional: wet sand at a wave's edge gives way
/// within moments.
const SOAK_SECONDS: f32 = 0.2;

/// The water the material meets this frame.
#[derive(Default)]
pub(super) struct Water {
    field: LiquidField,
    /// Per liquid, its voxel size and, per column of voxels (x, z), the
    /// highest particle in it.
    tops: Vec<(f32, HashMap<[i32; 2], f32>)>,
    /// The largest voxel of the liquids: how far past the voxels a point
    /// keeps the liquid out of the water touching it is looked for.
    outside: f32,
}

impl Water {
    /// The liquids `of` as their particles are in `flips`.
    fn new(of: &[LiquidOf], flips: &[FlipFrame]) -> Water {
        let tops = (of.iter())
            .filter_map(|l| {
                let frame = flips.iter().find(|f| f.flip == l.flip)?;
                let mut top: HashMap<[i32; 2], f32> = HashMap::new();
                for p in &frame.positions {
                    let key = [(p[0] / l.dx).floor() as i32, (p[2] / l.dx).floor() as i32];
                    let y = top.entry(key).or_insert(f32::NEG_INFINITY);
                    *y = y.max(p[1]);
                }
                Some((l.dx, top))
            })
            .collect();
        let outside = of.iter().map(|l| l.dx).fold(0.0, f32::max);
        Water {
            outside,
            field: LiquidField::of_frames(of, flips),
            tops,
        }
    }

    /// How deep `x` is under water, in `size`s (0 to 1): under the
    /// highest water within [`LEVEL_COLUMNS`] columns, since a lump
    /// pushes the water out of its own columns.
    fn under(&self, x: Vector, size: f32) -> f32 {
        let mut best = 0.0f32;
        let r = LEVEL_COLUMNS;
        for (dx, top) in &self.tops {
            let key = [(x.x / dx).floor() as i32, (x.z / dx).floor() as i32];
            for dk in -r..=r {
                for di in -r..=r {
                    if let Some(&y) = top.get(&[key[0] + di, key[1] + dk]) {
                        best = best.max(((y - x.y) / size.max(1.0e-6) + 0.5).clamp(0.0, 1.0));
                    }
                }
            }
        }
        best
    }

    /// The water touching a point at `x` of a material `spacing` apart:
    /// the wettest just outside the voxels the point keeps the water out
    /// of (`flip_matter.rs`), on each side. So the outer points of a heap
    /// touch the water, the inner ones don't.
    fn touching(&self, x: Vector, spacing: f32) -> Wet {
        let reach = REACH * spacing + self.outside;
        let mut best = self.field.at(x);
        for side in [
            Vector::X,
            Vector::NEG_X,
            Vector::Y,
            Vector::NEG_Y,
            Vector::Z,
            Vector::NEG_Z,
        ] {
            let wet = self.field.at(x + side * reach);
            if wet.share > best.share {
                best = wet;
            }
        }
        best
    }
}

impl MpmWorld {
    /// Where the liquids are as the frame starts; the stepper hands them
    /// over before each step.
    pub fn see_liquids(&mut self, flips: &[FlipFrame]) {
        if !self.liquids.is_empty() {
            self.water = Water::new(&self.liquids, flips);
        }
    }

    /// Whether `run` meets liquid.
    pub(super) fn wets(&self, run: &MpmRun) -> bool {
        !self.liquids.is_empty() && run.desc.push_bodies && run.desc.collide
    }

    /// The water's lift and drag on the points of `s` over `dt`.
    pub(super) fn soak(&self, run: &MpmRun, s: &mut State, dt: f32) {
        if !self.wets(run) || self.water.tops.is_empty() {
            return;
        }
        let d = &run.desc;
        let lighter = WATER_DENSITY / d.density.max(1.0e-6);
        let lift = -self.gravity * d.gravity_scale * (lighter * dt);
        let water = &self.water;
        s.wet.resize(s.x.len(), 0.0);
        let soaks = dt / SOAK_SECONDS;
        // Every point on its own: all cores.
        (&s.x[..], &mut s.v[..], &mut s.wet[..])
            .into_par_iter()
            .with_min_len(POINTS_PER_TASK)
            .for_each(|(x, v, soaked)| {
                let under = water.under(*x, d.spacing);
                if under <= 0.0 {
                    return;
                }
                // Dragged towards the water at the point, or towards rest
                // where little of it is (inside a heap under water).
                let here = water.field.at(*x);
                let rate = WATER_DRAG * under * dt;
                *v += lift * under;
                *v += (here.velocity * here.share - *v) * (rate / (1.0 + rate));
                let wet = water.touching(*x, d.spacing);
                *soaked = (*soaked + wet.share * soaks).min(1.0);
            });
    }
}
