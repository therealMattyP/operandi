//! Milestone 2 Edge command rows (ME-C01..C13 one-shot commands).
//!
//! Each command acts on the selected edges of the active mesh, in a basic
//! Operandi profile:
//!
//! * **Edge Subdivide** — a point at the middle of every selected edge; every
//!   polygon using the edge takes it.
//! * **Collapse** — each connected group of selected edges merges into one
//!   point at its average; the mesh heals (no hole).
//! * **Remove** — selected interior edges are dissolved: their two polygons
//!   merge. The points stay; forward Delete (`edge_delete_geometry`) also
//!   takes out the points left between two interior edges or unused.
//! * **Spin** — each selected interior edge turns one step inside the two
//!   polygons it separates; they keep their sizes.
//! * **Split** — polygons are separated along the selected edges (points are
//!   duplicated so each side has its own); `edge_split.rs`.
//! * **Join** / **Join Averaged** — the selected edges weld in pairs, by
//!   selection order from the last one back: the earlier edge moves onto the
//!   later one, or both meet at their average (KC-05).
//! * **Grow Quads** — a row of quads grows from a selected border, matching
//!   the size of the row it grows from (Auto Offset) or a set Offset.
//! * **Fill Quads** — a closed border loop with an even number of edges is
//!   filled with the fewest quads, or with Grid Pattern as an even grid
//!   (`fill_grid`).
//! * **Edges To Curves** — each selected chain becomes a Polyline.
//! * **Unbevel** — the strip between two selected edge loops collapses into a
//!   sharp edge where its neighbours' sides meet (Convergence mode).
//! * **Split Normals** — the polygons on either side of each selected edge get
//!   hard (face) normals at its points in the existing vertex normal map
//!   (Level 100%).
//!
//! Corner data (UVs, corner normals, weights, colours, typed corner records)
//! follows each output corner from the source corner it came from. A new
//! corner without a source corner is refused while a map holds assigned
//! values there would be nothing to interpolate from yet; nothing changes.
use crate::geometry::mesh_carry::{self, PointOrigin};
use crate::topology::edge_key;
use crate::{Face, Mesh, PolygonRepresentation, Result};
use glam::{DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet};

/// The one-shot Edge commands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EdgeCommand {
    Subdivide,
    Collapse,
    Remove,
    Spin,
    Split,
    Join,
    JoinAveraged,
    /// Auto Offset on (GQ-01).
    GrowQuads,
    /// Auto Offset off: this Offset, in the mesh's units.
    GrowQuadsBy(f64),
    /// Grid Pattern off (FQ-02).
    FillQuads,
    /// Grid Pattern on (FQ-01).
    FillQuadsGrid,
    ToCurves,
    Unbevel,
    SplitNormals,
}
impl EdgeCommand {
    /// The panel rows' commands, without the variants only options reach.
    pub const ALL: [EdgeCommand; 12] = [
        Self::GrowQuads,
        Self::FillQuads,
        Self::Split,
        Self::SplitNormals,
        Self::Spin,
        Self::Join,
        Self::JoinAveraged,
        Self::Collapse,
        Self::Remove,
        Self::ToCurves,
        Self::Unbevel,
        Self::Subdivide,
    ];
    /// Panel and history label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Subdivide => "Edge Subdivide",
            Self::Collapse => "Collapse",
            Self::Remove => "Remove",
            Self::Spin => "Spin",
            Self::Split => "Split",
            Self::Join => "Join",
            Self::JoinAveraged => "Join Averaged",
            Self::GrowQuads | Self::GrowQuadsBy(_) => "Grow Quads",
            Self::FillQuads | Self::FillQuadsGrid => "Fill Quads",
            Self::ToCurves => "Edges To Curves",
            Self::Unbevel => "Unbevel",
            Self::SplitNormals => "Split Normals",
        }
    }
    /// Command-line invocation: the verb, plus `average:true` for Join
    /// Averaged (names follow the name map, command_names.rs).
    pub fn verb(self) -> &'static str {
        match self {
            Self::Subdivide => "edge.subdivide",
            Self::Collapse => "edge.collapse",
            Self::Remove => "edge.remove",
            Self::Spin => "edge.spinQuads",
            Self::Split => "edge.split",
            Self::Join => "edge.join",
            Self::JoinAveraged => "edge.join average:true",
            Self::GrowQuads | Self::GrowQuadsBy(_) => "edge.growQuads",
            Self::FillQuads | Self::FillQuadsGrid => "edge.fillQuads",
            Self::ToCurves => "edges.toCurve",
            Self::Unbevel => "edge.unbevel",
            Self::SplitNormals => "edge.splitNormals",
        }
    }
}

fn unit(v: DVec3, what: &str) -> Result<DVec3> {
    if !v.is_finite() || v.length() < 1e-12 {
        Err(format!("Degenerate {what}"))
    } else {
        Ok(v.normalize())
    }
}

/// Run `command` on `edges` (ordered as selected). Returns the new mesh and
/// the edges to select afterwards.
pub fn edge_command_geometry(
    mesh: &Mesh,
    edges: &[(u32, u32)],
    command: EdgeCommand,
) -> Result<(Mesh, Vec<(u32, u32)>)> {
    let ordered = checked_edges(mesh, edges, command.label())?;
    match command {
        EdgeCommand::Subdivide => subdivide(mesh, &ordered),
        EdgeCommand::Collapse => collapse(mesh, &ordered),
        EdgeCommand::Remove => remove(mesh, &ordered, false),
        EdgeCommand::Spin => spin(mesh, &ordered),
        EdgeCommand::Split => Ok((
            crate::edges::edge_split::split(mesh, &ordered, Default::default())?,
            Vec::new(),
        )),
        EdgeCommand::Join => join(mesh, &ordered, false),
        EdgeCommand::JoinAveraged => join(mesh, &ordered, true),
        EdgeCommand::GrowQuads => grow_quads(mesh, &ordered, GrowQuadsOptions::AUTO),
        EdgeCommand::GrowQuadsBy(offset) => {
            if !offset.is_finite() {
                return Err("Grow Quads: Offset must be a number".into());
            }
            let options = GrowQuadsOptions {
                auto_offset: false,
                offset,
            };
            grow_quads(mesh, &ordered, options)
        }
        EdgeCommand::FillQuads => fill_quads(mesh, &ordered, false),
        EdgeCommand::FillQuadsGrid => fill_quads(mesh, &ordered, true),
        EdgeCommand::ToCurves => to_curves(mesh, &ordered),
        EdgeCommand::Unbevel => unbevel(mesh, &ordered),
        EdgeCommand::SplitNormals => split_normals(mesh, &ordered),
    }
}

/// Forward Delete on edges (Jason, 2026-11-10): Remove, then the points the
/// removed edges leave behind go too (see `leftover_points`), so deleting
/// an edge loop leaves clean polygons. Backspace runs plain Remove, which
/// keeps the points (CMD-E-01).
///
/// No orphans either (Jason, 2026-11-15): every point the delete leaves
/// with nothing attached goes too, such as the far corners of a lone quad
/// whose edge took the quad with it. Points that were already unused stay.
/// A selected span of a polyline (a stray edge with no polygons) is cut
/// out of its line (`cut_line_spans`, provisional ED-Q01).
pub fn edge_delete_geometry(mesh: &Mesh, edges: &[(u32, u32)]) -> Result<Mesh> {
    let ordered = checked_edges(mesh, edges, "Delete")?;
    let uses = edge_uses(mesh);
    let (surface, lines): (Vec<_>, Vec<_>) = ordered
        .into_iter()
        .partition(|&(a, b)| uses.contains_key(&edge_key(a, b)));
    let mut out = if lines.is_empty() {
        mesh.clone()
    } else {
        cut_line_spans(mesh, &lines)?
    };
    if !surface.is_empty() {
        out = remove(&out, &surface, true)?.0;
    }
    let was_used: BTreeSet<u32> = mesh
        .used_points()
        .iter()
        .enumerate()
        .filter_map(|(i, &used)| used.then_some(i as u32))
        .collect();
    let cleaned = crate::mesh_cleanup::remove_unreferenced(&out, Some(&was_used))?;
    finish(cleaned.mesh, "Delete")
}

/// Delete on polyline spans: each selected span leaves its line. An open
/// line splits there, a closed one opens there; a piece left with fewer
/// than two points goes. Points keep their indices.
fn cut_line_spans(mesh: &Mesh, spans: &[(u32, u32)]) -> Result<Mesh> {
    let cut: BTreeSet<(u32, u32)> = spans.iter().map(|&(a, b)| edge_key(a, b)).collect();
    let mut faces = Vec::new();
    let mut opened = Vec::new();
    for (fi, f) in mesh.faces.iter().enumerate() {
        let spans: Vec<(u32, u32)> = mesh.element_spans(fi).collect();
        let hit: Vec<bool> = spans
            .iter()
            .map(|&(a, b)| mesh.is_polyline(fi) && cut.contains(&edge_key(a, b)))
            .collect();
        if !hit.contains(&true) {
            faces.push(OutFace::copy(mesh, fi, f.vertices.clone()));
            continue;
        }
        let n = f.vertices.len();
        let closed = spans.len() == n;
        // Walk corners from just after a cut span (closed) or from the
        // start (open); each cut span ends one piece and starts the next.
        let start = if closed {
            (hit.iter().position(|&h| h).unwrap_or(0) + 1) % n
        } else {
            0
        };
        let mut piece: Vec<usize> = Vec::new();
        let mut pieces = Vec::new();
        for k in 0..n {
            let c = (start + k) % n;
            piece.push(c);
            let span_cut = hit.get(c).copied().unwrap_or(true);
            if span_cut || k + 1 == n {
                pieces.push(std::mem::take(&mut piece));
            }
        }
        for corners in pieces.into_iter().filter(|p| p.len() >= 2) {
            if closed {
                opened.push(faces.len());
            }
            faces.push(OutFace {
                template: fi,
                vertices: corners.iter().map(|&c| f.vertices[c]).collect(),
                donors: corners.iter().map(|&c| Some((fi, c))).collect(),
                blends: Vec::new(),
            });
        }
    }
    let mut out = rebuild(mesh, mesh.vertices.clone(), faces, &[], "Delete")?;
    for f in opened {
        if let Some(PolygonRepresentation::Polyline { closed, .. }) =
            out.attributes.representations.get_mut(f)
        {
            *closed = false;
        }
    }
    finish(out, "Delete")
}

