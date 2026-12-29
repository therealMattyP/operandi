//! Constraints whose settings change while the simulation runs: animated
//! settings (`SimSetup::constraint_tracks`) and rules on constraints
//! (`RuleTarget::Constraints`, `RuleTarget::Constraint`). After the start
//! frame and after every step the stepper works out each such
//! constraint's settings for the next step and gives them to the solver
//! (`Solver::set_constraint`), which wakes the bodies when they changed.
//!
//! Rules see every constraint but bonds as an element at its anchor on
//! body A, in id order, with the values in [`NAMES`]. They start as the
//! constraint's own settings and keep what rules write; when an animated
//! setting changes from one frame to the next, the new key replaces the
//! value. The values act on the constraint's driven axis: a hinge's turn,
//! a slider's move, a spring's length, and a custom constraint's first
//! axis with a drive (else its first axis that isn't locked). A limit
//! needs both `lower` and `upper` finite; a motor acts while `motorStrength`
//! is above 0, a custom axis's spring while `stiffness` is.
//!
//! Names and order are Operandi's own and *provisional* (PHYS-Q58).

use parry3d::math::{Rotation, Vector};

use crate::constraint::{ConstraintDesc, ConstraintKind, ConstraintTrack, Motor};
use crate::joint_axes::{AxisDrive, AxisMode, JointAxes};
use crate::results::FrameState;
use crate::rule_fields::Fields;
use crate::rules::Rules;
use crate::setup::{SimSetup, Vec3};
use crate::solver::Solver;
use crate::values::Values;

/// Whether the constraint acts: at 0.5 and above.
pub const ENABLED: &str = "enabled";
/// The driven axis's motor speed (rad/s or m/s) and most force or torque.
pub const MOTOR_SPEED: &str = "motorSpeed";
pub const MOTOR_FORCE: &str = "motorStrength";
/// A spring's length or a custom axis's spring target.
pub const TARGET: &str = "target";
pub const STIFFNESS: &str = "stiffness";
pub const DAMPING: &str = "damping";
/// The driven axis's limits; infinite while it has none.
pub const LOWER: &str = "lower";
pub const UPPER: &str = "upper";
/// Every value of a constraint, in [`Settings`] order.
pub const NAMES: [&str; 8] = [
    ENABLED,
    MOTOR_SPEED,
    MOTOR_FORCE,
    TARGET,
    STIFFNESS,
    DAMPING,
    LOWER,
    UPPER,
];

/// One constraint's values, in [`NAMES`] order.
type Settings = [f32; 8];

const NO_LIMITS: [f32; 2] = [f32::NEG_INFINITY, f32::INFINITY];

/// The constraints a run changes, with their settings at the start.
pub(crate) struct ConstraintRun {
    /// Every constraint but bonds, in id order.
    descs: Vec<ConstraintDesc>,
    /// Each one's animated settings, if any.
    tracks: Vec<Option<ConstraintTrack>>,
    /// Each one's anchor on body A, in A's frame at the start.
    anchors: Vec<Vector>,
    /// Whether rules run on the constraints.
    ruled: bool,
}

impl ConstraintRun {
    /// `None` when nothing changes any constraint during the run.
    pub fn new(setup: &SimSetup, rules: &Rules) -> Option<ConstraintRun> {
        let ruled = rules.touch_constraints();
        if setup.constraint_tracks.is_empty() && !ruled {
            return None;
        }
        let mut descs: Vec<ConstraintDesc> = (setup.constraints.iter())
            .filter(|c| c.kind != ConstraintKind::Bond)
            .cloned()
            .collect();
        descs.sort_by_key(|c| c.id);
        let tracks = (descs.iter())
            .map(|c| {
                (setup.constraint_tracks.iter())
                    .find(|t| t.constraint == c.id)
                    .cloned()
            })
            .collect();
        let anchors = (descs.iter())
            .map(|c| {
                let a = setup.bodies.iter().find(|b| b.id == c.body_a);
                let start = a.map_or(crate::setup::Pose::IDENTITY, |b| b.start_pose);
                rotation(start.rotation).inverse()
                    * (vector(c.frame.position) - vector(start.position))
            })
            .collect();
        Some(ConstraintRun {
            descs,
            tracks,
            anchors,
            ruled,
        })
    }

    /// How many constraints the values are for.
    pub fn len(&self) -> usize {
        self.descs.len()
    }

    /// Constraint `i`'s own settings at `frame`: its track's, else its own.
    fn at(&self, i: usize, frame: i32) -> (ConstraintKind, bool) {
        match &self.tracks[i] {
            Some(track) => track.at(frame),
            None => (self.descs[i].kind.clone(), true),
        }
    }

