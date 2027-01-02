//! The tubes an item's curves render as (curve_render.rs, CRV-01 to
//! CRV-48), as an ordinary closed mesh: materials, light, section cuts and
//! every renderer treat them as they do any surface.
//!
//! A round tube is a ball swept along the curve: its ends are half balls
//! that reach one radius past the end and its corners are round outside. A
//! polygon tube has flat sides whose corners lie on the radius, corners
//! that come to a point, and flat ends at the curve's ends (CRV-05).
//!
//! Both are rings of points joined up. Where the curve bends a little one
//! ring lies halfway between the two directions; where a round tube turns a
//! corner a fan of rings turns round the corner's point, which makes the
//! round outside. Inside the corner all rings of the fan meet in the line
//! where the two straight tubes do; were they to turn there too, their
//! backs would lie in the tubes' own surface and show as black specks.
//!
//! A tube's corners are worked out on the whole curve and cut afterwards, so
//! animating Start doesn't spin its sides (CRV-20 to CRV-22).
use crate::curves::sample;
use crate::render::curve_render::CurveRender;
use crate::{Face, Mesh, PolygonRepresentation};
use glam::{DQuat, DVec2, DVec3};

/// Segments per span of a smooth curve. Twice what hair gets
/// (`meshop_strand_tubes::SPAN_POINTS`): these tubes may be thick. Fixed,
/// so a moving curve keeps its points and blurs.
const SPAN_STEPS: usize = 12;
/// A round tube's sides, and how many rings (all the item's tubes together)
/// may have that many: an item with a great many curves gets fewer, where
/// each is too thin in the picture to tell.
const ROUND_SIDES: [(usize, u32); 3] = [(50_000, 24), (200_000, 12), (usize::MAX, 8)];
/// Rings in a round end, from the tube to the tip.
const CAP_RINGS: u32 = 6;
/// Rings round a round corner.
const CORNER_RINGS: u32 = 9;
/// A round tube bending more than this at a point (about 12 degrees) gets a
/// round corner there; less needs one ring.
const CORNER_COS: f64 = 0.978;
/// The longest point a polygon tube's corner may have, in radii. Only a
/// line that all but doubles back would pass it.
const POINT_MAX: f64 = 10.0;
/// Points nearer together than this share of the curve's length are one.
const SAME: f64 = 1e-9;
/// How far a segment's middle may be off the thickness its ends give before
/// it is split, as a share of that thickness, and the most times it is.
const TAPER: f64 = 0.02;
const SPLITS: u32 = 10;
/// A curve this near to the item's X axis (the sine of the angle) has its
/// first corner along Y instead (CRV-20).
const ALONG_X: f64 = 1e-4;

/// An item's curves as tubes.
pub struct CurveTubes {
    /// Closed tubes. Each polygon has its curve's material, part and
    /// selection sets, and UVs of its own (CRV-60 to CRV-65): V along the
    /// part that renders, 0 to 1 by length, U once round from the first
    /// corner, anticlockwise seen from the start.
    pub mesh: Mesh,
    /// Each polygon's normal at each of its corners. The sides of both kinds
    /// shade smooth, whatever the material's smoothing says; a flat end is
    /// flat, with a sharp edge (CRV-25, CRV-26).
    pub normals: Vec<Vec<DVec3>>,
}

