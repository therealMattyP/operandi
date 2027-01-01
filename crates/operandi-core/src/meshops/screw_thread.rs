//! The Screw op's thread body (`meshop_screw.rs`): an ISO 68-1 thread (or
//! a sheet metal or wood thread form) as a helix, as stacked rings, or
//! left plain for low poly parts, with its ends shaped by the catalog's
//! envelopes and closed by caps.
//!
//! Ported from the author's own Modo screw kit (version 1.66.6,
//! `screw_core.py`), contributed by its author (GitHub #185), and
//! reworked for clean quads, UVs and free resolution. Y is the screw
//! axis, metres.
use crate::screw_fill::{CapFill, disc_fill, ring_quads};
use crate::screw_parts::{Part, Piece, clean_quad, point_key, round_to};
use crate::screw_uv::{CHART_CAP, CHART_INNER, CHART_THREAD};
use serde_json::Value;
use std::collections::HashMap;
use std::f64::consts::PI;

/// A build that can't go ahead.
pub type ScrewError = String;

/// One envelope point `[dy / d or null, r / d or "w"]` (see [`envelope`]).
pub type EnvPoint = (Option<f64>, Value);

/// 17/24 H: the ISO 68-1 external thread's depth (to d3) per pitch.
pub const THREAD_DEPTH: f64 = 0.61343;

/// A piecewise linear envelope `[(dy, r)]` in metres. Catalog values are
/// multiples of d; `r == "w"` is just under the root diameter, `dy ==
/// null` a 45° ramp from the previous point.
pub fn envelope(points: &[EnvPoint], d: f64, r_root: f64) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (dy, r) in points {
        let mut rr = match r {
            Value::String(s) if s == "w" => 0.97 * r_root,
            v => v.as_f64().unwrap_or(0.5) * d,
        };
        // The end face must lie inside the thread's root, or the clamped
        // end ring zigzags between root and envelope and can't be capped.
        // The kit's coarse ST pitches hit this with the dog point and the
        // threaded pin; there the face takes the "w" radius instead.
        if out.is_empty() && rr > r_root {
            rr = 0.97 * r_root;
        }
        let dd = match dy {
            Some(dy) => dy * d,
            None => match out.last() {
                None => 0.,
                Some(&(a, ra)) => a + (rr - ra).max(0.),
            },
        };
        out.push((dd, rr));
    }
    out
}

fn env_eval(env: Option<&[(f64, f64)]>, dy: f64) -> f64 {
    let Some(env) = env else {
        return f64::INFINITY;
    };
    if dy <= env[0].0 {
        return env[0].1;
    }
    for w in env.windows(2) {
        let ((a, ra), (b, rb)) = (w[0], w[1]);
        if dy <= b {
            if b - a < 1e-15 {
                return rb;
            }
            return ra + (rb - ra) * (dy - a) / (b - a);
        }
    }
    f64::INFINITY
}

pub fn env_length(env: &[(f64, f64)]) -> f64 {
    env.last().map_or(0., |e| e.0)
}

/// How a thread body's end is closed.
#[derive(Clone, Debug)]
pub enum Cap {
    Flat,
    /// A cup point: a cone of radius `r`, `depth` deep.
    Cup {
        r: f64,
        depth: f64,
    },
    /// A hex socket (set screws): across flats `sw`, `depth` deep.
    HexSocket {
        sw: f64,
        depth: f64,
    },
}

/// An internal thread (nut, standoff): radius between `r_lo` and `r_hi`,
/// countersink radius `r_c` at both faces, both ends left open.
#[derive(Clone, Copy, Debug)]
pub struct Internal {
    pub r_lo: f64,
    pub r_hi: f64,
    pub r_c: f64,
    pub tan_c: f64,
}

/// How the thread is modelled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreadMode {
    /// A real helix.
    Helix,
    /// Grooves as closed rings: cheaper, every edge loop closed.
    Rings,
    /// No thread: the major diameter with the end shapes (low poly; a
    /// normal map can carry the thread).
    Plain,
}

