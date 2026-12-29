//! Bounce (restitution) for the AVBD solver. AVBD itself only finds where
//! bodies come to rest, so a contact would lose its approach speed. Before
//! each substep's position solve, every point that will meet within the
//! substep faster than a small threshold leaves at `restitution` times that
//! speed, through an impulse along its normal, as in the velocity pass of
//! position based dynamics (Müller et al., "Detailed Rigid Body Simulation
//! with Extended Position Based Dynamics", 2020, section 3.6). Points are
//! visited in pair order, so the result is the same everywhere.
//!
//! The pass repeats ([`MAX_PASSES`]) until nothing changes, and a point
//! counts the fastest it has come in so far. So a bounce that sets a
//! neighbour moving is passed on along a row of touching bodies one
//! collision at a time, as in Newton's cradle. (Bouncing after the solve,
//! as before, couldn't do that: the solve had already pushed the whole row
//! along together, and the middle balls moved off with the last one.)
//!
//! A pair without bounce goes through the same pass when it closes fast
//! ([`STOP_ABOVE`]): its points close the gap they still have and no more,
//! so fast bodies stop where they meet instead of leaving it all to the
//! position solve.
//!
//! *Provisional* (PHYS-Q10): the pair's restitution is the average of both
//! colliders' (Rapier's default rule), and the threshold is the speed
//! gravity adds in two substeps, so resting bodies don't jitter.

use parry3d::math::{Matrix, Rotation, Vector};

use crate::avbd_contacts::Pair;

/// A pair that doesn't bounce (restitution 0) still has its points that
/// close faster than this (m/s) stopped here, with equal and opposite
/// impulses. Left to the position solve, two fast bodies meeting head on
/// each move against where the other one was, and the pair flies off
/// together with speed it never had (two 5 mm balls at 80 m/s each left
/// together at 55 m/s). Slower than this, the solve brings them to rest
/// well, and stopping every slow touch here would fight resting contact.
const STOP_ABOVE: f32 = 1.0;
/// A stopped point stops this far (m) short of touching; the solve closes
/// the rest. Stopped exactly on a mesh, a hull touched it at distance 0,
/// where the contact normals of a triangle it touched only along an edge
/// came out tilted (0.66, -0.67, 0.33): the next stop set the hull
/// spinning at 9900 rad/s and threw it back off the sheet.
const STOP_SHORT: f32 = 1.0e-4;

/// Most passes over the bouncing points in one substep: enough for a
/// row of this many touching bodies in the worst order, and for a hull
/// stopping on eight corners at once (16 passes left a hull stopped from
/// 1000 m/s at 32 substeps spinning, and it came off the sheet again).
/// The passes end early once nothing changes.
const MAX_PASSES: usize = 64;
/// A change of speed below this (m/s) doesn't need another pass.
const SETTLED: f32 = 1.0e-4;

/// A body as the bounce sees it, at the end of the substep.
pub(crate) struct Moving {
    /// Rotation (points are measured from the centre of mass).
    pub q: Rotation,
    pub v: Vector,
    pub w: Vector,
    /// Zero for bodies the solver doesn't move.
    pub inv_mass: f32,
    /// In world axes.
    pub inv_inertia: Matrix,
}

/// How fast each point of each pair closes in (negative) or opens up,
/// metres per second, along its normal. Empty for a pair with no point
/// that could bounce or be stopped ([`STOP_ABOVE`]), so a slow scene
/// without bounce costs little.
pub(crate) fn normal_speeds(pairs: &[Pair], bodies: &[Moving]) -> Vec<Vec<f32>> {
    pairs
        .iter()
        .map(|pair| {
            let (a, b) = ends(pair, bodies);
            let speeds: Vec<f32> = pair
                .points
                .iter()
                .map(|p| {
                    let (ra, rb) = (a.q * p.r_a, b.q * p.r_b);
                    p.basis[0].dot(relative(a, b, ra, rb))
                })
                .collect();
            let slowest_hit = slowest_hit(pair, 0.0);
            if speeds.iter().all(|&s| s > -slowest_hit) {
                return Vec::new();
            }
            speeds
        })
        .collect()
}

/// Gives every point that meets this substep (`h` seconds) faster than
/// `threshold` its bounce. `before` is [`normal_speeds`] at the start of
/// the substep.
pub(crate) fn bounce(
    pairs: &[Pair],
    before: &[Vec<f32>],
    bodies: &mut [Moving],
    threshold: f32,
    h: f32,
) {
    let mut tracks: Vec<Vec<Track>> = before
        .iter()
        .map(|speeds| {
            speeds
                .iter()
                .map(|&came_in| Track {
                    came_in,
                    pushed: 0.0,
                })
                .collect()
        })
        .collect();
    for _ in 0..MAX_PASSES {
        let mut biggest = 0.0_f32;
        for (pair, tracks) in pairs.iter().zip(&mut tracks) {
            if tracks.is_empty() {
                continue;
            }
            let hit = Hit {
                threshold: slowest_hit(pair, threshold),
                h,
            };
            for (p, track) in pair.points.iter().zip(tracks.iter_mut()) {
                biggest = biggest.max(hit.bounce_point(pair, p, track, bodies));
            }
        }
        if biggest < SETTLED {
            break;
        }
    }
}

