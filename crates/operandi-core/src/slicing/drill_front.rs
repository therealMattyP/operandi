//! The Axis Drill step's own options (booleans/BOOLEAN-TYPES.md section 4):
//! Axis Auto (BTY-21), Select Sliced Edges (BTY-22) and Front Face Only
//! (BTY-23..27). The Axis Drill command has none of them (BTY-20).
use crate::boolean::Gathered;
use crate::drill::{Cutter, Pieces, area_2d, cross2, inside_2d, newell, sample_point};
use crate::topology::edge_key;
use crate::{Mesh, Result};
use glam::{DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// How far a flat outline's points may be off its plane, as a share of its
/// size.
const FLAT_SHARE: f64 = 1e-6;
/// Slack for heights and areas, as a share of the run's size (squared).
const SLACK: f64 = 1e-7;

/// What the step can ask for on top of the command's options.
#[derive(Clone, Debug, Default)]
pub(crate) struct StepOptions {
    /// Drill along the flat outline's own direction, not along an axis.
    pub(crate) auto: bool,
    /// Cut only the first side that faces the outline.
    pub(crate) front_only: bool,
    /// The edge selection set the new cut edges go into.
    pub(crate) sliced_edges: Option<String>,
}

fn outline_polygons(g: &Gathered) -> impl Iterator<Item = usize> {
    let mesh = &g.combined;
    (g.drivers.iter())
        .flat_map(|d| d.faces.iter().copied())
        .filter(|&f| !mesh.is_polyline(f) && mesh.normal(f) != DVec3::ZERO)
}

/// BTY-21: the direction of the drivers' outline, which must lie in one
/// plane. Anything else has no measured rule.
pub(crate) fn auto_direction(g: &Gathered, what: &str) -> Result<DVec3> {
    let mesh = &g.combined;
    let polygons: Vec<usize> = outline_polygons(g).collect();
    let Some(&first) = polygons.first() else {
        return Err(format!("{what}: the driver has no outline"));
    };
    let points: Vec<DVec3> = (polygons.iter())
        .flat_map(|&f| &mesh.faces[f].vertices)
        .map(|&v| mesh.vertices[v as usize])
        .collect();
    let (lo, hi) = crate::boolean::bbox(&points);
    let normal = mesh.normal(first);
    let slack = FLAT_SHARE * (hi - lo).length();
    if (points.iter()).any(|&p| (p - points[0]).dot(normal).abs() > slack) {
        return Err(format!(
            "{what}: Auto needs one flat outline. Set Axis to X, Y or Z"
        ));
    }
    Ok(normal)
}

/// BTY-22: the edges the drill cut, not those that were there before or that
/// only bridge a hole: they have a piece inside the outline on one side and
/// one outside it on the other, both from the same polygon.
pub(crate) fn sliced_edges(pieces: &Pieces) -> BTreeSet<(u32, u32)> {
    let mut sides: BTreeMap<(usize, (u32, u32)), [bool; 2]> = BTreeMap::new();
    for (face, inside) in &pieces.faces {
        let v = &face.vertices;
        for i in 0..v.len() {
            let edge = edge_key(v[i], v[(i + 1) % v.len()]);
            sides.entry((face.template, edge)).or_default()[usize::from(*inside)] = true;
        }
    }
    (sides.into_iter())
        .filter(|(_, seen)| seen == &[true, true])
        .map(|((_, edge), _)| edge)
        .collect()
}

/// One piece inside the outline, seen along the drill direction.
struct Seen {
    /// The target polygon it is part of.
    source: usize,
    triangles: Vec<[DVec2; 3]>,
    lo: DVec2,
    hi: DVec2,
    /// How far its corners are from the outline: positive in front of it.
    /// `ahead` at the triangles' corners, in their order.
    ahead: Vec<[f64; 3]>,
}

impl Seen {
    fn area(&self) -> f64 {
        self.triangles.iter().map(|t| area_2d(t).abs()).sum()
    }
}

/// How a view along the drill direction sees things.
struct View<'a> {
    g: &'a Gathered,
    /// Away from the outline, towards what it looks at.
    look: DVec3,
    e1: DVec3,
    e2: DVec3,
    size: f64,
}

/// Where a polygon lies, seen from the outline.
enum Place {
    Ahead(Vec<f64>),
    Behind,
    /// The outline runs through it.
    Across,
}