/// The tubes of the curves and lines in `mesh`; `None` when it has none or
/// nothing of them shows. `radius` gives half the thickness at a point, both
/// in the mesh's own space.
pub fn curve_tubes(
    mesh: &Mesh,
    look: &CurveRender,
    radius: &dyn Fn(DVec3) -> f64,
) -> Option<CurveTubes> {
    if !look.draws() {
        return None;
    }
    let paths: Vec<(usize, Path)> = (0..mesh.faces.len())
        .filter_map(|f| Some((f, Path::of(mesh, f, look, radius)?)))
        .collect();
    if paths.is_empty() {
        return None;
    }
    let sides = if look.polygon_tubes {
        look.sides
    } else {
        let rings = paths.iter().map(|(_, p)| p.points.len()).sum::<usize>();
        ROUND_SIDES.iter().find(|(most, _)| rings <= *most)?.1
    };
    let mut build = Build {
        sides,
        round: !look.polygon_tubes,
        mesh: Mesh::default(),
        normals: Vec::new(),
    };
    let mut curves = Vec::with_capacity(paths.len());
    for (face, path) in &paths {
        let first = build.mesh.faces.len() as u32;
        build.tube(path, &mesh.faces[*face]);
        curves.push((*face as u32, first..build.mesh.faces.len() as u32));
    }
    // A material masked to a selection set of the curves is on their tubes.
    for (name, set) in &mesh.attributes.polygon_sets {
        let tubes = curves.iter().filter(|(face, _)| set.contains(face));
        let polygons = tubes.flat_map(|(_, polygons)| polygons.clone()).collect();
        let sets = &mut build.mesh.attributes.polygon_sets;
        sets.insert(name.clone(), polygons);
    }
    Some(CurveTubes {
        mesh: build.mesh,
        normals: build.normals,
    })
}

/// One point a tube runs through.
#[derive(Clone, Copy)]
struct Stop {
    at: DVec3,
    radius: f64,
    /// How far along the whole curve it is, 0 to 1.
    along: f64,
    /// The direction the tube arrives in, and that of its first corner,
    /// square to it.
    facing: DVec3,
    side: DVec3,
}

/// The turn from direction `a` to `b`: its axis and angle.
fn turn(a: DVec3, b: DVec3) -> (DVec3, f64) {
    // Straight back has no axis of its own: any will do.
    let axis = a.cross(b).try_normalize();
    (
        axis.unwrap_or(a.any_orthonormal_vector()),
        a.angle_between(b),
    )
}

/// `side`, square to `a`, carried to `b` with the least twist (CRV-21).
fn carried(side: DVec3, a: DVec3, b: DVec3) -> DVec3 {
    let (axis, angle) = turn(a, b);
    let side = DQuat::from_axis_angle(axis, angle) * side;
    (side - b * b.dot(side)).normalize_or(b.any_orthonormal_vector())
}

/// A curve, or the part of it that renders, as points.
struct Path {
    /// No two neighbours in the same place; a closed path doesn't repeat
    /// its first point once it is done.
    points: Vec<Stop>,
    closed: bool,
    /// Round a closed curve the carried corner comes back turned by so
    /// much; that is spread along it, so the ends meet.
    spread: f64,
    /// The part of the curve that renders, by length.
    part: (f64, f64),
}

impl Path {
    /// Polygon `face` of `mesh` when it is a curve or a line with a part
    /// that shows.
    fn of(
        mesh: &Mesh,
        face: usize,
        look: &CurveRender,
        radius: &dyn Fn(DVec3) -> f64,
    ) -> Option<Self> {
        let Some(&PolygonRepresentation::Polyline { closed, curve }) =
            mesh.attributes.representations.get(face)
        else {
            return None;
        };
        let ids = &mesh.faces[face].vertices;
        let cage: Vec<DVec3> = ids.iter().map(|&v| mesh.vertices[v as usize]).collect();
        let mut line = sample(&cage, curve, closed, SPAN_STEPS);
        if closed && let Some(&first) = line.first() {
            line.push(first);
        }
        let mut path = Self::measured(&line)?;
        // Two points can't go round: such a line goes there and back.
        path.closed = closed && path.points.len() > 3;
        path.turn_sides();
        path.keep(look.start, look.end);
        path.thicken(radius);
        if path.closed {
            path.points.pop();
        }
        (path.points.len() >= 2).then_some(path)
    }

