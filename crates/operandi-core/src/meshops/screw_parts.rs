//! The Screw op's geometry core (`meshop_screw.rs`): the catalog and how
//! a screw is put together from a thread body (`screw_thread.rs`), a head
//! (`screw_heads.rs`, `screw_shells.rs`) and its markings. Nuts and
//! washers are built in `screw_nuts.rs`.
//!
//! Ported from Leonard's own Modo kit (Quadratkollektiv) "qk screws" (qk CAD
//! 1.66.6, `screws/lib/screw_core.py`), contributed by its author
//! (GitHub #185). Coordinates as in the kit: Y is the screw axis, metres.
//! All the shapes are built as one closed, watertight body of quads (and a
//! few triangles where a point ends on the axis), with packed UVs.
use crate::screw_fill::{
    CapFill, collapse_tiny_edges, halving_band, orient_consistently, ring_quads,
};
use crate::screw_heads::{self, HeadMesh};
use crate::screw_shells::{self, HexHead};
use crate::screw_thread::{
    Body, BodySpec, Cap, EnvPoint, ThreadForm, ThreadMode, build_iso_body, env_length, envelope,
};
use crate::screw_uv::{CHART_HEAD, CHART_MARK, CHART_SHANK};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

pub use crate::screw_thread::ScrewError;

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
    /// Core diameter d1 in mm, for thread forms other than ISO metric.
    pub kern: Option<f64>,
    /// Flank half angle in degrees (ISO metric: 30).
    pub flanke: Option<f64>,
}
impl Size {
    /// The thread's profile in metres.
    pub fn form(&self) -> ThreadForm {
        let p = self.p * 1e-3;
        let mut form = ThreadForm::metric(p);
        if let Some(d1) = self.kern {
            form.depth = 0.5 * (self.d - d1) * 1e-3;
            form.crest = 1. / 16.;
        }
        if let Some(a) = self.flanke {
            form.half_angle = a.to_radians();
        }
        form
    }
}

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
    /// A square neck under the head (carriage bolts): [side, height] in
    /// thread diameters.
    pub vierkant: Option<[f64; 2]>,
    /// Shoulder screws: [shoulder diameter, thread length] in mm by
    /// thread size. The nominal length is the shoulder's.
    #[serde(default)]
    pub schulter_mm: HashMap<String, [f64; 2]>,
}

#[derive(Debug, Deserialize)]
pub struct HexSpec {
    /// [across flats s, height k] or, for a flange head, [s, k, flange
    /// diameter dc, flange thickness c], in mm.
    pub masse_mm: HashMap<String, Vec<f64>>,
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
    /// A lifting eye: [ring inner diameter d2, outer diameter d3, collar
    /// diameter d4, collar height e, overall height h] in mm by size.
    pub oese: Option<EyeSpec>,
}

#[derive(Debug, Deserialize)]
pub struct EyeSpec {
    pub masse_mm: HashMap<String, [f64; 5]>,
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
    pub muttern_flach: PartTable<[f64; 2]>,
    pub muttern_sicherung: PartTable<[f64; 3]>,
    pub muttern_flansch: PartTable<[f64; 4]>,
    pub hutmuttern: PartTable<[f64; 4]>,
    pub vierkantmuttern: PartTable<[f64; 2]>,
    pub federringe: PartTable<[f64; 3]>,
    /// d1, d2, s in mm and the number of teeth.
    pub zahnscheiben: PartTable<[f64; 4]>,
    /// [hub diameter at the bottom, at the top, span e, height h, wing
    /// thickness g, hub height m] in mm.
    pub fluegelmuttern: PartTable<[f64; 6]>,
    /// [flange diameter, barrel diameter, height, flange thickness, prong
    /// length, prong width] in mm.
    pub einschlagmuttern: PartTable<[f64; 6]>,
    /// [shank diameter, head diameter, head height, length] in mm.
    pub nietmuttern: PartTable<[f64; 4]>,
}

