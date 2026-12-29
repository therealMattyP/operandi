//! The Screw op's geometry core (`meshop_screw.rs`): the catalog, the
//! ISO thread body and how a screw, nut, washer or standoff is put
//! together from it.
//!
//! Ported from Leonard's own Modo kit (Quadratkollektiv) "qk screws" (qk CAD
//! 1.66.6, `screws/lib/screw_core.py`), contributed by its author
//! (GitHub #185). Coordinates as in the kit: Y is the screw axis, metres.
//! All the shapes are built as one closed, watertight body.
use crate::screw_heads::{self, HeadMesh};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::f64::consts::PI;
use std::sync::LazyLock;

/// A build that can't go ahead (unknown size, part not made in a size).
pub type ScrewError = String;

// ==========================================================================
// Catalog (screw_catalog.json, the kit's own data file)
// ==========================================================================

#[derive(Debug, Deserialize)]
pub struct Size {
    pub d: f64,
    #[serde(rename = "P")]
    pub p: f64,
    pub sw_innen: f64,
    pub torx: String,
}

/// One envelope point `[dy / d or null, r / d or "w"]` (see [`envelope`]).
pub type EnvPoint = (Option<f64>, Value);

#[derive(Debug, Deserialize)]
pub struct IsoTop {
    pub huelle: Option<Vec<EnvPoint>>,
    pub antrieb: Option<String>,
    pub antrieb_tiefe_d: Option<f64>,
}

#[derive(Debug, Deserialize)]
pub struct Procedural {
    pub profil: Vec<[f64; 2]>,
    pub antrieb: Option<String>,
    pub boden: f64,
    pub kegel: f64,
    pub schlitz: Option<[f64; 2]>,
    pub riffel: Option<[f64; 2]>,
    pub senkung: Option<f64>,
    #[serde(default)]
    pub torx_stufe: i64,
    #[serde(default)]
    pub skalierung: HashMap<String, f64>,
    pub senk_hoehe: Option<f64>,
    #[serde(default)]
    pub sw_mm: HashMap<String, f64>,
    #[serde(default)]
    pub kreuz_mm: HashMap<String, f64>,
    pub raendel: Option<[f64; 4]>,
}

#[derive(Debug, Deserialize)]
pub struct HexSpec {
    pub masse_mm: HashMap<String, [f64; 2]>,
}

#[derive(Debug, Deserialize)]
pub struct Head {
    pub key: String,
    pub name: String,
    #[serde(default)]
    pub serrated: bool,
    pub typ: String,
    pub norm: Option<String>,
    pub norm_nach_ende: Option<BTreeMap<String, String>>,
    pub iso_oben: Option<IsoTop>,
    pub enden: Option<Vec<String>>,
    pub laenge_d: Option<[f64; 2]>,
    #[serde(default)]
    pub laenge_mm: HashMap<String, [f64; 2]>,
    pub prozedural: Option<Procedural>,
    pub sechskant: Option<HexSpec>,
}

#[derive(Debug, Deserialize)]
pub struct Cup {
    pub r_d: f64,
    pub tiefe_d: f64,
}

#[derive(Debug, Deserialize)]
pub struct End {
    pub key: String,
    pub huelle: Vec<EnvPoint>,
    pub napf: Option<Cup>,
}

#[derive(Debug, Deserialize)]
pub struct PartTable<T> {
    pub norm: String,
    pub kurz: String,
    pub masse_mm: HashMap<String, T>,
}

#[derive(Debug, Deserialize)]
pub struct Material {
    pub key: String,
    pub festigkeit: String,
}

#[derive(Debug, Deserialize)]
pub struct Catalog {
    pub groessen: HashMap<String, Size>,
    pub vorzugslaengen_mm: Vec<f64>,
    pub koepfe: Vec<Head>,
    pub enden: Vec<End>,
    pub torx: HashMap<String, [f64; 2]>,
    pub herstellerzeichen: String,
    pub festigkeitsklasse: String,
    pub muttern: PartTable<[f64; 2]>,
    pub scheiben: PartTable<[f64; 3]>,
    pub scheiben_gross: PartTable<[f64; 3]>,
    pub abstandsbolzen: PartTable<f64>,
    pub materialien: Vec<Material>,
}

/// The thread sizes in the catalog's order. The op stores an index into
/// it, so new sizes go at the end (as in the kit).
pub const SIZES: &[&str] = &[
    "M1", "M2", "M3", "M4", "M5", "M6", "M8", "M10", "M12", "M2.5", "ST2.9", "ST3.5", "ST3.9",
    "ST4.2", "ST4.8",
];

pub static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    serde_json::from_str(include_str!("screw_catalog.json"))
        .expect("the bundled screw catalog parses")
});

impl Catalog {
    pub fn head(&self, i: u32) -> &Head {
        &self.koepfe[(i as usize).min(self.koepfe.len() - 1)]
    }
    pub fn end(&self, i: u32) -> &End {
        &self.enden[(i as usize).min(self.enden.len() - 1)]
    }
    fn end_by_key(&self, key: &str) -> Option<&End> {
        self.enden.iter().find(|e| e.key == key)
    }
    /// The head's norm for this end ("-" when it has none).
    pub fn norm_of(&self, head: &Head, end: &End) -> String {
        match &head.norm_nach_ende {
            Some(by_end) => by_end.get(&end.key).cloned().unwrap_or_else(|| "-".into()),
            None => head.norm.clone().unwrap_or_else(|| "-".into()),
        }
    }
    pub fn length_range_mm(&self, iso: &str, head: &Head) -> (f64, f64) {
        let d = self.groessen[iso].d;
        if let Some(over) = head.laenge_mm.get(iso) {
            return (over[0], over[1]);
        }
        let [lo, hi] = head.laenge_d.unwrap_or([1., 10.]);
        ((lo * d).max(2.), hi * d)
    }
    pub fn allowed_lengths_mm(&self, iso: &str, head: &Head) -> Vec<f64> {
        let (lo, hi) = self.length_range_mm(iso, head);
        self.vorzugslaengen_mm
            .iter()
            .copied()
            .filter(|&l| lo - 1e-9 <= l && l <= hi + 1e-9)
            .collect()
    }
}

// ==========================================================================
// Mesh pieces
// ==========================================================================

