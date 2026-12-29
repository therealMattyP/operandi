//! ME-T05 Slide (edges), measured in specifications/add-loop-edge-slide-2026-11-02.
//!
//! Each connected chain of selected edges is oriented consistently, and
//! every chain point has a "rail" (the connected unselected edge) on each
//! side. A positive amount moves a group of chain points along the rails on
//! the side nearer the mesh's origin and a negative amount along the other
//! side (ES-02, SL-02; provisional, see [`positive_is_left`]). A point with
//! no rail on that side (a border) uses the other side (ES-06).
//! The amount is a fraction of each rail (Percent, ES-01) or a distance along
//! it (ES-03), and is not clamped: points may pass the far end (ES-05). A
//! point that lands exactly on its rail's far end merges with it (ES-04).
//! Stop Negative Slide ("Stop at Edges") limits the slide in both directions
//! (ESS-01..04, see [`Rails::moves`]).
//!
//! Tool-audit Tier 1 options ([`SlideExtras`], shared with Vertex Slide; all
//! provisional, TA1-Q04..Q06): Stop Negative Slide, Loop Slide (Vertex Slide
//! only), Preserve Curvature with Tension, and Slip UVs. Duplicate is in
//! `edge_slide_duplicate.rs` (SL-05) and, for points,
//! `polygons/vertex_slide_duplicate.rs` (SSF-05).
use crate::topology::edge_key;
use crate::{Mesh, Result};
use glam::{DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet};

/// Largest Segments value a field accepts. The memory guard is
/// [`edge_slide_extra`]'s size check (new polygons against the mesh size
/// limit), so this only stops values that cannot be a count.
pub const MAX_SEGMENTS: u32 = 1_000_000;

/// Slide options added by the tool audit (defaults match the reference's
/// recorded defaults, ES-D-01).
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SlideExtras {
    /// Stop at the neighbouring edges. Edge Slide (ESS-01..04): both signs
    /// slide; Percent is limited to ±100 %, Distance to the shortest rail
    /// on the side slid to across the whole selection. Vertex Slide (not
    /// measured, unchanged): negative amounts do nothing and no point
    /// passes its rail's far end.
    pub stop_negative: bool,
    /// Vertex Slide: Percent stays within ±100 %. A Distance is never
    /// clamped by this (ES-05: only Stop clamps), and off it changed nothing
    /// measured (SL-04, provisional). Edge Slide ignores it.
    pub loop_slide: bool,
    /// Points follow a curve through the rail's neighbours instead of the
    /// straight rail (the same curve as Add Loop's).
    pub preserve_curvature: bool,
    /// Curve tangent scale, 1.0 = 100 %.
    pub tension: f64,
    /// Slid points take UVs interpolated along the rail so the texture
    /// stays put. Applies to every UV map of the mesh.
    pub slip_uvs: bool,
    /// Leave the selection where it is and slide a copy of it. Edge Slide
    /// joins the two with a strip of new polygons (SL-05); Vertex Slide
    /// puts each new point on the edge slid along (SSF-05).
    pub duplicate: bool,
    /// Duplicate: extra rows of polygons (edges, SL-05) or extra points
    /// (points, SSF-05), evenly spaced between the original and the copy.
    pub segments: u32,
    /// Edge Slide Mode: Linear (on) or Radial (off, the default). Linear
    /// uses [`Self::direction`] only to pick each point's side; points
    /// still move along their own rails, and never merge (SL-04).
    pub linear: bool,
    /// Linear's direction (Direction X/Y/Z, in the mesh's own axes). Zero
    /// slides nothing.
    pub direction: DVec3,
    /// Linear's Use Handle Vector. Saved and shown; it changes no geometry
    /// (SL-04, provisional: the measured cases showed no difference).
    pub use_handle_vector: bool,
    /// Snapping (SL-03, default off): stored only. A typed amount ignores
    /// it; snapping a drag is provisional and not built.
    pub snapping: bool,
    /// Handle Line Size (SL-03): the handle line's on-screen thickness, in
    /// pixels. Stored only; changes no geometry.
    pub handle_line_size: f64,
    /// Relax (SL-02, 0..1, default 0): only when sliding in a UV map.
    /// Stored; what it does to the slid UVs is a hands-on check (SSP-Q02).
    pub uv_relax: f64,
    /// Projection (SL-02, default off): only when sliding in a UV map.
    /// Stored only, like Relax (SSP-Q02).
    pub uv_projection: bool,
}

/// Handle Line Size's default, from the reference's recorded value
/// (SL-03).
pub const HANDLE_LINE_SIZE: f64 = 2.5;