/// The selected edges, validated and de-duplicated in selection order.
pub(crate) fn checked_edges(
    mesh: &Mesh,
    edges: &[(u32, u32)],
    what: &str,
) -> Result<Vec<(u32, u32)>> {
    mesh.validate()?;
    if !mesh.attributes.extrude_edge_uses.is_empty() {
        return Err(format!("{what} needs consistent winding; use Align first"));
    }
    let existing: BTreeSet<(u32, u32)> = mesh.edges().into_iter().collect();
    let mut ordered = Vec::new();
    // A set, not a walk of `ordered` for every edge: every edge command
    // comes through here, and a whole-mesh selection made it quadratic.
    let mut taken = BTreeSet::new();
    for &(a, b) in edges {
        let k = edge_key(a, b);
        if !existing.contains(&k) {
            return Err("A selected edge no longer exists".into());
        }
        if taken.insert(k) {
            ordered.push((a, b));
        }
    }
    if ordered.is_empty() {
        return Err(format!("Select edges for {what}"));
    }
    Ok(ordered)
}

/// Surface polygons using each undirected edge, with their direction.
/// Directed uses `(polygon, from, to)` of each undirected edge.
pub(crate) type EdgeUses = BTreeMap<(u32, u32), Vec<(usize, u32, u32)>>;

pub(crate) fn edge_uses(mesh: &Mesh) -> EdgeUses {
    let mut uses: EdgeUses = BTreeMap::new();
    for (fi, f) in mesh.faces.iter().enumerate() {
        if mesh.is_polyline(fi) {
            continue;
        }
        let n = f.vertices.len();
        for i in 0..n {
            let (x, y) = (f.vertices[i], f.vertices[(i + 1) % n]);
            uses.entry(edge_key(x, y)).or_default().push((fi, x, y));
        }
    }
    uses
}

/// The family-tree types live with the shared mesh-data helper
/// (`geometry::mesh_carry::rebuilt`); their old paths here stay.
pub(crate) use crate::geometry::mesh_carry::{CornerBlend, OutFace, blend_uv};

/// The source corner `(face, corner)` a new corner copies, if any.
type Donor = Option<(usize, usize)>;

/// Build the output mesh from `vertices` and `faces`, carrying per-polygon
/// tags/attributes from templates and corner data from donors. `copies`
/// lists `(new point, source point)` duplicates whose point records follow.
/// The carrying is the shared helper's (`mesh_carry::rebuilt`).
pub(crate) fn rebuild(
    source: &Mesh,
    vertices: Vec<DVec3>,
    faces: Vec<OutFace>,
    copies: &[(u32, u32)],
    what: &str,
) -> Result<Mesh> {
    mesh_carry::rebuilt(source, vertices, faces, copied(copies).as_slice(), what)
}

/// As `rebuild`, with the caller supplying legacy UVs for each output face.
pub(crate) fn rebuild_with_face_uv(
    source: &Mesh,
    vertices: Vec<DVec3>,
    faces: Vec<OutFace>,
    copies: &[(u32, u32)],
    what: &str,
    legacy_uv: impl Fn(&OutFace) -> Option<Vec<DVec2>>,
) -> Result<Mesh> {
    mesh_carry::rebuilt_with_face_uv(
        source,
        vertices,
        faces,
        copied(copies).as_slice(),
        what,
        legacy_uv,
    )
}

/// `(new point, source point)` duplicates as the helper's point origins.
fn copied(copies: &[(u32, u32)]) -> Vec<(u32, PointOrigin<'static>)> {
    copies
        .iter()
        .map(|&(new, old)| (new, PointOrigin::Copy(old)))
        .collect()
}

/// Merge each group of points into one point at its position, heal the
/// polygons (drop repeated corners and polygons left with < 3 corners) and
/// remove the merged-away points. Returns the mesh and the old→new point map.
pub(crate) fn weld(
    mesh: &Mesh,
    groups: &[(Vec<u32>, DVec3)],
    what: &str,
) -> Result<(Mesh, Vec<Option<u32>>)> {
    weld_with(mesh, groups, false, what)
}

/// `weld`, optionally keeping polygons squashed to two corners as two-point
/// lines (Keep 1-Vertex Polygons, VX-M05).
pub(crate) fn weld_with(
    mesh: &Mesh,
    groups: &[(Vec<u32>, DVec3)],
    keep_small: bool,
    what: &str,
) -> Result<(Mesh, Vec<Option<u32>>)> {
    weld_options(
        mesh,
        groups,
        |members| members.iter().min().copied(),
        Squashed {
            keep_small,
            keep_flat: false,
        },
        what,
    )
}

/// `weld`, with `keep` choosing which member of each group survives (its
/// identity and point attributes carry the merged point). Weld drags keep
/// the destination so the dragged point is the one that disappears.
pub(crate) fn weld_keeping(
    mesh: &Mesh,
    groups: &[(Vec<u32>, DVec3)],
    keep: impl Fn(&[u32]) -> Option<u32>,
    what: &str,
) -> Result<(Mesh, Vec<Option<u32>>)> {
    weld_options(mesh, groups, keep, Squashed::default(), what)
}

/// `weld` for Join: a polygon the join folds flat stays, marked as meant,
/// as Spin keeps one. Joining two edges in line on a regular grid always
/// makes one.
fn weld_joined(
    mesh: &Mesh,
    groups: &[(Vec<u32>, DVec3)],
    what: &str,
) -> Result<(Mesh, Vec<Option<u32>>)> {
    let squashed = Squashed {
        keep_small: false,
        keep_flat: true,
    };
    weld_options(
        mesh,
        groups,
        |members| members.iter().min().copied(),
        squashed,
        what,
    )
}

/// What a weld does with the polygons it squashes.
#[derive(Clone, Copy, Default)]
struct Squashed {
    /// Two corners left: keep it as a two-point line (else it goes).
    keep_small: bool,
    /// No area left: keep it (else the weld is refused).
    keep_flat: bool,
}

fn weld_options(
    mesh: &Mesh,
    groups: &[(Vec<u32>, DVec3)],
    keep: impl Fn(&[u32]) -> Option<u32>,
    Squashed {
        keep_small,
        keep_flat,
    }: Squashed,
    what: &str,
) -> Result<(Mesh, Vec<Option<u32>>)> {
    let mut to: Vec<u32> = (0..mesh.vertices.len() as u32).collect();
    let mut vertices = mesh.vertices.clone();
    let mut gone = BTreeSet::new();
    for (members, position) in groups {
        let keep = keep(members).ok_or("Empty weld group")?;
        vertices[keep as usize] = *position;
        for &m in members {
            to[m as usize] = keep;
            if m != keep {
                gone.insert(m);
            }
        }
    }
    let mut faces = Vec::new();
    let mut squashed = Vec::new();
    for (fi, f) in mesh.faces.iter().enumerate() {
        let polyline = mesh.is_polyline(fi);
        let mut vs: Vec<u32> = Vec::new();
        let mut donors = Vec::new();
        for (c, &v) in f.vertices.iter().enumerate() {
            let w = to[v as usize];
            if vs.last() != Some(&w) {
                vs.push(w);
                donors.push(Some((fi, c)));
            }
        }
        while vs.len() > 1 && !polyline && vs.first() == vs.last() {
            vs.pop();
            donors.pop();
        }
        let pieces = if polyline {
            let distinct: BTreeSet<_> = vs.iter().collect();
            if distinct.len() != vs.len() {
                return Err(format!(
                    "{what} would fold a curve onto itself; nothing changed"
                ));
            }
            vec![(vs, donors)]
        } else {
            // Two corners of one polygon merged: it pinches at the merged
            // point into separate loops (no keyholes), and loops too small
            // to be polygons go like any squashed polygon.
            split_at_repeats(vs, donors)
        };
        for (vs, donors) in pieces {
            let small = !polyline && vs.len() < 3;
            // Operandi has no one-point polygons yet: a polygon squashed to one
            // corner goes even when kept (provisional, VXM-Q2).
            if vs.len() >= if polyline { 2 } else { 3 } || (keep_small && vs.len() == 2) {
                if small {
                    squashed.push(faces.len());
                }
                faces.push(OutFace {
                    template: fi,
                    vertices: vs,
                    donors,
                    blends: Vec::new(),
                });
            }
        }
    }
    let mut healed = rebuild(mesh, vertices, faces, &[], what)?;
    // A squashed polygon of two corners stays as a two-point line, as Make
    // Polygon makes them.
    if healed
        .faces
        .iter()
        .enumerate()
        .any(|(i, f)| squashed.contains(&i) && f.vertices.len() == 2)
    {
        let count = healed.faces.len();
        let line = crate::PolygonRepresentation::Polyline {
            closed: false,
            curve: crate::curves::CurveKind::Line,
        };
        let a = &mut *healed.attributes;
        if a.representations.is_empty() {
            a.representations = vec![crate::PolygonRepresentation::Face; count];
        }
        for &i in &squashed {
            if healed.faces[i].vertices.len() == 2 {
                a.representations[i] = line;
            }
        }
    }
    if keep_flat {
        for f in 0..healed.faces.len() {
            if !healed.is_polyline(f) && healed.normal(f) == DVec3::ZERO {
                healed.attributes.degenerate_faces.insert(f as u32);
            }
        }
    }
    healed
        .validate()
        .map_err(|e| format!("{what} would leave an invalid mesh ({e}); nothing changed"))?;
    let cleaned = crate::mesh_cleanup::remove_unreferenced(&healed, Some(&gone))?;
    let mut remap = vec![None; mesh.vertices.len()];
    let mut new_of_old = vec![None; mesh.vertices.len()];
    for (new, &old) in cleaned.survivors.iter().enumerate() {
        new_of_old[old] = Some(new as u32);
    }
    for (old, slot) in remap.iter_mut().enumerate() {
        *slot = new_of_old[to[old] as usize];
    }
    Ok((cleaned.mesh, remap))
}

/// Cut a closed corner loop wherever a point repeats into simple loops, in
/// the same winding: `[m, x, m, y]` becomes `[m, x]` and `[m, y]`, and
/// `[m, x, y, m, z, w]` becomes `[m, x, y]` and `[m, z, w]`. The loop has
/// no neighbouring repeats and doesn't end on its first point.
fn split_at_repeats(vs: Vec<u32>, donors: Vec<Donor>) -> Vec<(Vec<u32>, Vec<Donor>)> {
    let mut pieces = Vec::new();
    let mut stack: Vec<(u32, Donor)> = Vec::with_capacity(vs.len());
    for (v, d) in vs.into_iter().zip(donors) {
        if let Some(at) = stack.iter().position(|&(s, _)| s == v) {
            let piece: Vec<(u32, Donor)> = stack.drain(at..).collect();
            pieces.push(piece.into_iter().unzip());
        }
        stack.push((v, d));
    }
    pieces.push(stack.into_iter().unzip());
    pieces
}

