//! Coupled joints: one joint's motion follows another's by a factor
//! (`ConstraintDesc::follows`). A hinge that follows a hinge is a pair of
//! gears or a belt, a slider that follows a hinge is a rack and pinion,
//! a slider that follows a slider is a rope over a pulley or a block and
//! tackle. No teeth, belt or rope has to be modelled: the coupling holds
//! the two motions together, and the torque or force it takes passes
//! from one to the other both ways.
//!
//! Each joint is measured on its moving axis (a hinge's turn about X, a
//! slider's move along X, a custom joint's driven or first free axis),
//! A against B, 0 where the run started, as the joints themselves are.
//! Before every substep the coupling changes the velocities of the bodies
//! of both joints so that `follower = ratio × lead` moves on together,
//! and pulls back a share of what it has drifted apart, as one row
//! solved over all four bodies (several couplings are swept a few times,
//! so a train of gears holds too). Turns are counted on past a whole turn
//! ([`Couplings::seen`]), so a gear that has turned a hundred times still
//! meets its partner's tooth. Both solvers step it the same way.
//!
//! Every name here is Operandi's own and *provisional* (PHYS-Q60).

use parry3d::math::{Matrix, Rotation, Vector};
use serde::{Deserialize, Serialize};

use crate::constraint::{ConstraintDesc, ConstraintId, ConstraintKind};
use crate::error::{PhysicsError, Result};
use crate::joint_axes::FIRST_TURN;
use crate::setup::{BodyDesc, BodyId, Pose};

/// A joint following another one's motion (`ConstraintDesc::follows`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Follow {
    /// The joint it follows.
    pub lead: ConstraintId,
    /// Its own motion per unit of the lead's (m or rad per m or rad):
    /// −1 turns a gear of the same size the other way, −0.5 one twice as
    /// big, 0.05 slides a rack 5 cm per radian of its pinion.
    pub ratio: f32,
}

/// Share of the drift a substep pulls back.
const DRIFT_SHARE: f32 = 0.2;
/// Sweeps over all couplings per substep.
const SWEEPS: usize = 4;
/// Below this a row has no say.
const TINY: f32 = 1.0e-9;

/// A body as a coupling sees it at the start of a substep.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CoupledBody {
    /// Its origin and rotation (the pose its joints' frames ride on).
    pub origin: Vector,
    pub rotation: Rotation,
    /// Its centre of mass and velocities there.
    pub com: Vector,
    pub linear: Vector,
    pub angular: Vector,
    /// 0 for a body nothing moves.
    pub inv_mass: f32,
    /// In world space; zero for a body nothing turns.
    pub inv_inertia: Matrix,
}

/// One joint's side of a coupling: its bodies, where its frame sits on
/// each, and the axis that moves.
#[derive(Clone, Debug)]
struct Side {
    a: BodyId,
    b: Option<BodyId>,
    on_a: (Vector, Rotation),
    on_b: (Vector, Rotation),
    axis: usize,
}

#[derive(Clone, Debug)]
struct Link {
    follower: Side,
    lead: Side,
    ratio: f32,
}

/// Every coupling of a run.
#[derive(Clone, Debug, Default)]
pub(crate) struct Couplings {
    links: Vec<Link>,
    /// Each link's follower and lead, counted on past whole turns: the
    /// only state, kept in the solvers' snapshots.
    seen: Vec<[f32; 2]>,
}

/// The axis a joint moves on: a hinge's turn about X, a slider's move
/// along X, a custom joint's driven or first free axis.
pub(crate) fn moving_axis(kind: &ConstraintKind) -> Option<usize> {
    match kind {
        ConstraintKind::Hinge { .. } => Some(FIRST_TURN),
        ConstraintKind::Slider { .. } => Some(0),
        ConstraintKind::Custom { axes } => (axes.iter().position(|a| a.drive.is_some()))
            .or_else(|| axes.iter().position(|a| !a.is_locked())),
        _ => None,
    }
}

fn invalid(message: String) -> Result<()> {
    Err(PhysicsError::InvalidSetup(message))
}

/// Refuses a coupling whose lead is missing, itself, doesn't move on an
/// axis, or that leads round in a circle.
pub fn validate_follows(constraints: &[ConstraintDesc]) -> Result<()> {
    let find = |id: ConstraintId| constraints.iter().find(|c| c.id == id);
    for c in constraints {
        let Some(f) = c.follows else {
            continue;
        };
        let id = c.id.0;
        if !(f.ratio.is_finite() && f.ratio != 0.0) {
            return invalid(format!(
                "constraint {id} follows by a ratio that isn't a number"
            ));
        }
        let Some(lead) = find(f.lead) else {
            return invalid(format!(
                "constraint {id} follows missing constraint {}",
                f.lead.0
            ));
        };
        if moving_axis(&c.kind).is_none() || moving_axis(&lead.kind).is_none() {
            return invalid(format!(
                "constraint {id} and the one it follows must be hinges, sliders or custom joints with a free axis"
            ));
        }
        // Following a chain of leads must end, not come back.
        let mut at = lead;
        for _ in 0..=constraints.len() {
            if at.id == c.id {
                return invalid(format!("constraint {id} ends up following itself"));
            }
            match at.follows.and_then(|f| find(f.lead)) {
                Some(next) => at = next,
                None => break,
            }
        }
    }
    Ok(())
}

