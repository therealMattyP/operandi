//! ME-T01 Edge Bevel and ME-T07 Edge Chamfer.
//!
//! Both widen selected edges into strips while the
//! polygons on either side stay in their planes and shrink:
//! * **Edge Bevel** (Inset mode): each end of the edge moves the Inset
//!   distance along the side edges of the neighbouring polygons. Round Level
//!   adds rows between the two new edges.
//! * **Edge Chamfer**: the new edges are offset in parallel to the source edge
//!   (each end moves along its side edge far enough that the new edge is
//!   Offset away), which keeps the strip even. Segments rows round it.
//!
//! Rows follow a circular arc whose corner is the source edge (Depth 100%);
//! Depth 0% keeps them flat on the chord. The construction itself is in
//! `edge_bevel_junctions` (specifications/edge-bevel-chamfer-2026-11-02);
//! this module holds the options and the entry points. UV maps follow the
//! shared provisional rule in `corner_uv`; corner weights, colors and typed
//! maps are interpolated the same way, and new polygons join their
//! template polygon's sets.
use crate::edges::bad_edge_work::BadEdgeWork;
use crate::edges::{edge_bevel_hold, edge_chamfer_rim, edge_chamfer_stop};
use crate::topology::edge_key;
use crate::{Mesh, Result};
use std::collections::{BTreeMap, BTreeSet};

/// How the width is measured (EBC-D-01/02, EBC-P-04, EBC-B3-01).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum EdgeBevelMode {
    /// Each side moves the width along its polygon.
    #[default]
    Inset,
    /// The width is read across the corner the edge makes; the distance each
    /// side moves depends on the angle between the two polygons.
    Width,
}

/// Profile shape (EBC-D-01: Round, Square, Sharp; Edge Chamfer has Round and
/// Square).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum EdgeBevelShape {
    #[default]
    Round,
    /// EBC-P-02 / EBC-B3-08: the profile goes through the original edge, two
    /// flat segments whatever the level.
    Square,
    /// Measured the same as Square at Levels 1–3 (EBC-B3-08).
    Sharp,
}

/// Edge Chamfer's Edge End (EBC-D-02, EBC-B3-07).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum EdgeEnd {
    #[default]
    Profile,
    TriangleFan,
}

/// Edge Bevel's Mitering Style (a tester's request, 2026-11-24, named
/// Corner Pattern until 2026-11-25; proposal, EBC-Q-CP1): how the opening
/// is filled where strips of two or more rows meet at a point. The panel
/// shows `NoMitering` as Neutral and `Balanced` as Default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CornerPattern {
    /// Balanced's layout with nothing bent sideways (the tester's Maya No
    /// Mitering picture, 2026-11-24; shown as Neutral): the
    /// strips that end on the rounded outline end in a round standing
    /// upright, so the corner's lines run straight up to the outline and
    /// its rows are plain chevrons.
    NoMitering,
    /// Where two split lines run into the corner, the outline between them
    /// is rounded around the old point and the corner is an even grid, the
    /// rows wrapping across (the tester's pick, 2026-11-24, formerly None).
    /// Elsewhere, Patch's grid. Shown as Default, and the default (the
    /// tester, 2026-11-26).
    #[default]
    Balanced,
    /// EBC-J-05: a grid of quads per strip corner, each strip's rows bending
    /// around into the next (the measured fill).
    Patch,
    /// The third strip's lines close in on one pole like a pointed (gothic)
    /// arch, and the rows nest under it as smooth arches shaped like that
    /// strip's end (Maya's Uniform; smoothed for the tester, 2026-11-25).
    Uniform,
    /// A narrow arch pinched to a sharp spike, its rows meeting in straight
    /// V seams (the tester's request, 2026-11-24, from an earlier build).
    Pinch,
    /// Rings around one pole point, one per row pair, closed at the pole.
    Radial,
}

impl CornerPattern {
    /// Balanced and No Mitering: the outline between two split lines is
    /// rounded instead of closed to one mitre point.
    pub fn rounds_outline(self) -> bool {
        matches!(self, Self::Balanced | Self::NoMitering)
    }
}

