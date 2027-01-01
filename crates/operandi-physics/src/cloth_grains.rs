//! What sand, snow and the other materials do to cloth that pushes bodies
//! (`mpm_cloth.rs` has the material's side).
//!
//! The material steps first and hands over, per cloth point, the momentum
//! its points lost stopping at the cloth. The cloth takes it spread over
//! its substeps. The two take turns slice by slice through the frame
//! (`stepper_slices.rs`), so "the frame" below is one slice of it. Taken
//! on the cloth's own mass, a frame's weight of a heap on a light sheet
//! moved the sheet far more than the heap would move, and the next frame
//! the sheet sprang back through it. So the point is laden for the frame
//! with the mass that impulse would hold up against gravity (at least
//! `LEAST_FALL`): the springs then move the sheet and its load together,
//! a heap at rest weighs on it as much as it should, and no push moves a
//! point faster than the material that gave it. Gravity on a laden point
//! leaves out what the push's share along gravity holds up, since the
//! impulse already carries that weight.
//!
//! Where the material says how much of it leant on a point (and another
//! cloth how much of it hit there), the point is laden with that mass
//! instead: a fast blow then moves it as two masses that meet would,
//! where the load a push would hold up was far more than the mass behind
//! it, and a sheet dropped on resting sand fell through the bed.
//!
//! The material stops at the cloth as it was at the slice's start, so a
//! point it meets keeps meeting it, substep after substep: what a push
//! does beyond holding up the point's load moves the laden point no faster
//! than the fastest stop the material made there.
//!
//! Own design, provisional: the material meets the cloth where it was at
//! the slice's start.
//! XPBD cloth (one projection per spring and substep) gives under a point
//! laden far beyond its neighbours: a heap many times the sheet's weight
//! stays on it but keeps it shaking; VBD cloth comes to rest.

use parry3d::math::Vector;
use std::sync::Mutex;

use super::ClothRun;
use crate::cloth::ClothId;

/// A push on one cloth point: the cloth, the point, the impulse (N·s).
pub(crate) type PointPush = (ClothId, u32, [f32; 3]);
/// How much mass (kg) leant on one point of one cloth.
pub(crate) type PointMass = (ClothId, u32, f32);

/// Below this (m/s²) the load is counted as if gravity were this strong,
/// so that without gravity a push still meets a mass.
const LEAST_FALL: f32 = 1.0;
/// Shorter than this an impulse counts as none, N·s.
const TINY: f32 = 1.0e-12;

/// The material's push on one cloth this frame, per point.
pub(super) struct Grains {
    push: Vec<Vector>,
    /// The mass the push would hold up for a frame, kg: the point is
    /// laden with it.
    pub load: Vec<f32>,
    /// The mass whose weight is in the push, kg: all of the load for a
    /// push down (a heap's, which shakes sideways too), none for a push
    /// from below (a cloth lifting another).
    weight: Vec<f32>,
}

