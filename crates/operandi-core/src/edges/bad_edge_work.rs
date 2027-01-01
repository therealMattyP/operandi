//! Edge Bevel, Edge Extrude and Vertex Bevel right at a bad edge (GitHub
//! #3109; BED-50..55, BED-61, BED-72). The tools themselves only know
//! ordinary points, whose polygons form one fan. So the mesh is made
//! ordinary round the picked points first, the tool runs, and what was
//! changed is put back:
//!
//! * A polygon facing the other way is turned over and turned back
//!   afterwards (BED-72, our own rule: the new polygons face the way most
//!   polygons round the point do).
//! * Where three polygons share an edge, the third one is taken off the
//!   picked point and joined on again afterwards, its corner moved along its
//!   own other edge (BED-50).
//!
//! The third polygon has to stand free: with others beside it on every side
//! it isn't measured, and beside an open edge it isn't built: both are refused
//! (docs/questions/tools-near-bad-edges.md).
//! Which two of the three get the strip follows BED-53; when that is the
//! third one, the tool's strip moves over to it.
use crate::edge_commands::OutFace;
use crate::geometry::bad_edges::{self, FACING_OPPOSITE_WAYS};
use crate::geometry::mesh_carry::{NO_NEW_POINTS, rebuilt_blending};
use crate::polygons::flip::turn_over;
use crate::topology::edge_key;
use crate::{EdgeBevelResult, Mesh, Result};
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};

type Edge = (u32, u32);
/// The source corners (polygon, corner) a new one lies between, with shares.
type Blend = Vec<((usize, usize), f64)>;

/// How far off an edge a point on it may lie, as a share of its distance
/// from the edge's start.
const OFF_EDGE: f64 = 1e-4;
/// The least share of an edge a new point lies from either end. The editor
/// tries each tool with a size of 0.000001 before it starts.
const CLEAR_OF_ENDS: f64 = 1e-12;
/// Normals adding up to less than this point nowhere.
const NO_DIRECTION: f64 = 1e-6;

/// A third polygon at one picked point.
struct Third {
    /// The picked point and its position.
    point: u32,
    at: DVec3,
    face: usize,
    /// The polygon on the bad edge that runs along it the other way, and the
    /// one that runs the same way.
    against: usize,
    along: usize,
    /// The third polygon's corner on its own other edge, in its new ring.
    moved: usize,
    /// Its corner on the bad edge there, when that edge isn't picked.
    on_bad_edge: Option<usize>,
    /// The bad edge is picked.
    edge_picked: bool,
    /// Picked edges that end here.
    picked: usize,
    /// BED-53: the strip belongs to this polygon and `against`; `along` is
    /// the one left out. The tool puts it on `along`, so it moves over.
    takes_strip: bool,
}

/// A mesh made ready for one of the tools.
pub(crate) struct BadEdgeWork<'a> {
    /// What the tool runs on.
    pub(crate) mesh: Mesh,
    source: &'a Mesh,
    picked: &'a BTreeSet<Edge>,
    turned: BTreeSet<usize>,
    thirds: Vec<Third>,
    what: &'a str,
}

/// The result with the third polygons joined on again.
struct Joined {
    mesh: Mesh,
    /// Each point's number in the tool's result, by its number here.
    survivors: Vec<usize>,
    /// The third polygons' moved corners, numbered as in the tool's result.
    moved: Vec<u32>,
    /// The strips' edges that moved over to a third polygon.
    rerouted: BTreeMap<Edge, Edge>,
}

impl Joined {
    /// A point of the tool's result, as it is numbered here.
    fn now(&self, v: u32) -> Option<u32> {
        let i = self.survivors.binary_search(&(v as usize)).ok()?;
        Some(i as u32)
    }

    fn edges(&self, edges: &[Edge]) -> Vec<Edge> {
        edges
            .iter()
            .filter_map(|&(a, b)| Some(edge_key(self.now(a)?, self.now(b)?)))
            .collect()
    }
}

/// The points before and after corner `c`.
fn neighbours(ring: &[u32], c: usize) -> [u32; 2] {
    let n = ring.len();
    [ring[(c + n - 1) % n], ring[(c + 1) % n]]
}

