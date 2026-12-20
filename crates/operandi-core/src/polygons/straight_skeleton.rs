//! The straight skeleton of a polygon with holes, in the plane (beyond
//! Modo; Taz's skeleton kit gets it from CGAL, here it is written from the
//! papers instead: O. Aichholzer, F. Aurenhammer, D. Alberts, B. Gärtner,
//! "A Novel Type of Skeleton for Polygons", J.UCS 1(12), 1995, and P.
//! Felkel, Š. Obdržálek, "Straight Skeleton Implementation", SCCG 1998).
//! No CGAL code is used.
//!
//! Every edge of the outline moves inward at unit speed, parallel to
//! itself (the *wavefront*). Its corners run along the bisectors; the
//! skeleton is the set of paths they trace. The wavefront changes at two
//! kinds of event:
//!
//! * **Edge event**: an edge shrinks to nothing; its two corners meet and
//!   go on as one.
//! * **Split event**: a reflex corner runs into another edge and cuts the
//!   wavefront in two (or, hitting a hole's edge, joins the hole into the
//!   outline).
//!
//! The simulation always takes the earliest event over the whole wavefront
//! (O(n²) per event, O(n³) overall; fine for the few hundred corners of a
//! modelling outline). Corners that end up on the same spot are merged, and
//! a wavefront loop that has no area left becomes ridge lines.
//!
//! The result is one face per outline edge, made of skeleton nodes, each
//! node carrying the time it was reached (its distance from the outline).
//! The wavefront itself at any time is the outline's offset
//! ([`offset_loops`]).
use crate::Result;
use glam::DVec2;
use std::collections::BTreeSet;

/// A node of the skeleton: where it is and when the wavefront got there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkeletonNode {
    pub at: DVec2,
    pub time: f64,
}

/// The skeleton of an outline with holes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Skeleton2 {
    /// The outline's corners first (loop after loop, in the order given),
    /// at time 0, then the skeleton's own nodes.
    pub nodes: Vec<SkeletonNode>,
    /// One face per outline edge, in the same order as the corners (edge i
    /// runs from corner i to the next corner of its loop): node indices
    /// round the face, starting with the edge's two ends, interior on the
    /// left.
    pub faces: Vec<Vec<usize>>,
}

/// One wavefront edge: the line `n · p = c + t` at time `t` (`n` the unit
/// inward normal).
#[derive(Clone, Copy, Debug)]
struct Line {
    n: DVec2,
    c: f64,
}
impl Line {
    fn dir(&self) -> DVec2 {
        DVec2::new(self.n.y, -self.n.x)
    }
}

/// A wavefront corner.
#[derive(Clone, Copy, Debug)]
struct Corner {
    start: DVec2,
    t0: f64,
    vel: DVec2,
    /// Lines before and after it (indices into the lines).
    prev_line: usize,
    next_line: usize,
    prev: usize,
    next: usize,
    /// The skeleton node its path starts at.
    node: usize,
    alive: bool,
}
impl Corner {
    fn at(&self, t: f64) -> DVec2 {
        self.start + self.vel * (t - self.t0)
    }
}

/// A traced path between two nodes and the faces (outline edges) it
/// borders.
#[derive(Clone, Copy, Debug)]
struct Arc {
    from: usize,
    to: usize,
    faces: [usize; 2],
}

enum Event {
    Edge(usize),
    Split { corner: usize, edge_from: usize },
}

struct Wavefront {
    lines: Vec<Line>,
    corners: Vec<Corner>,
    nodes: Vec<SkeletonNode>,
    arcs: Vec<Arc>,
    now: f64,
    eps: f64,
}

/// The unit-speed velocity of a corner between two lines (both advance at
/// speed 1). Parallel lines facing the same way give the common normal;
/// facing each other, zero (the corner is about to vanish).
fn velocity(a: &Line, b: &Line) -> DVec2 {
    let det = a.n.x * b.n.y - a.n.y * b.n.x;
    if det.abs() < 1e-12 {
        if a.n.dot(b.n) > 0. { a.n } else { DVec2::ZERO }
    } else {
        DVec2::new((b.n.y - a.n.y) / det, (a.n.x - b.n.x) / det)
    }
}

