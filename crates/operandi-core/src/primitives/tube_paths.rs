//! The Tube's paths: several tubes drawn with one set of settings (#3122),
//! the path points the view edits, straight pipes with mitred corners, and
//! the paths taken from the selected edges. Our own design, not a measured
//! one; `shapes.rs` builds the geometry.
use crate::tube_profile::TubeRing;
use crate::{Editor, Mesh, Mode, Result, TubeParameters};
use glam::{DMat4, DVec3};
use std::collections::BTreeSet;

/// One more tube beside the first, with the same settings.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct TubePath {
    pub points: Vec<DVec3>,
    pub closed: bool,
}

/// Points nearer than this are one place: the smallest span
/// `TubeParameters::validate` takes.
pub(crate) const SAME_PLACE: f64 = 1e-12;

/// The path points, numbered through all the tubes: the first tube's, then
/// each of `more`'s.
/// The settings Tube Along Edges takes over. They belong to those edges, so
/// the next tube drawn by hand has its own back.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DrawnTube {
    pub segments: u32,
    pub caps: bool,
    pub closed: bool,
    pub straight: bool,
}

impl TubeParameters {
    /// Ready for the next tube: no points, the settings kept.
    pub(crate) fn start_next(&mut self) {
        self.points.clear();
        self.more.clear();
        if let Some(drawn) = self.before_edges.take() {
            self.segments = drawn.segments;
            self.caps = drawn.caps;
            self.closed = drawn.closed;
            self.straight = drawn.straight;
        }
    }
    pub fn paths(&self) -> impl Iterator<Item = (&[DVec3], bool)> {
        std::iter::once((self.points.as_slice(), self.closed))
            .chain(self.more.iter().map(|p| (p.points.as_slice(), p.closed)))
    }
    pub fn all_points(&self) -> impl Iterator<Item = DVec3> {
        self.paths().flat_map(|(points, _)| points.iter().copied())
    }
    pub fn point_count(&self) -> usize {
        self.paths().map(|(points, _)| points.len()).sum()
    }
    /// Every tube is a loop, so none has ends.
    pub fn all_closed(&self) -> bool {
        self.paths().all(|(_, closed)| closed)
    }
    /// The tube holding point `index`, and the point's place in it. An
    /// index past the end gives the last tube's end.
    fn place(&self, index: usize) -> (usize, usize) {
        let mut left = index;
        let mut last = (0, 0);
        for (tube, (points, _)) in self.paths().enumerate() {
            if left < points.len() {
                return (tube, left);
            }
            left -= points.len();
            last = (tube, points.len());
        }
        last
    }
    fn points_of(&mut self, tube: usize) -> &mut Vec<DVec3> {
        match tube {
            0 => &mut self.points,
            n => &mut self.more[n - 1].points,
        }
    }
    pub fn point_mut(&mut self, index: usize) -> Option<&mut DVec3> {
        let (tube, at) = self.place(index);
        self.points_of(tube).get_mut(at)
    }
    /// Whether the tube holding point `index` is a loop.
    pub fn closed_at(&self, index: usize) -> bool {
        let (tube, _) = self.place(index);
        self.paths().nth(tube).is_some_and(|(_, closed)| closed)
    }
    pub fn set_closed_at(&mut self, index: usize, closed: bool) {
        match self.place(index).0 {
            0 => self.closed = closed,
            n => self.more[n - 1].closed = closed,
        }
    }
    /// Adds `point` right after point `after`, in the same tube (`None`: at
    /// the end of the last tube). Returns its index.
    pub fn insert_point(&mut self, after: Option<usize>, point: DVec3) -> usize {
        let count = self.point_count();
        let index = after.map_or(count, |a| (a + 1).min(count));
        let (tube, at) = match after {
            Some(a) if a < count => {
                let (tube, at) = self.place(a);
                (tube, at + 1)
            }
            _ => self.place(count),
        };
        self.points_of(tube).insert(at, point);
        index
    }
    /// Removes point `index` (`and_after`: and every later one of its tube).
    /// Of several tubes, one left without a span goes too.
    pub fn remove_point(&mut self, index: usize, and_after: bool) {
        if index >= self.point_count() {
            return;
        }
        let (tube, at) = self.place(index);
        let points = self.points_of(tube);
        if and_after {
            points.truncate(at);
        } else {
            points.remove(at);
        }
        if points.len() < 2 && !self.more.is_empty() {
            match tube {
                0 => {
                    let next = self.more.remove(0);
                    self.points = next.points;
                    self.closed = next.closed;
                }
                n => {
                    self.more.remove(n - 1);
                }
            }
        }
    }
}

