//! Contacts for the AVBD solver: finding touching collider pairs, keeping
//! each contact's force and stiffness from step to step, and the two
//! halves of the AVBD update (a body's share of the system, and the force
//! and stiffness update after each sweep over the bodies).
//!
//! The force model, warm start and stiffness ramp are ported from
//! avbd-demo3d (`manifold.cpp`) by Chris Giles, MIT licence; its notice is
//! in LICENSES/MIT-avbd-demo3d.txt. Contact points come from Parry instead
//! of the original's box-box test, so every collider shape works. Two
//! changes from the original, both so bodies settle where Rapier puts
//! them: a contact still apart is counted in full (the original eases
//! every error in by `1 - alpha`, which would hold bodies off the ground
//! by the look-ahead distance), and a contact that is apart with no force
//! adds no stiffness to its bodies' systems (see [`stamp`]).

use parry3d::bounding_volume::{Aabb, BoundingVolume};
use parry3d::math::{Pose, Vector};
use parry3d::query::{ContactManifold, DefaultQueryDispatcher, PersistentQueryDispatcher};
use parry3d::shape::SharedShape;
use serde::{Deserialize, Serialize};

use crate::avbd_math::{System6, outer, tangents};
use crate::setup::CollisionGroup;

/// The solver's tuning, from the avbd-demo3d defaults. The original runs
/// 1 kg bodies at 60 steps a second; the stiffness numbers here are scaled
/// by the lighter moving body's mass over the squared substep (see
/// [`stiffness_scale`]), so a 1000 kg cube at 96 substeps a second behaves
/// like the original's.
pub(crate) mod tuning {
    /// How much of a contact's starting overlap, or a joint's starting
    /// error, is left for later steps. Lower than the original's 0.99: at
    /// 1 % a substep an overlap left by a landing took over a second to go,
    /// and a stack fell asleep still sunk into itself (12 bricks: 8 mm; a
    /// bonded brick wall: 18 mm).
    pub const ALPHA: f32 = 0.95;
    /// How fast stiffness ramps up per metre of error, per kg.
    pub const BETA: f32 = 100_000.0;
    /// How much force and stiffness carry over to the next step.
    pub const GAMMA: f32 = 0.999;
    /// Stiffness bounds, per kg.
    pub const PENALTY_MIN: f32 = 1.0;
    pub const PENALTY_MAX: f32 = 1.0e10;
    /// A contact is never softer than this, per kg: with the stiffness
    /// scale, the lighter body's own mass over the squared substep, so a
    /// new contact holds from its first sweep. Starting at
    /// [`PENALTY_MIN`] it let every body in a stack sink about g·h² before
    /// the stiffness ramped up, whatever the bodies' size.
    pub const CONTACT_PENALTY_MIN: f32 = 1.0 / (REFERENCE_STEP * REFERENCE_STEP);
    /// A sliding contact moving less than this in a step sticks, metres.
    pub const STICK_THRESHOLD: f32 = 1.0e-5;
    /// Contacts are found this far apart (on top of both margins and how
    /// far the bodies may move in the substep), metres.
    pub const LOOK_AHEAD: f32 = 0.01;
    /// A contact whose normal turned more than this (a cosine, about 25°)
    /// since the last step starts afresh.
    pub const KEEP_NORMAL: f32 = 0.9;
    /// A sticking point's anchor that has moved this far off the contact
    /// plane (a ball rolled on) is dropped, metres.
    pub const RESEAT: f32 = 1.0e-4;
    /// The original's step, seconds.
    pub const REFERENCE_STEP: f32 = 1.0 / 60.0;
}

/// What the tuning's stiffness numbers are multiplied by for a pair whose
/// lighter moving body weighs `mass` kg, at `h` seconds a substep.
pub(crate) fn stiffness_scale(mass: f32, h: f32) -> f32 {
    let r = tuning::REFERENCE_STEP / h;
    mass * r * r
}

