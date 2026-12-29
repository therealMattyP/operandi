//! A liquid that waits (#2519): while every particle's `sleep` is above
//! 0.5 (a Start Asleep liquid, or `sleep` given or set by a rule) the
//! liquid isn't stepped. It keeps its starting shape, even standing in
//! the air, until a moving body touches it or a rule wakes one of its
//! particles. Then it wakes as a whole, every `sleep` goes to 0, and it
//! flows like any liquid. The liquid sleeps and wakes as a whole because
//! a part of it held still would stand as a wall the rest can't move.
//! Names are Operandi's own and *provisional* (PHYS-Q29).
use crate::flip::FlipFrame;
use crate::flip_seed::PlacedCollider;
use crate::smoke_world::vector;
use crate::values::SLEEP;

/// m/s: a body slower than this, a static collider or a body at rest,
/// doesn't wake a liquid it touches (the floor or glass it stands in).
pub(crate) const WAKE_SPEED: f32 = 0.01;

/// Whether the liquid is asleep: it has particles and every one's `sleep`
/// is above 0.5.
pub(crate) fn asleep(f: &FlipFrame) -> bool {
    asleep_in(f.len(), &f.values)
}

/// [`asleep`] for `len` particles with `values` (put aside for the step).
pub(crate) fn asleep_in(len: usize, values: &crate::values::Values) -> bool {
    len > 0
        && values
            .get(SLEEP)
            .is_some_and(|s| s.len() == len && s.iter().all(|v| *v > 0.5))
}

/// Whether a body in `placed` that moves touches a particle of `f`:
/// the particle is within `reach` of its shape.
pub(crate) fn touched(f: &FlipFrame, placed: &[PlacedCollider], reach: f32) -> bool {
    placed.iter().filter(|c| moves(c)).any(|c| {
        let (lo, hi) = (c.aabb.mins, c.aabb.maxs);
        let near_box = |p: &[f32; 3]| {
            (p[0] >= lo.x - reach && p[0] <= hi.x + reach)
                && (p[1] >= lo.y - reach && p[1] <= hi.y + reach)
                && (p[2] >= lo.z - reach && p[2] <= hi.z + reach)
        };
        (f.positions.iter().filter(|p| near_box(p))).any(|p| {
            c.collider
                .shape
                .distance_to_point(&c.pose, vector(*p), true)
                <= reach
        })
    })
}

/// Whether a placed body moves fast enough to wake a liquid: along, or
/// round with its far side (its box's half diagonal out) that fast.
fn moves(c: &PlacedCollider) -> bool {
    let radius = (c.aabb.maxs - c.aabb.mins).length() * 0.5;
    c.linear.length() > WAKE_SPEED || c.angular.length() * radius > WAKE_SPEED
}

/// Holds an asleep liquid still: no speed and no turning in its
/// particles.
pub(crate) fn hold(f: &mut FlipFrame) {
    f.velocities.fill([0.0; 3]);
    f.affine.fill([0.0; 9]);
}

/// Wakes the whole liquid: every particle's `sleep` is 0 (nothing to do
/// when none has one).
pub(crate) fn wake(f: &mut FlipFrame) {
    if f.values
        .get(SLEEP)
        .is_some_and(|s| s.iter().any(|v| *v > 0.5))
    {
        let n = f.len();
        f.values.channel_mut(SLEEP, n).fill(0.0);
    }
}