/// The one corner of `ring` at point `v`.
fn corner_at(ring: &[u32], v: u32) -> Option<usize> {
    let mut at = (0..ring.len()).filter(|&c| ring[c] == v);
    at.next().filter(|_| at.next().is_none())
}

impl<'a> BadEdgeWork<'a> {
    /// The mesh to run `what` on at the `points` it changes, with `picked`
    /// the edges it works on (none for a point tool) and `inset` how far its
    /// new points lie from a point. `None` when no bad edge ends at them.
    pub(crate) fn start(
        source: &'a Mesh,
        points: &BTreeSet<u32>,
        picked: &'a BTreeSet<Edge>,
        inset: &dyn Fn(u32) -> f64,
        what: &'a str,
    ) -> Result<Option<Self>> {
        let bad = bad_edges::at_points(source, points);
        if bad.is_empty() {
            return Ok(None);
        }
        let facing = || format!("{what}: {FACING_OPPOSITE_WAYS}");
        // BED-71: a picked edge between polygons facing opposite ways.
        if bad
            .iter()
            .any(|(e, uses)| uses.len() == 2 && picked.contains(e))
        {
            return Err(facing());
        }
        let mut work = Self {
            mesh: source.clone(),
            source,
            picked,
            turned: BTreeSet::new(),
            thirds: Vec::new(),
            what,
        };
        let shared = bad.values().filter(|uses| uses.len() > 2).count();
        if shared == 0 {
            work.turned = turned_polygons(source, points).ok_or_else(facing)?;
            for &f in &work.turned {
                turn_over(&mut work.mesh, f);
            }
            work.mesh.attributes.extrude_edge_uses = (*work.mesh.exceptional_edge_uses()).clone();
        } else if shared == bad.len() {
            work.take_off_thirds(points, &bad, inset)?;
        } else {
            return Err(work.not_measured());
        }
        Ok(Some(work))
    }

    fn not_measured(&self) -> String {
        format!(
            "{} can't work at this edge that three or more polygons share yet; nothing changed",
            self.what
        )
    }

    /// Refuse settings that aren't measured beside a third polygon.
    pub(crate) fn refuse_beside_a_third_polygon(&self) -> Result<()> {
        if self.thirds.is_empty() {
            return Ok(());
        }
        Err(format!(
            "{} only works with one flat segment and its other options at their starting values where three polygons share an edge; nothing changed",
            self.what
        ))
    }

    /// Falloff weights for the points of [`Self::mesh`].
    pub(crate) fn weights(&self, weights: Option<&[f64]>) -> Option<Vec<f64>> {
        weights.map(|w| {
            let mut w = w.to_vec();
            w.resize(self.mesh.vertices.len(), 1.);
            w
        })
    }

    /// Find the third polygon at every point a shared edge ends at and give
    /// it corners of its own there.
    fn take_off_thirds(
        &mut self,
        points: &BTreeSet<u32>,
        bad: &BTreeMap<Edge, &[[u32; 3]]>,
        inset: &dyn Fn(u32) -> f64,
    ) -> Result<()> {
        let mut at_point: BTreeMap<u32, Edge> = BTreeMap::new();
        for &(a, b) in bad.keys() {
            for v in [a, b].into_iter().filter(|v| points.contains(v)) {
                if at_point.insert(v, (a, b)).is_some() {
                    return Err(self.not_measured());
                }
            }
        }
        let mut vertices = self.source.vertices.clone();
        let mut faces: BTreeMap<usize, OutFace> = BTreeMap::new();
        for (v, edge) in at_point {
            let third = self
                .third_at(points, v, edge, bad[&edge])
                .ok_or_else(|| self.not_measured())?;
            let ring = &self.source.faces[third.face].vertices;
            let face = faces
                .entry(third.face)
                .or_insert_with(|| OutFace::copy(self.source, third.face, ring.clone()));
            face.blends.resize(face.vertices.len(), None);
            self.thirds.push(split_corner(
                self.source,
                third,
                inset(v),
                &mut vertices,
                face,
            )?);
        }
        // Rings grew one point at a time: read the final corners.
        for third in &mut self.thirds {
            let find = |id: usize| {
                faces[&third.face]
                    .vertices
                    .iter()
                    .position(|&x| x as usize == id)
            };
            third.moved = find(third.moved).ok_or("Lost a third polygon's corner")?;
            third.on_bad_edge = third.on_bad_edge.and_then(find);
        }
        let all = (0..self.source.faces.len())
            .map(|f| {
                faces.remove(&f).unwrap_or_else(|| {
                    OutFace::copy(self.source, f, self.source.faces[f].vertices.clone())
                })
            })
            .collect();
        self.mesh = rebuilt_blending(self.source, vertices, all, NO_NEW_POINTS, self.what)?;
        self.mesh.attributes.extrude_edge_uses = (*self.mesh.exceptional_edge_uses()).clone();
        Ok(())
    }