/// One contact point of a pair.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Point {
    /// Which features touch: sub-shapes, Parry's feature ids, and a count
    /// for points that share those (two corners on one face). A point with
    /// the same key next step carries on with this one's force.
    pub key: [u32; 5],
    /// The point on body A and on body B, in each body's own frame around
    /// its centre of mass.
    pub r_a: Vector,
    pub r_b: Vector,
    /// Normal (from B to A), then two tangents.
    pub basis: [Vector; 3],
    /// The error at the start of the step, eased as the solver uses it.
    pub c0: Vector,
    pub penalty: Vector,
    /// The force (normal, then friction), newtons.
    pub lambda: Vector,
    pub stick: bool,
}

/// Every contact between two colliders on different bodies.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Pair {
    /// Collider indices, lower first; their bodies are in the same order.
    pub colliders: [u32; 2],
    pub bodies: [u32; 2],
    pub friction: f32,
    /// How much of its approach speed a point keeps as it leaves
    /// (`avbd_restitution`).
    #[serde(default)]
    pub restitution: f32,
    /// Multiplies the tuning's stiffness numbers ([`stiffness_scale`]).
    pub scale: f32,
    pub points: Vec<Point>,
}

/// A collider as the contact search sees it.
pub(crate) struct ColliderInfo {
    pub body: u32,
    pub shape: SharedShape,
    pub pose: Pose,
    pub friction: f32,
    pub restitution: f32,
    pub margin: f32,
    pub group: CollisionGroup,
    /// How far it may move this substep, metres.
    pub travel: f32,
    /// Its bounding box at `pose`, grown by its margin and travel.
    pub reach: Aabb,
}

/// A body as the contact search and update see it.
#[derive(Clone, Copy)]
pub(crate) struct BodyView {
    /// Centre of mass and rotation now.
    pub x: Vector,
    pub q: parry3d::math::Rotation,
    /// Moved since the start of the step (linear, rotation vector).
    pub dx: Vector,
    pub dq: Vector,
    /// Rotation at the start of the step: contact errors are linearised
    /// there (see [`error_and_force`]).
    pub q0: parry3d::math::Rotation,
    /// Kilograms; zero for bodies the solver doesn't move.
    pub mass: f32,
}

fn groups_meet(a: CollisionGroup, b: CollisionGroup) -> bool {
    a.member & b.filter != 0 && b.member & a.filter != 0
}

/// Pairs of colliders whose reach boxes overlap and that may collide, in
/// ascending order: sort and sweep along x. A sleeping body keeps its
/// contacts (they show, and wake it), so `dynamic` counts it.
pub(crate) fn candidate_pairs(
    colliders: &[ColliderInfo],
    dynamic: impl Fn(u32) -> bool,
) -> Vec<[u32; 2]> {
    let mut order: Vec<u32> = (0..colliders.len() as u32).collect();
    order.sort_by(|&a, &b| {
        let (ma, mb) = (
            colliders[a as usize].reach.mins.x,
            colliders[b as usize].reach.mins.x,
        );
        ma.total_cmp(&mb).then(a.cmp(&b))
    });
    let mut pairs = Vec::new();
    for (n, &i) in order.iter().enumerate() {
        let a = &colliders[i as usize];
        for &j in &order[n + 1..] {
            let b = &colliders[j as usize];
            if b.reach.mins.x > a.reach.maxs.x {
                break;
            }
            let worth = a.body != b.body
                && (dynamic(a.body) || dynamic(b.body))
                && groups_meet(a.group, b.group)
                && a.reach.intersects(&b.reach);
            if worth {
                pairs.push([i.min(j), i.max(j)]);
            }
        }
    }
    pairs.sort_unstable();
    pairs
}