    /// The values at the start frame: every constraint's own settings,
    /// then the rules. Empty without rules.
    pub fn start(
        &self,
        rules: &Rules,
        state: &FrameState,
        (frame, fields): (i32, &Fields),
    ) -> Values {
        let mut values = Values::default();
        if !self.ruled {
            return values;
        }
        self.seed(&mut values, frame);
        self.after_step(rules, state, &mut values, (frame, fields));
        values
    }

    /// The values a cached frame (`frame`) holds when they fit, else the
    /// settings at that frame. Empty without rules.
    pub fn values_in(&self, cached: Option<&Values>, frame: i32) -> Values {
        let mut values = Values::default();
        if !self.ruled {
            return values;
        }
        match cached {
            Some(v) if !v.is_empty() && v.is_consistent(self.len()) => v.clone(),
            _ => {
                self.seed(&mut values, frame);
                values
            }
        }
    }

    /// Every constraint's own settings at `frame` as its values.
    fn seed(&self, values: &mut Values, frame: i32) {
        let len = self.len();
        *values = Values::default();
        for i in 0..len {
            let (kind, enabled) = self.at(i, frame);
            for (name, v) in NAMES.iter().zip(settings_of(&kind, enabled)) {
                values.set(name, i, len, v);
            }
        }
    }

    /// Runs the rules on the constraints at the end of `frame`, then puts
    /// in what the animated settings change for the next frame.
    pub fn after_step(
        &self,
        rules: &Rules,
        state: &FrameState,
        values: &mut Values,
        (frame, fields): (i32, &Fields),
    ) {
        if !self.ruled {
            return;
        }
        let positions: Vec<Vec3> = (self.descs.iter().zip(&self.anchors))
            .map(|(c, &anchor)| match state.body(c.body_a) {
                Some(b) => {
                    let p = vector(b.pose.position) + rotation(b.pose.rotation) * anchor;
                    [p.x, p.y, p.z]
                }
                None => c.frame.position,
            })
            .collect();
        let ids = self.descs.iter().map(|c| c.id.0).collect();
        rules.apply_constraints(&positions, ids, values, (frame, fields));
        let len = self.len();
        for i in 0..len {
            if self.tracks[i].is_none() {
                continue;
            }
            let (now, now_on) = self.at(i, frame);
            let (next, next_on) = self.at(i, frame + 1);
            let (now, next) = (settings_of(&now, now_on), settings_of(&next, next_on));
            for k in 0..NAMES.len() {
                if now[k].to_bits() != next[k].to_bits() {
                    values.set(NAMES[k], i, len, next[k]);
                }
            }
        }
    }

    /// Gives the solver every changing constraint's settings for the step
    /// into `next`; `wake` wakes the bodies of one that changes.
    pub fn drive(&self, values: &Values, solver: &mut dyn Solver, next: i32, wake: bool) {
        for (i, desc) in self.descs.iter().enumerate() {
            if !self.ruled && self.tracks[i].is_none() {
                continue;
            }
            let (kind, enabled) = self.at(i, next);
            let (kind, enabled) = if self.ruled {
                with_settings(&kind, &NAMES.map(|n| values.value(n, i)))
            } else {
                (kind, enabled)
            };
            let desc = ConstraintDesc {
                kind,
                ..desc.clone()
            };
            solver.set_constraint(&desc, enabled, wake);
        }
    }
}

/// The axis of a custom constraint the values act on.
fn driven(axes: &JointAxes) -> Option<usize> {
    (axes.iter().position(|a| a.drive.is_some()))
        .or_else(|| axes.iter().position(|a| !a.is_locked()))
}

/// What rules see of a constraint.
pub(crate) fn settings_of(kind: &ConstraintKind, enabled: bool) -> Settings {
    let mut s: Settings = [0.0; 8];
    s[0] = if enabled { 1.0 } else { 0.0 };
    let [lower, upper] = match kind {
        ConstraintKind::Hinge { limits, motor } | ConstraintKind::Slider { limits, motor } => {
            if let Some(m) = motor {
                (s[1], s[2]) = (m.velocity, m.max_force);
            }
            limits.unwrap_or(NO_LIMITS)
        }
        ConstraintKind::Spring {
            rest_length,
            stiffness,
            damping,
            ..
        } => {
            (s[3], s[4], s[5]) = (*rest_length, *stiffness, *damping);
            NO_LIMITS
        }
        ConstraintKind::Custom { axes } => match driven(axes) {
            Some(k) => {
                match axes[k].drive {
                    Some(AxisDrive::Motor {
                        velocity,
                        max_force,
                    }) => (s[1], s[2]) = (velocity, max_force),
                    Some(AxisDrive::Spring {
                        target,
                        stiffness,
                        damping,
                    }) => (s[3], s[4], s[5]) = (target, stiffness, damping),
                    None => {}
                }
                axes[k].limits().unwrap_or(NO_LIMITS)
            }
            None => NO_LIMITS,
        },
        _ => NO_LIMITS,
    };
    (s[6], s[7]) = (lower, upper);
    s
}

