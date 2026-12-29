//! Bodies whose shape changes during the run (stage 6 of the physics
//! plan): a body with a `BodyDesc::reshape` carries its polygons. After
//! each frame every point gets a `hit` value (1 on the polygons that
//! touch something, else 0), and a shape hook (core runs the item's Mesh Stack)
//! hands back the next shape. The body's collider becomes that shape's
//! convex hull, so the new shape pushes what it touches, and the frame
//! keeps it (`FrameState::shapes`) to show and to go on from.
//!
//! Like the step hook (hooks.rs), a shape hook must be a function of what
//! it is given: the same frame, body, shape and hits must give the same
//! shape, or a resumed run differs from a straight one. Its key goes into
//! the setup (`SimSetup::shape_hook_key`).

use serde::{Deserialize, Serialize};

use crate::error::{PhysicsError, Result};
use crate::results::Contact;
use crate::setup::{BodyId, Pose, Vec3};

/// The hit value: 1 on the points of the polygons that touched something
/// at the end of the frame (see `hits`).
pub const HIT: &str = "hit";

/// A body's shape in its own frame: points and polygons (each a list of
/// point indices, at least three).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BodyShape {
    pub points: Vec<Vec3>,
    pub faces: Vec<Vec<u32>>,
}

impl BodyShape {
    /// Finite points, at least four, and faces of three or more points
    /// that are there.
    pub fn check(&self, what: &str) -> Result<()> {
        let bad = |why: &str| Err(PhysicsError::InvalidSetup(format!("{what}: {why}")));
        if self.points.len() < 4 {
            return bad("a shape needs at least four points");
        }
        if self.points.iter().flatten().any(|v| !v.is_finite()) {
            return bad("a point isn't a number");
        }
        let n = self.points.len() as u32;
        if self
            .faces
            .iter()
            .any(|f| f.len() < 3 || f.iter().any(|&i| i >= n))
        {
            return bad("a polygon has fewer than three points or names a point that isn't there");
        }
        Ok(())
    }

    /// The mean length of the polygons' edges; 0 without any.
    fn mean_edge(&self) -> f32 {
        let (mut sum, mut count) = (0.0f32, 0u32);
        for face in &self.faces {
            for k in 0..face.len() {
                let a = self.points[face[k] as usize];
                let b = self.points[face[(k + 1) % face.len()] as usize];
                sum += distance(a, b);
                count += 1;
            }
        }
        if count == 0 { 0.0 } else { sum / count as f32 }
    }
}

/// A reshaping body at the end of a frame: the shape it has from then
/// on, and the hits that made it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShapeFrame {
    pub body: BodyId,
    pub shape: BodyShape,
    /// One value per point of the shape before this one: 1 on the
    /// polygons that touched something. Empty at the start frame. (Always written: the
    /// cache file's postcard can't skip a field.)
    #[serde(default)]
    pub hit: Vec<f32>,
}

/// What a shape hook is asked for one body after one frame.
#[derive(Clone, Copy, Debug)]
pub struct ShapeStep<'a> {
    /// The frame just stepped.
    pub frame: i32,
    pub body: BodyId,
    /// The shape the body had during that frame.
    pub shape: &'a BodyShape,
    /// One value per point of `shape`.
    pub hit: &'a [f32],
    /// The body's pose at the end of the frame: a hook that grows the
    /// shape toward the ground turns it with this.
    pub pose: crate::Pose,
}

pub trait ShapeHook: Send + Sync {
    /// Names the hook and its settings: change it when it would give
    /// other shapes, so old frames turn stale.
    fn key(&self) -> u64;
    /// The body's next shape; `None` keeps the shape it has.
    fn reshape(&self, step: &ShapeStep<'_>) -> Option<BodyShape>;
}

/// Each point's hit value after a frame: 1 on the points of every
/// polygon that touches something. A polygon touches when it faces the
/// other body across a contact of this one (its outward normal within
/// 60 degrees of the contact normal) and its nearest point lies within
/// a quarter of the mean edge length (at least 1 cm) of the contact's
/// plane, no farther from the contact than the shape is wide. So a box
/// on a floor has its bottom hit, not its sides, and a ball the polygons
/// round its lowest point.
pub(crate) fn hits(shape: &BodyShape, pose: Pose, body: BodyId, contacts: &[Contact]) -> Vec<f32> {
    let mut out = vec![0.0; shape.points.len()];
    // Each contact of this body: where, and the way to the other body.
    let touches: Vec<(Vec3, Vec3)> = (contacts.iter())
        .filter(|c| c.bodies.contains(&body))
        .map(|c| {
            let away = if c.bodies[0] == body {
                c.normal
            } else {
                c.normal.map(|n| -n)
            };
            (c.point, away)
        })
        .collect();
    if touches.is_empty() {
        return out;
    }
    let world: Vec<Vec3> = (shape.points.iter())
        .map(|&p| add(pose.position, crate::forces::rotate(pose.rotation, p)))
        .collect();
    let tolerance = (0.25 * shape.mean_edge()).max(0.01);
    let wide = width(&world);
    for face in &shape.faces {
        let normal = face_normal(&world, face);
        let centre = face_centre(&world, face);
        let touched = touches.iter().any(|&(at, away)| {
            let gap = (face.iter())
                .map(|&v| dot(sub(world[v as usize], at), away).abs())
                .fold(f32::MAX, f32::min);
            dot(normal, away) > 0.5 && gap <= tolerance && distance(centre, at) <= wide
        });
        if touched {
            for &v in face {
                out[v as usize] = 1.0;
            }
        }
    }
    out
}

/// A polygon's unit normal (Newell's method); zero for a degenerate one.
fn face_normal(points: &[Vec3], face: &[u32]) -> Vec3 {
    let mut n = [0.0f32; 3];
    for k in 0..face.len() {
        let a = points[face[k] as usize];
        let b = points[face[(k + 1) % face.len()] as usize];
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let len = dot(n, n).sqrt();
    if len > 0.0 {
        n.map(|x| x / len)
    } else {
        [0.0; 3]
    }
}

fn face_centre(points: &[Vec3], face: &[u32]) -> Vec3 {
    let mut c = [0.0f32; 3];
    for &v in face {
        c = add(c, points[v as usize]);
    }
    c.map(|x| x / face.len() as f32)
}

/// The diagonal of the points' bounding box.
fn width(points: &[Vec3]) -> f32 {
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for p in points {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    distance(lo, hi)
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn distance(a: Vec3, b: Vec3) -> f32 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}