pub(crate) fn finish(out: Mesh, what: &str) -> Result<Mesh> {
    out.validate()
        .map_err(|e| format!("{what} produced an invalid mesh ({e}); nothing changed"))?;
    Ok(out)
}

fn subdivide(mesh: &Mesh, edges: &[(u32, u32)]) -> Result<(Mesh, Vec<(u32, u32)>)> {
    edge_subdivide_geometry(mesh, edges, 2, None)
}

/// The lowest and highest Percent of Edge Subdivide (ESD limits).
pub const SUBDIVIDE_PERCENT: [f64; 2] = [0.1, 99.9];

/// CMD-B3-01: Subdivide each edge into `count` equal intervals (at least two,
/// so Counts 1 and 2 both add one point). A `percent` puts that single point
/// that far from the edge's lower-numbered end, limited to 0.1 % to 99.9 %;
/// with more intervals it is ignored (ESD-03). The edge pieces are returned.
pub fn edge_subdivide_geometry(
    mesh: &Mesh,
    edges: &[(u32, u32)],
    count: u32,
    percent: Option<f64>,
) -> Result<(Mesh, Vec<(u32, u32)>)> {
    if !(1..=256).contains(&count) {
        return Err("Subdivide Count must be 1–256".into());
    }
    let cuts: Vec<f64> = match percent {
        Some(p) if count <= 2 => {
            if !p.is_finite() {
                return Err("Subdivide Percent must be a number".into());
            }
            vec![p.clamp(SUBDIVIDE_PERCENT[0], SUBDIVIDE_PERCENT[1]) / 100.]
        }
        _ => {
            let n = count.max(2);
            (1..n).map(|i| i as f64 / n as f64).collect()
        }
    };
    // Every edge in one pass (split_edges explains why).
    let (out, points) = crate::edge_insert::split_edges(mesh, edges, &cuts)?;
    let mut pieces = Vec::with_capacity(edges.len() * (cuts.len() + 1));
    for (&(a, b), mids) in edges.iter().zip(&points) {
        let (a, b) = (a.min(b), a.max(b));
        let mut from = a;
        for &mid in mids {
            pieces.push(edge_key(from, mid));
            from = mid;
        }
        pieces.push(edge_key(from, b));
    }
    Ok((out, pieces))
}

fn collapse(mesh: &Mesh, edges: &[(u32, u32)]) -> Result<(Mesh, Vec<(u32, u32)>)> {
    // Connected selected edges collapse together.
    let mut parent: BTreeMap<u32, u32> = BTreeMap::new();
    fn root(p: &mut BTreeMap<u32, u32>, v: u32) -> u32 {
        let mut r = v;
        while let Some(&q) = p.get(&r) {
            if q == r {
                break;
            }
            r = q;
        }
        p.insert(v, r);
        r
    }
    for &(a, b) in edges {
        parent.entry(a).or_insert(a);
        parent.entry(b).or_insert(b);
        let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
        parent.insert(ra, rb);
    }
    let mut groups: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for &v in parent.clone().keys() {
        let r = root(&mut parent, v);
        groups.entry(r).or_default().push(v);
    }
    let groups: Vec<(Vec<u32>, DVec3)> = groups
        .into_values()
        .map(|m| {
            let c = m.iter().map(|&v| mesh.vertices[v as usize]).sum::<DVec3>() / m.len() as f64;
            (m, c)
        })
        .collect();
    let (out, _) = weld(mesh, &groups, "Collapse")?;
    Ok((finish(out, "Collapse")?, Vec::new()))
}

/// KC-05: Join pairs the selected edges by selection order, from the last
/// one back, and welds each pair; an odd first edge is left alone. A point
/// one pair has welded isn't welded again: when only some of a later pair's
/// ends are free, the nearest two free ones weld.
fn join(mesh: &Mesh, edges: &[(u32, u32)], averaged: bool) -> Result<(Mesh, Vec<(u32, u32)>)> {
    let what = join_label(averaged);
    if edges.len() < 2 {
        return Err(format!("{what} needs two or more selected edges"));
    }
    if has_closed_ring(edges) {
        return Err(format!(
            "{what} can't tell where to start on a closed ring of edges; leave one edge out"
        ));
    }
    let groups = pairs_by_order(mesh, edges, averaged);
    let (out, remap) = weld_joined(mesh, &groups, what)?;
    let selection: BTreeSet<(u32, u32)> = edges
        .rchunks_exact(2)
        .map(|pair| pair[1])
        .filter_map(|(a, b)| Some((remap[a as usize]?, remap[b as usize]?)))
        .filter(|(a, b)| a != b)
        .map(|(a, b)| edge_key(a, b))
        .collect();
    Ok((finish(out, what)?, selection.into_iter().collect()))
}

/// The weld groups of every pair of `edges`, from the last pair back.
fn pairs_by_order(mesh: &Mesh, edges: &[(u32, u32)], averaged: bool) -> Vec<WeldGroup> {
    let mut welded = BTreeSet::new();
    let mut groups = Vec::new();
    for pair in edges.rchunks_exact(2) {
        for group in join_groups(mesh, pair[0], pair[1], averaged, &welded) {
            welded.extend(group.0.iter().copied());
            groups.push(group);
        }
    }
    groups
}

/// Whether some connected group of `edges` is a plain closed ring: every
/// point of it on exactly two of them.
fn has_closed_ring(edges: &[(u32, u32)]) -> bool {
    let mut around: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for &(a, b) in edges {
        around.entry(a).or_default().push(b);
        around.entry(b).or_default().push(a);
    }
    let mut seen = BTreeSet::new();
    for &start in around.keys() {
        if !seen.insert(start) {
            continue;
        }
        let mut ring = true;
        let mut open = vec![start];
        while let Some(v) = open.pop() {
            ring &= around[&v].len() == 2;
            open.extend(around[&v].iter().copied().filter(|&w| seen.insert(w)));
        }
        if ring {
            return true;
        }
    }
    false
}

fn join_label(averaged: bool) -> &'static str {
    if averaged { "Join Averaged" } else { "Join" }
}

/// Points that weld into one, and where they go.
type WeldGroup = (Vec<u32>, DVec3);

/// The weld groups that join `first` onto `second`, leaving out points in
/// `welded` (KC-05). Edges that share a point weld their outer ends; two
/// separate edges weld both ends, paired by the smaller sum of squared
/// distances.
fn join_groups(
    mesh: &Mesh,
    first: (u32, u32),
    second: (u32, u32),
    averaged: bool,
    welded: &BTreeSet<u32>,
) -> Vec<WeldGroup> {
    let p = |v: u32| mesh.vertices[v as usize];
    let apart = |&(x, y): &(u32, u32)| p(x).distance_squared(p(y));
    let ((a, b), (c, d)) = (first, second);
    let straight = [(a, c), (b, d)];
    let crossed = [(a, d), (b, c)];
    let shares = |ends: &[(u32, u32); 2]| ends.iter().any(|(x, y)| x == y);
    let ends = if shares(&straight) {
        straight
    } else if shares(&crossed) {
        crossed
    } else if straight.iter().map(apart).sum::<f64>() <= crossed.iter().map(apart).sum::<f64>() {
        straight
    } else {
        crossed
    };
    let free = |(x, y): &(u32, u32)| !welded.contains(x) && !welded.contains(y);
    let pairs: Vec<(u32, u32)> = if ends.iter().all(free) {
        ends.to_vec()
    } else {
        // Only some ends are free: the nearest two (a free shared point is
        // its own nearest, so then nothing welds).
        straight
            .into_iter()
            .chain(crossed)
            .filter(free)
            .min_by(|x, y| apart(x).total_cmp(&apart(y)))
            .into_iter()
            .collect()
    };
    pairs
        .into_iter()
        .filter(|(x, y)| x != y)
        .map(|(x, y)| {
            let to = if averaged { (p(x) + p(y)) * 0.5 } else { p(y) };
            (vec![x, y], to)
        })
        .collect()
}

/// Join / Join Averaged with Symmetry on (Jason, 2026-11-15; provisional,
/// SYM-JOIN-Q1): symmetric picking selects a pair of edges on each side,
/// and each side's pair joins by itself, in one weld so a point the two
/// pairs share on the plane welds once. Two selected edges (one side, on
/// the centre line, or an edge and its mirror) join as without Symmetry.
/// Anything else refuses and says what it found.
pub fn edge_join_symmetric_geometry(
    mesh: &Mesh,
    edges: &[(u32, u32)],
    symmetry: crate::Symmetry,
    averaged: bool,
) -> Result<Mesh> {
    let what = join_label(averaged);
    let command = if averaged {
        EdgeCommand::JoinAveraged
    } else {
        EdgeCommand::Join
    };
    let ordered = checked_edges(mesh, edges, what)?;
    if symmetry.axis.is_none() || ordered.len() == 2 {
        return Ok(edge_command_geometry(mesh, &ordered, command)?.0);
    }
    let sides = crate::symmetry_sides::by_side(mesh, symmetry, &ordered, |&(a, b)| vec![a, b]);
    let (positive, negative) = match (&sides.positive[..], &sides.negative[..]) {
        (&[p0, p1], &[n0, n1]) if sides.centre.is_empty() => ((p0, p1), (n0, n1)),
        _ => {
            return Err(format!(
                "{what} needs two selected edges, or two on each side with Symmetry on \
                 (selected: {} on +{axis}, {} on -{axis}, {} on the centre line)",
                sides.positive.len(),
                sides.negative.len(),
                sides.centre.len(),
                axis = symmetry.label(),
            ));
        }
    };
    let mut groups = join_groups(mesh, positive.0, positive.1, averaged, &BTreeSet::new());
    for group in join_groups(mesh, negative.0, negative.1, averaged, &BTreeSet::new()) {
        // Pairs that meet on the plane name the same weld there.
        let same = |g: &WeldGroup| {
            let mut x = g.0.clone();
            let mut y = group.0.clone();
            x.sort_unstable();
            y.sort_unstable();
            x == y
        };
        if groups.iter().any(same) {
            continue;
        }
        if groups
            .iter()
            .any(|g| g.0.iter().any(|v| group.0.contains(v)))
        {
            return Err(format!("{what}: the two sides' pairs overlap"));
        }
        groups.push(group);
    }
    let (out, _) = weld_joined(mesh, &groups, what)?;
    finish(out, what)
}

