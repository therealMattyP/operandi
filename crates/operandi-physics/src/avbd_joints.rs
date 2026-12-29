//! Constraints on the AVBD solver (stage 2): each joint is a handful of
//! rows, scalar constraints `C = 0` (held axes) or `C ≥ 0` (limits), each
//! with its own force and stiffness that ramp up like a contact's until
//! the row holds. A motor is a row whose force is capped; a spring is a
//! plain stiff spring with no row of its own.
//!
//! The joint model (the error at the step's start eased out by `ALPHA`,
//! the stiffness ramp, the geometric stiffness of a ball joint, breaking
//! on force) is ported from avbd-demo3d (`joint.cpp`, `spring.cpp`) by
//! Chris Giles, MIT licence; its notice is in LICENSES/MIT-avbd-demo3d.txt.
//! Added here: joint frames that start turned, hinge and slider rows,
//! limits, motors, spring damping, joints to the world, break torque, and
//! angular rows measured at a lever (the bodies' reach) so they use the
//! same stiffness numbers as the linear ones.

use parry3d::math::{Matrix, Rotation, Vector};
use serde::{Deserialize, Serialize};

use crate::avbd_contacts::{BodyView, stiffness_scale, tuning};
use crate::avbd_math::{System6, outer, rotation_between};
use crate::constraint::{ConstraintDesc, ConstraintId, ConstraintKind, Motor};
use crate::joint_axes::{AXIS_COUNT, AxisDrive, FIRST_TURN, JointAxes};
use crate::setup::Vec3;

/// Rows of one joint: three linear, three angular, lower and upper limit,
/// motor; then a custom joint's lower limits, upper limits and motors, one
/// per axis. A joint uses the ones its kind needs.
const ROWS: usize = STORED_ROWS + 3 * AXIS_COUNT;
const LIN: usize = 0;
const ANG: usize = 3;
const LOWER: usize = 6;
const UPPER: usize = 7;
const MOTOR: usize = 8;
/// The rows every joint's snapshot holds: a snapshot from before custom
/// joints reads as it did. A custom joint's own rows follow the joint
/// states ([`CustomRows`]).
const STORED_ROWS: usize = 9;
const CUSTOM_LOWER: usize = STORED_ROWS;
const CUSTOM_UPPER: usize = CUSTOM_LOWER + AXIS_COUNT;
const CUSTOM_MOTOR: usize = CUSTOM_UPPER + AXIS_COUNT;
/// The limit and motor rows of the hinge's or slider's one free axis.
const FREE_SLOTS: [usize; 3] = [LOWER, UPPER, MOTOR];
/// The frame axes, by index.
const FRAME_AXES: [Vector; 3] = [Vector::X, Vector::Y, Vector::Z];
/// A joint's angular rows act at least this far out, metres.
const MIN_LEVER: f32 = 0.01;

/// What a step changes: goes into the snapshot.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct JointState {
    #[serde(with = "stored")]
    pub penalty: [f32; ROWS],
    /// Force of each row, newtons (angular rows: at the lever).
    #[serde(with = "stored")]
    pub lambda: [f32; ROWS],
    /// Each row's error at the start of the substep; for the motor, where
    /// the joint was; for a spring, its stretch (a custom joint's spring
    /// axis: where the axis was, in its motor's row).
    #[serde(with = "stored")]
    pub c0: [f32; ROWS],
    pub broken: bool,
}

/// A joint state's rows as a snapshot holds them: the first
/// [`STORED_ROWS`], the rest zero when read back.
mod stored {
    use super::{ROWS, STORED_ROWS};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(rows: &[f32; ROWS], s: S) -> Result<S::Ok, S::Error> {
        let mut first = [0.0; STORED_ROWS];
        first.copy_from_slice(&rows[..STORED_ROWS]);
        first.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[f32; ROWS], D::Error> {
        let first = <[f32; STORED_ROWS]>::deserialize(d)?;
        let mut rows = [0.0; ROWS];
        rows[..STORED_ROWS].copy_from_slice(&first);
        Ok(rows)
    }
}

/// A custom joint's rows past [`STORED_ROWS`], in a snapshot after the
/// joint states (only when the setup has custom joints).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct CustomRows {
    penalty: [f32; ROWS - STORED_ROWS],
    lambda: [f32; ROWS - STORED_ROWS],
    c0: [f32; ROWS - STORED_ROWS],
}

