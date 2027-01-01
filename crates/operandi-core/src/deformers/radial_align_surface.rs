//! Radial Align's Keep Curve: the circle is laid on the mesh's own
//! surface instead of on a flat plane, so a rounded patch keeps the curve it
//! sits on. Operandi's own addition (the maintainer, 2026-12-31); no
//! reference behaviour. Off by default.
//!
//! Each point still gets its place on the flat circle, arc or polygon. It is
//! then moved straight along the shape's own direction until it meets the
//! surface, as a drill would mark it: seen from straight on the shape is
//! exactly round. The surface is the mesh as it was, rounded between its
//! points ([`Surface::at`]), so a coarse cylinder doesn't get flats.
use super::deform_finish::{MovedLead, RadialAlignOptions, Run, SharedRadius};
use super::deform_finish::{radial_targets, run_normal};
use crate::Mesh;
use crate::background_constraint::Background;
use crate::topology_cache::{PointFaces, SideMates};
use glam::{DVec2, DVec3};
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

/// Polygons that meet at more than this are a corner, not a curve. 8-sided
/// cylinders (45°) are still round; 6-sided ones keep their flats.
const CREASE_DEGREES: f64 = 50.;
/// A polygon counts as facing the circle when its normal leans at least
/// this much toward it (a cosine).
const FACING: f64 = 1e-3;
/// A loop none of whose polygons lean toward it by this much (a cosine)
/// runs round the shape, like a ring on a tube.
const LEANS: f64 = 0.2;
/// How far past the points and their targets the surface is looked at, as a
/// multiple: a point can be deeper than it is far out.
const REACH: f64 = 1.5;
/// Off the mesh's open border the surface goes on straight, unless it is
/// this steep (a cosine).
const STEEP: f64 = 0.2;
/// Passes that bring a point back in line after the surface's own rounding
/// moved it sideways; each one shrinks the error many times.
const LINE_UP_PASSES: usize = 16;
/// In line enough, as a part of the reach.
const IN_LINE: f64 = 1e-12;
/// An inner point this far (as a part of the reach) from where the drill
/// meets the surface is under an overhang.
const OVERHANG: f64 = 1e-6;
/// Points one thread works on at a time; fewer than this aren't worth
/// handing out.
const SHARE: usize = 256;
/// How many smoothing passes points slide level before they are laid on the
/// surface again: finding the nearest place is the slow part.
const SLIDE_PASSES: u32 = 10;
/// No place in a list.
const NONE: u32 = u32::MAX;
/// Slack at triangle edges, so a line along a shared edge isn't lost.
const EDGE_SLACK: f64 = 1e-9;

/// The way the circle faces and the flat directions across it.
#[derive(Clone, Copy)]
struct Frame {
    origin: DVec3,
    u: DVec3,
    v: DVec3,
    /// Out of the surface.
    out: DVec3,
}
impl Frame {
    fn flat(&self, p: DVec3) -> DVec2 {
        let d = p - self.origin;
        DVec2::new(d.dot(self.u), d.dot(self.v))
    }
    fn depth(&self, p: DVec3) -> f64 {
        (p - self.origin).dot(self.out)
    }
    fn point(&self, flat: DVec2) -> DVec3 {
        self.origin + self.u * flat.x + self.v * flat.y
    }
}

struct Triangle {
    points: [DVec3; 3],
    normals: [DVec3; 3],
    /// Its corners seen along the frame.
    flat: [DVec2; 3],
    /// Which sides (0-1, 1-2, 2-0) are the mesh's open border.
    open: [bool; 3],
    /// Which corners are on the open border.
    rim: [bool; 3],
}

/// Triangles filed by where they lie in the frame, so a point only looks at
/// the few under it.
struct Grid {
    low: DVec2,
    cell: DVec2,
    side: usize,
    /// Where each cell's triangles start in `filed`, and the end.
    starts: Vec<u32>,
    filed: Vec<u32>,
}
impl Grid {
    /// More cells than this only cost memory.
    const MAX_SIDE: usize = 256;