    /// `line` without repeated points, each with its place along it.
    fn measured(line: &[DVec3]) -> Option<Self> {
        let length: f64 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
        if !(length.is_finite() && length > 0.0) {
            return None;
        }
        let mut points: Vec<Stop> = Vec::with_capacity(line.len());
        let mut gone = 0.0;
        for (k, &at) in line.iter().enumerate() {
            if k > 0 {
                gone += at.distance(line[k - 1]);
            }
            let along = gone / length;
            if points.last().is_none_or(|last| along - last.along > SAME) {
                points.push(Stop {
                    at,
                    radius: 0.0,
                    along,
                    facing: DVec3::ZERO,
                    side: DVec3::ZERO,
                });
            }
        }
        points.last_mut()?.along = 1.0;
        Some(Self {
            points,
            closed: false,
            spread: 0.0,
            part: (0.0, 1.0),
        })
    }

    /// Gives every point of the whole curve its first corner's direction:
    /// the item's X axis at the start (CRV-20), then the least twist.
    fn turn_sides(&mut self) {
        let directions: Vec<DVec3> = (self.points.windows(2))
            .map(|w| (w[1].at - w[0].at).normalize_or(DVec3::Y))
            .collect();
        let first = directions[0];
        let across = DVec3::X - first * first.x;
        let across = if across.length() < ALONG_X {
            DVec3::Y - first * first.y
        } else {
            across
        };
        let start = across.normalize();
        (self.points[0].facing, self.points[0].side) = (first, start);
        let mut side = start;
        for (k, &direction) in directions.iter().enumerate() {
            side = carried(side, directions[k.saturating_sub(1)], direction);
            let end = &mut self.points[k + 1];
            (end.facing, end.side) = (direction, side);
        }
        if self.closed {
            let last = directions[directions.len() - 1];
            let back = carried(side, last, first);
            self.spread = back.cross(start).dot(first).atan2(back.dot(start));
            for p in &mut self.points {
                p.side = DQuat::from_axis_angle(p.facing, self.spread * p.along) * p.side;
            }
            self.points[0] = Stop {
                at: self.points[0].at,
                along: 0.0,
                ..self.points[directions.len()]
            };
        }
    }

    /// The point `share` of the way from `a` to its neighbour `b`.
    fn between(&self, a: &Stop, b: &Stop, share: f64) -> Stop {
        let along = a.along + (b.along - a.along) * share;
        let turned = DQuat::from_axis_angle(b.facing, self.spread * (along - b.along));
        Stop {
            at: a.at.lerp(b.at, share),
            radius: 0.0,
            along,
            facing: b.facing,
            side: turned * b.side,
        }
    }

    /// Keeps what lies from `start` to `end` along the curve. A closed one
    /// opens at its first point.
    fn keep(&mut self, start: f64, end: f64) {
        if start <= 0.0 && end >= 1.0 {
            return;
        }
        self.part = (start, end);
        let cut = |along: f64| {
            let after = self.points.iter().position(|p| p.along >= along)?;
            let b = &self.points[after];
            let Some(a) = after.checked_sub(1).map(|k| &self.points[k]) else {
                return Some(*b);
            };
            Some(self.between(a, b, (along - a.along) / (b.along - a.along)))
        };
        let (first, last) = (cut(start), cut(end));
        let inside = |p: &&Stop| p.along - start > SAME && end - p.along > SAME;
        let between: Vec<Stop> = self.points.iter().filter(inside).copied().collect();
        self.points = first.into_iter().chain(between).chain(last).collect();
        self.closed = false;
    }

    /// Gives every point its thickness, and a segment more points where
    /// that changes unevenly along it: a tube of so many pixels that passes
    /// the camera.
    fn thicken(&mut self, radius: &dyn Fn(DVec3) -> f64) {
        for p in &mut self.points {
            p.radius = radius(p.at).max(0.0);
        }
        let mut out = Vec::with_capacity(self.points.len());
        for (k, &a) in self.points.iter().enumerate() {
            out.push(a);
            if let Some(&b) = self.points.get(k + 1) {
                self.split(a, b, radius, SPLITS, &mut out);
            }
        }
        self.points = out;
    }

