//! Cloth, rope and soft-body points attached to bodies
//! (`ClothDesc::attachments`): a rope tied to a crane hook and a load, a
//! flag on a pole, a sail on a boat, a soft ball glued to a stick.
//!
//! An attached point keeps its place on the body: its place in the body's
//! frame at the start frame. On a body the cloth can't move (static,
//! kinematic, or a dynamic one it doesn't carry this frame) the point is
//! put there every substep, like a pinned point on its pin frame. On a
//! dynamic body the pull goes both ways. The points on one body share its
//! mass while the springs are solved, each weighing its share of the body
//! on top of its own, so a light rope can't stretch away from a heavy load
//! (a chain of light points pulling on a heavy end barely holds it) and a
//! body held by many points isn't counted many times. Every substep each
//! point starts on the body; how far the springs and contacts then move
//! it is how far the body has to follow there. The body takes all its
//! points' moves at once ([`follow_points`]): points pulling evenly move
//! it along, one point off its centre also turns it (`Carried::take_push`,
//! as for cloth that pushes a body, `cloth_couple.rs`). At the end of the
//! frame the solver's body is moved to where the cloth left it.
//!
//! Own design. One thread, attachments in order: the same input gives the
//! same bits.

use parry3d::math::{Matrix, Vector};

use crate::carry::Afloat;
use crate::cloth::ClothDesc;
use crate::rapier_solver::rapier_pose;
use crate::results::FrameState;
use crate::setup::{BodyId, BodyKind, SimSetup};

/// Shorter than this a pull counts as none.
const TINY: f32 = 1.0e-9;

/// One attached point as the cloth world keeps it.
#[derive(Clone, Debug)]
pub(crate) struct Attached {
    pub point: u32,
    pub body: BodyId,
    /// Its place in the body's frame (about the body's origin).
    pub local: Vector,
    /// The body's turn at the start (strand roots turn with the body
    /// from it, strand_run.rs).
    pub start_turn: parry3d::math::Rotation,
    /// Whether the body is dynamic, so the pull goes both ways.
    pub dynamic: bool,
    /// The body's mass as this cloth sees it, kg (0 when it isn't
    /// dynamic): times [`Attached::share`]'s count of cloths.
    pub mass: f32,
    /// The share of the body's mass this point carries: the body's mass
    /// (as this cloth sees it) over the number of points of this cloth
    /// attached to it, so the springs weigh the body once however many
    /// points hold it.
    pub share: f32,
    /// 1 over how many cloths are attached to the body. The cloths step
    /// one after another from the same start, and each moved the body as
    /// if it hung there alone: with several leaves round one core, they
    /// all corrected the same sag and threw the core off together. Each
    /// now gives its share, and sees the body that much heavier.
    pub cloth_share: f32,
}

/// Every attached point of `desc`, with its place on its body at the
/// start; `mass_of` gives a dynamic body's mass.
pub(crate) fn attached(
    desc: &ClothDesc,
    setup: &SimSetup,
    mass_of: impl Fn(BodyId) -> f32,
) -> Vec<Attached> {
    let mut out = Vec::new();
    for a in &desc.attachments {
        let Some(body) = setup.bodies.iter().find(|b| b.id == a.body) else {
            continue;
        };
        let start = rapier_pose(body.start_pose);
        let dynamic = body.kind == BodyKind::Dynamic;
        let mass = if dynamic { mass_of(a.body) } else { 0.0 };
        let sharing = (setup.cloths.iter())
            .filter(|c| {
                c.attachments
                    .iter()
                    .any(|t| t.body == a.body && !t.points.is_empty())
            })
            .count()
            .max(1) as f32;
        for &point in &a.points {
            let Some(p) = desc.points.get(point as usize) else {
                continue;
            };
            out.push(Attached {
                point,
                body: a.body,
                local: start.inverse().transform_point(Vector::from_array(*p)),
                start_turn: start.rotation,
                dynamic: dynamic && mass > 0.0,
                mass: mass * sharing,
                share: mass * sharing,
                cloth_share: 1.0 / sharing,
            });
        }
    }
    out.sort_by_key(|a| a.point);
    out.dedup_by_key(|a| a.point);
    share_out(&mut out);
    out
}

/// Spreads each body's mass over the points attached to it.
fn share_out(attached: &mut [Attached]) {
    let counts: Vec<usize> = (attached.iter())
        .map(|a| attached.iter().filter(|b| b.body == a.body).count())
        .collect();
    for (a, count) in attached.iter_mut().zip(counts) {
        a.share = a.mass / count.max(1) as f32;
    }
}