    /// The third polygon on `edge` at its end `v`: one that no other polygon
    /// is beside. `None` where that isn't measured.
    fn third_at(
        &self,
        points: &BTreeSet<u32>,
        v: u32,
        edge: Edge,
        uses: &[[u32; 3]],
    ) -> Option<Third> {
        if uses.len() != 3 {
            return None;
        }
        // BED-53: the strip joins the first polygon in the list that runs one
        // way along the edge with the first that runs the other way.
        let other_way = (1..uses.len()).find(|&i| uses[i][1..] != uses[0][1..])?;
        let left_out = 3 - other_way;
        let edge_picked = self.picked.contains(&edge);
        let picked = self.picked.iter().filter(|e| e.0 == v || e.1 == v).count();
        if picked > 2 || (picked == 2 && !edge_picked) {
            return None;
        }
        // The new points are the same whichever of the three stands free.
        std::iter::once(left_out)
            .chain(0..uses.len())
            .find_map(|i| {
                let mut rest = (0..uses.len()).filter(|&j| j != i).map(|j| uses[j]);
                let (one, two) = (rest.next()?, rest.next()?);
                let same_way = |u: [u32; 3]| u[1..] == uses[i][1..];
                let (against, along) = match (same_way(one), same_way(two)) {
                    (false, true) => (one, two),
                    (true, false) => (two, one),
                    _ => return None,
                };
                let face = uses[i][0] as usize;
                let up = self.free_edge(face, v, edge)?;
                // An open edge there would need a cap across it, which isn't built.
                if self.open_without(face, v) {
                    return None;
                }
                (!points.contains(&up)).then(|| Third {
                    point: v,
                    at: self.source.vertices[v as usize],
                    face,
                    against: against[0] as usize,
                    along: along[0] as usize,
                    moved: up as usize,
                    on_bad_edge: (!edge_picked).then_some((edge.0 + edge.1 - v) as usize),
                    edge_picked,
                    picked,
                    takes_strip: edge_picked && i != left_out,
                })
            })
    }

    /// Whether the mesh has an open edge at `v` once polygon `face` is taken
    /// off. The three polygons on their own don't count: they are measured.
    fn open_without(&self, face: usize, v: u32) -> bool {
        let point_faces = self.source.point_faces();
        let around = point_faces.of(v);
        if around.len() == 3 {
            return false;
        }
        let mut uses: BTreeMap<u32, usize> = BTreeMap::new();
        for &f in around.iter().filter(|&&f| f as usize != face) {
            let ring = &self.source.faces[f as usize].vertices;
            for c in (0..ring.len()).filter(|&c| ring[c] == v) {
                for w in neighbours(ring, c) {
                    *uses.entry(w).or_default() += 1;
                }
            }
        }
        uses.values().any(|&n| n == 1)
    }

