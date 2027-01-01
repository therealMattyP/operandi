//! UVs for the Screw op (`meshop_screw.rs`): every part is cut into
//! charts the way a turned part is unwrapped by hand, laid out at one
//! texel density and packed into the 0–1 square without overlaps.
//!
//! The builders tag each polygon with a chart group and may give each
//! corner a length along the profile (its `uvs` entry's second value).
//! Here, per group, polygons are sorted into discs (facing up or down,
//! projected from above or below) and strips (unrolled around the axis:
//! u = angle × the strip's mean radius, v = the profile length). The
//! strip seam is at angle 0. Charts are the connected pieces of each
//! class; they keep their real size relative to each other.
use crate::screw_parts::Part;
use std::collections::HashMap;
use std::f64::consts::PI;

/// Chart groups: polygons only share a chart within one group.
pub const CHART_THREAD: u16 = 1;
pub const CHART_SHANK: u16 = 2;
pub const CHART_HEAD: u16 = 3;
pub const CHART_MARK: u16 = 4;
pub const CHART_CAP: u16 = 5;
pub const CHART_NUT: u16 = 6;
pub const CHART_INNER: u16 = 7;
pub const CHART_WASHER: u16 = 8;
pub const CHART_INSERT: u16 = 9;
/// Swept and pulled-out surfaces (an eye bolt's ring, wings, prongs):
/// the builder gives each corner its unrolled coordinates in metres.
pub const CHART_SWEPT: u16 = 10;

/// A polygon whose normal is steeper than this (|n·y|) is a disc.
const DISC_SLOPE: f64 = 0.6;
/// Space between charts, as a share of the packed square.
const PADDING: f64 = 0.006;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Class {
    Strip,
    DiscUp,
    DiscDown,
    /// A marking's side wall, projected on its own plane: the walls of
    /// raised letters overlap in any shared projection.
    Wall,
    /// Coordinates the builder gave (`Part::push_poly_uv`).
    Given,
}

/// How a group's polygons are sorted.
fn policy(group: u16) -> Option<Class> {
    match group {
        CHART_THREAD | CHART_SHANK | CHART_INNER => Some(Class::Strip),
        CHART_SWEPT => Some(Class::Given),
        _ => None,
    }
}

fn poly_normal(points: &[[f64; 3]], poly: &[u32]) -> [f64; 3] {
    let mut n = [0.; 3];
    for i in 0..poly.len() {
        let a = points[poly[i] as usize];
        let b = points[poly[(i + 1) % poly.len()] as usize];
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if l > 0. { n.map(|c| c / l) } else { n }
}

fn classify(part: &Part, i: usize) -> Class {
    if let Some(c) = policy(part.chart[i]) {
        return c;
    }
    let n = poly_normal(&part.points, &part.polys[i]);
    if part.chart[i] == CHART_MARK {
        return if n[1] >= DISC_SLOPE {
            Class::DiscUp
        } else {
            Class::Wall
        };
    }
    if n[1] >= DISC_SLOPE {
        Class::DiscUp
    } else if n[1] <= -DISC_SLOPE {
        Class::DiscDown
    } else {
        Class::Strip
    }
}

/// The corner's profile length, or its height when the builder gave none.
fn corner_s(part: &Part, i: usize, c: usize) -> f64 {
    match part.poly_uvs[i][c] {
        Some(t) => part.uvs[t as usize][1],
        None => part.points[part.polys[i][c] as usize][1],
    }
}

/// The corners' angles around the axis, unrolled so a polygon across the
/// seam runs past 2π instead of jumping back to 0.
fn corner_angles(part: &Part, i: usize) -> Vec<f64> {
    let poly = &part.polys[i];
    let raw: Vec<Option<f64>> = poly
        .iter()
        .map(|&v| {
            let p = part.points[v as usize];
            (p[0].hypot(p[2]) > 1e-12).then(|| (-p[2]).atan2(p[0]).rem_euclid(2. * PI))
        })
        .collect();
    let known: Vec<f64> = raw.iter().flatten().copied().collect();
    if known.is_empty() {
        return vec![0.; poly.len()];
    }
    let lo = known.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = known.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let wrap = hi - lo > PI;
    let un = |a: f64| if wrap && a < PI { a + 2. * PI } else { a };
    let mean = known.iter().map(|&a| un(a)).sum::<f64>() / known.len() as f64;
    // A point on the axis takes its polygon's mean angle.
    raw.iter().map(|a| a.map_or(mean, un)).collect()
}

struct Dsu(Vec<usize>);
impl Dsu {
    fn find(&mut self, x: usize) -> usize {
        let mut r = x;
        while self.0[r] != r {
            r = self.0[r];
        }
        let mut x = x;
        while self.0[x] != r {
            let next = self.0[x];
            self.0[x] = r;
            x = next;
        }
        r
    }
    fn union(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.0[a] = b;
        }
    }
}