/// The thread sizes in the catalog's order. The op stores an index into
/// it, so new sizes go at the end (as in the kit).
pub const SIZES: &[&str] = &[
    "M1", "M2", "M3", "M4", "M5", "M6", "M8", "M10", "M12", "M2.5", "ST2.9", "ST3.5", "ST3.9",
    "ST4.2", "ST4.8", "M16", "M20", "ST2.2", "ST5.5", "ST6.3", "W3.0", "W3.5", "W4.0", "W4.5",
    "W5.0", "W6.0",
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
    Shank,
    Insert,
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
            Self::Shank => "Shank",
            Self::Insert => "Insert",
        }
    }
}

/// A polygon mesh: points, polygons, UVs per corner, a piece and a UV
/// chart group per polygon (the kit's `Part`). Until [`unwrap`] runs, a
/// corner's UV holds only its profile length (second value).
///
/// [`unwrap`]: crate::screw_uv::unwrap
#[derive(Clone, Debug, Default)]
pub struct Part {
    pub points: Vec<[f64; 3]>,
    pub polys: Vec<Vec<u32>>,
    pub uvs: Vec<[f64; 2]>,
    pub poly_uvs: Vec<Vec<Option<u32>>>,
    pub piece: Vec<Piece>,
    pub chart: Vec<u16>,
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
            self.chart.push(other.chart[i]);
        }
    }
    /// Adds a polygon; `hints` are its corners' profile lengths.
    pub fn push_poly(&mut self, poly: Vec<u32>, hints: Option<&[f64]>, piece: Piece, chart: u16) {
        let ids = match hints {
            Some(h) => h
                .iter()
                .map(|&s| {
                    self.uvs.push([0., s]);
                    Some(self.uvs.len() as u32 - 1)
                })
                .collect(),
            None => vec![None; poly.len()],
        };
        self.polys.push(poly);
        self.poly_uvs.push(ids);
        self.piece.push(piece);
        self.chart.push(chart);
    }
    /// Adds a polygon with its corners' unrolled coordinates in metres
    /// (for the [`crate::screw_uv::CHART_SWEPT`] group).
    pub fn push_poly_uv(&mut self, poly: Vec<u32>, uv: &[[f64; 2]], piece: Piece, chart: u16) {
        let ids = uv
            .iter()
            .map(|&t| {
                self.uvs.push(t);
                Some(self.uvs.len() as u32 - 1)
            })
            .collect();
        self.polys.push(poly);
        self.poly_uvs.push(ids);
        self.piece.push(piece);
        self.chart.push(chart);
    }
    pub fn flip(&mut self) {
        self.polys.iter_mut().for_each(|p| p.reverse());
        self.poly_uvs.iter_mut().for_each(|t| t.reverse());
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
    let mut keep_chart = Vec::with_capacity(mesh.polys.len());
    for (((poly, puv), piece), &chart) in mesh
        .polys
        .iter()
        .zip(&mesh.poly_uvs)
        .zip(&mesh.piece)
        .zip(&mesh.chart)
    {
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
        keep_chart.push(chart);
        out.polys.push(vi);
        out.poly_uvs.push(ti);
        out.piece.push(*piece);
    }
    out.chart = keep_chart;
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
// Parameters / result
// ==========================================================================

pub const NORM_OFF: u32 = 0;
pub const NORM_SNAP: u32 = 2;
pub const PIVOT_SEAT: u32 = 1;
pub const PIVOT_TOP: u32 = 2;

/// A carriage bolt head's bore, in thread diameters: inside the square
/// neck's flats so the band between them has width everywhere.
const NECK_BORE: f64 = 0.42;
/// The short slope from the square neck's foot down to the shank, in
/// thread diameters.
const NECK_DROP: f64 = 0.05;

/// A shoulder screw's shoulder radius and thread length (metres).
pub fn shoulder_of(head: &Head, iso: &str) -> Option<(f64, f64)> {
    let s = head.prozedural.as_ref()?.schulter_mm.get(iso)?;
    Some((0.5 * s[0] * 1e-3, s[1] * 1e-3))
}

/// The square neck under a carriage bolt's head: from the head's bore
/// ring (`head`, at `y_head`) out to the square, down its walls and in
/// to a round ring of radius r at `y_foot`, which it returns.
fn build_neck(
    body: &mut Part,
    head: &[u32],
    side: f64,
    r: f64,
    (y_head, y_neck, y_foot): (f64, f64, f64),
) -> Vec<u32> {
    let angles: Vec<f64> = head
        .iter()
        .map(|&v| {
            let p = body.points[v as usize];
            (-p[2]).atan2(p[0])
        })
        .collect();
    let mut ring = |rad: &dyn Fn(f64) -> f64, y: f64| -> Vec<u32> {
        angles
            .iter()
            .map(|&th| {
                let q = rad(th);
                body.points.push([q * th.cos(), y, -q * th.sin()]);
                body.points.len() as u32 - 1
            })
            .collect()
    };
    let square = |th: f64| crate::screw_shells::polygon_radius(side, th, 4);
    let top = ring(&square, y_head);
    let foot = ring(&square, y_neck);
    let round = ring(&|_| r, y_foot);
    for q in ring_quads(head, &top) {
        body.push_poly(q, None, Piece::Head, CHART_HEAD);
    }
    for (a, b) in [(&top, &foot), (&foot, &round)] {
        for q in ring_quads(a, b) {
            body.push_poly(q, None, Piece::Shank, CHART_SHANK);
        }
    }
    round
}

/// How finely a part is built.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resolution {
    /// Points around (thread, shank; nuts and washers too). A multiple of
    /// 6, at least 6.
    pub segments: usize,
    /// Points on each thread flank between crest and root (0 to 4).
    pub flank_points: usize,
    /// The head has this many times the segments (1, 2 or 4), joined to
    /// the thread by quad bands that halve the count.
    pub head_factor: usize,
    pub mode: ThreadMode,
    /// How flat ends and the drive's drill cone are closed.
    pub fill: CapFill,
    /// Points the head's curved profile gets per catalog point (1 to 3).
    pub head_smooth: usize,
}
impl Resolution {
    /// The Low, Medium and High presets.
    pub fn preset(i: u32) -> Self {
        let (segments, flank_points) = match i {
            0 => (24, 0),
            2 => (96, 2),
            _ => (48, 1),
        };
        Self {
            segments,
            flank_points,
            head_factor: 2,
            mode: ThreadMode::Helix,
            fill: CapFill::Quads,
            head_smooth: Self::smooth_for(segments),
        }
    }
    /// Rounder head profiles as the segments go up.
    pub fn smooth_for(segments: usize) -> usize {
        match segments {
            0..=24 => 1,
            25..=48 => 2,
            _ => 3,
        }
    }
}