/// Which piece of the part a polygon belongs to (the polygon's part tag).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Piece {
    Thread,
    End,
    Head,
    Marking,
    Nut,
    Washer,
}
impl Piece {
    pub fn name(self) -> &'static str {
        match self {
            Self::Thread => "Thread",
            Self::End => "End",
            Self::Head => "Head",
            Self::Marking => "Marking",
            Self::Nut => "Nut",
            Self::Washer => "Washer",
        }
    }
}

/// A polygon mesh: points, polygons, UVs per corner and a piece per
/// polygon (the kit's `Part`).
#[derive(Clone, Debug, Default)]
pub struct Part {
    pub points: Vec<[f64; 3]>,
    pub polys: Vec<Vec<u32>>,
    pub uvs: Vec<[f64; 2]>,
    pub poly_uvs: Vec<Vec<Option<u32>>>,
    pub piece: Vec<Piece>,
}
impl Part {
    pub fn ymin(&self) -> f64 {
        self.points
            .iter()
            .map(|p| p[1])
            .fold(f64::INFINITY, f64::min)
    }
    pub fn ymax(&self) -> f64 {
        self.points
            .iter()
            .map(|p| p[1])
            .fold(f64::NEG_INFINITY, f64::max)
    }
    /// Adds `other`, moved up by `dy`, its polygons tagged `piece` (or
    /// keeping their own).
    pub fn append(&mut self, other: &Part, piece: Option<Piece>, dy: f64) {
        let base = self.points.len() as u32;
        let uv_base = self.uvs.len() as u32;
        self.points
            .extend(other.points.iter().map(|&[x, y, z]| [x, y + dy, z]));
        self.uvs.extend_from_slice(&other.uvs);
        for (i, poly) in other.polys.iter().enumerate() {
            self.polys.push(poly.iter().map(|v| v + base).collect());
            self.poly_uvs.push(
                other.poly_uvs[i]
                    .iter()
                    .map(|t| t.map(|t| t + uv_base))
                    .collect(),
            );
            self.piece.push(piece.unwrap_or(other.piece[i]));
        }
    }
    pub fn flip(&mut self) {
        self.polys.iter_mut().for_each(|p| p.reverse());
        self.poly_uvs.iter_mut().for_each(|t| t.reverse());
    }
    /// A part from a head or shell builder's lists, all one piece.
    pub fn from_lists(
        points: Vec<[f64; 3]>,
        polys: Vec<Vec<u32>>,
        uvs: Vec<[f64; 2]>,
        poly_uvs: Vec<Vec<u32>>,
        piece: Piece,
    ) -> Self {
        let piece = vec![piece; polys.len()];
        let poly_uvs = poly_uvs
            .into_iter()
            .map(|t| t.into_iter().map(Some).collect())
            .collect();
        Self {
            points,
            polys,
            uvs,
            poly_uvs,
            piece,
        }
    }
}

/// A point's exact key, with -0.0 and 0.0 equal (as Python's float keys).
pub fn point_key(p: [f64; 3]) -> [u64; 3] {
    p.map(|c| (c + 0.0).to_bits())
}

/// Points that are equal bit for bit become one, and polygons that
/// collapse are dropped (the kit's merge by distance with tolerance 0).
pub fn merge_exact(mesh: Part) -> Part {
    let mut seen: HashMap<[u64; 3], u32> = HashMap::new();
    let mut points = Vec::new();
    let remap: Vec<u32> = mesh
        .points
        .iter()
        .map(|&p| {
            *seen.entry(point_key(p)).or_insert_with(|| {
                points.push(p);
                points.len() as u32 - 1
            })
        })
        .collect();
    let mut out = Part {
        points,
        uvs: mesh.uvs,
        ..Default::default()
    };
    for ((poly, puv), piece) in mesh.polys.iter().zip(&mesh.poly_uvs).zip(&mesh.piece) {
        let mut vi: Vec<u32> = Vec::with_capacity(poly.len());
        let mut ti = Vec::with_capacity(poly.len());
        for (&v, &t) in poly.iter().zip(puv) {
            let v = remap[v as usize];
            if vi.last() == Some(&v) {
                continue;
            }
            vi.push(v);
            ti.push(t);
        }
        while vi.len() > 1 && vi[0] == vi[vi.len() - 1] {
            vi.pop();
            ti.pop();
        }
        if distinct(&vi) < 3 {
            continue;
        }
        out.polys.push(vi);
        out.poly_uvs.push(ti);
        out.piece.push(*piece);
    }
    out
}

pub fn distinct(v: &[u32]) -> usize {
    let mut s = v.to_vec();
    s.sort_unstable();
    s.dedup();
    s.len()
}

/// Python's `round(x, digits)` closely enough to merge values that differ
/// only in their last bits.
pub fn round_to(x: f64, digits: i32) -> f64 {
    let s = 10f64.powi(digits);
    (x * s).round() / s
}

/// A closed polygon's corners with a repeated neighbour (and a repeated
/// first/last corner, once) left out; `None` when fewer than 3 distinct
/// corners remain. Shared by every polar-grid builder of the kit.
pub fn clean_quad<T: Copy>(corners: &[(u32, T)]) -> Option<Vec<(u32, T)>> {
    let mut out: Vec<(u32, T)> = Vec::with_capacity(4);
    for &c in corners {
        if out.last().is_some_and(|l| l.0 == c.0) {
            continue;
        }
        out.push(c);
    }
    if out.len() > 1 && out[0].0 == out[out.len() - 1].0 {
        out.pop();
    }
    let ids: Vec<u32> = out.iter().map(|c| c.0).collect();
    (distinct(&ids) >= 3).then_some(out)
}

// ==========================================================================
// ISO thread (procedural)
// ==========================================================================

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
        // threaded pin (open edges in qk screws 3.0 too); there the face
        // takes the "w" radius instead.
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