/// `kind` with the values `s` on its driven axis, and whether it acts.
/// A value that isn't finite (or a limit pair upside down) leaves that
/// setting as it was.
pub(crate) fn with_settings(kind: &ConstraintKind, s: &Settings) -> (ConstraintKind, bool) {
    let enabled = s[0] >= 0.5 || s[0].is_nan();
    let speed = s[1].is_finite().then_some(s[1]);
    let force = s[2].is_finite().then_some(s[2]);
    let keep = |v: f32, old: f32| if v.is_finite() { v.max(0.0) } else { old };
    let limits = match (s[6], s[7]) {
        (l, u) if l.is_finite() && u.is_finite() && l <= u => Some(Some([l, u])),
        (l, u) if l == f32::NEG_INFINITY && u == f32::INFINITY => Some(None),
        _ => None,
    };
    let kind = match kind.clone() {
        ConstraintKind::Hinge { limits: old, motor } => ConstraintKind::Hinge {
            limits: limits.unwrap_or(old),
            motor: motor_from(speed, force, motor),
        },
        ConstraintKind::Slider { limits: old, motor } => ConstraintKind::Slider {
            limits: limits.unwrap_or(old),
            motor: motor_from(speed, force, motor),
        },
        ConstraintKind::Spring {
            anchor_b,
            rest_length,
            stiffness,
            damping,
        } => ConstraintKind::Spring {
            anchor_b,
            rest_length: keep(s[3], rest_length),
            stiffness: keep(s[4], stiffness),
            damping: keep(s[5], damping),
        },
        ConstraintKind::Custom { mut axes } => {
            if let Some(k) = driven(&axes) {
                set_axis(&mut axes, k, s, limits);
            }
            ConstraintKind::Custom { axes }
        }
        other => other,
    };
    (kind, enabled)
}

/// A hinge's or slider's motor from the values: one while the force is
/// above 0.
fn motor_from(speed: Option<f32>, force: Option<f32>, old: Option<Motor>) -> Option<Motor> {
    let old_speed = old.map_or(0.0, |m| m.velocity);
    match force {
        Some(f) if f > 0.0 => Some(Motor {
            velocity: speed.unwrap_or(old_speed),
            max_force: f,
        }),
        Some(_) => None,
        None => old,
    }
}

/// A custom constraint's driven axis `k` with the values `s`: a locked
/// axis keeps its mode.
fn set_axis(axes: &mut JointAxes, k: usize, s: &Settings, limits: Option<Option<[f32; 2]>>) {
    let axis = &mut axes[k];
    if !axis.is_locked() {
        match limits {
            Some(Some([lower, upper])) => axis.mode = AxisMode::Limited { lower, upper },
            Some(None) => axis.mode = AxisMode::Free,
            None => {}
        }
    }
    let finite = |v: f32| v.is_finite().then_some(v);
    let (force, stiffness) = (finite(s[2]), finite(s[4]));
    let spring = match axis.drive {
        Some(AxisDrive::Spring { .. }) => true,
        Some(AxisDrive::Motor { .. }) => false,
        None => force.is_none_or(|f| f <= 0.0),
    };
    axis.drive = if spring {
        match axis.drive {
            Some(AxisDrive::Spring {
                target,
                stiffness: old,
                damping,
            }) => match stiffness {
                Some(st) if st <= 0.0 => None,
                st => Some(AxisDrive::Spring {
                    target: finite(s[3]).unwrap_or(target),
                    stiffness: st.unwrap_or(old),
                    damping: finite(s[5]).map_or(damping, |d| d.max(0.0)),
                }),
            },
            _ => stiffness
                .filter(|&st| st > 0.0)
                .map(|st| AxisDrive::Spring {
                    target: finite(s[3]).unwrap_or(0.0),
                    stiffness: st,
                    damping: finite(s[5]).map_or(0.0, |d| d.max(0.0)),
                }),
        }
    } else {
        let old = match axis.drive {
            Some(AxisDrive::Motor {
                velocity,
                max_force,
            }) => Some(Motor {
                velocity,
                max_force,
            }),
            _ => None,
        };
        motor_from(finite(s[1]), force, old).map(|m| AxisDrive::Motor {
            velocity: m.velocity,
            max_force: m.max_force,
        })
    };
}

fn vector(v: Vec3) -> Vector {
    Vector::new(v[0], v[1], v[2])
}

fn rotation(q: crate::setup::Quat) -> Rotation {
    Rotation::from_xyzw(q[0], q[1], q[2], q[3]).normalize()
}