    /// Adds the points between `a` and `b` that their thickness needs.
    fn split(
        &self,
        a: Stop,
        b: Stop,
        radius: &dyn Fn(DVec3) -> f64,
        left: u32,
        out: &mut Vec<Stop>,
    ) {
        let mut middle = self.between(&a, &b, 0.5);
        middle.radius = radius(middle.at).max(0.0);
        let even = a.radius.midpoint(b.radius);
        if left == 0 || (middle.radius - even).abs() <= TAPER * middle.radius.max(even) {
            return;
        }
        self.split(a, middle, radius, left - 1, out);
        out.push(middle);
        self.split(middle, b, radius, left - 1, out);
    }

    /// Where along the part that renders a place on the whole curve is, 0
    /// to 1 (CRV-60).
    fn place(&self, along: f64) -> f64 {
        let (from, to) = self.part;
        ((along - from) / (to - from)).clamp(0.0, 1.0)
    }

    /// The direction from point `k` to the next.
    fn direction(&self, k: usize) -> DVec3 {
        let n = self.points.len();
        (self.points[(k + 1) % n].at - self.points[k].at).normalize_or_zero()
    }
}

/// One ring of a tube.
struct Ring {
    stop: Stop,
    /// The tube's direction here.
    direction: DVec3,
    /// What the ring lies square to: the direction, or at a bend the middle
    /// between both sides' directions.
    square_to: DVec3,
    /// Where its first corner is, square to the direction.
    side: DVec3,
    /// A ring of a round corner: what its points on the inside share.
    inside: Option<Inside>,
}

/// The inside of a round corner.
#[derive(Clone, Copy)]
struct Inside {
    /// The direction into the corner, and the turn from there back to
    /// where the ring stood before the corner.
    towards: DVec3,
    back: DQuat,
    /// The tube's directions before the corner and halfway round it.
    before: DVec3,
    middle: DVec3,
    /// The shorter of the lines that meet here.
    reach: f64,
}

impl Inside {
    /// Where the point `out` of a ring goes, from the corner's point, if
    /// that is on the inside: onto the plane between both tubes.
    fn place(&self, out: DVec3, radius: f64) -> Option<DVec3> {
        let out = self.back * out;
        // The two points on the corner's own axis stay where they are.
        if out.dot(self.towards) < -SAME {
            return None;
        }
        let slide = out.dot(self.middle) / self.before.dot(self.middle);
        // A line too short to get there: the whole inside is hidden in the
        // other tube, and so is a point nearer the corner.
        let share = (self.reach / (slide.abs() * radius)).min(1.0);
        Some((out - self.before * slide) * radius * share)
    }
}

/// The rings along `path`, without its ends.
fn rings(path: &Path, round: bool) -> Vec<Ring> {
    let n = path.points.len();
    let mut out = Vec::with_capacity(n);
    for (k, &stop) in path.points.iter().enumerate() {
        let after = path.direction(if path.closed { k } else { k.min(n - 2) });
        let before = match k {
            0 if !path.closed => after,
            0 => path.direction(n - 1),
            _ => path.direction(k - 1),
        };
        let start = carried(stop.side, stop.facing, before);
        if round && before.dot(after) < CORNER_COS {
            let (axis, angle) = turn(before, after);
            let last = path.points.len() - 1;
            let to = |other: usize| stop.at.distance(path.points[other].at);
            let reach =
                to(if k == 0 { last } else { k - 1 }).min(to(if k == last { 0 } else { k + 1 }));
            let middle = (before + after).try_normalize();
            out.extend((0..CORNER_RINGS).map(|i| {
                let part = angle * f64::from(i) / f64::from(CORNER_RINGS - 1);
                let part = DQuat::from_axis_angle(axis, part);
                let direction = part * before;
                Ring {
                    stop,
                    direction,
                    square_to: direction,
                    side: part * start,
                    inside: middle.map(|middle| Inside {
                        towards: after - before,
                        back: part.inverse(),
                        before,
                        middle,
                        reach,
                    }),
                }
            }));
        } else {
            out.push(Ring {
                stop,
                direction: before,
                square_to: (before + after).try_normalize().unwrap_or(before),
                side: start,
                inside: None,
            });
        }
    }
    out
}