/// The contacts of one candidate pair, carrying on the force and stiffness
/// of last step's matching points. `None` when they don't touch.
pub(crate) fn update_pair(
    ids: [u32; 2],
    colliders: &[ColliderInfo],
    bodies: &[BodyView],
    old: Option<&Pair>,
    h: f32,
) -> Option<Pair> {
    let (ca, cb) = (&colliders[ids[0] as usize], &colliders[ids[1] as usize]);
    let (a, b) = (&bodies[ca.body as usize], &bodies[cb.body as usize]);
    let skin = ca.margin + cb.margin;
    let pos12 = ca.pose.inverse() * cb.pose;
    let mut manifolds: Vec<ContactManifold<(), ()>> = Vec::new();
    DefaultQueryDispatcher
        .contact_manifolds(
            &pos12,
            &*ca.shape,
            &*cb.shape,
            skin + tuning::LOOK_AHEAD + ca.travel + cb.travel,
            &mut manifolds,
            &mut None,
        )
        .ok()?;
    let mut points = Vec::new();
    for m in &manifolds {
        let pose1 = m.subshape_pos1().map_or(ca.pose, |p| ca.pose * *p);
        let pose2 = m.subshape_pos2().map_or(cb.pose, |p| cb.pose * *p);
        // Parry's normal points from the first shape to the second; AVBD's
        // from B (the second) to A.
        let n = -(pose1.rotation * m.local_n1).normalize();
        let (t1, t2) = tangents(n);
        for c in &m.points {
            let p1 = pose1.transform_point(c.local_p1);
            let p2 = pose2.transform_point(c.local_p2);
            let mut key = [m.subshape1, m.subshape2, c.fid1.0, c.fid2.0, 0];
            key[4] = points
                .iter()
                .filter(|p: &&Point| p.key[..4] == key[..4])
                .count() as u32;
            points.push(Point {
                key,
                r_a: a.q.conjugate() * (p1 - a.x),
                r_b: b.q.conjugate() * (p2 - b.x),
                basis: [n, t1, t2],
                c0: Vector::ZERO,
                penalty: Vector::ZERO,
                lambda: Vector::ZERO,
                stick: false,
            });
        }
    }
    if points.is_empty() {
        return None;
    }
    let scale = [a, b]
        .iter()
        .filter(|v| v.mass > 0.0)
        .map(|v| v.mass)
        .fold(f32::INFINITY, f32::min);
    let mut pair = Pair {
        colliders: ids,
        bodies: [ca.body, cb.body],
        friction: 0.5 * (ca.friction + cb.friction),
        restitution: 0.5 * (ca.restitution + cb.restitution),
        scale: stiffness_scale(if scale.is_finite() { scale } else { 1.0 }, h),
        points,
    };
    if let Some(old) = old {
        carry_over(&mut pair, old, a, b);
    }
    start_step(&mut pair, a, b, skin);
    Some(pair)
}

/// Last step's force, stiffness and (for a sticking point) anchor go to the
/// new point with the same key, if its normal turned less than
/// [`tuning::KEEP_NORMAL`]. The friction force keeps its direction in space:
/// the tangents are rebuilt from the new normal and can swing round, so it
/// is re-expressed along them (the original reuses it along whatever the
/// new tangents are, which pumps energy into tumbling piles).
///
/// A sticking point's old anchors only say how far it slid: that is taken
/// between them and kept in `c0` for [`start_step`], while the point itself
/// (the normal error and the lever arms) is the new one. The original keeps
/// the old anchors for every row, which suits boxes but not a ball: as it
/// rolls its anchor turns up off the ground, the contact reads as apart and
/// the ball sinks. An anchor that has left the contact plane like that
/// ([`tuning::RESEAT`]) is dropped and the point starts sticking afresh.
fn carry_over(pair: &mut Pair, old: &Pair, a: &BodyView, b: &BodyView) {
    for p in &mut pair.points {
        let Some(o) = old.points.iter().find(|o| o.key == p.key) else {
            continue;
        };
        if o.basis[0].dot(p.basis[0]) < tuning::KEEP_NORMAL {
            continue;
        }
        let friction = o.basis[1] * o.lambda.y + o.basis[2] * o.lambda.z;
        let slide_penalty = o.penalty.y.max(o.penalty.z);
        p.lambda = Vector::new(
            o.lambda.x,
            friction.dot(p.basis[1]),
            friction.dot(p.basis[2]),
        );
        p.penalty = Vector::new(o.penalty.x, slide_penalty, slide_penalty);
        let (anchor_a, anchor_b) = (a.x + a.q * o.r_a, b.x + b.q * o.r_b);
        let (now_a, now_b) = (a.x + a.q * p.r_a, b.x + b.q * p.r_b);
        let n = p.basis[0];
        let off_plane = n.dot(anchor_a - now_a).abs() + n.dot(anchor_b - now_b).abs();
        p.stick = o.stick && off_plane < tuning::RESEAT;
        if p.stick {
            let slid = anchor_a - anchor_b;
            p.c0 = Vector::new(0.0, p.basis[1].dot(slid), p.basis[2].dot(slid));
        }
    }
}

