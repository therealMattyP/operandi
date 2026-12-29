//! The work plane fitted to a whole mesh, to two or more polygons (Work
//! Plane spec WP-42c, WP-42g) or to edges of one polygon (WPE-3). The steps and their numbers were fitted to
//! measured results, so they are kept together here and followed as
//! written, rounding included: a number may still move.
//!
//! The centre is the middle of the bounding box along the world axes. The
//! axes come from the directions most of the polygons' edges run in.
use glam::{DMat3, DVec3};

/// An edge joins a group when the cosine between them is above this.
const SAME_DIRECTION: f64 = 0.55;
/// The polygons face every way (a closed mesh) when their average normal is
/// shorter than this.
const NORMALS_CANCEL: f64 = 0.01;
/// The best direction runs too nearly along the normal to lie in the plane
/// when the cosine between them is above this.
const ALONG_NORMAL: f64 = 0.9;
/// How far down the best direction may point before it is turned to point
/// up.
const POINTS_DOWN: f64 = -1e-6;
/// Scores and heights that agree to this many parts of a metre are a tie.
const TIE: f64 = 1e4;

/// Where a fitted plane goes: its centre and its axes (Y is the normal).
pub(super) type Fit = (DVec3, DMat3);

/// Edges that run about the same way, either way round.
struct Group {
    direction: DVec3,
    length: f64,
    /// How many edges joined after the first. The first one drops out of
    /// the averages as soon as a second joins.
    joined: f64,
}

impl Group {
    fn add(&mut self, direction: DVec3, length: f64) {
        let turned = if self.direction.dot(direction) < 0. {
            -direction
        } else {
            direction
        };
        self.direction = (self.direction * self.joined + turned).normalize_or_zero();
        self.length = (self.length * self.joined + length) / (self.joined + 1.);
        self.joined += 1.;
    }
    fn score(&self) -> f64 {
        round(self.joined * self.length)
    }
}

/// What has been seen of the polygons so far, taken in one at a time.
#[derive(Default)]
pub(crate) struct MeshFit {
    groups: Vec<Group>,
    normals: DVec3,
    polygons: usize,
    bounds: Option<(DVec3, DVec3)>,
}

impl MeshFit {
    /// Take in a polygon facing `normal` (unit length, in the world).
    pub(crate) fn polygon(&mut self, normal: DVec3) {
        self.normals += normal;
        self.polygons += 1;
    }
    /// Take in a polygon's corner, in the world.
    pub(crate) fn point(&mut self, p: DVec3) {
        let (low, high) = self.bounds.unwrap_or((p, p));
        self.bounds = Some((low.min(p), high.max(p)));
    }
    /// Take in an edge. Each one counts once, however many polygons share
    /// it: the caller leaves out the ones it has given already.
    pub(crate) fn edge(&mut self, from: DVec3, to: DVec3) {
        let length = (to - from).length();
        let Some(direction) = (to - from).try_normalize() else {
            return;
        };
        let near = |g: &&mut Group| g.direction.dot(direction).abs() > SAME_DIRECTION;
        match self.groups.iter_mut().find(near) {
            Some(group) => group.add(direction, length),
            None => self.groups.push(Group {
                direction,
                length,
                joined: 0.,
            }),
        }
    }
    /// The way every edge runs, when they all run one way.
    pub(crate) fn one_way(&self) -> Option<DVec3> {
        match &self.groups[..] {
            [only] => Some(only.direction),
            _ => None,
        }
    }
    /// The plane, or `None` without a polygon or an edge to go by.
    /// `fallback` is for edges that all run one way.
    pub(crate) fn finish(self, fallback: DMat3) -> Option<Fit> {
        let (low, high) = self.bounds.filter(|_| !self.groups.is_empty())?;
        let normal = self.normals / self.polygons.max(1) as f64;
        let frame = if normal.length() < NORMALS_CANCEL {
            closed_frame(&self.groups)
        } else {
            open_frame(&self.groups, normal.normalize())
        };
        Some(((low + high) / 2., frame.unwrap_or(fallback)))
    }
}

/// The polygons face every way: the plane's normal is the best direction,
/// its X the second best. On a tie the group found first wins.
fn closed_frame(groups: &[Group]) -> Option<DMat3> {
    let mut ranked: Vec<&Group> = groups.iter().collect();
    // A stable sort, so ties stay in the order they were found.
    ranked.sort_by(|a, b| b.score().total_cmp(&a.score()));
    let [best, second, ..] = ranked[..] else {
        return None;
    };
    let y = best.direction;
    let x = square_to(second.direction, y)?;
    Some(DMat3::from_cols(x, y, x.cross(y)))
}

/// The polygons face one way more than others: `normal`. The best direction
/// is the plane's X, turned to point up. On a tie the steepest direction
/// wins, then the group found last; when no direction has two edges, the
/// second one found.
fn open_frame(groups: &[Group], normal: DVec3) -> Option<DMat3> {
    let steepness = |g: &Group| round(g.direction.y.abs());
    // `max_by` keeps the last of equals.
    let ranked = groups.iter().max_by(|a, b| {
        let score = a.score().total_cmp(&b.score());
        score.then(steepness(a).total_cmp(&steepness(b)))
    })?;
    let best = match groups {
        [_, second, ..] if ranked.score() == 0. => second,
        _ => ranked,
    };
    let mut x = best.direction;
    if x.dot(normal).abs() > ALONG_NORMAL {
        return Some(DMat3::IDENTITY);
    }
    if x.y < POINTS_DOWN {
        x = -x;
    }
    let y = square_to(normal, x)?;
    Some(DMat3::from_cols(x, y, x.cross(y)))
}

/// `v` with the part along the unit axis `axis` taken out.
pub(super) fn square_to(v: DVec3, axis: DVec3) -> Option<DVec3> {
    (v - axis * v.dot(axis)).try_normalize()
}

fn round(v: f64) -> f64 {
    (v * TIE).round() / TIE
}