    fn new(triangles: &[Triangle]) -> Self {
        let corners = || triangles.iter().flat_map(|t| t.flat);
        let low = corners().fold(DVec2::INFINITY, DVec2::min);
        let high = corners().fold(DVec2::NEG_INFINITY, DVec2::max);
        let side = ((triangles.len() as f64).sqrt().ceil() as usize).clamp(1, Self::MAX_SIDE);
        let mut grid = Self {
            low,
            cell: ((high - low) / side as f64).max(DVec2::splat(f64::MIN_POSITIVE)),
            side,
            starts: vec![0; side * side + 1],
            filed: Vec::new(),
        };
        let cells = |grid: &Self, t: &Triangle| {
            let (x0, y0) = grid.at(t.flat[0].min(t.flat[1]).min(t.flat[2]));
            let (x1, y1) = grid.at(t.flat[0].max(t.flat[1]).max(t.flat[2]));
            (y0..=y1).flat_map(move |y| (x0..=x1).map(move |x| y * side + x))
        };
        for t in triangles {
            for c in cells(&grid, t) {
                grid.starts[c + 1] += 1;
            }
        }
        for c in 0..side * side {
            grid.starts[c + 1] += grid.starts[c];
        }
        let mut next = grid.starts.clone();
        grid.filed = vec![0; grid.starts[side * side] as usize];
        for (i, t) in triangles.iter().enumerate() {
            for c in cells(&grid, t) {
                grid.filed[next[c] as usize] = i as u32;
                next[c] += 1;
            }
        }
        grid
    }
    fn at(&self, p: DVec2) -> (usize, usize) {
        let c = (p - self.low) / self.cell;
        let index = |x: f64| (x.max(0.) as usize).min(self.side - 1);
        (index(c.x), index(c.y))
    }
    fn under(&self, p: DVec2) -> &[u32] {
        let (x, y) = self.at(p);
        let c = y * self.side + x;
        &self.filed[self.starts[c] as usize..self.starts[c + 1] as usize]
    }
}

/// The mesh's surface near one run.
struct Surface {
    frame: Frame,
    /// The run goes round the shape, so nothing faces it: points go to the
    /// nearest place on the surface instead of along the frame.
    wraps: bool,
    reach: f64,
    triangles: Vec<Triangle>,
    grid: Grid,
    /// The triangles sorted for `nearest`, made when it's first needed.
    tree: OnceLock<Background>,
}

/// Normals (unit) and areas of some polygons and of all the ones that
/// touch them.
struct Normals<'a> {
    mesh: &'a Mesh,
    /// Each polygon's place in `known`.
    place: Vec<u32>,
    known: Vec<(DVec3, f64)>,
    /// Each one's angles at its corners, and where they start in the list.
    angles: Vec<f64>,
    starts: Vec<u32>,
}
impl<'a> Normals<'a> {
    fn new(mesh: &'a Mesh, faces: &[u32]) -> Self {
        let around = mesh.point_faces();
        let mut place = vec![NONE; mesh.faces.len()];
        let mut listed = Vec::new();
        for &f in faces {
            for &v in &mesh.faces[f as usize].vertices {
                for &g in around.of(v) {
                    if place[g as usize] == NONE {
                        place[g as usize] = listed.len() as u32;
                        listed.push(g);
                    }
                }
            }
        }
        let listed = || listed.par_iter().with_min_len(SHARE);
        let known = listed().map(|&f| face_normal(mesh, f)).collect();
        let angles = (listed())
            .flat_map_iter(|&f| {
                let n = mesh.faces[f as usize].vertices.len();
                (0..n).map(move |i| corner_angle(mesh, f, i))
            })
            .collect();
        let starts = (listed().map(|&f| mesh.faces[f as usize].vertices.len() as u32))
            .collect::<Vec<_>>()
            .into_iter()
            .scan(0, |next, n| Some(std::mem::replace(next, *next + n)))
            .collect();
        Self {
            mesh,
            place,
            known,
            angles,
            starts,
        }
    }
    /// None and no area for a curve on its own, away from the polygons.
    fn of(&self, f: u32) -> (DVec3, f64) {
        (self.known.get(self.place[f as usize] as usize))
            .copied()
            .unwrap_or_default()
    }

