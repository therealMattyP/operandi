//! Constraint settings that change during a run into the physics setup:
//! a constraint whose channels are keyed, or that is turned off, gets its
//! settings at every frame of the range (`ConstraintTrack`), and the
//! solver changes them as it steps (operandi-physics' constraint_drive.rs).
//! A key that would change the constraint's type, or turn its limits
//! upside down, is left out: the frame keeps the settings before it.
use operandi_physics as op;

use crate::Scene;
use crate::physics_constraints::{ConstraintType, PhysicsConstraint};

/// The solver kind of `c` when it is of type `kind`; a spring keeps
/// `base`'s far end (it is fixed where the run starts) and, without a
/// rest length of its own, `base`'s.
pub(crate) fn kind_at(
    c: &PhysicsConstraint,
    kind: ConstraintType,
    base: &op::ConstraintKind,
) -> Option<op::ConstraintKind> {
    if c.kind != kind || flipped(c) {
        return None;
    }
    let kind = match base {
        op::ConstraintKind::Spring {
            anchor_b,
            rest_length,
            ..
        } => op::ConstraintKind::Spring {
            anchor_b: *anchor_b,
            rest_length: c.rest_length.map_or(*rest_length, |r| r as f32),
            stiffness: c.stiffness as f32,
            damping: c.damping as f32,
        },
        _ => crate::physics_adapter::solver_kind(c, glam::DVec3::ZERO),
    };
    Some(kind)
}

/// Whether `c`'s limits are upside down.
pub(crate) fn flipped(c: &PhysicsConstraint) -> bool {
    (c.kind.has_free_axis() && c.limited && c.lower > c.upper)
        || (c.kind == ConstraintType::Custom
            && crate::physics_constraint_axes::flipped_limits(&c.axes).is_some())
}

/// Collects, frame by frame, the settings of the constraints of a setup.
pub(crate) struct TrackBuilder {
    /// Each constraint's item, type and settings at the start.
    starts: Vec<(u64, ConstraintType, op::ConstraintKind)>,
    kinds: Vec<Vec<op::ConstraintKind>>,
    enabled: Vec<Vec<bool>>,
}

impl TrackBuilder {
    /// For the constraints of `setup` (taken from `start`, the scene at
    /// the start frame).
    pub fn new(start: &Scene, setup: &op::SimSetup) -> TrackBuilder {
        let starts: Vec<_> = (setup.constraints.iter())
            .filter(|c| c.kind != op::ConstraintKind::Bond)
            .filter_map(|c| {
                let item = start.item(c.id.0)?.physics_constraint()?;
                Some((c.id.0, item.kind, c.kind.clone()))
            })
            .collect();
        let n = starts.len();
        TrackBuilder {
            starts,
            kinds: vec![Vec::new(); n],
            enabled: vec![Vec::new(); n],
        }
    }

    /// Whether there is no constraint to follow.
    pub fn is_empty(&self) -> bool {
        self.starts.is_empty()
    }

    /// Adds every constraint's settings in `posed`, the scene at the next
    /// frame.
    pub fn add_frame(&mut self, posed: &Scene) {
        for (i, (id, kind, base)) in self.starts.iter().enumerate() {
            let c = posed.item(*id).and_then(|item| item.physics_constraint());
            let before = self.kinds[i].last().unwrap_or(base).clone();
            let now = c.and_then(|c| kind_at(c, *kind, base)).unwrap_or(before);
            self.kinds[i].push(now);
            self.enabled[i].push(c.is_none_or(|c| c.enabled));
        }
    }

    /// The tracks of the constraints whose settings aren't their start
    /// settings at some frame.
    pub fn finish(self, first_frame: i32) -> Vec<op::ConstraintTrack> {
        let parts = self.starts.into_iter().zip(self.kinds).zip(self.enabled);
        parts
            .filter(|(((_, _, base), kinds), enabled)| {
                kinds.iter().any(|k| k != base) || enabled.iter().any(|on| !on)
            })
            .map(|(((id, _, _), kinds), enabled)| op::ConstraintTrack {
                constraint: op::ConstraintId(id),
                first_frame,
                kinds,
                enabled: if enabled.iter().all(|&on| on) {
                    Vec::new()
                } else {
                    enabled
                },
            })
            .collect()
    }
}

/// The first frame whose step a constraint's changed settings reach: the
/// frame before the first frame whose settings differ between two setups
/// of one solver (the solver takes them in at the end of the frame
/// before); `None` when they are all the same.
pub fn first_constraint_change(old: &op::SimSetup, new: &op::SimSetup) -> Option<i32> {
    let start = new.settings.frame_start;
    let end = new.settings.frame_end;
    let at = |setup: &op::SimSetup, id: op::ConstraintId, frame: i32| {
        (setup.constraint_tracks.iter())
            .find(|t| t.constraint == id)
            .map(|t| t.at(frame))
            .or_else(|| {
                (setup.constraints.iter())
                    .find(|c| c.id == id)
                    .map(|c| (c.kind.clone(), true))
            })
    };
    let ids: Vec<op::ConstraintId> = (old.constraint_tracks.iter())
        .chain(&new.constraint_tracks)
        .map(|t| t.constraint)
        .collect();
    (start..=end)
        .find(|&f| ids.iter().any(|&c| at(old, c, f) != at(new, c, f)))
        .map(|f| (f - 1).max(start))
}