    /// The far end of polygon `face`'s other edge at `v` than `edge`, when no
    /// other polygon uses it.
    fn free_edge(&self, face: usize, v: u32, edge: Edge) -> Option<u32> {
        let rings = &self.source.faces;
        let ring = &rings[face].vertices;
        let up = neighbours(ring, corner_at(ring, v)?)
            .into_iter()
            .find(|&w| edge_key(v, w) != edge)?;
        let point_faces = self.source.point_faces();
        let shared = point_faces.of(v).iter().any(|&f| {
            f as usize != face && {
                let ring = &rings[f as usize].vertices;
                (0..ring.len()).any(|c| ring[c] == v && neighbours(ring, c).contains(&up))
            }
        });
        (!shared).then_some(up)
    }

    /// Where the tool cut polygon `f` at the picked point: its corner on the
    /// edge to its next point, or to its previous one when the next edge is
    /// picked.
    fn cut_corner(&self, out: &Mesh, f: usize, third: &Third) -> Result<usize> {
        let v = third.point;
        let ring = &self.source.faces[f].vertices;
        let [previous, next] =
            neighbours(ring, corner_at(ring, v).ok_or_else(|| self.not_measured())?);
        let toward = [next, previous]
            .into_iter()
            .find(|&w| !self.picked.contains(&edge_key(v, w)))
            .ok_or_else(|| self.not_measured())?;
        self.corner_on_edge(out, f, third.at, self.source.vertices[toward as usize])
    }