impl View<'_> {
    fn flat(&self, p: DVec3) -> DVec2 {
        DVec2::new(p.dot(self.e1), p.dot(self.e2))
    }

    /// Where the polygon with these corners lies, from the outline polygon
    /// above `sample`.
    fn place(&self, corners: &[DVec3], sample: DVec3) -> Place {
        let mesh = &self.g.combined;
        let slack = SLACK * self.size;
        let at = self.flat(sample);
        let mut place = Place::Behind;
        for f in outline_polygons(self.g) {
            let ring: Vec<DVec3> = (mesh.faces[f].vertices.iter())
                .map(|&v| mesh.vertices[v as usize])
                .collect();
            let shadow: Vec<DVec2> = ring.iter().map(|&p| self.flat(p)).collect();
            let normal = mesh.normal(f);
            let along = normal.dot(self.look);
            if along.abs() <= SLACK || !inside_2d(&shadow, at) {
                continue;
            }
            let ahead: Vec<f64> = (corners.iter())
                .map(|&p| normal.dot(p - ring[0]) / along)
                .collect();
            let nearest = ahead.iter().copied().fold(f64::MAX, f64::min);
            let farthest = ahead.iter().copied().fold(f64::MIN, f64::max);
            // BTY-27: right on the outline counts as in front.
            if nearest >= -slack {
                return Place::Ahead(ahead);
            }
            if farthest > slack {
                place = Place::Across;
            }
        }
        place
    }

    /// The pieces inside the outline that face it and lie in front of it.
    fn facing(&self, pieces: &Pieces) -> Result<Vec<Seen>> {
        let mesh = &self.g.combined;
        let base = mesh.vertices.len();
        let mut out = Vec::new();
        for (face, _) in pieces.faces.iter().filter(|(_, inside)| *inside) {
            let corners: Vec<DVec3> = (face.vertices.iter())
                .map(|&v| v as usize)
                .map(|v| match v < base {
                    true => mesh.vertices[v],
                    false => pieces.new_points[v - base],
                })
                .collect();
            let area = newell(&corners);
            if -area.dot(self.look) <= SLACK * area.length() {
                continue; // BTY-25: it must face the outline.
            }
            let ahead = match self.place(&corners, sample_point(&corners)) {
                Place::Ahead(ahead) => ahead,
                Place::Behind => continue,
                Place::Across => {
                    return Err(
                        "Front Face Only needs the outline clear of the mesh's sides: it runs through one"
                            .into(),
                    );
                }
            };
            let flat: Vec<DVec2> = corners.iter().map(|&p| self.flat(p)).collect();
            let split = match corners.len() {
                3 => vec![[0, 1, 2]],
                n => crate::polygon_triple::triangulate_polygon(&corners, |_, _| false)
                    .unwrap_or_else(|_| (1..n - 1).map(|i| [0, i, i + 1]).collect()),
            };
            out.push(Seen {
                source: face.template,
                lo: flat.iter().fold(DVec2::MAX, |a, &p| a.min(p)),
                hi: flat.iter().fold(DVec2::MIN, |a, &p| a.max(p)),
                triangles: split.iter().map(|t| t.map(|i| flat[i])).collect(),
                ahead: split.iter().map(|t| t.map(|i| ahead[i])).collect(),
            });
        }
        Ok(out)
    }
}

/// The part of `t` inside triangle `clip` (Sutherland-Hodgman).
fn overlap(t: &[DVec2; 3], clip: &[DVec2; 3]) -> Vec<DVec2> {
    let turn = area_2d(clip).signum();
    let mut poly = t.to_vec();
    for k in 0..3 {
        let (a, b) = (clip[k], clip[(k + 1) % 3]);
        let side = |p: DVec2| turn * cross2(b - a, p - a);
        let from = std::mem::take(&mut poly);
        for i in 0..from.len() {
            let (p, q) = (from[i], from[(i + 1) % from.len()]);
            let (sp, sq) = (side(p), side(q));
            if sp >= 0. {
                poly.push(p);
            }
            if (sp > 0. && sq < 0.) || (sp < 0. && sq > 0.) {
                poly.push(p + (q - p) * (sp / (sp - sq)));
            }
        }
    }
    poly
}

