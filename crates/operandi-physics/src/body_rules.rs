//! Values and rules on rigid bodies: every dynamic body of a setup is an
//! element with named values (`FrameState::body_values`, in body id
//! order). Before each frame the solver holds the bodies whose `active`
//! is below 0.5 (`Solver::set_active`). After it, a body with `goal` is
//! moved that share of the way to `goalX/Y/Z` (each axis without one: its
//! start place) and loses that share of its speed, then the rules run;
//! a velocity a rule sets is given to the body.
//!
//! Names and the order within a frame are Operandi's own and
//! *provisional* (PHYS-Q40).

use parry3d::math::{Rotation, Vector};

use crate::mpm_world::Pushed;
use crate::results::FrameState;
use crate::rule_fields::Fields;
use crate::rules::Rules;
use crate::setup::{BodyId, BodyKind, SimSetup, Vec3};
use crate::solver::Solver;
use crate::values::{ACTIVE, GOAL, GOAL_AT, Values};

/// An `active` value below this holds the body.
const HELD: f32 = 0.5;

/// The dynamic bodies rules run on, with their start places.
pub(crate) struct BodyRun {
    ids: Vec<BodyId>,
    starts: Vec<Vec3>,
}

impl BodyRun {
    /// `None` when no rule runs on the bodies or no body is dynamic.
    pub fn new(setup: &SimSetup, rules: &Rules) -> Option<BodyRun> {
        if !rules.touch_bodies() {
            return None;
        }
        let mut bodies: Vec<_> = (setup.bodies.iter())
            .filter(|b| b.kind == BodyKind::Dynamic)
            .collect();
        bodies.sort_by_key(|b| b.id);
        (!bodies.is_empty()).then(|| BodyRun {
            ids: bodies.iter().map(|b| b.id).collect(),
            starts: bodies.iter().map(|b| b.start_pose.position).collect(),
        })
    }

    /// Holds or frees every body as its `active` says, before a frame, and
    /// hands the values forces scale by to the solver.
    pub fn hold(&self, values: &Values, solver: &mut dyn Solver) {
        solver.set_force_values(&self.ids, values);
        if values.get(ACTIVE).is_none() {
            return;
        }
        for (i, id) in self.ids.iter().enumerate() {
            solver.set_active(*id, values.value(ACTIVE, i) >= HELD);
        }
    }

    /// Runs goals and rules on the bodies of `state` (just stepped into
    /// `frame`): `values` change, and what moves a body goes to `solver`.
    /// Whether a body moved.
    pub fn after_step(
        &self,
        rules: &Rules,
        state: &FrameState,
        values: &mut Values,
        solver: &mut dyn Solver,
        (frame, fields): (i32, &Fields),
    ) -> bool {
        let found: Vec<_> = (self.ids.iter()).map(|id| state.body(*id)).collect();
        let positions: Vec<Vec3> = (found.iter())
            .map(|b| b.map_or([0.0; 3], |b| b.pose.position))
            .collect();
        let before: Vec<Vec3> = (found.iter())
            .map(|b| b.map_or([0.0; 3], |b| b.velocity.linear))
            .collect();
        let mut velocities = before.clone();
        let ids = self.ids.iter().map(|b| b.0).collect();
        rules.apply_bodies(&positions, &mut velocities, ids, values, (frame, fields));
        let mut pushes = Vec::new();
        for (i, id) in self.ids.iter().enumerate() {
            if found[i].is_none() {
                continue;
            }
            let mut push = Pushed {
                body: *id,
                shift: Vector::ZERO,
                turn: Rotation::IDENTITY,
                linear: vector(velocities[i]) - vector(before[i]),
                angular: Vector::ZERO,
            };
            let share = values.value(GOAL, i);
            if share > 0.0 && share.is_finite() && values.value(ACTIVE, i) >= HELD {
                let share = share.min(1.0);
                let to = GOAL_AT.map(|name| values.get(name).map(|d| d[i]));
                let target = [0, 1, 2].map(|a| to[a].unwrap_or(self.starts[i][a]));
                push.shift = (vector(target) - vector(positions[i])) * share;
                push.linear -= vector(velocities[i]) * share;
            }
            if push.shift != Vector::ZERO || push.linear != Vector::ZERO {
                pushes.push(push);
            }
        }
        solver.push(&pushes);
        !pushes.is_empty()
    }

    /// The bodies' values at the start frame: none yet, then the rules
    /// (and nothing moves).
    pub fn start(
        &self,
        rules: &Rules,
        state: &FrameState,
        (frame, fields): (i32, &Fields),
    ) -> Values {
        let mut values = Values::default();
        let positions: Vec<Vec3> = (self.ids.iter())
            .map(|id| state.body(*id).map_or([0.0; 3], |b| b.pose.position))
            .collect();
        let mut velocities: Vec<Vec3> = (self.ids.iter())
            .map(|id| state.body(*id).map_or([0.0; 3], |b| b.velocity.linear))
            .collect();
        let ids = self.ids.iter().map(|b| b.0).collect();
        rules.apply_bodies(
            &positions,
            &mut velocities,
            ids,
            &mut values,
            (frame, fields),
        );
        values
    }

    /// How many bodies the values are for.
    pub fn len(&self) -> usize {
        self.ids.len()
    }
}

fn vector(v: Vec3) -> Vector {
    Vector::new(v[0], v[1], v[2])
}
