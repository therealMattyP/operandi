//! The strip's cross lines: from each seam point out over the surface to
//! the strip's outer edge, square to the seam and as long as the strip is
//! wide.
use super::seam::{Fan, Loop, Seam, Stop, StopAt, fan};
use super::surface::{LOST, Place, Side, Stop as Ended, Surface, on_segment};
use crate::Result;
use glam::{DQuat, DVec3};
use std::collections::HashSet;
use std::f64::consts::{FRAC_PI_2, SQRT_2};

/// A line the strip may not cross holds it at this share of the way there.
const HOLD: f64 = 0.9;
/// In a narrow corner the strip's own corner goes no further out than this
/// many widths.
const LONGEST_MITRE: f64 = 3.;
/// A place on an edge is kept this share of the strip's width (or of a
/// shorter edge) away from its ends.
const OFF_END: f64 = 0.05;
/// A sharp edge bending more than this at a point is not followed past it.
const FOLLOW_DEGREES: f64 = 60.;
/// A cross line's end may be this much nearer another part of the seam than
/// its own point: curves and rounding.
const NEARER: f64 = 0.97;
/// Lengths tried when looking for how long a corner's cross line has to be.
const ROOM_STEPS: usize = 12;
/// A corner of the strip may be this share of its width from the seam.
const LEAST_ROOM: f64 = 0.5;
/// Where the seam all but turns back on itself, the strip goes round the
/// point no further out than it is wide.
const TURNS_BACK_DEGREES: f64 = 170.;

/// Where a cross line ends.
#[derive(Clone, Copy, Debug)]
pub(super) struct End {
    pub(super) pos: DVec3,
    /// The polygon the strip's edge arrives in and the one it goes on in;
    /// `None` past the mesh's border.
    pub(super) before: Option<usize>,
    pub(super) after: Option<usize>,
    /// On a line the strip may not cross: that line's side in `before` and
    /// in `after`, and the share of the way along each.
    pub(super) on_before: Option<(Side, f64)>,
    pub(super) on_after: Option<(Side, f64)>,
}