/// The options of Edge Bevel and Edge Chamfer besides width, rows and Depth.
/// Defaults are the values after Reset (EBC-D-01/02).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct EdgeBevelOptions {
    pub mode: EdgeBevelMode,
    pub shape: EdgeBevelShape,
    /// Edge Chamfer: each side moves far enough that the new edge is Offset
    /// away from the source edge (on), or the Offset along the side edge
    /// (off, like Edge Bevel's Inset). Edge Bevel ignores it.
    pub parallel: bool,
    /// Edge Bevel: each strip keeps the full width at a corner, its sides
    /// running on until they cross (on), as Edge Chamfer's Parallel does, or
    /// each corner point moves the width along the corner (off, EB-FOLD-03,
    /// as measured). Off here; the tool starts with it on (the maintainer,
    /// 2027-01-02), also where its remembered values are older than it.
    #[serde(default = "tool_starts_even")]
    pub even_width: bool,
    /// Edge Bevel: the polygons beside the bevel keep their shading and only
    /// the strips turn (`edge_bevel_shading.rs`). The tool alone reads it.
    pub clean_shading: bool,
    /// Edge Chamfer: the whole chamfer stops as soon as two sliding points
    /// meet on an unselected edge, or one reaches its far end; in Mode Width
    /// each point stops by itself (CSE-01..13, `edge_chamfer_stop.rs`).
    pub stop_at_edge: bool,
    /// New points that land on another point merge with it. Edge Chamfer:
    /// provisional (EBC-Q10). Edge Bevel: the whole bevel also stops where
    /// its points first meet (`edge_bevel_hold.rs`).
    pub auto_weld: bool,
    pub edge_end: EdgeEnd,
    /// The new polygons get `material` (provisional, EBC-Q05).
    pub use_material: bool,
    pub material: String,
    /// Edge Bevel's Mitering field and second handle (a tester's request,
    /// 2026-11-23; called Support Edges in this module): one more row of
    /// edges this far beyond the bevel on each side, in the neighbouring
    /// polygons' planes; 0 adds none. Edge Chamfer's Mitering, with its own
    /// rules (ECO-03, `edge_chamfer_mitering.rs`).
    pub support: f64,
    /// A selected open rim edge grows a flap (on), or is left alone (off)
    /// (ECO-06, `edge_chamfer_rim.rs`): Edge Chamfer, and the Edge Bevel
    /// tool (`edge_bevel_tool`).
    pub boundary_extend: bool,
    /// Edge Bevel: how corners where strips meet are filled (Patch, the
    /// measured fill, by default). Edge Chamfer ignores it.
    pub corner: CornerPattern,
    /// A profile from the shared library (PR-11, PR-21): it replaces the
    /// Round/Square/Sharp shape across the strip; on Edge Chamfer only
    /// Round (CPF-13, `edge_chamfer_profile.rs`). `reverse_inset` is the
    /// panel's Reverse Depth; Keep Aspect and Inset aren't used here
    /// (Depth already sets the bulge).
    pub profile: crate::ProfilePick,
    /// A Mesh Stack step rather than the tool: which polygon its new ones
    /// copy wasn't measured (EBC-Q-MAT2). Never saved.
    #[serde(skip)]
    pub stack_step: bool,
}
impl Default for EdgeBevelOptions {
    fn default() -> Self {
        Self {
            mode: EdgeBevelMode::Inset,
            shape: EdgeBevelShape::Round,
            parallel: true,
            even_width: false,
            clean_shading: false,
            stop_at_edge: true,
            auto_weld: false,
            edge_end: EdgeEnd::Profile,
            use_material: false,
            material: "Default".into(),
            support: 0.,
            boundary_extend: true,
            corner: CornerPattern::Balanced,
            profile: crate::ProfilePick::default(),
            stack_step: false,
        }
    }
}

/// Even Width where the Edge Bevel tool starts from scratch.
fn tool_starts_even() -> bool {
    true
}

/// What Edge Bevel / Edge Chamfer keep between uses besides the width,
/// which the tool memory keeps (tool_memory.rs; TLM-01/02 replaced
/// EBC-Q10's "starts at zero", #1424).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct EdgeBevelPreset {
    pub segments: u32,
    pub depth: f64,
    pub options: EdgeBevelOptions,
}
impl Default for EdgeBevelPreset {
    fn default() -> Self {
        Self {
            segments: 1,
            depth: 100.,
            options: EdgeBevelOptions {
                even_width: tool_starts_even(),
                ..Default::default()
            },
        }
    }
}