/// How much longer than the radius a mitred corner may reach. A turn
/// sharper than about 150 degrees would otherwise grow an endless spike.
const MITRE_LIMIT: f64 = 4.;
/// A ring this close to a control point, in spans, is at it.
const AT_POINT: f64 = 1e-9;

/// The ring places of a straight tube: `layout` with a ring added at every
/// control point that a profile's steps miss, so no corner is cut.
pub(crate) fn with_corners(layout: Vec<TubeRing>, spans: usize, closed: bool) -> Vec<TubeRing> {
    let mut out: Vec<TubeRing> = Vec::with_capacity(layout.len());
    let mut next = 1;
    let first = layout.first().copied();
    // A closed tube runs back to its first ring.
    let end = first
        .filter(|_| closed)
        .map(|r| TubeRing { along: 1., ..r });
    let count = layout.len();
    for (k, ring) in layout.into_iter().chain(end).enumerate() {
        while next < spans {
            let corner = next as f64 / spans as f64;
            let near = AT_POINT / spans as f64;
            if ring.along < corner - near {
                break;
            }
            if ring.along > corner + near
                && let Some(before) = out.last().copied()
            {
                let f = (corner - before.along) / (ring.along - before.along);
                out.push(TubeRing {
                    along: corner,
                    width: before.width + f * (ring.width - before.width),
                });
            }
            next += 1;
        }
        if k < count {
            out.push(ring);
        }
    }
    out
}

/// Where a straight tube turns: the ring there lies halfway between the two
/// directions, and is stretched along `axis` so both pieces stay round.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Mitre {
    axis: DVec3,
    stretch: f64,
}
impl Mitre {
    /// The direction of the ring at curve parameter `u` of the straight
    /// path `points`, and its mitre when that is a corner.
    pub(crate) fn at(points: &[DVec3], closed: bool, u: f64) -> (DVec3, Option<Self>) {
        let n = points.len();
        let spans = if closed { n } else { n - 1 };
        let along = |span: usize| {
            (points[(span + 1) % n] - points[span])
                .try_normalize()
                .unwrap_or(DVec3::Y)
        };
        let nearest = u.round();
        let corner = nearest as usize;
        let is_corner = (u - nearest).abs() <= AT_POINT && (closed || (1..spans).contains(&corner));
        if !is_corner {
            return (along((u.max(0.) as usize).min(spans - 1)), None);
        }
        let (before, after) = (along((corner + spans - 1) % spans), along(corner % spans));
        let middle = before + after;
        let (Some(direction), Some(axis)) =
            (middle.try_normalize(), (before - after).try_normalize())
        else {
            // Straight on, or right back on itself.
            return (before, None);
        };
        let stretch = (2. / middle.length()).min(MITRE_LIMIT);
        (direction, Some(Self { axis, stretch }))
    }
    /// `offset` from the ring's centre, stretched along the corner.
    pub(crate) fn stretched(self, offset: DVec3) -> DVec3 {
        offset + self.axis * (self.axis.dot(offset) * (self.stretch - 1.))
    }
}

/// `points` without the ones in the same place as the one before (for a
/// loop, the last one against the first too).
fn without_repeats(mut points: Vec<DVec3>, closed: bool) -> Vec<DVec3> {
    points.dedup_by(|a, b| a.distance(*b) <= SAME_PLACE);
    while closed && points.len() > 1 && points[0].distance(points[points.len() - 1]) <= SAME_PLACE {
        points.pop();
    }
    points
}

impl Editor {
    /// Whether there are edges for [`Editor::tube_along_edges`].
    pub fn has_tube_edges(&self) -> bool {
        self.scene.selection.mode == Mode::Edge && self.picked_count() > 0
    }