    /// The corner of polygon `f` that lies on the edge from `from` to `to`,
    /// the nearest to `from`.
    fn corner_on_edge(&self, out: &Mesh, f: usize, from: DVec3, to: DVec3) -> Result<usize> {
        let edge = to - from;
        let length = edge.length();
        let along = |c: usize| {
            let d = out.vertices[out.faces[f].vertices[c] as usize] - from;
            let t = d.dot(edge) / (length * length);
            let on = (d - edge * t).length() <= OFF_EDGE * t * length;
            (on && t > CLEAR_OF_ENDS && t < 1. - CLEAR_OF_ENDS).then_some((t, c))
        };
        (0..out.faces[f].vertices.len())
            .filter_map(along)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, c)| c)
            .ok_or_else(|| self.not_measured())
    }

    /// Vertex Bevel's result and the points it selects.
    pub(crate) fn finish_vertex_bevel(self, out: Mesh, made: Vec<u32>) -> Result<(Mesh, Vec<u32>)> {
        if self.thirds.is_empty() {
            return Ok((self.turn_back(out)?, made));
        }
        let first_piece = self.source.faces.len();
        let joined = self.join_thirds(out, |_, _, faces| {
            // BED-55: one cap through all the new points.
            Ok(Fill::Cap(first_piece..faces))
        })?;
        let mut selected: Vec<u32> = made.iter().filter_map(|&v| joined.now(v)).collect();
        selected.extend(joined.moved.iter().filter_map(|&v| joined.now(v)));
        Ok((joined.mesh, selected))
    }

    /// Edge Bevel's result.
    pub(crate) fn finish_edge_bevel(self, result: EdgeBevelResult) -> Result<EdgeBevelResult> {
        let EdgeBevelResult {
            mesh,
            strip_edges,
            selected_after,
        } = result;
        if self.thirds.is_empty() {
            return Ok(EdgeBevelResult {
                mesh: self.turn_back(mesh)?,
                strip_edges,
                selected_after,
            });
        }
        // One strip for each picked edge comes first, then the end pieces.
        let first_piece = self.source.faces.len() + self.picked.len();
        let joined = self.join_thirds(mesh, |third, _, faces| {
            // Where only the three polygons meet there is no end piece yet.
            let alone = self.source.point_faces().of(third.point).len() == 3;
            Ok(match third.picked {
                1 if !alone => Fill::Cap(first_piece..faces),
                _ => Fill::Triangle(None),
            })
        })?;
        let strips_now: Vec<Edge> = (strip_edges.iter())
            .map(|e| *joined.rerouted.get(e).unwrap_or(e))
            .collect();
        // EBC-B3-03: every edge between two new points is selected.
        let mut selected: BTreeSet<Edge> = joined.edges(&selected_after).into_iter().collect();
        let moved: BTreeSet<u32> = joined.moved.iter().filter_map(|&v| joined.now(v)).collect();
        let new: BTreeSet<u32> = (selected.iter().flat_map(|&(a, b)| [a, b]))
            .chain(moved.iter().copied())
            .collect();
        for face in &joined.mesh.faces {
            for (c, &a) in face.vertices.iter().enumerate() {
                let [_, b] = neighbours(&face.vertices, c);
                let at_moved = moved.contains(&a) || moved.contains(&b);
                if at_moved && new.contains(&a) && new.contains(&b) {
                    selected.insert(edge_key(a, b));
                }
            }
        }
        Ok(EdgeBevelResult {
            strip_edges: joined.edges(&strips_now),
            selected_after: selected.into_iter().collect(),
            mesh: joined.mesh,
        })
    }

    /// Edge Extrude's result, with `raised` each picked edge's raised edge
    /// and `extrude` how far a point is raised.
    pub(crate) fn finish_edge_extrude(
        self,
        mut out: Mesh,
        raised: Vec<Edge>,
        extrude: &dyn Fn(u32) -> f64,
    ) -> Result<(Mesh, Vec<Edge>)> {
        if self.thirds.is_empty() {
            return Ok((self.turn_back(out)?, raised));
        }
        let mut tops = BTreeMap::new();
        for third in &self.thirds {
            let v = third.point;
            let with_third = self.raised_to(third, true, extrude(v))?;
            let without = self.raised_to(third, false, extrude(v))?;
            let top = (self.picked.iter().zip(&raised))
                .filter(|(e, _)| e.0 == v || e.1 == v)
                .flat_map(|(_, &(a, b))| [a, b])
                .min_by(|&a, &b| {
                    let off = |x: u32| out.vertices[x as usize].distance(without);
                    off(a).total_cmp(&off(b))
                })
                .ok_or_else(|| self.not_measured())?;
            tops.insert(v, (top, with_third));
        }
        for &(top, at) in tops.values() {
            out.vertices[top as usize] = at;
        }
        let joined = self.join_thirds(out, |third, _, _| {
            Ok(if third.edge_picked {
                Fill::Nothing
            } else {
                Fill::Triangle(Some(tops[&third.point].0))
            })
        })?;
        let raised = joined.edges(&raised);
        Ok((joined.mesh, raised))
    }

    /// Where Edge Extrude raises the picked point: along the mean of the
    /// normals of all polygons on the picked edges there (BED-52).
    fn raised_to(&self, third: &Third, with_third: bool, extrude: f64) -> Result<DVec3> {
        let v = third.point;
        let point_faces = self.source.point_faces();
        let mut around = point_faces.of(v).to_vec();
        around.dedup();
        let on_picked = |&f: &u32| {
            let ring = &self.source.faces[f as usize].vertices;
            corner_at(ring, v).is_some_and(|c| {
                let sides = neighbours(ring, c).map(|w| edge_key(v, w));
                sides.iter().any(|e| self.picked.contains(e))
            })
        };
        let normal: DVec3 = around
            .iter()
            .filter(|&&f| with_third || f as usize != third.face)
            .filter(|f| on_picked(f))
            .map(|&f| self.source.normal(f as usize))
            .sum();
        if normal.length() <= NO_DIRECTION && extrude != 0. {
            return Err("Edge Extrude needs neighbours that do not fold back on each other".into());
        }
        Ok(third.at + normal.normalize_or_zero() * extrude)
    }

    /// Turn the turned polygons back.
    fn turn_back(&self, mut out: Mesh) -> Result<Mesh> {
        for &f in &self.turned {
            // The tools keep each polygon in its place in the list; a point
            // the tool doesn't touch shows that this one still is.
            let ring = &self.mesh.faces[f].vertices;
            let kept = |&v: &u32| {
                let at = self.mesh.vertices[v as usize];
                let now = out.faces.get(f).map(|x| &x.vertices[..]).unwrap_or(&[]);
                now.iter().any(|&w| out.vertices[w as usize] == at)
            };
            if !ring.iter().any(kept) && out.faces.len() < self.mesh.faces.len() {
                return Err(format!("{}: {FACING_OPPOSITE_WAYS}", self.what));
            }
            turn_over(&mut out, f);
        }
        out.attributes.extrude_edge_uses = (*out.exceptional_edge_uses()).clone();
        out.validate()?;
        Ok(out)
    }

    /// Join the third polygons on again. `fill` says what goes between a
    /// third polygon's moved corner and the tool's new polygons, given the
    /// result and how many polygons it has.
    fn join_thirds(
        &self,
        out: Mesh,
        fill: impl Fn(&Third, &Mesh, usize) -> Result<Fill>,
    ) -> Result<Joined> {
        let count = out.faces.len();
        let mut faces: Vec<OutFace> = (0..count)
            .map(|f| OutFace::copy(&out, f, out.faces[f].vertices.clone()))
            .collect();
        let (mut moved, mut spare) = (Vec::new(), BTreeSet::new());
        for third in &self.thirds {
            let own = &out.faces[third.face].vertices;
            if own.len() != self.mesh.faces[third.face].vertices.len() {
                return Err(self.not_measured());
            }
            let corner = own[third.moved];
            moved.push(corner);
            let mut on_bad_edge = None;
            if let Some(c) = third.on_bad_edge {
                let foot = self.foot(third)?;
                let cut = self.corner_on_edge(&out, third.against, third.at, foot)?;
                let cut = out.faces[third.against].vertices[cut];
                spare.insert(own[c]);
                faces[third.face].vertices[c] = cut;
                on_bad_edge = Some(cut);
            }
            let donor = (third.face, third.moved);
            let cut = |f: usize| -> Result<(u32, (usize, usize))> {
                let c = self.cut_corner(&out, f, third)?;
                Ok((out.faces[f].vertices[c], (f, c)))
            };
            let (before, before_donor) = cut(third.against)?;
            match fill(third, &out, count)? {
                Fill::Nothing => {}
                Fill::Cap(pieces) => {
                    let mut pieces = pieces.filter(|&f| out.faces[f].vertices.contains(&before));
                    let piece = pieces.next().ok_or_else(|| self.not_measured())?;
                    let face = &mut faces[piece];
                    let mut c =
                        corner_at(&face.vertices, before).ok_or_else(|| self.not_measured())?;
                    // BED-57, our own rule: the end piece keeps the edge it
                    // shares with the strip, on whichever side that is now.
                    let [previous, _] = neighbours(&face.vertices, c);
                    let strips = &out.faces[self.source.faces.len()..piece];
                    let strip_end = strips
                        .iter()
                        .any(|f| f.vertices.contains(&previous) && f.vertices.contains(&before));
                    c += usize::from(strip_end != third.takes_strip);
                    face.vertices.insert(c, corner);
                    face.donors.insert(c, Some(donor));
                }
                Fill::Triangle(top) => {
                    let (points, donors) = match (top, on_bad_edge) {
                        (Some(top), Some(cut)) => {
                            let near = (self.source.faces.len()..count)
                                .find_map(|f| {
                                    let ring = &out.faces[f].vertices;
                                    ring.contains(&cut).then_some(())?;
                                    Some((f, corner_at(ring, top)?))
                                })
                                .ok_or_else(|| self.not_measured())?;
                            (vec![corner, cut, top], vec![donor, before_donor, near])
                        }
                        (None, _) => {
                            let (after, after_donor) = cut(third.along)?;
                            // It runs along the strip's end the other way.
                            let strip_runs = out.faces[self.source.faces.len()..].iter().any(|f| {
                                corner_at(&f.vertices, before)
                                    .is_some_and(|c| neighbours(&f.vertices, c)[1] == after)
                            });
                            if third.picked == 1 && strip_runs != third.takes_strip {
                                (
                                    vec![corner, after, before],
                                    vec![donor, after_donor, before_donor],
                                )
                            } else {
                                (
                                    vec![corner, before, after],
                                    vec![donor, before_donor, after_donor],
                                )
                            }
                        }
                        _ => return Err(self.not_measured()),
                    };
                    let template = (self.source.faces.len()..count)
                        .find(|&f| out.faces[f].vertices.contains(&points[1]))
                        .unwrap_or(third.against);
                    faces.push(OutFace {
                        template,
                        vertices: points,
                        donors: donors.into_iter().map(Some).collect(),
                        blends: Vec::new(),
                    });
                }
            }
        }
        let rerouted = self.move_strips_over(&out, &moved, &mut faces)?;
        let mut mesh =
            rebuilt_blending(&out, out.vertices.clone(), faces, NO_NEW_POINTS, self.what)?;
        mesh.attributes.extrude_edge_uses = (*mesh.exceptional_edge_uses()).clone();
        let cleaned = crate::mesh_cleanup::remove_unreferenced(&mesh, Some(&spare))?;
        Ok(Joined {
            mesh: cleaned.mesh,
            survivors: cleaned.survivors,
            moved,
            rerouted,
        })
    }

    /// Move each strip that belongs to a third polygon over to it, given the
    /// third polygons' `moved` corners. Returns the edges that took another
    /// one's place, as (old, new).
    fn move_strips_over(
        &self,
        out: &Mesh,
        moved: &[u32],
        faces: &mut [OutFace],
    ) -> Result<BTreeMap<Edge, Edge>> {
        let first_new = self.source.faces.len();
        let mut touched = BTreeSet::new();
        for (third, &corner) in self.thirds.iter().zip(moved) {
            if !third.takes_strip {
                continue;
            }
            // The strip lies on the side of `along` that was the bad edge.
            let c = self.cut_corner(out, third.along, third)?;
            let ring = &out.faces[third.along].vertices;
            let source_ring = &self.source.faces[third.along].vertices;
            let at = corner_at(source_ring, third.point).ok_or_else(|| self.not_measured())?;
            let [previous, next] = neighbours(source_ring, at);
            let other_end = |w: u32| self.source.faces[third.face].vertices.contains(&w);
            let side = match (other_end(previous), other_end(next)) {
                (true, false) => neighbours(ring, c)[0],
                (false, true) => neighbours(ring, c)[1],
                _ => return Err(self.not_measured()),
            };
            let (strip, at) = (first_new..out.faces.len())
                .find_map(|f| {
                    let ring = &out.faces[f].vertices;
                    let at = corner_at(ring, out.faces[third.along].vertices[c])?;
                    neighbours(ring, at).contains(&side).then_some((f, at))
                })
                .ok_or_else(|| self.not_measured())?;
            faces[strip].vertices[at] = corner;
            faces[strip].donors[at] = Some((third.face, third.moved));
            touched.insert(strip);
        }
        let edges = |ring: &[u32]| -> Vec<Edge> {
            let next = |c: usize| neighbours(ring, c)[1];
            (0..ring.len())
                .map(|c| edge_key(ring[c], next(c)))
                .collect()
        };
        Ok(touched
            .into_iter()
            .flat_map(|f| {
                let old = edges(&out.faces[f].vertices);
                old.into_iter().zip(edges(&faces[f].vertices))
            })
            .collect())
    }

    /// Where the bad edge's other end was.
    fn foot(&self, third: &Third) -> Result<DVec3> {
        let ring = &self.source.faces[third.face].vertices;
        let other = &self.source.faces[third.against].vertices;
        let at = corner_at(ring, third.point).ok_or_else(|| self.not_measured())?;
        neighbours(ring, at)
            .into_iter()
            .find(|w| {
                corner_at(other, third.point).is_some_and(|c| neighbours(other, c).contains(w))
            })
            .map(|w| self.source.vertices[w as usize])
            .ok_or_else(|| self.not_measured())
    }
}