/// One Edge Bevel / Edge Chamfer application.
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeBevelSettings {
    /// Inset (Edge Bevel), Offset (Edge Chamfer) or Width, in mesh units.
    pub width: f64,
    /// Profile segments: Segments, or 2 × Round Level (EBC-B3-02), at least 1.
    pub rows: u32,
    /// Depth in percent (EBC-P-03).
    pub depth: f64,
    /// Edge Chamfer rather than Edge Bevel.
    pub chamfer: bool,
    pub options: EdgeBevelOptions,
}

/// The beveled mesh and what each tool selects afterwards.
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeBevelResult {
    pub mesh: Mesh,
    /// Every edge of the new strips.
    pub strip_edges: Vec<(u32, u32)>,
    /// What the tool selects after it applies: the strips' edges for Edge
    /// Bevel (EBC-J-01), nothing for Edge Chamfer, except the edges through
    /// the original corner with the Square shape (EBC-P-02).
    pub selected_after: Vec<(u32, u32)>,
}

/// Bevel (`parallel = false`) or chamfer (`parallel = true`) the selected
/// edges by `width` with `rows` rows (1 = flat strip) and `depth` (0..100 %).
/// Returns the mesh and the strip's edges.
pub fn edge_bevel_geometry(
    mesh: &Mesh,
    edges: &[(u32, u32)],
    width: f64,
    rows: u32,
    depth: f64,
    parallel: bool,
) -> Result<(Mesh, Vec<(u32, u32)>)> {
    edge_bevel_geometry_weighted(mesh, edges, width, rows, depth, parallel, None)
}

/// Edge Bevel with a falloff: the width at each end of an edge is scaled by
/// that end point's weight (FAL-T-02).
pub fn edge_bevel_geometry_weighted(
    mesh: &Mesh,
    edges: &[(u32, u32)],
    width: f64,
    rows: u32,
    depth: f64,
    parallel: bool,
    weights: Option<&[f64]>,
) -> Result<(Mesh, Vec<(u32, u32)>)> {
    let settings = EdgeBevelSettings {
        width,
        rows,
        depth,
        chamfer: parallel,
        options: Default::default(),
    };
    edge_bevel_with(mesh, edges, &settings, weights).map(|r| (r.mesh, r.strip_edges))
}

/// Most Segments (rows across the strip) a field accepts. Memory is
/// guarded separately: rows x selected edges must fit the mesh size limit.
pub const MAX_ROWS: u32 = 1024;