fn env_length(env: &[(f64, f64)]) -> f64 {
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
/// countersink radius `r_c` at both faces, normals towards the axis, both
/// ends left open.
#[derive(Clone, Copy, Debug)]
pub struct Internal {
    pub r_lo: f64,
    pub r_hi: f64,
    pub r_c: f64,
    pub tan_c: f64,
}

pub struct BodySpec<'a> {
    pub d: f64,
    pub p: f64,
    pub y0: f64,
    pub y1: f64,
    pub segments: usize,
    pub bottom_env: Option<&'a [EnvPoint]>,
    pub top_env: Option<&'a [EnvPoint]>,
    pub runout_to: Option<f64>,
    pub bottom_cap: Option<Cap>,
    pub top_cap: Option<Cap>,
    pub uvs: bool,
    pub end_len: f64,
    pub top_len: f64,
    pub top_piece: Piece,
    pub collar_radius: Option<f64>,
    pub subd: bool,
    pub internal: Option<Internal>,
}
impl BodySpec<'_> {
    fn new(d: f64, p: f64, y0: f64, y1: f64, segments: usize) -> Self {
        BodySpec {
            d,
            p,
            y0,
            y1,
            segments,
            bottom_env: None,
            top_env: None,
            runout_to: None,
            bottom_cap: None,
            top_cap: None,
            uvs: true,
            end_len: 0.,
            top_len: 0.,
            top_piece: Piece::Thread,
            collar_radius: None,
            subd: false,
            internal: None,
        }
    }
}

/// A thread body and, when its top was left open, the top ring to weld a
/// head to (point ids in angle order, with their angles).
pub struct Body {
    pub part: Part,
    pub top_ring: Option<(Vec<u32>, Vec<f64>)>,
}

const THREAD_DEPTH: f64 = 0.61343; // 17/24 H, external thread d3

/// The values every step of [`build_iso_body`] shares: the thread's
/// profile rows, its envelopes and the angles of its columns.
struct ThreadFrame<'s, 'a> {
    s: &'s BodySpec<'a>,
    n: usize,
    r_root: f64,
    depth: f64,
    /// Profile rows per pitch (u, rel).
    profile: Vec<(f64, f64)>,
    bot: Option<Vec<(f64, f64)>>,
    top: Option<Vec<(f64, f64)>>,
    run_a: Option<f64>,
    r_coll: f64,
    th: Vec<f64>,
    cs: Vec<f64>,
    sn: Vec<f64>,
}