/// What joins a third polygon's moved corner to the tool's new polygons.
enum Fill {
    Nothing,
    /// The end piece among these polygons takes it as one more corner.
    Cap(std::ops::Range<usize>),
    /// A triangle: to Edge Extrude's raised point, or between the two strips
    /// that meet at the point (Edge Bevel).
    Triangle(Option<u32>),
}

/// Replace the third polygon's corner at the picked point by one `inset`
/// along each of its edges there that isn't picked. The returned corners are
/// the new points' numbers.
fn split_corner(
    source: &Mesh,
    mut third: Third,
    inset: f64,
    vertices: &mut Vec<DVec3>,
    face: &mut OutFace,
) -> Result<Third> {
    let ring = &source.faces[third.face].vertices;
    let corner = |v: u32| corner_at(ring, v).ok_or("Lost a third polygon's corner");
    let here = corner(third.point)?;
    let mut add = |toward: usize| -> Result<(u32, Blend)> {
        let edge = source.vertices[toward] - third.at;
        let t = inset / edge.length();
        if !(t > CLEAR_OF_ENDS && t < 1. - CLEAR_OF_ENDS) {
            return Err("The Inset has to stay within the edges where three polygons share one; nothing changed".into());
        }
        let id = u32::try_from(vertices.len()).map_err(|_| "Mesh point budget exceeded")?;
        vertices.push(third.at + edge * t);
        let there = corner(toward as u32)?;
        Ok((
            id,
            vec![((third.face, here), 1. - t), ((third.face, there), t)],
        ))
    };
    let up = third.moved as u32;
    let moved = add(third.moved)?;
    let on_bad_edge = third.on_bad_edge.map(&mut add).transpose()?;
    third.moved = moved.0 as usize;
    third.on_bad_edge = on_bad_edge.as_ref().map(|x| x.0 as usize);
    // Its own other edge comes first when the ring arrives along it.
    let mut corners: Vec<_> = std::iter::once(moved).chain(on_bad_edge).collect();
    if neighbours(ring, here)[0] != up {
        corners.reverse();
    }
    let c = corner_at(&face.vertices, third.point).ok_or("Lost a third polygon's corner")?;
    face.vertices.splice(c..=c, corners.iter().map(|x| x.0));
    face.donors.splice(c..=c, corners.iter().map(|_| None));
    face.blends
        .splice(c..=c, corners.into_iter().map(|x| Some(x.1)));
    Ok(third)
}

