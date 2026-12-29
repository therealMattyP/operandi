//! Sand, snow and the other materials meet cloth (`ClothDesc::push_bodies`
//! and `MpmDesc::push_bodies` both on): sand poured on a sheet stays on
//! it, a hammock holds what is poured in, a sheet dragged through a heap
//! pushes the sand along.
//!
//! The material steps before the cloth, so it meets the cloth where the
//! frame before left it, held still (`flip_cloth.rs`'s walls). A point
//! whose move would
//! take it through a triangle stops on its own side, and a point resting
//! on one leans on it, with Coulomb friction (the material's `friction`)
//! along it. Each stop's momentum goes to the triangle's
//! points, for the cloth to take in the same frame (`cloth_grains.rs`).
//! After the cloth has stepped, each point that ended the frame on the
//! other side of the cloth from where it started goes back to its side.
//!
//! Own design. Points in order, stops summed in point order: the same
//! input gives the same bits.

use parry3d::math::Vector;
use rayon::prelude::*;

use super::{MpmRun, MpmWorld, POINTS_PER_TASK, State};
use crate::cloth::{ClothFrame, ClothId};
use crate::flip_cloth::{ClothWalls, Hit};
use crate::mpm::MpmFrame;

/// A point closer to a cloth triangle than this share of the point
/// spacing, moving into it, leans on it (`ClothWalls::touch`).
const TOUCH_BAND: f32 = 0.5;

impl MpmWorld {
    /// Where each cloth was left a frame ago; the stepper hands it over
    /// before each step.
    pub fn see_cloths(&mut self, cloths: &[ClothFrame]) {
        if !self.sheets.is_empty() {
            self.cloths = cloths.to_vec();
        }
    }

    /// Whether `run` meets the cloth.
    pub(super) fn meets(&self, run: &MpmRun) -> bool {
        !self.sheets.is_empty() && run.desc.push_bodies && run.desc.collide
    }

    /// Whether some cloth meets a material.
    pub fn meets_cloth(&self) -> bool {
        self.runs.iter().any(|r| self.meets(r))
    }

    /// The cloth's triangles for a substep, if `run` meets any: where the
    /// cloth was at the frame's start, held still. Moved on along the
    /// cloth's velocities, as liquid meets it, a heap on a sheet followed
    /// the sheet's bounce of the frame before and fed it back, and the
    /// sheet never came to rest.
    ///
    /// Taking turns with the cloth through the frame
    /// (`stepper_slices.rs`), the cloth moves on only a slice's worth, so
    /// it moves on along its velocities, `since` seconds into the slice.
    pub(super) fn cloth_walls(&self, run: &MpmRun, since: f32) -> Option<ClothWalls> {
        if !self.meets(run) || self.cloths.is_empty() {
            return None;
        }
        let dx = run.desc.cell_size;
        let walls = if self.slice == crate::clock::Slice::WHOLE {
            ClothWalls::still(&self.sheets, &self.cloths, dx)
        } else {
            ClothWalls::new(&self.sheets, &self.cloths, since, dx)
        };
        (!walls.is_empty()).then_some(walls)
    }