/// Edge Bevel / Edge Chamfer with every option.
pub fn edge_bevel_with(
    mesh: &Mesh,
    edges: &[(u32, u32)],
    settings: &EdgeBevelSettings,
    weights: Option<&[f64]>,
) -> Result<EdgeBevelResult> {
    let what = if settings.chamfer {
        "Edge Chamfer"
    } else {
        "Edge Bevel"
    };
    let selected: BTreeSet<(u32, u32)> = edges.iter().map(|&(a, b)| edge_key(a, b)).collect();
    check_settings(mesh, &selected, settings, what)?;
    let (width, support) = (settings.width, settings.options.support);
    if settings.chamfer {
        let held = edge_chamfer_stop::held(mesh, &selected, settings, weights);
        // CSE-12: the other edges hold at the limit the rim edges count in;
        // the flaps keep growing with the Offset.
        let inner = held.as_ref().unwrap_or(settings);
        if let Some(r) = with_open_edges(mesh, &selected, (settings, inner), weights, what)? {
            return Ok(r);
        }
        if let Some(held) = held {
            return edge_bevel_with(mesh, edges, &held, weights);
        }
    }
    if width == 0. && support > 0. && settings.chamfer {
        mesh_can_be_bevelled(mesh, weights, what)?;
        return crate::edges::edge_chamfer_mitering::add_beside_edges(
            mesh, &selected, support, what,
        );
    }
    if width == 0. && support > 0. {
        // No bevel, only the inset: an edge on each side of each selected
        // edge, `support` away in its polygons' planes, the edge itself kept
        // (the Square shape does exactly this, EBC-P-02).
        let square = EdgeBevelSettings {
            width: support,
            rows: 1,
            options: EdgeBevelOptions {
                shape: EdgeBevelShape::Square,
                support: 0.,
                profile: Default::default(),
                ..settings.options.clone()
            },
            ..settings.clone()
        };
        return edge_bevel_with(mesh, edges, &square, weights);
    }
    if width == 0. {
        let edges: Vec<_> = selected.into_iter().collect();
        return Ok(EdgeBevelResult {
            mesh: mesh.clone(),
            selected_after: if settings.chamfer {
                Vec::new()
            } else {
                edges.clone()
            },
            strip_edges: edges,
        });
    }
    mesh_can_be_bevelled(mesh, weights, what)?;
    let held = edge_bevel_hold::held(mesh, &selected, settings, weights, what);
    let settings = held.as_ref().unwrap_or(settings);
    if settings.chamfer && !mesh.attributes.extrude_edge_uses.is_empty() {
        // Not measured: docs/questions/tools-near-bad-edges.md.
        return Err(format!(
            "{what} doesn't work yet on a mesh where three polygons share an edge or neighbours face opposite ways; nothing changed"
        ));
    }
    if let Some(result) = near_bad_edges(mesh, &selected, settings, weights, what)? {
        return Ok(result);
    }
    if support == 0. {
        return crate::edge_bevel_junctions::general(mesh, &selected, settings, weights, what);
    }
    let plain = EdgeBevelSettings {
        options: EdgeBevelOptions {
            support: 0.,
            ..settings.options.clone()
        },
        ..settings.clone()
    };
    if settings.chamfer {
        let (chamfered, outline) =
            crate::edge_bevel_junctions::outlined(mesh, &selected, &plain, weights, what)?;
        let source_faces = mesh.faces.len();
        return crate::edges::edge_chamfer_mitering::add(
            chamfered,
            &outline,
            source_faces,
            support,
            what,
        );
    }
    let bevelled = crate::edge_bevel_junctions::general(mesh, &selected, &plain, weights, what)?;
    // The polygons beside the bevelled edges (the bevel keeps their slots)
    // follow the strip's side; the polygons at the strips' ends get one
    // straight edge across (EBM-01).
    let beside: BTreeSet<usize> = (0..mesh.faces.len())
        .filter(|&f| {
            let v = &mesh.faces[f].vertices;
            (0..v.len()).any(|i| selected.contains(&edge_key(v[i], v[(i + 1) % v.len()])))
        })
        .collect();
    add_support_edges(bevelled, &beside, mesh.faces.len(), support, what)
}

/// What the Edge Bevel and Edge Chamfer tools make: [`edge_bevel_with`], and
/// with Edge Bevel too, selected open edges grow a flap or are left alone
/// (Boundary Extend). Everything else that bevels (Mesh Stack steps, Poly
/// Haul) still refuses open edges, so saved scenes keep their look.
pub fn edge_bevel_tool(
    mesh: &Mesh,
    edges: &[(u32, u32)],
    settings: &EdgeBevelSettings,
    weights: Option<&[f64]>,
) -> Result<EdgeBevelResult> {
    if !settings.chamfer {
        let what = "Edge Bevel";
        let selected = edges.iter().map(|&(a, b)| edge_key(a, b)).collect();
        check_settings(mesh, &selected, settings, what)?;
        let same = (settings, settings);
        if let Some(r) = with_open_edges(mesh, &selected, same, weights, what)? {
            return Ok(r);
        }
    }
    edge_bevel_with(mesh, edges, settings, weights)
}

/// The bevel where some selected edges are open ones, or `None` when none
/// is: the others bevelled with `inner`, then the flaps with `settings`.
fn with_open_edges(
    mesh: &Mesh,
    selected: &BTreeSet<(u32, u32)>,
    (settings, inner): (&EdgeBevelSettings, &EdgeBevelSettings),
    weights: Option<&[f64]>,
    what: &str,
) -> Result<Option<EdgeBevelResult>> {
    let rims = edge_chamfer_rim::rim_edges(mesh, selected);
    if rims.is_empty() {
        return Ok(None);
    }
    mesh_can_be_bevelled(mesh, weights, what)?;
    let others = edge_chamfer_rim::others(selected, &rims);
    let bevelled = if others.is_empty() {
        EdgeBevelResult {
            mesh: mesh.clone(),
            strip_edges: Vec::new(),
            selected_after: Vec::new(),
        }
    } else {
        edge_bevel_with(mesh, &others, inner, weights)?
    };
    edge_chamfer_rim::extend(bevelled, mesh, &rims, settings, weights, what).map(Some)
}