impl Couplings {
    /// The couplings of `constraints` between `bodies` at their start.
    pub fn new(constraints: &[ConstraintDesc], bodies: &[BodyDesc]) -> Couplings {
        let start = |id: BodyId| bodies.iter().find(|b| b.id == id).map(|b| b.start_pose);
        let side = |c: &ConstraintDesc| -> Option<Side> {
            let frame = pose(&c.frame);
            let on = |pose_of: Option<Pose>| {
                let (p, q) = pose_of
                    .as_ref()
                    .map_or((Vector::ZERO, Rotation::IDENTITY), pose);
                (q.inverse() * (frame.0 - p), q.inverse() * frame.1)
            };
            Some(Side {
                a: c.body_a,
                b: c.body_b,
                on_a: on(Some(start(c.body_a)?)),
                on_b: on(c.body_b.and_then(start)),
                axis: moving_axis(&c.kind)?,
            })
        };
        let mut links = Vec::new();
        for c in constraints {
            let Some(f) = c.follows else {
                continue;
            };
            let lead = constraints.iter().find(|l| l.id == f.lead);
            if let (Some(follower), Some(lead)) = (side(c), lead.and_then(side)) {
                links.push(Link {
                    follower,
                    lead,
                    ratio: f.ratio,
                });
            }
        }
        let seen = vec![[0.0; 2]; links.len()];
        Couplings { links, seen }
    }

    pub fn is_empty(&self) -> bool {
        self.links.is_empty()
    }

    /// Every body a coupling moves, each once.
    pub fn bodies(&self) -> Vec<BodyId> {
        let mut out: Vec<BodyId> = (self.links.iter())
            .flat_map(|l| [Some(l.follower.a), l.follower.b, Some(l.lead.a), l.lead.b])
            .flatten()
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// Puts the state behind a solver's snapshot `bytes`, with its length
    /// last; nothing when there are no couplings, so other snapshots stay
    /// as they were.
    pub fn seal(&self, bytes: &mut Vec<u8>) -> Result<()> {
        if self.is_empty() {
            return Ok(());
        }
        let state = postcard::to_stdvec(&self.seen)
            .map_err(|e| PhysicsError::Solver(format!("snapshot: {e}")))?;
        bytes.extend(&state);
        bytes.extend((state.len() as u32).to_le_bytes());
        Ok(())
    }

    /// Takes the state off the end of `bytes` (see [`Couplings::seal`])
    /// and gives back the solver's own part.
    pub fn unseal<'a>(&mut self, bytes: &'a [u8]) -> Result<&'a [u8]> {
        if self.is_empty() {
            return Ok(bytes);
        }
        let bad = || PhysicsError::Solver("restore: the snapshot has no couplings".into());
        let split = bytes.len().checked_sub(4).ok_or_else(bad)?;
        let len = u32::from_le_bytes(bytes[split..].try_into().map_err(|_| bad())?) as usize;
        let start = split.checked_sub(len).ok_or_else(bad)?;
        let seen: Vec<[f32; 2]> = postcard::from_bytes(&bytes[start..split]).map_err(|_| bad())?;
        if seen.len() != self.links.len() {
            return Err(bad());
        }
        self.seen = seen;
        Ok(&bytes[..start])
    }

    /// The velocity changes for one substep of `h` seconds: `bodies`
    /// gives each body of [`Couplings::bodies`] in that order (or `None`
    /// when it has gone). Returns each one's change (linear, angular).
    pub fn velocity_changes(
        &mut self,
        bodies: &[Option<CoupledBody>],
        h: f32,
    ) -> Vec<(Vector, Vector)> {
        let ids = self.bodies();
        let mut state: Vec<Option<CoupledBody>> = bodies.to_vec();
        let index = |id: BodyId| ids.binary_search(&id).ok();
        // Where each joint is now, counted on from what was seen.
        let mut errors = Vec::with_capacity(self.links.len());
        for (link, seen) in self.links.iter().zip(&mut self.seen) {
            let at = |s: &Side, was: f32| coordinate(s, &state, &index).map(|x| unwrap(s, x, was));
            let (Some(f), Some(l)) = (at(&link.follower, seen[0]), at(&link.lead, seen[1])) else {
                errors.push(None);
                continue;
            };
            *seen = [f, l];
            errors.push(Some(f - link.ratio * l));
        }
        for _ in 0..SWEEPS {
            for (link, error) in self.links.iter().zip(&errors) {
                if let Some(error) = error {
                    solve_link(link, *error, h, &index, &mut state);
                }
            }
        }
        (bodies.iter().zip(&state))
            .map(|(was, now)| match (was, now) {
                (Some(w), Some(n)) => (n.linear - w.linear, n.angular - w.angular),
                _ => (Vector::ZERO, Vector::ZERO),
            })
            .collect()
    }
}