    /// Stops every point of `s` whose move this substep, from `from`,
    /// went through a cloth triangle, and keeps what the stops did to the
    /// cloth for `take_cloth_grains`.
    pub(super) fn stop_at_cloth(
        &self,
        run: &MpmRun,
        s: &mut State,
        from: &[Vector],
        (walls, dt): (&ClothWalls, f32),
    ) {
        let friction = run.desc.friction;
        // About a point's radius: the points rest this far off the sheet.
        let band = TOUCH_BAND * run.desc.spacing;
        // Every point on its own: all cores; the sums below go in order.
        let hits: Vec<Option<(Hit, Vector)>> = (&mut s.x[..], &mut s.v[..], from)
            .into_par_iter()
            .with_min_len(POINTS_PER_TASK)
            .map(|(x, v, a)| {
                let was = *v;
                (walls.stop_with(*a, (x, v), dt, friction))
                    .or_else(|| walls.touch(*a, (x, v), (dt, band, friction)))
                    .map(|hit| (hit, was))
            })
            .collect();
        // The material on each cloth point this substep: what the cloth
        // carries along with it (`cloth_grains.rs`).
        let mut leaning: std::collections::BTreeMap<(u32, u32), f32> = Default::default();
        let mut flow = self.grain_flow.lock().unwrap_or_else(|e| e.into_inner());
        for (hit, was) in hits.iter().flatten() {
            for (p, w) in hit.points.iter().zip(hit.weights) {
                *leaning.entry((hit.sheet, *p)).or_default() += w * run.mass;
                let at = flow.entry((hit.sheet, *p)).or_insert((Vector::ZERO, 0.0));
                *at = (at.0 + *was * (w * run.mass), at.1 + w * run.mass);
            }
        }
        drop(flow);
        let mut most = self.grain_mass.lock().unwrap_or_else(|e| e.into_inner());
        for (at, m) in leaning {
            let was = most.entry(at).or_default();
            *was = was.max(m);
        }
        drop(most);
        let mut grains = self.grains.lock().unwrap_or_else(|e| e.into_inner());
        for (hit, _) in hits.into_iter().flatten() {
            // What the point lost the cloth gains.
            let push = -hit.change * run.mass;
            for (p, w) in hit.points.iter().zip(hit.weights) {
                grains.push((hit.sheet, *p, push * w));
            }
        }
    }

    /// What the material did to each cloth this frame: per cloth, point
    /// and impulse (N·s), in the order taken.
    pub fn take_cloth_grains(&self) -> Vec<(ClothId, u32, [f32; 3])> {
        let all = std::mem::take(&mut *self.grains.lock().unwrap_or_else(|e| e.into_inner()));
        (all.into_iter())
            .filter_map(|(s, p, v)| Some((self.sheets.get(s as usize)?.cloth, p, v.to_array())))
            .collect()
    }

    /// How much material leant on each cloth point this frame, per cloth
    /// and point, kg: the most in any substep.
    pub fn take_cloth_grain_masses(&self) -> Vec<(ClothId, u32, f32)> {
        let all = std::mem::take(&mut *self.grain_mass.lock().unwrap_or_else(|e| e.into_inner()));
        (all.into_iter())
            .filter_map(|((s, p), m)| Some((self.sheets.get(s as usize)?.cloth, p, m)))
            .collect()
    }

    /// How the material moved where it met each cloth point this frame,
    /// per cloth and point: its mean velocity over the stops there (m/s),
    /// by mass.
    pub fn take_cloth_grain_flow(&self) -> Vec<(ClothId, u32, [f32; 3])> {
        let all = std::mem::take(&mut *self.grain_flow.lock().unwrap_or_else(|e| e.into_inner()));
        (all.into_iter())
            .filter(|(_, (_, m))| *m > 0.0)
            .filter_map(|((s, p), (v, m))| {
                Some((self.sheets.get(s as usize)?.cloth, p, (v / m).to_array()))
            })
            .collect()
    }

    /// The cloth has stepped through the frame from `was` to `now`, after
    /// the material, which met it where it would go on from `was`: each
    /// point that ended up on the other side of the cloth from where it
    /// was at the frame's start (in `start`) goes back to its side.
    pub fn resettle(
        &self,
        state: &mut [MpmFrame],
        start: &[MpmFrame],
        (was, now): (&[ClothFrame], &[ClothFrame]),
    ) {
        for ((run, points), first) in self.runs.iter().zip(state.iter_mut()).zip(start) {
            if !self.meets(run) || first.positions.len() != points.positions.len() {
                continue;
            }
            let dx = run.desc.cell_size;
            let before = ClothWalls::new(&self.sheets, was, 0.0, dx);
            let after = ClothWalls::new(&self.sheets, now, 0.0, dx);
            let from = &first.positions;
            before.resettle(
                &after,
                |i| from.get(i).copied(),
                (&mut points.positions, &mut points.velocities),
            );
        }
    }
}

/// Where the points are before a substep moves them, when they meet
/// cloth.
pub(super) fn from_of(walls: Option<&ClothWalls>, s: &State) -> Option<Vec<Vector>> {
    walls.map(|_| s.x.clone())
}