    /// `tube` along the selected edges of every active mesh (#3122): one
    /// tube per run of joined edges, as Edges To Curves joins them, and a
    /// closed one per loop. It goes straight from point to point, one row
    /// per edge. The other settings stay.
    pub fn tube_along_edges(&self, tube: &TubeParameters) -> Result<TubeParameters> {
        let mut paths = self.edge_tube_paths()?.into_iter();
        let first = paths
            .next()
            .ok_or("Select edges in Edge mode first, then start Tube")?;
        let mut tube = tube.clone();
        tube.before_edges.get_or_insert(DrawnTube {
            segments: tube.segments,
            caps: tube.caps,
            closed: tube.closed,
            straight: tube.straight,
        });
        // A loop switched Caps off; tubes with ends want them back.
        tube.caps |= tube.all_closed();
        tube.points = first.points;
        tube.closed = first.closed;
        tube.more = paths.collect();
        tube.straight = true;
        tube.segments = 1;
        Ok(tube)
    }

    fn edge_tube_paths(&self) -> Result<Vec<TubePath>> {
        let mut out = Vec::new();
        if self.scene.selection.mode != Mode::Edge {
            return Ok(out);
        }
        // Path points are in the work plane's axes, like a clicked one.
        let to_plane = self.scene.workplane_origin_frame().inverse();
        for id in self.scene.active_meshes() {
            let edges = self.picked_components(id).edges;
            if edges.is_empty() {
                continue;
            }
            let to_path = to_plane * self.scene.world_matrix(id)?;
            // The mesh the picks number: its Mesh Stack's result when that
            // is what the view shows.
            let on_stack = (self.scene.selection.item == Some(id))
                .then(|| self.active_on_stack())
                .flatten();
            let own = self.scene.item(id).ok_or("Missing item")?;
            let mesh: &Mesh = on_stack.as_ref().map_or(&own.mesh, |(mesh, _)| mesh);
            add_edge_paths(&mut out, mesh, edges.as_slice(), to_path)?;
        }
        Ok(out)
    }

    /// Symmetry would put a second copy right on this tube: its paths are
    /// their own mirror image, as edges selected on both sides are.
    pub(crate) fn tube_mirrors_itself(&self, tube: &TubeParameters) -> bool {
        let mut symmetry = crate::user_defaults::primitive_symmetry(self.new_geometry_symmetry());
        if symmetry.axis.is_none() {
            return false;
        }
        // The path has no polygons to match by.
        symmetry.topology = false;
        let path = self.scene.mesh_from_workplane(Mesh {
            vertices: tube.all_points().collect(),
            ..Default::default()
        });
        let all: Vec<u32> = (0..path.vertices.len() as u32).collect();
        let partners = crate::symmetry::partners_of(&path, symmetry, &all);
        // Two runs can meet at a point: it counts once.
        let mut names = std::collections::HashMap::new();
        let name: Vec<u32> = (path.vertices.iter().zip(&all))
            .map(|(p, &i)| *names.entry(p.to_array().map(f64::to_bits)).or_insert(i))
            .collect();
        let mut spans = BTreeSet::new();
        let mut mirrored = BTreeSet::new();
        let mut start = 0;
        for (points, closed) in tube.paths() {
            let n = points.len();
            for i in 0..if closed { n } else { n.saturating_sub(1) } {
                let (a, b) = (start + i, start + (i + 1) % n);
                let (Some(ma), Some(mb)) = (partners[a], partners[b]) else {
                    return false;
                };
                spans.insert(crate::topology::edge_key(name[a], name[b]));
                mirrored.insert(crate::topology::edge_key(
                    name[ma as usize],
                    name[mb as usize],
                ));
            }
            start += n;
        }
        !spans.is_empty() && spans == mirrored
    }
}

/// The runs of `edges` of `mesh` as paths, moved by `to_path`.
fn add_edge_paths(
    out: &mut Vec<TubePath>,
    mesh: &Mesh,
    edges: &[(u32, u32)],
    to_path: DMat4,
) -> Result<()> {
    let count = mesh.vertices.len();
    if (edges.iter()).any(|&(a, b)| a as usize >= count || b as usize >= count) {
        return Err("A selected edge no longer exists".into());
    }
    let at = |v: u32| to_path.transform_point3(mesh.vertices[v as usize]);
    for (run, closed) in crate::edges_to_curves::edge_chains(edges, at) {
        let points = without_repeats(run.into_iter().map(at).collect(), closed);
        let closed = closed && points.len() >= 3;
        if points.len() >= 2 {
            out.push(TubePath { points, closed });
        }
    }
    Ok(())
}