/// A thread profile: depth and flank half angle, in metres and radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThreadForm {
    pub depth: f64,
    pub half_angle: f64,
    /// Width of the flat crest, as a share of the pitch.
    pub crest: f64,
}
impl ThreadForm {
    /// ISO 68-1 for pitch `p`.
    pub fn metric(p: f64) -> Self {
        Self {
            depth: THREAD_DEPTH * p,
            half_angle: 30f64.to_radians(),
            crest: 1. / 8.,
        }
    }
}

pub struct BodySpec<'a> {
    pub d: f64,
    pub p: f64,
    pub form: ThreadForm,
    pub y0: f64,
    pub y1: f64,
    pub segments: usize,
    pub mode: ThreadMode,
    /// Points on each flank between crest and root (0 to 4).
    pub flank_points: usize,
    pub bottom_env: Option<&'a [EnvPoint]>,
    pub top_env: Option<&'a [EnvPoint]>,
    pub runout_to: Option<f64>,
    pub bottom_cap: Option<Cap>,
    pub top_cap: Option<Cap>,
    pub fill: CapFill,
    pub end_len: f64,
    pub top_len: f64,
    pub top_piece: Piece,
    pub subd: bool,
    pub internal: Option<Internal>,
}
impl BodySpec<'_> {
    pub fn new(d: f64, p: f64, y0: f64, y1: f64, segments: usize) -> Self {
        BodySpec {
            d,
            p,
            form: ThreadForm::metric(p),
            y0,
            y1,
            segments,
            mode: ThreadMode::Helix,
            flank_points: 2,
            bottom_env: None,
            top_env: None,
            runout_to: None,
            bottom_cap: None,
            top_cap: None,
            fill: CapFill::Quads,
            end_len: 0.,
            top_len: 0.,
            top_piece: Piece::Thread,
            subd: false,
            internal: None,
        }
    }
}

/// A thread body and, when its top was left open, the top ring to join a
/// head or shank to (point ids in angle order, starting at angle 0).
pub struct Body {
    pub part: Part,
    pub top_ring: Option<Vec<u32>>,
    /// The ring at the bottom, when it was left open (`bottom_cap` None).
    pub bottom_ring: Option<Vec<u32>>,
}

/// One profile row: position in the pitch, depth share (1 = crest) and
/// its length along the profile from the pitch's first row.
#[derive(Clone, Copy, Debug)]
struct Row {
    u: f64,
    rel: f64,
    v: f64,
}

/// The values every step of [`build_iso_body`] shares.
struct ThreadFrame<'s, 'a> {
    s: &'s BodySpec<'a>,
    n: usize,
    r_root: f64,
    depth: f64,
    /// Rows per pitch (Helix, Rings) or the whole body's rows (Plain,
    /// with `u` as the height).
    profile: Vec<Row>,
    /// Profile length of one pitch.
    pitch_v: f64,
    bot: Option<Vec<(f64, f64)>>,
    top: Option<Vec<(f64, f64)>>,
    run_a: Option<f64>,
    cs: Vec<f64>,
    sn: Vec<f64>,
}