/// A chart corner before scaling: the point and its raw coordinates.
type RawCorner = (u32, [f64; 2]);

fn raw_corners(part: &Part, i: usize, class: Class) -> Vec<RawCorner> {
    let poly = &part.polys[i];
    match class {
        Class::DiscUp | Class::DiscDown => poly
            .iter()
            .map(|&v| {
                let p = part.points[v as usize];
                (v, [p[0], p[2]])
            })
            .collect(),
        Class::Wall => {
            // Axes in the wall's plane: level along it, and up it.
            let n = poly_normal(&part.points, poly);
            let t = [-n[2], 0., n[0]];
            let tl = t[0].hypot(t[2]).max(1e-12);
            let t = t.map(|c| c / tl);
            let u = [
                n[1] * t[2] - n[2] * t[1],
                n[2] * t[0] - n[0] * t[2],
                n[0] * t[1] - n[1] * t[0],
            ];
            let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            poly.iter()
                .map(|&v| {
                    let p = part.points[v as usize];
                    (v, [dot(p, t), dot(p, u)])
                })
                .collect()
        }
        Class::Given => (0..poly.len())
            .map(|c| {
                let uv = part.poly_uvs[i][c].map_or([0., 0.], |t| part.uvs[t as usize]);
                (poly[c], uv)
            })
            .collect(),
        Class::Strip => {
            let ang = corner_angles(part, i);
            (0..poly.len())
                .map(|c| (poly[c], [ang[c], corner_s(part, i, c)]))
                .collect()
        }
    }
}

fn key(group: u16, class: Class, v: u32, uv: [f64; 2]) -> (u16, Class, u32, [u64; 2]) {
    let q = |x: f64| ((x * 1e9).round() + 0.0).to_bits();
    (group, class, v, [q(uv[0]), q(uv[1])])
}

/// Replaces the part's UVs with packed charts.
pub fn unwrap(part: &mut Part) {
    let np = part.polys.len();
    let classes: Vec<Class> = (0..np).map(|i| classify(part, i)).collect();
    let raw: Vec<Vec<RawCorner>> = (0..np).map(|i| raw_corners(part, i, classes[i])).collect();
    // Charts: polygons of one group and class that share a corner with
    // the same raw coordinates.
    let mut dsu = Dsu((0..np).collect());
    let mut first: HashMap<(u16, Class, u32, [u64; 2]), usize> = HashMap::new();
    for i in 0..np {
        for &(v, uv) in &raw[i] {
            let k = key(part.chart[i], classes[i], v, uv);
            match first.get(&k) {
                Some(&o) => dsu.union(i, o),
                None => {
                    first.insert(k, i);
                }
            }
        }
    }
    let mut charts: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..np {
        charts.entry(dsu.find(i)).or_default().push(i);
    }
    let mut charts: Vec<Vec<usize>> = charts.into_values().collect();
    charts.sort_by_key(|c| c[0]);
    let whole: Vec<Chart> = charts
        .iter()
        .map(|polys| lay_out(part, &raw, &classes, polys))
        .collect();
    let area: f64 = whole.iter().map(|c| c.size[0] * c.size[1]).sum();
    let mut laid: Vec<Chart> = Vec::with_capacity(whole.len());
    for chart in whole {
        let class = classes[chart.polys[0]];
        let [w, h] = chart.size;
        // Tall strips (a thread) are cut across their length, and so are
        // long strips and swept charts (a collar's side, an eye's ring)
        // that would set the square's size on their own.
        let big = w.max(h) > BIG_SHARE * area.sqrt();
        let axis = match class {
            Class::Strip if h > TALL * w => Some(1),
            Class::Strip if big && w > LONG_SWEPT * h => Some(0),
            Class::Given if big && w > LONG_SWEPT * h => Some(0),
            Class::Given if big && h > LONG_SWEPT * w => Some(1),
            _ => None,
        };
        match axis {
            Some(axis) => {
                for band in split_long(&raw, &chart, axis) {
                    laid.push(lay_out(part, &raw, &classes, &band));
                }
            }
            None => laid.push(chart),
        }
    }
    let side = pack(&mut laid);
    write_uvs(part, &raw, &laid, side);
}