/// The polygons to turn over so that all polygons round each of `points`
/// face the way most of them do; `None` on a tie or when that can't be done.
fn turned_polygons(mesh: &Mesh, points: &BTreeSet<u32>) -> Option<BTreeSet<usize>> {
    let point_faces = mesh.point_faces();
    let (mut turned, mut kept) = (BTreeSet::new(), BTreeSet::new());
    for &v in points {
        let mut around: Vec<usize> = (point_faces.of(v).iter())
            .map(|&f| f as usize)
            .filter(|&f| !mesh.is_polyline(f))
            .collect();
        around.dedup();
        // The two polygons on each edge at the point, and whether they run
        // along it the same way.
        let mut on_edge: BTreeMap<u32, Vec<(usize, bool)>> = BTreeMap::new();
        for &f in &around {
            let ring = &mesh.faces[f].vertices;
            let [before, after] = neighbours(ring, corner_at(ring, v)?);
            on_edge.entry(before).or_default().push((f, false));
            on_edge.entry(after).or_default().push((f, true));
        }
        let mut side: BTreeMap<usize, bool> = BTreeMap::new();
        for &start in &around {
            if side.contains_key(&start) {
                continue;
            }
            side.insert(start, true);
            let mut fan = vec![start];
            let mut next = 0;
            while let Some(&f) = fan.get(next) {
                next += 1;
                for pair in on_edge.values().filter(|p| p.iter().any(|x| x.0 == f)) {
                    let [a, b] = pair[..] else { continue };
                    let other = if a.0 == f { b.0 } else { a.0 };
                    let facing = side[&f] == (a.1 != b.1);
                    match side.insert(other, facing) {
                        None => fan.push(other),
                        Some(before) if before != facing => return None,
                        Some(_) => {}
                    }
                }
            }
            let (front, back): (Vec<usize>, Vec<usize>) = fan.into_iter().partition(|f| side[f]);
            let (most, least) = match front.len().cmp(&back.len()) {
                std::cmp::Ordering::Greater => (front, back),
                std::cmp::Ordering::Less => (back, front),
                std::cmp::Ordering::Equal => return None,
            };
            kept.extend(most);
            turned.extend(least);
        }
    }
    turned.is_disjoint(&kept).then_some(turned)
}