impl<'s, 'a> ThreadFrame<'s, 'a> {
    fn new(s: &'s BodySpec<'a>) -> Self {
        let n = s.segments;
        let (d, p) = (s.d, s.p);
        let r_maj = 0.5 * d;
        let mut depth = s.form.depth;
        let mut r_root = r_maj - depth;
        if let Some(int) = s.internal {
            r_root = int.r_lo;
            depth = int.r_hi - int.r_lo;
        }
        let bot = s
            .bottom_env
            .filter(|e| !e.is_empty())
            .map(|e| envelope(e, d, r_root));
        let top = s
            .top_env
            .filter(|e| !e.is_empty())
            .map(|e| envelope(e, d, r_root));
        let (profile, pitch_v) = match s.mode {
            ThreadMode::Plain => (plain_rows(s, bot.as_deref(), top.as_deref()), 0.),
            _ => thread_profile(p, depth, &s.form, s.flank_points, s.subd),
        };
        let th: Vec<f64> = (0..n).map(|j| 2. * PI * j as f64 / n as f64).collect();
        ThreadFrame {
            s,
            n,
            r_root,
            depth,
            profile,
            pitch_v,
            bot,
            top,
            run_a: s.runout_to.map(|r| r - 2.5 * p),
            cs: th.iter().map(|t| t.cos()).collect(),
            sn: th.iter().map(|t| t.sin()).collect(),
        }
    }

    /// The thread's radius at height `cy` for profile depth `rel`, cut by
    /// the run-out, the envelopes or (inside) the countersinks.
    fn radius(&self, cy: f64, rel: f64) -> f64 {
        let s = self.s;
        let (y0, y1) = (s.y0, s.y1);
        let mut r = self.r_root + rel * self.depth;
        if let Some(int) = s.internal {
            let c = int.r_c - (cy - y0).min(y1 - cy) * int.tan_c;
            return if c > r { c } else { r };
        }
        if let (Some(run_a), Some(runout_to)) = (self.run_a, s.runout_to)
            && cy > run_a
        {
            let r_maj = 0.5 * s.d;
            let lo =
                self.r_root + (r_maj - self.r_root) * ((cy - run_a) / (runout_to - run_a)).min(1.);
            if r < lo {
                r = lo;
            }
        }
        let hb = env_eval(self.bot.as_deref(), cy - y0);
        if r > hb {
            r = hb;
        }
        if self.top.is_some() {
            let ht = env_eval(self.top.as_deref(), y1 - cy);
            if r > ht {
                r = ht;
            }
        }
        r
    }

    fn point(&self, j: usize, y: f64, r: f64) -> [f64; 3] {
        [r * self.cs[j], y, -r * self.sn[j]]
    }

    fn helix(&self) -> bool {
        self.s.mode == ThreadMode::Helix
    }
}

/// Profile rows per pitch: crest at u = 0, straight flanks at the form's
/// angle with `flank` points between crest and root, SubD support rows
/// at crest and root when `subd`. Also returns one pitch's length along
/// the profile.
fn thread_profile(
    p: f64,
    depth: f64,
    form: &ThreadForm,
    flank: usize,
    subd: bool,
) -> (Vec<Row>, f64) {
    let c0 = 0.5 * form.crest * p;
    // A flank never takes more than 45 % of the pitch.
    let run = (depth * form.half_angle.tan()).min(0.45 * p - c0).max(0.);
    let f0 = c0 + run; // start of the root
    let f1 = p - f0;
    let c1 = p - c0;
    let rel_at = |u: f64| {
        if u <= c0 || u >= c1 {
            1.
        } else if u < f0 {
            1. - (u - c0) / (f0 - c0)
        } else if u <= f1 {
            0.
        } else {
            (u - f1) / (c1 - f1)
        }
    };
    let mut us = vec![c0];
    us.extend((1..=flank).map(|i| c0 + (f0 - c0) * i as f64 / (flank as f64 + 1.)));
    us.push(f0);
    if flank > 0 {
        us.push(0.5 * p);
    }
    us.push(f1);
    us.extend((1..=flank).map(|i| f1 + (c1 - f1) * i as f64 / (flank as f64 + 1.)));
    us.push(c1);
    if subd {
        let e = 0.035 * p; // SubD support edges at crest and root
        us.extend([c0 + e, f0 - e, f0 + e, f1 - e, f1 + e, c1 - e]);
    }
    let mut us: Vec<f64> = us.into_iter().map(|u| round_to(u, 15)).collect();
    us.sort_by(f64::total_cmp);
    us.dedup();
    let mut rows: Vec<Row> = Vec::with_capacity(us.len());
    let mut v = 0.;
    for &u in &us {
        let rel = rel_at(u);
        if let Some(prev) = rows.last() {
            v += (u - prev.u).hypot((rel - prev.rel) * depth);
        }
        rows.push(Row { u, rel, v });
    }
    let (first, last) = (rows[0], rows[rows.len() - 1]);
    let pitch_v = v + (p + first.u - last.u).hypot((first.rel - last.rel) * depth);
    (rows, pitch_v)
}