/// Remove; with `clean`, also the points the removed edges leave unneeded.
fn remove(mesh: &Mesh, edges: &[(u32, u32)], clean: bool) -> Result<(Mesh, Vec<(u32, u32)>)> {
    let uses = edge_uses(mesh);
    let chosen: BTreeSet<(u32, u32)> = edges.iter().map(|&(a, b)| edge_key(a, b)).collect();
    // CMD-E-02: removing border edges (one polygon each) removes their
    // points from every polygon, as Vertex Remove does. Mixed border and
    // interior selections are not measured and still refuse below.
    if !chosen.is_empty()
        && chosen
            .iter()
            .all(|e| uses.get(e).is_some_and(|u| u.len() == 1))
    {
        let points: Vec<u32> = chosen
            .iter()
            .flat_map(|&(a, b)| [a, b])
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if clean {
            // Delete drops every orphan at the end (edge_delete_geometry).
            let set = points.into_iter().collect();
            let out = crate::vertex_commands::remove_from_polygons(mesh, &set)?;
            return Ok((finish(out, "Delete")?, Vec::new()));
        }
        let (out, _) = crate::vertex_commands::remove(mesh, &points)?;
        return Ok((out, Vec::new()));
    }
    // Polygons joined through the removed edges merge into one.
    let mut group: Vec<usize> = (0..mesh.faces.len()).collect();
    fn root(g: &mut [usize], mut i: usize) -> usize {
        while g[i] != i {
            g[i] = g[g[i]];
            i = g[i];
        }
        i
    }
    for e in &chosen {
        let [(f, _, _), (g, _, _)] = uses.get(e).map(|u| &u[..]).unwrap_or(&[])[..] else {
            return Err("Remove dissolves interior edges (two neighbouring polygons)".into());
        };
        if f == g {
            return Err("Remove cannot dissolve an edge inside one polygon".into());
        }
        let (rf, rg) = (root(&mut group, f), root(&mut group, g));
        group[rf] = rg;
    }
    let mut members: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for f in 0..mesh.faces.len() {
        let r = root(&mut group, f);
        members.entry(r).or_default().push(f);
    }
    let mut faces = Vec::new();
    for (fi, f) in mesh.faces.iter().enumerate() {
        let r = root(&mut group, fi);
        let fs = &members[&r];
        if fs.len() == 1 {
            faces.push(OutFace::copy(mesh, fi, f.vertices.clone()));
            continue;
        }
        if fs[0] != fi {
            continue;
        }
        // Boundary of the merged region: half-edges whose edge is not removed.
        let mut next: BTreeMap<u32, (u32, (usize, usize))> = BTreeMap::new();
        for &g in fs {
            let vs = &mesh.faces[g].vertices;
            for c in 0..vs.len() {
                let (x, y) = (vs[c], vs[(c + 1) % vs.len()]);
                if chosen.contains(&edge_key(x, y)) {
                    continue;
                }
                if next.insert(x, (y, (g, c))).is_some() {
                    return Err(
                        "Remove would leave a polygon touching itself; nothing changed".into(),
                    );
                }
            }
        }
        let start = *next
            .keys()
            .next()
            .ok_or("Remove would leave an empty polygon")?;
        let (mut cycle, mut donors) = (Vec::new(), Vec::new());
        let mut v = start;
        loop {
            let (w, donor) = next[&v];
            cycle.push(v);
            donors.push(Some(donor));
            v = w;
            if v == start || cycle.len() > next.len() {
                break;
            }
        }
        if cycle.len() != next.len() || cycle.len() < 3 {
            return Err("Remove would leave a polygon with a hole; nothing changed".into());
        }
        faces.push(OutFace {
            template: fi,
            vertices: cycle,
            donors,
            blends: Vec::new(),
        });
    }
    let out = finish(
        rebuild(mesh, mesh.vertices.clone(), faces, &[], "Remove")?,
        "Remove",
    )?;
    let leftover = if clean {
        leftover_points(&out, &chosen)
    } else {
        Vec::new()
    };
    if leftover.is_empty() {
        return Ok((out, Vec::new()));
    }
    let set = leftover.into_iter().collect();
    let out = crate::vertex_commands::remove_from_polygons(&out, &set)?;
    Ok((finish(out, "Delete")?, Vec::new()))
}

/// Points of the removed edges that nothing needs any more (Jason,
/// 2026-11-10, provisional ER-Q01): a point no polygon uses, or one left
/// between exactly two interior edges, as removing an edge loop leaves all
/// along it. Such a point only splits a polygon side, so it goes from its
/// polygons and the mesh. A border point goes too when it is left between
/// two border edges of one polygon that run in a straight line, as the
/// ends of a loop cut across an open surface are (issue #5); a border
/// point at a real corner stays, so the outline keeps its shape. Points a
/// polyline uses stay, and a point is kept if taking it out would leave a
/// polygon under three sides.
fn leftover_points(out: &Mesh, chosen: &BTreeSet<(u32, u32)>) -> Vec<u32> {
    let uses = edge_uses(out);
    let mut around: BTreeMap<u32, Vec<(u32, u32)>> = BTreeMap::new();
    for &(a, b) in chosen {
        around.entry(a).or_default();
        around.entry(b).or_default();
    }
    for &(a, b) in uses.keys() {
        for v in [a, b] {
            if let Some(edges) = around.get_mut(&v) {
                edges.push((a, b));
            }
        }
    }
    let on_polyline: BTreeSet<u32> = (0..out.faces.len())
        .filter(|&f| out.is_polyline(f))
        .flat_map(|f| out.faces[f].vertices.iter().copied())
        .collect();
    // Sides each polygon has lost so far.
    let mut lost: BTreeMap<usize, usize> = BTreeMap::new();
    let mut leftover = Vec::new();
    for (&v, edges) in &around {
        let unused = edges.is_empty();
        let in_a_run = edges.len() == 2 && edges.iter().all(|e| uses[e].len() == 2);
        let on_straight_border = straight_border_point(out, &uses, v, edges);
        if on_polyline.contains(&v) || !(unused || in_a_run || on_straight_border) {
            continue;
        }
        let faces: BTreeSet<usize> = edges
            .iter()
            .flat_map(|e| uses[e].iter().map(|&(f, _, _)| f))
            .collect();
        let sides = |f: usize| out.faces[f].vertices.len() - lost.get(&f).copied().unwrap_or(0);
        if faces.iter().any(|&f| sides(f) <= 3) {
            continue;
        }
        for f in faces {
            *lost.entry(f).or_default() += 1;
        }
        leftover.push(v);
    }
    leftover
}

/// `v` sits between exactly two border edges of the same polygon, and
/// they run in a straight line through it (issue #5).
fn straight_border_point(out: &Mesh, uses: &EdgeUses, v: u32, edges: &[(u32, u32)]) -> bool {
    let [e1, e2] = edges else {
        return false;
    };
    let (Some([(f1, _, _)]), Some([(f2, _, _)])) =
        (uses.get(e1).map(|u| &u[..]), uses.get(e2).map(|u| &u[..]))
    else {
        return false;
    };
    if f1 != f2 {
        return false;
    }
    let other = |&(a, b): &(u32, u32)| if a == v { b } else { a };
    let p = out.vertices[v as usize];
    let a = out.vertices[other(e1) as usize] - p;
    let b = out.vertices[other(e2) as usize] - p;
    let (la, lb) = (a.length(), b.length());
    if la <= 1e-12 || lb <= 1e-12 {
        return false;
    }
    // Opposite directions, within about a tenth of a degree.
    a.dot(b) / (la * lb) < -(1.0 - 1e-6)
}

fn spin(mesh: &Mesh, edges: &[(u32, u32)]) -> Result<(Mesh, Vec<(u32, u32)>)> {
    let uses = edge_uses(mesh);
    let mut replaced: BTreeMap<usize, OutFace> = BTreeMap::new();
    let mut new_edges = Vec::new();
    let mut new_faces = Vec::new();
    for &(a, b) in edges {
        let [(f1, x1, _), (f2, _, _)] =
            uses.get(&edge_key(a, b)).map(|u| &u[..]).unwrap_or(&[])[..]
        else {
            return Err("Spin turns interior edges (two neighbouring polygons)".into());
        };
        if f1 == f2 || replaced.contains_key(&f1) || replaced.contains_key(&f2) {
            return Err("Spin edges must not share polygons".into());
        }
        // F1 traverses a→b, F2 traverses b→a.
        let (a, b) = if x1 == a { (a, b) } else { (b, a) };
        let rotate = |f: usize, start: u32| -> Vec<(u32, (usize, usize))> {
            let vs = &mesh.faces[f].vertices;
            let i = vs.iter().position(|&v| v == start).unwrap_or(0);
            (0..vs.len())
                .map(|k| (i + k) % vs.len())
                .map(|c| (vs[c], (f, c)))
                .collect()
        };
        // Ring: b, F1 after b ... a, F2 after a ... (back to b).
        let one = rotate(f1, b); // b, f1_2.., a
        let two = rotate(f2, a); // a, f2_2.., b
        let k = one.len() - 1; // index of a in the ring
        let mut ring: Vec<(u32, (usize, usize))> = one.clone();
        ring.extend(two[1..two.len() - 1].iter().copied());
        let n = ring.len();
        if one.len() < 3 || two.len() < 3 || n < 4 {
            return Err("Spin needs two polygons".into());
        }
        let (nb, na) = (1, (k + 1) % n);
        let side = |from: usize, to: usize, template: usize| {
            let mut idx = from;
            let mut verts = Vec::new();
            let mut donors = Vec::new();
            loop {
                let (v, (df, dc)) = ring[idx];
                verts.push(v);
                // Corners keep data from their own polygon when they had one.
                donors.push(if df == template {
                    Some((df, dc))
                } else {
                    let vs = &mesh.faces[template].vertices;
                    vs.iter()
                        .position(|&x| x == v)
                        .map(|c| (template, c))
                        .or(Some((df, dc)))
                });
                if idx == to {
                    break;
                }
                idx = (idx + 1) % n;
            }
            OutFace {
                template,
                vertices: verts,
                donors,
                blends: Vec::new(),
            }
        };
        let g1 = side(nb, na, f1);
        let g2 = side(na, nb, f2);
        let e = edge_key(ring[nb].0, ring[na].0);
        if uses.contains_key(&e) {
            return Err("Spin would duplicate an existing edge".into());
        }
        new_edges.push(e);
        new_faces.extend([f1 as u32, f2 as u32]);
        replaced.insert(f1, g1);
        replaced.insert(f2, g2);
    }
    let faces = (0..mesh.faces.len())
        .map(|f| {
            replaced
                .remove(&f)
                .unwrap_or_else(|| OutFace::copy(mesh, f, mesh.faces[f].vertices.clone()))
        })
        .collect();
    let mut out = rebuild(mesh, mesh.vertices.clone(), faces, &[], "Spin")?;
    // A spin across a straight run of points (common on boxy cages) can
    // leave a polygon with every corner on one line: no area, but sound
    // topology, and spinning the same edge again gives it area back. Keep
    // that in-between state as a flagged degenerate polygon instead of
    // refusing; any other invalid result is still refused by `finish`.
    for f in out_faces_with_no_area(&out, &new_faces) {
        out.attributes.degenerate_faces.insert(f);
    }
    Ok((finish(out, "Spin")?, new_edges))
}