/// A body's mass from its mass setting and its colliders' shapes.
pub(crate) fn body_mass<'a>(
    spec: crate::setup::MassSpec,
    shapes: impl Iterator<Item = &'a rapier3d::parry::shape::SharedShape>,
) -> f32 {
    match spec {
        crate::setup::MassSpec::Mass(kg) => kg,
        crate::setup::MassSpec::Density(rho) => shapes.map(|s| s.mass_properties(rho).mass()).sum(),
    }
}

/// The inverse masses the springs see: an attached point on a body the
/// cloth can't move holds still (0), one on a dynamic body weighs the
/// point and its share of the body together.
pub(crate) fn weigh(attached: &[Attached], mass: &[f32], inv_mass: &mut [f32]) {
    for a in attached {
        let i = a.point as usize;
        if i >= inv_mass.len() {
            continue;
        }
        inv_mass[i] = if a.dynamic {
            1.0 / (mass[i] + a.share).max(TINY)
        } else {
            0.0
        };
    }
}

/// Puts every attached point on its body `t` through the frame from
/// `before` to `now` (`posed` has the bodies there when the cloth carries
/// some) and returns those places; a body that isn't in the frame leaves
/// its point as it is (`None`).
pub(crate) fn snap(
    attached: &[Attached],
    posed: Option<&FrameState>,
    (before, now): (&FrameState, &FrameState),
    t: f32,
    x: &mut [Vector],
) -> Vec<Option<Vector>> {
    attached
        .iter()
        .map(|a| {
            let pose = pose_at(a, posed, (before, now), t)?;
            let at = pose.transform_point(a.local);
            if let Some(p) = x.get_mut(a.point as usize) {
                *p = at;
            }
            Some(at)
        })
        .collect()
}

/// Where `a`'s body is `t` through the frame: as carried (`posed`), else
/// between its poses at the frame's two ends.
fn pose_at(
    a: &Attached,
    posed: Option<&FrameState>,
    (before, now): (&FrameState, &FrameState),
    t: f32,
) -> Option<rapier3d::math::Pose> {
    Some(match posed {
        Some(state) => rapier_pose(state.body(a.body)?.pose),
        None => {
            let b = now.body(a.body)?;
            crate::particle_world::blend(before.body(a.body).unwrap_or(b), b, t)
        }
    })
}

/// How far `a`'s body has turned since the start, `t` through the frame.
pub(crate) fn turned(
    a: &Attached,
    posed: Option<&FrameState>,
    (before, now): (&FrameState, &FrameState),
    t: f32,
) -> Option<parry3d::math::Rotation> {
    let pose = pose_at(a, posed, (before, now), t)?;
    Some(pose.rotation * a.start_turn.conjugate())
}

/// Moves every attached point on a body the cloth carries on by what the
/// cloth has given that body so far, over the substep of `dt` seconds
/// (`anchors` and `x`): where the body is about to be, which
/// `Afloat::bodies_at` doesn't put it yet ([`Afloat::move_on`] moves it
/// after the step). Measured from where it was, a load the rope had just
/// caught moved on twice as fast as it should and bounced off the rope's
/// end every frame.
pub(crate) fn lead(
    attached: &[Attached],
    afloat: &Afloat,
    dt: f32,
    anchors: &mut [Option<Vector>],
    x: &mut [Vector],
) {
    for (a, anchor) in attached.iter().zip(anchors.iter_mut()) {
        let Some(at) = anchor.as_mut() else {
            continue;
        };
        let Some(n) = a.dynamic.then(|| afloat.holding(a.body)).flatten() else {
            continue;
        };
        let (dv, dw) = afloat.carried[n].changed();
        let ahead = (dv + dw.cross(*at - afloat.com[n])) * dt;
        if !ahead.is_finite() {
            continue;
        }
        *at += ahead;
        if let Some(p) = x.get_mut(a.point as usize) {
            *p = *at;
        }
    }
}