impl Default for SlideExtras {
    fn default() -> Self {
        Self {
            stop_negative: false,
            loop_slide: true,
            preserve_curvature: false,
            tension: 1.,
            slip_uvs: false,
            duplicate: false,
            segments: 0,
            linear: false,
            direction: DVec3::ZERO,
            use_handle_vector: false,
            snapping: false,
            handle_line_size: HANDLE_LINE_SIZE,
            uv_relax: 0.,
            uv_projection: false,
        }
    }
}
impl SlideExtras {
    pub(crate) fn check(&self) -> Result<()> {
        if !self.tension.is_finite() || !(0. ..=10.).contains(&self.tension) {
            return Err("Tension must be between 0% and 1000%".into());
        }
        if !self.direction.is_finite() {
            return Err("Slide Direction must be finite numbers".into());
        }
        if self.segments > MAX_SEGMENTS {
            return Err(format!("Segments must be at most {MAX_SEGMENTS}"));
        }
        if !self.handle_line_size.is_finite() || self.handle_line_size <= 0. {
            return Err("Handle Line Size must be more than 0".into());
        }
        if !self.uv_relax.is_finite() || !(0. ..=1.).contains(&self.uv_relax) {
            return Err("Relax must be between 0% and 100%".into());
        }
        Ok(())
    }

    /// Where point `v` lands sliding `fraction` of the way to `target`.
    pub(crate) fn position(&self, mesh: &Mesh, v: u32, target: u32, fraction: f64) -> DVec3 {
        if self.preserve_curvature {
            crate::edge_insert::curve_point(mesh, v, target, fraction, self.tension)
        } else {
            let (p, q) = (mesh.vertices[v as usize], mesh.vertices[target as usize]);
            p + (q - p) * fraction
        }
    }
}

/// Slip UVs: give each slid point `(v, target, fraction)` the UVs the
/// surface had where it now sits. In a polygon that holds the rail the
/// corner moves along the rail's UVs; in a polygon on the other side it
/// carries on along the edge that points away from the rail, scaled by
/// the two edges' lengths. Polygons that hold neither keep their UVs.
pub(crate) fn slip_uvs(out: &mut Mesh, source: &Mesh, moves: &[(u32, u32, f64)]) {
    let point_faces = source.point_faces();
    for &(v, target, fraction) in moves {
        let pv = source.vertices[v as usize];
        let rail = source.vertices[target as usize] - pv;
        for &f in point_faces.of(v) {
            let f = f as usize;
            let vs = &source.faces[f].vertices;
            let n = vs.len();
            let Some(i) = vs.iter().position(|&x| x == v) else {
                continue;
            };
            // (corner to blend from, weight): uv_i + (uv_k - uv_i) * w.
            let blend = if let Some(j) = vs.iter().position(|&x| x == target) {
                Some((j, fraction))
            } else {
                [(i + 1) % n, (i + n - 1) % n]
                    .into_iter()
                    .map(|k| (k, source.vertices[vs[k] as usize] - pv))
                    .filter(|(_, d)| d.dot(rail) < 0.)
                    .min_by(|a, b| {
                        let cos = |d: DVec3| d.normalize_or_zero().dot(rail.normalize_or_zero());
                        cos(a.1).total_cmp(&cos(b.1))
                    })
                    .map(|(k, d)| {
                        (
                            k,
                            -fraction * rail.length() / d.length().max(f64::MIN_POSITIVE),
                        )
                    })
            };
            let Some((k, w)) = blend else {
                continue;
            };
            let mix = |a: DVec2, b: DVec2| a + (b - a) * w;
            if let (Some(uv), Some(old)) = (out.faces[f].uv.as_mut(), source.faces[f].uv.as_ref()) {
                uv[i] = mix(old[i], old[k]);
            }
            for (name, map) in &source.uv_maps {
                if let (Some(rows), Some(old)) = (out.uv_maps.get_mut(name), map.get(f))
                    && let (Some(a), Some(b)) = (old[i], old[k])
                {
                    rows[f][i] = Some(mix(a, b));
                }
            }
        }
    }
}

/// Slide the selected edges of `mesh` by `amount` of each rail (Percent).
pub fn edge_slide_geometry(mesh: &Mesh, edges: &[(u32, u32)], amount: f64) -> Result<Mesh> {
    edge_slide_with(mesh, edges, amount, false).map(|(m, _)| m)
}

/// Slide by `amount`, a fraction of each rail or, with `by_distance`, a
/// distance along it. Returns the mesh and the selected edges after (they
/// are renumbered when points merge).
pub fn edge_slide_with(
    mesh: &Mesh,
    edges: &[(u32, u32)],
    amount: f64,
    by_distance: bool,
) -> Result<(Mesh, Vec<(u32, u32)>)> {
    edge_slide_weighted(mesh, edges, amount, by_distance, None)
}