/// What kind of rows a joint has.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Rows {
    Fixed,
    Ball,
    Hinge {
        limits: Option<[f32; 2]>,
        motor: Option<Motor>,
    },
    Slider {
        limits: Option<[f32; 2]>,
        motor: Option<Motor>,
    },
    Spring {
        rest: f32,
        stiffness: f32,
        damping: f32,
    },
    Custom(JointAxes),
}

/// One constraint as the AVBD solver keeps it.
pub(crate) struct Joint {
    pub id: ConstraintId,
    /// Body indices; `None` is the world.
    pub bodies: [Option<u32>; 2],
    /// The anchor on each body, in its frame around its centre of mass.
    r: [Vector; 2],
    /// The joint frame's turn in each body's frame.
    f: [Rotation; 2],
    rows: Rows,
    /// Angular rows act this far out, metres.
    lever: f32,
    /// Multiplies the tuning's stiffness numbers.
    scale: f32,
    break_force: f32,
    break_torque: f32,
    /// Whether the two bodies may not collide.
    pub keeps_apart: bool,
    /// Whether it acts (constraint_drive.rs); off, it holds nothing.
    on: bool,
}

/// A body as a joint sees it at its start: centre of mass, turn, reach
/// and mass (zero when the solver doesn't move it).
pub(crate) struct JointBody {
    pub x: Vector,
    pub q: Rotation,
    pub radius: f32,
    pub mass: f32,
}

/// The world, for a joint with one body.
const WORLD: BodyView = BodyView {
    x: Vector::ZERO,
    q: Rotation::IDENTITY,
    dx: Vector::ZERO,
    dq: Vector::ZERO,
    q0: Rotation::IDENTITY,
    mass: 0.0,
};

fn rotation(q: crate::setup::Quat) -> Rotation {
    Rotation::from_xyzw(q[0], q[1], q[2], q[3]).normalize()
}

fn point(p: Vec3) -> Vector {
    Vector::from_array(p)
}

/// The rows a joint of `kind` has.
fn rows_of(kind: &ConstraintKind) -> Rows {
    match *kind {
        ConstraintKind::Fixed | ConstraintKind::Bond => Rows::Fixed,
        ConstraintKind::Ball => Rows::Ball,
        ConstraintKind::Hinge { limits, motor } => Rows::Hinge { limits, motor },
        ConstraintKind::Slider { limits, motor } => Rows::Slider { limits, motor },
        ConstraintKind::Spring {
            rest_length,
            stiffness,
            damping,
            ..
        } => Rows::Spring {
            rest: rest_length,
            stiffness,
            damping,
        },
        ConstraintKind::Custom { axes } => Rows::Custom(axes),
    }
}

impl Joint {
    /// The joint for `c`; `body` finds a body's index and start.
    pub fn new(
        c: &ConstraintDesc,
        body: impl Fn(crate::setup::BodyId) -> Option<(u32, JointBody)>,
        h: f32,
    ) -> Joint {
        // Rows measure the second side against the first (`Geometry`), and
        // the joint measures A against B: B (or the world) goes first.
        let a = c.body_b.and_then(&body);
        let b = body(c.body_a);
        let frame_q = rotation(c.frame.rotation);
        let frame_p = point(c.frame.position);
        let local = |side: &Option<(u32, JointBody)>, p: Vector| match side {
            Some((_, jb)) => (jb.q.conjugate() * (p - jb.x), jb.q.conjugate() * frame_q),
            None => (p, frame_q),
        };
        let anchor_b = match c.kind {
            ConstraintKind::Spring { anchor_b, .. } => point(anchor_b),
            _ => frame_p,
        };
        let (ra, fa) = local(&a, anchor_b);
        let (rb, fb) = local(&b, frame_p);
        let rows = rows_of(&c.kind);
        let reach = |side: &Option<(u32, JointBody)>| side.as_ref().map_or(0.0, |s| s.1.radius);
        let lighter = [&a, &b]
            .iter()
            .filter_map(|s| s.as_ref().map(|s| s.1.mass))
            .filter(|&m| m > 0.0)
            .fold(f32::INFINITY, f32::min);
        let (break_force, break_torque) = c.break_limits();
        Joint {
            id: c.id,
            bodies: [a.as_ref().map(|s| s.0), b.as_ref().map(|s| s.0)],
            r: [ra, rb],
            f: [fa, fb],
            rows,
            lever: (reach(&a) + reach(&b)).max(MIN_LEVER),
            scale: stiffness_scale(if lighter.is_finite() { lighter } else { 1.0 }, h),
            break_force,
            break_torque,
            keeps_apart: !c.collide_connected && c.body_b.is_some(),
            on: true,
        }
    }