    fn angle(&self, f: u32, point: u32) -> f64 {
        let ring = &self.mesh.faces[f as usize].vertices;
        let start = self.starts[self.place[f as usize] as usize] as usize;
        (ring.iter().position(|&v| v == point)).map_or(0., |i| self.angles[start + i])
    }
    /// The surface's direction at polygon `f`'s corner on `point`: the
    /// polygons around it that aren't across a corner of the shape, by area
    /// and angle, so a thin bevel doesn't tip the flat beside it.
    fn corner(&self, f: u32, point: u32, around: &[u32]) -> DVec3 {
        let (own, _) = self.of(f);
        let limit = CREASE_DEGREES.to_radians().cos();
        let mut sum = DVec3::ZERO;
        for &g in around {
            let (n, area) = self.of(g);
            if n.dot(own) >= limit {
                sum += n * area * self.angle(g, point);
            }
        }
        let n = sum.normalize_or_zero();
        if n == DVec3::ZERO { own } else { n }
    }
}

fn face_normal(mesh: &Mesh, f: u32) -> (DVec3, f64) {
    if mesh.is_polyline(f as usize) {
        return (DVec3::ZERO, 0.);
    }
    let ring = &mesh.faces[f as usize].vertices;
    let sum = crate::geometry::polygon_maths::cross_sum_indexed(&mesh.vertices, ring);
    (sum.normalize_or_zero(), sum.length())
}

fn corner_angle(mesh: &Mesh, f: u32, i: usize) -> f64 {
    let ring = &mesh.faces[f as usize].vertices;
    let n = ring.len();
    let at = |i: usize| mesh.vertices[ring[i % n] as usize];
    let (a, b) = (at(i + 1) - at(i), at(i + n - 1) - at(i));
    a.cross(b).length().atan2(a.dot(b))
}

/// The polygons joined to the ones on `points` that come within `reach` of
/// `middle`. Other parts of the mesh are left out, however close they are.
fn nearby_faces(mesh: &Mesh, points: &[u32], middle: DVec3, reach: f64) -> Vec<u32> {
    let around = mesh.point_faces();
    let mates = mesh.side_mates();
    let near = |f: u32| {
        let ring = &mesh.faces[f as usize].vertices;
        let c = mesh.center(f as usize);
        let size = (ring.iter())
            .map(|&v| mesh.vertices[v as usize].distance(c))
            .fold(0., f64::max);
        c.distance(middle) <= reach + size
    };
    let mut seen = vec![false; mesh.faces.len()];
    let mut first = |f: u32| !std::mem::replace(&mut seen[f as usize], true);
    let mut found: Vec<u32> = (points.iter())
        .flat_map(|&v| around.of(v))
        .copied()
        .filter(|&f| !mesh.is_polyline(f as usize) && first(f))
        .collect();
    let mut next = 0;
    while next < found.len() {
        let f = found[next] as usize;
        next += 1;
        for side in 0..mesh.faces[f].vertices.len() {
            if let Some((g, _)) = mates.of(f, side) {
                let g = g as u32;
                if !seen[g as usize] && near(g) {
                    seen[g as usize] = true;
                    found.push(g);
                }
            }
        }
    }
    found
}

/// Polygon `f` as triangles of the surface. Empty when it is too broken to
/// split: it has no surface to follow.
fn face_triangles(
    mesh: &Mesh,
    f: u32,
    frame: &Frame,
    normals: &Normals,
    around: &PointFaces,
    mates: &SideMates,
) -> Vec<Triangle> {
    let ring = &mesh.faces[f as usize].vertices;
    let n = ring.len();
    let corners: Vec<DVec3> = (ring.iter())
        .map(|&v| normals.corner(f, v, around.of(v)))
        .collect();
    let open = |a: usize, b: usize| {
        ((a + 1) % n == b && mates.of(f as usize, a).is_none())
            || ((b + 1) % n == a && mates.of(f as usize, b).is_none())
    };
    let on_rim = |v: u32, g: u32| {
        let ring = &mesh.faces[g as usize].vertices;
        let n = ring.len();
        !mesh.is_polyline(g as usize)
            && (ring.iter().position(|&u| u == v)).is_some_and(|i| {
                mates.of(g as usize, i).is_none() || mates.of(g as usize, (i + n - 1) % n).is_none()
            })
    };
    let rim: Vec<bool> = (ring.iter())
        .map(|&v| around.of(v).iter().any(|&g| on_rim(v, g)))
        .collect();
    (mesh.surface_triangles(f as usize).unwrap_or_default())
        .into_iter()
        .map(|t| (t, t.map(|i| mesh.vertices[ring[i] as usize])))
        // One without any area has no inside to be on.
        .filter(|(_, [a, b, c])| (b - a).cross(c - a).length_squared() > 0.)
        .map(|(t, points)| Triangle {
            points,
            normals: t.map(|i| corners[i]),
            flat: points.map(|p| frame.flat(p)),
            open: [open(t[0], t[1]), open(t[1], t[2]), open(t[2], t[0])],
            rim: t.map(|i| rim[i]),
        })
        .collect()
}