/// Slide with a falloff: each point's amount is scaled by its weight
/// (FAL-B3-04).
pub fn edge_slide_weighted(
    mesh: &Mesh,
    edges: &[(u32, u32)],
    amount: f64,
    by_distance: bool,
    weights: Option<&[f64]>,
) -> Result<(Mesh, Vec<(u32, u32)>)> {
    edge_slide_extra(
        mesh,
        edges,
        amount,
        by_distance,
        weights,
        &SlideExtras::default(),
    )
}

/// Slide with the tool-audit options ([`SlideExtras`]).
pub fn edge_slide_extra(
    mesh: &Mesh,
    edges: &[(u32, u32)],
    amount: f64,
    by_distance: bool,
    weights: Option<&[f64]>,
    extras: &SlideExtras,
) -> Result<(Mesh, Vec<(u32, u32)>)> {
    mesh.validate()?;
    extras.check()?;
    if !amount.is_finite() || amount.abs() > 1e6 {
        return Err("Slide amount must be a finite number".into());
    }
    let selected: BTreeSet<(u32, u32)> = edges.iter().map(|&(a, b)| edge_key(a, b)).collect();
    if selected.is_empty() {
        return Err("Select edges to Slide".into());
    }
    // Duplicate rows add about `segments` polygons per selected edge.
    let added = selected.len().saturating_mul(extras.segments as usize);
    if added.saturating_add(mesh.faces.len()) > crate::MAX_MESH_ELEMENTS {
        return Err("Segments would make the mesh too large".into());
    }
    let existing: BTreeSet<(u32, u32)> = mesh.edges().into_iter().collect();
    if !selected.is_subset(&existing) {
        return Err("A selected edge no longer exists".into());
    }
    if amount == 0. {
        return Ok((mesh.clone(), selected.into_iter().collect()));
    }
    let rails = Rails::new(mesh, &selected);
    let moves = rails.moves(mesh, amount, by_distance, weights, extras);
    if extras.duplicate {
        return super::edge_slide_duplicate::duplicate_slide(
            mesh, &selected, &rails, &moves, extras,
        );
    }
    move_points(mesh, &selected, &moves, extras)
}

/// One slid point: it moves `fraction` of the way from itself to `target`.
pub(crate) struct SlideMove {
    pub(crate) point: u32,
    pub(crate) target: u32,
    pub(crate) fraction: f64,
}

/// The selected edges' chains and each chain point's rail on either side.
pub(crate) struct Rails {
    /// Each chain edge, oriented along its chain.
    pub(crate) directed: Vec<(u32, u32)>,
    /// Chain point -> rail end in a polygon left of the chain (one that
    /// runs along the chain's direction), and right of it.
    left: BTreeMap<u32, u32>,
    right: BTreeMap<u32, u32>,
    /// Connected group of selected edges -> whether positive amounts slide
    /// to its left side ([`positive_is_left`]).
    positive_left: Vec<bool>,
    /// Chain point -> its connected group.
    group: BTreeMap<u32, usize>,
}

impl Rails {
    pub(crate) fn new(mesh: &Mesh, selected: &BTreeSet<(u32, u32)>) -> Self {
        let mut face_of: BTreeMap<(u32, u32), usize> = BTreeMap::new();
        for (fi, f) in mesh.faces.iter().enumerate() {
            if mesh.is_polyline(fi) {
                continue;
            }
            let n = f.vertices.len();
            for i in 0..n {
                face_of.insert((f.vertices[i], f.vertices[(i + 1) % n]), fi);
            }
        }
        let (directed, group, groups) = orient_chains(selected);
        let (left, right) = rail_ends(mesh, selected, &directed, &face_of);
        let mut members: Vec<Vec<u32>> = vec![Vec::new(); groups];
        for (&v, &g) in &group {
            members[g].push(v);
        }
        let positive_left = members
            .iter()
            .map(|points| positive_is_left(mesh, points, &left, &right))
            .collect();
        Self {
            directed,
            left,
            right,
            positive_left,
            group,
        }
    }

    /// Whether a slide of this sign moves `v`'s group to its left side.
    fn goes_left(&self, v: u32, positive: bool) -> bool {
        self.positive_left[self.group[&v]] == positive
    }

    /// Point `v`'s rail end for a slide of this sign; a point with no rail
    /// on that side (a border) uses the other side (ES-06).
    fn target(&self, v: u32, positive: bool) -> Option<u32> {
        let (side, other) = if self.goes_left(v, positive) {
            (&self.left, &self.right)
        } else {
            (&self.right, &self.left)
        };
        side.get(&v).or_else(|| other.get(&v)).copied()
    }