    /// Gives the joint the settings of `c` (its bodies and frame stay) and
    /// turns it on or off. Whether anything changed.
    pub fn reset(&mut self, c: &ConstraintDesc, on: bool) -> bool {
        let rows = rows_of(&c.kind);
        if rows == self.rows && on == self.on {
            return false;
        }
        (self.rows, self.on) = (rows, on);
        true
    }

    fn views(&self, bodies: &[BodyView]) -> [BodyView; 2] {
        self.bodies.map(|b| b.map_or(WORLD, |i| bodies[i as usize]))
    }

    /// Every row the joint uses, worked out where the bodies are now.
    fn rows(&self, bodies: &[BodyView], state: &JointState, h: f32) -> [Option<Row>; ROWS] {
        let [a, b] = self.views(bodies);
        let g = Geometry::new(self, &a, &b);
        let mut rows = [None; ROWS];
        let lever = self.lever;
        match self.rows {
            Rows::Fixed => {
                g.linear_world(&mut rows);
                g.angular_world(&mut rows, lever);
            }
            Rows::Ball => g.linear_world(&mut rows),
            Rows::Hinge { limits, motor } => {
                g.linear_world(&mut rows);
                g.hinge_swing(&mut rows, lever);
                let turn = g.hinge_angle(lever);
                let free = FreeAxis::turn(FREE_SLOTS, lever);
                free.rows(&mut rows, turn, limits, motor, state, h);
            }
            Rows::Slider { limits, motor } => {
                g.slider_sideways(&mut rows);
                g.angular_world(&mut rows, lever);
                let free = FreeAxis::slide(FREE_SLOTS);
                free.rows(&mut rows, g.slide_along(0), limits, motor, state, h);
            }
            Rows::Spring { .. } => {}
            Rows::Custom(axes) => {
                g.custom_held(&mut rows, &axes, lever);
                for (k, axis) in axes.iter().enumerate() {
                    if axis.is_locked() {
                        continue;
                    }
                    let (at, free) = g.position(k, lever);
                    let motor = match axis.drive {
                        Some(AxisDrive::Motor {
                            velocity,
                            max_force,
                        }) => Some(Motor {
                            velocity,
                            max_force,
                        }),
                        _ => None,
                    };
                    free.rows(&mut rows, at, axis.limits(), motor, state, h);
                }
            }
        }
        rows
    }

    /// The spring drives of a custom joint's axes: each one's position row
    /// and its stiffness, damping and target in that row's units.
    fn axis_springs(&self, bodies: &[BodyView]) -> Vec<AxisSpring> {
        let Rows::Custom(axes) = &self.rows else {
            return Vec::new();
        };
        let [a, b] = self.views(bodies);
        let g = Geometry::new(self, &a, &b);
        (axes.iter().enumerate())
            .filter_map(|(k, axis)| match axis.acting_drive() {
                Some(AxisDrive::Spring {
                    target,
                    stiffness,
                    damping,
                }) => {
                    let (at, free) = g.position(k, self.lever);
                    let per = 1.0 / (free.unit * free.unit);
                    Some(AxisSpring {
                        slot: free.slots[2],
                        at,
                        free,
                        target: target * free.unit,
                        stiffness: stiffness * per,
                        damping: damping * per,
                    })
                }
                _ => None,
            })
            .collect()
    }