impl Surface {
    /// The surface round `run`; `also` are more places it has to reach (the
    /// targets, and the points inside the run).
    fn new(mesh: &Mesh, run: &Run, also: impl Iterator<Item = DVec3>) -> Self {
        let pos: Vec<DVec3> = (run.points.iter())
            .map(|&v| mesh.vertices[v as usize])
            .collect();
        let origin = pos.iter().sum::<DVec3>() / pos.len() as f64;
        let reach = (pos.iter().copied().chain(also))
            .map(|p| p.distance(origin))
            .fold(0., f64::max)
            * REACH;
        let faces = nearby_faces(mesh, &run.points, origin, reach);
        let normals = Normals::new(mesh, &faces);
        let (out, wraps) = facing(mesh, run, run_normal(&pos), &normals);
        let u = out.any_orthonormal_vector();
        let frame = Frame {
            origin,
            u,
            v: out.cross(u),
            out,
        };
        let (around, mates) = (mesh.point_faces(), mesh.side_mates());
        let (around, mates): (&PointFaces, &SideMates) = (&around, &mates);
        let faces: Vec<u32> = (faces.into_iter())
            .filter(|&f| wraps || normals.of(f).0.dot(out) >= FACING)
            .collect();
        let triangles: Vec<Triangle> = (faces.par_iter().with_min_len(SHARE))
            .flat_map_iter(|&f| face_triangles(mesh, f, &frame, &normals, around, mates))
            .collect();
        Self {
            frame,
            wraps,
            reach,
            grid: Grid::new(&triangles),
            triangles,
            tree: OnceLock::new(),
        }
    }

    /// The rounded surface over triangle `t` at the corner weights `w`, and
    /// its direction there. Each corner says how far the surface has curved
    /// away from the flat triangle; on a sphere or a cylinder the answer is
    /// exactly on it, at any coarseness, and on a flat it is the triangle.
    fn at(&self, t: usize, w: DVec3) -> (DVec3, DVec3) {
        let t = &self.triangles[t];
        let blend = |of: &[DVec3; 3]| of[0] * w.x + of[1] * w.y + of[2] * w.z;
        let flat = blend(&t.points);
        let normal = blend(&t.normals);
        let length = normal.length();
        let rise: f64 = (0..3)
            .map(|i| w[i] * (t.points[i] - flat).dot(t.normals[i]))
            .sum();
        let normal = normal.normalize_or_zero();
        (flat + normal * (rise / (1. + length)), normal)
    }

    /// The triangle a line through `flat` along the frame meets, the one
    /// closest to `depth` when there are several.
    fn hit(&self, flat: DVec2, depth: f64) -> Option<(usize, DVec3)> {
        let mut best: Option<(f64, usize, DVec3)> = None;
        for &i in self.grid.under(flat) {
            let t = &self.triangles[i as usize];
            let [a, b, c] = t.flat;
            let area = (b - a).perp_dot(c - a);
            if area == 0. {
                continue;
            }
            let y = (flat - a).perp_dot(c - a) / area;
            let z = (b - a).perp_dot(flat - a) / area;
            let w = DVec3::new(1. - y - z, y, z);
            if w.min_element() < -EDGE_SLACK {
                continue;
            }
            let at = (0..3).map(|k| t.points[k] * w[k]).sum::<DVec3>();
            let off = (self.frame.depth(at) - depth).abs();
            if best.is_none_or(|(o, ..)| off < o) {
                best = Some((off, i as usize, w));
            }
        }
        best.map(|(_, i, w)| (i, w))
    }