/// A strip taller than this many times its width (a long thread) is cut
/// into bands across it, so the square fills instead of one tall column.
const TALL: f64 = 1.2;
/// A swept chart longer than this many times its width, and longer than
/// `BIG_SHARE` of the square all charts would fill, is cut too.
const LONG_SWEPT: f64 = 2.5;
const BIG_SHARE: f64 = 0.6;
const MAX_BANDS: f64 = 8.;

/// The chart's polygons in about square bands along `axis` (0 = u,
/// 1 = v), by each polygon's mean coordinate on it.
fn split_long(raw: &[Vec<RawCorner>], chart: &Chart, axis: usize) -> Vec<Vec<usize>> {
    let (long, short) = (chart.size[axis], chart.size[1 - axis]);
    let bands = (long / short.max(1e-12)).sqrt().ceil().clamp(1., MAX_BANDS) as usize;
    let mut out = vec![Vec::new(); bands];
    for &i in &chart.polys {
        let c = &raw[i];
        let mut m = c.iter().map(|x| x.1[axis]).sum::<f64>() / c.len() as f64;
        if axis == 0 {
            m *= chart.u_scale * if chart.mirror { -1. } else { 1. };
        }
        let t = ((m - chart.lo[axis]) / long).clamp(0., 1. - 1e-12);
        out[(t * bands as f64) as usize].push(i);
    }
    out.retain(|b| !b.is_empty());
    out
}

/// One chart in metres: its polygons, scale for u and its placement.
struct Chart {
    polys: Vec<usize>,
    u_scale: f64,
    mirror: bool,
    lo: [f64; 2],
    size: [f64; 2],
    offset: [f64; 2],
}

fn lay_out(part: &Part, raw: &[Vec<RawCorner>], classes: &[Class], polys: &[usize]) -> Chart {
    let class = classes[polys[0]];
    // Strips unroll at their mean radius.
    let u_scale = if class == Class::Strip {
        let (mut sum, mut n) = (0., 0.);
        for &i in polys {
            for &(v, _) in &raw[i] {
                let p = part.points[v as usize];
                sum += p[0].hypot(p[2]);
                n += 1.;
            }
        }
        if n > 0. { (sum / n).max(1e-9) } else { 1. }
    } else {
        1.
    };
    // Mirror charts whose polygons would run clockwise in UV space.
    let mut area = 0.;
    for &i in polys {
        let c = &raw[i];
        for k in 0..c.len() {
            let (a, b) = (c[k].1, c[(k + 1) % c.len()].1);
            area += a[0] * u_scale * b[1] - b[0] * u_scale * a[1];
        }
    }
    let mirror = area < 0.;
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for &i in polys {
        for &(_, uv) in &raw[i] {
            let u = uv[0] * u_scale * if mirror { -1. } else { 1. };
            lo = [lo[0].min(u), lo[1].min(uv[1])];
            hi = [hi[0].max(u), hi[1].max(uv[1])];
        }
    }
    Chart {
        polys: polys.to_vec(),
        u_scale,
        mirror,
        lo,
        size: [hi[0] - lo[0], hi[1] - lo[1]],
        offset: [0., 0.],
    }
}

/// Shelf packing, tallest charts first, in metres, trying a few shelf
/// widths and keeping the one that fills the square best. Returns the
/// side of the square the layout fills; dividing by it gives the 0–1 UVs
/// (one scale for every chart, so the texel density stays even).
fn pack(charts: &mut [Chart]) -> f64 {
    let area: f64 = charts.iter().map(|c| c.size[0] * c.size[1]).sum();
    if area <= 0. {
        return 1.;
    }
    let mut order: Vec<usize> = (0..charts.len()).collect();
    order.sort_by(|&a, &b| {
        charts[b].size[1]
            .total_cmp(&charts[a].size[1])
            .then(a.cmp(&b))
    });
    let mut best: Option<(f64, Vec<[f64; 2]>)> = None;
    for f in [0.8, 0.9, 1.0, 1.1, 1.2, 1.35, 1.5, 1.7] {
        let side = settle(charts, &order, f * area.sqrt());
        if best.as_ref().is_none_or(|b| side < b.0) {
            best = Some((side, charts.iter().map(|c| c.offset).collect()));
        }
    }
    let (side, offsets) = best.unwrap_or((1., Vec::new()));
    for (c, o) in charts.iter_mut().zip(offsets) {
        c.offset = o;
    }
    side
}