    /// At the start of a substep (bodies where they started it): keeps
    /// each row's error and warm-starts its force and stiffness (paper,
    /// eq. 19).
    pub fn start_step(&self, state: &mut JointState, bodies: &[BodyView], h: f32) {
        use tuning::*;
        if state.broken || !self.on {
            return;
        }
        if let Rows::Spring { .. } = self.rows {
            state.c0[LIN] = self.spring(bodies).map_or(0.0, |s| s.c);
            return;
        }
        let (lo, hi) = (PENALTY_MIN * self.scale, PENALTY_MAX * self.scale);
        // The motor's row measures from where the joint is now.
        let mut fresh = state.clone();
        fresh.c0 = [0.0; ROWS];
        let rows = self.rows(bodies, &fresh, h);
        for (k, row) in rows.iter().enumerate() {
            match row {
                Some(row) => {
                    state.c0[k] = if is_motor(k) { row.at } else { row.c };
                    state.lambda[k] *= ALPHA * GAMMA;
                    state.penalty[k] = (state.penalty[k] * GAMMA).clamp(lo, hi);
                }
                None => {
                    state.lambda[k] = 0.0;
                    state.penalty[k] = 0.0;
                }
            }
        }
        // A spring axis has no row; its motor's slot keeps where it was.
        for spring in self.axis_springs(bodies) {
            state.c0[spring.slot] = spring.at.c;
        }
    }

    /// Adds the joint's forces on `body` and their stiffness to its system
    /// (paper, eqs. 5 and 6).
    pub fn stamp(
        &self,
        state: &JointState,
        body: u32,
        bodies: &[BodyView],
        h: f32,
        sys: &mut System6,
        rhs: &mut [Vector; 2],
    ) {
        if state.broken || !self.on {
            return;
        }
        let which = usize::from(self.bodies[0] != Some(body));
        if let Rows::Spring {
            stiffness, damping, ..
        } = self.rows
        {
            if let Some(s) = self.spring(bodies) {
                let k = stiffness + damping / h;
                let f = stiffness * s.c + damping * (s.c - state.c0[LIN]) / h;
                let (lin, ang) = s.jacobian(which);
                add(sys, rhs, lin, ang, k, f);
            }
            return;
        }
        let rows = self.rows(bodies, state, h);
        let mut world_forces = [0.0; 3];
        for (k, row) in rows.iter().enumerate() {
            let Some(row) = row else { continue };
            let f = force(row, state, k);
            if row.one_sided() && f == 0.0 && state.lambda[k] == 0.0 && state.c0[k] > 0.0 {
                continue; // a limit not reached adds nothing
            }
            if k < ANG {
                world_forces[k] = f;
            }
            let (lin, ang) = row.jacobian(which);
            add(sys, rhs, lin, ang, state.penalty[k], f);
        }
        for spring in self.axis_springs(bodies) {
            let free = spring.free;
            let c = free.wrap(spring.at.c - spring.target);
            let moved = free.wrap(spring.at.c - state.c0[spring.slot]);
            let f = spring.stiffness * c + spring.damping * moved / h;
            let (lin, ang) = spring.at.jacobian(which);
            add(sys, rhs, lin, ang, spring.stiffness + spring.damping / h, f);
        }
        // A ball joint's arm turns with the body: the reference's diagonal
        // stand-in for that part of the Hessian keeps it stable.
        if self.linear_rows_in_world() {
            let [a, b] = self.views(bodies);
            let arm = if which == 0 {
                a.q * self.r[0]
            } else {
                -(b.q * self.r[1])
            };
            sys.ang += geometric_stiffness(Vector::from_array(world_forces), arm);
        }
    }

    fn linear_rows_in_world(&self) -> bool {
        match &self.rows {
            Rows::Fixed | Rows::Ball | Rows::Hinge { .. } => true,
            Rows::Custom(axes) => all_moves_locked(axes),
            _ => false,
        }
    }