/// The springs and contacts have moved the points this substep of `dt`
/// seconds: each dynamic body the cloth carries changes its motion so that
/// its attached points move as they were moved off it (how far each one
/// moved off its place on the body, over `dt`), all of them at once
/// ([`follow_points`]), and is moved onto them (on average, when it has
/// several). The spring solve already moved each point as heavy as the
/// point and its share of the body. A body the cloth doesn't carry keeps
/// its point instead.
pub(crate) fn pull(
    attached: &[Attached],
    anchors: &[Option<Vector>],
    afloat: &mut Afloat,
    dt: f32,
    x: &mut [Vector],
) {
    let bodies = afloat.carried.len();
    let mut gaps = vec![(Vector::ZERO, 0u32); bodies];
    let mut moves: Vec<Vec<PointMove>> = vec![Vec::new(); bodies];
    let mut cloth_shares = vec![1.0f32; bodies];
    for (a, anchor) in attached.iter().zip(anchors) {
        let i = a.point as usize;
        let (Some(anchor), Some(p)) = (*anchor, x.get(i).copied()) else {
            continue;
        };
        let carried = a.dynamic.then(|| afloat.holding(a.body)).flatten();
        let Some(n) = carried else {
            x[i] = anchor;
            continue;
        };
        let gap = p - anchor;
        gaps[n].0 += gap;
        gaps[n].1 += 1;
        cloth_shares[n] = a.cloth_share;
        let arm = anchor - afloat.com[n];
        let velocity = gap / dt;
        if velocity.is_finite() {
            moves[n].push(PointMove {
                arm,
                velocity,
                share: a.share,
            });
        }
    }
    for (n, ((gap, count), moves)) in gaps.into_iter().zip(moves).enumerate() {
        if count == 0 {
            continue;
        }
        // This cloth sees the body as heavy as all the cloths on it, and
        // gives it its share of what that body would do.
        let (m, cloth) = (afloat.carried[n].mover(), cloth_shares[n]);
        if let Some((push, spin)) = follow_points(m.mass / cloth, m.inertia * (1.0 / cloth), &moves)
        {
            afloat.carried[n].take_push(push * cloth, spin * cloth, dt);
        }
        afloat.settle(n, gap / count as f32 * cloth, dt);
    }
}

/// How much more weight than the body itself the points' motions get in
/// [`follow_points`]: enough that the body follows them closely.
const FOLLOW_WEIGHT: f32 = 1.0e4;

/// An attached point's motion off its body this substep.
#[derive(Clone, Copy)]
struct PointMove {
    /// From the body's centre of mass.
    arm: Vector,
    velocity: Vector,
    /// Its share of the body's mass.
    share: f32,
}

/// The impulse and its moment about the centre of mass that change a body
/// of `mass` and world `inertia` so its points move as `moves` ask. The
/// body moves along with its points as closely as their weight lets it
/// (each weighted by its share): points pulling evenly move it along.
/// What is left of each point's motion turns it as a push of the point's
/// share of the body at its arm would, so one point off the centre turns
/// it as much as its arm lets it. Matched exactly, the points' motions
/// turned the body too: leaves tied a centimetre or two from a lettuce
/// core's centre made its turn from their rounding noise, which spun the
/// core up to 75 rad/s and threw it off the floor. `None` when nothing
/// pulls.
fn follow_points(mass: f32, inertia: Matrix, moves: &[PointMove]) -> Option<(Vector, Vector)> {
    if moves.iter().all(|p| p.velocity.length() <= TINY) {
        return None;
    }
    let (mut weight, mut lin) = (0.0f32, Vector::ZERO);
    for p in moves {
        let w = FOLLOW_WEIGHT * p.share;
        weight += w;
        lin += p.velocity * w;
    }
    let dv = lin / (mass + weight);
    // The points as masses on the body: they add their share at their arm
    // to how hard it is to turn, and push it round with what of their
    // motion the body's move doesn't take.
    let (mut turning, mut moment) = (inertia, Vector::ZERO);
    for p in moves {
        let arm = skew(p.arm);
        turning += arm * arm.transpose() * p.share;
        moment += p.arm.cross((p.velocity - dv) * p.share);
    }
    let dw = (turning.determinant().abs() > 0.0).then(|| turning.inverse() * moment)?;
    let (push, spin) = (dv * mass, inertia * dw);
    (push.is_finite() && spin.is_finite()).then_some((push, spin))
}

/// `a × ·` as a matrix.
fn skew(a: Vector) -> Matrix {
    Matrix::from_cols(
        Vector::new(0.0, a.z, -a.y),
        Vector::new(-a.z, 0.0, a.x),
        Vector::new(a.y, -a.x, 0.0),
    )
}

/// Whether the cloth is attached to `body`: then it doesn't meet that
/// body at all. The two move as one; a cloth pushed out of the body it is
/// tied to (leaves round a lettuce core start inside it) pulled the body
/// after it through the ties, so the pair pushed itself along.
pub(crate) fn tied_to(attached: &[Attached], body: BodyId) -> bool {
    attached.iter().any(|a| a.body == body)
}

/// Two attached points and the most the cloth lets them be apart.
pub(crate) type Span = (u32, u32, f32);

