//! Body shapes as the cloth kernel (`cloth_gpu.wgsl`) takes them: spheres,
//! boxes and upright capsules by their sizes, convex hulls, triangle
//! meshes and convex decompositions as words in the data buffer.
//!
//! A hull is its points, its faces' planes, its edges' directions and its
//! faces as triangles; a mesh its triangles; a decomposition the hulls of
//! its parts. All in the collider's own space. The kernel looks at every
//! triangle and point of a shape (no tree), so a shape over the limits
//! below keeps the cloth on the CPU.

use rapier3d::math::{Pose as RPose, Vector};
use rapier3d::parry::shape::{ConvexPolyhedron, Shape, TriMesh};

/// The most points a hull (or a decomposition's part) may have on the
/// card: its separating axes take every edge against every point.
/// Provisional.
const MAX_HULL_POINTS: usize = 128;
/// The most triangles a mesh may have on the card. Provisional.
const MAX_MESH_TRIANGLES: usize = 4096;
/// The most parts of a decomposition on the card. Provisional.
const MAX_PARTS: usize = 64;

/// Kernel shape kinds (the `Collider` struct in `cloth_gpu.wgsl`).
const BALL: u32 = 0;
const CUBOID: u32 = 1;
const CAPSULE: u32 = 2;
const HULL: u32 = 3;
const MESH: u32 = 4;
const PARTS: u32 = 5;

/// A body shape on the card: its kind, a and b (a sphere's radius, a
/// capsule's half height and radius, a mesh shape's bounding radius about
/// its origin), a box's half sizes, and where a mesh shape's words start.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct CardShape {
    pub kind: u32,
    pub a: f32,
    pub b: f32,
    pub size: [f32; 3],
    pub at: u32,
}

/// Every collider's shape on the card (`None` for one it can't take), and
/// the mesh shapes' words.
#[derive(Debug, Default)]
pub(crate) struct CardShapes {
    pub shapes: Vec<Option<CardShape>>,
    pub words: Vec<u32>,
}

impl CardShapes {
    pub fn of<'a>(shapes: impl IntoIterator<Item = &'a dyn Shape>) -> CardShapes {
        let mut out = CardShapes::default();
        for shape in shapes {
            let at = out.words.len();
            let card = card_shape(shape, &mut out.words);
            if card.is_none() {
                out.words.truncate(at);
            }
            out.shapes.push(card);
        }
        out
    }
}

fn card_shape(shape: &dyn Shape, words: &mut Vec<u32>) -> Option<CardShape> {
    let plain = |kind, a, b, size| {
        Some(CardShape {
            kind,
            a,
            b,
            size,
            at: 0,
        })
    };
    if let Some(ball) = shape.as_ball() {
        return plain(BALL, ball.radius, 0.0, [0.0; 3]);
    }
    if let Some(cuboid) = shape.as_cuboid() {
        let h = cuboid.half_extents;
        return plain(CUBOID, 0.0, 0.0, [h.x, h.y, h.z]);
    }
    if let Some(capsule) = shape.as_capsule() {
        let (a, b) = (capsule.segment.a, capsule.segment.b);
        let upright = a.x == 0.0 && a.z == 0.0 && b.x == 0.0 && b.z == 0.0 && a.y == -b.y;
        return if upright {
            plain(CAPSULE, b.y.abs(), capsule.radius, [0.0; 3])
        } else {
            None
        };
    }
    let at = u32::try_from(words.len()).ok()?;
    let (kind, radius) = if let Some(hull) = shape.as_convex_polyhedron() {
        (HULL, hull_words(hull, None, words)?)
    } else if let Some(mesh) = shape.as_trimesh() {
        (MESH, mesh_words(mesh, words)?)
    } else {
        (PARTS, parts_words(shape.as_compound()?.shapes(), words)?)
    };
    Some(CardShape {
        kind,
        a: radius,
        b: 0.0,
        size: [0.0; 3],
        at,
    })
}

fn push_v(words: &mut Vec<u32>, v: Vector) {
    words.extend([v.x.to_bits(), v.y.to_bits(), v.z.to_bits()]);
}

/// A hull's words, its points moved by `pose` (a decomposition's part):
/// `[points, faces, edges, triangles]`, then the points, the faces'
/// planes (outward normal and offset), the edges' directions and the
/// faces fanned into triangles (three corners each). Its bounding radius.
fn hull_words(hull: &ConvexPolyhedron, pose: Option<&RPose>, words: &mut Vec<u32>) -> Option<f32> {
    let place = |p: Vector| pose.map_or(p, |m| m * p);
    let turn = |v: Vector| pose.map_or(v, |m| m.rotation * v);
    let points: Vec<Vector> = hull.points().iter().map(|&p| place(p)).collect();
    if points.is_empty() || points.len() > MAX_HULL_POINTS {
        return None;
    }
    let adjacent = hull.vertices_adj_to_face();
    let corners = |first: u32, count: u32| {
        let first = first as usize;
        adjacent.get(first..first + count as usize)
    };
    let mut triangles = Vec::new();
    for face in hull.faces() {
        let ring = corners(face.first_vertex_or_edge, face.num_vertices_or_edges)?;
        for k in 1..ring.len().saturating_sub(1) {
            triangles.push([ring[0], ring[k], ring[k + 1]]);
        }
    }
    let count = |n: usize| u32::try_from(n).ok();
    let faces = hull.faces();
    let edges = hull.edges();
    words.extend([
        count(points.len())?,
        count(faces.len())?,
        count(edges.len())?,
        count(triangles.len())?,
    ]);
    for &p in &points {
        push_v(words, p);
    }
    for face in faces {
        let normal = turn(face.normal);
        let ring = corners(face.first_vertex_or_edge, face.num_vertices_or_edges)?;
        let on = *points.get(*ring.first()? as usize)?;
        push_v(words, normal);
        words.push(normal.dot(on).to_bits());
    }
    for edge in edges {
        let [a, b] = edge.vertices.map(|v| points.get(v as usize).copied());
        push_v(words, b? - a?);
    }
    for t in &triangles {
        for &v in t {
            push_v(words, *points.get(v as usize)?);
        }
    }
    Some(points.iter().map(|p| p.length()).fold(0.0, f32::max))
}

