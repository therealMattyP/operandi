//! Where the ground and the bodies are, seen from above, for shallow
//! water (`shallow.rs`): rays straight down and up through every cell's
//! centre.
//!
//! The ground is measured from the top of the domain down: the highest
//! surface of the ground bodies over each cell, once at the start for
//! static ground and every frame for kinematic ground that moves. Bodies
//! that stand in the water are measured every step where they are then:
//! each one's lowest and highest point over every cell it covers.

use rapier3d::math::{Pose as RPose, Vector};
use rapier3d::parry::query::Ray;
use rapier3d::prelude::SharedShape;
use rayon::prelude::*;

use crate::rapier_solver::{rapier_pose, shared_shape};
use crate::setup::{BodyId, BodyKind, SimSetup};
use crate::shallow::ShallowDesc;
use crate::shallow_grid::Dims;
use crate::shape_cache::ShapeCache;

/// A collider the water meets.
pub(crate) struct WaterCollider {
    pub body: BodyId,
    pub kind: BodyKind,
    pub shape: SharedShape,
    pub offset: RPose,
}

/// The setup's colliders split into those that make `desc`'s ground and
/// those that stand in its water (none when it doesn't displace).
pub(crate) fn colliders(
    desc: &ShallowDesc,
    setup: &SimSetup,
    shapes: &mut ShapeCache,
) -> (Vec<WaterCollider>, Vec<WaterCollider>) {
    let (mut ground, mut standing) = (Vec::new(), Vec::new());
    for c in &setup.colliders {
        let Some(body) = setup.bodies.iter().find(|b| b.id == c.body) else {
            continue;
        };
        let Some(shape) = shapes.get_or_build(&c.shape, || shared_shape(&c.shape)) else {
            continue;
        };
        // Kinematic bodies are ground only when listed: a moving floor.
        let listed = desc.ground.contains(&body.id);
        let is_ground = match body.kind {
            BodyKind::Static => desc.ground.is_empty() || listed,
            BodyKind::Kinematic => listed,
            _ => false,
        };
        let collider = WaterCollider {
            body: body.id,
            kind: body.kind,
            shape,
            offset: rapier_pose(c.offset),
        };
        if is_ground {
            ground.push(collider);
        } else if desc.displace {
            standing.push(collider);
        }
    }
    (ground, standing)
}

/// The centre of cell `c`, X and Z.
pub(crate) fn centre(d: Dims, corner: [f32; 2], c: usize) -> (f32, f32) {
    let (i, j) = (c % d.nx, c / d.nx);
    (
        corner[0] + (i as f32 + 0.5) * d.dx,
        corner[1] + (j as f32 + 0.5) * d.dx,
    )
}

/// The ground's height over every cell: the highest surface of the
/// `ground` colliders at their start poses, looked for from the domain's
/// top down; the domain's bottom where there is none.
pub(crate) fn bed(
    desc: &ShallowDesc,
    d: Dims,
    corner: [f32; 2],
    setup: &SimSetup,
    ground: &[WaterCollider],
) -> Vec<f32> {
    let start = |id: BodyId| {
        let body = setup.bodies.iter().find(|b| b.id == id)?;
        Some(body.start_pose)
    };
    bed_at(desc, (d, corner), ground, start)
}

/// The ground's height over every cell with each of `ground` where
/// `pose_of` puts its body (left out where it says `None`).
pub(crate) fn bed_at(
    desc: &ShallowDesc,
    (d, corner): (Dims, [f32; 2]),
    ground: &[WaterCollider],
    pose_of: impl Fn(BodyId) -> Option<crate::setup::Pose>,
) -> Vec<f32> {
    let placed: Vec<(RPose, &WaterCollider)> = ground
        .iter()
        .filter_map(|c| Some((rapier_pose(pose_of(c.body)?) * c.offset, c)))
        .collect();
    let (top, bottom) = (desc.max[1], desc.min[1]);
    let drop = top - bottom;
    (0..d.cells())
        .into_par_iter()
        .map(|c| {
            let (x, z) = centre(d, corner, c);
            let first = placed
                .iter()
                .filter_map(|(pose, wc)| {
                    let down = |x: f32, z: f32| {
                        let ray = Ray::new(Vector::new(x, top, z), Vector::new(0.0, -1.0, 0.0));
                        wc.shape.cast_ray(pose, &ray, drop, true)
                    };
                    nudged(d, x, z, down)
                })
                .fold(f32::INFINITY, f32::min);
            if first.is_finite() {
                top - first
            } else {
                bottom
            }
        })
        .collect()
}

/// How far a ray that slipped between two triangles is moved for another
/// try, as a share of a cell.
const NUDGE_SHARE: f32 = 1.0e-3;

/// `cast` at `(x, z)`, and when that misses, at four points a hair
/// around it: a ray straight through a mesh's edge or corner can slip
/// between its triangles, and a grid laid like the mesh meets them all.
fn nudged(d: Dims, x: f32, z: f32, cast: impl Fn(f32, f32) -> Option<f32>) -> Option<f32> {
    let e = NUDGE_SHARE * d.dx;
    cast(x, z).or_else(|| {
        [(e, 0.3 * e), (-0.3 * e, e), (-e, -0.3 * e), (0.3 * e, -e)]
            .iter()
            .find_map(|(dx, dz)| cast(x + dx, z + dz))
    })
}

/// What of a body is over one cell: its lowest and highest point there.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Column {
    pub cell: usize,
    pub bottom: f32,
    pub top: f32,
}

/// The columns of the collider `shape` at `pose` over the grid's cells.
pub(crate) fn columns(d: Dims, corner: [f32; 2], shape: &SharedShape, pose: &RPose) -> Vec<Column> {
    let aabb = shape.compute_aabb(pose);
    let cell_of = |v: f32, origin: f32, n: usize| {
        let at = ((v - origin) / d.dx - 0.5).ceil();
        at.clamp(0.0, n as f32) as usize
    };
    // Cells whose centre is inside the box.
    let (i0, i1) = (
        cell_of(aabb.mins.x, corner[0], d.nx),
        cell_of(aabb.maxs.x, corner[0], d.nx),
    );
    let (j0, j1) = (
        cell_of(aabb.mins.z, corner[1], d.nz),
        cell_of(aabb.maxs.z, corner[1], d.nz),
    );
    let reach = aabb.maxs.y - aabb.mins.y + 2.0 * d.dx;
    let mut out = Vec::new();
    for j in j0..j1 {
        for i in i0..i1 {
            let c = i + j * d.nx;
            let (x, z) = centre(d, corner, c);
            let cast = |y: f32, dir: f32| {
                move |x: f32, z: f32| {
                    let ray = Ray::new(Vector::new(x, y, z), Vector::new(0.0, dir, 0.0));
                    shape.cast_ray(pose, &ray, reach, true)
                }
            };
            let Some(from_top) = nudged(d, x, z, cast(aabb.maxs.y + d.dx, -1.0)) else {
                continue;
            };
            let Some(from_bottom) = nudged(d, x, z, cast(aabb.mins.y - d.dx, 1.0)) else {
                continue;
            };
            let (top, bottom) = (
                aabb.maxs.y + d.dx - from_top,
                aabb.mins.y - d.dx + from_bottom,
            );
            if top > bottom {
                out.push(Column {
                    cell: c,
                    bottom,
                    top,
                });
            }
        }
    }
    out
}
