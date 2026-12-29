//! The Screw op's heads (`meshop_screw.rs`): procedural heads (Torx,
//! Polydrive, hex socket, Phillips, slots, serrations, knurls), the hex
//! head (ISO 4017), the nut's hex shell (ISO 4032) and washers (ISO
//! 7089 / 7093).
//!
//! Ported from Leonard's own Modo kit (Quadratkollektiv) "qk screws"
//! (`screw_heads.py`, `screw_hex.py`), contributed by its author (GitHub
//! #185). Built like a modelled turned part: a polar grid of rays (angles)
//! times profile stations; the drive and slot are cut from the outline
//! ray by ray, with a rounded edge where they enter. Quads throughout, the
//! seat at y = 0 and an open bore (radius d/2) that the thread body closes.
use crate::screw_parts::{Part, Piece, Procedural, clean_quad, point_key, round_to};
use std::collections::HashMap;
use std::f64::consts::PI;

/// A head ready to be welded onto a thread.
pub struct HeadMesh {
    pub part: Part,
    /// The open bottom edge (fillet at the shank), in `ring_angles` order.
    pub ring: Vec<u32>,
    pub ring_angles: Vec<f64>,
    /// Height of the seat (0, or the tooth tips when serrated).
    pub seat: f64,
    /// Lowest point of `ring`.
    pub ring_y: f64,
    /// The top surface y(r), from the rim inwards (for markings).
    pub top: Vec<(f64, f64)>,
    /// The free ring on top for markings, (inner, outer radius).
    pub band: Option<(f64, f64)>,
    pub slot_half: Option<f64>,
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
    /// Cross recess (Phillips, simplified): two bars of diameter m and
    /// half width w. The walls stand upright, which is enough for a
    /// picture; a real Phillips recess is conical.
    Cross { ra: f64, w: f64 },
    /// No drive (knurled thumb screw): a small flat centre.
    None { r: f64 },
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
            Self::Hexalobular { ra, .. } | Self::HexSocket { ra, .. } | Self::Cross { ra, .. } => {
                ra
            }
            Self::None { r } => r,
        }
    }
    fn rb(&self) -> f64 {
        match *self {
            Self::Hexalobular { rb, .. } | Self::HexSocket { rb, .. } => rb,
            Self::Cross { w, .. } => w,
            Self::None { r } => r,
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
            Self::Cross { ra, w } => {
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
struct Pts {
    points: Vec<[f64; 3]>,
    index: HashMap<[u64; 3], u32>,
}
impl Pts {
    fn add(&mut self, r: f64, y: f64, cs: f64, sn: f64) -> u32 {
        let p = if r == 0. {
            [0., y, 0.]
        } else {
            [r * cs, y, -r * sn]
        };
        let points = &mut self.points;
        *self.index.entry(point_key(p)).or_insert_with(|| {
            points.push(p);
            points.len() as u32 - 1
        })
    }
}

/// Newell normal of a polygon.
fn normal(points: &[[f64; 3]], poly: &[u32]) -> [f64; 3] {
    let mut n = [0.; 3];
    for i in 0..poly.len() {
        let pa = points[poly[i] as usize];
        let pb = points[poly[(i + 1) % poly.len()] as usize];
        n[0] += (pa[1] - pb[1]) * (pa[2] + pb[2]);
        n[1] += (pa[2] - pb[2]) * (pa[0] + pb[0]);
        n[2] += (pa[0] - pb[0]) * (pa[1] + pb[1]);
    }
    n
}

fn centroid(points: &[[f64; 3]], poly: &[u32]) -> [f64; 3] {
    let mut c = [0.; 3];
    for &v in poly {
        for k in 0..3 {
            c[k] += points[v as usize][k];
        }
    }
    c.map(|x| x / poly.len() as f64)
}

/// Whether the polygons around the rim face inwards (polygons whose
/// centre lies beyond `rim` × the largest radius vote).
fn faces_inwards(points: &[[f64; 3]], polys: &[Vec<u32>], rim: f64) -> bool {
    let rmax = points.iter().map(|p| p[0].hypot(p[2])).fold(0., f64::max);
    let mut score = 0.;
    for poly in polys {
        let c = centroid(points, poly);
        if c[0].hypot(c[2]) > rim * rmax {
            let n = normal(points, poly);
            score += n[0] * c[0] + n[2] * c[2];
        }
    }
    score < 0.
}

// --------------------------------------------------------------------------
// Procedural head
// --------------------------------------------------------------------------

/// Everything a procedural head's rays share: its outline from the shank
/// fillet over the top, its drive, slot, knurl and serration.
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
    knurl: Option<[f64; 4]>,
    r_floor: f64,
    serr_idx: HashMap<usize, f64>,
    teeth: f64,
    tooth_h: f64,
    sd: f64,
    subd: bool,
    seat: f64,
    k_r: f64,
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
    let mut under: Vec<P2> = (0..5)
        .map(|k| {
            let a = 0.5 * PI * k as f64 / 4.;
            (hole_r + rf - rf * a.cos(), -rf + rf * a.sin())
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

impl HeadFrame {
    #[allow(clippy::too_many_arguments)]
    fn new(
        spec: &Procedural,
        d: f64,
        drive_ab: (f64, f64),
        hole_r: f64,
        serrated: bool,
        subd: bool,
        scale: f64,
    ) -> Self {
        let smooth = 3;
        let ds = d * scale; // head dimensions (design scale per size)
        let prof_raw: Vec<P2> = spec.profil.iter().map(|&[r, y]| (r * ds, y * ds)).collect();
        let prof = smooth_profile(&prof_raw, smooth);
        let slot = spec.schlitz;
        let drive = match spec.antrieb.as_deref() {
            Some("polydrive") => Drive::hexalobular(drive_ab.0 * 0.80, drive_ab.0 * 0.67, 0.16),
            Some("sechskant") => Drive::hex(drive_ab.0),
            Some("kreuz") => Drive::Cross {
                ra: 0.5 * drive_ab.0,
                w: drive_ab.1,
            },
            Some("keiner") => Drive::None { r: 0.06 * d },
            _ => Drive::hexalobular(drive_ab.0, drive_ab.1, 0.05),
        };
        let r_floor = 0.92 * drive.rb();
        let (under, serr_idx) = head_underside(spec, d, ds, hole_r, serrated);
        let last_under = under[under.len() - 1];
        let mut outline_pts: Vec<P2> = under.clone();
        outline_pts.extend(
            prof.iter()
                .copied()
                .filter(|p| p.0 > last_under.0 + 1e-12 || p.1 > 0.),
        );
        let sd = 0.012 * d; // distance of the SubD support edges
        if subd {
            let n_under = under.len();
            let supported = support(&outline_pts[n_under - 1..], sd);
            outline_pts = under.clone();
            outline_pts.extend_from_slice(&supported[1..]);
        }
        let tooth_h = 0.045 * d;
        let serrated_seat = serrated && spec.riffel.is_some();
        let k_r = prof.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
        HeadFrame {
            d,
            ds,
            base: Outline::new(outline_pts),
            drive,
            y_floor: spec.boden * ds,
            y_cone: spec.kegel * ds,
            slot,
            y_slot: slot.map(|s| s[0] * ds),
            half_w: slot.map(|s| 0.5 * s[1] * ds),
            ch: spec.senkung.unwrap_or(0.03) * d, // rounding at the entry edges
            // Knurl: [y from, y to] (/d), tooth count, depth (/d), cut ray
            // by ray into the head's outer wall as a triangle tooth.
            knurl: spec.raendel,
            r_floor,
            serr_idx,
            teeth: 24.,
            tooth_h,
            sd,
            subd,
            seat: if serrated_seat { -tooth_h } else { 0. },
            k_r,
            prof,
        }
    }

    /// Ray angles: even, plus extra angles at the slot edges.
    fn angles(&self, rays: usize) -> Vec<f64> {
        let mut angles: Vec<f64> = (0..rays)
            .map(|j| 2. * PI * j as f64 / rays as f64)
            .collect();
        let Some(hw) = self.half_w else {
            return angles;
        };
        let rmax = self
            .prof
            .iter()
            .map(|p| p.0)
            .fold(f64::NEG_INFINITY, f64::max);
        for r_edge in [rmax, self.drive.ra()] {
            if hw < r_edge {
                let a0 = (hw / r_edge).asin();
                for a in [a0, PI - a0, PI + a0, 2. * PI - a0] {
                    angles.push(a);
                    if self.subd {
                        let da = self.sd / r_edge;
                        angles.extend([a - da, a + da]);
                    }
                }
            }
        }
        angles = angles
            .into_iter()
            .map(|a| round_to(a.rem_euclid(2. * PI), 12))
            .collect();
        angles.sort_by(f64::total_cmp);
        angles.dedup();
        angles
    }

    /// The outline up to the drive's entry (`s_c`), with knurl and
    /// serration cut in for the ray at `th`.
    fn outer_stations(&self, th: f64, s_c: f64) -> Vec<P2> {
        let ds = self.ds;
        let mut ray: Vec<P2> = Vec::with_capacity(self.base.s.len() + 16);
        let ktri = self.knurl.map(|k| {
            let kph = (th / (2. * PI) * k[2]).rem_euclid(1.);
            1. - (2. * kph - 1.).abs()
        });
        for (i, &s) in self.base.s.iter().enumerate() {
            let (mut r, mut y) = self.base.at(s.min(s_c));
            if let (Some(k), Some(ktri)) = (self.knurl, ktri)
                && r >= self.k_r - 1e-9
                && k[0] * ds <= y
                && y <= k[1] * ds
            {
                r -= k[3] * self.d * ktri;
            }
            if let Some(&f) = self.serr_idx.get(&i)
                && s < s_c
            {
                let ph = (th / (2. * PI) * self.teeth).rem_euclid(1.);
                let tri = 1. - (2. * ph - 1.).abs(); // triangle tooth
                y -= self.tooth_h * tri * f;
            }
            ray.push((r, y));
        }
        ray
    }

    /// One ray's stations (r, y) at angle `th`: outline, rounded entry,
    /// drive or slot walls, floor and drill cone.
    fn ray(&self, th: f64) -> Vec<P2> {
        let d = self.d;
        let (ch, sd, y_floor) = (self.ch, self.sd, self.y_floor);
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
        let mut ray = self.outer_stations(th, s_c);
        let a = ray[ray.len() - 1];

        let (r_s, y_s) = pp;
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
        ray.extend([
            bezier(a, corner, b, 1. / 3.),
            bezier(a, corner, b, 2. / 3.),
            b,
        ]);
        if self.subd {
            // Support points at the slot floor edge (they fall on B
            // without a slot).
            if e3 != b {
                ray.extend([(e3.0, b.1.min(e3.1 + sd)), e3, (g1.0.max(e3.0 - sd), e3.1)]);
            } else {
                ray.extend([b, b, b]);
            }
        } else {
            ray.push(e3);
        }
        ray.extend([g1, bezier(g1, gc, g2, 0.5), g2]);
        if self.subd {
            ray.push((rt, g2.1.min(y_floor + sd)));
        }
        ray.push((rt, y_floor));
        if self.subd {
            ray.push((self.r_floor.max(rt - sd), y_floor));
        }
        // Drill cone: starts at the wall and runs straight to the tip.
        for f in [1., 0.5, 0.] {
            ray.push((self.r_floor * f, self.y_cone + (y_floor - self.y_cone) * f));
        }
        ray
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

/// Quads between neighbouring rays of a head (UVs by angle and station),
/// facing out.
fn head_quads(grid: &[Vec<u32>], angles: &[f64], points: &[[f64; 3]]) -> Assembled {
    let m = angles.len();
    let l = grid[0].len();
    let mut polys: Vec<Vec<u32>> = Vec::new();
    let mut puv: Vec<Vec<u32>> = Vec::new();
    let mut uvs: Vec<[f64; 2]> = Vec::new();
    for j in 0..m {
        let j1 = (j + 1) % m;
        let u0 = angles[j] / (2. * PI);
        let u1 = if j1 != 0 { angles[j1] / (2. * PI) } else { 1. };
        for i in 0..l - 1 {
            let quad = [
                (grid[j][i], (u0, i)),
                (grid[j1][i], (u1, i)),
                (grid[j1][i + 1], (u1, i + 1)),
                (grid[j][i + 1], (u0, i + 1)),
            ];
            let Some(corners) = clean_quad(&quad) else {
                continue;
            };
            polys.push(corners.iter().map(|c| c.0).collect());
            puv.push(
                corners
                    .iter()
                    .map(|&(_, (u, st))| {
                        uvs.push([u, st as f64 / (l - 1) as f64]);
                        uvs.len() as u32 - 1
                    })
                    .collect(),
            );
        }
    }
    // Facing: a rim polygon's normal points outwards.
    if faces_inwards(points, &polys, 0.98) {
        polys.iter_mut().for_each(|p| p.reverse());
        puv.iter_mut().for_each(|t| t.reverse());
    }
    (polys, uvs, puv)
}

/// A procedural head from its catalog entry. `d`, `drive_ab` and `hole_r`
/// in metres; `scale` is the head's size factor for this thread.
#[allow(clippy::too_many_arguments)]
pub fn build_head(
    spec: &Procedural,
    d: f64,
    drive_ab: (f64, f64),
    hole_r: f64,
    serrated: bool,
    rays: usize,
    subd: bool,
    scale: f64,
) -> HeadMesh {
    let f = HeadFrame::new(spec, d, drive_ab, hole_r, serrated, subd, scale);
    let angles = f.angles(rays);
    let mut pts = Pts::default();
    let grid: Vec<Vec<u32>> = angles
        .iter()
        .map(|&th| {
            let (cs, sn) = (th.cos(), th.sin());
            f.ray(th)
                .iter()
                .map(|&(r, y)| pts.add(r, y, cs, sn))
                .collect()
        })
        .collect();
    let ring: Vec<u32> = grid.iter().map(|g| g[0]).collect();
    let (polys, uvs, puv) = head_quads(&grid, &angles, &pts.points);
    let (top, band) = f.marking_band();
    let ring_y = ring
        .iter()
        .map(|&i| pts.points[i as usize][1])
        .fold(f64::INFINITY, f64::min);
    HeadMesh {
        part: Part::from_lists(pts.points, polys, uvs, puv, Piece::Head),
        ring,
        ring_angles: angles,
        seat: f.seat,
        ring_y,
        top,
        band,
        slot_half: f.half_w,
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

// --------------------------------------------------------------------------
// Hex head, nut shell, washer (screw_hex.py)
// --------------------------------------------------------------------------

/// Distance from the axis to a hexagon of across-flats `s` (corners at
/// 0°, 60°, 120° ...).
fn hex_radius(s: f64, theta: f64) -> f64 {
    let a = theta.rem_euclid(PI / 3.) - PI / 6.;
    0.5 * s / a.cos()
}

/// Polygons, UVs and the UV ids per polygon corner.
type Assembled = (Vec<Vec<u32>>, Vec<[f64; 2]>, Vec<Vec<u32>>);

/// Quads between neighbouring rays; repeated corners drop out. `outward`:
/// the rim polygons face away from the axis.
fn assemble(
    grid: &[Vec<u32>],
    angles: &[f64],
    points: &[[f64; 3]],
    closed_profile: bool,
) -> Assembled {
    let m = angles.len();
    let l = grid[0].len();
    let last = if closed_profile { l } else { l - 1 };
    let (mut polys, mut uvs, mut puv) = (Vec::new(), Vec::new(), Vec::new());
    for j in 0..m {
        let j1 = (j + 1) % m;
        let u0 = angles[j] / (2. * PI);
        let u1 = if j1 != 0 { angles[j1] / (2. * PI) } else { 1. };
        for i in 0..last {
            let i1 = (i + 1) % l;
            let quad = [
                (grid[j][i], (u0, i)),
                (grid[j1][i], (u1, i)),
                (grid[j1][i1], (u1, i + 1)),
                (grid[j][i1], (u0, i + 1)),
            ];
            let Some(corners) = clean_quad(&quad) else {
                continue;
            };
            polys.push(corners.iter().map(|c| c.0).collect::<Vec<u32>>());
            puv.push(
                corners
                    .iter()
                    .map(|&(_, (u, st))| {
                        uvs.push([u, st as f64 / l as f64]);
                        uvs.len() as u32 - 1
                    })
                    .collect::<Vec<u32>>(),
            );
        }
    }
    if faces_inwards(points, &polys, 0.97) {
        polys.iter_mut().for_each(|p| p.reverse());
        puv.iter_mut().for_each(|t| t.reverse());
    }
    (polys, uvs, puv)
}

fn hex_angles(rays: usize, subd: bool, s: f64) -> Vec<f64> {
    let mut angles: Vec<f64> = (0..rays)
        .map(|j| 2. * PI * j as f64 / rays as f64)
        .collect();
    if subd {
        let da = 0.012 * s / (0.5 * s / (PI / 6.).cos());
        for k in 0..6 {
            let a = k as f64 * PI / 3.;
            angles.extend([(a - da).rem_euclid(2. * PI), a + da]);
        }
    }
    let mut angles: Vec<f64> = angles.into_iter().map(|a| round_to(a, 12)).collect();
    angles.sort_by(f64::total_cmp);
    angles.dedup();
    angles
}

/// A hex head (ISO 4017) with a 30° chamfer on top, a small chamfer
/// below and the fillet at the shank.
pub fn build_hex_head(s: f64, k: f64, d: f64, hole_r: f64, rays: usize, subd: bool) -> HeadMesh {
    let rf = 0.06 * d;
    let cb = 0.02 * s; // bottom edge chamfer
    let r_t = 0.95 * 0.5 * s; // top chamfer circle, just inside the flats
    let t30 = 30f64.to_radians().tan();
    let sd = 0.012 * s;
    let angles = hex_angles(rays, subd, s);
    let mut pts = Pts::default();
    let mut grid = Vec::with_capacity(angles.len());
    for &th in &angles {
        let rh = hex_radius(s, th);
        let y_c = k - (rh - r_t) * t30;
        let mut ray: Vec<P2> = (0..5)
            .map(|q| {
                let a = 0.5 * PI * q as f64 / 4.; // fillet
                (hole_r + rf - rf * a.cos(), -rf + rf * a.sin())
            })
            .collect();
        ray.push((0.5 * (hole_r + rf + rh), 0.));
        if subd {
            ray.push((rh - cb - sd, 0.));
        }
        ray.push((rh - cb, 0.));
        ray.push((rh, cb));
        if subd {
            ray.extend([(rh, cb + sd), (rh, y_c - sd)]);
        }
        ray.push((rh, y_c));
        if subd {
            let f = sd / (rh - r_t).hypot(k - y_c);
            ray.push((rh - (rh - r_t) * f, y_c + (k - y_c) * f));
            ray.push((r_t + (rh - r_t) * f, k - (k - y_c) * f));
        }
        ray.push((r_t, k));
        if subd {
            ray.push((r_t - sd, k));
        }
        for f in [0.7, 0.4, 0.15, 0.] {
            ray.push((r_t * f, k));
        }
        let (cs, sn) = (th.cos(), th.sin());
        grid.push(
            ray.iter()
                .map(|&(r, y)| pts.add(r, y, cs, sn))
                .collect::<Vec<u32>>(),
        );
    }
    let (polys, uvs, puv) = assemble(&grid, &angles, &pts.points, false);
    let ring: Vec<u32> = grid.iter().map(|g| g[0]).collect();
    let ring_y = ring
        .iter()
        .map(|&i| pts.points[i as usize][1])
        .fold(f64::INFINITY, f64::min);
    HeadMesh {
        part: Part::from_lists(pts.points, polys, uvs, puv, Piece::Head),
        ring,
        ring_angles: angles,
        seat: 0.,
        ring_y,
        top: vec![(r_t, k), (0., k)],
        band: Some((0.40 * r_t, 0.92 * r_t)),
        slot_half: None,
    }
}

/// The nut's hex shell (outside), with its top surface and marking band.
pub struct Shell {
    pub part: Part,
    pub top: Vec<P2>,
    pub band: P2,
}

/// The nut's outer skin: faces from the countersink ring `r_c`, chamfers
/// on both sides, hex flanks. One ray per thread segment (`n`), so the
/// countersink rings meet the internal thread point for point.
pub fn build_nut_shell(s: f64, m: f64, r_c: f64, n: usize, subd: bool) -> Shell {
    let r_t = 0.95 * 0.5 * s;
    let t30 = 30f64.to_radians().tan();
    let sd = 0.012 * s;
    let angles: Vec<f64> = (0..n).map(|j| 2. * PI * j as f64 / n as f64).collect();
    let mut pts = Pts::default();
    let mut grid = Vec::with_capacity(n);
    for &th in &angles {
        let rh = hex_radius(s, th);
        let hc = (rh - r_t) * t30;
        let mut ray = vec![(r_c, 0.)];
        if subd {
            ray.push((r_c + sd, 0.));
        }
        ray.push((0.5 * (r_c + r_t), 0.));
        if subd {
            ray.push((r_t - sd, 0.));
        }
        ray.push((r_t, 0.));
        ray.push((rh, hc));
        if subd {
            ray.extend([(rh, hc + sd), (rh, m - hc - sd)]);
        }
        ray.push((rh, m - hc));
        ray.push((r_t, m));
        if subd {
            ray.push((r_t - sd, m));
        }
        ray.push((0.5 * (r_c + r_t), m));
        if subd {
            ray.push((r_c + sd, m));
        }
        ray.push((r_c, m));
        // The same angle arithmetic as the thread's rays, bit for bit.
        let (cs, sn) = (th.cos(), th.sin());
        grid.push(
            ray.iter()
                .map(|&(r, y)| pts.add(r, y, cs, sn))
                .collect::<Vec<u32>>(),
        );
    }
    let (polys, uvs, puv) = assemble(&grid, &angles, &pts.points, false);
    Shell {
        part: Part::from_lists(pts.points, polys, uvs, puv, Piece::Nut),
        top: vec![(r_t, m), (r_c, m)],
        band: (r_c + 0.12 * (r_t - r_c), r_t - 0.08 * (r_t - r_c)),
    }
}

/// A flat washer: inner edge slightly chamfered, outer edge rounded.
pub fn build_washer(d1: f64, d2: f64, h: f64, rays: usize, subd: bool) -> Shell {
    let (ri, ro) = (0.5 * d1, 0.5 * d2);
    let c = 0.08 * h;
    let rr = 0.25 * h;
    let sd = 0.04 * h;
    let mut prof = vec![(ri + c, 0.)];
    if subd {
        prof.push((ri + c + sd, 0.));
    }
    prof.push((0.5 * (ri + ro), 0.));
    for q in 0..4 {
        let a = -0.5 * PI + 0.5 * PI * q as f64 / 3.; // rounding, bottom outside
        prof.push((ro - rr + rr * a.cos(), rr + rr * a.sin()));
    }
    for q in 1..4 {
        let a = 0.5 * PI * q as f64 / 3.; // rounding, top outside
        prof.push((ro - rr + rr * a.cos(), h - rr + rr * a.sin()));
    }
    prof.push((0.5 * (ri + ro), h));
    if subd {
        prof.push((ri + c + sd, h));
    }
    prof.push((ri + c, h));
    prof.push((ri, h - c));
    if subd {
        prof.extend([(ri, h - c - sd), (ri, c + sd)]);
    }
    prof.push((ri, c));
    let angles: Vec<f64> = (0..rays)
        .map(|j| 2. * PI * j as f64 / rays as f64)
        .collect();
    let mut pts = Pts::default();
    let grid: Vec<Vec<u32>> = angles
        .iter()
        .map(|&th| {
            let (cs, sn) = (th.cos(), th.sin());
            prof.iter().map(|&(r, y)| pts.add(r, y, cs, sn)).collect()
        })
        .collect();
    let (polys, uvs, puv) = assemble(&grid, &angles, &pts.points, true);
    Shell {
        part: Part::from_lists(pts.points, polys, uvs, puv, Piece::Washer),
        top: vec![(ro - rr, h), (ri + c, h)],
        band: (ri + 0.15 * (ro - ri), ro - 0.2 * (ro - ri)),
    }
}