/// Plain mode: rows only where the envelopes bend (with SubD support
/// rows beside them), the radius left at the crest.
fn plain_rows(s: &BodySpec, bot: Option<&[(f64, f64)]>, top: Option<&[(f64, f64)]>) -> Vec<Row> {
    let (y0, y1) = (s.y0, s.y1);
    let mut ys = vec![y0, y1];
    ys.extend(bot.into_iter().flatten().map(|e| y0 + e.0));
    ys.extend(top.into_iter().flatten().map(|e| y1 - e.0));
    if s.subd {
        let e = 0.03 * s.d;
        let extra: Vec<f64> = ys.iter().flat_map(|&y| [y - e, y + e]).collect();
        ys.extend(extra);
    }
    let mut ys: Vec<f64> = ys.into_iter().map(|y| y.clamp(y0, y1)).collect();
    ys.sort_by(f64::total_cmp);
    // Rows closer than this merge; the ends keep their exact heights so
    // the caps find their rings.
    let tol = 1e-9 * s.d;
    let mut out: Vec<f64> = Vec::with_capacity(ys.len());
    for y in ys {
        match out.last_mut() {
            Some(last) if y - *last < tol => {
                if y == y1 {
                    *last = y1;
                }
            }
            _ => out.push(y),
        }
    }
    let ys = out;
    ys.into_iter().map(|u| Row { u, rel: 1., v: 0. }).collect()
}

/// The thread's grid of points, equal points merged, with each row's
/// profile length.
struct ThreadGrid {
    key_index: HashMap<[u64; 3], u32>,
    points: Vec<[f64; 3]>,
    grid: Vec<Vec<u32>>,
    /// Profile length of each (row, column) point.
    vs: Vec<Vec<f64>>,
    /// Rows that get side quads.
    k_rows: usize,
}

fn thread_grid(f: &ThreadFrame) -> ThreadGrid {
    let s = f.s;
    let (n, p, y0, y1) = (f.n, s.p, s.y0, s.y1);
    let rr = f.profile.len();
    let (rows, k_rows) = match s.mode {
        ThreadMode::Plain => (rr, rr - 1),
        _ => {
            let pitches = ((y1 - y0) / p).ceil() as usize + 4;
            let k = pitches * rr;
            (if f.helix() { k + rr + 2 } else { k + 1 }, k)
        }
    };
    let ya = y0 - 2. * p;
    let mut key_index: HashMap<[u64; 3], u32> = HashMap::new();
    let mut points: Vec<[f64; 3]> = Vec::new();
    let mut grid: Vec<Vec<u32>> = Vec::with_capacity(rows);
    let mut vs: Vec<Vec<f64>> = Vec::with_capacity(rows);
    for k in 0..rows {
        let (q, si) = (k / rr, k % rr);
        let row = f.profile[si];
        let base_y = match s.mode {
            ThreadMode::Plain => row.u,
            _ => ya + q as f64 * p + row.u,
        };
        let base_v = q as f64 * f.pitch_v + row.v;
        let mut ids = Vec::with_capacity(n);
        let mut vrow = Vec::with_capacity(n);
        for j in 0..n {
            let t = if f.helix() { j as f64 / n as f64 } else { 0. };
            let cy = (base_y + p * t).clamp(y0, y1);
            let pt = f.point(j, cy, f.radius(cy, row.rel));
            ids.push(*key_index.entry(point_key(pt)).or_insert_with(|| {
                points.push(pt);
                points.len() as u32 - 1
            }));
            vrow.push(base_v + f.pitch_v * t);
        }
        grid.push(ids);
        vs.push(vrow);
    }
    let mut g = ThreadGrid {
        key_index,
        points,
        grid,
        vs,
        k_rows,
    };
    if !f.helix() {
        measure_rows(&mut g);
    }
    g
}