    /// Call it before threads share the surface: making the tree is itself
    /// split over the threads, and one waiting for another would hang.
    fn tree(&self) -> &Background {
        self.tree.get_or_init(|| {
            let points = self.triangles.iter().flat_map(|t| t.points).collect();
            let corners = (0..self.triangles.len() as u32).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]);
            Background::of_triangles(points, corners.collect())
        })
    }

    /// The nearest place on the surface: its triangle and corner weights.
    fn nearest(&self, p: DVec3) -> Option<(usize, DVec3)> {
        let (i, q) = self.tree().nearest_triangle(p)?;
        let [a, b, c] = self.triangles[i].points;
        let n = (b - a).cross(c - a);
        let area = n.length_squared();
        let y = (q - a).cross(c - a).dot(n) / area;
        let z = (b - a).cross(q - a).dot(n) / area;
        Some((i, DVec3::new(1. - y - z, y, z)))
    }

    /// Where points go: each was at the first place and its flat place is
    /// the second. With no surface at all that is where it stays.
    fn place(&self, moves: &[(DVec3, DVec3)]) -> Vec<DVec3> {
        let moves = || moves.par_iter().with_min_len(SHARE);
        if self.wraps {
            self.tree();
            return moves().map(|&(_, to)| self.settle(to).0).collect();
        }
        let met: Vec<Option<DVec3>> = moves().map(|&(from, to)| self.along(from, to)).collect();
        if met.iter().any(Option::is_none) {
            self.tree();
        }
        (met.into_par_iter().zip(moves()))
            .map(|(p, &(from, to))| p.unwrap_or_else(|| self.past_the_edge(from, to)))
            .collect()
    }

    /// The nearest place on the rounded surface, and its direction there.
    fn settle(&self, p: DVec3) -> (DVec3, DVec3) {
        (self.nearest(p)).map_or((p, DVec3::ZERO), |(t, w)| self.at(t, w))
    }

    /// Where the line along the frame through the flat place `to` meets the
    /// surface, if it does.
    fn along(&self, from: DVec3, to: DVec3) -> Option<DVec3> {
        let want = self.frame.flat(to);
        let depth = self.frame.depth(from);
        let mut aim = want;
        let mut best: Option<(f64, DVec3)> = None;
        for _ in 0..LINE_UP_PASSES {
            let Some((t, w)) = self.hit(aim, depth) else {
                break;
            };
            let p = self.at(t, w).0;
            let off = self.frame.flat(p) - want;
            if best.is_none_or(|(o, _)| off.length() < o) {
                best = Some((off.length(), p));
            }
            if off.length() <= self.reach * IN_LINE {
                break;
            }
            aim -= off;
        }
        best.map(|(_, p)| p)
    }

    /// A place the surface doesn't reach: off an open border it goes on
    /// straight; past a corner or the shape's outline the point stops there.
    fn past_the_edge(&self, from: DVec3, to: DVec3) -> DVec3 {
        let base = self.frame.point(self.frame.flat(to));
        let wanted = base + self.frame.out * self.frame.depth(from);
        let Some((t, w)) = self.nearest(wanted) else {
            return to;
        };
        let (p, normal) = self.at(t, w);
        let on = |side: usize| w[(side + 2) % 3] <= EDGE_SLACK;
        let t = &self.triangles[t];
        // At a corner the nearest triangle may only touch the border there.
        let open = (0..3).any(|i| (t.open[i] && on(i)) || (t.rim[i] && w[i] >= 1. - EDGE_SLACK));
        let lean = normal.dot(self.frame.out);
        if !open || lean < STEEP {
            return p;
        }
        base + self.frame.out * ((p - base).dot(normal) / lean)
    }
}

/// The run's normal turned to point out of the surface, and whether the run
/// goes round the shape instead of lying on one side of it.
fn facing(mesh: &Mesh, run: &Run, normal: DVec3, normals: &Normals) -> (DVec3, bool) {
    let around = mesh.point_faces();
    let faces: BTreeSet<u32> = (run.points.iter())
        .flat_map(|&v| around.of(v))
        .copied()
        .collect();
    let (mut toward, mut away) = (0., 0.);
    for f in faces {
        let (n, area) = normals.of(f);
        let lean = n.dot(normal);
        if lean >= LEANS {
            toward += area * lean;
        } else if lean <= -LEANS {
            away -= area * lean;
        }
    }
    let out = if away > toward { -normal } else { normal };
    // Both ways about as much is a loop round the widest part of a ball.
    (out, f64::max(toward, away) <= 2. * f64::min(toward, away))
}