/// Lays the charts out on shelves about `width` wide; the padding depends
/// on the result's size, so it settles in a few rounds.
fn settle(charts: &mut [Chart], order: &[usize], width: f64) -> f64 {
    let widest = charts.iter().map(|c| c.size[0]).fold(0., f64::max);
    let mut side = width;
    for _ in 0..6 {
        let pad = PADDING * side;
        let w_max = width.max(widest + 2. * pad);
        let mut sky = Skyline::new(pad, w_max);
        let (mut right, mut top) = (0f64, 0f64);
        for &i in order {
            let [w, h] = charts[i].size;
            let (x, y) = sky.place(w + pad, h + pad);
            charts[i].offset = [x, y];
            right = right.max(x + w + pad);
            top = top.max(y + h + pad);
        }
        let total = right.max(top);
        let settled = (total - side).abs() <= 1e-3 * side;
        side = total;
        if settled {
            break;
        }
    }
    side
}

/// Bottom-left packing on a skyline: each chart goes where it ends
/// lowest, so short charts fill in beside tall ones.
struct Skyline {
    /// Segments (x, width, height) from left to right.
    segs: Vec<(f64, f64, f64)>,
}

impl Skyline {
    fn new(pad: f64, width: f64) -> Self {
        Self {
            segs: vec![(pad, width - pad, pad)],
        }
    }

    /// The lowest spot for a w × h box (its lower left corner), taken.
    fn place(&mut self, w: f64, h: f64) -> (f64, f64) {
        let right = self.segs.last().map_or(w, |s| s.0 + s.1);
        let mut best: Option<(f64, f64)> = None;
        for k in 0..self.segs.len() {
            let x = self.segs[k].0;
            if x + w > right + 1e-12 && k > 0 {
                break;
            }
            let y = self
                .segs
                .iter()
                .filter(|s| s.0 < x + w - 1e-12 && s.0 + s.1 > x + 1e-12)
                .map(|s| s.2)
                .fold(0., f64::max);
            if best.is_none_or(|b| y < b.1 - 1e-12) {
                best = Some((x, y));
            }
        }
        let (x, y) = best.unwrap_or((self.segs[0].0, 0.));
        self.raise(x, w, y + h);
        (x, y)
    }

    /// Sets the skyline to `y` over [x, x + w].
    fn raise(&mut self, x: f64, w: f64, y: f64) {
        let x1 = x + w;
        let mut segs = Vec::with_capacity(self.segs.len() + 2);
        let mut placed = false;
        for &(sx, sw, sy) in &self.segs {
            let sx1 = sx + sw;
            if sx1 <= x || sx >= x1 {
                segs.push((sx, sw, sy));
                continue;
            }
            if sx < x {
                segs.push((sx, x - sx, sy));
            }
            if !placed {
                segs.push((x, w, y));
                placed = true;
            }
            if sx1 > x1 {
                segs.push((x1, sx1 - x1, sy));
            }
        }
        if !placed {
            segs.push((x, w, y));
        }
        segs.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.segs = segs;
    }
}

fn write_uvs(part: &mut Part, raw: &[Vec<RawCorner>], charts: &[Chart], side: f64) {
    part.uvs.clear();
    let mut index: HashMap<(usize, u32, [u64; 2]), u32> = HashMap::new();
    let mut poly_uvs = vec![Vec::new(); part.polys.len()];
    for (ci, c) in charts.iter().enumerate() {
        let sign = if c.mirror { -1. } else { 1. };
        for &i in &c.polys {
            poly_uvs[i] = raw[i]
                .iter()
                .map(|&(v, uv)| {
                    let u = (uv[0] * c.u_scale * sign - c.lo[0] + c.offset[0]) / side;
                    let w = (uv[1] - c.lo[1] + c.offset[1]) / side;
                    let id = *index
                        .entry((ci, v, [u.to_bits(), w.to_bits()]))
                        .or_insert_with(|| {
                            part.uvs.push([u, w]);
                            part.uvs.len() as u32 - 1
                        });
                    Some(id)
                })
                .collect();
        }
    }
    part.poly_uvs = poly_uvs;
}