/// Rings and Plain: each row's profile length, measured along column 0.
fn measure_rows(g: &mut ThreadGrid) {
    let mut v = 0.;
    let mut prev: Option<[f64; 3]> = None;
    for (k, row) in g.grid.iter().enumerate() {
        let p = g.points[row[0] as usize];
        if let Some(q) = prev {
            v += (p[1] - q[1]).hypot(p[0].hypot(p[2]) - q[0].hypot(q[2]));
        }
        prev = Some(p);
        g.vs[k].iter_mut().for_each(|x| *x = v);
    }
}

/// The thread's side: quads between neighbouring rows, each corner with
/// its profile length for the UVs, and their pieces.
fn thread_side(f: &ThreadFrame, g: &ThreadGrid) -> Part {
    let s = f.s;
    let (n, y0, y1) = (f.n, s.y0, s.y1);
    // Column n is column 0 of the row one pitch up (helix) or of the same
    // row (rings), with its profile length one pitch further.
    let shift = if f.helix() { f.profile.len() } else { 0 };
    let at = |k: usize, j: usize| -> (u32, f64) {
        if j >= n {
            let v = if f.helix() {
                g.vs[k][n - 1] + f.pitch_v / n as f64
            } else {
                g.vs[k][0]
            };
            (g.grid[k + shift][j - n], v)
        } else {
            (g.grid[k][j], g.vs[k][j])
        }
    };
    let chart = if s.internal.is_some() {
        CHART_INNER
    } else {
        CHART_THREAD
    };
    let mut body = Part {
        points: g.points.clone(),
        ..Default::default()
    };
    for k in 0..g.k_rows {
        for j in 0..n {
            let quad = [at(k, j), at(k, j + 1), at(k + 1, j + 1), at(k + 1, j)];
            let Some(corners) = clean_quad(&quad) else {
                continue;
            };
            let cy = corners
                .iter()
                .map(|c| body.points[c.0 as usize][1])
                .sum::<f64>()
                / corners.len() as f64;
            let piece = if cy < y0 + s.end_len {
                Piece::End
            } else if s.top_len != 0. && cy > y1 - s.top_len {
                s.top_piece
            } else {
                Piece::Thread
            };
            let ids = corners.iter().map(|c| c.0).collect();
            let hints: Vec<f64> = corners.iter().map(|c| c.1).collect();
            body.push_poly(ids, Some(&hints), piece, chart);
        }
    }
    body
}

/// The ring of existing points at height `y` and radius `r`, if every
/// column has one.
fn thread_ring(f: &ThreadFrame, g: &ThreadGrid, y: f64, r: f64) -> Option<Vec<u32>> {
    (0..f.n)
        .map(|j| g.key_index.get(&point_key(f.point(j, y, r))).copied())
        .collect()
}

fn new_point(body: &mut Part, p: [f64; 3]) -> u32 {
    body.points.push(p);
    body.points.len() as u32 - 1
}