/// Refuses settings neither tool can work with.
fn check_settings(
    mesh: &Mesh,
    selected: &BTreeSet<(u32, u32)>,
    settings: &EdgeBevelSettings,
    what: &str,
) -> Result<()> {
    mesh.validate()?;
    let EdgeBevelSettings {
        width, rows, depth, ..
    } = *settings;
    if !width.is_finite()
        || width < 0.
        || !(1..=MAX_ROWS).contains(&rows)
        // DT-21 (measured): Depth has no limit either way; the bulge grows
        // in a straight line with it, and a negative one bends inward.
        || !depth.is_finite()
    {
        return Err(format!(
            "{what} needs a nonnegative width, 1–{MAX_ROWS} rows and a finite Depth"
        ));
    }
    if settings.options.use_material && settings.options.material.trim().is_empty() {
        return Err(format!(
            "{what}: enter a material name or untick Use Material"
        ));
    }
    if selected.is_empty() {
        return Err(format!("Select edges for {what}"));
    }
    // Each selected edge makes about `rows` polygons, or as many as an Edge
    // Chamfer's profile has pieces (CPF-12).
    let profile = settings
        .chamfer
        .then(|| crate::edges::edge_chamfer_profile::laid(&settings.options))
        .flatten();
    let across = profile.map_or(rows as usize, |laid| laid.len() - 1);
    let added = selected.len().saturating_mul(across);
    if added.saturating_add(mesh.faces.len()) > crate::MAX_MESH_ELEMENTS {
        return Err(format!(
            "{what}: that many rows would make the mesh too large"
        ));
    }
    let support = settings.options.support;
    if !support.is_finite() || support < 0. {
        return Err(format!(
            "{what}: Mitering Offset must be a distance of 0 or more"
        ));
    }
    Ok(())
}

/// Edge Bevel where a selected edge touches a bad one (BED-50, BED-51,
/// BED-72); `None` when none does.
fn near_bad_edges(
    mesh: &Mesh,
    selected: &BTreeSet<(u32, u32)>,
    settings: &EdgeBevelSettings,
    weights: Option<&[f64]>,
    what: &str,
) -> Result<Option<EdgeBevelResult>> {
    let ends: BTreeSet<u32> = selected.iter().flat_map(|&(a, b)| [a, b]).collect();
    let inset = |v: u32| settings.width * weights.map_or(1., |w| w[v as usize]);
    let Some(ready) = BadEdgeWork::start(mesh, &ends, selected, &inset, what)? else {
        return Ok(None);
    };
    // Only one flat segment is measured beside a third polygon.
    let measured = EdgeBevelOptions {
        use_material: settings.options.use_material,
        material: settings.options.material.clone(),
        stack_step: settings.options.stack_step,
        even_width: settings.options.even_width,
        clean_shading: settings.options.clean_shading,
        boundary_extend: settings.options.boundary_extend,
        ..EdgeBevelOptions::default()
    };
    if settings.rows != 1 || settings.options != measured {
        ready.refuse_beside_a_third_polygon()?;
    }
    let edges: Vec<(u32, u32)> = selected.iter().copied().collect();
    let weights = ready.weights(weights);
    let result = edge_bevel_with(&ready.mesh, &edges, settings, weights.as_deref())?;
    ready.finish_edge_bevel(result).map(Some)
}

/// Refuses the mesh data neither tool can carry yet.
fn mesh_can_be_bevelled(mesh: &Mesh, weights: Option<&[f64]>, what: &str) -> Result<()> {
    // Vertex normal maps are carried (`edge_bevel_junctions`): a mesh with
    // hard edges always has one, and refusing it left Edge Bevel doing
    // nothing on such meshes (forum report, 2026-11-22).
    // Corner weights, colors, typed maps and polygon sets are carried too
    // (`edge_bevel_junctions`); a mesh with weights or colors refused here
    // left Edge Bevel doing nothing on it (tester's report, 2026-11-29).
    if mesh.faces.iter().any(|f| f.uv.is_some()) {
        return Err(format!(
            "{what} cannot yet remap legacy per-polygon UVs; nothing changed"
        ));
    }
    if weights.is_some_and(|w| w.len() != mesh.vertices.len()) {
        return Err(format!("{what}: falloff weights are out of date"));
    }
    Ok(())
}

