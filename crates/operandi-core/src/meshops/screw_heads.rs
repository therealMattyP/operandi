//! The Screw op's procedural heads (`meshop_screw.rs`): Torx, Polydrive,
//! hex socket, Phillips, Pozidriv, slots, serrations and knurls.
//!
//! Ported from the author's own Modo screw kit (`screw_heads.py`),
//! contributed by its author (GitHub #185), and reworked for clean
//! topology. Built like a modelled turned part: a polar grid of rays times
//! profile stations; the drive and slot are cut from the outline ray by
//! ray, with a rounded edge where they enter.
//!
//! The rays start evenly spaced at the shank (so the head meets the
//! thread quad for quad), bend under the head to catch the slot's edges
//! and bend again across the top to follow the drive's outline at even
//! steps along it, corners included. The drill cone at the bottom of the
//! drive is closed with quads. The seat is at y = 0 and the bore (radius
//! d/2) is left open for the thread body.
use crate::screw_fill::{CapFill, disc_fill, grid_quads, ray_lengths};
use crate::screw_parts::{Part, Piece, Procedural, point_key, round_to};
use crate::screw_uv::CHART_HEAD;
use std::collections::HashMap;
use std::f64::consts::PI;

/// A head ready to be joined to a thread.
pub struct HeadMesh {
    pub part: Part,
    /// The open bottom edge (fillet at the shank), `rays` points evenly
    /// spaced from angle 0.
    pub ring: Vec<u32>,
    /// Height of the seat (0, or the tooth tips when serrated).
    pub seat: f64,
    /// Lowest point of `ring`.
    pub ring_y: f64,
    /// The top surface y(r), from the rim inwards (for markings).
    pub top: Vec<(f64, f64)>,
    /// The free ring on top for markings, (inner, outer radius).
    pub band: Option<(f64, f64)>,
    pub slot_half: Option<f64>,
    /// Details left out at this resolution (for the op's notes).
    pub notes: Vec<String>,
}

// --------------------------------------------------------------------------
// Drive outline (polar r(theta))
// --------------------------------------------------------------------------

enum Drive {
    /// Hexalobular (Torx, ISO 10664) from lobe and flute arcs joined
    /// tangentially.
    Hexalobular {
        ra: f64,
        rb: f64,
        rl: f64,
        rf: f64,
        cl: (f64, f64),
        cf: (f64, f64),
        phi_t: f64,
    },
    /// Hex socket, across flats `s`.
    HexSocket { ra: f64, rb: f64 },
    /// Cross recess (Phillips): two bars of diameter m and half width w.
    /// The wings' floors slope up towards their tips
    /// ([`HeadFrame::wing_floor`]), an approximation of the conical
    /// recess.
    Cross { ra: f64, w: f64 },
    /// Pozidriv (simplified): the cross plus a thin, shorter diagonal
    /// cross for the tick marks.
    Pozi { ra: f64, w: f64 },
    /// No drive (knurled thumb screw): a small flat centre.
    None { r: f64 },
}
/// Distance from the axis to a cross of two bars (length 2 `ra`, half
/// width `w`) along the angle `theta`.
fn cross_radius(theta: f64, ra: f64, w: f64) -> f64 {
    let mut best: f64 = 0.;
    for arm in [0., 0.5 * PI] {
        let mut phi = (theta - arm).rem_euclid(PI);
        if phi > 0.5 * PI {
            phi = PI - phi;
        }
        let (s_, c_) = (phi.sin().abs(), phi.cos().abs());
        let r = (if s_ > 1e-9 { w / s_ } else { f64::INFINITY }).min(if c_ > 1e-9 {
            ra / c_
        } else {
            f64::INFINITY
        });
        best = best.max(r);
    }
    best
}