impl Wavefront {
    fn new(loops: &[Vec<DVec2>]) -> Result<Self> {
        let mut lines = Vec::new();
        let mut corners = Vec::new();
        let mut nodes = Vec::new();
        let mut lo = DVec2::splat(f64::INFINITY);
        let mut hi = DVec2::splat(f64::NEG_INFINITY);
        for ring in loops {
            for &p in ring {
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
        let size = (hi - lo).max_element();
        if !(size.is_finite() && size > 0.) {
            return Err("The outline has no size".into());
        }
        for ring in loops {
            let n = ring.len();
            if n < 3 {
                return Err("An outline loop needs three corners".into());
            }
            let first = corners.len();
            for i in 0..n {
                let (a, b) = (ring[i], ring[(i + 1) % n]);
                let d = (b - a)
                    .try_normalize()
                    .ok_or("The outline has two corners on one spot")?;
                let normal = DVec2::new(-d.y, d.x);
                lines.push(Line {
                    n: normal,
                    c: normal.dot(a),
                });
            }
            for (i, &at) in ring.iter().enumerate() {
                let prev_line = first + (i + n - 1) % n;
                let next_line = first + i;
                nodes.push(SkeletonNode { at, time: 0. });
                corners.push(Corner {
                    start: at,
                    t0: 0.,
                    vel: velocity(&lines[prev_line], &lines[next_line]),
                    prev_line,
                    next_line,
                    prev: first + (i + n - 1) % n,
                    next: first + (i + 1) % n,
                    node: first + i,
                    alive: true,
                });
            }
        }
        Ok(Self {
            lines,
            corners,
            nodes,
            arcs: Vec::new(),
            now: 0.,
            eps: size * 1e-9,
        })
    }

    /// A node at `at` reached at `time`: an existing one on the same spot
    /// at the same time, or a new one.
    fn node(&mut self, at: DVec2, time: f64) -> usize {
        let tol = self.eps * 100.;
        if let Some(i) = self
            .nodes
            .iter()
            .rposition(|n| (n.time - time).abs() < tol && n.at.distance(at) < tol)
        {
            return i;
        }
        self.nodes.push(SkeletonNode { at, time });
        self.nodes.len() - 1
    }

    fn arc(&mut self, from: usize, to: usize, faces: [usize; 2]) {
        if from != to {
            self.arcs.push(Arc { from, to, faces });
        }
    }

    /// A corner's path ends at node `to`.
    fn end_path(&mut self, c: usize, to: usize) {
        let k = self.corners[c];
        self.arc(k.node, to, [k.prev_line, k.next_line]);
        self.corners[c].alive = false;
    }

    fn add_corner(
        &mut self,
        at: DVec2,
        node: usize,
        prev_line: usize,
        next_line: usize,
        prev: usize,
        next: usize,
    ) -> usize {
        let vel = velocity(&self.lines[prev_line], &self.lines[next_line]);
        self.corners.push(Corner {
            start: at,
            t0: self.now,
            vel,
            prev_line,
            next_line,
            prev,
            next,
            node,
            alive: true,
        });
        let id = self.corners.len() - 1;
        self.corners[prev].next = id;
        self.corners[next].prev = id;
        id
    }

    fn reflex(&self, c: usize) -> bool {
        let k = &self.corners[c];
        let (a, b) = (self.lines[k.prev_line].dir(), self.lines[k.next_line].dir());
        a.perp_dot(b) < -1e-12
    }

    /// The earliest event after now, and how long until it.
    fn next_event(&self) -> Option<(f64, Event)> {
        let mut best: Option<(f64, Event)> = None;
        let offer = |dt: f64, e: Event, best: &mut Option<(f64, Event)>| {
            if dt.is_finite() && best.as_ref().is_none_or(|(b, _)| dt < *b) {
                *best = Some((dt, e));
            }
        };
        let t = self.now;
        for (i, a) in self.corners.iter().enumerate() {
            if !a.alive {
                continue;
            }
            // Edge event: the edge from `a` to its next corner shrinks away.
            let b = &self.corners[a.next];
            let dir = self.lines[a.next_line].dir();
            let length = dir.dot(b.at(t) - a.at(t));
            let rate = dir.dot(b.vel - a.vel);
            if length <= self.eps {
                offer(0., Event::Edge(i), &mut best);
            } else if rate < -1e-12 {
                offer(-length / rate, Event::Edge(i), &mut best);
            }
        }
        for (i, r) in self.corners.iter().enumerate() {
            if !r.alive || !self.reflex(i) {
                continue;
            }
            let p = r.at(t);
            for (j, x) in self.corners.iter().enumerate() {
                if !x.alive || j == i || x.next == i {
                    continue;
                }
                let line = self.lines[x.next_line];
                if x.next_line == r.prev_line || x.next_line == r.next_line {
                    continue;
                }
                let closing = 1. - line.n.dot(r.vel);
                if closing <= 1e-12 {
                    continue;
                }
                let gap = line.n.dot(p) - (line.c + t);
                if gap < -self.eps {
                    continue;
                }
                let dt = gap.max(0.) / closing;
                let at = t + dt;
                let hit = r.at(at);
                let y = &self.corners[x.next];
                let (xa, ya) = (x.at(at), y.at(at));
                let dir = line.dir();
                let s = dir.dot(hit - xa);
                let len = dir.dot(ya - xa);
                if len < -self.eps || s < -self.eps * 10. || s > len + self.eps * 10. {
                    continue;
                }
                offer(
                    dt,
                    Event::Split {
                        corner: i,
                        edge_from: j,
                    },
                    &mut best,
                );
            }
        }
        best
    }

    fn edge_event(&mut self, a: usize) {
        let ka = self.corners[a];
        let b = ka.next;
        let kb = self.corners[b];
        let t = self.now;
        let at = (ka.at(t) + kb.at(t)) / 2.;
        let m = self.node(at, t);
        if kb.next == a {
            // A two-corner loop: both meet here.
            self.end_path(a, m);
            self.end_path(b, m);
            return;
        }
        self.end_path(a, m);
        self.end_path(b, m);
        self.add_corner(at, m, ka.prev_line, kb.next_line, ka.prev, kb.next);
    }

    fn split_event(&mut self, r: usize, x: usize) {
        let kr = self.corners[r];
        let kx = self.corners[x];
        let y = kx.next;
        let t = self.now;
        let at = kr.at(t);
        let m = self.node(at, t);
        self.end_path(r, m);
        // One corner takes the line coming into `r` and the hit edge's line
        // going on to `y`; the other the hit line from `x` and `r`'s
        // outgoing line.
        self.add_corner(at, m, kr.prev_line, kx.next_line, kr.prev, y);
        self.add_corner(at, m, kx.next_line, kr.next_line, x, kr.next);
    }

    /// Merges corners that sit on the same spot as their next corner, and
    /// turns loops with no area left into ridge lines.
    fn tidy(&mut self) {
        let t = self.now;
        let tol = self.eps * 100.;
        loop {
            let mut changed = false;
            for a in 0..self.corners.len() {
                if !self.corners[a].alive {
                    continue;
                }
                let b = self.corners[a].next;
                if b == a {
                    self.corners[a].alive = false;
                    changed = true;
                    continue;
                }
                let (pa, pb) = (self.corners[a].at(t), self.corners[b].at(t));
                if pa.distance(pb) > tol {
                    continue;
                }
                let (ka, kb) = (self.corners[a], self.corners[b]);
                let at = (pa + pb) / 2.;
                let m = self.node(at, t);
                self.end_path(a, m);
                self.end_path(b, m);
                if kb.next == a {
                    changed = true;
                    continue;
                }
                self.add_corner(at, m, ka.prev_line, kb.next_line, ka.prev, kb.next);
                changed = true;
            }
            // Loops with no area: ridge lines between their corners.
            let mut seen = vec![false; self.corners.len()];
            for start in 0..self.corners.len() {
                if !self.corners[start].alive || seen[start] {
                    continue;
                }
                let mut ring = vec![start];
                seen[start] = true;
                let mut c = self.corners[start].next;
                while c != start && ring.len() <= self.corners.len() {
                    seen[c] = true;
                    ring.push(c);
                    c = self.corners[c].next;
                }
                let pts: Vec<DVec2> = ring.iter().map(|&c| self.corners[c].at(t)).collect();
                let area: f64 = (0..pts.len())
                    .map(|i| pts[i].perp_dot(pts[(i + 1) % pts.len()]))
                    .sum::<f64>()
                    / 2.;
                let span = pts.iter().fold(0.0_f64, |m, p| m.max(p.distance(pts[0])));
                if ring.len() > 2 && area.abs() > tol * span.max(tol) {
                    continue;
                }
                // Each corner's path ends where it is now; consecutive
                // corners are joined by a ridge bordering the edge between
                // them.
                let ends: Vec<usize> = pts.iter().map(|&p| self.node(p, t)).collect();
                for (k, &c) in ring.iter().enumerate() {
                    self.end_path(c, ends[k]);
                }
                for (k, &c) in ring.iter().enumerate() {
                    let line = self.corners[c].next_line;
                    let other = if ring.len() == 2 {
                        self.corners[ring[(k + 1) % 2]].next_line
                    } else {
                        line
                    };
                    self.arc(ends[k], ends[(k + 1) % ring.len()], [line, other]);
                }
                changed = true;
            }
            if !changed {
                break;
            }
        }
    }

    /// Runs events until none is left, or until `until`.
    fn run(&mut self, until: f64) -> Result<()> {
        self.tidy();
        let mut guard = 0usize;
        let limit = 50 * self.corners.len() + 100;
        while self.corners.iter().any(|c| c.alive) {
            guard += 1;
            if guard > limit {
                return Err("The skeleton didn't finish; the outline may cross itself".into());
            }
            let Some((dt, event)) = self.next_event() else {
                return Err("The skeleton didn't finish; the outline may cross itself".into());
            };
            if self.now + dt > until {
                return Ok(());
            }
            self.now += dt;
            match event {
                Event::Edge(a) => self.edge_event(a),
                Event::Split { corner, edge_from } => self.split_event(corner, edge_from),
            }
            self.tidy();
        }
        Ok(())
    }

    /// The wavefront's loops at `time` (no earlier than now).
    fn loops_at(&self, time: f64) -> Vec<Vec<DVec2>> {
        let mut seen = vec![false; self.corners.len()];
        let mut out = Vec::new();
        for start in 0..self.corners.len() {
            if !self.corners[start].alive || seen[start] {
                continue;
            }
            let mut ring: Vec<DVec2> = Vec::new();
            let mut c = start;
            loop {
                seen[c] = true;
                let p = self.corners[c].at(time);
                if ring.last().is_none_or(|q| q.distance(p) > self.eps * 100.) {
                    ring.push(p);
                }
                c = self.corners[c].next;
                if c == start {
                    break;
                }
            }
            while ring.len() > 1 && ring[0].distance(*ring.last().unwrap()) <= self.eps * 100. {
                ring.pop();
            }
            if ring.len() >= 3 {
                out.push(ring);
            }
        }
        out
    }
}

pub use crate::geometry::polygon_maths::signed_area;

/// Checks the loops: the first counter-clockwise, the rest clockwise, none
/// crossing itself or another.
fn check(loops: &[Vec<DVec2>]) -> Result<()> {
    if loops.is_empty() {
        return Err("Nothing to build a skeleton of".into());
    }
    for (i, ring) in loops.iter().enumerate() {
        let area = signed_area(ring);
        if i == 0 && area <= 0. {
            return Err("The outline must run counter-clockwise".into());
        }
        if i > 0 && area >= 0. {
            return Err("A hole must run clockwise".into());
        }
    }
    let segments: Vec<(DVec2, DVec2, usize, usize)> = loops
        .iter()
        .enumerate()
        .flat_map(|(l, ring)| {
            (0..ring.len()).map(move |i| (ring[i], ring[(i + 1) % ring.len()], l, i))
        })
        .collect();
    let cross = |a: DVec2, b: DVec2, c: DVec2| (b - a).perp_dot(c - a);
    for (k, &(a, b, la, ia)) in segments.iter().enumerate() {
        for &(c, d, lc, ic) in &segments[k + 1..] {
            let n = loops[la].len();
            let adjacent = la == lc && ((ia + 1) % n == ic || (ic + 1) % n == ia);
            if adjacent {
                continue;
            }
            let (d1, d2) = (cross(a, b, c), cross(a, b, d));
            let (d3, d4) = (cross(c, d, a), cross(c, d, b));
            if d1 * d2 < 0. && d3 * d4 < 0. {
                return Err("The outline crosses itself".into());
            }
        }
    }
    Ok(())
}

/// The straight skeleton of `loops`: the outline (counter-clockwise) and
/// its holes (clockwise).
pub fn straight_skeleton(loops: &[Vec<DVec2>]) -> Result<Skeleton2> {
    check(loops)?;
    let mut w = Wavefront::new(loops)?;
    w.run(f64::INFINITY)?;
    // Each outline edge's face: its two ends, then back from the end to the
    // start along the arcs bordering it.
    let corners_total: usize = loops.iter().map(Vec::len).sum();
    let mut faces = Vec::with_capacity(corners_total);
    let mut first = 0;
    for ring in loops {
        let n = ring.len();
        for i in 0..n {
            let edge = first + i;
            let (s, e) = (first + i, first + (i + 1) % n);
            let mut next: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
            for arc in w.arcs.iter().filter(|a| a.faces.contains(&edge)) {
                next.entry(arc.from).or_default().push(arc.to);
                next.entry(arc.to).or_default().push(arc.from);
            }
            let path = shortest_path(&next, e, s, &w.nodes)
                .ok_or("The skeleton has a face that doesn't close")?;
            let mut face = vec![s];
            face.extend(path);
            face.pop();
            faces.push(face);
        }
        first += n;
    }
    Ok(Skeleton2 {
        nodes: w.nodes,
        faces,
    })
}

/// The path from `from` to `to` over `links` (fewest steps; among equal
/// ones the first found), both ends included.
fn shortest_path(
    links: &std::collections::BTreeMap<usize, Vec<usize>>,
    from: usize,
    to: usize,
    _nodes: &[SkeletonNode],
) -> Option<Vec<usize>> {
    let mut back: std::collections::BTreeMap<usize, usize> = Default::default();
    let mut queue = std::collections::VecDeque::from([from]);
    let mut seen = BTreeSet::from([from]);
    while let Some(n) = queue.pop_front() {
        if n == to {
            let mut path = vec![to];
            let mut c = to;
            while c != from {
                c = back[&c];
                path.push(c);
            }
            path.reverse();
            return Some(path);
        }
        for &m in links.get(&n).map(Vec::as_slice).unwrap_or(&[]) {
            // The direct edge back to the start is the face's own edge,
            // not a skeleton arc; it isn't in `links`.
            if seen.insert(m) {
                back.insert(m, n);
                queue.push_back(m);
            }
        }
    }
    None
}

/// The outline's offset `distance` inward (the wavefront at that time):
/// counter-clockwise outlines and clockwise holes, in no set order. Empty
/// when the wavefront is gone by then.
pub fn offset_loops(loops: &[Vec<DVec2>], distance: f64) -> Result<Vec<Vec<DVec2>>> {
    check(loops)?;
    if !(distance.is_finite() && distance >= 0.) {
        return Err("The offset must be 0 or more".into());
    }
    let mut w = Wavefront::new(loops)?;
    w.run(distance)?;
    Ok(w.loops_at(distance))
}