/// One row of Support Edges in polygon `face`: from one cut on a side edge
/// to the other, through `through` (the outline's inset corners).
struct SupportRow {
    face: usize,
    ends: [crate::slice_cut::EdgeCut; 2],
    through: Vec<glam::DVec3>,
    /// The outline's corner each `through` point is inset from.
    corners: Vec<u32>,
    /// Across a strip's end polygon (EBM-01) rather than beside a strip.
    across_end: bool,
}

/// Cut the rows that `keep` keeps, then mitre each band's inset corners;
/// returns the cut and its edge cuts.
fn cut_support_rows(
    mesh: &Mesh,
    rows: &[SupportRow],
    keep: impl Fn(&SupportRow) -> bool,
) -> Result<(crate::slice_cut::CutResult, Vec<crate::slice_cut::EdgeCut>)> {
    use crate::slice_cut::{Chord, InnerPoint, Node};
    let (mut cuts, mut inner, mut chords) = (Vec::new(), Vec::new(), Vec::new());
    for row in rows.iter().filter(|r| keep(r)) {
        cuts.extend(row.ends);
        let first = inner.len();
        inner.extend(
            row.through
                .iter()
                .map(|&at| InnerPoint { face: row.face, at }),
        );
        chords.push(Chord {
            face: row.face,
            from: Node::Cut(cuts.len() - 2),
            to: Node::Cut(cuts.len() - 1),
            through: (first..inner.len()).collect(),
        });
    }
    let mut cut = crate::slice_cut::cut(mesh, &cuts, &inner, &chords)?;
    let corners = rows.iter().filter(|r| keep(r)).flat_map(|r| &r.corners);
    for (&corner, &point) in corners.zip(&cut.inner_points) {
        cut.mesh = mitre_band(&cut.mesh, corner, point)?;
    }
    Ok((cut, cuts))
}

/// EBV-04 (research 2026-12-11, T3): where a band turns a corner of the
/// bevelled outline, an edge runs from that corner to the band's inset
/// corner, so each strip's band is its own quad, meeting on a mitre.
fn mitre_band(mesh: &Mesh, corner: u32, point: u32) -> Result<Mesh> {
    let band = (0..mesh.faces.len()).find_map(|f| {
        let v = &mesh.faces[f].vertices;
        let (a, b) = (
            v.iter().position(|&x| x == corner)?,
            v.iter().position(|&x| x == point)?,
        );
        let n = v.len();
        // Already joined by an edge: nothing to split.
        ((a + 1) % n != b && (b + 1) % n != a).then_some((f, a, b))
    });
    match band {
        Some((f, a, b)) => crate::polygons::polygon_split::cut_face(mesh, f, a, b),
        None => Ok(mesh.clone()),
    }
}