    /// After a sweep: keeps each row's force, ramps up the stiffness of
    /// rows that still don't hold (paper, eq. 16), and breaks the joint
    /// when its force or torque passes the limit.
    pub fn update(&self, state: &mut JointState, bodies: &[BodyView], h: f32) {
        use tuning::*;
        if state.broken || !self.on || matches!(self.rows, Rows::Spring { .. }) {
            return;
        }
        let (beta, hi) = (BETA * self.scale, PENALTY_MAX * self.scale);
        let rows = self.rows(bodies, state, h);
        for (k, row) in rows.iter().enumerate() {
            let Some(row) = row else { continue };
            let f = force(row, state, k);
            state.lambda[k] = f;
            let capped = f <= row.lo || f >= row.hi;
            let reached = !row.one_sided() || f < 0.0;
            if reached && !(capped && is_motor(k)) {
                let c = stabilised(row, state, k);
                state.penalty[k] = (state.penalty[k] + beta * c.abs()).min(hi);
            }
        }
        let (force, torque) = self.load(state);
        if force > self.break_force || torque > self.break_torque {
            *state = JointState {
                broken: true,
                ..JointState::default()
            };
        }
    }

    /// The force (N) and torque (N·m) the joint holds with now.
    fn load(&self, state: &JointState) -> (f32, f32) {
        let l = &state.lambda;
        let mut lin = l[LIN] * l[LIN] + l[LIN + 1] * l[LIN + 1] + l[LIN + 2] * l[LIN + 2];
        let mut ang = l[ANG] * l[ANG] + l[ANG + 1] * l[ANG + 1] + l[ANG + 2] * l[ANG + 2];
        let free = l[LOWER] * l[LOWER] + l[UPPER] * l[UPPER] + l[MOTOR] * l[MOTOR];
        match self.rows {
            Rows::Hinge { .. } => ang += free,
            Rows::Slider { .. } => lin += free,
            Rows::Custom(_) => {
                for k in 0..AXIS_COUNT {
                    let held: f32 = [CUSTOM_LOWER, CUSTOM_UPPER, CUSTOM_MOTOR]
                        .iter()
                        .map(|slot| l[slot + k] * l[slot + k])
                        .sum();
                    if k < FIRST_TURN {
                        lin += held
                    } else {
                        ang += held
                    }
                }
            }
            _ => {}
        }
        (lin.sqrt(), ang.sqrt() * self.lever)
    }

    /// The spring's stretch and direction now, if its anchors are apart.
    fn spring(&self, bodies: &[BodyView]) -> Option<SpringNow> {
        let Rows::Spring { rest, .. } = self.rows else {
            return None;
        };
        let [a, b] = self.views(bodies);
        let ra = a.q * self.r[0];
        let rb = b.q * self.r[1];
        let d = (a.x + ra) - (b.x + rb);
        let length = d.length();
        if length <= 1.0e-6 {
            return None;
        }
        Some(SpringNow {
            c: length - rest,
            n: d / length,
            ra,
            rb,
        })
    }
}

struct SpringNow {
    c: f32,
    /// From B's anchor to A's.
    n: Vector,
    ra: Vector,
    rb: Vector,
}

impl SpringNow {
    fn jacobian(&self, which: usize) -> (Vector, Vector) {
        if which == 0 {
            (self.n, self.ra.cross(self.n))
        } else {
            (-self.n, self.rb.cross(-self.n))
        }
    }
}

/// One scalar constraint: its error, how it changes as each body moves
/// (`lin` for A; B's is `-lin`), and the bounds of its force.
#[derive(Clone, Copy, Debug)]
struct Row {
    c: f32,
    lin: Vector,
    ang_a: Vector,
    ang_b: Vector,
    lo: f32,
    hi: f32,
    /// Held axes and limits are corrected over later steps (`ALPHA`); a
    /// motor is not.
    stabilised: bool,
    /// For the motor: where the joint is (angle at the lever, or slide).
    at: f32,
}

impl Row {
    fn held(c: f32, lin: Vector, ang_a: Vector, ang_b: Vector) -> Row {
        Row {
            c,
            lin,
            ang_a,
            ang_b,
            lo: f32::NEG_INFINITY,
            hi: f32::INFINITY,
            stabilised: true,
            at: 0.0,
        }
    }

    fn one_sided(&self) -> bool {
        self.hi == 0.0 && self.lo == f32::NEG_INFINITY
    }

    fn jacobian(&self, which: usize) -> (Vector, Vector) {
        if which == 0 {
            (self.lin, self.ang_a)
        } else {
            (-self.lin, self.ang_b)
        }
    }