impl Grains {
    /// The pushes on cloth `id` with `n` points, from material in `all`
    /// and from other cloths in `cloths`; `None` when there is none.
    /// `flow`: how the material moved where it met each point (m/s);
    /// `own`, `moving`: the cloth's own point masses (kg) and velocities.
    /// `gravity`: on the cloth, `frame_seconds`: the frame's length.
    pub fn of(
        (all, cloths): (&[PointPush], &[PointPush]),
        (sand, others): (&[PointMass], &[PointMass]),
        flow: &[PointPush],
        (own, moving): (&[f32], &[[f32; 3]]),
        (id, n): (ClothId, usize),
        fall: Vector,
        frame_seconds: f32,
    ) -> Option<Grains> {
        let mut push = vec![Vector::ZERO; n];
        let mut any = false;
        for (cloth, p, v) in all {
            if *cloth == id && (*p as usize) < n {
                push[*p as usize] += Vector::from_array(*v);
                any = true;
            }
        }
        // Another cloth's push is only the share of the hit that cloth
        // didn't take itself (`cloth_cloth.rs`). The point takes it with
        // the mass that leant on it as its load (`others`): a heavy body's
        // push taken on a light sheet's own mass, a frame late, threw the
        // sheet up into the body and blew both apart (#2530).
        let mut hit = vec![Vector::ZERO; n];
        for (cloth, p, v) in cloths {
            if *cloth == id && (*p as usize) < n {
                hit[*p as usize] += Vector::from_array(*v);
                any = true;
            }
        }
        if !any {
            return None;
        }
        let mine = |all: &[PointMass]| {
            let mut on = vec![0.0f32; n];
            for (cloth, p, m) in all {
                if *cloth == id && (*p as usize) < n {
                    on[*p as usize] += m.max(0.0);
                }
            }
            on
        };
        let (grit, mut cloth) = (mine(sand), mine(others));
        // Between cloths about as heavy as each other the shared contact
        // (`share_contacts`) settles the whole meeting, and the push on top
        // of it only added energy: two soft balls dropped on each other
        // crumpled. It counts from a cloth heavier than this one, in full
        // from twice as heavy, whose weight the contact alone doesn't
        // bring across (a heavy box in a light hammock, #2530).
        for ((h, kg), own) in hit.iter_mut().zip(&mut cloth).zip(own) {
            if *own > 0.0 {
                let share = ((*kg - own) / own).clamp(0.0, 1.0);
                *h *= share;
                *kg *= share;
            }
        }
        let leant: Vec<f32> = grit.iter().zip(&cloth).map(|(a, b)| a + b).collect();
        // The pushing cloth has already taken its own speed to the
        // point's; carrying that cloth's mass, the point moves with it, so
        // of the hit it takes only its own mass's share. Taken whole, both
        // swapped speeds every slice and a hammock under a heavy box shook
        // at 1 m/s and more (#2530).
        for ((h, kg), own) in hit.iter_mut().zip(&cloth).zip(own) {
            if *kg > 0.0 && *own > 0.0 {
                *h *= own / (own + kg);
            }
        }
        let per_kg = fall.length().max(LEAST_FALL) * frame_seconds.max(TINY);
        let down = fall.normalize_or_zero();
        // Where the material says how much of it leant on the point, the
        // point carries that: what a push would hold up is far more than
        // the mass behind a fast blow, and a sheet dropped on resting sand
        // was slowed so little it fell through the bed.
        let known = |i: usize| (leant[i] > 0.0).then_some(leant[i]);
        let load: Vec<f32> = (push.iter().enumerate())
            .map(|(i, j)| known(i).unwrap_or(j.length() / per_kg))
            .collect();
        // Only the push's share along gravity holds the load up. Counted
        // whole, a push across a sloping sheet lifted it as well (`apply`
        // takes gravity off the weight), which shook a hammock under a heap
        // apart once the push came every slice (`stepper_slices.rs`).
        let weight: Vec<f32> = (push.iter().zip(&hit).enumerate())
            .map(|(i, (j, h))| {
                let held = |j: &Vector| match down == Vector::ZERO {
                    true => j.length() / per_kg,
                    false => j.dot(down).max(0.0) / per_kg,
                };
                // Material at the point bears its own weight, wherever it
                // is: gravity on it is left out. Another cloth only as far
                // as the push and its hit hold it up, and no more than
                // leant on it: left out whole, a sheet on a soft ball
                // floated off it; counted past its mass, the rest of a
                // heavy box's hit was taken as weight (#2530).
                match known(i) {
                    None => held(j),
                    Some(_) => grit[i] + (held(j) + held(h)).min(cloth[i]),
                }
            })
            .collect();
        let mut met = vec![None; n];
        for (cloth, p, v) in flow {
            if *cloth == id && (*p as usize) < n {
                met[*p as usize] = Some(Vector::from_array(*v));
            }
        }
        let drop = fall * frame_seconds;
        for (i, p) in push.iter_mut().enumerate() {
            let (Some(load), Some(flow)) = (known(i), met[i]) else {
                continue;
            };
            // The material holds the cloth still while it steps: a point
            // meeting it again every substep, it hands over every substep's
            // stop, though the point would have stopped after the first. On
            // the mass that leant on it, a light point then took many
            // times the speed it met the material with, the other way, and
            // next slice the material stopped it again harder: a thin
            // ribbon on snow sprang off at 150 m/s. So along the push, the
            // push and gravity together take the laden point no further
            // than the material's own velocity there, as two masses that
            // meet and stop: a point at rest stays held up, one that lands
            // stops on the heap.
            let rest = *p - fall * (weight[i] * frame_seconds);
            let size = rest.length();
            if size <= TINY {
                continue;
            }
            let along = rest / size;
            let mass = load + own.get(i).copied().unwrap_or(0.0);
            let v = moving
                .get(i)
                .map_or(Vector::ZERO, |v| Vector::from_array(*v));
            let most = ((flow - v - drop).dot(along) * mass).max(0.0);
            if size > most {
                *p -= along * (size - most);
            }
        }
        for (p, h) in push.iter_mut().zip(hit) {
            *p += h;
        }
        Some(Grains { push, load, weight })
    }

    /// The velocity change in one of `substeps` substeps on `laden` (the
    /// cloth with its load): the push's share, less gravity's on the
    /// weight it holds up.
    pub fn apply(&self, laden: &ClothRun, substeps: u32, fall: Vector, dv: &mut [Vector]) {
        let share = 1.0 / substeps.max(1) as f32;
        for (i, d) in dv.iter_mut().enumerate() {
            let w = laden.inv_mass.get(i).copied().unwrap_or(0.0);
            if w <= 0.0 || self.push.get(i).is_none_or(|j| j.length() <= TINY) {
                continue;
            }
            *d += (self.push[i] * share - fall * self.weight[i]) * w;
        }
    }
}

impl ClothRun {
    /// This cloth for one frame with `load` more mass on each free point.
    pub(super) fn laden(&self, load: &[f32]) -> ClothRun {
        let mut mass = self.mass.clone();
        let mut inv_mass = self.inv_mass.clone();
        for (i, extra) in load.iter().enumerate().take(mass.len()) {
            if inv_mass[i] > 0.0 && *extra > 0.0 {
                mass[i] += extra;
                inv_mass[i] = 1.0 / mass[i];
            }
        }
        ClothRun {
            desc: self.desc.clone(),
            inv_mass,
            mass,
            edges: self.edges.clone(),
            bends: self.bends.clone(),
            pins: self.pins.clone(),
            tethers: self.tethers.clone(),
            volume: self.volume,
            closed: self.closed,
            hold: self.hold,
            neighbours: self.neighbours.clone(),
            rest: self.rest.clone(),
            edge_scale: self.edge_scale.clone(),
            bend_scale: self.bend_scale.clone(),
            springs: self.springs.clone(),
            extensions: self.extensions.clone(),
            extras: self.extras.clone(),
            rods: self.rods.clone(),
            strands: self.strands.clone(),
            tied: self.tied.clone(),
            cut: Mutex::new(None),
        }
    }
}