/// A ring's points in the mesh, and the surface's normal at each. Points
/// on the inside of a round corner are the same in its whole fan.
struct Loop {
    points: Vec<u32>,
    normals: Vec<DVec3>,
}

impl Loop {
    /// The `k`th corner of a polygon on this ring, which is at `v`.
    fn corner(&self, k: u32, v: f64) -> Corner {
        let at = k as usize % self.points.len();
        let u = 1.0 - f64::from(k) / self.points.len() as f64;
        (self.points[at], self.normals[at], DVec2::new(u, v))
    }
}

/// One corner of a polygon: its point, normal and UV.
type Corner = (u32, DVec3, DVec2);

/// The mesh the tubes go into.
struct Build {
    sides: u32,
    round: bool,
    mesh: Mesh,
    /// The normals of each polygon's corners.
    normals: Vec<Vec<DVec3>>,
}

impl Build {
    fn tube(&mut self, path: &Path, template: &Face) {
        let rings = rings(path, self.round);
        let circles: Vec<Vec<DVec3>> = (rings.iter())
            .map(|ring| {
                let other = ring.direction.cross(ring.side);
                (0..self.sides)
                    .map(|k| {
                        let angle = std::f64::consts::TAU * f64::from(k) / f64::from(self.sides);
                        ring.side * angle.cos() + other * angle.sin()
                    })
                    .collect()
            })
            .collect();
        let mut loops: Vec<Loop> = Vec::with_capacity(rings.len());
        for (k, (ring, circle)) in rings.iter().zip(&circles).enumerate() {
            // The ring before this one in the same round corner.
            let fan = k.checked_sub(1).filter(|&b| {
                let same = rings[b].stop.along == ring.stop.along;
                same && rings[b].inside.is_some() && ring.inside.is_some()
            });
            let next = self.ring(ring, circle, fan.map(|b| &loops[b]));
            loops.push(next);
        }
        let along = |k: usize| path.place(rings[k].stop.along);
        for k in 1..loops.len() {
            self.band(&loops[k - 1], &loops[k], [along(k - 1), along(k)], template);
        }
        let last = loops.len() - 1;
        if path.closed {
            self.band(&loops[last], &loops[0], [along(last), 1.0], template);
        } else if !self.strip() {
            self.end(&rings[0], &circles[0], &loops[0], 0.0, template);
            self.end(&rings[last], &circles[last], &loops[last], 1.0, template);
        }
    }

    /// Adds the points of `ring`; `fan` is the ring before it in the same
    /// round corner.
    fn ring(&mut self, ring: &Ring, circle: &[DVec3], fan: Option<&Loop>) -> Loop {
        let Stop { at, radius, .. } = ring.stop;
        let across = ring.direction.dot(ring.square_to);
        let mut points = Vec::with_capacity(circle.len());
        let mut normals = Vec::with_capacity(circle.len());
        for (k, &out) in circle.iter().enumerate() {
            let inside = ring.inside.and_then(|i| i.place(out, radius));
            points.push(match (inside, fan) {
                (Some(_), Some(fan)) => fan.points[k],
                (Some(offset), None) => self.point(at + offset),
                (None, _) => {
                    // Slid along the tube onto the ring's plane.
                    let slide = (out.dot(ring.square_to) / across).clamp(-POINT_MAX, POINT_MAX);
                    let slide = if slide.is_finite() { slide } else { 0.0 };
                    self.point(at + (out - ring.direction * slide) * radius)
                }
            });
            let facing = if self.strip() {
                ring.direction.cross(ring.side)
            } else {
                out
            };
            // Halfway round the bend, like the ring.
            normals.push(carried(facing, ring.direction, ring.square_to));
        }
        Loop { points, normals }
    }