/// What to build (the kit's `ScrewParams`, nominal length mode only).
#[derive(Clone, Debug, PartialEq)]
pub struct ScrewParams {
    pub iso: &'static str,
    pub head: u32,
    pub serrated: bool,
    pub end: u32,
    /// Nominal length in metres (seat to tip; set screws: overall).
    pub length: f64,
    /// Thread length b in metres from the tip; 0 = threaded to the head.
    pub thread_length: f64,
    pub pivot: u32,
    pub norm: u32,
    pub res: Resolution,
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
    ThinNut,
    SquareNut,
    FlangeNut,
    InsertNut,
    AcornNut,
    SpringWasher,
    ToothWasher,
    WingNut,
    TeeNut,
    RivetNut,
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

pub fn norm_label(norm: &str) -> String {
    norm.replace("aehnl.", "similar to")
}

/// Points around: a multiple of 6, at least 6.
pub fn segments_for(segments: usize) -> usize {
    6.max(((segments as f64 / 6.).round() as usize) * 6)
}

/// Orients the finished part, gives it its UVs (or none) and moves it so
/// the pivot sits at y = 0.
pub fn finish(mesh: &mut Part, uvs: bool, shift: f64) {
    collapse_tiny_edges(mesh);
    orient_consistently(mesh);
    if uvs {
        crate::screw_uv::unwrap(mesh);
    } else {
        mesh.uvs.clear();
        mesh.poly_uvs = mesh.polys.iter().map(|q| vec![None; q.len()]).collect();
    }
    if shift != 0. {
        mesh.points.iter_mut().for_each(|q| q[1] += shift);
    }
}

pub fn build_screw(prm: &ScrewParams) -> Result<ScrewResult, ScrewError> {
    let cat = &*CATALOG;
    let mut warnings = Vec::new();
    let Some(size) = cat.groessen.get(prm.iso) else {
        return Err(format!("Unknown thread size {}", prm.iso));
    };
    if prm.part != PartKind::Screw {
        return crate::screw_nuts::build_nut_or_washer(prm, cat, &mut warnings);
    }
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
    let (mut mesh, tip, seat, top) = build_iso(prm, head, end, serrated, size, cat, &mut warnings)?;
    let shift = match prm.pivot {
        PIVOT_SEAT => -seat,
        PIVOT_TOP => -top,
        _ => -tip,
    };
    finish(&mut mesh, prm.uvs, shift);
    let total = top - tip;
    // A shoulder screw is named by its shoulder's length.
    let shoulder = shoulder_of(head, prm.iso);
    let nominal = seat - tip - shoulder.map_or(0., |s| s.1);
    let norm = norm_label(&cat.norm_of(head, end));
    let label = format!(
        "{}{} × {}  ·  {}{}{}  ·  {}  ·  overall {:.2} mm",
        if norm.is_empty() || norm == "-" {
            String::new()
        } else {
            format!("{norm}  ·  ")
        },
        prm.iso,
        mm(nominal * 1e3),
        head_name(head),
        if serrated { " serrated" } else { "" },
        shoulder.map_or(String::new(), |s| format!(", shoulder Ø{}", g(2e3 * s.0))),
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

/// A thread body's spec with the part's size, form and resolution.
fn body_spec<'a>(prm: &ScrewParams, size: &Size, y0: f64, y1: f64) -> BodySpec<'a> {
    let (d, p) = (size.d * 1e-3, size.p * 1e-3);
    let mut s = BodySpec::new(d, p, y0, y1, segments_for(prm.res.segments));
    s.form = size.form();
    s.mode = prm.res.mode;
    s.flank_points = prm.res.flank_points.min(4);
    s.fill = prm.res.fill;
    s.subd = prm.subd;
    s
}

fn build_iso(
    prm: &ScrewParams,
    head: &Head,
    end: &End,
    serrated: bool,
    size: &Size,
    cat: &Catalog,
    warnings: &mut Vec<String>,
) -> Result<(Part, f64, f64, f64), ScrewError> {
    let (d, p) = (size.d * 1e-3, size.p * 1e-3);
    let r_root = 0.5 * d - size.form().depth;
    let bottom_env = &end.huelle;
    let end_env_len = env_length(&envelope(bottom_env, d, r_root));
    if head.typ == "made" {
        return build_set_screw(prm, head, end, size, cat, end_env_len, warnings);
    }
    let n = segments_for(prm.res.segments);
    let rays = n * prm.res.head_factor.clamp(1, 4).next_power_of_two().min(4);
    let fill = prm.res.fill;
    let hmesh = procedural_head(
        prm.iso,
        head,
        serrated,
        rays,
        prm.subd,
        fill,
        prm.res.head_smooth,
    )?;
    warnings.extend(hmesh.notes.iter().cloned());
    let _ = p;
    build_iso_welded(prm, head, &hmesh, size, end, end_env_len, cat, warnings)
}

/// Set screw / threaded pin: the thread body with a shaped top.
fn build_set_screw(
    prm: &ScrewParams,
    head: &Head,
    end: &End,
    size: &Size,
    cat: &Catalog,
    end_env_len: f64,
    warnings: &mut Vec<String>,
) -> Result<(Part, f64, f64, f64), ScrewError> {
    let (d, p) = (size.d * 1e-3, size.p * 1e-3);
    let r_root = 0.5 * d - size.form().depth;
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
    if prm.thread_length > 0. {
        warnings.push("Set screws are threaded end to end".into());
    }
    let mut s = body_spec(prm, size, 0., ln);
    s.bottom_env = Some(&end.huelle);
    s.top_env = Some(top_env);
    s.bottom_cap = Some(bottom_cap(end, d));
    s.top_cap = Some(top_cap);
    s.end_len = end_env_len;
    s.top_len = top_len.max(p);
    s.top_piece = Piece::Head;
    let body = build_iso_body(&s)?;
    Ok((body.part, 0., ln, ln))
}

/// A head built from the catalog (hex head or a procedural head).
fn procedural_head(
    iso: &str,
    head: &Head,
    serrated: bool,
    rays: usize,
    subd: bool,
    fill: CapFill,
    smooth: usize,
) -> Result<HeadMesh, ScrewError> {
    let cat = &*CATALOG;
    let size = &cat.groessen[iso];
    let d = size.d * 1e-3;
    if let Some(eye) = &head.oese {
        let Some(&[d2, d3, d4, e, h]) = eye.masse_mm.get(iso) else {
            return Err(format!("The eye bolt isn't made in {iso}"));
        };
        let eye = crate::screw_eye_bolt::Eye {
            d2: d2 * 1e-3,
            d3: d3 * 1e-3,
            d4: d4 * 1e-3,
            e: e * 1e-3,
            h: h * 1e-3,
        };
        return Ok(crate::screw_eye_bolt::build_eye_head(eye, d, 0.5 * d, rays));
    }
    if let Some(hex) = &head.sechskant {
        let dims = hex.masse_mm.get(iso).filter(|v| v.len() >= 2);
        let Some(v) = dims else {
            return Err(format!("The hex head isn't made in {iso}"));
        };
        let h = HexHead {
            s: v[0] * 1e-3,
            k: v[1] * 1e-3,
            flange: (v.len() >= 4).then(|| (v[2] * 1e-3, v[3] * 1e-3)),
        };
        return Ok(screw_shells::build_hex_head(
            h,
            d,
            0.5 * d,
            rays,
            subd,
            fill,
        ));
    }
    let Some(spec) = &head.prozedural else {
        return Err(format!("Head '{}' has no procedural shape", head.key));
    };
    if !spec.schulter_mm.is_empty() && !spec.schulter_mm.contains_key(iso) {
        return Err(format!("The shoulder screw isn't made in {iso}"));
    }
    let serr = serrated && head.serrated;
    let (a, b) = match spec.antrieb.as_deref() {
        Some("sechskant") => {
            let a = spec.sw_mm.get(iso).copied().unwrap_or(0.8 * size.d);
            (a, a)
        }
        Some("kreuz") | Some("pozi") => {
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
    // The bore the shank (or the shoulder, or the square neck) leaves.
    let hole_r = match (spec.schulter_mm.get(iso), spec.vierkant) {
        (Some(&[ds, _]), _) => 0.5 * ds * 1e-3,
        (None, Some(_)) => NECK_BORE * d,
        (None, None) => 0.5 * d,
    };
    Ok(screw_heads::build_head(
        spec,
        d,
        (a * 1e-3, b * 1e-3),
        hole_r,
        serr,
        screw_heads::HeadDetail {
            rays,
            subd,
            fill,
            smooth,
        },
        scale,
    ))
}

/// Joins the ring `lower` (n points at y0, from angle 0) to `upper` (n ×
/// 2^k points at y1) on a cylinder of radius `r`: plain quads, or halving
/// bands with their middle points.
fn join_rings(body: &mut Part, lower: &[u32], upper: &[u32], r: f64, (y0, y1): (f64, f64)) {
    let levels = (upper.len() / lower.len()).trailing_zeros() as usize;
    let mut cur = lower.to_vec();
    for l in 0..levels {
        let (ya, yb) = (
            y0 + (y1 - y0) * l as f64 / levels as f64,
            y0 + (y1 - y0) * (l + 1) as f64 / levels as f64,
        );
        let count = 2 * cur.len();
        let ring_at = |body: &mut Part, k: usize, y: f64, of: usize| -> u32 {
            let th = 2. * std::f64::consts::PI * k as f64 / of as f64;
            body.points.push([r * th.cos(), y, -r * th.sin()]);
            body.points.len() as u32 - 1
        };
        let fine: Vec<u32> = if l + 1 == levels {
            upper.to_vec()
        } else {
            (0..count).map(|k| ring_at(body, k, yb, count)).collect()
        };
        let mids: Vec<u32> = (0..cur.len() / 2)
            .map(|t| ring_at(body, 4 * t + 2, 0.5 * (ya + yb), count))
            .collect();
        for q in halving_band(&cur, &fine, &mids) {
            body.push_poly(q, None, Piece::Shank, CHART_SHANK);
        }
        cur = fine;
    }
    if levels == 0 {
        for q in ring_quads(lower, upper) {
            body.push_poly(q, None, Piece::Shank, CHART_SHANK);
        }
    }
}

/// A ring of `n` points, radius `r`, at height `y`.
fn shank_ring(body: &mut Part, n: usize, r: f64, y: f64) -> Vec<u32> {
    (0..n)
        .map(|j| {
            let th = 2. * std::f64::consts::PI * j as f64 / n as f64;
            body.points.push([r * th.cos(), y, -r * th.sin()]);
            body.points.len() as u32 - 1
        })
        .collect()
}

/// A procedural head and the thread (and the plain shank of a partly
/// threaded screw) as one closed body.
#[allow(clippy::too_many_arguments)]
fn build_iso_welded(
    prm: &ScrewParams,
    head: &Head,
    hmesh: &HeadMesh,
    size: &Size,
    end: &End,
    end_env_len: f64,
    cat: &Catalog,
    warnings: &mut Vec<String>,
) -> Result<(Part, f64, f64, f64), ScrewError> {
    let (d, p) = (size.d * 1e-3, size.p * 1e-3);
    let seat_l = hmesh.seat;
    // Countersunk heads: the nominal length includes the cone (as the
    // norms say), and the "seat" is the flush edge. senk_hoehe is that
    // edge in y/d from the cone's start, scaled like the head.
    let senk = head.prozedural.as_ref().map_or(0., |s| {
        s.senk_hoehe.unwrap_or(0.) * d * s.skalierung.get(prm.iso).copied().unwrap_or(1.)
    });
    let hpart = &hmesh.part;
    let shoulder = shoulder_of(head, prm.iso);
    let neck = head.prozedural.as_ref().and_then(|s| s.vierkant);
    // The square neck and the slope below it.
    let neck_len = neck.map_or(0., |n| (n[1] + NECK_DROP) * d);
    let levels = (hmesh.ring.len() / segments_for(prm.res.segments)).trailing_zeros();
    // A short shank ring between thread and fillet holds the bands.
    let gap = 0.03 * d * f64::from(levels.max(1));
    let mut ln = target_nominal(prm, cat, head, warnings);
    if let Some((_, b)) = shoulder {
        ln += b; // the nominal length is the shoulder's
    }
    // At least three pitches of thread above the end's shape.
    let min_len = (end_env_len + 3. * p)
        .max(end_env_len + 3. * p - hmesh.ring_y + seat_l + senk + gap + neck_len);
    if ln < min_len {
        warnings.push(format!(
            "Length raised to the minimum {:.2} mm",
            min_len * 1e3
        ));
        ln = min_len;
    }
    let dy = ln - seat_l - senk; // seat (or flush edge) at y = ln
    let y_head = hmesh.ring_y + dy;
    let y_foot = y_head - neck_len;
    let y1 = y_foot - gap;
    // Partly threaded: the thread stops at b, a plain shank (or the
    // shoulder) runs on.
    let b = shoulder.map_or(prm.thread_length, |s| s.1);
    let y_thread = if shoulder.is_some() {
        b.min(y1 - p)
    } else if b > 0. && b < y1 - 3. * p {
        b.max(end_env_len + 3. * p)
    } else {
        if b > 0. {
            warnings.push("Thread length reaches the head: threaded to the head".into());
        }
        y1
    };
    let mut s = body_spec(prm, size, 0., y_thread);
    s.bottom_env = Some(&end.huelle);
    s.runout_to = Some(y_thread);
    s.bottom_cap = Some(bottom_cap(end, d));
    s.end_len = end_env_len;
    let Body {
        part: mut body,
        top_ring,
        ..
    } = build_iso_body(&s)?;
    let Some(mut ring_a) = top_ring else {
        return Err("Thread top not closed".into());
    };
    let r = shoulder.map_or(0.5 * d, |s| s.0);
    if y_thread < y1 {
        // The shank: one row of quads up to the band.
        let n = ring_a.len();
        if shoulder.is_some() {
            // The shoulder's flat end, out from the thread.
            let ring_e = shank_ring(&mut body, n, r, y_thread);
            for q in ring_quads(&ring_a, &ring_e) {
                body.push_poly(q, None, Piece::Shank, CHART_HEAD);
            }
            ring_a = ring_e;
        }
        let ring_s = shank_ring(&mut body, n, r, y1);
        for q in ring_quads(&ring_a, &ring_s) {
            body.push_poly(q, None, Piece::Shank, CHART_SHANK);
        }
        ring_a = ring_s;
    }
    let base = body.points.len() as u32;
    body.append(hpart, Some(Piece::Head), dy);
    let mut ring_b: Vec<u32> = hmesh.ring.iter().map(|i| base + i).collect();
    let mut y_b = y_head;
    if let Some([side, h]) = neck {
        let ys = (y_head, y_head - h * d, y_foot);
        ring_b = build_neck(&mut body, &ring_b, side * d, r, ys);
        y_b = y_foot;
    }
    join_rings(&mut body, &ring_a, &ring_b, r, (y1, y_b));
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
pub fn add_marks(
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
        let mut marks = Part {
            points: pts,
            ..Default::default()
        };
        for q in polys {
            marks.push_poly(q, None, Piece::Marking, CHART_MARK);
        }
        body.append(&marks, Some(Piece::Marking), dy);
    }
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
        "schlitz_zylinder" => "Slotted Cheese Head Screw",
        "schlitz_linsen" => "Slotted Pan Head Screw",
        "schlitz_senk" => "Slotted Countersunk Screw",
        "schlitz_linsensenk" => "Slotted Raised Countersunk Screw",
        "pozi_linsen" => "Pozidriv Pan Head Screw",
        "pozi_senk" => "Pozidriv Countersunk Screw",
        "sechskant_flansch" => "Hex Flange Bolt",
        "inbus_flach" => "Hex Socket Low Head Cap Screw",
        "inbus_flansch" => "Hex Socket Flange Button Head Screw",
        "kreuz_trompete" => "Drywall Screw (Phillips Bugle Head)",
        "schloss" => "Carriage Bolt",
        "passschraube" => "Hex Socket Shoulder Screw",
        "ringschraube" => "Lifting Eye Bolt",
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