impl End {
    fn inside(at: Place) -> Self {
        Self {
            pos: at.pos,
            before: Some(at.face),
            after: Some(at.face),
            on_before: None,
            on_after: None,
        }
    }
    pub(super) fn on_line(&self) -> bool {
        self.on_before.is_some() || self.on_after.is_some()
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Rung {
    /// The new seam point it starts at.
    pub(super) seam: usize,
    /// Which stop of the loop that is.
    pub(super) stop: usize,
    /// The polygons beside the seam point, before and after it.
    pub(super) before: usize,
    pub(super) after: usize,
    pub(super) end: End,
    /// The strip corner at that end; cross lines that gave way share one.
    pub(super) tip: usize,
    /// On a line the strip may not cross: the edge of it at the seam.
    pub(super) line: Option<(u32, u32)>,
    /// That line's sides left and right of it, and how far along it the
    /// strip goes.
    follows: Option<(Option<Side>, Option<Side>, f64)>,
    /// How far from the seam its end has to be.
    pub(super) need: f64,
}

/// Times the strip is narrowed to the room there is before giving up.
const NARROWINGS: usize = 6;
/// Halvings when measuring how much room there is.
const ROOM_HALVINGS: usize = 12;
/// The corner of the strip in a wedge may be this share of its width from the
/// seam.
const CORNER_ROOM: f64 = 0.8;
/// How much of the room between two parts of the seam their strips take.
const SHARE_OF_ROOM: f64 = 0.9;
/// A strip that has to be narrower than this share of its width somewhere
/// is refused.
pub(super) const NARROWEST: f64 = 0.1;
/// The strip changes width by no more than this for each metre along it.
const EASE: f64 = 0.5;

/// There is no room for a strip here at all.
pub(super) struct TooClose;

/// The cross lines of one loop, in order. Those that would run into each
/// other on the inside of a bend are joined; where the strip meets another
/// part of the seam, `widths` (one for each stop) come down to the room
/// there is.
pub(super) fn rungs(
    s: &Surface<'_>,
    seam: &Seam,
    way: &Loop,
    width: f64,
    widths: &mut [f64],
) -> Result<std::result::Result<Vec<Rung>, TooClose>> {
    for _ in 0..NARROWINGS {
        let lines = cross_lines(s, seam, way, widths)?;
        let crowded = match join_crowded(s, seam, way, lines, width) {
            Ok(rungs) => return Ok(Ok(rungs)),
            Err(crowded) => crowded,
        };
        for k in crowded {
            widths[k] = SHARE_OF_ROOM * room(s, seam, way, k, widths[k])?;
            if widths[k] < width * NARROWEST {
                return Ok(Err(TooClose));
            }
        }
        ease(seam, way, widths);
    }
    Ok(Err(TooClose))
}

/// The cross lines of one loop with the strip as wide as `widths` says at
/// each stop.
fn cross_lines(s: &Surface<'_>, seam: &Seam, way: &Loop, widths: &[f64]) -> Result<Vec<Rung>> {
    let mut out = Vec::new();
    for (k, &width) in widths.iter().enumerate() {
        out.extend(at_stop(s, seam, way, k, width)?);
    }
    for (k, rung) in out.iter_mut().enumerate() {
        rung.tip = k;
    }
    Ok(out)
}

/// The cross lines at stop `k` of a loop.
fn at_stop(s: &Surface<'_>, seam: &Seam, way: &Loop, k: usize, width: f64) -> Result<Vec<Rung>> {
    let stop = &way.stops[k];
    let mut out = match stop.at {
        StopAt::Point { face, corner } => at_point(s, way, k, stop, &fan(s, face, corner), width)?,
        StopAt::Along { side } => {
            let along = direction(seam, way, k);
            let pos = seam.points[stop.id].pos;
            let start = Place { pos, face: side.0 };
            let out_of_seam = s.normal(side.0).cross(along);
            let (end, need) = held(s, start, out_of_seam, width, &[side.1])?;
            vec![Rung {
                seam: stop.id,
                stop: k,
                before: side.0,
                after: side.0,
                end: End::inside(end),
                tip: 0,
                line: None,
                follows: None,
                need,
            }]
        }
    };
    for rung in &mut out {
        rung.stop = k;
    }
    Ok(out)
}

/// How wide the strip can be at stop `k`, up to `width`, before its edge is
/// nearer another part of the seam than this one.
fn room(s: &Surface<'_>, seam: &Seam, way: &Loop, k: usize, width: f64) -> Result<f64> {
    let (mut fits, mut too_wide) = (0., width);
    for _ in 0..ROOM_HALVINGS {
        let middle = (fits + too_wide) / 2.;
        let clear = (at_stop(s, seam, way, k, middle)?.iter())
            .all(|r| nearest_seam(s, &r.end, r.need) >= NEARER * r.need);
        if clear {
            fits = middle;
        } else {
            too_wide = middle;
        }
    }
    Ok(fits)
}

/// Lets the strip get narrower and wider again gently along the seam.
pub(super) fn ease(seam: &Seam, way: &Loop, widths: &mut [f64]) {
    let n = widths.len();
    let pos = |k: usize| seam.points[way.stops[k % n].id].pos;
    // Twice round, so a closed loop's end reaches its start.
    let steps = if way.closed { 2 * n } else { n - 1 };
    for k in 0..steps {
        let most = widths[k % n] + EASE * pos(k).distance(pos(k + 1));
        widths[(k + 1) % n] = widths[(k + 1) % n].min(most);
    }
    for k in (0..steps).rev() {
        let most = widths[(k + 1) % n] + EASE * pos(k).distance(pos(k + 1));
        widths[k % n] = widths[k % n].min(most);
    }
}

/// The way the loop runs at a stop: from the stop before to the one after.
fn direction(seam: &Seam, way: &Loop, k: usize) -> DVec3 {
    let n = way.stops.len();
    let at = |k: usize| seam.points[way.stops[k % n].id].pos;
    (at(k + 1) - at(k + n - 1)).normalize_or_zero()
}

/// A line of `length` over the surface, held back where one the strip may
/// not cross is nearer. Gives its end and its length.
fn held(
    s: &Surface<'_>,
    start: Place,
    d: DVec3,
    length: f64,
    skip: &[usize],
) -> Result<(Place, f64)> {
    let (end, gone, ended) = s.trace(start, d, length, skip);
    match ended {
        Ended::Reached => Ok((end, length)),
        Ended::Lost => Err(LOST.into()),
        Ended::Kept => {
            let (end, gone, ended) = s.trace(start, d, HOLD * gone, skip);
            if ended == Ended::Reached && gone > 0. {
                Ok((end, gone))
            } else {
                Err(LOST.into())
            }
        }
    }
}

/// How far out the strip's corner goes when its cross line leaves the seam
/// at `angle`, so the strip stays `width` wide beside it.
fn mitre(angle: f64, width: f64) -> f64 {
    if angle > TURNS_BACK_DEGREES.to_radians() {
        return width;
    }
    width / angle.sin().max(1. / LONGEST_MITRE)
}
/// How far from the seam's line the end of such a cross line is.
fn off_seam(angle: f64, length: f64) -> f64 {
    if angle <= FRAC_PI_2 {
        length * angle.sin()
    } else {
        length
    }
}

/// The cross lines at one of the mesh's own points: one along each line the
/// strip may not cross, or one between the seam's two edges.
fn at_point(
    s: &Surface<'_>,
    way: &Loop,
    k: usize,
    stop: &Stop,
    fan: &Fan,
    width: f64,
) -> Result<Vec<Rung>> {
    let (first, last) = (fan.steps[0], fan.steps[fan.steps.len() - 1]);
    let mut lines: Vec<(Option<Side>, Option<Side>, f64)> = Vec::new();
    if !way.closed && k == 0 {
        let (f, c) = (first.0, first.1);
        lines.push((None, Some((f, (c + s.len(f) - 1) % s.len(f))), 0.));
    }
    let mut angle = 0.;
    for (j, &(f, c, here)) in fan.steps.iter().enumerate() {
        angle += here;
        let side = (f, c);
        let is_last = j + 1 == fan.steps.len();
        if is_last && fan.next.is_none() {
            lines.push((Some(side), None, angle));
        } else if !is_last && s.is_kept(side) {
            lines.push((Some(side), s.mate(side), angle));
        }
    }
    let rung = |before, after, end, need| Rung {
        seam: stop.id,
        stop: k,
        before,
        after,
        end,
        tip: 0,
        line: None,
        follows: None,
        need,
    };
    if lines.is_empty() && fan.next.is_some_and(|next| turns_round(s, first, next)) {
        // The seam ends here: the strip goes round it with two corners.
        let corner = |share: f64| between(s, fan, fan.angle * share, width * SQRT_2);
        let (left, right) = (corner(3. / 8.)?, corner(5. / 8.)?);
        return Ok(vec![
            rung(first.0, left.face, End::inside(left.end), width),
            rung(right.face, last.0, End::inside(right.end), width),
        ]);
    }
    if lines.is_empty() {
        let (end, need) = corner_with_room(s, fan, width)?;
        return Ok(vec![rung(first.0, last.0, End::inside(end), need)]);
    }
    let count = lines.len();
    let mut out = Vec::with_capacity(count);
    for (j, &(before, after, angle)) in lines.iter().enumerate() {
        // Its angles to the seam edges next to it, if they are next to it.
        let mut angles = Vec::new();
        if j == 0 && before.is_some() {
            angles.push(angle);
        }
        if j + 1 == count && after.is_some() {
            angles.push(fan.angle - angle);
        }
        let length = if angles.is_empty() {
            width
        } else {
            angles.iter().map(|&a| mitre(a, width)).sum::<f64>() / angles.len() as f64
        };
        let (end, length) = along_line(s, before, after, length);
        let need = (angles.iter().map(|&a| off_seam(a, length))).fold(length, f64::min);
        let sides = (
            before.filter(|_| j > 0).map_or(first.0, |b| b.0),
            after.filter(|_| j + 1 < count).map_or(last.0, |a| a.0),
        );
        out.push(Rung {
            line: before.or(after).map(|side| s.key(side)),
            follows: Some((before, after, length)),
            ..rung(sides.0, sides.1, end, need.min(width))
        });
    }
    Ok(out)
}

/// Whether the seam comes to an end at a point: the loop arriving through
/// the side before polygon corner `first` goes back along the same edge.
fn turns_round(s: &Surface<'_>, (f, c, _): (usize, usize, f64), next: Side) -> bool {
    s.key((f, (c + s.len(f) - 1) % s.len(f))) == s.key(next)
}

/// The cross line at a corner of the seam. Where the seam curls towards its
/// end, it is as long as gives that end the most room.
fn corner_with_room(s: &Surface<'_>, fan: &Fan, width: f64) -> Result<(Place, f64)> {
    let half = fan.angle / 2.;
    let first = mitre(half, width);
    let Between { end, length, .. } = between(s, fan, half, first)?;
    let need = off_seam(half, length).min(width);
    let room = |end: Place| nearest_seam(s, &End::inside(end), need);
    if room(end) >= NEARER * need {
        return Ok((end, need));
    }
    let mut best = (room(end), end);
    for k in 1..=ROOM_STEPS {
        let share = k as f64 / ROOM_STEPS as f64;
        let longer = first + (LONGEST_MITRE * width - first) * share;
        let end = between(s, fan, half, longer)?.end;
        let has = room(end);
        if has > best.0 {
            best = (has, end);
        }
        if has >= NEARER * need {
            break;
        }
    }
    // With hardly any, it is crowded like the lines beside it.
    if best.0 < need * LEAST_ROOM {
        return Ok((end, need));
    }
    Ok((best.1, best.0))
}

/// A cross line out of a corner of the seam: its end, how long it got and
/// the polygon it sets out in.
struct Between {
    end: Place,
    length: f64,
    face: usize,
}

/// The cross line of `length` that leaves the seam at `angle` from the edge
/// the loop arrives along.
fn between(s: &Surface<'_>, fan: &Fan, angle: f64, length: f64) -> Result<Between> {
    let mut left = angle;
    let last = fan.steps.len() - 1;
    for (j, &(face, corner, here)) in fan.steps.iter().enumerate() {
        if left > here && j < last {
            left -= here;
            continue;
        }
        let n = s.len(face);
        let before = (corner + n - 1) % n;
        let (from, at) = s.ends((face, before));
        let back = (s.point(from) - s.point(at)).normalize_or_zero();
        let d = DQuat::from_axis_angle(s.normal(face), -left) * back;
        let start = Place {
            pos: s.point(at),
            face,
        };
        let (end, length) = held(s, start, d, length, &[before, corner])?;
        return Ok(Between { end, length, face });
    }
    Err(LOST.into())
}

/// The place `length` along a line the strip may not cross, which starts at
/// the seam as side `left` of one polygon and `right` of the other. The
/// line is followed round gentle bends; where it ends or branches first,
/// the place is held back. Gives the place and how far along it is.
fn along_line(s: &Surface<'_>, left: Option<Side>, right: Option<Side>, length: f64) -> (End, f64) {
    let mut want = length;
    loop {
        match walk_line(s, left, right, want, OFF_END) {
            Ok(end) => return (end, want),
            // Ended at this length: hold back from it.
            Err(whole) => want = HOLD * whole,
        }
    }
}

fn walk_line(
    s: &Surface<'_>,
    mut left: Option<Side>,
    mut right: Option<Side>,
    length: f64,
    off_end: f64,
) -> std::result::Result<End, f64> {
    let mut gone = 0.;
    let mut passed = HashSet::new();
    loop {
        // Out from the seam: the left polygon has the edge this way round,
        // the right one the other.
        let (from, to) = match (left, right) {
            (Some(l), _) => s.ends(l),
            (None, Some(r)) => {
                let (to, from) = s.ends(r);
                (from, to)
            }
            (None, None) => return Err(gone),
        };
        let (a, b) = (s.point(from), s.point(to));
        let edge = a.distance(b);
        let off = off_end * edge.min(length);
        if gone + edge - off >= length {
            // The first point is the seam's own, with nothing to keep off.
            let least = if gone > 0. { off } else { 0. };
            let share = (length - gone).max(least) / edge;
            return Ok(End {
                pos: a.lerp(b, share),
                before: left.map(|l| l.0),
                after: right.map(|r| r.0),
                on_before: left.map(|l| (l, share)),
                on_after: right.map(|r| (r, 1. - share)),
            });
        }
        gone += edge;
        passed.insert(from);
        let on = next_on_line(s, from, to).filter(|_| !passed.contains(&to));
        let Some(next) = on else {
            return Err(gone);
        };
        (left, right) = next;
    }
}

impl Rung {
    /// The place `share` of the way out along the cross line, as the
    /// polygons before and after it have it.
    pub(super) fn part_way(&self, s: &Surface<'_>, start: DVec3, share: f64) -> (Place, Place) {
        if let Some((left, right, length)) = self.follows.filter(|_| self.end.on_line())
            && let Ok(end) = walk_line(s, left, right, length * share, 0.)
        {
            let on = |face: Option<usize>, other| Place {
                pos: end.pos,
                face: face.unwrap_or(other),
            };
            return (on(end.before, self.before), on(end.after, self.after));
        }
        let near = [
            self.end.before,
            self.end.after,
            Some(self.before),
            Some(self.after),
        ];
        let reach = start.distance(self.end.pos);
        let at = s.nearest(near, start.lerp(self.end.pos, share), reach);
        (at, at)
    }
}

/// The one line the strip may not cross that goes on from `at`, coming from
/// `from`: its sides in the polygons left and right of it.
#[allow(clippy::type_complexity)]
fn next_on_line(s: &Surface<'_>, from: u32, at: u32) -> Option<(Option<Side>, Option<Side>)> {
    let mut found: Vec<(u32, Option<Side>, Option<Side>)> = Vec::new();
    for &f in s.around.of(at) {
        let f = f as usize;
        if s.mesh.is_polyline(f) {
            continue;
        }
        let n = s.len(f);
        for c in (0..n).filter(|&c| s.mesh.faces[f].vertices[c] == at) {
            let (out, back) = ((f, c), (f, (c + n - 1) % n));
            for (side, other, leaving) in
                [(out, s.ends(out).1, true), (back, s.ends(back).0, false)]
            {
                if s.is_seam(side) {
                    return None;
                }
                if other == from || !s.is_kept(side) {
                    continue;
                }
                let k = found.iter().position(|e| e.0 == other).unwrap_or_else(|| {
                    found.push((other, None, None));
                    found.len() - 1
                });
                if leaving {
                    found[k].1 = Some(side);
                } else {
                    found[k].2 = Some(side);
                }
            }
        }
    }
    let [(to, left, right)] = found[..] else {
        return None;
    };
    let (a, b) = (s.point(at) - s.point(from), s.point(to) - s.point(at));
    let bend = a.normalize_or_zero().dot(b.normalize_or_zero());
    (bend > FOLLOW_DEGREES.to_radians().cos()).then_some((left, right))
}

/// How near the end of a cross line is to any part of the seam on its own
/// stretch of surface, looking no further than `reach`.
fn nearest_seam(s: &Surface<'_>, end: &End, reach: f64) -> f64 {
    let mut nearest = reach;
    let mut seen: HashSet<usize> = HashSet::new();
    let mut todo: Vec<usize> = end.before.into_iter().chain(end.after).collect();
    while let Some(face) = todo.pop() {
        if !seen.insert(face) {
            continue;
        }
        for i in 0..s.len(face) {
            let side = (face, i);
            let (a, b) = s.ends(side);
            let off = on_segment(end.pos, s.point(a), s.point(b)).distance(end.pos);
            if off >= reach {
                continue;
            }
            if s.is_seam(side) {
                nearest = nearest.min(off);
            } else if !s.is_kept(side)
                && let Some(mate) = s.mate(side)
            {
                todo.push(mate.0);
            }
        }
    }
    nearest
}

/// On the inside of a bend tighter than the strip is wide, cross lines run
/// into each other: those give way to the nearest one that has room, so the
/// strip's edge has one corner there. Where there is no such place it gives
/// the stops the strip is too wide at.
fn join_crowded(
    s: &Surface<'_>,
    seam: &Seam,
    way: &Loop,
    mut rungs: Vec<Rung>,
    width: f64,
) -> std::result::Result<Vec<Rung>, Vec<usize>> {
    let n = rungs.len();
    let crowded: Vec<bool> = rungs
        .iter()
        .map(|r| nearest_seam(s, &r.end, r.need) < NEARER * r.need)
        .collect();
    let Some(first) = crowded.iter().position(|c| !c) else {
        return Err((0..way.stops.len()).collect());
    };
    let mut stuck: Vec<usize> = Vec::new();
    // The two ends of the strip's edge must all but meet for the cross
    // lines between them to go.
    let meet = 1.5 * seam.spacing.min(width).max(width / 2.);
    let mut k = first;
    while k < first + n {
        let from = k;
        k += 1;
        while k < first + n && crowded[k % n] {
            k += 1;
        }
        if k == from + 1 {
            continue;
        }
        let (first, last) = (rungs[from % n], rungs[k % n]);
        let (a, b) = (first.end, last.end);
        let wraps = k >= n && from < n;
        if wraps && !way.closed {
            stuck.extend((from + 1..k).map(|j| rungs[j % n].stop));
            continue;
        }
        // A cross line on a line the strip may not cross stays on it.
        let free = (from + 1..k).all(|j| !rungs[j % n].end.on_line());
        if free
            && a.pos.distance(b.pos) > meet
            && let Some(at) = corner_between(s, seam, way, &first, &last)
        {
            for j in from + 1..k {
                rungs[j % n].end = End::inside(at);
                rungs[j % n].tip = first.tip + n;
            }
            continue;
        }
        if a.pos.distance(b.pos) > meet {
            stuck.extend((from + 1..k).map(|j| rungs[j % n].stop));
            continue;
        }
        for j in from + 1..k {
            // On this side of a line the strip may not cross.
            let (tip, pos, face) = if 2 * j <= from + k {
                (first.tip, a.pos, a.after)
            } else {
                (last.tip, b.pos, b.before)
            };
            let Some(face) = face.filter(|_| !rungs[j % n].end.on_line()) else {
                stuck.push(rungs[j % n].stop);
                continue;
            };
            rungs[j % n].end = End::inside(Place { pos, face });
            rungs[j % n].tip = tip;
        }
    }
    if stuck.is_empty() {
        uncross(seam, &mut rungs, way.closed, width);
        return Ok(rungs);
    }
    stuck.sort_unstable();
    stuck.dedup();
    Err(stuck)
}

/// Two cross lines a hair apart on a sharp corner cross just before their
/// ends: those share one end.
fn uncross(seam: &Seam, rungs: &mut [Rung], closed: bool, width: f64) {
    let n = rungs.len();
    for k in 0..if closed { n } else { n - 1 } {
        let (a, b) = (rungs[k], rungs[(k + 1) % n]);
        if a.tip == b.tip || a.end.on_line() || b.end.on_line() {
            continue;
        }
        let along = seam.points[b.seam].pos - seam.points[a.seam].pos;
        let ends = b.end.pos - a.end.pos;
        if ends.dot(along) < 0. && ends.length() < width / 2. {
            for rung in rungs.iter_mut().filter(|r| r.tip == b.tip) {
                (rung.end, rung.tip) = (a.end, a.tip);
            }
        }
    }
}

/// The corner the strip's edge has between two cross lines, where the lines
/// beside the seam that run on from their ends meet: the point of a wedge
/// the strip fills. `None` where that isn't as far from the seam as they are.
fn corner_between(
    s: &Surface<'_>,
    seam: &Seam,
    way: &Loop,
    first: &Rung,
    last: &Rung,
) -> Option<Place> {
    let n = way.stops.len();
    let at = |k: usize| seam.points[way.stops[k % n].id].pos;
    let face = first.end.after?;
    let (from, to) = (first.end.pos, last.end.pos);
    let up = s.normal(face);
    // The way on from the first, and the way back from the last.
    let on = at(first.stop + 1) - at(first.stop);
    let back = at(last.stop + n - 1) - at(last.stop);
    let turn = up.dot(on.cross(back));
    let far = up.dot((to - from).cross(back)) / turn;
    let near = up.dot((to - from).cross(on)) / turn;
    if !(far.is_finite() && far >= 0. && near >= 0.) {
        return None;
    }
    let length = far * on.length();
    let start = Place { pos: from, face };
    let (end, _, ended) = s.trace(start, on, length, &[]);
    let need = first.need.min(last.need);
    let clear = nearest_seam(s, &End::inside(end), need) >= CORNER_ROOM * need;
    (ended == Ended::Reached && clear).then_some(end)
}