/// A mesh's words: `[0, 0, 0, triangles]` and the triangles' corners.
fn mesh_words(mesh: &TriMesh, words: &mut Vec<u32>) -> Option<f32> {
    let n = mesh.indices().len();
    if n == 0 || n > MAX_MESH_TRIANGLES {
        return None;
    }
    words.extend([0, 0, 0, u32::try_from(n).ok()?]);
    for t in mesh.triangles() {
        for p in [t.a, t.b, t.c] {
            push_v(words, p);
        }
    }
    Some(
        mesh.vertices()
            .iter()
            .map(|p| p.length())
            .fold(0.0, f32::max),
    )
}

/// A decomposition's words: `[parts, 0, 0, 0]`, where each part's hull
/// words start (from the start of all shapes' words), then the hulls.
fn parts_words(
    parts: &[(RPose, rapier3d::geometry::SharedShape)],
    words: &mut Vec<u32>,
) -> Option<f32> {
    if parts.is_empty() || parts.len() > MAX_PARTS {
        return None;
    }
    words.extend([u32::try_from(parts.len()).ok()?, 0, 0, 0]);
    let table = words.len();
    words.resize(table + parts.len(), 0);
    let mut radius = 0.0f32;
    for (k, (pose, shape)) in parts.iter().enumerate() {
        words[table + k] = u32::try_from(words.len()).ok()?;
        let hull = shape.as_convex_polyhedron()?;
        radius = radius.max(hull_words(hull, Some(pose), words)?);
    }
    Some(radius)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rapier3d::geometry::SharedShape;

    #[test]
    fn a_cube_hull_has_its_faces_planes_and_twelve_triangles() {
        let points: Vec<Vector> = (0..8)
            .map(|i| {
                Vector::new(
                    [-1.0, 1.0][i & 1],
                    [-1.0, 1.0][(i >> 1) & 1],
                    [-1.0, 1.0][i >> 2],
                )
            })
            .collect();
        let hull = SharedShape::convex_hull(&points).expect("a cube");
        let shapes = CardShapes::of([&*hull]);
        let card = shapes.shapes[0].expect("on the card");
        assert_eq!(card.kind, HULL);
        assert!((card.a - 3f32.sqrt()).abs() < 1e-5);
        let w = &shapes.words;
        let (points, faces, triangles) = (w[0] as usize, w[1] as usize, w[3] as usize);
        assert_eq!(points, 8);
        assert_eq!(triangles, 12, "{faces} faces fanned");
        // Every face's plane is one unit out, every point on or behind it.
        let plane = |f: usize| {
            let at = 4 + 3 * points + 4 * f;
            let g = |i: usize| f32::from_bits(w[at + i]);
            (Vector::new(g(0), g(1), g(2)), g(3))
        };
        for f in 0..faces {
            let (n, d) = plane(f);
            assert!((d - 1.0).abs() < 1e-5 && (n.length() - 1.0).abs() < 1e-5);
            for p in &points_of(w, points) {
                assert!(n.dot(*p) <= d + 1e-5);
            }
        }
    }

    fn points_of(w: &[u32], n: usize) -> Vec<Vector> {
        (0..n)
            .map(|i| {
                let g = |k: usize| f32::from_bits(w[4 + 3 * i + k]);
                Vector::new(g(0), g(1), g(2))
            })
            .collect()
    }

    #[test]
    fn a_big_mesh_and_a_bent_capsule_stay_off_the_card() {
        let n = 70usize;
        let points: Vec<Vector> = (0..n * n)
            .map(|i| Vector::new((i % n) as f32, 0.0, (i / n) as f32))
            .collect();
        let mut triangles = Vec::new();
        for z in 0..n - 1 {
            for x in 0..n - 1 {
                let i = (z * n + x) as u32;
                let row = n as u32;
                triangles.push([i, i + row, i + 1]);
                triangles.push([i + 1, i + row, i + row + 1]);
            }
        }
        let big = SharedShape::trimesh(points, triangles).expect("a mesh");
        let bent = SharedShape::capsule(Vector::ZERO, Vector::new(1.0, 1.0, 0.0), 0.1);
        let ball = SharedShape::ball(0.5);
        let shapes = CardShapes::of([&*big, &*bent, &*ball]);
        assert_eq!(shapes.shapes[0], None);
        assert_eq!(shapes.shapes[1], None);
        assert_eq!(shapes.shapes[2].map(|s| s.kind), Some(BALL));
        assert!(shapes.words.is_empty());
    }
}