/// The error at the start of the step and the warm-started force and
/// stiffness (paper, eq. 19).
fn start_step(pair: &mut Pair, a: &BodyView, b: &BodyView, skin: f32) {
    use tuning::*;
    let (lo, hi) = (CONTACT_PENALTY_MIN * pair.scale, PENALTY_MAX * pair.scale);
    for p in &mut pair.points {
        let xa = a.x + a.q * p.r_a;
        let xb = b.x + b.q * p.r_b;
        let d = xa - xb;
        let normal = p.basis[0].dot(d) - skin;
        // Overlap is eased out over later steps; a gap counts in full.
        let normal = if normal < 0.0 {
            normal * (1.0 - ALPHA)
        } else {
            normal
        };
        // A sticking point measures its slide from its old anchors
        // (`carry_over`), a fresh one from where it touches now.
        let (t1, t2) = if p.stick {
            (p.c0.y, p.c0.z)
        } else {
            (p.basis[1].dot(d), p.basis[2].dot(d))
        };
        p.c0 = Vector::new(normal, t1 * (1.0 - ALPHA), t2 * (1.0 - ALPHA));
        p.lambda *= ALPHA * GAMMA;
        p.penalty = (p.penalty * GAMMA).clamp(Vector::splat(lo), Vector::splat(hi));
    }
}

/// A point's error now (to first order) and force, given how both bodies
/// moved since the step began.
struct Eval {
    c: Vector,
    f: Vector,
    /// The friction force wanted more than the cone allows (before the
    /// clamp): the point slides.
    sliding: bool,
    ang_a: [Vector; 3],
    ang_b: [Vector; 3],
}

/// The error is linearised at the start of the step: the lever arms are
/// turned by the bodies' starting rotations, not by where the sweep has
/// turned them since. Taking today's lever arm but the whole turn since the
/// start (as the original does) reads a turn of θ as lifting the point by
/// about r·θ²/2, which for a rolling ball (θ well over 0.1 a substep) is
/// most of its weight: the contact thought it was opening, and the ball sank
/// through the floor.
fn error_and_force(p: &Point, a: &BodyView, b: &BodyView, friction: f32) -> Eval {
    let ra = a.q0 * p.r_a;
    let rb = b.q0 * p.r_b;
    let ang_a = p.basis.map(|n| ra.cross(n));
    let ang_b = p.basis.map(|n| rb.cross(-n));
    let c = Vector::new(
        p.c0.x + p.basis[0].dot(a.dx - b.dx) + ang_a[0].dot(a.dq) + ang_b[0].dot(b.dq),
        p.c0.y + p.basis[1].dot(a.dx - b.dx) + ang_a[1].dot(a.dq) + ang_b[1].dot(b.dq),
        p.c0.z + p.basis[2].dot(a.dx - b.dx) + ang_a[2].dot(a.dq) + ang_b[2].dot(b.dq),
    );
    let mut f = p.penalty * c + p.lambda;
    // Contacts push, never pull; friction stays inside its cone.
    f.x = f.x.min(0.0);
    let bound = f.x.abs() * friction;
    let slide = (f.y * f.y + f.z * f.z).sqrt();
    let sliding = slide > bound;
    if sliding && slide > 0.0 {
        f.y *= bound / slide;
        f.z *= bound / slide;
    }
    Eval {
        c,
        f,
        sliding,
        ang_a,
        ang_b,
    }
}

