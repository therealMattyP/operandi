//! Cutting the polygons along the strip's outer edge. Each edge line is
//! followed polygon by polygon with the part to keep on its left; what is
//! left of a polygon is then read off round its sides, so no angle or
//! rounding decides which piece is which. Lines that come out in the wrong
//! order have run into each other.
use super::rungs::Rung;
use super::seam::Seam;
use super::surface::{Crossing, Place, Side, Surface};
use crate::geometry::polygon_maths::signed_area;
use crate::topology::edge_key;
use glam::{DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// On a curved surface an old edge's end moves along the strip no further
/// than this share of the strip's width (or of the seam's spacing); past
/// that the strip gets a corner there.
const MOVE: f64 = 0.75;
/// Two polygons this near to flat (cosine) are one plane.
const FLAT: f64 = 1. - 1e-12;
/// A polygon with less area than this share of its square size has folded.
const NO_AREA: f64 = 1e-9;
/// Lines nearer than this share of a polygon's size touch.
const TOUCHING: f64 = 1e-9;

/// One corner of a new polygon: its point, and the old polygon and place
/// its UVs and other corner values come from.
#[derive(Clone, Copy, Debug)]
pub(super) struct Corner {
    pub(super) id: u32,
    pub(super) from: Place,
    /// The old edge the side from here to the next corner lies on.
    pub(super) along: Option<(u32, u32)>,
}

/// A new polygon, with the old one it takes its material and tags from.
pub(super) struct Piece {
    pub(super) face: usize,
    pub(super) corners: Vec<Corner>,
}

/// What a cut leaves: which old polygons went or changed, and the polygons
/// that take their place.
pub(super) struct Cut {
    /// New points, numbered on from the mesh's own.
    pub(super) points: Vec<DVec3>,
    /// What is left of each cut polygon.
    pub(super) kept: BTreeMap<usize, Vec<Piece>>,
    /// Polygons that lay wholly under the strip.
    pub(super) gone: BTreeSet<usize>,
    pub(super) strip: Vec<Piece>,
}

/// A place on a polygon's outline: which side, and how far along it.
type OnRing = (usize, f64);

/// The strip's edge passing through one polygon.
struct Pass {
    corners: Vec<Corner>,
    enter: Option<OnRing>,
    exit: Option<OnRing>,
}

/// The stretch of the strip between two cross lines: the points where its
/// edge crosses old edges, in order, with the polygon it is in before each.
struct Gap {
    way: usize,
    from: Rung,
    to: Rung,
    tips: (u32, u32),
    crossed: Vec<Crossed>,
}
struct Crossed {
    id: u32,
    before: usize,
    after: usize,
    pos: DVec3,
}

/// What the strip is to look like.
#[derive(Clone, Copy)]
pub(super) struct Shape {
    pub(super) width: f64,
    /// How many polygons it is across.
    pub(super) rows: u32,
    /// Move the ends of old edges to the strip's corners.
    pub(super) join: bool,
}

/// Why a cut could not be made.
pub(super) enum Trouble<At> {
    /// Parts of the strip run into each other at these places.
    TooClose(Vec<At>),
    Other(String),
}
impl<At> From<String> for Trouble<At> {
    fn from(why: String) -> Self {
        Self::Other(why)
    }
}

/// Trouble at points of the cut, by their numbers.
type Outcome<T> = std::result::Result<T, Trouble<u32>>;
/// A stop of one of the loops round the seam.
pub(super) type StopOf = (usize, usize);

struct Cutter<'a, 'm> {
    s: &'a Surface<'m>,
    base: u32,
    points: Vec<DVec3>,
    seam_ids: Vec<u32>,
    passes: BTreeMap<usize, Vec<Pass>>,
    gaps: Vec<Gap>,
    /// The stops each strip corner belongs to.
    tips: Vec<(u32, StopOf)>,
}

/// Cut out the strip whose cross lines are `loops` (each with whether it is
/// closed).
pub(super) fn cut(
    s: &Surface<'_>,
    seam: &Seam,
    loops: &[(Vec<Rung>, bool)],
    shape: Shape,
) -> std::result::Result<Cut, Trouble<StopOf>> {
    let mut c = Cutter {
        s,
        base: s.mesh.vertices.len() as u32,
        points: Vec::new(),
        seam_ids: Vec::new(),
        passes: BTreeMap::new(),
        gaps: Vec::new(),
        tips: Vec::new(),
    };
    for p in &seam.points {
        let id = p.old.unwrap_or_else(|| c.add(p.pos));
        c.seam_ids.push(id);
    }
    let reach = (shape.join).then(|| MOVE * shape.width.max(seam.spacing));
    c.cut(loops, reach, shape.rows)
        .map_err(|trouble| match trouble {
            Trouble::TooClose(ids) => Trouble::TooClose(c.stops_at(&ids)),
            Trouble::Other(why) => Trouble::Other(why),
        })
}

/// What is left of one polygon, and which of its sides are still there
/// whole.
struct Left {
    pieces: Vec<Piece>,
    whole: Vec<bool>,
    crossed: Vec<bool>,
}

impl Cutter<'_, '_> {
    fn add(&mut self, p: DVec3) -> u32 {
        self.points.push(p);
        self.base + self.points.len() as u32 - 1
    }
    fn pos(&self, id: u32) -> DVec3 {
        match id.checked_sub(self.base) {
            Some(new) => self.points[new as usize],
            None => self.s.point(id),
        }
    }

    /// Cut along every loop; `reach` is how far old edges' ends may move to
    /// the strip's corners, if they do.
    fn cut(&mut self, loops: &[(Vec<Rung>, bool)], reach: Option<f64>, rows: u32) -> Outcome<Cut> {
        for (way, (rungs, closed)) in loops.iter().enumerate() {
            self.follow(way, rungs, *closed)?;
        }
        let mut kept = self.leftovers()?;
        let gone = self.under_strip(loops, &kept)?;
        let mut merged = HashMap::new();
        if let Some(reach) = reach {
            merged = self.join_ends(&mut kept, reach);
        }
        let strip = self.strip(&merged, rows);
        let mut out: BTreeMap<usize, Vec<Piece>> = BTreeMap::new();
        for (face, whole) in kept {
            let pieces = whole.pieces;
            out.insert(
                face,
                pieces.into_iter().filter(|p| p.corners.len() > 2).collect(),
            );
        }
        let folds: Vec<u32> = (out.values().flatten().chain(&strip))
            .filter_map(|piece| fold(self.s, piece))
            .flatten()
            .collect();
        if !folds.is_empty() {
            return Err(Trouble::TooClose(folds));
        }
        Ok(Cut {
            points: std::mem::take(&mut self.points),
            kept: out,
            gone,
            strip,
        })
    }

    /// The stops of the strip that points of the cut belong to.
    fn stops_at(&self, ids: &[u32]) -> Vec<StopOf> {
        let ids: BTreeSet<u32> = ids.iter().copied().collect();
        let mut stops: BTreeSet<StopOf> = (self.tips.iter())
            .filter(|(id, _)| ids.contains(id))
            .map(|&(_, stop)| stop)
            .collect();
        for gap in &self.gaps {
            if gap.crossed.iter().any(|x| ids.contains(&x.id)) {
                stops.extend([(gap.way, gap.from.stop), (gap.way, gap.to.stop)]);
            }
        }
        stops.into_iter().collect()
    }

    /// Follow the strip's edge along one loop.
    fn follow(&mut self, way: usize, rungs: &[Rung], closed: bool) -> Outcome<()> {
        let mut ids: HashMap<usize, u32> = HashMap::new();
        let mut tip = Vec::with_capacity(rungs.len());
        for r in rungs {
            let id = match ids.get(&r.tip) {
                Some(&id) => id,
                None => self.add(r.end.pos),
            };
            ids.insert(r.tip, id);
            self.tips.push((id, (way, r.stop)));
            tip.push(id);
        }
        let n = rungs.len();
        // The part before the first way out of a polygon joins the end of a
        // closed loop.
        let mut opening: Option<(usize, Pass)> = None;
        let mut pass: Option<(usize, Pass)> = None;
        let start = Pass {
            corners: Vec::new(),
            enter: None,
            exit: None,
        };
        if !rungs[0].end.on_line()
            && let Some(face) = rungs[0].end.before
        {
            pass = Some((face, start));
        }
        for k in 0..n {
            let r = &rungs[k];
            self.pass_tip(r, tip[k], &mut pass, &mut opening);
            if k + 1 == n && !closed {
                break;
            }
            let next = (k + 1) % n;
            let to = &rungs[next];
            let crossed = self.cross(r, to, (tip[k], tip[next]), &mut pass, &mut opening)?;
            self.gaps.push(Gap {
                way,
                from: *r,
                to: *to,
                tips: (tip[k], tip[next]),
                crossed,
            });
        }
        // Closing up: the last pass runs into the first tip.
        match (pass, opening) {
            (Some((face, mut last)), Some((_, first))) => {
                last.corners.extend(first.corners);
                last.exit = first.exit;
                self.passes.entry(face).or_default().push(last);
            }
            (Some((face, last)), None) if last.enter.is_some() => {
                // Ends on the line the first tip is on.
                let mut last = last;
                let r = &rungs[0];
                if let Some((side, share)) = r.end.on_before {
                    last.corners
                        .push(self.tip_corner(tip[0], r.end.pos, face, Some(side)));
                    last.exit = Some((side.1, share));
                }
                self.passes.entry(face).or_default().push(last);
            }
            (Some((face, last)), None) if !last.corners.is_empty() => {
                // The whole loop lies inside one polygon.
                self.passes.entry(face).or_default().push(last);
            }
            _ => {}
        }
        Ok(())
    }

    fn tip_corner(&self, id: u32, pos: DVec3, face: usize, on: Option<Side>) -> Corner {
        Corner {
            id,
            from: Place { pos, face },
            along: on.map(|side| self.s.key(side)),
        }
    }

    /// The strip's edge reaches a corner of the strip.
    fn pass_tip(
        &mut self,
        r: &Rung,
        id: u32,
        pass: &mut Option<(usize, Pass)>,
        opening: &mut Option<(usize, Pass)>,
    ) {
        let end = &r.end;
        if !end.on_line() {
            if let Some((face, pass)) = pass {
                let corner = self.tip_corner(id, end.pos, *face, None);
                if pass.corners.last().map(|c| c.id) != Some(id) {
                    pass.corners.push(corner);
                }
            }
            return;
        }
        if let (Some((face, mut before)), Some((side, share))) = (pass.take(), end.on_before) {
            before
                .corners
                .push(self.tip_corner(id, end.pos, face, Some(side)));
            before.exit = Some((side.1, share));
            self.finish(face, before, opening);
        }
        if let Some((side, share)) = end.on_after {
            *pass = Some((
                side.0,
                Pass {
                    corners: vec![self.tip_corner(id, end.pos, side.0, None)],
                    enter: Some((side.1, share)),
                    exit: None,
                },
            ));
        }
    }

    fn finish(&mut self, face: usize, pass: Pass, opening: &mut Option<(usize, Pass)>) {
        if pass.enter.is_none() {
            *opening = Some((face, pass));
        } else {
            self.passes.entry(face).or_default().push(pass);
        }
    }

    /// The strip's edge from one corner of the strip to the next.
    fn cross(
        &mut self,
        from: &Rung,
        to: &Rung,
        tips: (u32, u32),
        pass: &mut Option<(usize, Pass)>,
        opening: &mut Option<(usize, Pass)>,
    ) -> Outcome<Vec<Crossed>> {
        let (Some(a), Some(b)) = (from.end.after, to.end.before) else {
            return Err(Trouble::Other(
                "The strip's edge has a gap at the mesh's border".into(),
            ));
        };
        if tips.0 == tips.1 {
            return Ok(Vec::new());
        }
        let (a, b) = (
            Place {
                pos: from.end.pos,
                face: a,
            },
            Place {
                pos: to.end.pos,
                face: b,
            },
        );
        let line = self
            .s
            .line(a, b, from.end.on_after.map(|(side, _)| side.1))
            .map_err(|_| Trouble::TooClose(vec![tips.0, tips.1]))?;
        let mut crossed = Vec::with_capacity(line.len());
        for Crossing { side, share, pos } in line {
            let mate =
                (self.s.mate(side)).ok_or_else(|| "Missing polygon beside the strip".to_owned())?;
            let id = self.add(pos);
            let corner = |face, along| Corner {
                id,
                from: Place { pos, face },
                along,
            };
            if let Some((face, mut before)) = pass.take() {
                before.corners.push(corner(face, Some(self.s.key(side))));
                before.exit = Some((side.1, share));
                self.finish(face, before, opening);
            }
            *pass = Some((
                mate.0,
                Pass {
                    corners: vec![corner(mate.0, None)],
                    enter: Some((mate.1, 1. - share)),
                    exit: None,
                },
            ));
            crossed.push(Crossed {
                id,
                before: side.0,
                after: mate.0,
                pos,
            });
        }
        Ok(crossed)
    }

    /// What is left of every polygon the strip's edge passes through.
    fn leftovers(&mut self) -> Outcome<BTreeMap<usize, Left>> {
        let passes = std::mem::take(&mut self.passes);
        passes
            .into_iter()
            .map(|(face, passes)| Ok((face, self.leftover(face, passes)?)))
            .collect()
    }

    fn leftover(&self, face: usize, mut passes: Vec<Pass>) -> Outcome<Left> {
        let n = self.s.len(face);
        let mut left = Left {
            pieces: Vec::new(),
            whole: vec![false; n],
            crossed: vec![false; n],
        };
        // A loop wholly inside: only what it surrounds is left.
        if passes.iter().any(|p| p.enter.is_none() || p.exit.is_none()) {
            if passes.len() > 1 {
                let ids = passes.iter().flat_map(|p| p.corners.iter().map(|c| c.id));
                return Err(Trouble::TooClose(ids.collect()));
            }
            let corners = passes.remove(0).corners;
            left.pieces.push(Piece { face, corners });
            return Ok(left);
        }
        // Ways in and out in order round the polygon.
        let mut order: Vec<(OnRing, usize, bool)> = Vec::new();
        for (k, p) in passes.iter().enumerate() {
            order.extend(p.enter.map(|at| (at, k, true)));
            order.extend(p.exit.map(|at| (at, k, false)));
        }
        order.sort_by(|a, b| a.0.0.cmp(&b.0.0).then(a.0.1.total_cmp(&b.0.1)));
        let m = order.len();
        let end = |(_, k, entering): (OnRing, usize, bool)| {
            let corners = &passes[k].corners;
            if entering {
                corners.first()
            } else {
                corners.last()
            }
            .map(|c| c.id)
        };
        let ends: Vec<Option<u32>> = order.iter().map(|&at| end(at)).collect();
        for k in 0..m {
            let (at, _, entering) = order[k];
            left.crossed[at.0] = true;
            // They take turns, or two edges have crossed.
            let next = order[(k + 1) % m];
            if next.2 == entering || next.0 == at {
                let ids = [ends[k], ends[(k + 1) % m]];
                return Err(Trouble::TooClose(ids.into_iter().flatten().collect()));
            }
        }
        let place: HashMap<(usize, bool), usize> = (order
            .iter()
            .enumerate()
            .map(|(i, &(_, k, enter))| ((k, enter), i)))
        .collect();
        let mut used = vec![false; passes.len()];
        for first in 0..passes.len() {
            let mut corners = Vec::new();
            let mut k = first;
            while !used[k] {
                used[k] = true;
                corners.append(&mut passes[k].corners);
                let i = place[&(k, false)];
                let (out, _, _) = order[i];
                let (back, next, _) = order[(i + 1) % m];
                if !self.along_ring(face, out, back, &mut corners, &mut left.whole) {
                    let ids = [ends[i], ends[(i + 1) % m]];
                    return Err(Trouble::TooClose(ids.into_iter().flatten().collect()));
                }
                k = next;
            }
            if !corners.is_empty() {
                left.pieces.push(Piece { face, corners });
            }
        }
        Ok(left)
    }

    /// The polygon's own corners from where the strip's edge goes out to
    /// where it comes back in. False when it comes upon the seam from the part
    /// to keep: the strip on the other side of this polygon is in the way.
    fn along_ring(
        &self,
        face: usize,
        out: OnRing,
        back: OnRing,
        corners: &mut Vec<Corner>,
        whole: &mut [bool],
    ) -> bool {
        let n = self.s.len(face);
        let mut side = out.0;
        if side == back.0 && out.1 < back.1 {
            return true;
        }
        loop {
            side = (side + 1) % n;
            if self.s.is_seam((face, side)) {
                return false;
            }
            let id = self.s.ends((face, side)).0;
            corners.push(Corner {
                id,
                from: Place {
                    pos: self.s.point(id),
                    face,
                },
                along: Some(self.s.key((face, side))),
            });
            if side == back.0 {
                return true;
            }
            whole[side] = true;
        }
    }

    /// The polygons wholly under the strip: spread out from the seam and
    /// from the parts cut off.
    fn under_strip(
        &self,
        loops: &[(Vec<Rung>, bool)],
        kept: &BTreeMap<usize, Left>,
    ) -> Outcome<BTreeSet<usize>> {
        let s = self.s;
        let mut gone = BTreeSet::new();
        let mut todo: Vec<usize> = Vec::new();
        let mut reach = |f: usize, side: Side, todo: &mut Vec<usize>| match kept.get(&f) {
            // It must have lost this side too.
            Some(left) if left.whole[side.1] || left.crossed[side.1] => {
                let corners = left.pieces.iter().flat_map(|p| &p.corners);
                Err(Trouble::TooClose(corners.map(|c| c.id).collect()))
            }
            Some(_) => Ok(()),
            None => {
                if gone.insert(f) {
                    todo.push(f);
                }
                Ok(())
            }
        };
        for r in loops.iter().flat_map(|l| &l.0) {
            for f in [r.before, r.after] {
                if !kept.contains_key(&f) {
                    reach(f, (f, 0), &mut todo)?;
                }
            }
        }
        for (&f, left) in kept {
            for i in (0..s.len(f)).filter(|&i| !left.whole[i] && !left.crossed[i]) {
                if !s.is_seam((f, i))
                    && let Some(mate) = s.mate((f, i))
                {
                    reach(mate.0, mate, &mut todo)?;
                }
            }
        }
        while let Some(f) = todo.pop() {
            for i in 0..s.len(f) {
                if !s.is_seam((f, i))
                    && let Some(mate) = s.mate((f, i))
                {
                    reach(mate.0, mate, &mut todo)?;
                }
            }
        }
        Ok(gone)
    }

    /// Move the end of each cut edge to the strip's nearest corner, where
    /// that leaves the polygons beside it sound. Gives the corners taken.
    fn join_ends(&self, kept: &mut BTreeMap<usize, Left>, reach: f64) -> HashMap<u32, u32> {
        let mut merged = HashMap::new();
        for gap in &self.gaps {
            let n = gap.crossed.len();
            let (a, b) = (gap.from.end.pos, gap.to.end.pos);
            let near_a = |x: &Crossed| x.pos.distance(a) <= x.pos.distance(b);
            let split = gap.crossed.iter().take_while(|x| near_a(x)).count();
            // From each end inwards, so no corner is passed over.
            let first = (0..split).map(|k| (k, true));
            let last = (split..n).rev().map(|k| (k, false));
            let mut open = [true, true];
            for (k, to_first) in first.chain(last) {
                if !open[usize::from(to_first)] {
                    continue;
                }
                let x = &gap.crossed[k];
                let (id, pos, face) = if to_first {
                    (gap.tips.0, a, gap.from.end.after)
                } else {
                    (gap.tips.1, b, gap.to.end.before)
                };
                let flat = self.s.normal(x.before).dot(self.s.normal(x.after)) >= FLAT;
                let from = Place {
                    pos,
                    face: face.unwrap_or(x.before),
                };
                let near = flat || x.pos.distance(pos) <= reach;
                if near && self.replace(kept, x, id, from) {
                    merged.insert(x.id, id);
                } else {
                    open[usize::from(to_first)] = false;
                }
            }
        }
        merged
    }

    /// Put point `id` in place of a crossing in both polygons beside it, if
    /// neither folds.
    fn replace(&self, kept: &mut BTreeMap<usize, Left>, x: &Crossed, id: u32, from: Place) -> bool {
        let mut changed = Vec::new();
        for face in [x.before, x.after] {
            let Some(left) = kept.get(&face) else {
                return false;
            };
            let found = (left.pieces.iter().enumerate())
                .find_map(|(p, piece)| Some((p, piece.corners.iter().position(|c| c.id == x.id)?)));
            let Some((p, k)) = found else {
                continue;
            };
            let mut corners = left.pieces[p].corners.clone();
            corners[k].id = id;
            corners[k].from = from;
            without_repeats(&mut corners);
            let piece = Piece { face, corners };
            if piece.corners.len() > 2 && (repeats(&piece) || folded(self.s, &piece)) {
                return false;
            }
            changed.push((face, p, piece));
        }
        for (face, p, piece) in changed {
            if let Some(left) = kept.get_mut(&face) {
                left.pieces[p] = piece;
            }
        }
        true
    }

    /// The strip's polygons: `rows` of them between each two cross lines.
    fn strip(&mut self, merged: &HashMap<u32, u32>, rows: u32) -> Vec<Piece> {
        let gaps = std::mem::take(&mut self.gaps);
        let mut lines: HashMap<(u32, u32), Vec<Across>> = HashMap::new();
        for gap in &gaps {
            for (rung, tip) in [(&gap.from, gap.tips.0), (&gap.to, gap.tips.1)] {
                let key = (self.seam_ids[rung.seam], tip);
                lines
                    .entry(key)
                    .or_insert_with(|| self.across(gap.way, rung, key, rows));
            }
        }
        let mut out = Vec::with_capacity(gaps.len() * rows as usize);
        for gap in &gaps {
            let (from, to) = (&gap.from, &gap.to);
            let (a, b) = (self.seam_ids[from.seam], self.seam_ids[to.seam]);
            let (near, far) = (&lines[&(a, gap.tips.0)], &lines[&(b, gap.tips.1)]);
            // With a strip on one side only, the polygon on the other side
            // still has this edge.
            let own = a < self.base && b < self.base;
            let seam = own.then(|| edge_key(a, b));
            for row in 0..rows as usize {
                let last = row + 1 == rows as usize;
                let corner = |at: &Across, from: Place, along| Corner {
                    id: at.id,
                    from,
                    along,
                };
                let (a, b) = (&near[row], &far[row]);
                let (a_out, b_out) = (&near[row + 1], &far[row + 1]);
                let mut corners = vec![
                    corner(a, a.after, seam.filter(|_| row == 0)),
                    corner(b, b.before, to.line),
                    corner(b_out, b_out.before, None),
                ];
                let crossed = gap.crossed.iter().rev().filter(|_| last);
                for x in crossed.filter(|x| !merged.contains_key(&x.id)) {
                    corners.push(Corner {
                        id: x.id,
                        from: Place {
                            pos: x.pos,
                            face: x.before,
                        },
                        along: None,
                    });
                }
                corners.push(corner(a_out, a_out.after, from.line));
                without_repeats(&mut corners);
                if corners.len() > 2 {
                    let face = a.after.face;
                    out.push(Piece { face, corners });
                }
            }
        }
        self.gaps = gaps;
        out
    }

    /// Where the rows meet a cross line, from the seam to the strip's edge.
    fn across(&mut self, way: usize, r: &Rung, ends: (u32, u32), rows: u32) -> Vec<Across> {
        let start = self.pos(ends.0);
        let place = |pos, face| Place { pos, face };
        let mut out = vec![Across {
            id: ends.0,
            before: place(start, r.before),
            after: place(start, r.after),
        }];
        for row in 1..rows {
            let (before, after) = r.part_way(self.s, start, f64::from(row) / f64::from(rows));
            let id = self.add(before.pos);
            self.tips.push((id, (way, r.stop)));
            out.push(Across { id, before, after });
        }
        out.push(Across {
            id: ends.1,
            before: place(r.end.pos, r.end.before.unwrap_or(r.before)),
            after: place(r.end.pos, r.end.after.unwrap_or(r.after)),
        });
        out
    }
}

/// A place on a cross line, as the polygons before and after it have it.
struct Across {
    id: u32,
    before: Place,
    after: Place,
}

/// Drops corners that repeat the one after them.
fn without_repeats(corners: &mut Vec<Corner>) {
    let n = corners.len();
    let keep: Vec<bool> = (0..n)
        .map(|k| corners[k].id != corners[(k + 1) % n].id)
        .collect();
    let mut k = 0;
    corners.retain(|_| {
        k += 1;
        keep[k - 1]
    });
}

fn repeats(piece: &Piece) -> bool {
    let mut ids: Vec<u32> = piece.corners.iter().map(|c| c.id).collect();
    ids.sort_unstable();
    ids.windows(2).any(|w| w[0] == w[1])
}

/// Whether a polygon turned over, lost its area or crosses itself, seen
/// square on to the old polygon it is part of.
fn folded(s: &Surface<'_>, piece: &Piece) -> bool {
    fold(s, piece).is_some()
}

/// The points where a folded polygon crosses itself, or all of them when it
/// turned over or has no area left.
fn fold(s: &Surface<'_>, piece: &Piece) -> Option<Vec<u32>> {
    let all = || Some(piece.corners.iter().map(|c| c.id).collect());
    let Some(flat) = s.flat(piece.face) else {
        return all();
    };
    let ring: Vec<DVec2> = (piece.corners.iter())
        .map(|c| flat.flat(c.from.pos))
        .collect();
    let n = ring.len();
    let size: f64 = (0..n).map(|i| ring[i].distance(ring[(i + 1) % n])).sum();
    if signed_area(&ring) <= NO_AREA * size * size {
        return all();
    }
    // Only sides that are new can cross.
    let mut crossed = Vec::new();
    for i in 0..n {
        let own = |c: &Corner| s.mesh.faces[piece.face].vertices.contains(&c.id);
        if own(&piece.corners[i]) && own(&piece.corners[(i + 1) % n]) {
            continue;
        }
        for j in 0..n {
            let apart = (j + n - i) % n;
            let at = [i, (i + 1) % n, j, (j + 1) % n];
            if apart > 1 && apart < n - 1 && crosses(at.map(|k| ring[k]), size) {
                crossed.extend(at.map(|k| piece.corners[k].id));
            }
        }
    }
    (!crossed.is_empty()).then_some(crossed)
}

/// Whether line a-b crosses line c-d. Touching within rounding isn't
/// crossing: `size` is that of the polygon they are in.
fn crosses([a, b, c, d]: [DVec2; 4], size: f64) -> bool {
    let side = |p: DVec2, q: DVec2, r: DVec2| {
        let off = (q - p).perp_dot(r - p);
        if off.abs() <= TOUCHING * size * p.distance(q) {
            0.
        } else {
            off
        }
    };
    let (u, v) = (side(a, b, c), side(a, b, d));
    let (w, x) = (side(c, d, a), side(c, d, b));
    u * v < 0. && w * x < 0.
}