    /// Linear mode (SL-04): point `v`'s rail that points most along
    /// `toward`, if any points along it at all.
    fn linear_target(&self, mesh: &Mesh, v: u32, toward: DVec3) -> Option<u32> {
        let at = |x: u32| mesh.vertices[x as usize];
        let toward = toward.normalize_or_zero();
        [self.left.get(&v), self.right.get(&v)]
            .into_iter()
            .flatten()
            .map(|&t| (t, (at(t) - at(v)).normalize_or_zero().dot(toward)))
            .filter(|&(_, along)| along > SIDE_TIE)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(t, _)| t)
    }

    /// Where every chain point goes for `amount`.
    ///
    /// With Stop Negative Slide both signs still slide (ESS-01); only the
    /// size of the amount is limited, before any falloff weight (ESS-Q1,
    /// provisional): Percent to 100 % of each rail (ESS-02), Distance to
    /// the shortest rail among all the slid points, even across separate
    /// edge groups (ESS-03). Points whose rail is that long land on its end
    /// and merge (ES-04); the rest stop short. Linear mode takes the same
    /// limits (ESS-Q2, provisional).
    pub(crate) fn moves(
        &self,
        mesh: &Mesh,
        amount: f64,
        by_distance: bool,
        weights: Option<&[f64]>,
        extras: &SlideExtras,
    ) -> Vec<SlideMove> {
        let rail = |v: u32, t: u32| mesh.vertices[v as usize].distance(mesh.vertices[t as usize]);
        let toward = extras.direction * amount.signum();
        let targets: Vec<(u32, u32)> = self
            .group
            .keys()
            .filter_map(|&v| {
                let target = if extras.linear {
                    self.linear_target(mesh, v, toward)
                } else {
                    self.target(v, amount > 0.)
                };
                target.map(|t| (v, t))
            })
            .collect();
        let mut size = amount.abs();
        if extras.stop_negative {
            let limit = if by_distance {
                targets
                    .iter()
                    .map(|&(v, t)| rail(v, t))
                    .fold(f64::INFINITY, f64::min)
            } else {
                STOP_PERCENT_LIMIT
            };
            size = size.min(limit);
        }
        targets
            .into_iter()
            .map(|(v, t)| {
                let share = weights.map_or(1., |w| w[v as usize]);
                let fraction = share
                    * if by_distance {
                        size / rail(v, t).max(f64::MIN_POSITIVE)
                    } else {
                        size
                    };
                SlideMove {
                    point: v,
                    target: t,
                    fraction,
                }
            })
            .collect()
    }
}

/// Orient each chain of selected edges: walk from an endpoint (or anywhere
/// on a loop). Returns the directed edges, each point's connected group and
/// the number of groups.
fn orient_chains(
    selected: &BTreeSet<(u32, u32)>,
) -> (Vec<(u32, u32)>, BTreeMap<u32, usize>, usize) {
    let mut adjacency: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for &(a, b) in selected {
        adjacency.entry(a).or_default().push(b);
        adjacency.entry(b).or_default().push(a);
    }
    let mut directed: Vec<(u32, u32)> = Vec::new();
    let mut used: BTreeSet<(u32, u32)> = BTreeSet::new();
    let starts: Vec<u32> = adjacency
        .iter()
        .filter(|(_, n)| n.len() != 2)
        .map(|(&v, _)| v)
        .chain(adjacency.keys().copied())
        .collect();
    for start in starts {
        let mut v = start;
        while let Some(&w) = adjacency[&v]
            .iter()
            .find(|&&w| !used.contains(&edge_key(v, w)))
        {
            used.insert(edge_key(v, w));
            directed.push((v, w));
            v = w;
        }
    }
    // Connected groups, by flooding the selected edges.
    let mut group: BTreeMap<u32, usize> = BTreeMap::new();
    let mut groups = 0;
    for &start in adjacency.keys() {
        if group.contains_key(&start) {
            continue;
        }
        let mut stack = vec![start];
        group.insert(start, groups);
        while let Some(v) = stack.pop() {
            for &w in &adjacency[&v] {
                if group.insert(w, groups).is_none() {
                    stack.push(w);
                }
            }
        }
        groups += 1;
    }
    (directed, group, groups)
}

/// For each chain point, the rail end on each side of its chain.
type RailEnds = (BTreeMap<u32, u32>, BTreeMap<u32, u32>);