/// The polygons among `faces` that have no area (every corner on a line).
fn out_faces_with_no_area(out: &Mesh, faces: &[u32]) -> Vec<u32> {
    faces
        .iter()
        .copied()
        .filter(|&f| out.normal(f as usize) == DVec3::ZERO)
        .collect()
}

/// Ordered boundary chains of the selected edges, each oriented along its
/// neighbouring polygon's traversal. Returns (points, closed, faces per edge).
type Chain = (Vec<u32>, bool, Vec<usize>);
fn border_chains(mesh: &Mesh, edges: &[(u32, u32)], what: &str) -> Result<Vec<Chain>> {
    let uses = edge_uses(mesh);
    let mut next: BTreeMap<u32, (u32, usize)> = BTreeMap::new();
    let mut has_prev = BTreeSet::new();
    for &(a, b) in edges {
        let [(f, x, y)] = uses.get(&edge_key(a, b)).map(|u| &u[..]).unwrap_or(&[])[..] else {
            return Err(format!(
                "{what} needs border edges (one neighbouring polygon)"
            ));
        };
        if next.insert(x, (y, f)).is_some() || !has_prev.insert(y) {
            return Err(format!("{what} needs simple border chains"));
        }
    }
    let mut chains = Vec::new();
    let mut seen = BTreeSet::new();
    let starts: Vec<u32> = next
        .keys()
        .copied()
        .filter(|v| !has_prev.contains(v))
        .chain(next.keys().copied())
        .collect();
    for start in starts {
        if seen.contains(&start) || !next.contains_key(&start) {
            continue;
        }
        let (mut points, mut faces) = (vec![start], Vec::new());
        seen.insert(start);
        let mut v = start;
        let mut closed = false;
        while let Some(&(w, f)) = next.get(&v) {
            faces.push(f);
            if w == start {
                closed = true;
                break;
            }
            points.push(w);
            seen.insert(w);
            v = w;
        }
        chains.push((points, closed, faces));
    }
    Ok(chains)
}

/// `(face, corner)` where `face` uses point `v`.
fn corner_in(mesh: &Mesh, face: usize, v: u32) -> Option<(usize, usize)> {
    let c = mesh.faces[face].vertices.iter().position(|&x| x == v)?;
    Some((face, c))
}

/// The corner of point `v` in whichever of `faces` faces most like
/// `normal` (so a point shared with other sides takes this side's UVs).
pub(crate) fn corner_among(
    mesh: &Mesh,
    faces: &[usize],
    v: u32,
    normal: DVec3,
) -> Option<(usize, usize)> {
    faces
        .iter()
        .filter_map(|&f| Some((corner_in(mesh, f, v)?, mesh.normal(f).dot(normal))))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(corner, _)| corner)
}

/// Grow Quads' settings (GQ-01).
#[derive(Clone, Copy, Debug, PartialEq)]
struct GrowQuadsOptions {
    /// Each new point goes as far as its own side edge is long; `offset` is
    /// ignored.
    auto_offset: bool,
    /// How far the row goes with Auto Offset off; below 0 counts as 0.
    offset: f64,
}

impl GrowQuadsOptions {
    /// What Shift+Q runs: Auto Offset on.
    const AUTO: Self = Self {
        auto_offset: true,
        offset: 0.,
    };
}

/// A grown point, and how many of the preceding row's lengths it moved.
type Grown = (DVec3, f64);

/// The new row outside the border `points` (GQ-01): each point continues its
/// own side edge. Also returns, per border edge, the inner side point of each
/// end (for UVs).
fn grown_row(
    mesh: &Mesh,
    points: &[u32],
    polys: &[usize],
    options: GrowQuadsOptions,
) -> Result<(Vec<Grown>, Vec<[u32; 2]>)> {
    let p = |v: u32| mesh.vertices[v as usize];
    let n = points.len();
    // Per point, for each selected edge meeting there: its outward in-plane
    // direction, its side edge pointing out, and its polygon.
    let mut meets: Vec<Vec<(DVec3, DVec3, usize)>> = vec![Vec::new(); n];
    let mut sides = Vec::with_capacity(polys.len());
    for (e, &f) in polys.iter().enumerate() {
        let (i, j) = (e, (e + 1) % n);
        let (x, y) = (points[i], points[j]);
        let outward = unit((p(y) - p(x)).cross(mesh.normal(f)), "Grow Quads border")?;
        let vs = &mesh.faces[f].vertices;
        let side_of = |v: u32, other: u32| {
            let c = vs.iter().position(|&u| u == v).unwrap_or(0);
            let (prev, next) = (vs[(c + vs.len() - 1) % vs.len()], vs[(c + 1) % vs.len()]);
            if prev == other { next } else { prev }
        };
        let pair = [side_of(x, y), side_of(y, x)];
        meets[i].push((outward, p(x) - p(pair[0]), f));
        meets[j].push((outward, p(y) - p(pair[1]), f));
        sides.push(pair);
    }
    let mut row = Vec::with_capacity(n);
    for (at, meets) in points.iter().map(|&v| p(v)).zip(&meets) {
        let own = meets.iter().map(|m| m.1.length()).sum::<f64>() / meets.len() as f64;
        let offset = options.offset.max(0.);
        // A corner whose two border edges are both selected has no side edge
        // of its own: it goes the offset out from both. With Auto Offset the
        // rule is unknown (GQ-Q1), so it keeps the earlier one.
        let moved = match meets[..] {
            [(a, _, f), (b, _, g)] if f == g => {
                let across = unit(a + b, "Grow Quads direction")?;
                if options.auto_offset {
                    across * own
                } else {
                    across * (offset / across.dot(a))
                }
            }
            _ => {
                let mut along = DVec3::ZERO;
                for (_, side, _) in meets {
                    along += unit(*side, "Grow Quads side edge")?;
                }
                let length = if options.auto_offset { own } else { offset };
                unit(along, "Grow Quads direction")? * length
            }
        };
        row.push((at + moved, moved.length() / own));
    }
    Ok((row, sides))
}

fn grow_quads(
    mesh: &Mesh,
    edges: &[(u32, u32)],
    options: GrowQuadsOptions,
) -> Result<(Mesh, Vec<(u32, u32)>)> {
    let chains = border_chains(mesh, edges, "Grow Quads")?;
    let mut vertices = mesh.vertices.clone();
    let mut faces: Vec<OutFace> = (0..mesh.faces.len())
        .map(|f| OutFace::copy(mesh, f, mesh.faces[f].vertices.clone()))
        .collect();
    let mut outer = Vec::new();
    for (points, _closed, polys) in chains {
        let n = points.len();
        let (row, sides) = grown_row(mesh, &points, &polys, options)?;
        let mut grown = Vec::with_capacity(n);
        for (at, _) in &row {
            grown.push(u32::try_from(vertices.len()).map_err(|_| "Mesh point budget exceeded")?);
            vertices.push(*at);
        }
        for (e, &template) in polys.iter().enumerate() {
            let (i, j) = (e, (e + 1) % n);
            // Provisional UVs (SQ-UV-01): border corners keep their UVs in
            // the border polygon (but see the continuous UVs below); grown
            // points continue them outward by as much of a row's step as
            // they moved (a whole step: 2 * border - inner side point).
            let at = |v: u32| corner_in(mesh, template, v);
            let grown_uv = |k: usize, side: u32| -> Option<CornerBlend> {
                let step = row[k].1;
                Some(vec![(at(points[k])?, 1. + step), (at(side)?, -step)])
            };
            faces.push(OutFace {
                template,
                vertices: vec![points[j], points[i], grown[i], grown[j]],
                donors: vec![None; 4],
                blends: vec![
                    at(points[j]).map(|c| vec![(c, 1.)]),
                    at(points[i]).map(|c| vec![(c, 1.)]),
                    grown_uv(i, sides[e][0]),
                    grown_uv(j, sides[e][1]),
                ],
            });
            outer.push(edge_key(grown[i], grown[j]));
        }
    }
    let mut out = rebuild(mesh, vertices, faces, &[], "Grow Quads")?;
    // Offset 0 still makes the row, on top of the border (GQ-01).
    for f in mesh.faces.len()..out.faces.len() {
        if out.normal(f) == DVec3::ZERO {
            out.attributes.degenerate_faces.insert(f as u32);
        }
    }
    // UVN-T-06: a grown quad's two border corners carry their points'
    // continuous UVs, not the border polygon's (they differ at a seam, so
    // the measured quad jumps across it). A stored point UV says what that
    // is (`corner_uv::continuous_uv`). A mesh with corner UVs only keeps
    // none, so it is recovered where the border polygon sits in an island
    // moved by a constant shift from a lower-numbered polygon across a
    // shared edge (the seam of UVN-O-grow-quads-seam): its UV plus that
    // shift (`seam_shift`, provisional). Otherwise the border polygon's UV
    // stays.
    let mut patched = false;
    let point_faces = mesh.point_faces();
    for (name, rows) in out.uv_maps.iter_mut() {
        let points = mesh.attributes.point_uvs.get(name);
        let before = mesh.uv_maps.get(name);
        for (f, row) in rows.iter_mut().enumerate().skip(mesh.faces.len()) {
            let border = &out.faces[f].vertices;
            let shift = match (points, before, border.get(..2)) {
                (None, Some(input), Some(&[a, b])) => point_faces
                    .of(a)
                    .iter()
                    .map(|&t| t as usize)
                    .find(|&t| mesh.faces[t].vertices.contains(&b))
                    .and_then(|t| seam_shift(mesh, input, t)),
                _ => None,
            };
            for (corner, &v) in row.iter_mut().zip(border).take(2) {
                let uv = match (points, shift) {
                    (Some(points), _) => crate::corner_uv::continuous_uv(Some(points), v, []),
                    (None, Some(shift)) => corner.map(|uv| uv + shift),
                    (None, None) => None,
                };
                if let Some(uv) = uv
                    && *corner != Some(uv)
                {
                    *corner = Some(uv);
                    patched = true;
                }
            }
        }
    }
    if patched {
        let o = &mut out.attributes;
        for (name, records) in o.uv_records.iter_mut() {
            *records = crate::corner_uv::records_from_uvs(&out.faces, &out.uv_maps[name]);
        }
    }
    Ok((finish(out, "Grow Quads")?, outer))
}

