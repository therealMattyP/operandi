//! Where a cloth triangle meets a detailed Mesh collider (#2533), without
//! a full contact test against every mesh triangle under it.
//!
//! `span_contact` finds where a body pokes between a triangle's points:
//! a contact test of the cloth triangle against the body. Against a
//! triangle mesh that test runs once per mesh triangle near the cloth
//! triangle, so a ball resting on a finely cut letter cost 30 to 70
//! times what it did on a box. When every mesh triangle there is smaller
//! than the cloth triangle, what pokes between the cloth points is a
//! mesh corner: the place on the cloth triangle over the corner nearest
//! its plane (and inside it) is where the mesh comes closest, and the
//! body is measured from there as for any other place. A mesh with a
//! triangle as large as the cloth triangle's shortest side there (a thin
//! rod, a box made a mesh) still takes the full test.
//!
//! Own design.

use rapier3d::math::{Pose as RPose, Vector};
use rapier3d::parry::bounding_volume::{Aabb, BoundingVolume};
use rapier3d::parry::shape::{Shape, TriMesh, Triangle};

/// Shorter than this counts as none.
const TINY: f32 = 1.0e-12;

/// The answer for cloth triangle `element` (world) against the body of
/// `shape` at `pose`, within `r`: `None` when the full test has to run,
/// `Some(None)` when nothing pokes closer than `r`, else the place on
/// the triangle, the way out of the body and how far in.
pub(super) fn mesh_span_contact(
    element: &Triangle,
    pose: &RPose,
    shape: &dyn Shape,
    r: f32,
) -> Option<Option<(Vector, Vector, f32)>> {
    let mesh = shape.as_trimesh()?;
    let local = pose.inverse();
    let corners = [element.a, element.b, element.c].map(|p| local * p);
    let tri = Triangle::new(corners[0], corners[1], corners[2]);
    let normal = tri.scaled_normal();
    let area2 = normal.length();
    if area2 <= TINY {
        return None;
    }
    let normal = normal / area2;
    let shortest = shortest_side(&corners);
    let near = tri.local_aabb().loosened(r);
    let nearest = nearest_corner(mesh, &corners, normal, &near, (shortest, r))?;
    let Some(place) = nearest else {
        return Some(None);
    };
    let world = pose * place;
    let proj = shape.project_point(pose, world, false);
    let offset = world - proj.point;
    let apart = offset.length();
    if apart <= TINY {
        return Some(None);
    }
    let (out, dist) = if proj.is_inside {
        (-offset / apart, -apart)
    } else {
        (offset / apart, apart)
    };
    let depth = r - dist;
    Some((depth > 0.0).then_some((world, out, depth)))
}

/// The place on the triangle `corners` (mesh space) over the mesh corner
/// in `near` nearest its plane, inside it and within `r` of it: `None`
/// when some mesh triangle there has a side at least `shortest` long
/// (the full test runs), `Some(None)` when no corner is that close.
fn nearest_corner(
    mesh: &TriMesh,
    corners: &[Vector; 3],
    normal: Vector,
    near: &Aabb,
    (shortest, r): (f32, f32),
) -> Option<Option<Vector>> {
    let points = mesh.vertices();
    let mut best: Option<(f32, Vector)> = None;
    for k in mesh.bvh().intersect_aabb(near) {
        let ids = mesh.indices()[k as usize];
        let tri = ids.map(|i| points[i as usize]);
        if longest_side(&tri) >= shortest {
            return None;
        }
        for q in tri {
            let height = (q - corners[0]).dot(normal);
            if height.abs() > r || !inside(corners, normal, q) {
                continue;
            }
            if best.is_none_or(|(h, _)| height.abs() < h) {
                best = Some((height.abs(), q - normal * height));
            }
        }
    }
    Some(best.map(|(_, at)| at))
}

/// Whether `q` lies over triangle `c` (within its three sides, seen
/// along `normal`).
fn inside(c: &[Vector; 3], normal: Vector, q: Vector) -> bool {
    (0..3).all(|i| {
        let (a, b) = (c[i], c[(i + 1) % 3]);
        (b - a).cross(q - a).dot(normal) >= 0.0
    })
}

fn shortest_side(c: &[Vector; 3]) -> f32 {
    (0..3)
        .map(|i| (c[(i + 1) % 3] - c[i]).length())
        .fold(f32::INFINITY, f32::min)
}

fn longest_side(c: &[Vector; 3]) -> f32 {
    (0..3)
        .map(|i| (c[(i + 1) % 3] - c[i]).length())
        .fold(0.0, f32::max)
}