    fn negated(self) -> Row {
        Row {
            c: -self.c,
            lin: -self.lin,
            ang_a: -self.ang_a,
            ang_b: -self.ang_b,
            ..self
        }
    }
}

/// The row's error with the start error eased out (held rows always,
/// limits only when they started past it, like contacts).
fn stabilised(row: &Row, state: &JointState, k: usize) -> f32 {
    let c0 = state.c0[k];
    if row.stabilised && (!row.one_sided() || c0 < 0.0) {
        row.c - tuning::ALPHA * c0
    } else {
        row.c
    }
}

fn force(row: &Row, state: &JointState, k: usize) -> f32 {
    let f = state.penalty[k] * stabilised(row, state, k) + state.lambda[k];
    f.clamp(row.lo, row.hi)
}

fn add(sys: &mut System6, rhs: &mut [Vector; 2], lin: Vector, ang: Vector, k: f32, f: f32) {
    sys.lin += outer(lin, lin) * k;
    sys.ang += outer(ang, ang) * k;
    sys.cross += outer(ang, lin) * k;
    rhs[0] += lin * f;
    rhs[1] += ang * f;
}

/// The reference's `diagonalize` of the ball joint's geometric stiffness
/// for forces `f` along the world axes at arm `v`: the column lengths of
/// `Σₖ fₖ (v eₖᵀ − vₖ I)`.
fn geometric_stiffness(f: Vector, v: Vector) -> Matrix {
    let fv = f.dot(v);
    let col = |j: usize| {
        let mut c = v * f[j];
        c[j] -= fv;
        c.length()
    };
    Matrix::from_diagonal(Vector::new(col(0), col(1), col(2)))
}

/// Whether row `k` is a motor's (its force is capped, its error never
/// eased out).
fn is_motor(k: usize) -> bool {
    k == MOTOR || (CUSTOM_MOTOR..ROWS).contains(&k)
}

/// Whether a custom joint holds all three moves.
fn all_moves_locked(axes: &JointAxes) -> bool {
    axes[..FIRST_TURN].iter().all(|a| a.is_locked())
}

/// A custom joint's spring drive on one axis, in its row's units.
struct AxisSpring {
    /// The motor slot whose `c0` keeps where the axis was.
    slot: usize,
    at: Row,
    free: FreeAxis,
    target: f32,
    stiffness: f32,
    damping: f32,
}

/// An axis free to move or turn: the rows its limits and motor go in, and
/// what one metre or radian is in its position row.
#[derive(Clone, Copy, Debug)]
struct FreeAxis {
    /// Lower limit, upper limit and motor rows.
    slots: [usize; 3],
    unit: f32,
    turning: bool,
}

impl FreeAxis {
    fn slide(slots: [usize; 3]) -> FreeAxis {
        FreeAxis {
            slots,
            unit: 1.0,
            turning: false,
        }
    }

    fn turn(slots: [usize; 3], lever: f32) -> FreeAxis {
        FreeAxis {
            slots,
            unit: lever,
            turning: true,
        }
    }

    /// The limit and motor rows of the axis at `at`, its position as a row
    /// (angle times the lever, or slide).
    fn rows(
        &self,
        rows: &mut [Option<Row>; ROWS],
        at: Row,
        limits: Option<[f32; 2]>,
        motor: Option<Motor>,
        state: &JointState,
        h: f32,
    ) {
        let [lower, upper, motor_slot] = self.slots;
        let unit = self.unit;
        if let Some([lo, hi]) = limits {
            let below = Row {
                c: at.c - lo * unit,
                hi: 0.0,
                ..at
            };
            rows[lower] = Some(below);
            let above = Row {
                c: at.c - hi * unit,
                ..at
            }
            .negated();
            rows[upper] = Some(Row { hi: 0.0, ..above });
        }
        if let Some(m) = motor {
            let cap = m.max_force / unit;
            // How far it moved since the substep began, against how far
            // the motor wants it to.
            let moved = self.wrap(at.c - state.c0[motor_slot]);
            rows[motor_slot] = Some(Row {
                c: moved - m.velocity * h * unit,
                lo: -cap,
                hi: cap,
                stabilised: false,
                at: at.c,
                ..at
            });
        }
    }

