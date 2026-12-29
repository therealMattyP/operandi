//! What a liquid that pushes bodies lifts them by through the coming
//! frame, worked out before the rigid solver steps it, so that the solver
//! itself already counts it (`Solver::read_lift`).
//!
//! The liquid's pressure is what really lifts a body (`flip_couple.rs`),
//! but the rigid solver steps the frame first, as if there were no
//! liquid. A body resting on the floor under water was then pulled down
//! by its full weight in every frame and held there by its contact; the
//! liquid could only lift it off again by what its push beat that weight
//! by within the same frame. A body lighter than water but heavier than
//! about 0.7 of it never got far enough up to stay up: it hovered on the
//! floor for good (a cube of 900 kg/m³ dropped into a tank, ice in a
//! glass). Here the rigid solver gets Archimedes' share of the push ahead
//! (the liquid's weight in the part of the body below the liquid's
//! surface around it), and the liquid takes the same impulse off what its
//! pressure hands the body (`flip_couple::take_pressure`): together the
//! body gets what the pressure gives it, as before, but the solver's
//! contacts now see the body as light as it is in the liquid.
//!
//! Worked out from the liquid's particles and the bodies as the frame
//! starts, so a resumed run gets the same numbers. One thread, in body
//! order: the same input gives the same bits.

use parry3d::math::Vector;

use super::{FlipRun, FlipWorld, Mover};
use crate::flip::FlipFrame;
use crate::rapier_solver::rapier_pose;
use crate::results::FrameState;
use crate::setup::{BodyId, Vec3};

/// The push ahead on one body: a force through the frame, newtons, and
/// its moment about the body's centre of mass, newton metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Lift {
    pub body: BodyId,
    pub force: Vec3,
    pub torque: Vec3,
}

/// Most sample points along a side of a body's box: a big body is sampled
/// more coarsely than half a voxel.
const MOST_SAMPLES: f32 = 24.0;

/// How far around a body, in voxels, the liquid's surface is read.
const SURFACE_REACH: f32 = 2.0;

impl FlipWorld {
    /// The push ahead on every single-body mover in a liquid that pushes
    /// bodies, summed over the liquids, and kept per liquid for its step.
    /// `flips` are the liquids as the frame starts, in run order; `state`
    /// the bodies.
    pub(crate) fn lifts(
        &self,
        flips: &[FlipFrame],
        state: &FrameState,
        movers: &[Mover],
    ) -> Vec<Lift> {
        let mut kept = Vec::new();
        let mut all: Vec<Lift> = Vec::new();
        for (run, particles) in self.runs.iter().zip(flips) {
            let desc = &run.desc;
            if !(desc.push_bodies && desc.collide) || particles.is_empty() {
                continue;
            }
            for m in movers.iter().filter(|m| m.members.len() == 1) {
                let Some(lift) = self.lift_on(run, particles, state, m) else {
                    continue;
                };
                kept.push((desc.id, lift));
                match all.iter_mut().find(|l| l.body == lift.body) {
                    Some(l) => {
                        for a in 0..3 {
                            l.force[a] += lift.force[a];
                            l.torque[a] += lift.torque[a];
                        }
                    }
                    None => all.push(lift),
                }
            }
        }
        if let Ok(mut lifts) = self.lifts.lock() {
            *lifts = kept;
        }
        all
    }