impl Drive {
    fn hexalobular(a: f64, b: f64, lobe_ratio: f64) -> Self {
        let ra = 0.5 * a;
        let rb = 0.5 * b;
        let rl = lobe_ratio * a;
        let c = 30f64.to_radians().cos();
        let aa = ra - rl;
        let bb = rb;
        let rf = (aa * aa + bb * bb - 2. * aa * bb * c - rl * rl) / (2. * (rl - bb + aa * c));
        let cl = (aa, 0.); // lobe at 0°
        let cfr = bb + rf;
        let cf = (cfr * c, cfr * 0.5); // flute at 30°
        let (dx, dy) = (cf.0 - aa, cf.1);
        let l = dx.hypot(dy);
        let t = (aa + rl * dx / l, rl * dy / l);
        Self::Hexalobular {
            ra,
            rb,
            rl,
            rf,
            cl,
            cf,
            phi_t: t.1.atan2(t.0),
        }
    }
    fn hex(s: f64) -> Self {
        Self::HexSocket {
            rb: 0.5 * s,
            ra: s / 3f64.sqrt(),
        }
    }
    fn ra(&self) -> f64 {
        match *self {
            Self::Hexalobular { ra, .. }
            | Self::HexSocket { ra, .. }
            | Self::Cross { ra, .. }
            | Self::Pozi { ra, .. } => ra,
            Self::None { r } => r,
        }
    }
    fn rb(&self) -> f64 {
        match *self {
            Self::Hexalobular { rb, .. } | Self::HexSocket { rb, .. } => rb,
            Self::Cross { w, .. } | Self::Pozi { w, .. } => w,
            Self::None { r } => r,
        }
    }
    /// The outline's rotational symmetry (1 when it has none to use).
    fn symmetry(&self) -> usize {
        match self {
            Self::Hexalobular { .. } | Self::HexSocket { .. } => 6,
            Self::Cross { .. } | Self::Pozi { .. } => 4,
            Self::None { .. } => 1,
        }
    }
    fn radius(&self, theta: f64) -> f64 {
        match *self {
            Self::Hexalobular {
                rl,
                rf,
                cl,
                cf,
                phi_t,
                ..
            } => {
                let seg = PI / 3.;
                let mut th = theta.rem_euclid(seg);
                if th > seg / 2. {
                    th = seg - th; // mirror
                }
                let (ux, uy) = (th.cos(), th.sin());
                if th <= phi_t {
                    let p = cl.0 * ux + cl.1 * uy;
                    let q = cl.0 * cl.0 + cl.1 * cl.1 - rl * rl;
                    return p + (p * p - q).max(0.).sqrt();
                }
                let p = cf.0 * ux + cf.1 * uy;
                let q = cf.0 * cf.0 + cf.1 * cf.1 - rf * rf;
                p - (p * p - q).max(0.).sqrt()
            }
            Self::HexSocket { rb, .. } => {
                let seg = PI / 3.;
                let th = theta.rem_euclid(seg) - seg / 2.; // 0 = middle of a flat
                rb / th.cos().max(1e-9)
            }
            Self::Cross { ra, w } => cross_radius(theta, ra, w),
            Self::Pozi { ra, w } => {
                cross_radius(theta, ra, w).max(cross_radius(theta - 0.25 * PI, 0.62 * ra, 0.32 * w))
            }
            Self::None { r } => r,
        }
    }
}

// --------------------------------------------------------------------------
// Outline helpers
// --------------------------------------------------------------------------

type P2 = (f64, f64);