/// Points inside the runs that hang together, and the runs round them.
struct Inside {
    /// The inside points, then the border points next to them.
    points: Vec<u32>,
    /// How many of `points` are inside.
    inner: usize,
    runs: BTreeSet<usize>,
    /// Each inside point's neighbours along the mesh's edges, as places in
    /// `points`, and where each one's start in the list.
    rings: Vec<u32>,
    starts: Vec<u32>,
}
impl Inside {
    fn inner(&self) -> &[u32] {
        &self.points[..self.inner]
    }
    /// The average of inside point `i`'s neighbours.
    fn middle(&self, i: usize, at: &[DVec3]) -> DVec3 {
        let ring = &self.rings[self.starts[i] as usize..self.starts[i + 1] as usize];
        ring.iter().map(|&u| at[u as usize]).sum::<DVec3>() / ring.len() as f64
    }
}

fn insides(mesh: &Mesh, runs: &[Run], inner: &[u32]) -> Vec<Inside> {
    let around = mesh.point_faces();
    // Every point next to `v` along an edge, once.
    let ring = |v: u32, out: &mut Vec<u32>| {
        out.clear();
        for &f in around.of(v) {
            let c = &mesh.faces[f as usize].vertices;
            for i in (0..c.len()).filter(|&i| c[i] == v) {
                for u in [c[(i + 1) % c.len()], c[(i + c.len() - 1) % c.len()]] {
                    if !out.contains(&u) {
                        out.push(u);
                    }
                }
            }
        }
    };
    let mut is_inner = vec![false; mesh.vertices.len()];
    for &v in inner {
        is_inner[v as usize] = true;
    }
    let mut run_of = vec![NONE; mesh.vertices.len()];
    for (i, run) in runs.iter().enumerate() {
        for &v in &run.points {
            run_of[v as usize] = i as u32;
        }
    }
    let mut place = vec![NONE; mesh.vertices.len()];
    let mut near = Vec::new();
    let mut out = Vec::new();
    for &first in inner {
        if place[first as usize] != NONE {
            continue;
        }
        let mut patch = Inside {
            points: vec![first],
            inner: 0,
            runs: BTreeSet::new(),
            rings: Vec::new(),
            starts: vec![0],
        };
        place[first as usize] = 0;
        // Neighbours by point number first: the border's places come after
        // the last inside point's.
        let mut next = 0;
        while next < patch.points.len() {
            ring(patch.points[next], &mut near);
            next += 1;
            for &u in &near {
                if is_inner[u as usize] && place[u as usize] == NONE {
                    place[u as usize] = patch.points.len() as u32;
                    patch.points.push(u);
                }
            }
            patch.rings.extend(&near);
            patch.starts.push(patch.rings.len() as u32);
        }
        patch.inner = patch.points.len();
        let border = patch.inner;
        for u in &mut patch.rings {
            let v = *u as usize;
            if !is_inner[v] && place[v] == NONE {
                place[v] = patch.points.len() as u32;
                patch.points.push(*u);
                if run_of[v] != NONE {
                    patch.runs.insert(run_of[v] as usize);
                }
            }
            *u = place[v];
        }
        // Another patch may share this border.
        for &v in &patch.points[border..] {
            place[v as usize] = NONE;
        }
        out.push(patch);
    }
    out
}