    /// A turn's difference (at the lever) brought back into a half turn
    /// each way; a slide is left alone.
    fn wrap(&self, delta: f32) -> f32 {
        use std::f32::consts::{PI, TAU};
        if !self.turning {
            return delta;
        }
        let turns = delta / self.unit;
        let wrapped = turns - TAU * ((turns + PI) / TAU).floor();
        wrapped * self.unit
    }
}

/// Where both sides of a joint are now.
struct Geometry {
    /// The anchors relative to each centre of mass, world axes.
    ra: Vector,
    rb: Vector,
    /// A's anchor minus B's.
    d: Vector,
    /// The joint frame as each body carries it.
    frame_a: Rotation,
    frame_b: Rotation,
}

impl Geometry {
    fn new(j: &Joint, a: &BodyView, b: &BodyView) -> Geometry {
        let ra = a.q * j.r[0];
        let rb = b.q * j.r[1];
        Geometry {
            ra,
            rb,
            d: (a.x + ra) - (b.x + rb),
            frame_a: a.q * j.f[0],
            frame_b: b.q * j.f[1],
        }
    }

    fn linear(&self, axis: Vector) -> Row {
        Row::held(
            axis.dot(self.d),
            axis,
            self.ra.cross(axis),
            self.rb.cross(-axis),
        )
    }

    /// The anchors held together along the world axes.
    fn linear_world(&self, rows: &mut [Option<Row>; ROWS]) {
        for (k, axis) in [Vector::X, Vector::Y, Vector::Z].into_iter().enumerate() {
            rows[LIN + k] = Some(self.linear(axis));
        }
    }

    /// The anchors held together across the slider's axis.
    fn slider_sideways(&self, rows: &mut [Option<Row>; ROWS]) {
        rows[LIN + 1] = Some(self.linear(self.frame_a * Vector::Y));
        rows[LIN + 2] = Some(self.linear(self.frame_a * Vector::Z));
    }

    /// How far B slid from A along frame axis `k`, as a row.
    fn slide_along(&self, k: usize) -> Row {
        let x = self.frame_a * FRAME_AXES[k];
        Row::held(-x.dot(self.d), -x, self.ra.cross(-x), self.rb.cross(x))
    }

    /// Axis `k` of a custom joint (moves first, then turns): its position
    /// as a row and how it is free.
    fn position(&self, k: usize, lever: f32) -> (Row, FreeAxis) {
        let slots = [CUSTOM_LOWER + k, CUSTOM_UPPER + k, CUSTOM_MOTOR + k];
        if k < FIRST_TURN {
            (self.slide_along(k), FreeAxis::slide(slots))
        } else {
            let turn = k - FIRST_TURN;
            (self.angle_about(turn, lever), FreeAxis::turn(slots, lever))
        }
    }

    /// The held rows of a custom joint: its locked moves along the frame
    /// axes (all three: along the world's, like a ball joint), and its
    /// locked turns: all three like a fixed joint, two like a hinge's
    /// swing, one about its own frame axis.
    fn custom_held(&self, rows: &mut [Option<Row>; ROWS], axes: &JointAxes, lever: f32) {
        if all_moves_locked(axes) {
            self.linear_world(rows);
        } else {
            for (k, axis) in axes[..FIRST_TURN].iter().enumerate() {
                if axis.is_locked() {
                    rows[LIN + k] = Some(self.linear(self.frame_a * FRAME_AXES[k]));
                }
            }
        }
        let turns = &axes[FIRST_TURN..];
        let free: Vec<usize> = (0..3).filter(|&k| !turns[k].is_locked()).collect();
        match free[..] {
            [] => self.angular_world(rows, lever),
            [one] => self.swing_about(one, rows, lever),
            _ => {
                let e = rotation_between(self.frame_a, self.frame_b);
                for k in (0..3).filter(|&k| turns[k].is_locked()) {
                    let axis = self.frame_a * FRAME_AXES[k];
                    rows[ANG + k] = Some(Row::held(
                        lever * axis.dot(e),
                        Vector::ZERO,
                        -axis * lever,
                        axis * lever,
                    ));
                }
            }
        }
    }