/// One point through the passes.
struct Track {
    /// The fastest it has closed in so far (m/s, negative).
    came_in: f32,
    /// The impulse it has pushed with so far (never below zero).
    pushed: f32,
}

/// The substep's bounce settings.
struct Hit {
    /// Slower approaches don't bounce, m/s.
    threshold: f32,
    /// Seconds per substep.
    h: f32,
}

impl Hit {
    /// One point's bounce: how much it changed the speed along the normal.
    /// A point bounces while it pushes, or when the gap it started the
    /// substep with closes within it at its speed now (a ball another one
    /// just set moving).
    fn bounce_point(
        &self,
        pair: &Pair,
        p: &crate::avbd_contacts::Point,
        track: &mut Track,
        bodies: &mut [Moving],
    ) -> f32 {
        let [ia, ib] = pair.bodies.map(|b| b as usize);
        let (a, b) = (&bodies[ia], &bodies[ib]);
        let (ra, rb) = (a.q * p.r_a, b.q * p.r_b);
        let now = p.basis[0].dot(relative(a, b, ra, rb));
        let meets = p.lambda.x < 0.0 || p.c0.x + now * self.h <= 0.0;
        // A stopping point that pushed stays in, to take back too much.
        let stopping = pair.restitution <= 0.0 && track.pushed > 0.0;
        if !meets && !stopping {
            return 0.0;
        }
        track.came_in = track.came_in.min(now);
        if track.came_in > -self.threshold {
            return 0.0;
        }
        let wanted = if pair.restitution > 0.0 {
            -pair.restitution * track.came_in
        } else {
            // Stopped, not bounced: close the gap it still has, all but
            // STOP_SHORT, and no more.
            -(p.c0.x - STOP_SHORT).max(0.0) / self.h
        };
        apply(pair, p, wanted, now, &mut track.pushed, bodies)
    }
}

/// Pushes a point's bodies so it moves along its normal at `wanted` (m/s,
/// opening is positive). A stopping point (restitution 0) may also take
/// back what it pushed so far (`pushed`), but never pull. Returns the
/// change of speed.
///
/// Taking back matters for a body that stops on several points at once: a
/// push at one corner turns it and makes the far corner come in faster,
/// whose push turns it back. With pushes that only add, a box flying at a
/// floor at 1000 m/s left it at 69 m/s with restitution 0.
fn apply(
    pair: &Pair,
    p: &crate::avbd_contacts::Point,
    wanted: f32,
    now: f32,
    pushed: &mut f32,
    bodies: &mut [Moving],
) -> f32 {
    let [ia, ib] = pair.bodies.map(|b| b as usize);
    let n = p.basis[0];
    // Parry gives no normal when two shapes touch exactly (a hull's corner
    // right on the edge between two mesh triangles), and the contact's
    // normal is NaN. Pushed along it, the NaN reached both bodies, even a
    // kinematic one (NaN times its zero inverse mass), and crashed the
    // mixer's step.
    if !n.is_finite() {
        return 0.0;
    }
    let (a, b) = (&bodies[ia], &bodies[ib]);
    let (ra, rb) = (a.q * p.r_a, b.q * p.r_b);
    let (ca, cb) = (ra.cross(n), rb.cross(n));
    let resistance =
        a.inv_mass + b.inv_mass + ca.dot(a.inv_inertia * ca) + cb.dot(b.inv_inertia * cb);
    if resistance <= 0.0 {
        return 0.0;
    }
    let wished = *pushed + (wanted - now) / resistance;
    // A bounce only adds: taking back would treat a row of touching
    // bodies as one collision, and Newton's cradle would swing as a block.
    let floor = if pair.restitution > 0.0 { *pushed } else { 0.0 };
    let total = wished.max(floor);
    let step = total - *pushed;
    *pushed = total;
    let impulse = n * step;
    let a = &mut bodies[ia];
    a.v += impulse * a.inv_mass;
    a.w += a.inv_inertia * ra.cross(impulse);
    let b = &mut bodies[ib];
    b.v -= impulse * b.inv_mass;
    b.w -= b.inv_inertia * rb.cross(impulse);
    (step * resistance).abs()
}

/// The slowest approach that bounces (or, for a pair without bounce, is
/// stopped) for this pair, given the scene's `threshold`.
fn slowest_hit(pair: &Pair, threshold: f32) -> f32 {
    if pair.restitution > 0.0 {
        threshold
    } else {
        threshold.max(STOP_ABOVE)
    }
}

fn ends<'a>(pair: &Pair, bodies: &'a [Moving]) -> (&'a Moving, &'a Moving) {
    (
        &bodies[pair.bodies[0] as usize],
        &bodies[pair.bodies[1] as usize],
    )
}

/// The velocity of A's point against B's.
fn relative(a: &Moving, b: &Moving, ra: Vector, rb: Vector) -> Vector {
    (a.v + a.w.cross(ra)) - (b.v + b.w.cross(rb))
}