/// The polygons that close the ring `rg` (at `y`, radius `r`) as `spec`
/// says; `sign` points away from the body.
fn cap_polys(
    f: &ThreadFrame,
    body: &mut Part,
    rg: &[u32],
    y: f64,
    spec: &Cap,
    sign: f64,
) -> Vec<Vec<u32>> {
    let (n, fill, subd) = (f.n, f.s.fill, f.s.subd);
    match spec {
        Cap::Flat => disc_fill(body, rg, &|_| y, fill, subd, true),
        Cap::Cup { r: ri, depth } => {
            let inner: Vec<u32> = (0..n)
                .map(|j| new_point(body, f.point(j, y, *ri)))
                .collect();
            let (ri, depth) = (*ri, *depth);
            let cone = move |rr: f64| y - sign * depth * (1. - rr / ri).max(0.);
            let mut cap = ring_quads(rg, &inner);
            cap.extend(disc_fill(body, &inner, &cone, fill, false, false));
            cap
        }
        Cap::HexSocket { sw, depth: t } => {
            let hexr: Vec<f64> = (0..n)
                .map(|j| {
                    let th = 2. * PI * j as f64 / n as f64;
                    0.5 * sw / ((th % (PI / 3.)) - PI / 6.).cos()
                })
                .collect();
            let top_ring: Vec<u32> = (0..n)
                .map(|j| new_point(body, f.point(j, y, hexr[j])))
                .collect();
            let yb = y - sign * t;
            let bot_ring: Vec<u32> = (0..n)
                .map(|j| new_point(body, f.point(j, yb, hexr[j])))
                .collect();
            let rh = 0.5 * sw / (PI / 6.).cos();
            let cone_h = rh * 31f64.to_radians().tan();
            let cone = move |rr: f64| yb - sign * cone_h * (1. - rr / rh).max(0.);
            let mut cap = ring_quads(rg, &top_ring);
            cap.extend(ring_quads(&top_ring, &bot_ring));
            cap.extend(disc_fill(body, &bot_ring, &cone, fill, false, false));
            cap
        }
    }
}

/// Closes the body at `y` (radius `r`) as `spec` says.
fn add_cap(
    f: &ThreadFrame,
    g: &ThreadGrid,
    body: &mut Part,
    (y, r): (f64, f64),
    spec: &Option<Cap>,
    sign: f64,
    piece: Piece,
) -> Result<(), ScrewError> {
    let Some(spec) = spec else {
        return Ok(());
    };
    if r <= 1e-12 {
        return Ok(());
    }
    let Some(rg) = thread_ring(f, g, y, r) else {
        return Err(format!("Thread end not closed (y={y:.4})"));
    };
    for c in cap_polys(f, body, &rg, y, spec, sign) {
        body.push_poly(c, None, piece, CHART_CAP);
    }
    Ok(())
}

/// A closed thread body from `y0` (tip) to `y1` (unless a cap is None).
///
/// A helical grid: row k is a profile point, column j an angle. Point (k,
/// N) is the same as (k+R, 0), so the screw surface runs on without a seam.
/// (Rings: point (k, N) is (k, 0).) At the ends the points are clamped to
/// y0/y1 and pulled to one radius by the envelope; exact duplicates then
/// merge into a clean ring that is closed with a cap.
pub fn build_iso_body(s: &BodySpec) -> Result<Body, ScrewError> {
    let f = ThreadFrame::new(s);
    let g = thread_grid(&f);
    let mut body = thread_side(&f, &g);
    let r_bot = f.radius(s.y0, 0.);
    let r_top = f.radius(s.y1, 1.);
    let end = if s.mode == ThreadMode::Plain {
        f.radius(s.y0, 1.)
    } else {
        r_bot
    };
    add_cap(
        &f,
        &g,
        &mut body,
        (s.y0, end),
        &s.bottom_cap,
        -1.,
        Piece::End,
    )?;
    add_cap(
        &f,
        &g,
        &mut body,
        (s.y1, r_top),
        &s.top_cap,
        1.,
        s.top_piece,
    )?;
    let top_ring = if s.top_cap.is_none() {
        thread_ring(&f, &g, s.y1, r_top)
    } else {
        None
    };
    let bottom_ring = if s.bottom_cap.is_none() {
        thread_ring(&f, &g, s.y0, end)
    } else {
        None
    };
    Ok(Body {
        part: body,
        top_ring,
        bottom_ring,
    })
}