/// The value at `p` of what is `at` a triangle's corners.
fn value_at(t: &[DVec2; 3], at: &[f64; 3], p: DVec2) -> f64 {
    let whole = cross2(t[1] - t[0], t[2] - t[0]);
    let b = cross2(p - t[0], t[2] - t[0]) / whole;
    let c = cross2(t[1] - t[0], p - t[0]) / whole;
    at[0] * (1. - b - c) + at[1] * b + at[2] * c
}

/// Which of `a` and `b` covers the other, seen from the outline: how much
/// farther `b` is where they overlap. `None` when they don't.
fn farther(a: &Seen, b: &Seen, slack: f64) -> Option<f64> {
    for (i, t) in a.triangles.iter().enumerate() {
        for (j, u) in b.triangles.iter().enumerate() {
            let common = overlap(t, u);
            if common.len() < 3 || area_2d(&common).abs() <= slack {
                continue;
            }
            let middle = common.iter().copied().sum::<DVec2>() / common.len() as f64;
            return Some(value_at(u, &b.ahead[j], middle) - value_at(t, &a.ahead[i], middle));
        }
    }
    None
}

/// Which of `seen` another one covers, at least in part.
fn covered(seen: &[Seen], slack: f64) -> Vec<bool> {
    let mut covered = vec![false; seen.len()];
    // Sweep along the first direction, so a fine mesh's many pieces don't
    // all meet each other.
    let mut order: Vec<usize> = (0..seen.len()).collect();
    order.sort_by(|&a, &b| seen[a].lo.x.total_cmp(&seen[b].lo.x));
    for (at, &i) in order.iter().enumerate() {
        for &j in &order[at + 1..] {
            let (a, b) = (&seen[i], &seen[j]);
            if b.lo.x >= a.hi.x {
                break;
            }
            if b.lo.y >= a.hi.y || a.lo.y >= b.hi.y {
                continue;
            }
            if let Some(farther) = farther(a, b, slack) {
                covered[if farther > 0. { j } else { i }] = true;
            }
        }
    }
    covered
}

/// BTY-23..25: the target polygons Front Face Only cuts. `pieces` is the
/// whole cut, through everything; `along` the drill direction, which looks
/// towards minus. With `either` side (BTY-24, Auto) it looks to where the
/// target is.
pub(crate) fn front_sides(
    g: &Gathered,
    pieces: &Pieces,
    along: DVec3,
    either: bool,
    cutter: &Cutter,
    size: f64,
) -> Result<HashSet<usize>> {
    let along = along.normalize();
    let e1 = along.any_orthonormal_vector();
    let view = |look: DVec3| View {
        g,
        look,
        e1,
        e2: along.cross(e1),
        size,
    };
    let down = view(-along);
    let mut seen = down.facing(pieces)?;
    if either {
        let up = view(along).facing(pieces)?;
        if !seen.is_empty() && !up.is_empty() {
            return Err(
                "Front Face Only found sides facing the outline before and behind it. Set Axis to X, Y or Z"
                    .into(),
            );
        }
        seen.extend(up);
    }
    let slack = SLACK * size * size;
    let covered = covered(&seen, slack);
    if covered.contains(&true) {
        // Something nearer hides these. That is measured only when it hides
        // everything behind it.
        let nearest: f64 = (seen.iter().zip(&covered))
            .filter(|(_, covered)| !**covered)
            .map(|(s, _)| s.area())
            .sum();
        let sources = |hidden: bool| -> HashSet<usize> {
            (seen.iter().zip(&covered))
                .filter(|(_, covered)| **covered == hidden)
                .map(|(s, _)| s.source)
                .collect()
        };
        let whole = (nearest - cutter.shadow_area(size)).abs() <= FLAT_SHARE * nearest;
        if !whole || !sources(true).is_disjoint(&sources(false)) {
            return Err(
                "Front Face Only can't tell the front side here: something covers only part of the outline"
                    .into(),
            );
        }
        return Ok(sources(false));
    }
    Ok(seen.into_iter().map(|s| s.source).collect())
}

/// Puts `edges` into `mesh`'s edge selection set `name`.
pub(crate) fn keep_edges(mesh: &mut Mesh, name: &str, edges: BTreeSet<(u32, u32)>) {
    let sets = &mut mesh.attributes.edge_sets;
    sets.entry(name.to_owned()).or_default().extend(edges);
}