fn fill_quads(
    mesh: &Mesh,
    edges: &[(u32, u32)],
    grid_pattern: bool,
) -> Result<(Mesh, Vec<(u32, u32)>)> {
    let chains = border_chains(mesh, edges, "Fill Quads")?;
    let [(points, closed, polys)] = &chains[..] else {
        return Err("Fill Quads needs one border loop".into());
    };
    if !closed && !grid_pattern {
        return Err("Fill Quads needs one closed border loop".into());
    }
    let n = points.len();
    if !grid_pattern && (n < 4 || n % 2 != 0) {
        return Err("Fill Quads needs a loop with an even number of edges (4 or more)".into());
    }
    // Fill runs against the border's traversal.
    let fill: Vec<u32> = points.iter().rev().copied().collect();
    let p = |v: u32| mesh.vertices[v as usize];
    // Polygons using each border point: the grid's corners, and UVs.
    let mut around: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for (f, face) in mesh.faces.iter().enumerate() {
        for &x in &face.vertices {
            if points.contains(&x) {
                around.entry(x).or_default().push(f);
            }
        }
    }
    let mut all_points = mesh.vertices.clone();
    let mut grid = None;
    let quads = if grid_pattern {
        let first_new =
            u32::try_from(all_points.len()).map_err(|_| "Mesh point budget exceeded")?;
        let made =
            crate::edges::fill_grid::grid(&fill, *closed, p, |v| around[&v].len(), first_new)?;
        all_points.extend(
            made.points
                .iter()
                .map(|blend| blend.iter().map(|(&v, &w)| p(v) * w).sum::<DVec3>()),
        );
        let quads = made.quads.clone();
        grid = Some((first_new, made));
        quads
    } else if n == 8 {
        fan_quads(&fill, edges, p)
    } else {
        ladder_quads(&fill, p)
    };
    let mut faces: Vec<OutFace> = (0..mesh.faces.len())
        .map(|f| OutFace::copy(mesh, f, mesh.faces[f].vertices.clone()))
        .collect();
    for quad in quads {
        let vertices = quad.to_vec();
        // Provisional UVs (SQ-UV-01): each corner takes the UV its point has
        // in the polygon using it that faces most like the fill.
        let at = |k: usize| all_points[vertices[k] as usize];
        let normal = (at(2) - at(0)).cross(at(3) - at(1));
        let unit_normal = normal.normalize_or_zero();
        let source = |x: u32| corner_among(mesh, &around[&x], x, normal);
        if let Some((first_new, grid)) = &grid {
            // A new point's UV follows the same blend as its place
            // (provisional, as SQ-UV-01).
            let blend = |x: u32| -> Option<CornerBlend> {
                let Some(new) = x.checked_sub(*first_new) else {
                    return Some(vec![(source(x)?, 1.)]);
                };
                let parts = grid.points[new as usize].iter();
                parts.map(|(&v, &w)| Some((source(v)?, w))).collect()
            };
            faces.push(OutFace {
                template: polys[0],
                blends: vertices.iter().map(|&x| blend(x)).collect(),
                vertices,
                donors: vec![None; 4],
            });
            continue;
        }
        let sources: Vec<Option<(usize, usize)>> = vertices.iter().map(|&x| source(x)).collect();
        // A corner whose polygons all face another way (a point on a cube
        // edge whose same-side polygon was the hole) would borrow another
        // side's UVs. With the other three trusted, complete the
        // parallelogram from them instead.
        let trusted = |c: Option<(usize, usize)>| {
            c.is_some_and(|(f, _)| mesh.normal(f).normalize_or_zero().dot(unit_normal) > 0.9)
        };
        let odd: Vec<usize> = (0..4).filter(|&k| !trusted(sources[k])).collect();
        let mut blends: Vec<Option<CornerBlend>> =
            sources.iter().map(|c| c.map(|c| vec![(c, 1.)])).collect();
        if let [k] = odd[..] {
            let (prev, next, opposite) = (
                sources[(k + 3) % 4],
                sources[(k + 1) % 4],
                sources[(k + 2) % 4],
            );
            blends[k] = prev
                .zip(next)
                .zip(opposite)
                .map(|((a, b), c)| vec![(a, 1.), (b, 1.), (c, -1.)]);
        }
        faces.push(OutFace {
            template: polys[0],
            vertices,
            donors: vec![None; 4],
            blends,
        });
    }
    let filled_by_fan = grid.is_none() && n == 8;
    let mut out = rebuild(mesh, all_points.clone(), faces, &[], "Fill Quads")?;
    let ring: BTreeSet<usize> = around.values().flatten().copied().collect();
    if filled_by_fan && crate::corner_uv::flat(mesh, ring) {
        fan_seam_uvs(mesh, &mut out);
    }
    Ok((
        finish(out, "Fill Quads")?,
        edges.iter().map(|&(a, b)| edge_key(a, b)).collect(),
    ))
}

/// Fill Quads' ladder: parallel rungs across the loop, `fill` in the new
/// polygons' winding, starting where the rungs are shortest in all. Loops
/// of 4, 6 and 10 or more edges (a 2×1 hole gets its middle rung).
fn ladder_quads(fill: &[u32], p: impl Fn(u32) -> DVec3) -> Vec<[u32; 4]> {
    let n = fill.len();
    let m = n / 2;
    let rungs = |s: usize| -> f64 {
        (0..m.saturating_sub(1))
            .map(|i| p(fill[(s + i + 1) % n]).distance(p(fill[(s + n - 2 - i) % n])))
            .sum()
    };
    let start = (0..m)
        .min_by(|&a, &b| rungs(a).total_cmp(&rungs(b)))
        .unwrap_or(0);
    let v = |i: usize| fill[(start + i) % n];
    (0..m - 1)
        .map(|i| [v(i), v(i + 1), v(n - 2 - i), v(n - 1 - i)])
        .collect()
}

/// Fill Quads on an 8-edge loop (FQ-Q01, provisional): three border edges
/// at a time from a start point `s`, walking the way the selection runs, so
/// both cuts fan from `s + 3`: [s..s+3], [s+3..s+6], [s+6, s+7, s, s+3].
/// `s` makes the two cuts shortest in all; among ties the one whose last
/// cut is shorter, then the first from the selection's start. That gives
/// the measured 3×1 hole (a square at the start end, then a diagonal from
/// the far end's start-side corner to the top of its rung) and UVN-T-07's
/// fan from the middle of one side of a 2×2 hole. Corners are returned in
/// `fill`'s winding.
fn fan_quads(fill: &[u32], edges: &[(u32, u32)], p: impl Fn(u32) -> DVec3) -> Vec<[u32; 4]> {
    let n = fill.len();
    let at = |v: u32| fill.iter().position(|&x| x == v);
    // The selection's start and direction: the first edge's point that the
    // second edge doesn't share, toward the one it does. Without that, the
    // loop's own order.
    let (first, forward) = match edges {
        [(a, b), (c, d), ..] => {
            let (start, next) = if *a == *c || *a == *d {
                (*b, *a)
            } else {
                (*a, *b)
            };
            match (at(start), at(next)) {
                (Some(i), Some(j)) => (i, j == (i + 1) % n),
                _ => (0, true),
            }
        }
        _ => (0, true),
    };
    let sel = |i: usize| {
        let i = i % n;
        if forward {
            fill[(first + i) % n]
        } else {
            fill[(first + n - i) % n]
        }
    };
    let cut = |a: usize, b: usize| p(sel(a)).distance(p(sel(b)));
    let cost = |s: usize| (cut(s, s + 3) + cut(s + 3, s + 6), cut(s + 3, s + 6));
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-9 * (1. + a.abs().max(b.abs()));
    let mut best = 0;
    for s in 1..n {
        let ((total, last), (best_total, best_last)) = (cost(s), cost(best));
        if (!near(total, best_total) && total < best_total)
            || (near(total, best_total) && !near(last, best_last) && last < best_last)
        {
            best = s;
        }
    }
    let s = best;
    // Each lists the fan point second, as the reference's polygons do;
    // `fan_seam_uvs` reads the first edge.
    [
        [s + 2, s + 3, s, s + 1],
        [s + 6, s + 3, s + 4, s + 5],
        [s, s + 3, s + 6, s + 7],
    ]
    .map(|q| {
        let mut q = q.map(sel);
        if !forward {
            q.reverse();
            q.rotate_left(1);
        }
        q
    })
    .to_vec()
}

/// UVN-O-fill-quads-seam (FQ-Q01, provisional; flat holes of 8 edges): a
/// new polygon's first two corners take the UVs of the polygon across its
/// first edge when that edge is on the border (so they stay on that side
/// of a seam); every other corner takes its point's continuous UV. A mesh
/// with corner UVs only keeps no continuous UV, so it is recovered as in
/// Grow Quads: a point's UV in a polygon of the lowest-numbered island, or
/// in a seam island plus the island's constant shift (`island_shift`).
fn fan_seam_uvs(mesh: &Mesh, out: &mut Mesh) {
    let base = mesh.faces.len();
    let uses = edge_uses(mesh);
    let point_faces = mesh.point_faces();
    let mut patched = false;
    for (name, rows) in out.uv_maps.iter_mut() {
        let Some(input) = mesh.uv_maps.get(name) else {
            continue;
        };
        let points = mesh.attributes.point_uvs.get(name);
        let uv = |f: usize, v: u32| crate::corner_uv::corner_uv(mesh, input, f, v);
        let continuous = |v: u32| -> Option<DVec2> {
            if let Some(&uv) = points.and_then(|m| m.get(&v)) {
                return Some(uv);
            }
            let around = point_faces.of(v);
            let shifts: Vec<(usize, Option<DVec2>)> = around
                .iter()
                .map(|&f| (f as usize, island_shift(mesh, input, f as usize)))
                .collect();
            shifts
                .iter()
                .find(|(_, s)| s.is_none())
                .and_then(|&(f, _)| uv(f, v))
                .or_else(|| shifts.iter().find_map(|&(f, s)| Some(uv(f, v)? + s?)))
        };
        for (f, row) in rows.iter_mut().enumerate().skip(base) {
            let vertices = &out.faces[f].vertices;
            let lender = uses
                .get(&edge_key(vertices[0], vertices[1]))
                .and_then(|u| u.first())
                .map(|u| u.0);
            for (c, (corner, &v)) in row.iter_mut().zip(vertices).enumerate() {
                let new = match lender {
                    Some(t) if c < 2 => uv(t, v),
                    _ => continuous(v),
                };
                if let Some(new) = new
                    && *corner != Some(new)
                {
                    *corner = Some(new);
                    patched = true;
                }
            }
        }
    }
    if patched {
        let o = &mut out.attributes;
        for (name, records) in o.uv_records.iter_mut() {
            *records = crate::corner_uv::records_from_uvs(&out.faces, &out.uv_maps[name]);
        }
    }
}

