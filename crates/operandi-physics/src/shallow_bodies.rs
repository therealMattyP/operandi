//! What shallow water and the bodies standing in it do to each other over
//! one step, after the grid has stepped (`shallow_world.rs`).
//!
//! A body pushes the surface up where it is under it (`ShallowRun::lift`),
//! so water flows away from where it moves in and towards where it moves
//! out: waves and a wake come from that alone. Here the water also takes
//! on some of the body's velocity, cell by cell, at `ShallowDesc::drag`
//! per second.
//!
//! With `push_bodies`, a carried dynamic body (`carry.rs`) takes the other
//! side: over every cell, the weight of the water it pushes away lifts it
//! (Archimedes, at the middle of what is under the surface there, so a
//! tilted body rights itself) and the water's drag pulls its velocity
//! towards the water's, sideways and up and down. The drag shares the
//! velocity between the water of the cell and the body's share of its
//! mass, as in an inelastic hit, so neither overshoots and momentum is
//! kept.
//!
//! Own design. One thread, columns in order: the same input gives the
//! same bits.

use rapier3d::math::Vector;

use crate::carry::Afloat;
use crate::setup::BodyKind;
use crate::shallow::ShallowFrame;
use crate::shallow_bed::{Column, centre};
use crate::shallow_grid::DRY;
use crate::shallow_world::{Posed, ShallowRun, find};

/// How a body moves at a point: from a carried body's velocity, or from
/// its pose's (origin, linear, angular).
fn point_velocity(origin: Vector, linear: Vector, angular: Vector, at: Vector) -> Vector {
    linear + angular.cross(at - origin)
}

/// What the water did to each carried body over a step.
struct Taken {
    push: Vec<Vector>,
    spin: Vec<Vector>,
}

/// The water of `f` and the bodies of `cols` (posed as `posed`) meet over
/// a step of `dt` seconds; carried bodies in `afloat` take their side.
pub(crate) fn meet(
    run: &ShallowRun,
    f: &mut ShallowFrame,
    (posed, cols): (&[Posed], &[(usize, Column)]),
    afloat: &mut Afloat,
    dt: f32,
) {
    if cols.is_empty() {
        return;
    }
    let desc = &run.desc;
    let d = run.d;
    let area = d.dx * d.dx;
    let rate = (desc.drag * dt).min(1.0);
    let gravity = run.params.gravity;
    let mut taken = Taken {
        push: vec![Vector::ZERO; afloat.carried.len()],
        spin: vec![Vector::ZERO; afloat.carried.len()],
    };
    // Each carried body's cells, to share its mass over them.
    let mut cells_of = vec![0usize; afloat.carried.len()];
    for (ci, _) in cols {
        if let Some(n) = afloat.holding(run.standing[*ci].body) {
            cells_of[n] += 1;
        }
    }
    let mut pull = vec![[0.0f32; 2]; d.cells()];
    for (ci, col) in cols {
        let c = col.cell;
        let collider = &run.standing[*ci];
        let low = col.bottom.max(run.bed[c]);
        let under = (col.top.min(f.surface[c]) - low).max(0.0);
        if under <= 0.0 || f.depth[c] <= DRY {
            continue;
        }
        let (x, z) = centre(d, run.corner, c);
        let at = Vector::new(x, low + 0.5 * under, z);
        let water = f.velocity_at(c);
        let water = Vector::new(water[0], 0.0, water[1]);
        let carried = (collider.kind == BodyKind::Dynamic && desc.push_bodies)
            .then(|| afloat.holding(collider.body))
            .flatten();
        let Some(n) = carried else {
            // Moved by its path alone: the water just follows it.
            let Some(b) = find(posed, collider.body) else {
                continue;
            };
            let v = point_velocity(
                b.pose.translation,
                Vector::from_array(b.state.velocity.linear),
                Vector::from_array(b.state.velocity.angular),
                at,
            );
            pull[c][0] += (v.x - water.x) * rate;
            pull[c][1] += (v.z - water.z) * rate;
            continue;
        };
        let (linear, angular) = afloat.carried[n].velocity();
        let com = afloat.com[n];
        let v = point_velocity(com, linear, angular, at);
        let body_mass = afloat.carried[n].mover().mass / cells_of[n].max(1) as f32;
        let water_mass = desc.density * f.depth[c] * area;
        let pushed_mass = desc.density * under * area;
        let shared = |m: f32| m * body_mass / (m + body_mass).max(f32::MIN_POSITIVE);
        // Archimedes, then drag towards the water's velocity.
        let mut impulse = Vector::new(0.0, desc.density * gravity * under * area * dt, 0.0);
        let side = shared(water_mass) * rate;
        impulse.x += side * (water.x - v.x);
        impulse.z += side * (water.z - v.z);
        impulse.y += shared(pushed_mass) * rate * (water.y - v.y);
        taken.push[n] += impulse;
        taken.spin[n] += (at - com).cross(impulse);
        // The water takes the other side of the sideways drag.
        if water_mass > 0.0 {
            pull[c][0] -= side * (water.x - v.x) / water_mass;
            pull[c][1] -= side * (water.z - v.z) / water_mass;
        }
    }
    pull_faces(run, f, &pull);
    for (n, c) in afloat.carried.iter_mut().enumerate() {
        if taken.push[n] != Vector::ZERO || taken.spin[n] != Vector::ZERO {
            c.take_push(taken.push[n], taken.spin[n], dt);
        }
    }
}

/// Adds each cell's change of velocity (X, Z) to its faces, half to each
/// of the two: a face between two cells gets the mean of theirs.
fn pull_faces(run: &ShallowRun, f: &mut ShallowFrame, pull: &[[f32; 2]]) {
    let nx = run.d.nx;
    for (c, p) in pull.iter().enumerate() {
        if p[0] == 0.0 && p[1] == 0.0 {
            continue;
        }
        let (i, j) = (c % nx, c / nx);
        f.u[i + j * (nx + 1)] += 0.5 * p[0];
        f.u[i + 1 + j * (nx + 1)] += 0.5 * p[0];
        f.w[i + j * nx] += 0.5 * p[1];
        f.w[i + (j + 1) * nx] += 0.5 * p[1];
    }
}