/// Adds a pair's forces on body `which` (0 for A, 1 for B) and their
/// stiffness to that body's system (paper, eqs. 5 and 6).
pub(crate) fn stamp(
    pair: &Pair,
    which: usize,
    bodies: &[BodyView],
    sys: &mut System6,
    rhs: &mut [Vector; 2],
) {
    let (a, b) = (
        &bodies[pair.bodies[0] as usize],
        &bodies[pair.bodies[1] as usize],
    );
    let sign = if which == 0 { 1.0 } else { -1.0 };
    for p in &pair.points {
        let Eval {
            f, ang_a, ang_b, ..
        } = error_and_force(p, a, b, pair.friction);
        // A point that started the substep apart, has no force and had none
        // last sweep stays out of the system: its stiffness would hold a
        // body that is leaving. A touching one stays in even while its force
        // is zero, or the body would bounce between sweeps.
        if f.x == 0.0 && p.lambda.x == 0.0 && p.c0.x > 0.0 {
            continue;
        }
        let ang = if which == 0 { ang_a } else { ang_b };
        for k in 0..3 {
            let lin = p.basis[k] * sign;
            let stiff = p.penalty[k];
            sys.lin += outer(lin, lin) * stiff;
            sys.ang += outer(ang[k], ang[k]) * stiff;
            sys.cross += outer(ang[k], lin) * stiff;
            rhs[0] += lin * f[k];
            rhs[1] += ang[k] * f[k];
        }
    }
}

/// After a sweep over the bodies: keep each point's force and ramp up the
/// stiffness of points that still don't hold (paper, eq. 16).
pub(crate) fn update_forces(pair: &mut Pair, bodies: &[BodyView]) {
    use tuning::*;
    let (a, b) = (
        &bodies[pair.bodies[0] as usize],
        &bodies[pair.bodies[1] as usize],
    );
    let (beta, hi) = (BETA * pair.scale, PENALTY_MAX * pair.scale);
    for p in &mut pair.points {
        let Eval { c, f, sliding, .. } = error_and_force(p, a, b, pair.friction);
        p.lambda = f;
        if f.x < 0.0 {
            p.penalty.x = (p.penalty.x + beta * c.x.abs()).min(hi);
        }
        // Friction stiffens only while it holds; a sliding point that kept
        // stiffening would pin its body like a pivot.
        if !sliding {
            p.penalty.y = (p.penalty.y + beta * c.y.abs()).min(hi);
            p.penalty.z = (p.penalty.z + beta * c.z.abs()).min(hi);
            p.stick = (c.y * c.y + c.z * c.z).sqrt() < STICK_THRESHOLD;
        }
    }
}

/// The point pushing hardest, for the frame's contact list: where it is on
/// body A, and the pair's total normal force, newtons.
pub(crate) fn deepest(pair: &Pair, bodies: &[BodyView]) -> Option<(Vector, Vector, f32)> {
    let a = &bodies[pair.bodies[0] as usize];
    let force: f32 = pair.points.iter().map(|p| -p.lambda.x).sum();
    let p = pair
        .points
        .iter()
        .filter(|p| p.lambda.x < 0.0)
        .min_by(|x, y| x.lambda.x.total_cmp(&y.lambda.x))?;
    Some((a.x + a.q * p.r_a, p.basis[0], force))
}