    /// Archimedes on mover `m` in one liquid: the weight of the liquid in
    /// the part of the body below the surface around it.
    fn lift_on(
        &self,
        run: &FlipRun,
        particles: &FlipFrame,
        state: &FrameState,
        m: &Mover,
    ) -> Option<Lift> {
        let body = m.members[0];
        let pose = rapier_pose(state.body(body)?.pose);
        let shapes: Vec<_> = (self.colliders.iter())
            .filter(|c| c.body == body)
            .map(|c| (c, pose * c.offset))
            .collect();
        let gravity = Vector::from_array(run.gravity);
        let g = gravity.length();
        if shapes.is_empty() || g <= 0.0 {
            return None;
        }
        let up = -gravity / g;
        let (lo, hi) = (shapes.iter())
            .map(|(c, p)| c.shape.compute_aabb(p))
            .fold((Vector::INFINITY, Vector::NEG_INFINITY), |(lo, hi), b| {
                (lo.min(b.mins), hi.max(b.maxs))
            });
        let dx = run.d.dx;
        let surface = surface_over(particles, (lo, hi), up, SURFACE_REACH * dx)?;
        let size = hi - lo;
        let step = (0.5 * dx).max(size.max_element() / MOST_SAMPLES);
        let n = [0, 1, 2].map(|a| ((size[a] / step).ceil() as usize).max(1));
        let cell = Vector::new(
            size.x / n[0] as f32,
            size.y / n[1] as f32,
            size.z / n[2] as f32,
        );
        let (mut count, mut centre) = (0usize, Vector::ZERO);
        for k in 0..n[2] {
            for j in 0..n[1] {
                for i in 0..n[0] {
                    let x = lo + cell * Vector::new(i as f32 + 0.5, j as f32 + 0.5, k as f32 + 0.5);
                    if x.dot(up) >= surface {
                        continue;
                    }
                    if shapes.iter().any(|(c, p)| c.shape.contains_point(p, x)) {
                        count += 1;
                        centre += x;
                    }
                }
            }
        }
        if count == 0 {
            return None;
        }
        let volume = count as f32 * cell.x * cell.y * cell.z;
        let centre = centre / count as f32;
        let force = -gravity * (run.desc.density * volume);
        let torque = (centre - m.com).cross(force);
        Some(Lift {
            body,
            force: force.to_array(),
            torque: torque.to_array(),
        })
    }
}

/// The height along `up` of the liquid's surface around the box
/// `(lo, hi)`: the median over columns `reach` wide, beside or over the
/// box and `reach` around it, of each column's highest particle. `None`
/// without liquid there.
fn surface_over(
    particles: &FlipFrame,
    (lo, hi): (Vector, Vector),
    up: Vector,
    reach: f32,
) -> Option<f32> {
    // Two directions across `up`, for the columns.
    let a = if up.x.abs() < 0.9 {
        Vector::X
    } else {
        Vector::Y
    };
    let a = (a - up * a.dot(up)).normalize();
    let b = up.cross(a);
    let corners = (0..8).map(|c| {
        Vector::new(
            if c & 1 == 0 { lo.x } else { hi.x },
            if c & 2 == 0 { lo.y } else { hi.y },
            if c & 4 == 0 { lo.z } else { hi.z },
        )
    });
    let (mut low, mut high) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for c in corners {
        for (n, axis) in [a, b, up].into_iter().enumerate() {
            low[n] = low[n].min(c.dot(axis));
            high[n] = high[n].max(c.dot(axis));
        }
    }
    let mut tops: Vec<((i32, i32), f32)> = Vec::new();
    for p in &particles.positions {
        let p = Vector::from_array(*p);
        let (u, v, h) = (p.dot(a), p.dot(b), p.dot(up));
        let beside = u >= low[0] - reach
            && u <= high[0] + reach
            && v >= low[1] - reach
            && v <= high[1] + reach;
        if !beside || h < low[2] - reach {
            continue;
        }
        let key = ((u / reach).floor() as i32, (v / reach).floor() as i32);
        match tops.iter_mut().find(|t| t.0 == key) {
            Some(t) => t.1 = t.1.max(h),
            None => tops.push((key, h)),
        }
    }
    if tops.is_empty() {
        return None;
    }
    let mut heights: Vec<f32> = tops.into_iter().map(|t| t.1).collect();
    heights.sort_by(f32::total_cmp);
    Some(heights[heights.len() / 2])
}