/// Support Edges on a finished bevel: in each polygon next to a strip (a
/// strip edge on it), a row of edges `support` further along that
/// polygon's side edges, cut through the shared slice engine so every
/// polygon on those side edges takes the new points and corner data
/// follows. A side edge too short for the distance gets no row there.
///
/// EBM-01..05 (research 2026-12-11): the rows wrap the strips' ends too,
/// one closed ring around the bevelled area. A polygon `beside` a
/// bevelled edge follows the strip's outline (turning each corner of it);
/// a polygon at a strip's end gets one straight edge between the two side
/// rows' points, so the band between the bevel's end and that edge is one
/// flat polygon (EBM-03: a quad at Segments 1, a pentagon at Round Level
/// 1).
///
/// EBV-01..06 (research 2026-12-11): the bevelled area is the strips plus
/// every polygon the bevel added (`source_faces` and up: the caps closing
/// a strip's end where four or more polygons met, corner fills). The ring
/// goes round the caps too, one band in each polygon bordering them; the
/// caps themselves are left as they are.
fn add_support_edges(
    bevel: EdgeBevelResult,
    beside: &BTreeSet<usize>,
    source_faces: usize,
    support: f64,
    what: &str,
) -> Result<EdgeBevelResult> {
    use crate::slice_cut::EdgeCut;
    let mesh = &bevel.mesh;
    let strip: BTreeSet<(u32, u32)> = bevel
        .strip_edges
        .iter()
        .map(|&(a, b)| edge_key(a, b))
        .collect();
    let ring = |f: usize| {
        let v = &mesh.faces[f].vertices;
        (0..v.len()).map(move |i| (v[i], v[(i + 1) % v.len()]))
    };
    // A polygon of the bevelled area: one the bevel added (after the
    // source polygons, which keep their slots), or one whose every edge is
    // a strip edge.
    let is_strip: Vec<bool> = (0..mesh.faces.len())
        .map(|f| {
            !mesh.is_polyline(f)
                && (f >= source_faces || ring(f).all(|(a, b)| strip.contains(&edge_key(a, b))))
        })
        .collect();
    let mut on_strip_polygon: BTreeSet<(u32, u32)> = BTreeSet::new();
    for f in (0..mesh.faces.len()).filter(|&f| is_strip[f]) {
        on_strip_polygon.extend(ring(f).map(|(a, b)| edge_key(a, b)));
    }
    let at = |v: u32| mesh.vertices[v as usize];
    let unit = |from: u32, to: u32| (at(to) - at(from)).normalize_or_zero();
    let mut rows: Vec<SupportRow> = Vec::new();
    for (f, &strip_polygon) in is_strip.iter().enumerate() {
        if strip_polygon || mesh.is_polyline(f) {
            continue;
        }
        let follows_outline = beside.contains(&f);
        let v = &mesh.faces[f].vertices;
        let n = v.len();
        // Which of the polygon's sides lie on a strip (side i runs from
        // corner i to corner i + 1).
        let on: Vec<bool> = (0..n)
            .map(|i| on_strip_polygon.contains(&edge_key(v[i], v[(i + 1) % n])))
            .collect();
        if on.iter().all(|&o| o) {
            continue;
        }
        // Each run of strip sides gets one row: it starts and ends on the
        // side edges leaving the run, and turns each corner inside the run at
        // `support` from both of its strip sides (an inset corner).
        for first in (0..n).filter(|&i| on[i] && !on[(i + n - 1) % n]) {
            let mut last = first;
            while on[(last + 1) % n] {
                last = (last + 1) % n;
            }
            let start = v[first];
            let end = v[(last + 1) % n];
            let (from_side, to_side) = (v[(first + n - 1) % n], v[(last + 2) % n]);
            let along = |from: u32, to: u32| {
                let length = at(from).distance(at(to));
                (length > support * (1. + 1e-9)).then(|| support / length)
            };
            let (Some(t0), Some(t1)) = (along(start, from_side), along(end, to_side)) else {
                continue;
            };
            let (mut through, mut corners) = (Vec::new(), Vec::new());
            let mut i = first;
            while follows_outline && i != last {
                let corner = (i + 1) % n;
                let (c, back, ahead) = (v[corner], v[i], v[(corner + 1) % n]);
                through.push(at(c) + (unit(c, back) + unit(c, ahead)) * support);
                corners.push(c);
                i = corner;
            }
            let cut = |a, b, t| EdgeCut { a, b, t, at: None };
            rows.push(SupportRow {
                face: f,
                ends: [cut(start, from_side, t0), cut(end, to_side, t1)],
                through,
                corners,
                across_end: !follows_outline,
            });
        }
    }
    if rows.is_empty() {
        return Ok(bevel);
    }
    // Two ends' rows across one end polygon can run into each other when
    // the strips' ends are close (three sides of a square bevelled wide):
    // those end polygons then keep no row (provisional, EBM-Q1), as before
    // EBM-01, so a drag of the Mitering handle keeps working.
    let (cut, cuts) = match cut_support_rows(mesh, &rows, |_| true) {
        Err(_) if rows.iter().any(|r| r.across_end) => {
            cut_support_rows(mesh, &rows, |r| !r.across_end)
        }
        done => done,
    }
    .map_err(|e| format!("{what}: Mitering Offset: {e}"))?;
    Ok(EdgeBevelResult {
        strip_edges: split_edges(&bevel.strip_edges, &cuts, &cut),
        selected_after: split_edges(&bevel.selected_after, &cuts, &cut),
        mesh: cut.mesh,
    })
}