fn rail_ends(
    mesh: &Mesh,
    selected: &BTreeSet<(u32, u32)>,
    directed: &[(u32, u32)],
    face_of: &BTreeMap<(u32, u32), usize>,
) -> RailEnds {
    let mut left: BTreeMap<u32, u32> = BTreeMap::new();
    let mut right: BTreeMap<u32, u32> = BTreeMap::new();
    let rail = |face: usize, v: u32, along: u32| -> Option<u32> {
        let f = &mesh.faces[face].vertices;
        let i = f.iter().position(|&x| x == v)?;
        let n = f.len();
        let (prev, next) = (f[(i + n - 1) % n], f[(i + 1) % n]);
        let other = if prev == along { next } else { prev };
        (!selected.contains(&edge_key(v, other))).then_some(other)
    };
    for &(u, w) in directed {
        // Left face traverses u→w; right face traverses w→u.
        for (face, map) in [
            (face_of.get(&(u, w)), &mut left),
            (face_of.get(&(w, u)), &mut right),
        ] {
            let Some(&face) = face else {
                continue;
            };
            for (v, along) in [(u, w), (w, u)] {
                if let Some(t) = rail(face, v, along) {
                    map.entry(v).or_insert(t);
                }
            }
        }
    }
    (left, right)
}

/// Stop Negative Slide's Percent limit: the whole rail, either way (ESS-02).
const STOP_PERCENT_LIMIT: f64 = 1.;

/// Below this difference the two sides count as equally near the origin.
const SIDE_TIE: f64 = 1e-9;

/// Which side a positive amount slides a group of chain points to in
/// Radial mode (SL-02 / ES-Q01, *provisional*): the side whose rail ends
/// lie nearer the mesh's own origin (local coordinates, so moving the item
/// changes nothing), summed over the group. It depends only on where the
/// points are, never on winding, point numbering, pick order, the action
/// centre or the view. It matches every measured straight loop (moved,
/// rotated and mirrored grids) and five of the seven measured slanted
/// loops that cross the origin (the other two are listed in
/// tests/edge_slide_duplicate.rs). A tie (a loop through the origin) goes
/// to the side whose rails point more toward -X, then -Y, then -Z.
fn positive_is_left(
    mesh: &Mesh,
    points: &[u32],
    left: &BTreeMap<u32, u32>,
    right: &BTreeMap<u32, u32>,
) -> bool {
    let at = |v: u32| mesh.vertices[v as usize];
    let mut score = 0.;
    let (mut toward_left, mut toward_right) = (DVec3::ZERO, DVec3::ZERO);
    for &v in points {
        if let (Some(&l), Some(&r)) = (left.get(&v), right.get(&v)) {
            score += at(l).length() - at(r).length();
            toward_left += at(l) - at(v);
            toward_right += at(r) - at(v);
        }
    }
    if score.abs() > SIDE_TIE {
        return score < 0.;
    }
    let lower = |a: f64, b: f64| (a - b).abs() > SIDE_TIE && a < b;
    for axis in 0..3 {
        let (l, r) = (toward_left[axis], toward_right[axis]);
        if lower(l, r) || lower(r, l) {
            return l < r;
        }
    }
    true
}

/// A plain slide: move each point along its rail, merging points that land
/// on their rail's far end (ES-04).
fn move_points(
    mesh: &Mesh,
    selected: &BTreeSet<(u32, u32)>,
    moves: &[SlideMove],
    extras: &SlideExtras,
) -> Result<(Mesh, Vec<(u32, u32)>)> {
    let mut out = mesh.clone();
    let mut merges = Vec::new();
    let mut slips = Vec::with_capacity(moves.len());
    for m in moves {
        out.vertices[m.point as usize] = extras.position(mesh, m.point, m.target, m.fraction);
        slips.push((m.point, m.target, m.fraction));
        // Linear never merges (SL-04).
        if !extras.linear && (m.fraction - 1.).abs() <= 1e-9 {
            merges.push((vec![m.point, m.target], mesh.vertices[m.target as usize]));
        }
    }
    if extras.slip_uvs {
        slip_uvs(&mut out, mesh, &slips);
    }
    if merges.is_empty() {
        out.validate()
            .map_err(|e| format!("Slide produced an invalid mesh ({e}); reduce the amount"))?;
        return Ok((out, selected.iter().copied().collect()));
    }
    let (merged, remap) = crate::edge_commands::weld(&out, &merges, "Slide")?;
    let after: BTreeSet<(u32, u32)> = selected
        .iter()
        .filter_map(|&(a, b)| Some(edge_key(remap[a as usize]?, remap[b as usize]?)))
        .filter(|&(a, b)| a != b)
        .collect();
    Ok((merged, after.into_iter().collect()))
}