    /// Both frames turned alike, about every world axis.
    fn angular_world(&self, rows: &mut [Option<Row>; ROWS], lever: f32) {
        let e = rotation_between(self.frame_a, self.frame_b);
        for (k, axis) in [Vector::X, Vector::Y, Vector::Z].into_iter().enumerate() {
            rows[ANG + k] = Some(Row::held(
                lever * axis.dot(e),
                Vector::ZERO,
                -axis * lever,
                axis * lever,
            ));
        }
    }

    /// The hinge axes kept in line (B's X across A's Y and Z).
    fn hinge_swing(&self, rows: &mut [Option<Row>; ROWS], lever: f32) {
        self.swing_about(0, rows, lever);
    }

    /// Frame axis `free` of both sides kept in line: B's across A's other
    /// two axes.
    fn swing_about(&self, free: usize, rows: &mut [Option<Row>; ROWS], lever: f32) {
        let swing = (self.frame_a * FRAME_AXES[free]).cross(self.frame_b * FRAME_AXES[free]);
        for k in (0..3).filter(|&k| k != free) {
            let axis = self.frame_a * FRAME_AXES[k];
            rows[ANG + k] = Some(Row::held(
                lever * axis.dot(swing),
                Vector::ZERO,
                -axis * lever,
                axis * lever,
            ));
        }
    }

    /// B's turn against A about the hinge axis, at the lever, as a row.
    fn hinge_angle(&self, lever: f32) -> Row {
        self.angle_about(0, lever)
    }

    /// B's turn against A about frame axis `k` (the twist about it), at
    /// the lever, as a row.
    fn angle_about(&self, k: usize, lever: f32) -> Row {
        let mut rel = self.frame_a.conjugate() * self.frame_b;
        if rel.w < 0.0 {
            rel = -rel;
        }
        let part = [rel.x, rel.y, rel.z][k];
        let angle = 2.0 * part.atan2(rel.w);
        let axis = self.frame_a * FRAME_AXES[k];
        Row::held(lever * angle, Vector::ZERO, -axis * lever, axis * lever)
    }
}

/// The joints' starting states, one per joint.
pub(crate) fn fresh_states(joints: &[Joint]) -> Vec<JointState> {
    joints.iter().map(|_| JointState::default()).collect()
}

/// Constraints broken so far, in id order (joints are in id order).
pub(crate) fn broken(joints: &[Joint], states: &[JointState]) -> Vec<ConstraintId> {
    joints
        .iter()
        .zip(states)
        .filter(|(_, s)| s.broken)
        .map(|(j, _)| j.id)
        .collect()
}

/// Whether any joint is a custom one: its rows past [`STORED_ROWS`] then
/// go into the snapshot.
pub(crate) fn any_custom(joints: &[Joint]) -> bool {
    joints.iter().any(|j| matches!(j.rows, Rows::Custom(_)))
}

/// The rows past [`STORED_ROWS`] of each custom joint, in joint order.
pub(crate) fn custom_rows(joints: &[Joint], states: &[JointState]) -> Vec<CustomRows> {
    let tail = |rows: &[f32; ROWS]| {
        let mut out = [0.0; ROWS - STORED_ROWS];
        out.copy_from_slice(&rows[STORED_ROWS..]);
        out
    };
    (joints.iter().zip(states))
        .filter(|(j, _)| matches!(j.rows, Rows::Custom(_)))
        .map(|(_, s)| CustomRows {
            penalty: tail(&s.penalty),
            lambda: tail(&s.lambda),
            c0: tail(&s.c0),
        })
        .collect()
}

/// Puts back what [`custom_rows`] took; `false` when the counts differ.
pub(crate) fn put_custom_rows(
    joints: &[Joint],
    states: &mut [JointState],
    rows: &[CustomRows],
) -> bool {
    let custom =
        (joints.iter().zip(states.iter_mut())).filter(|(j, _)| matches!(j.rows, Rows::Custom(_)));
    let mut given = rows.iter();
    for (_, state) in custom {
        let Some(r) = given.next() else {
            return false;
        };
        state.penalty[STORED_ROWS..].copy_from_slice(&r.penalty);
        state.lambda[STORED_ROWS..].copy_from_slice(&r.lambda);
        state.c0[STORED_ROWS..].copy_from_slice(&r.c0);
    }
    given.next().is_none()
}