/// One row over both joints: makes `follower − ratio × lead` move at the
/// speed that pulls a share of `error` back this substep.
fn solve_link(
    link: &Link,
    error: f32,
    h: f32,
    index: &impl Fn(BodyId) -> Option<usize>,
    state: &mut [Option<CoupledBody>],
) {
    let mut rows = Vec::with_capacity(4);
    jacobian(&link.follower, 1.0, index, state, &mut rows);
    jacobian(&link.lead, -link.ratio, index, state, &mut rows);
    let mut rate = 0.0;
    let mut stiff = 0.0;
    for &(n, lin, ang) in &rows {
        let b = state[n].as_ref().expect("in rows");
        rate += lin.dot(b.linear) + ang.dot(b.angular);
        stiff += lin.length_squared() * b.inv_mass + ang.dot(b.inv_inertia * ang);
    }
    if stiff <= TINY {
        return;
    }
    let lambda = -(rate + DRIFT_SHARE * error / h) / stiff;
    if !lambda.is_finite() {
        return;
    }
    for &(n, lin, ang) in &rows {
        let b = state[n].as_mut().expect("in rows");
        b.linear += lin * (b.inv_mass * lambda);
        b.angular += b.inv_inertia * ang * lambda;
    }
}

/// The rate of `side`'s coordinate as rows on its bodies, times `scale`:
/// (body index, linear part, angular part).
fn jacobian(
    side: &Side,
    scale: f32,
    index: &impl Fn(BodyId) -> Option<usize>,
    state: &[Option<CoupledBody>],
    rows: &mut Vec<(usize, Vector, Vector)>,
) {
    let Some((frame_a, frame_b)) = frames(side, state, index) else {
        return;
    };
    let k = side.axis % FIRST_TURN;
    let axis = frame_b.1 * unit(k);
    let turn = side.axis >= FIRST_TURN;
    let ends = [(Some(side.a), frame_a.0, 1.0), (side.b, frame_b.0, -1.0)];
    for (body, at, sign) in ends {
        let Some(n) = body.and_then(index) else {
            continue;
        };
        let Some(b) = state[n].as_ref() else {
            continue;
        };
        let (lin, ang) = if turn {
            (Vector::ZERO, axis)
        } else {
            (axis, (at - b.com).cross(axis))
        };
        rows.push((n, lin * (sign * scale), ang * (sign * scale)));
    }
}

/// Both of a side's frames in the world, or `None` when a body has gone.
#[allow(clippy::type_complexity)]
fn frames(
    side: &Side,
    state: &[Option<CoupledBody>],
    index: &impl Fn(BodyId) -> Option<usize>,
) -> Option<((Vector, Rotation), (Vector, Rotation))> {
    let place = |body: Option<BodyId>, on: (Vector, Rotation)| -> Option<(Vector, Rotation)> {
        let Some(body) = body else {
            return Some(on);
        };
        let b = state[index(body)?].as_ref()?;
        Some((b.origin + b.rotation * on.0, b.rotation * on.1))
    };
    Some((place(Some(side.a), side.on_a)?, place(side.b, side.on_b)?))
}

/// Where `side`'s joint is on its axis: metres along it or radians about
/// it, A against B (a turn only within half a turn either way).
fn coordinate(
    side: &Side,
    state: &[Option<CoupledBody>],
    index: &impl Fn(BodyId) -> Option<usize>,
) -> Option<f32> {
    let (a, b) = frames(side, state, index)?;
    let k = side.axis % FIRST_TURN;
    if side.axis < FIRST_TURN {
        return Some((b.1.inverse() * (a.0 - b.0))[k]);
    }
    let rel = b.1.inverse() * a.1;
    let along = Vector::new(rel.x, rel.y, rel.z)[k];
    let angle = 2.0 * along.atan2(rel.w);
    Some(wrap(angle))
}

/// `x` counted on from `was`: a turn takes the whole number of turns
/// that keeps it nearest; a move stays as it is.
fn unwrap(side: &Side, x: f32, was: f32) -> f32 {
    if side.axis < FIRST_TURN {
        return x;
    }
    let turns = ((was - x) / std::f32::consts::TAU).round();
    x + turns * std::f32::consts::TAU
}

/// An angle into −π … π.
fn wrap(angle: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    angle - tau * ((angle + std::f32::consts::PI) / tau).floor()
}

fn unit(k: usize) -> Vector {
    let mut v = Vector::ZERO;
    v[k % 3] = 1.0;
    v
}

fn pose(p: &Pose) -> (Vector, Rotation) {
    let [x, y, z, w] = p.rotation;
    (
        Vector::from_array(p.position),
        Rotation::from_xyzw(x, y, z, w).normalize(),
    )
}