fn seg_point(a: P2, b: P2, t: f64) -> P2 {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

struct Outline {
    pts: Vec<P2>,
    s: Vec<f64>,
}
impl Outline {
    fn new(pts: Vec<P2>) -> Self {
        let mut s = vec![0.];
        for w in pts.windows(2) {
            let last = s[s.len() - 1];
            s.push(last + (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1));
        }
        Self { pts, s }
    }
    fn at(&self, s: f64) -> P2 {
        let s = s.min(self.s[self.s.len() - 1]).max(0.);
        let n = self.pts.len();
        for i in 0..n - 1 {
            if s <= self.s[i + 1] || i == n - 2 {
                let l = self.s[i + 1] - self.s[i];
                let t = if l <= 0. { 0. } else { (s - self.s[i]) / l };
                return seg_point(self.pts[i], self.pts[i + 1], t);
            }
        }
        self.pts[n - 1]
    }
    /// The first arc length at which the outline enters the recess.
    fn first_entry(&self, inside: impl Fn(P2) -> bool) -> f64 {
        for i in 0..self.pts.len() - 1 {
            let (a, b) = (self.pts[i], self.pts[i + 1]);
            if inside(a) {
                return self.s[i];
            }
            if inside(b) {
                let (mut lo, mut hi) = (0., 1.);
                for _ in 0..40 {
                    let mid = 0.5 * (lo + hi);
                    if inside(seg_point(a, b, mid)) {
                        hi = mid;
                    } else {
                        lo = mid;
                    }
                }
                return self.s[i] + hi * (self.s[i + 1] - self.s[i]);
            }
        }
        self.s[self.s.len() - 1]
    }
}

fn turn_degrees(a: P2, b: P2, c: P2, degenerate: f64) -> f64 {
    let v1 = (b.0 - a.0, b.1 - a.1);
    let v2 = (c.0 - b.0, c.1 - b.1);
    let (l1, l2) = (v1.0.hypot(v1.1), v2.0.hypot(v2.1));
    if l1 < 1e-15 || l2 < 1e-15 {
        return degenerate;
    }
    let cs = ((v1.0 * v2.0 + v1.1 * v2.1) / (l1 * l2)).clamp(-1., 1.);
    cs.acos().to_degrees()
}

/// Rounds curved stretches (Catmull-Rom) and leaves corners and straight
/// runs alone. A corner turns by more than 35°.
fn smooth_profile(pts: &[P2], sub: usize) -> Vec<P2> {
    if sub <= 1 || pts.len() < 3 {
        return pts.to_vec();
    }
    let n = pts.len();
    let mut corner = vec![true; n];
    for i in 1..n - 1 {
        corner[i] = turn_degrees(pts[i - 1], pts[i], pts[i + 1], 180.) > 35.;
    }
    let mut out = vec![pts[0]];
    for i in 0..n - 1 {
        let (a, b) = (pts[i], pts[i + 1]);
        if corner[i] && corner[i + 1] {
            out.push(b);
            continue;
        }
        let l = (b.0 - a.0).hypot(b.1 - a.1);
        let mut p0 = if i > 0 && !corner[i] { pts[i - 1] } else { a };
        let mut p3 = if i + 2 < n && !corner[i + 1] {
            pts[i + 2]
        } else {
            b
        };
        // Very long neighbours would overshoot: limit the tangent.
        if (a.0 - p0.0).hypot(a.1 - p0.1) > 2.5 * l {
            p0 = a;
        }
        if (p3.0 - b.0).hypot(p3.1 - b.1) > 2.5 * l {
            p3 = b;
        }
        for k in 1..=sub {
            let t = k as f64 / sub as f64;
            let (t2, t3) = (t * t, t * t * t);
            let f = |p0: f64, a: f64, b: f64, p3: f64| {
                0.5 * ((2. * a)
                    + (-p0 + b) * t
                    + (2. * p0 - 5. * a + 4. * b - p3) * t2
                    + (-p0 + 3. * a - 3. * b + p3) * t3)
            };
            out.push((f(p0.0, a.0, b.0, p3.0), f(p0.1, a.1, b.1, p3.1)));
        }
    }
    out
}

/// Support points `delta` before and after every corner (> 35°), for SubD.
fn support(pts: &[P2], delta: f64) -> Vec<P2> {
    let mut out = vec![pts[0]];
    for i in 1..pts.len() {
        let (a, b) = (pts[i - 1], pts[i]);
        let l = (b.0 - a.0).hypot(b.1 - a.1);
        let sharp_a = i >= 2 && turn_degrees(pts[i - 2], a, b, 0.) > 35.;
        let sharp_b = i + 1 < pts.len() && turn_degrees(a, b, pts[i + 1], 0.) > 35.;
        if sharp_a && l > 2.5 * delta {
            out.push(seg_point(a, b, delta / l));
        }
        if sharp_b && l > 2.5 * delta {
            out.push(seg_point(a, b, 1. - delta / l));
        }
        out.push(b);
    }
    out
}

fn bezier(a: P2, c: P2, b: P2, t: f64) -> P2 {
    let u = 1. - t;
    (
        u * u * a.0 + 2. * u * t * c.0 + t * t * b.0,
        u * u * a.1 + 2. * u * t * c.1 + t * t * b.1,
    )
}

/// Points of a turned part, merged when equal.
#[derive(Default)]
pub struct Pts {
    pub points: Vec<[f64; 3]>,
    index: HashMap<[u64; 3], u32>,
}
impl Pts {
    /// The point at radius `r`, height `y` and angle `th` around Y.
    pub fn add(&mut self, r: f64, y: f64, th: f64) -> u32 {
        let p = if r == 0. {
            [0., y, 0.]
        } else {
            [r * th.cos(), y, -r * th.sin()]
        };
        let points = &mut self.points;
        *self.index.entry(point_key(p)).or_insert_with(|| {
            points.push(p);
            points.len() as u32 - 1
        })
    }
}

// --------------------------------------------------------------------------
// Ray angles
// --------------------------------------------------------------------------

/// `m` angles evenly spaced from 0.
pub fn even_angles(m: usize) -> Vec<f64> {
    (0..m).map(|j| 2. * PI * j as f64 / m as f64).collect()
}

/// Even angles with the nearest ones moved onto `targets` (slot edges,
/// hex corners' support edges); the angles between two moved ones are
/// spread evenly again. Left even when there are too many targets.
pub fn snap_to_rays(m: usize, targets: &[f64]) -> Vec<f64> {
    let even = even_angles(m);
    let mut targets: Vec<f64> = targets
        .iter()
        .map(|a| round_to(a.rem_euclid(2. * PI), 12))
        .collect();
    targets.sort_by(f64::total_cmp);
    targets.dedup();
    if targets.is_empty() || 2 * targets.len() > m {
        return even;
    }
    let step = 2. * PI / m as f64;
    let mut fixed: Vec<(usize, f64)> = Vec::new();
    for &a in &targets {
        let mut j = ((a / step).round() as usize) % m;
        if let Some(&(pj, _)) = fixed.last()
            && j <= pj
        {
            j = pj + 1;
        }
        if j >= m || (j == 0 && a > PI) {
            return even;
        }
        fixed.push((j, a));
    }
    let mut out = even;
    for (k, &(j, a)) in fixed.iter().enumerate() {
        out[j] = a;
        // Spread the rays up to the next moved one (wrapping around).
        let (jn, an) = if k + 1 < fixed.len() {
            fixed[k + 1]
        } else {
            (fixed[0].0 + m, fixed[0].1 + 2. * PI)
        };
        for jj in j + 1..jn {
            let t = (jj - j) as f64 / (jn - j) as f64;
            out[jj % m] = (a + (an - a) * t).rem_euclid(2. * PI);
        }
    }
    out
}

/// Angles for `m` rays that sample the drive's outline at even steps
/// along it, its corners included, the same in every symmetric sector.
/// None for drives without an outline.
fn drive_angles(drive: &Drive, m: usize) -> Option<Vec<f64>> {
    if matches!(drive, Drive::None { .. }) {
        return None;
    }
    let mut sym = drive.symmetry();
    if !m.is_multiple_of(sym) {
        sym = 1;
    }
    let k = m / sym;
    let period = 2. * PI / sym as f64;
    const DENSE: usize = 2048;
    let th: Vec<f64> = (0..=DENSE)
        .map(|i| period * i as f64 / DENSE as f64)
        .collect();
    let pt: Vec<P2> = th
        .iter()
        .map(|&t| {
            let r = drive.radius(t);
            (r * t.cos(), r * t.sin())
        })
        .collect();
    let mut s = vec![0.];
    for w in pt.windows(2) {
        s.push(s[s.len() - 1] + (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1));
    }
    // Corners: the outline turns by more than 20° between dense samples.
    let mut fixed = vec![0usize];
    for i in 1..DENSE {
        if turn_degrees(pt[i - 1], pt[i], pt[i + 1], 0.) > 20. {
            fixed.push(i);
        }
    }
    if fixed.len() > k {
        fixed.truncate(1);
    }
    fixed.push(DENSE);
    let lengths: Vec<f64> = fixed.windows(2).map(|w| s[w[1]] - s[w[0]]).collect();
    let extra = distribute(k - (fixed.len() - 1), &lengths);
    let mut picks: Vec<f64> = Vec::with_capacity(k);
    for (g, w) in fixed.windows(2).enumerate() {
        let (a, b) = (s[w[0]], s[w[1]]);
        for e in 0..=extra[g] {
            let target = a + (b - a) * e as f64 / (extra[g] + 1) as f64;
            let i = s.partition_point(|&x| x < target).min(DENSE);
            picks.push(th[i]);
        }
    }
    Some(
        (0..sym)
            .flat_map(|q| picks.iter().map(move |&a| a + period * q as f64))
            .collect(),
    )
}

/// Shares `count` points out over segments of these lengths (largest
/// remainder).
fn distribute(count: usize, lengths: &[f64]) -> Vec<usize> {
    let total: f64 = lengths.iter().sum::<f64>().max(1e-30);
    let exact: Vec<f64> = lengths.iter().map(|l| count as f64 * l / total).collect();
    let mut out: Vec<usize> = exact.iter().map(|x| x.floor() as usize).collect();
    let mut left = count - out.iter().sum::<usize>();
    let mut order: Vec<usize> = (0..lengths.len()).collect();
    order.sort_by(|&a, &b| (exact[b] - exact[b].floor()).total_cmp(&(exact[a] - exact[a].floor())));
    for &i in order.iter().cycle() {
        if left == 0 {
            break;
        }
        out[i] += 1;
        left -= 1;
    }
    out
}

/// The most teeth (up to `teeth`) that `m` rays can draw evenly: two rays
/// per tooth. None when not even one fits.
pub fn fitting_teeth(teeth: usize, m: usize) -> Option<usize> {
    (2..=teeth).rev().find(|t| m.is_multiple_of(2 * t))
}

fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// The outline's underside: fillet at the shank, then the serration zone
/// (with each point's tooth factor in `serr_idx`).
fn head_underside(
    spec: &Procedural,
    d: f64,
    ds: f64,
    hole_r: f64,
    serrated: bool,
) -> (Vec<P2>, HashMap<usize, f64>) {
    let fillet = 0.06;
    let rf = fillet * d;
    // A square neck starts right at the seat: the fillet's stations lie
    // flat on it instead.
    let neck = spec.vierkant.is_some();
    let mut under: Vec<P2> = (0..5)
        .map(|k| {
            let a = 0.5 * PI * k as f64 / 4.;
            if neck {
                (hole_r + rf * k as f64 / 4., 0.)
            } else {
                (hole_r + rf - rf * a.cos(), -rf + rf * a.sin())
            }
        })
        .collect();
    let rz = if serrated { spec.riffel } else { None };
    let mut serr_idx: HashMap<usize, f64> = HashMap::new();
    if let Some(rz) = rz {
        let r0 = (rz[0] * ds).max(hole_r + fillet * d * 1.3);
        let r1 = rz[1] * ds;
        let n = 4;
        for i in 0..=n {
            serr_idx.insert(under.len(), if i == 0 || i == n { 0. } else { 1. });
            under.push((r0 + (r1 - r0) * i as f64 / n as f64, 0.));
        }
    }
    (under, serr_idx)
}

/// Everything a procedural head's rays share: its outline from the shank
/// fillet over the top, its drive, slot, knurl, serration and ray angles.
struct HeadFrame {
    d: f64,
    ds: f64,
    /// The smoothed outer profile.
    prof: Vec<P2>,
    base: Outline,
    drive: Drive,
    y_floor: f64,
    y_cone: f64,
    slot: Option<[f64; 2]>,
    y_slot: Option<f64>,
    half_w: Option<f64>,
    ch: f64,
    /// Knurl [y from, y to, teeth, depth], teeth fitted to the rays.
    knurl: Option<[f64; 4]>,
    r_floor: f64,
    serr_idx: HashMap<usize, f64>,
    teeth: f64,
    tooth_h: f64,
    sd: f64,
    subd: bool,
    seat: f64,
    k_r: f64,
    /// Outline stations before this are the underside.
    n_under: usize,
    /// Length along the outline where the top begins (the rim's last
    /// point).
    s_rim: f64,
    even: Vec<f64>,
    rim: Vec<f64>,
    inner: Vec<f64>,
}

/// How far a cross recess's wing floor rises towards the wing tip, as a
/// share of the recess depth there.
const WING_RISE: f64 = 0.7;

/// Stations of the fillet at the shank (always on the even angles).
const FILLET_STATIONS: usize = 5;

impl HeadFrame {
    #[allow(clippy::too_many_arguments)]
    fn new(
        spec: &Procedural,
        d: f64,
        drive_ab: (f64, f64),
        hole_r: f64,
        serrated: bool,
        detail: HeadDetail,
        scale: f64,
        notes: &mut Vec<String>,
    ) -> Self {
        let (m, subd) = (detail.rays, detail.subd);
        let ds = d * scale; // head dimensions (design scale per size)
        let prof_raw: Vec<P2> = spec.profil.iter().map(|&[r, y]| (r * ds, y * ds)).collect();
        let prof = smooth_profile(&prof_raw, detail.smooth.clamp(1, 3));
        let slot = spec.schlitz;
        let drive = match spec.antrieb.as_deref() {
            Some("polydrive") => Drive::hexalobular(drive_ab.0 * 0.80, drive_ab.0 * 0.67, 0.16),
            Some("sechskant") => Drive::hex(drive_ab.0),
            Some("kreuz") => Drive::Cross {
                ra: 0.5 * drive_ab.0,
                w: drive_ab.1,
            },
            Some("pozi") => Drive::Pozi {
                ra: 0.5 * drive_ab.0,
                w: drive_ab.1,
            },
            Some("keiner") => Drive::None { r: 0.06 * d },
            _ => Drive::hexalobular(drive_ab.0, drive_ab.1, 0.05),
        };
        let teeth = fitting_teeth(24, m);
        let serrated = serrated && spec.riffel.is_some();
        if serrated && teeth.is_none() {
            notes.push("Too few segments for the serration: left smooth".into());
        }
        let (under, serr_idx) = head_underside(spec, d, ds, hole_r, serrated && teeth.is_some());
        let n_under = under.len();
        let last_under = under[n_under - 1];
        let mut outline_pts: Vec<P2> = under.clone();
        outline_pts.extend(
            prof.iter()
                .copied()
                .filter(|p| p.0 > last_under.0 + 1e-12 || p.1 > 0.),
        );
        let sd = 0.012 * d; // distance of the SubD support edges
        if subd {
            let supported = support(&outline_pts[n_under - 1..], sd);
            outline_pts = under.clone();
            outline_pts.extend_from_slice(&supported[1..]);
        }
        let k_r = prof.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
        let base = Outline::new(outline_pts);
        let s_rim = (0..base.pts.len())
            .filter(|&i| base.pts[i].0 >= k_r - 1e-9)
            .map(|i| base.s[i])
            .fold(0., f64::max);
        let knurl = spec.raendel.and_then(|k| {
            let fitted = fitting_teeth(k[2] as usize, m);
            if fitted.is_none() {
                notes.push("Too few segments for the knurl: left smooth".into());
            }
            fitted.map(|t| [k[0], k[1], t as f64, k[3]])
        });
        let tooth_h = 0.045 * d;
        let half_w = slot.map(|s| 0.5 * s[1] * ds);
        let mut f = HeadFrame {
            d,
            ds,
            base,
            y_floor: spec.boden * ds,
            y_cone: spec.kegel * ds,
            slot,
            y_slot: slot.map(|s| s[0] * ds),
            half_w,
            ch: spec.senkung.unwrap_or(0.03) * d, // rounding at the entry edges
            knurl,
            r_floor: 0.92 * drive.rb(),
            drive,
            serr_idx,
            teeth: teeth.unwrap_or(24) as f64,
            tooth_h,
            sd,
            subd,
            seat: if serrated && teeth.is_some() {
                -tooth_h
            } else {
                0.
            },
            k_r,
            n_under,
            s_rim,
            even: even_angles(m),
            rim: Vec::new(),
            inner: Vec::new(),
            prof,
        };
        f.rim = snap_to_rays(m, &f.slot_edges());
        f.inner = match (half_w, drive_angles(&f.drive, m)) {
            (None, Some(a)) => a,
            _ => f.rim.clone(),
        };
        f
    }

    /// The angles where the slot's walls meet the rim and the drive.
    fn slot_edges(&self) -> Vec<f64> {
        let Some(hw) = self.half_w else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for r_edge in [self.k_r, self.drive.ra()] {
            if hw < r_edge {
                let a0 = (hw / r_edge).asin();
                for a in [a0, PI - a0, PI + a0, 2. * PI - a0] {
                    out.push(a);
                    if self.subd {
                        let da = self.sd / r_edge;
                        out.extend([a - da, a + da]);
                    }
                }
            }
        }
        out
    }

    /// The angle of ray `j` at outline station `i` (point `p`): even at
    /// the fillet, on the rim angles from the outer edge, on the drive's
    /// angles from where the top reaches the drive.
    fn station_angle(&self, j: usize, i: usize, s: f64, p: P2) -> f64 {
        let span = (self.n_under - FILLET_STATIONS).max(1) as f64;
        let w_rim = ((i as f64 - (FILLET_STATIONS - 1) as f64) / span).clamp(0., 1.);
        let r_entry = self.drive.ra() + self.ch;
        let w_in = if s > self.s_rim + 1e-12 && self.k_r > r_entry {
            smoothstep((self.k_r - p.0) / (self.k_r - r_entry))
        } else {
            0.
        };
        let (e, a, b) = (self.even[j], self.rim[j], self.inner[j]);
        e + w_rim * (a - e) + w_in * (b - a)
    }

    /// The outline up to the drive's entry (`s_c`), with knurl and
    /// serration cut in, for ray `j`.
    fn outer_stations(&self, j: usize, s_c: f64) -> Vec<(f64, f64, f64)> {
        let ds = self.ds;
        let mut ray = Vec::with_capacity(self.base.s.len() + 16);
        for (i, &s) in self.base.s.iter().enumerate() {
            let (mut r, mut y) = self.base.at(s.min(s_c));
            let th = self.station_angle(j, i, s.min(s_c), (r, y));
            if let Some(k) = self.knurl
                && r >= self.k_r - 1e-9
                && k[0] * ds <= y
                && y <= k[1] * ds
            {
                let kph = (th / (2. * PI) * k[2]).rem_euclid(1.);
                r -= k[3] * self.d * (1. - (2. * kph - 1.).abs());
            }
            if let Some(&f) = self.serr_idx.get(&i)
                && s < s_c
            {
                let ph = (th / (2. * PI) * self.teeth).rem_euclid(1.);
                let tri = 1. - (2. * ph - 1.).abs(); // triangle tooth
                y -= self.tooth_h * tri * f;
            }
            ray.push((r, y, th));
        }
        ray
    }

    /// Ray `j`'s stations (r, y, angle): outline, rounded entry, drive or
    /// slot walls and floor, ending on the drill cone's rim (`r_floor`),
    /// which [`build_head`] closes.
    fn ray(&self, j: usize) -> Vec<(f64, f64, f64)> {
        let d = self.d;
        let (ch, sd, y_floor) = (self.ch, self.sd, self.y_floor);
        let th = self.inner[j];
        let rt = self.drive.radius(th);
        let s_th = th.sin().abs();
        let rc = match self.half_w {
            Some(hw) if s_th > 1e-9 => hw / s_th,
            Some(_) => f64::INFINITY,
            None => 0.,
        };
        let y_slot = self.y_slot;
        let inside = |p: P2| {
            let (r, y) = p;
            if r < rt && y > y_floor {
                return true;
            }
            matches!(y_slot, Some(ys) if r < rc && y > ys)
        };
        let s_star = self.base.first_entry(inside);
        let pp = self.base.at(s_star);
        let ys = y_slot.unwrap_or(0.);
        #[derive(PartialEq)]
        enum Kind {
            Floor,
            Slot,
            Drive,
        }
        let slot = self.slot.is_some();
        let kind = if slot && pp.0 < rc - 1e-12 && (pp.1 - ys).abs() < 1e-6 * d {
            Kind::Floor // the slot cuts through the side wall
        } else if slot && rc > rt && pp.0 <= rc + 1e-12 && pp.1 > ys {
            Kind::Slot
        } else {
            Kind::Drive
        };
        let s_c = (s_star - ch).max(0.);
        let outer = self.outer_stations(j, s_c);
        let last = outer[outer.len() - 1];
        let a = (last.0, last.1);
        let (r_s, y_s) = pp;
        // Where the wall meets the recess floor: deeper towards the axis
        // in a cross recess's wings.
        let y_floor = match kind {
            Kind::Drive => self.wing_floor(rt, y_s),
            _ => y_floor,
        };
        let (b, corner, e3, g1, g2, gc);
        match kind {
            Kind::Drive => {
                b = (rt, y_floor.max(y_s - ch));
                corner = (rt, y_s);
                e3 = b;
                g1 = b;
                g2 = b;
                gc = b;
            }
            Kind::Slot => {
                b = (r_s, ys.max(y_s - ch));
                corner = (r_s, y_s);
                e3 = (r_s, ys);
                g1 = (r_s.min(rt + ch), ys);
                g2 = (rt, y_floor.max(ys - ch));
                gc = (rt, ys);
            }
            Kind::Floor => {
                b = ((rt + ch).max(r_s - ch), ys);
                corner = (r_s, ys);
                e3 = b;
                g1 = (b.0.min(rt + ch), ys);
                g2 = (rt, y_floor.max(ys - ch));
                gc = (rt, ys);
            }
        }
        // Rounded entry edge (a quadratic Bézier over the corner).
        let mut inner: Vec<P2> = vec![
            bezier(a, corner, b, 1. / 3.),
            bezier(a, corner, b, 2. / 3.),
            b,
        ];
        if self.subd {
            // Support points at the slot floor edge (they fall on B
            // without a slot).
            if e3 != b {
                inner.extend([(e3.0, b.1.min(e3.1 + sd)), e3, (g1.0.max(e3.0 - sd), e3.1)]);
            } else {
                inner.extend([b, b, b]);
            }
        } else {
            inner.push(e3);
        }
        inner.extend([g1, bezier(g1, gc, g2, 0.5), g2]);
        if self.subd {
            inner.push((rt, g2.1.min(y_floor + sd)));
        }
        inner.push((rt, y_floor));
        if self.subd {
            // On the floor's slope between the wall and the centre.
            let r = self.r_floor.max(rt - sd);
            let t = if rt > self.r_floor {
                (rt - r) / (rt - self.r_floor)
            } else {
                1.
            };
            inner.push((r, y_floor + (self.y_floor - y_floor) * t));
        }
        inner.push((self.r_floor, self.y_floor));
        let mut ray = outer;
        ray.extend(inner.into_iter().map(|(r, y)| (r, y, th)));
        ray
    }

    /// The recess floor under the wall at radius `rt` (the top surface at
    /// `y_top`). Flat for most drives; a cross recess's wings slope up
    /// from the centre towards their tips, like the conical Phillips and
    /// Pozidriv recesses, so the wall is shallow at the tip.
    fn wing_floor(&self, rt: f64, y_top: f64) -> f64 {
        let (ra, w) = match self.drive {
            Drive::Cross { ra, w } | Drive::Pozi { ra, w } => (ra, w),
            _ => return self.y_floor,
        };
        let r_c = w * std::f64::consts::SQRT_2; // the corner between the bars
        if ra <= r_c || rt <= r_c {
            return self.y_floor;
        }
        let t = ((rt - r_c) / (ra - r_c)).clamp(0., 1.);
        self.y_floor + (y_top - self.y_floor) * WING_RISE * t
    }

    /// The drill cone's height at radius `r` (the tip on the axis).
    fn cone_y(&self, r: f64) -> f64 {
        let t = if self.r_floor > 0. {
            (r / self.r_floor).clamp(0., 1.)
        } else {
            1.
        };
        self.y_cone + (self.y_floor - self.y_cone) * t
    }

    /// The top surface y(r) and the widest flat ring on it (slope under
    /// 32°) outside the drive, for markings.
    fn marking_band(&self) -> (Vec<P2>, Option<P2>) {
        let (prof, d) = (&self.prof, self.d);
        let rp = prof.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
        let last = (0..prof.len())
            .filter(|&i| (prof[i].0 - rp).abs() < 1e-12)
            .max()
            .unwrap_or(0);
        let top: Vec<P2> = prof[last..].to_vec();
        let r_min = self.drive.ra() + self.ch + 0.05 * d;
        let step = 0.005 * d;
        let lim = 32f64.to_radians().tan();
        let (mut best, mut cur): (Option<P2>, Option<P2>) = (None, None);
        let mut r = r_min;
        while r + step < rp - 0.02 * d {
            let (h0, h1) = (top_height(&top, r), top_height(&top, r + step));
            let flat = matches!((h0, h1), (Some(a), Some(b)) if (b - a).abs() / step <= lim);
            if flat {
                let c = match cur {
                    Some(c) => (c.0, r + step),
                    None => (r, r + step),
                };
                cur = Some(c);
                if best.is_none_or(|b| c.1 - c.0 > b.1 - b.0) {
                    best = Some(c);
                }
            } else {
                cur = None;
            }
            r += step;
        }
        let band = best.and_then(|b| {
            let (r_in, r_out) = (b.0 + 0.02 * d, b.1 - 0.03 * d);
            (r_out - r_in > 0.07 * d).then_some((r_in, r_out))
        });
        (top, band)
    }
}

/// How finely a head is built.
#[derive(Clone, Copy, Debug)]
pub struct HeadDetail {
    pub rays: usize,
    pub subd: bool,
    /// Closes the drive's drill cone.
    pub fill: CapFill,
    /// Points per catalog profile point on curved stretches (1 to 3).
    pub smooth: usize,
}

/// A procedural head from its catalog entry. `d`, `drive_ab` and
/// `hole_r` in metres; `scale` is the head's size factor for this thread.
pub fn build_head(
    spec: &Procedural,
    d: f64,
    drive_ab: (f64, f64),
    hole_r: f64,
    serrated: bool,
    detail: HeadDetail,
    scale: f64,
) -> HeadMesh {
    let mut notes = Vec::new();
    let HeadDetail { rays, fill, .. } = detail;
    let f = HeadFrame::new(
        spec, d, drive_ab, hole_r, serrated, detail, scale, &mut notes,
    );
    let mut pts = Pts::default();
    let mut grid: Vec<Vec<u32>> = Vec::with_capacity(rays);
    let mut lengths: Vec<Vec<f64>> = Vec::with_capacity(rays);
    for j in 0..rays {
        let st = f.ray(j);
        let rz: Vec<P2> = st.iter().map(|&(r, y, _)| (r, y)).collect();
        lengths.push(ray_lengths(&rz));
        grid.push(st.iter().map(|&(r, y, th)| pts.add(r, y, th)).collect());
    }
    let ring: Vec<u32> = grid.iter().map(|g| g[0]).collect();
    let cone_rim: Vec<u32> = grid.iter().map(|g| g[g.len() - 1]).collect();
    let mut part = Part {
        points: pts.points,
        ..Default::default()
    };
    grid_quads(&mut part, &grid, &lengths, false, &|_| {
        (Piece::Head, CHART_HEAD)
    });
    let flat = (f.y_floor - f.y_cone).abs() < 1e-9 * d;
    for poly in disc_fill(&mut part, &cone_rim, &|r| f.cone_y(r), fill, false, flat) {
        part.push_poly(poly, None, Piece::Head, CHART_HEAD);
    }
    let (top, band) = f.marking_band();
    let ring_y = ring
        .iter()
        .map(|&i| part.points[i as usize][1])
        .fold(f64::INFINITY, f64::min);
    HeadMesh {
        part,
        ring,
        seat: f.seat,
        ring_y,
        top,
        band,
        slot_half: f.half_w,
        notes,
    }
}

/// Height of the head's top at radius `r` (`top` runs from the rim
/// inwards).
pub fn top_height(top: &[P2], r: f64) -> Option<f64> {
    let pts: Vec<P2> = top.iter().rev().copied().collect(); // inside out
    if r <= pts[0].0 {
        return Some(pts[0].1);
    }
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (lo, hi) = (a.0.min(b.0), a.0.max(b.0));
        if lo - 1e-15 <= r && r <= hi + 1e-15 && hi - lo > 1e-15 {
            let t = (r - a.0) / (b.0 - a.0);
            return Some(a.1 + (b.1 - a.1) * t);
        }
    }
    None
}