/// Spreads the points inside a run evenly between its moved border and lays
/// them on the surface. Smoothing happens flat, as with Flatten, so it
/// evens out the spacing and leaves the curve to the surface.
fn place_inside(
    mesh: &Mesh,
    out: &mut Mesh,
    patch: &Inside,
    surface: &Surface,
    iterations: u32,
    lead: Option<&MovedLead>,
    weight: &dyn Fn(u32) -> f64,
) {
    let old = |v: u32| mesh.vertices[v as usize];
    let overhang = surface.wraps || {
        let still: Vec<(DVec3, DVec3)> =
            (patch.inner().iter()).map(|&v| (old(v), old(v))).collect();
        (surface.place(&still).iter().zip(&still))
            .any(|(p, (was, _))| p.distance(*was) > surface.reach * OVERHANG)
    };
    // Seen along the frame an overhang would fold up, so there each pass
    // slides the points along the surface itself.
    if overhang {
        surface.tree();
    }
    let settle = |p: DVec3| {
        if overhang {
            surface.settle(p)
        } else {
            (surface.frame.point(surface.frame.flat(p)), DVec3::ZERO)
        }
    };
    let (mut at, mut ups): (Vec<DVec3>, Vec<DVec3>) = (patch.points.par_iter())
        .with_min_len(SHARE)
        .enumerate()
        .map(|(i, &v)| {
            if i >= patch.inner {
                let p = out.vertices[v as usize];
                return if overhang {
                    (p, DVec3::ZERO)
                } else {
                    settle(p)
                };
            }
            let shift = (lead.filter(|l| l.inner.contains(&v))).map_or(DVec3::ZERO, |l| l.offset);
            settle(old(v) + shift)
        })
        .unzip();
    let mut moved = at.clone();
    for pass in 1..=iterations {
        (moved[..patch.inner].par_iter_mut().zip(&mut ups))
            .with_min_len(SHARE)
            .enumerate()
            .for_each(|(i, (to, up))| {
                let middle = patch.middle(i, &at);
                if !overhang {
                    *to = middle;
                    return;
                }
                // Only sideways: the middle itself lies inside a tube, as
                // near to one face as to the next, and would slip.
                *to = middle - *up * (middle - at[i]).dot(*up);
                if pass % SLIDE_PASSES == 0 {
                    (*to, *up) = surface.settle(*to);
                }
            });
        std::mem::swap(&mut at, &mut moved);
    }
    let moves: Vec<(u32, (DVec3, DVec3))> = (patch.inner().iter().zip(&at))
        .map(|(&v, &to)| (v, old(v), to, weight(v)))
        .filter(|(.., k)| *k != 0.)
        .map(|(v, p, to, k)| (v, (p, p + (to - p) * k)))
        .collect();
    let (points, moves): (Vec<u32>, Vec<_>) = moves.into_iter().unzip();
    let placed = if overhang {
        (moves.par_iter().with_min_len(SHARE))
            .map(|&(_, to)| settle(to).0)
            .collect()
    } else {
        surface.place(&moves)
    };
    for (v, p) in points.into_iter().zip(placed) {
        out.vertices[v as usize] = p;
    }
}

/// Radial Align with Keep Curve on: each run on its own circle, laid on
/// the surface, and the points inside spread between.
pub(super) fn keep_curve(
    mesh: &Mesh,
    runs: &[Run],
    inner: &[u32],
    o: &RadialAlignOptions,
    weight: &dyn Fn(u32) -> f64,
    (lead, shared): (Option<&MovedLead>, Option<&SharedRadius>),
) -> Mesh {
    let mut out = mesh.clone();
    let patches = insides(mesh, runs, inner);
    let mut surfaces: BTreeMap<usize, Surface> = BTreeMap::new();
    for (index, run) in runs.iter().enumerate().filter(|(_, r)| r.points.len() >= 3) {
        let pos: Vec<DVec3> = (run.points.iter())
            .map(|&v| mesh.vertices[v as usize])
            .collect();
        let own = shared.map_or(*o, |s| s.options(index, &pos, o));
        let offset = (lead.filter(|l| l.run == index)).map_or(DVec3::ZERO, |l| l.offset);
        let targets: Vec<DVec3> = (radial_targets(&pos, run.closed, &own).into_iter())
            .map(|t| t + offset)
            .collect();
        let inside = (patches.iter().filter(|p| p.runs.contains(&index)))
            .flat_map(|p| p.inner().iter().map(|&v| mesh.vertices[v as usize]));
        let surface = Surface::new(mesh, run, targets.iter().copied().chain(inside));
        let moves: Vec<(u32, (DVec3, DVec3))> = (run.points.iter().zip(&pos).zip(&targets))
            .map(|((&v, &p), &t)| (v, (p, t), weight(v)))
            .filter(|(.., k)| *k != 0.)
            .map(|(v, (p, t), k)| (v, (p, p + (t - p) * k)))
            .collect();
        let (points, moves): (Vec<u32>, Vec<_>) = moves.into_iter().unzip();
        for (v, p) in points.into_iter().zip(surface.place(&moves)) {
            out.vertices[v as usize] = p;
        }
        surfaces.insert(index, surface);
    }
    for patch in &patches {
        // A patch with a hole has two borders; the outer one sets the way
        // it faces.
        let outer = (patch.runs.iter())
            .filter_map(|r| surfaces.get(r))
            .max_by(|a, b| a.reach.total_cmp(&b.reach));
        if let Some(surface) = outer {
            place_inside(
                mesh,
                &mut out,
                patch,
                surface,
                o.smoothing_iterations,
                lead,
                weight,
            );
        }
    }
    out
}