/// The constant UV shift that brings polygon `t`'s UV island back to a
/// neighbouring island numbered below all its polygons (the island holds
/// the polygons joined to `t` across edges where both agree on the UVs);
/// `None` for the lowest-numbered island or with no such neighbour.
fn island_shift(mesh: &Mesh, rows: &crate::corner_uv::UvRows, t: usize) -> Option<DVec2> {
    let point_faces = mesh.point_faces();
    let uv = |f: usize, v: u32| crate::corner_uv::corner_uv(mesh, rows, f, v);
    let across = |f: usize, a: u32, b: u32| {
        point_faces
            .of(a)
            .iter()
            .map(|&o| o as usize)
            .filter(move |&o| o != f && mesh.faces[o].vertices.contains(&b))
    };
    let edges = |f: usize| {
        let face = &mesh.faces[f].vertices;
        (0..face.len()).map(move |i| (face[i], face[(i + 1) % face.len()]))
    };
    let shift = |f: usize, o: usize, a: u32, b: u32| -> Option<DVec2> {
        let (sa, sb) = (uv(o, a)? - uv(f, a)?, uv(o, b)? - uv(f, b)?);
        (sa.distance(sb) <= 1e-9).then_some(sa)
    };
    let mut island = BTreeSet::from([t]);
    let mut queue = vec![t];
    while let Some(f) = queue.pop() {
        for (a, b) in edges(f) {
            for o in across(f, a, b) {
                if !island.contains(&o) && shift(f, o, a, b).is_some_and(|s| s.length() <= 1e-9) {
                    island.insert(o);
                    queue.push(o);
                }
            }
        }
    }
    let lowest = *island.first()?;
    island.iter().find_map(|&f| {
        edges(f).find_map(|(a, b)| {
            across(f, a, b)
                .filter(|&o| o < lowest)
                .find_map(|o| shift(f, o, a, b).filter(|s| s.length() > 1e-9))
        })
    })
}

fn to_curves(mesh: &Mesh, edges: &[(u32, u32)]) -> Result<(Mesh, Vec<(u32, u32)>)> {
    // Ordered chains through the selected edges (any polygon side).
    let mut adjacency: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for &(a, b) in edges {
        adjacency.entry(a).or_default().push(b);
        adjacency.entry(b).or_default().push(a);
    }
    if adjacency.values().any(|n| n.len() > 2) {
        return Err("Edges To Curves needs simple chains (no branches)".into());
    }
    let mut used: BTreeSet<(u32, u32)> = BTreeSet::new();
    let mut chains: Vec<(Vec<u32>, bool)> = Vec::new();
    // First selected edge's first point starts its chain when it is an end.
    let mut starts: Vec<u32> = adjacency
        .iter()
        .filter(|(_, n)| n.len() == 1)
        .map(|(&v, _)| v)
        .collect();
    starts.sort_by_key(|v| edges.iter().position(|&(a, b)| a == *v || b == *v));
    starts.extend(edges.iter().map(|&(a, _)| a));
    for s in starts {
        let mut v = s;
        let mut chain = vec![s];
        let mut closed = false;
        while let Some(&w) = adjacency[&v]
            .iter()
            .find(|&&w| !used.contains(&edge_key(v, w)))
        {
            used.insert(edge_key(v, w));
            if w == s {
                closed = true;
                break;
            }
            chain.push(w);
            v = w;
        }
        if chain.len() > 1 {
            chains.push((chain, closed));
        }
    }
    let mut out = mesh.clone();
    if out.attributes.representations.is_empty() {
        out.attributes.representations = vec![PolygonRepresentation::Face; out.faces.len()];
    }
    let mut selection = Vec::new();
    for (chain, closed) in chains {
        let base = u32::try_from(out.vertices.len()).map_err(|_| "Mesh point budget exceeded")?;
        out.vertices
            .extend(chain.iter().map(|&v| mesh.vertices[v as usize]));
        let ids: Vec<u32> = (0..chain.len() as u32).map(|i| base + i).collect();
        for w in ids.windows(2) {
            selection.push(edge_key(w[0], w[1]));
        }
        if closed {
            selection.push(edge_key(ids[0], *ids.last().unwrap()));
        }
        let k = ids.len();
        out.faces.push(Face {
            vertices: ids,
            uv: None,
            material: mesh.faces.first().map(|f| f.material).unwrap_or_default(),
            smooth: false,
            part: None,
            material_label: None,
        });
        out.attributes
            .representations
            .push(PolygonRepresentation::Polyline {
                closed,
                curve: Default::default(),
            });
        if !out.attributes.smoothing_labels.is_empty() {
            out.attributes.smoothing_labels.push(None);
        }
        for rows in out.uv_maps.values_mut() {
            rows.push(vec![None; k]);
        }
        let at = &mut out.attributes;
        for rows in at.uv_records.values_mut() {
            rows.push(vec![None; k]);
        }
        for rows in at.corner_weights.values_mut() {
            rows.push(vec![None; k]);
        }
        for rows in at.corner_colors.values_mut() {
            rows.push(vec![None; k]);
        }
        for rows in at.corner_normals.values_mut() {
            rows.push(crate::NormalRow::absent(k));
        }
        for m in at.typed_maps.values_mut() {
            if !m.corners.is_empty() {
                m.corners.push(vec![None; k]);
            }
        }
    }
    Ok((finish(out, "Edges To Curves")?, selection))
}

fn unbevel(mesh: &Mesh, edges: &[(u32, u32)]) -> Result<(Mesh, Vec<(u32, u32)>)> {
    let chosen: BTreeSet<(u32, u32)> = edges.iter().map(|&(a, b)| edge_key(a, b)).collect();
    // Strip quads: two opposite edges selected, the other two not.
    let mut cross: BTreeSet<(u32, u32)> = BTreeSet::new();
    let mut strips = BTreeSet::new();
    for (fi, f) in mesh.faces.iter().enumerate() {
        let v = &f.vertices;
        if v.len() != 4 || mesh.is_polyline(fi) {
            continue;
        }
        for s in 0..2 {
            let e = |k: usize| edge_key(v[(s + k) % 4], v[(s + k + 1) % 4]);
            if chosen.contains(&e(0))
                && chosen.contains(&e(2))
                && !chosen.contains(&e(1))
                && !chosen.contains(&e(3))
            {
                strips.insert(fi);
                cross.insert(e(1));
                cross.insert(e(3));
            }
        }
    }
    if strips.is_empty() {
        return Err("Unbevel: select the two edge loops on either side of a bevel".into());
    }
    let in_strip = |x: u32, y: u32| {
        strips.iter().any(|&f| {
            let vs = &mesh.faces[f].vertices;
            (0..4).any(|i| edge_key(vs[i], vs[(i + 1) % 4]) == edge_key(x, y))
        })
    };
    let p = |v: u32| mesh.vertices[v as usize];
    // The side edge leaving a strip point (not on any strip polygon).
    let side = |u: u32| -> Result<DVec3> {
        let mut found: Option<u32> = None;
        for e in mesh.edges() {
            let w = if e.0 == u {
                e.1
            } else if e.1 == u {
                e.0
            } else {
                continue;
            };
            if !in_strip(u, w) && !chosen.contains(&e) {
                if found.is_some_and(|x| x != w) {
                    return Err("Unbevel needs one side edge at each bevel point".to_string());
                }
                found = Some(w);
            }
        }
        if let Some(w) = found {
            return unit(p(u) - p(w), "Unbevel side");
        }
        // Inside corner of one neighbouring polygon (e.g. a bevelled cap):
        // continue outward along the corner bisector in its plane.
        let rails: Vec<u32> = chosen
            .iter()
            .filter_map(|&(x, y)| (x == u).then_some(y).or((y == u).then_some(x)))
            .collect();
        let [r0, r1] = rails[..] else {
            return Err("Unbevel needs one side edge at each bevel point".into());
        };
        let owner = (0..mesh.faces.len())
            .find(|&f| {
                let vs = &mesh.faces[f].vertices;
                !strips.contains(&f)
                    && (0..vs.len())
                        .any(|i| edge_key(vs[i], vs[(i + 1) % vs.len()]) == edge_key(u, r0))
                    && (0..vs.len())
                        .any(|i| edge_key(vs[i], vs[(i + 1) % vs.len()]) == edge_key(u, r1))
            })
            .ok_or("Unbevel needs one side edge at each bevel point")?;
        let vs = &mesh.faces[owner].vertices;
        let normal = mesh.normal(owner);
        let i = vs.iter().position(|&x| x == u).unwrap_or(0);
        let (prev, next) = (vs[(i + vs.len() - 1) % vs.len()], vs[(i + 1) % vs.len()]);
        let n1 = unit(normal.cross(p(next) - p(u)), "Unbevel corner")?;
        let n2 = unit(normal.cross(p(u) - p(prev)), "Unbevel corner")?;
        unit(-(n1 + n2), "Unbevel corner")
    };
    let mut groups = Vec::new();
    for &(u, v) in &cross {
        let (du, dv) = (side(u)?, side(v)?);
        let r = p(u) - p(v);
        let b = du.dot(dv);
        let den = 1. - b * b;
        if den < 1e-9 {
            return Err("Unbevel sides are parallel; there is no edge to restore".into());
        }
        let t = (b * dv.dot(r) - du.dot(r)) / den;
        let s = (dv.dot(r) - b * du.dot(r)) / den;
        groups.push((vec![u, v], (p(u) + du * t + p(v) + dv * s) * 0.5));
    }
    let (out, remap) = weld(mesh, &groups, "Unbevel")?;
    let mut sharp: BTreeSet<(u32, u32)> = BTreeSet::new();
    for &(a, b) in &chosen {
        if let (Some(x), Some(y)) = (remap[a as usize], remap[b as usize])
            && x != y
        {
            sharp.insert(edge_key(x, y));
        }
    }
    Ok((finish(out, "Unbevel")?, sharp.into_iter().collect()))
}

