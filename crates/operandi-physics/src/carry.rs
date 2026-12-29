//! The bodies a liquid or a cloth carries while it steps through a frame
//! (`flip_couple.rs`, `cloth_couple.rs`): each one follows the rigid
//! solver's path plus what it has been pushed off that path so far
//! (`mpm_couple.rs` [`Carried`]), and every step meets every body where it
//! is at that moment.

use parry3d::math::Vector;
use rapier3d::math::Pose as RPose;

use crate::mpm_world::couple::Carried;
use crate::particle_world::blend;
use crate::rapier_solver::rapier_pose;
use crate::results::{BodyState, FrameState};
use crate::setup::{BodyId, Pose, Velocity};

/// The bodies carried through a frame.
#[derive(Default)]
pub(crate) struct Afloat {
    pub carried: Vec<Carried>,
    /// Each one's centre of mass where the step in hand has it.
    pub com: Vec<Vector>,
    /// What had been changed of each one's velocity when the step in hand
    /// began (linear, angular).
    changed: Vec<(Vector, Vector)>,
}

impl Afloat {
    pub fn new(carried: Vec<Carried>) -> Afloat {
        Afloat {
            com: vec![Vector::ZERO; carried.len()],
            changed: vec![(Vector::ZERO, Vector::ZERO); carried.len()],
            carried,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.carried.is_empty()
    }

    /// Which carried body `body` is one of the members of.
    pub fn holding(&self, body: BodyId) -> Option<usize> {
        (self.carried.iter()).position(|c| c.mover().members.contains(&body))
    }

    /// Moves carried body `n` so that, once the step of `dt` seconds is
    /// over ([`Afloat::move_on`]), it has moved by `gap` more than its path
    /// and what it had been pushed off it before the step carries it: the
    /// part of `gap` that the change of its velocity in this step doesn't
    /// move it by already. A cloth's point attached to the body is where
    /// the body has to be (cloth_attach.rs). (Taking away what it carried
    /// from before as well left a body pulled by a sheet losing the pull's
    /// speed again every substep.)
    pub fn settle(&mut self, n: usize, gap: Vector, dt: f32) {
        let (was, now) = (self.changed[n].0, self.carried[n].changed().0);
        let extra = gap - 0.5 * (now - was) * dt;
        if extra.is_finite() && dt > 0.0 {
            self.carried[n].move_by(extra / dt, Vector::ZERO, dt);
        }
    }

    /// The step of `dt` seconds is over: the bodies move on by what has
    /// been changed of their velocity, which grew over the step from what
    /// it was to what it is. (Taking all of the new change for the whole
    /// step leaves a floating body falling at half a frame of gravity for
    /// good.)
    pub fn move_on(&mut self, dt: f32) {
        for (c, was) in self.carried.iter_mut().zip(&self.changed) {
            let now = c.changed();
            c.move_by(0.5 * (was.0 + now.0), 0.5 * (was.1 + now.1), dt);
        }
    }

    /// Every body where it is `t` through the frame of `seconds`: the
    /// carried ones where they have been pushed to, with the velocity they
    /// have there, the others on their way from `before` to `now`. A step
    /// that takes this for both ends of the frame meets every body in the
    /// right place.
    pub fn bodies_at(
        &mut self,
        (before, now): (&FrameState, &FrameState),
        t: f32,
        seconds: f32,
    ) -> FrameState {
        let at: Vec<_> = (self.carried.iter_mut())
            .map(|c| c.at(t, seconds))
            .collect();
        for (com, at) in self.com.iter_mut().zip(&at) {
            *com = at.0;
        }
        self.changed = self.carried.iter().map(Carried::changed).collect();
        let bodies = (now.bodies.iter())
            .map(|b| {
                let start = before.body(b.id);
                let Some((n, start)) = self.holding(b.id).zip(start) else {
                    return BodyState {
                        pose: our_pose(&blend(start.unwrap_or(b), b, t)),
                        ..*b
                    };
                };
                let (com, turn, linear, angular) = at[n];
                let from = rapier_pose(start.pose);
                let origin = com + turn * (from.translation - self.carried[n].start());
                let pose = RPose::from_parts(origin, (turn * from.rotation).normalize());
                BodyState {
                    id: b.id,
                    pose: our_pose(&pose),
                    // Of the body's origin, which is what colliders turn
                    // about.
                    velocity: Velocity {
                        linear: (linear + angular.cross(origin - com)).to_array(),
                        angular: angular.to_array(),
                    },
                    asleep: false,
                }
            })
            .collect();
        FrameState {
            frame: now.frame,
            bodies,
            broken: Vec::new(),
            flips: Vec::new(),
            particles: Vec::new(),
            cloths: Vec::new(),
            mpms: Vec::new(),
            smokes: Vec::new(),
            whitewaters: Vec::new(),
            worlds: Vec::new(),
            shapes: Vec::new(),
            body_values: Default::default(),
            constraint_values: Default::default(),
        }
    }
}

/// A [`Pose`] from the solver's kind.
fn our_pose(pose: &RPose) -> Pose {
    let q = pose.rotation;
    Pose {
        position: pose.translation.to_array(),
        rotation: [q.x, q.y, q.z, q.w],
    }
}