/// Every pair of points attached to two different bodies, with how far
/// apart they are along the cloth at rest: `along(p)` gives the rest
/// distance along the cloth from point `p` to every point.
pub(crate) fn spans(attached: &[Attached], along: impl Fn(u32) -> Vec<f32>) -> Vec<Span> {
    let mut out = Vec::new();
    for (k, a) in attached.iter().enumerate() {
        let far = along(a.point);
        for b in &attached[k + 1..] {
            let most = far.get(b.point as usize).copied().unwrap_or(f32::INFINITY);
            if b.body != a.body && most.is_finite() {
                out.push((a.point, b.point, most));
            }
        }
    }
    out
}

/// Every free point held no farther from the nearest point tied to a
/// dynamic body than the cloth between them is long (`nearest` gives each
/// point's rest distance along the cloth to that point, and which point
/// it is). Like the tethers to pins, but the tied end gives too: a long
/// chain of light points tied to a heavy body passes on little of its pull
/// in a substep's one pass (each spring hands the next point the pull of a
/// point a thousandth of the body's weight), so ribbons and ropes
/// stretched under the load and the drag on a canopy never reached the
/// box under it. Held straight to the tied point, every point pulls on the
/// body with its own momentum. (For XPBD cloth: VBD solves each point
/// with its springs' full stiffness and holds such a chain already.)
pub(crate) fn tethers(attached: &[Attached], nearest: &[(f32, u32)]) -> Vec<Span> {
    (nearest.iter().enumerate())
        .filter(|&(i, &(most, tied))| {
            most.is_finite()
                && i as u32 != tied
                && attached
                    .binary_search_by_key(&(i as u32), |a| a.point)
                    .is_err()
        })
        .map(|(i, &(most, tied))| (i as u32, tied, most))
        .collect()
}

/// Keeps every pair of attached points no farther apart than the cloth
/// between them is long, moving each by its inverse mass `w` (one on a
/// body the cloth can't move doesn't move). A light rope can't stretch
/// away from a heavy load in a substep's few projections; this way the
/// load's point is held at the rope's length and the load follows it.
pub(crate) fn limit(spans: &[Span], w: &[f32], x: &mut [Vector]) {
    for &(a, b, most) in spans {
        let (a, b) = (a as usize, b as usize);
        let ws = w[a] + w[b];
        if ws <= 0.0 {
            continue;
        }
        let d = x[b] - x[a];
        let dist = d.length();
        if dist > most && dist > TINY {
            let over = (dist - most) / dist;
            x[a] += d * (over * w[a] / ws);
            x[b] -= d * (over * w[b] / ws);
        }
    }
}

/// Per body a cloth is tied to, which of its points start too near that
/// body to meet it: inside it or within `reach` of it (leaves rooted
/// inside a lettuce core). The rest of the cloth still meets the body (a
/// strand rooted on a head doesn't swing into it), but doesn't push it:
/// the two move as one through the ties.
#[derive(Clone, Debug, Default)]
pub(crate) struct TiedStart(Vec<(BodyId, Vec<bool>)>);

/// How a cloth's point meets a body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Meets {
    /// Not tied to it: meets it and pushes it.
    Freely,
    /// Tied to it: meets it, without pushing it.
    Tied,
    /// Tied to it and started on or inside it: doesn't meet it.
    Not,
}

impl TiedStart {
    /// For each body of `attached`, which of `points` start within `reach`
    /// of it or inside it; `near(body, p)` says.
    pub(crate) fn new(
        attached: &[Attached],
        points: &[Vector],
        near: impl Fn(BodyId, Vector) -> bool,
    ) -> TiedStart {
        let mut bodies: Vec<BodyId> = attached.iter().map(|a| a.body).collect();
        bodies.sort();
        bodies.dedup();
        TiedStart(
            (bodies.into_iter())
                .map(|b| (b, points.iter().map(|&p| near(b, p)).collect()))
                .collect(),
        )
    }

    /// How point `i` meets `body`.
    pub(crate) fn meets(&self, body: BodyId, i: usize) -> Meets {
        match self.0.iter().find(|(b, _)| *b == body) {
            None => Meets::Freely,
            Some((_, near)) if near.get(i).copied().unwrap_or(true) => Meets::Not,
            Some(_) => Meets::Tied,
        }
    }

    /// How a triangle or span of points `ids` meets `body`: not when any
    /// of them doesn't.
    pub(crate) fn meets_all(&self, body: BodyId, ids: &[usize]) -> Meets {
        (ids.iter())
            .map(|&i| self.meets(body, i))
            .max_by_key(|m| *m as u8)
            .unwrap_or(Meets::Freely)
    }
}