    /// Whether the tubes are flat strips (CRV-83).
    fn strip(&self) -> bool {
        !self.round && self.sides == 2
    }

    fn point(&mut self, at: DVec3) -> u32 {
        self.mesh.vertices.push(at);
        self.mesh.vertices.len() as u32 - 1
    }

    /// The polygons between two rings, whose places along the curve are `v`.
    fn band(&mut self, from: &Loop, to: &Loop, v: [f64; 2], template: &Face) {
        // A strip is one sheet: its two sides would lie in one place.
        for k in 0..if self.strip() { 1 } else { self.sides } {
            let (a, b) = (|k| from.corner(k, v[0]), |k| to.corner(k, v[1]));
            self.polygon([a(k), a(k + 1), b(k + 1), b(k)], template);
        }
    }

    /// Closes an open tube at `ring`, whose points are `edge`; `v` is 0 at
    /// the tube's start and 1 at its end.
    fn end(&mut self, ring: &Ring, circle: &[DVec3], edge: &Loop, v: f64, template: &Face) {
        let start = v == 0.0;
        let Stop { at, radius, .. } = ring.stop;
        let outward = if start {
            -ring.direction
        } else {
            ring.direction
        };
        if !self.round {
            let flat = |k| {
                let (point, _, uv) = edge.corner(k, v);
                (point, outward, uv)
            };
            let mut corners: Vec<Corner> = (0..self.sides).map(flat).collect();
            if start {
                corners.reverse();
            }
            self.polygon(corners, template);
            return;
        }
        let mut domes: Vec<Loop> = Vec::new();
        for step in 1..CAP_RINGS {
            let angle = std::f64::consts::FRAC_PI_2 * f64::from(step) / f64::from(CAP_RINGS);
            let normal = |&side: &DVec3| side * angle.cos() + outward * angle.sin();
            let normals: Vec<DVec3> = circle.iter().map(normal).collect();
            let outer = Loop {
                points: (normals.iter())
                    .map(|&n| self.point(at + n * radius))
                    .collect(),
                normals,
            };
            let inner = domes.last().unwrap_or(edge);
            if start {
                self.band(&outer, inner, [v; 2], template);
            } else {
                self.band(inner, &outer, [v; 2], template);
            }
            domes.push(outer);
        }
        let inner = domes.last().unwrap_or(edge);
        let tip = self.point(at + outward * radius);
        for k in 0..self.sides {
            let (a, b) = (inner.corner(k, v), inner.corner(k + 1, v));
            let tip = (tip, outward, a.2.midpoint(b.2));
            self.polygon(if start { [b, a, tip] } else { [a, b, tip] }, template);
        }
    }

    /// Adds a polygon, unless points that are the same leave nothing of it.
    fn polygon(&mut self, corners: impl IntoIterator<Item = Corner>, template: &Face) {
        let mut corners: Vec<Corner> = corners.into_iter().collect();
        corners.dedup_by_key(|c| c.0);
        if corners.len() > 1 && corners[0].0 == corners[corners.len() - 1].0 {
            corners.pop();
        }
        if corners.len() < 3 {
            return;
        }
        self.normals.push(corners.iter().map(|c| c.1).collect());
        self.mesh.faces.push(Face {
            vertices: corners.iter().map(|c| c.0).collect(),
            uv: Some(corners.iter().map(|c| c.2).collect()),
            material: template.material,
            smooth: false,
            part: template.part,
            material_label: template.material_label,
        });
    }
}