impl<'s, 'a> ThreadFrame<'s, 'a> {
    fn new(s: &'s BodySpec<'a>) -> Self {
        let n = s.segments;
        let (d, p) = (s.d, s.p);
        let r_maj = 0.5 * d;
        let mut depth = THREAD_DEPTH * p;
        let mut r_root = r_maj - depth;
        if let Some(int) = s.internal {
            r_root = int.r_lo;
            depth = int.r_hi - int.r_lo;
        }
        let profile = thread_profile(p, depth, s.subd);
        let bot = s
            .bottom_env
            .filter(|e| !e.is_empty())
            .map(|e| envelope(e, d, r_root));
        let top = s
            .top_env
            .filter(|e| !e.is_empty())
            .map(|e| envelope(e, d, r_root));
        let run_a = s.runout_to.map(|r| r - 2.5 * p);
        let r_coll = r_maj.max(s.collar_radius.unwrap_or(0.));
        let th: Vec<f64> = (0..n).map(|j| 2. * PI * j as f64 / n as f64).collect();
        let cs: Vec<f64> = th.iter().map(|t| t.cos()).collect();
        let sn: Vec<f64> = th.iter().map(|t| t.sin()).collect();
        ThreadFrame {
            s,
            n,
            r_root,
            depth,
            profile,
            bot,
            top,
            run_a,
            r_coll,
            th,
            cs,
            sn,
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
            let lo = self.r_root
                + (self.r_coll - self.r_root) * ((cy - run_a) / (runout_to - run_a)).min(1.);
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
}

/// Profile rows per pitch (u, rel): crest at u = 0, 60° flanks, with
/// SubD support rows at crest and root when `subd`.
fn thread_profile(p: f64, depth: f64, subd: bool) -> Vec<(f64, f64)> {
    let tan30 = 30f64.to_radians().tan();
    let c0 = p / 16.;
    let f0 = c0 + depth * tan30; // start of the root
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
    let sub = 2;
    let mut us = vec![c0];
    us.extend((1..=sub).map(|i| c0 + (f0 - c0) * i as f64 / (sub as f64 + 1.)));
    us.extend([f0, 0.5 * p, f1]);
    us.extend((1..=sub).map(|i| f1 + (c1 - f1) * i as f64 / (sub as f64 + 1.)));
    us.push(c1);
    if subd {
        let e = 0.035 * p; // SubD support edges at crest and root
        us.extend([c0 + e, f0 - e, f0 + e, f1 - e, f1 + e, c1 - e]);
    }
    let mut us: Vec<f64> = us.into_iter().map(|u| round_to(u, 15)).collect();
    us.sort_by(f64::total_cmp);
    us.dedup();
    us.iter().map(|&u| (u, rel_at(u))).collect()
}

/// The thread's helical grid of points, equal points merged.
struct ThreadGrid {
    key_index: HashMap<[u64; 3], u32>,
    points: Vec<[f64; 3]>,
    grid: Vec<Vec<u32>>,
    /// Rows that get side quads.
    k_rows: usize,
}

fn thread_grid(f: &ThreadFrame) -> ThreadGrid {
    let s = f.s;
    let (n, p, y0, y1) = (f.n, s.p, s.y0, s.y1);
    let rr = f.profile.len();
    let ya = y0 - 2. * p;
    let pitches = ((y1 - y0) / p).ceil() as usize + 4;
    let k_rows = pitches * rr;
    let rows = k_rows + rr + 2;
    let mut key_index: HashMap<[u64; 3], u32> = HashMap::new();
    let mut points: Vec<[f64; 3]> = Vec::new();
    let mut grid: Vec<Vec<u32>> = Vec::with_capacity(rows);
    for k in 0..rows {
        let (q, si) = (k / rr, k % rr);
        let (u, rel) = f.profile[si];
        let base_y = ya + q as f64 * p + u;
        let mut row = Vec::with_capacity(n);
        for j in 0..n {
            let yy = base_y + p * j as f64 / n as f64;
            let cy = yy.clamp(y0, y1);
            let pt = f.point(j, cy, f.radius(cy, rel));
            let idx = *key_index.entry(point_key(pt)).or_insert_with(|| {
                points.push(pt);
                points.len() as u32 - 1
            });
            row.push(idx);
        }
        grid.push(row);
    }
    ThreadGrid {
        key_index,
        points,
        grid,
        k_rows,
    }
}

/// The thread's side: quads between neighbouring rows, with cylindrical
/// UVs and their pieces.
fn thread_side(f: &ThreadFrame, g: &ThreadGrid) -> Part {
    let s = f.s;
    let (n, d, y0, y1) = (f.n, s.d, s.y0, s.y1);
    let rr = f.profile.len();
    let vid = |k: usize, j: usize| {
        if j >= n {
            g.grid[k + rr][j - n]
        } else {
            g.grid[k][j]
        }
    };
    let mut body = Part {
        points: g.points.clone(),
        ..Default::default()
    };
    let mut uv_index: HashMap<(u32, u64), u32> = HashMap::new();
    for k in 0..g.k_rows {
        for j in 0..n {
            let u0 = j as f64 / n as f64;
            let u1 = (j + 1) as f64 / n as f64;
            let quad = [
                (vid(k, j), u0),
                (vid(k, j + 1), u1),
                (vid(k + 1, j + 1), u1),
                (vid(k + 1, j), u0),
            ];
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
            let mut ids = Vec::with_capacity(corners.len());
            for &(v, uu) in &corners {
                ids.push(s.uvs.then(|| {
                    *uv_index.entry((v, uu.to_bits())).or_insert_with(|| {
                        body.uvs.push([uu, body.points[v as usize][1] / (PI * d)]);
                        body.uvs.len() as u32 - 1
                    })
                }));
            }
            body.polys.push(corners.iter().map(|c| c.0).collect());
            body.poly_uvs.push(ids);
            body.piece.push(piece);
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
    r: f64,
    spec: &Cap,
    sign: f64,
) -> Vec<Vec<u32>> {
    let n = f.n;
    let mut cap: Vec<Vec<u32>> = Vec::new();
    match spec {
        Cap::Flat if f.s.subd => {
            // SubD: concentric quad rings with a support edge, no n-gon.
            let mut prev = rg.to_vec();
            for k in [1. - 0.06, 0.62, 0.3] {
                let rr = r * k;
                let cur: Vec<u32> = (0..n).map(|j| new_point(body, f.point(j, y, rr))).collect();
                for j in 0..n {
                    let j1 = (j + 1) % n;
                    cap.push(vec![prev[j], prev[j1], cur[j1], cur[j]]);
                }
                prev = cur;
            }
            let ctr = new_point(body, [0., y, 0.]);
            for j in 0..n {
                cap.push(vec![prev[j], prev[(j + 1) % n], ctr]);
            }
        }
        Cap::Flat => cap.push(rg.to_vec()),
        Cap::Cup { r: ri, depth } => {
            let inner: Vec<u32> = (0..n)
                .map(|j| new_point(body, f.point(j, y, *ri)))
                .collect();
            let ctr = new_point(body, [0., y - sign * depth, 0.]);
            for j in 0..n {
                let j1 = (j + 1) % n;
                cap.push(vec![rg[j], rg[j1], inner[j1], inner[j]]);
                cap.push(vec![inner[j], inner[j1], ctr]);
            }
        }
        Cap::HexSocket { sw, depth: t } => {
            let hexr: Vec<f64> =
                f.th.iter()
                    .map(|t| 0.5 * sw / ((t % (PI / 3.)) - PI / 6.).cos())
                    .collect();
            let top_ring: Vec<u32> = (0..n)
                .map(|j| new_point(body, f.point(j, y, hexr[j])))
                .collect();
            let bot_ring: Vec<u32> = (0..n)
                .map(|j| new_point(body, f.point(j, y - sign * t, hexr[j])))
                .collect();
            let cone = 0.5 * sw / (PI / 6.).cos() * 31f64.to_radians().tan();
            let ctr = new_point(body, [0., y - sign * (t + cone), 0.]);
            for j in 0..n {
                let j1 = (j + 1) % n;
                cap.push(vec![rg[j], rg[j1], top_ring[j1], top_ring[j]]);
                cap.push(vec![top_ring[j], top_ring[j1], bot_ring[j1], bot_ring[j]]);
                cap.push(vec![bot_ring[j], bot_ring[j1], ctr]);
            }
        }
    }
    cap
}

/// Closes the body at `y` (radius `r`) as `spec` says, running against
/// the side's `directed` edges.
#[allow(clippy::too_many_arguments)]
fn add_cap(
    f: &ThreadFrame,
    g: &ThreadGrid,
    directed: &std::collections::HashSet<(u32, u32)>,
    body: &mut Part,
    y: f64,
    r: f64,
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
    let mut cap = cap_polys(f, body, &rg, y, r, spec, sign);
    // The cap runs its ring edges against the side.
    if directed.contains(&(rg[0], rg[1])) {
        cap.iter_mut().for_each(|c| c.reverse());
    }
    let d = f.s.d;
    for c in cap {
        let ids = c
            .iter()
            .map(|&v| {
                f.s.uvs.then(|| {
                    let q = body.points[v as usize];
                    body.uvs
                        .push([0.5 + q[0] / (2. * d), 0.5 + q[2] / (2. * d)]);
                    body.uvs.len() as u32 - 1
                })
            })
            .collect();
        body.polys.push(c);
        body.poly_uvs.push(ids);
        body.piece.push(piece);
    }
    Ok(())
}

/// Turns the body so it faces out (in, for an internal thread); works for
/// open bodies too.
fn face_body_out(body: &mut Part, internal: bool) {
    let mut score = 0.;
    for poly in &body.polys {
        let [a, b, c] = [0, 1, 2].map(|i| body.points[poly[i] as usize]);
        let nx = (b[1] - a[1]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[1] - a[1]);
        let nz = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        score += nx * a[0] + nz * a[2];
    }
    if (score < 0.) != internal {
        body.flip();
    }
}

/// A closed thread body from `y0` (tip) to `y1`.
///
/// A helical grid: row k is a profile point, column j an angle. Point (k,
/// N) is the same as (k+R, 0), so the screw surface runs on without a seam.
/// At the ends the points are clamped to y0/y1 and pulled to one radius by
/// the envelope; exact duplicates then merge into a clean ring that is
/// closed with a cap.
pub fn build_iso_body(s: &BodySpec) -> Result<Body, ScrewError> {
    let f = ThreadFrame::new(s);
    let g = thread_grid(&f);
    let mut body = thread_side(&f, &g);
    // The side's directed edges, so caps run against them.
    let mut directed: std::collections::HashSet<(u32, u32)> = Default::default();
    for poly in &body.polys {
        for i in 0..poly.len() {
            directed.insert((poly[i], poly[(i + 1) % poly.len()]));
        }
    }
    let r_bot = f.radius(s.y0, 0.);
    let r_top = f.radius(s.y1, 1.);
    add_cap(
        &f,
        &g,
        &directed,
        &mut body,
        s.y0,
        r_bot,
        &s.bottom_cap,
        -1.,
        Piece::End,
    )?;
    add_cap(
        &f,
        &g,
        &directed,
        &mut body,
        s.y1,
        r_top,
        &s.top_cap,
        1.,
        s.top_piece,
    )?;
    face_body_out(&mut body, s.internal.is_some());
    let top_ring = if s.top_cap.is_none() {
        thread_ring(&f, &g, s.y1, r_top).map(|rg| (rg, f.th.clone()))
    } else {
        None
    };
    Ok(Body {
        part: body,
        top_ring,
    })
}

// ==========================================================================
// Parameters / result
// ==========================================================================

pub const NORM_OFF: u32 = 0;
pub const NORM_SNAP: u32 = 2;
pub const PIVOT_SEAT: u32 = 1;
pub const PIVOT_TOP: u32 = 2;

/// What to build (the kit's `ScrewParams`, nominal length mode only).
#[derive(Clone, Debug, PartialEq)]
pub struct ScrewParams {
    pub iso: &'static str,
    pub head: u32,
    pub serrated: bool,
    pub end: u32,
    /// Nominal length in metres (seat to tip; set screws: overall).
    pub length: f64,
    pub pivot: u32,
    pub norm: u32,
    pub segments: usize,
    pub uvs: bool,
    pub subd: bool,
    /// Text on top and text opposite; empty = none.
    pub marks: (String, String),
    pub part: PartKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartKind {
    Screw,
    Nut,
    Washer,
    Standoff,
    LargeWasher,
}

pub struct ScrewResult {
    pub mesh: Part,
    /// Overall length (top of head to tip), metres.
    pub total: f64,
    /// Nominal length, metres.
    pub nominal: f64,
    /// Designation for the op's row.
    pub label: String,
    pub warnings: Vec<String>,
}

fn mm(v: f64) -> String {
    let s = format!("{:.1}", v);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Python's `%g` for the catalog's few-digit millimetre values.
pub fn g(v: f64) -> String {
    let s = format!("{:.6}", v);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn norm_label(norm: &str) -> String {
    norm.replace("aehnl.", "similar to")
}

pub fn build_screw(prm: &ScrewParams) -> Result<ScrewResult, ScrewError> {
    let cat = &*CATALOG;
    let mut warnings = Vec::new();
    let Some(size) = cat.groessen.get(prm.iso) else {
        return Err(format!("Unknown thread size {}", prm.iso));
    };
    if prm.part != PartKind::Screw {
        return build_nut_or_washer(prm, cat, &mut warnings);
    }
    let d = size.d * 1e-3;
    let p = size.p * 1e-3;
    let head = cat.head(prm.head);
    let mut end = cat.end(prm.end);
    let serrated = prm.serrated && head.serrated;
    if prm.serrated && !head.serrated {
        warnings.push(format!("'{}' has no serrated version", head_name(head)));
    }
    // Norm check: the end.
    if prm.norm != NORM_OFF
        && let Some(ends) = &head.enden
        && !ends.contains(&end.key)
    {
        let mut msg = format!(
            "End '{}' isn't meant for '{}'",
            end_name(&end.key),
            head_name(head)
        );
        if prm.norm == NORM_SNAP
            && let Some(e) = cat.end_by_key(&ends[0])
        {
            end = e;
            msg += &format!(" → '{}'", end_name(&end.key));
        }
        warnings.push(msg);
    }
    let (mut mesh, tip, seat, top) =
        build_iso(prm, head, end, serrated, d, p, size, cat, &mut warnings)?;
    if !prm.uvs {
        mesh.uvs.clear();
        mesh.poly_uvs = mesh.polys.iter().map(|q| vec![None; q.len()]).collect();
    }
    let shift = match prm.pivot {
        PIVOT_SEAT => -seat,
        PIVOT_TOP => -top,
        _ => -tip,
    };
    if shift != 0. {
        mesh.points.iter_mut().for_each(|q| q[1] += shift);
    }
    let total = top - tip;
    let nominal = seat - tip;
    let norm = norm_label(&cat.norm_of(head, end));
    let label = format!(
        "{}{} × {}  ·  {}{}  ·  {}  ·  overall {:.2} mm",
        if norm.is_empty() || norm == "-" {
            String::new()
        } else {
            format!("{norm}  ·  ")
        },
        prm.iso,
        mm(nominal * 1e3),
        head_name(head),
        if serrated { " serrated" } else { "" },
        end_name(&end.key),
        total * 1e3
    );
    Ok(ScrewResult {
        mesh,
        total,
        nominal,
        label,
        warnings,
    })
}

/// The nominal length to build (metres), with the norm check or snap.
fn target_nominal(
    prm: &ScrewParams,
    cat: &Catalog,
    head: &Head,
    warnings: &mut Vec<String>,
) -> f64 {
    let mut ln = prm.length;
    if prm.norm != NORM_OFF {
        let (lo, hi) = cat.length_range_mm(prm.iso, head);
        let mm_ = ln * 1e3;
        let allowed = cat.allowed_lengths_mm(prm.iso, head);
        if prm.norm == NORM_SNAP && !allowed.is_empty() {
            let snapped = allowed
                .iter()
                .copied()
                .min_by(|a, b| {
                    ((a - mm_).abs(), *a)
                        .partial_cmp(&((b - mm_).abs(), *b))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .unwrap_or(mm_);
            if (snapped - mm_).abs() > 1e-6 {
                warnings.push(format!(
                    "Nominal length {mm_:.2} → {} mm snapped (range {}–{} mm)",
                    g(snapped),
                    g(lo),
                    g(hi)
                ));
            }
            ln = snapped * 1e-3;
        } else if mm_ < lo - 1e-6 || mm_ > hi + 1e-6 {
            warnings.push(format!(
                "Nominal length {mm_:.2} mm outside {}–{} mm for {} {}",
                g(lo),
                g(hi),
                prm.iso,
                head_name(head)
            ));
        } else if !allowed.iter().any(|a| (mm_ - a).abs() < 1e-6) {
            warnings.push(format!(
                "Nominal length {mm_:.2} mm isn't a preferred length"
            ));
        }
    }
    ln
}

fn bottom_cap(end: &End, d: f64) -> Cap {
    match &end.napf {
        Some(c) => Cap::Cup {
            r: c.r_d * d,
            depth: c.tiefe_d * d,
        },
        None => Cap::Flat,
    }
}

/// Points per turn: a multiple of 6, at least 12.
pub fn segments_for(segments: usize) -> usize {
    12.max(((segments as f64 / 6.).round() as usize) * 6)
}

fn head_rays(n: usize) -> usize {
    match n {
        24 => 144,
        48 => 192,
        96 => 288,
        n if n <= 72 => 192,
        _ => 288,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_iso(
    prm: &ScrewParams,
    head: &Head,
    end: &End,
    serrated: bool,
    d: f64,
    p: f64,
    size: &Size,
    cat: &Catalog,
    warnings: &mut Vec<String>,
) -> Result<(Part, f64, f64, f64), ScrewError> {
    let n = segments_for(prm.segments);
    let r_maj = 0.5 * d;
    let r_root = r_maj - THREAD_DEPTH * p;
    let bottom_env = &end.huelle;
    let end_env_len = env_length(&envelope(bottom_env, d, r_root));
    let bcap = bottom_cap(end, d);
    if head.typ == "made" {
        // Set screw / threaded pin: the thread body with a shaped top.
        let default_top: Vec<EnvPoint> = vec![
            (Some(0.), Value::String("w".into())),
            (None, Value::from(0.5)),
        ];
        let spec = head.iso_oben.as_ref();
        let top_env = spec.and_then(|s| s.huelle.as_ref()).unwrap_or(&default_top);
        let top_len = env_length(&envelope(top_env, d, r_root));
        let mut ln = target_nominal(prm, cat, head, warnings);
        let min_len = end_env_len + top_len + p;
        if ln < min_len {
            warnings.push(format!(
                "Length raised to the minimum {:.2} mm",
                min_len * 1e3
            ));
            ln = min_len;
        }
        let top_cap = if spec.and_then(|s| s.antrieb.as_deref()) == Some("sechskant") {
            let sw = size.sw_innen * 1e-3;
            let t = (spec.and_then(|s| s.antrieb_tiefe_d).unwrap_or(0.45) * d).min(0.6 * ln);
            Cap::HexSocket { sw, depth: t }
        } else {
            Cap::Flat
        };
        if !prm.marks.0.trim().is_empty() || !prm.marks.1.trim().is_empty() {
            warnings.push("Markings only on screws with a head".into());
        }
        let mut s = BodySpec::new(d, p, 0., ln, n);
        s.bottom_env = Some(bottom_env);
        s.top_env = Some(top_env);
        s.bottom_cap = Some(bcap);
        s.top_cap = Some(top_cap);
        s.uvs = prm.uvs;
        s.end_len = end_env_len;
        s.top_len = top_len.max(p);
        s.top_piece = Piece::Head;
        s.subd = prm.subd;
        let body = build_iso_body(&s)?;
        return Ok((body.part, 0., ln, ln));
    }
    let hmesh = procedural_head(prm.iso, head, serrated, head_rays(n), prm.subd)?;
    build_iso_welded(
        prm,
        head,
        &hmesh,
        d,
        p,
        n,
        end,
        bcap,
        end_env_len,
        cat,
        warnings,
    )
}

/// A head built from the catalog (hex head or a procedural head).
fn procedural_head(
    iso: &str,
    head: &Head,
    serrated: bool,
    rays: usize,
    subd: bool,
) -> Result<HeadMesh, ScrewError> {
    let cat = &*CATALOG;
    let size = &cat.groessen[iso];
    let d = size.d * 1e-3;
    if let Some(hex) = &head.sechskant {
        let Some(&[sw, k]) = hex.masse_mm.get(iso) else {
            return Err(format!("The hex head isn't made in {iso}"));
        };
        return Ok(screw_heads::build_hex_head(
            sw * 1e-3,
            k * 1e-3,
            d,
            0.5 * d,
            rays,
            subd,
        ));
    }
    let Some(spec) = &head.prozedural else {
        return Err(format!("Head '{}' has no procedural shape", head.key));
    };
    let serr = serrated && head.serrated;
    let (a, b) = match spec.antrieb.as_deref() {
        Some("sechskant") => {
            let a = spec.sw_mm.get(iso).copied().unwrap_or(0.8 * size.d);
            (a, a)
        }
        Some("kreuz") => {
            let a = spec.kreuz_mm.get(iso).copied().unwrap_or(size.d);
            (a, 0.13 * a) // half the bar width
        }
        _ => {
            let mut order: Vec<&String> = cat.torx.keys().collect();
            order.sort_by(|x, y| cat.torx[*x][0].total_cmp(&cat.torx[*y][0]));
            let base = order.iter().position(|t| **t == size.torx).unwrap_or(0) as i64;
            let ti = (base + spec.torx_stufe).clamp(0, order.len() as i64 - 1) as usize;
            let [a, b] = cat.torx[order[ti]];
            (a, b)
        }
    };
    let scale = spec.skalierung.get(iso).copied().unwrap_or(1.);
    Ok(screw_heads::build_head(
        spec,
        d,
        (a * 1e-3, b * 1e-3),
        0.5 * d,
        serr,
        rays,
        subd,
        scale,
    ))
}

/// Joins two closed rings (each in angle order) with triangles.
fn zipper(ring_a: &[u32], ang_a: &[f64], ring_b: &[u32], ang_b: &[f64]) -> Vec<[u32; 3]> {
    let (na, nb) = (ring_a.len(), ring_b.len());
    let two_pi = 2. * PI;
    let mut tris = Vec::with_capacity(na + nb);
    let (mut i, mut k) = (0, 0);
    while i < na || k < nb {
        let na_next = if i + 1 < na { ang_a[i + 1] } else { two_pi };
        let nb_next = if k + 1 < nb { ang_b[k + 1] } else { two_pi };
        if k >= nb || (i < na && na_next <= nb_next) {
            tris.push([ring_a[i % na], ring_a[(i + 1) % na], ring_b[k % nb]]);
            i += 1;
        } else {
            tris.push([ring_a[i % na], ring_b[(k + 1) % nb], ring_b[k % nb]]);
            k += 1;
        }
    }
    tris
}

/// A procedural head and the thread as one closed body.
#[allow(clippy::too_many_arguments)]
fn build_iso_welded(
    prm: &ScrewParams,
    head: &Head,
    hmesh: &HeadMesh,
    d: f64,
    p: f64,
    n: usize,
    end: &End,
    bcap: Cap,
    end_env_len: f64,
    cat: &Catalog,
    warnings: &mut Vec<String>,
) -> Result<(Part, f64, f64, f64), ScrewError> {
    let seat_l = hmesh.seat;
    // Countersunk heads: the nominal length includes the cone (as the
    // norms say), and the "seat" is the flush edge. senk_hoehe is that
    // edge in y/d from the cone's start, scaled like the head.
    let senk = head.prozedural.as_ref().map_or(0., |s| {
        s.senk_hoehe.unwrap_or(0.) * d * s.skalierung.get(prm.iso).copied().unwrap_or(1.)
    });
    let hpart = &hmesh.part;
    let mut ln = target_nominal(prm, cat, head, warnings);
    let min_len = end_env_len + 3. * p;
    if ln < min_len {
        warnings.push(format!(
            "Length raised to the minimum {:.2} mm",
            min_len * 1e3
        ));
        ln = min_len;
    }
    let dy = ln - seat_l - senk; // seat (or flush edge) at y = ln
    let gap = 0.02 * d; // a short shank ring between thread and fillet
    let y1 = hmesh.ring_y + dy - gap;
    let mut s = BodySpec::new(d, p, 0., y1, n);
    s.bottom_env = Some(&end.huelle);
    s.runout_to = Some(y1);
    s.bottom_cap = Some(bcap);
    s.uvs = prm.uvs;
    s.end_len = end_env_len;
    s.subd = prm.subd;
    let body = build_iso_body(&s)?;
    let Some((ring_a, ang_a)) = body.top_ring else {
        return Err("Thread top not closed".into());
    };
    let mut body = body.part;
    let base = body.points.len() as u32;
    body.append(hpart, Some(Piece::Head), dy);
    let ring_b: Vec<u32> = hmesh.ring.iter().map(|i| base + i).collect();
    let mut tris = zipper(&ring_a, &ang_a, &ring_b, &hmesh.ring_angles);
    // Face the same way as the neighbours.
    let mut directed: std::collections::HashSet<(u32, u32)> = Default::default();
    for poly in &body.polys {
        for i in 0..poly.len() {
            directed.insert((poly[i], poly[(i + 1) % poly.len()]));
        }
    }
    let t0 = tris[0];
    if directed.contains(&(t0[0], t0[1]))
        || directed.contains(&(t0[1], t0[2]))
        || directed.contains(&(t0[2], t0[0]))
    {
        tris.iter_mut().for_each(|t| t.reverse());
    }
    let with_uvs = prm.uvs && !body.uvs.is_empty();
    for t in tris {
        let ids = if with_uvs {
            // Cylindrical UVs for the joining band.
            t.iter()
                .map(|&v| {
                    let [x, y, z] = body.points[v as usize];
                    body.uvs
                        .push([((-z).atan2(x) / (2. * PI)).rem_euclid(1.), y / (PI * d)]);
                    Some(body.uvs.len() as u32 - 1)
                })
                .collect()
        } else {
            vec![None; 3]
        };
        body.polys.push(t.to_vec());
        body.poly_uvs.push(ids);
        body.piece.push(Piece::Thread);
    }
    add_marks(
        &mut body,
        prm,
        hmesh.top.as_slice(),
        hmesh.band,
        hmesh.slot_half,
        d,
        dy,
        warnings,
    );
    let top = dy + hpart.ymax();
    Ok((body, 0., ln, top))
}

#[allow(clippy::too_many_arguments)]
fn add_marks(
    body: &mut Part,
    prm: &ScrewParams,
    top: &[(f64, f64)],
    band: Option<(f64, f64)>,
    slot_half: Option<f64>,
    d: f64,
    dy: f64,
    warnings: &mut Vec<String>,
) {
    let texts = [&prm.marks.0, &prm.marks.1];
    if texts.iter().all(|t| t.trim().is_empty()) {
        return;
    }
    let Some(band) = band else {
        warnings.push("No room for a marking on this head".into());
        return;
    };
    let mut bad: Vec<char> = texts
        .iter()
        .flat_map(|t| t.to_uppercase().chars().collect::<Vec<_>>())
        .filter(|c| !crate::screw_marks::supported_char(*c))
        .collect();
    bad.sort_unstable();
    bad.dedup();
    if !bad.is_empty() {
        let list: Vec<String> = bad.iter().map(|c| c.to_string()).collect();
        warnings.push(format!(
            "Characters without a glyph are left out: {}",
            list.join(" ")
        ));
    }
    let (pts, polys) =
        crate::screw_marks::build_marks([texts[0], texts[1]], top, band, slot_half, d);
    if !polys.is_empty() {
        let n = polys.len();
        let marks = Part {
            points: pts,
            poly_uvs: polys.iter().map(|q| vec![None; q.len()]).collect(),
            polys,
            uvs: Vec::new(),
            piece: vec![Piece::Marking; n],
        };
        body.append(&marks, Some(Piece::Marking), dy);
    }
}

// ==========================================================================
// Nut / washer / standoff
// ==========================================================================

fn build_nut_or_washer(
    prm: &ScrewParams,
    cat: &Catalog,
    warnings: &mut Vec<String>,
) -> Result<ScrewResult, ScrewError> {
    let size = &cat.groessen[prm.iso];
    let d = size.d * 1e-3;
    let p = size.p * 1e-3;
    let n = segments_for(prm.segments);
    let rays = match n {
        24 => 144,
        96 => 288,
        _ => 192,
    };
    let (mut mesh, height, label, dims);
    match prm.part {
        PartKind::Nut | PartKind::Standoff => {
            let (sw, m, norm, name) = if prm.part == PartKind::Nut {
                let spec = &cat.muttern;
                let Some(&[sw, m]) = spec.masse_mm.get(prm.iso) else {
                    return Err(format!("The hex nut isn't made in {}", prm.iso));
                };
                (sw * 1e-3, m * 1e-3, spec.norm.clone(), "Hex Nut")
            } else {
                // Standoff: the nut's hex shell with an internal thread,
                // as long as the Length value.
                let spec = &cat.abstandsbolzen;
                let Some(&sw) = spec.masse_mm.get(prm.iso) else {
                    return Err(format!("The hex standoff isn't made in {}", prm.iso));
                };
                (
                    sw * 1e-3,
                    prm.length.max(1.5 * d),
                    "Hex, female/female".to_string(),
                    "Hex Standoff",
                )
            };
            let r_c = 0.54 * d;
            let mut s = BodySpec::new(d, p, 0., m, n);
            s.uvs = prm.uvs;
            s.subd = prm.subd;
            s.internal = Some(Internal {
                r_lo: 0.5 * d - 0.5413 * p,
                r_hi: 0.5 * d + 0.03 * p,
                r_c,
                tan_c: 60f64.to_radians().tan(),
            });
            let mut body = build_iso_body(&s)?.part;
            let sh = screw_heads::build_nut_shell(sw, m, r_c, n, prm.subd);
            body.append(&sh.part, None, 0.);
            mesh = merge_exact(body); // weld the countersink rings point for point
            height = m;
            let marks = &prm.marks;
            if !marks.0.trim().is_empty() || !marks.1.trim().is_empty() {
                add_marks(
                    &mut mesh,
                    prm,
                    &sh.top,
                    Some(sh.band),
                    None,
                    d,
                    0.,
                    warnings,
                );
            }
            dims = format!(
                "SW {} · {} {} mm",
                g(sw * 1e3),
                if prm.part == PartKind::Nut { "m" } else { "L" },
                g(round_to(m * 1e3, 6))
            );
            label = format!("{norm}  ·  {name} {}  ·  {dims}", prm.iso);
        }
        PartKind::Washer | PartKind::LargeWasher => {
            let (spec, name) = if prm.part == PartKind::LargeWasher {
                (&cat.scheiben_gross, "Large Washer")
            } else {
                (&cat.scheiben, "Washer")
            };
            let Some(&[d1, d2, h]) = spec.masse_mm.get(prm.iso) else {
                return Err(format!(
                    "The {} isn't made in {}",
                    name.to_lowercase(),
                    prm.iso
                ));
            };
            let w = screw_heads::build_washer(d1 * 1e-3, d2 * 1e-3, h * 1e-3, rays, prm.subd);
            mesh = w.part;
            height = h * 1e-3;
            dims = format!("d1 {} · d2 {} · h {} mm", g(d1), g(d2), g(h));
            if !prm.marks.0.trim().is_empty() || !prm.marks.1.trim().is_empty() {
                warnings.push("Washers aren't marked".into());
            }
            label = format!("{}  ·  {name} {}  ·  {dims}", spec.norm, prm.iso);
        }
        PartKind::Screw => unreachable!("screws are built by build_iso"),
    }
    let _ = &dims;
    if !prm.uvs {
        mesh.uvs.clear();
        mesh.poly_uvs = mesh.polys.iter().map(|q| vec![None; q.len()]).collect();
    }
    if prm.pivot == PIVOT_TOP {
        mesh.points.iter_mut().for_each(|q| q[1] -= height);
    }
    Ok(ScrewResult {
        mesh,
        total: height,
        nominal: height,
        label,
        warnings: std::mem::take(warnings),
    })
}

// ==========================================================================
// English names for the op's form and messages
// ==========================================================================

pub fn head_name(head: &Head) -> &'static str {
    match head.key.as_str() {
        "torx_flansch" => "Torx Flange Screw",
        "torx_zylinder" => "Torx Cheese Head Screw",
        "torx_linsen_schlitz1" => "Torx Pan Head Screw (Slotted) I",
        "polydrive" => "Polydrive Screw (Slotted)",
        "torx_linsen_schlitz2" => "Torx Pan Head Screw (Slotted) II",
        "linsen_kombi" => "Pan Head Screw (Slot/Torx Combi)",
        "torx_zylinder_kombi" => "Torx Cheese Head Screw (Slot/Torx Combi)",
        "madenschraube" => "Set Screw",
        "torx_linsen" => "Torx Pan Head Screw",
        "gewindestift" => "Threaded Pin (No Drive)",
        "sechskant" => "Hex Head Screw",
        "torx_senk" => "Torx Countersunk Screw",
        "torx_linsensenk" => "Torx Raised Countersunk Screw",
        "inbus_zylinder" => "Hex Socket Cap Screw",
        "inbus_linsen" => "Hex Socket Button Head Screw",
        "inbus_senk" => "Hex Socket Countersunk Screw",
        "kreuz_linsen" => "Phillips Pan Head Screw",
        "kreuz_senk" => "Phillips Countersunk Screw",
        "raendel" => "Knurled Thumb Screw",
        _ => "Screw",
    }
}

/// The head's dropdown entry: its name and norm.
pub fn head_label(head: &Head) -> String {
    let name = head_name(head);
    if let Some(by_end) = &head.norm_nach_ende {
        let mut norms: Vec<&String> = by_end.values().collect();
        norms.sort();
        norms.dedup();
        let nums: Vec<String> = norms.iter().map(|n| n.replace("ISO ", "")).collect();
        return format!("{name}  (ISO {}–{})", nums[0], nums[nums.len() - 1]);
    }
    match head.norm.as_deref() {
        None | Some("") | Some("-") => name.to_string(),
        Some(n) => format!("{name}  ({})", norm_label(n)),
    }
}

pub fn end_name(key: &str) -> &'static str {
    match key {
        "kuppe" => "Cone Point",
        "spitze" => "Point",
        "fase" => "Chamfer",
        "zapfen" => "Dog Point",
        "ringschneide" => "Cup Point",
        _ => "End",
    }
}

/// Surface presets: (name, material, strength class), in catalog order.
pub fn surface(key: &str) -> (&'static str, &'static str) {
    match key {
        "edelstahl" => ("Stainless Steel A2", "Screw Stainless Steel"),
        "stahl_blank" => ("Bright Steel", "Screw Steel"),
        "verzinkt_blau" => ("Zinc Plated Steel (Blue)", "Screw Zinc Plated"),
        "verzinkt_gelb" => ("Yellow Zinc Plated Steel", "Screw Yellow Zinc"),
        "schwarz" => ("Black Oxide Steel", "Screw Black Oxide"),
        "messing" => ("Brass", "Screw Brass"),
        "aluminium" => ("Anodized Aluminium", "Screw Aluminium"),
        _ => ("Default", "Screw"),
    }
}