fn split_normals(mesh: &Mesh, edges: &[(u32, u32)]) -> Result<(Mesh, Vec<(u32, u32)>)> {
    let at = &mesh.attributes;
    let name = match (at.corner_normals.len(), at.normal_map_order.first()) {
        (0, _) => {
            return Err("Split Normals needs a vertex normal map; create one first".into());
        }
        (1, _) => at.corner_normals.keys().next().unwrap().clone(),
        (_, Some(first)) => first.clone(),
        _ => return Err("Split Normals: several normal maps and no order".into()),
    };
    let uses = edge_uses(mesh);
    let mut out = mesh.clone();
    let rows = out
        .attributes
        .corner_normals
        .get_mut(&name)
        .ok_or("Missing normal map")?;
    for &(a, b) in edges {
        for &(f, _, _) in uses.get(&edge_key(a, b)).into_iter().flatten() {
            let n = mesh.normal(f);
            for (c, &v) in mesh.faces[f].vertices.iter().enumerate() {
                if v == a || v == b {
                    rows[f][c] = n.into();
                }
            }
        }
    }
    Ok((
        finish(out, "Split Normals")?,
        edges.iter().map(|&(a, b)| edge_key(a, b)).collect(),
    ))
}

impl crate::Editor {
    /// Run an Edge command row on the selected edges as one undoable edit.
    pub(crate) fn edge_command(&mut self, command: EdgeCommand) -> Result<()> {
        if command == EdgeCommand::Split {
            return self.split_edges(Default::default());
        }
        let item = self.edge_insert_target(command.label())?;
        if self.scene.selection.mode != crate::Mode::Edge {
            return Err(format!("{} works in Edge mode", command.label()));
        }
        let mesh = &self.scene.active().ok_or("Select a mesh")?.mesh;
        let edges = &self.scene.selection.edges;
        let (out, selection) = match command {
            // With Symmetry, each side's pair joins (SYM-JOIN-Q1).
            EdgeCommand::Join | EdgeCommand::JoinAveraged => {
                let averaged = command == EdgeCommand::JoinAveraged;
                let symmetry = self.active_symmetry();
                (
                    edge_join_symmetric_geometry(mesh, edges, symmetry, averaged)?,
                    Vec::new(),
                )
            }
            _ => edge_command_geometry(mesh, edges, command)?,
        };
        if out == **mesh {
            return Ok(());
        }
        let old_points = mesh.vertices.len();
        let selection = match command {
            // CMD-O-edge-join-two: Join leaves nothing selected; GQ-02: nor
            // does Grow Quads.
            EdgeCommand::Join
            | EdgeCommand::JoinAveraged
            | EdgeCommand::GrowQuads
            | EdgeCommand::GrowQuadsBy(_) => Vec::new(),
            _ => selection,
        };
        let mark = self.history_mark();
        self.publish_edge_edit(item, out, command.label(), Some(selection))?;
        if command == EdgeCommand::Subdivide {
            self.select_new_points(old_points);
            self.amend_step_selection(mark);
        }
        Ok(())
    }

    /// CMD-E-06 / CMD-B3-01: after Subdivide the new points are selected
    /// (in the point selection, alongside their edges in the edge
    /// selection). Subdivide only appends points, so the new ones are the
    /// indices from `old_points` on.
    fn select_new_points(&mut self, old_points: usize) {
        if let Some(item) = self.scene.active() {
            let new = old_points as u32..item.mesh.vertices.len() as u32;
            self.scene.selection.vertices = new.collect();
        }
    }

    pub(crate) fn subdivide_edges(&mut self, count: u32, percent: Option<f64>) -> Result<()> {
        let item = self.edge_insert_target("Subdivide")?;
        if self.scene.selection.mode != crate::Mode::Edge {
            return Err("Subdivide works in Edge mode".into());
        }
        let mesh = &self.scene.active().ok_or("Select a mesh")?.mesh;
        let (out, selection) =
            edge_subdivide_geometry(mesh, &self.scene.selection.edges, count, percent)?;
        if out == **mesh {
            return Ok(());
        }
        let old_points = mesh.vertices.len();
        let mark = self.history_mark();
        self.publish_edge_edit(item, out, "Subdivide", Some(selection))?;
        self.select_new_points(old_points);
        self.amend_step_selection(mark);
        Ok(())
    }
}

/// ME-T04 Bridge for edge selections with straight rows (Linear mode); see
/// [`edge_bridge`] for the full option set.
pub fn edge_bridge_geometry(
    mesh: &Mesh,
    edges: &[(u32, u32)],
    segments: u32,
    twist: i32,
) -> Result<(Mesh, Vec<(u32, u32)>)> {
    let p = crate::BridgeParameters {
        segments,
        twist,
        mode: crate::BridgeMode::Linear,
        ..Default::default()
    };
    edge_bridge(mesh, edges, p)
}

/// ME-T04 / BR2-06 Bridge for edge selections (`bridge_runs.rs`): join
/// the selected border runs or loops, in selection order. Returns the mesh
/// and the selected edges, which stay the source edges.
pub fn edge_bridge(
    mesh: &Mesh,
    edges: &[(u32, u32)],
    p: crate::BridgeParameters,
) -> Result<(Mesh, Vec<(u32, u32)>)> {
    crate::edges::bridge_runs::bridge_edge_runs(mesh, edges, p)
}

/// The constant UV shift from polygon `t` to a lower-numbered polygon
/// across one of its edges, when the two disagree there by the same
/// nonzero amount at both ends (a translated seam island); `None` when no
/// such neighbour exists. Grow Quads uses it to recover continuous UVs on
/// a mesh that keeps corner UVs only (UVN-T-06, provisional).
fn seam_shift(mesh: &Mesh, rows: &crate::corner_uv::UvRows, t: usize) -> Option<glam::DVec2> {
    let face = &mesh.faces.get(t)?.vertices;
    let point_faces = mesh.point_faces();
    let n = face.len();
    let uv = |f: usize, v: u32| crate::corner_uv::corner_uv(mesh, rows, f, v);
    let mut best: Option<(usize, glam::DVec2)> = None;
    for i in 0..n {
        let (a, b) = (face[i], face[(i + 1) % n]);
        for &other in point_faces.of(a) {
            let other = other as usize;
            if other >= t || !mesh.faces[other].vertices.contains(&b) {
                continue;
            }
            let (Some(ta), Some(tb), Some(oa), Some(ob)) =
                (uv(t, a), uv(t, b), uv(other, a), uv(other, b))
            else {
                continue;
            };
            let (sa, sb) = (oa - ta, ob - tb);
            if sa.distance(sb) <= 1e-9 && sa.length() > 1e-9 && best.is_none_or(|(f, _)| other < f)
            {
                best = Some((other, sa));
            }
        }
    }
    best.map(|(_, shift)| shift)
}

#[cfg(test)]
mod join_tests {
    use super::*;

    /// KC-05 e and f: Join pairs edges by selection order, from the last
    /// back. Points 0 to 10 sit in a row, one metre apart.
    #[test]
    fn join_pairs_edges_by_selection_order() {
        type Pairs<'a> = &'a [(u32, u32)];
        let cases: [(Pairs, Pairs); 16] = [
            // An open chain picked from its first edge to its last.
            (&[(0, 1), (1, 2)], &[(0, 2)]),
            (&[(0, 1), (1, 2), (2, 3)], &[(1, 3)]),
            (&[(0, 1), (1, 2), (2, 3), (3, 4)], &[(2, 4)]),
            (&[(0, 1), (1, 2), (2, 3), (3, 4), (4, 5)], &[(3, 5)]),
            // From its last edge to its first.
            (&[(2, 3), (1, 2), (0, 1)], &[(0, 2)]),
            (&[(3, 4), (2, 3), (1, 2), (0, 1)], &[(0, 2)]),
            (&[(4, 5), (3, 4), (2, 3), (1, 2), (0, 1)], &[(0, 2)]),
            // From the middle outwards.
            (&[(1, 2), (0, 1), (2, 3)], &[(0, 2), (1, 3)]),
            (&[(1, 2), (2, 3), (0, 1), (3, 4)], &[(0, 3), (1, 4)]),
            (
                &[(2, 3), (1, 2), (3, 4), (0, 1), (4, 5)],
                &[(0, 4), (1, 5), (2, 3)],
            ),
            // Separate edges and chains.
            (&[(1, 2), (5, 6)], &[(1, 5), (2, 6)]),
            (&[(1, 2), (2, 3), (6, 7), (7, 8)], &[(1, 3), (6, 8)]),
            (&[(0, 1), (3, 4), (7, 8)], &[(3, 7), (4, 8)]),
            (&[(1, 2), (2, 3), (3, 4), (7, 8)], &[(3, 7), (4, 8)]),
            (&[(7, 8), (1, 2), (2, 3), (3, 4)], &[(1, 7), (2, 4)]),
            // Which end of an edge comes first makes no difference.
            (&[(1, 0), (2, 1), (2, 3)], &[(1, 3)]),
        ];
        let m = Mesh {
            vertices: (0..=10).map(|x| DVec3::X * f64::from(x)).collect(),
            ..Mesh::default()
        };
        let at = |v: u32| m.vertices[v as usize];
        for (picked, expected) in cases {
            for averaged in [true, false] {
                let groups = pairs_by_order(&m, picked, averaged);
                let mut pairs: Vec<(u32, u32)> =
                    groups.iter().map(|(g, _)| edge_key(g[0], g[1])).collect();
                pairs.sort_unstable();
                assert_eq!(pairs, expected, "{picked:?}");
                // Average: the pair's middle. Off: the point on the edge
                // picked later stays put.
                let last = |v: u32| picked.iter().rposition(|&(a, b)| a == v || b == v);
                for (g, to) in &groups {
                    let later = if last(g[0]) > last(g[1]) { g[0] } else { g[1] };
                    let wanted = if averaged {
                        (at(g[0]) + at(g[1])) / 2.
                    } else {
                        at(later)
                    };
                    assert_eq!(*to, wanted, "{picked:?}");
                }
            }
        }
    }
}