/// `edges` with each one that `cuts` split named by its pieces. The rows
/// split some of the bevel's own edges (where a strip's end lies along a
/// side edge, as at the open ends of three sides of a square). The strips
/// and the selection name the pieces instead: the old edges no longer
/// exist, and a selection naming them was refused on the next change
/// ("Invalid component selection").
pub(crate) fn split_edges(
    edges: &[(u32, u32)],
    cuts: &[crate::slice_cut::EdgeCut],
    cut: &crate::slice_cut::CutResult,
) -> Vec<(u32, u32)> {
    let mut on_edge: BTreeMap<(u32, u32), Vec<u32>> = BTreeMap::new();
    for (c, &point) in cuts.iter().zip(&cut.cut_points) {
        let points = on_edge.entry(edge_key(c.a, c.b)).or_default();
        if !points.contains(&point) {
            points.push(point);
        }
    }
    let mut out = Vec::new();
    for &(a, b) in edges {
        let Some(points) = on_edge.get(&edge_key(a, b)) else {
            out.push((a, b));
            continue;
        };
        let from = cut.mesh.vertices[a as usize];
        let mut chain = points.clone();
        chain.sort_by(|&p, &q| {
            let d = |v: u32| cut.mesh.vertices[v as usize].distance_squared(from);
            d(p).total_cmp(&d(q))
        });
        chain.insert(0, a);
        chain.push(b);
        out.extend(chain.windows(2).map(|w| edge_key(w[0], w[1])));
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// EdgeBevelTool's last-used values (preset_store.rs).
pub enum EdgeBevelToolPreset {}
impl crate::PresetKey for EdgeBevelToolPreset {
    const NAME: &str = "EdgeBevelToolPreset";
    type Value = EdgeBevelPreset;
}

/// EdgeChamferTool's last-used values (preset_store.rs).
pub enum EdgeChamferToolPreset {}
impl crate::PresetKey for EdgeChamferToolPreset {
    const NAME: &str = "EdgeChamferToolPreset";
    type Value = EdgeBevelPreset;
}
/// The picked profile laid across an Edge Bevel strip (PR-21): `rows` + 1 points from
/// the first side (0, 0) to the second (1, 1), in the strip's corner frame
/// where (1, 0) is the far corner of the parallelogram on the two sides (so
/// Round bulges toward the original edge, Cove away from it). The profile is
/// turned and scaled so its first point lands on (0, 0) and its last on
/// (1, 1); a groove's depth goes into the surface. Rows 1 uses the
/// profile's own points (at most 64 rows), any other count resamples it
/// evenly (provisional, EBC-Q-PRF1). `None` with no profile picked.
pub fn strip_profile(pick: &crate::ProfilePick, rows: u32) -> Option<Vec<glam::DVec2>> {
    use glam::DVec2;
    let shape = pick.shape.as_ref()?;
    let mut points = shape.points();
    if shape.shape().map(|s| s.group()) == Some(crate::ProfileGroup::Grooves) {
        for q in &mut points {
            q.y = -q.y;
        }
    }
    let (&a, &b) = (points.first()?, points.last()?);
    let chord = b - a;
    if chord.length_squared() < 1e-18 {
        return None;
    }
    // z' = (z - a) (1 + i) / (b - a), as complex numbers.
    let target = DVec2::ONE;
    let scale = DVec2::new(
        target.x * chord.x + target.y * chord.y,
        target.y * chord.x - target.x * chord.y,
    ) / chord.length_squared();
    let mut graph: Vec<DVec2> = points
        .iter()
        .map(|&q| {
            let z = q - a;
            DVec2::new(z.x * scale.x - z.y * scale.y, z.x * scale.y + z.y * scale.x)
        })
        .collect();
    if pick.reverse_direction {
        graph.reverse();
        for q in &mut graph {
            *q = DVec2::new(1. - q.y, 1. - q.x);
        }
    }
    if pick.reverse_inset {
        for q in &mut graph {
            *q = DVec2::new(q.y, q.x);
        }
    }
    let graph = if rows <= 1 && graph.len() <= 65 {
        graph
    } else {
        crate::profile::resample(&graph, rows.clamp(1, 64) as usize + 1)
    };
    let mut graph = graph;
    graph[0] = DVec2::ZERO;
    *graph.last_mut().unwrap() = DVec2::ONE;
    Some(graph)
}
