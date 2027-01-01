//! BRI-R01..06 Bridge, with bridge-parity-2026-12-02 (BR2-01..07). Bridge
//! spans the areas between selected polygons (or clusters of polygons).
//! Each cluster is an edge-connected group of selected polygons with one
//! boundary loop: a section. Sections are bridged in the order they were
//! selected, as one chain (BR2-02); loops of different sizes fan out at the
//! smaller end (BR2-03). Sections may be nonplanar, concave and face any
//! direction. Maps on generated corners are left unassigned. Pure candidate
//! evaluation; no scene/history/UI ownership.
use crate::edges::bridge_pairing::{self, Column, Pairing};
use crate::topology::edge_key;
use crate::*;
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};

mod bridge_curve;
pub(crate) mod bridge_falloff;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum BridgeMode {
    Linear,
    #[default]
    Curve,
    Smooth,
}
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct BridgeParameters {
    pub segments: u32,
    pub twist: i32,
    pub mode: BridgeMode,
    pub remove: bool,
    pub flip: bool,
    pub reverse: bool,
    pub tension: f64,
    /// Continuous Bridges (BR2-02): with three or more sections, bridge
    /// every neighbouring pair of the chain; off, two at a time.
    pub continuous: bool,
    /// Close Bridges (BR2-02): also bridge the last section back to the
    /// first.
    pub close: bool,
    /// Auto Connection (BR2-01): no difference was measured, even on two
    /// edges inside one surface, so it is kept as a setting only
    /// (provisional).
    pub connect: bool,
}
impl Default for BridgeParameters {
    fn default() -> Self {
        Self {
            segments: 0,
            twist: 0,
            mode: BridgeMode::Curve,
            remove: true,
            flip: false,
            reverse: false,
            tension: 1.,
            continuous: true,
            close: false,
            connect: true,
        }
    }
}
impl BridgeParameters {
    pub fn segments_field(v: f64) -> Result<u32> {
        if !v.is_finite() || v > u32::MAX as f64 {
            return Err("Bridge Segments expression overflows the integer field".into());
        }
        Ok(v.trunc().max(0.) as u32)
    }
    pub fn twist_field(v: f64) -> Result<i32> {
        if !v.is_finite() {
            return Err("Bridge Twist must be finite".into());
        }
        Ok(v.trunc().clamp(-2147483647., 2147483647.) as i32)
    }
}
#[derive(Clone, Debug)]
pub struct BridgeResult {
    pub mesh: Mesh,
    pub selected: Vec<u32>,
}

/// Point comparisons one Apply may spend choosing how loops pair up.
const MAX_PHASE_COMPARISONS: usize = 4_000_000;
/// Corner-map slots one Apply may fill for new polygons.
const MAX_CORNER_MAP_SLOTS: usize = 8_000_000;
/// Largest coordinate a generated point may have.
const COORDINATE_LIMIT: f64 = 1e9;

type EdgeUses = BTreeMap<(u32, u32), Vec<(usize, u32, u32)>>;
/// The polygon outside a section across each of its boundary edges.
type OutsideFaces = BTreeMap<(u32, u32), usize>;
struct Section {
    /// The boundary loop, oriented the way its outside neighbours run (the
    /// polygons' own winding when there are none).
    cycle: Vec<u32>,
    /// The boundary loop in the selected polygons' own winding.
    own: Vec<u32>,
    faces: Vec<usize>,
    normal: DVec3,
    outside: OutsideFaces,
    donor: usize,
}
/// Newell normal of a polygon set (normalized), or an error when it vanishes.
fn cluster_normal(m: &Mesh, faces: &[usize]) -> Result<DVec3> {
    let mut n = DVec3::ZERO;
    for &fi in faces {
        let vs = &m.faces[fi].vertices;
        for i in 0..vs.len() {
            n += m.vertices[vs[i] as usize].cross(m.vertices[vs[(i + 1) % vs.len()] as usize]);
        }
    }
    let n = n.normalize_or_zero();
    if n == DVec3::ZERO {
        return Err("Bridge requires sections with a nonzero area".into());
    }
    Ok(n)
}
/// The boundary loop of one selected cluster, in the cluster's own winding,
/// and the outside polygon across each of its edges.
fn boundary(m: &Mesh, cluster: &[usize], edges: &EdgeUses) -> Result<(Vec<u32>, OutsideFaces)> {
    let inside: BTreeSet<usize> = cluster.iter().copied().collect();
    let mut next: BTreeMap<u32, u32> = BTreeMap::new();
    let mut outside = BTreeMap::new();
    for &fi in cluster {
        let f = &m.faces[fi];
        for i in 0..f.vertices.len() {
            let a = f.vertices[i];
            let b = f.vertices[(i + 1) % f.vertices.len()];
            let uses = &edges[&edge_key(a, b)];
            if uses.len() > 2 {
                return Err("Bridge excludes nonmanifold section boundaries".into());
            }
            if uses.iter().any(|&(o, _, _)| o != fi && inside.contains(&o)) {
                continue;
            }
            for &(other, x, y) in uses {
                if other == fi {
                    continue;
                }
                if x != b || y != a {
                    return Err("Bridge requires consistently wound neighbors".into());
                }
                outside.insert(edge_key(a, b), other);
            }
            if next.insert(a, b).is_some() {
                return Err("Bridge sections need one simple boundary loop".into());
            }
        }
    }
    // Start where the first selected polygon's own corner list starts (its
    // first corner on the boundary): the reference breaks pairing ties by
    // that order (BRP-rot45, BRP-orient, BRP-ms3-picks-021).
    let start = m.faces[cluster[0]]
        .vertices
        .iter()
        .copied()
        .find(|v| next.contains_key(v))
        .or_else(|| next.keys().next().copied())
        .ok_or("Bridge sections need a boundary")?;
    let mut cycle = vec![start];
    let mut v = next[&start];
    while v != start {
        if cycle.len() > next.len() {
            return Err("Bridge sections need one simple boundary loop".into());
        }
        cycle.push(v);
        v = *next
            .get(&v)
            .ok_or("Bridge sections need one simple boundary loop")?;
    }
    if cycle.len() != next.len() || cycle.len() < 3 {
        return Err("Bridge sections need one simple boundary loop (no holes)".into());
    }
    Ok((cycle, outside))
}
fn section(m: &Mesh, cluster: &[usize], edges: &EdgeUses) -> Result<Section> {
    let normal = cluster_normal(m, cluster)?;
    let (own, outside) = boundary(m, cluster, edges)?;
    let donor = outside.values().next().copied().unwrap_or(cluster[0]);
    let mut cycle = own.clone();
    if !outside.is_empty() {
        cycle.reverse();
    }
    Ok(Section {
        cycle,
        own,
        faces: cluster.to_vec(),
        normal,
        outside,
        donor,
    })
}
/// Edge-connected clusters of the selection, in order of first selection.
fn clusters(m: &Mesh, selected: &[u32], edges: &EdgeUses) -> Vec<Vec<usize>> {
    let chosen: BTreeSet<usize> = selected.iter().map(|&f| f as usize).collect();
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for &f in selected {
        let f = f as usize;
        if !seen.insert(f) {
            continue;
        }
        let mut group = vec![f];
        let mut stack = vec![f];
        while let Some(g) = stack.pop() {
            let vs = &m.faces[g].vertices;
            for i in 0..vs.len() {
                for &(h, _, _) in &edges[&edge_key(vs[i], vs[(i + 1) % vs.len()])] {
                    if chosen.contains(&h) && seen.insert(h) {
                        group.push(h);
                        stack.push(h);
                    }
                }
            }
        }
        out.push(group);
    }
    out
}
fn departure(m: &Mesh, s: &Section, v: u32, d: DVec3) -> Result<DVec3> {
    let i = s
        .cycle
        .iter()
        .position(|&x| x == v)
        .ok_or("Missing Bridge corner")?;
    let mut sum = DVec3::ZERO;
    for other in [
        s.cycle[(i + s.cycle.len() - 1) % s.cycle.len()],
        s.cycle[(i + 1) % s.cycle.len()],
    ] {
        let fi = s
            .outside
            .get(&edge_key(v, other))
            .copied()
            .unwrap_or(s.donor);
        let edge = (m.vertices[other as usize] - m.vertices[v as usize]).normalize();
        let mut u = m.normal(fi).cross(edge).normalize_or_zero();
        if u.dot(m.center(fi) - m.vertices[v as usize]) < 0. {
            u = -u;
        }
        if u.dot(d) < 0. {
            u = -u;
        }
        sum += u;
    }
    if sum.length() < 1e-12 {
        return Err("Bridge can't join sections whose Smooth directions cancel out".into());
    }
    Ok(sum.normalize())
}
pub(crate) fn derivatives(d: DVec3, u: DVec3, v: DVec3) -> (DVec3, DVec3) {
    let c = u.dot(v);
    let a = 3. * d.dot(u);
    let b = 3. * d.dot(v);
    let den = 4. - c * c;
    (u * ((2. * a - c * b) / den), v * ((2. * b - c * a) / den))
}
/// A point `t` of the way along the cubic Hermite curve from `x` to `y`
/// with end tangents `m0`, `m1` scaled by `tension`.
pub(crate) fn hermite_point(
    x: DVec3,
    y: DVec3,
    (m0, m1): (DVec3, DVec3),
    tension: f64,
    t: f64,
) -> Result<DVec3> {
    let t2 = t * t;
    let t3 = t2 * t;
    let point = x * (2. * t3 - 3. * t2 + 1.)
        + y * (-2. * t3 + 3. * t2)
        + tension * ((t3 - 2. * t2 + t) * m0 + (t3 - t2) * m1);
    if !point.is_finite() || point.abs().max_element() > COORDINATE_LIMIT {
        return Err("Bridge candidate exceeds finite coordinate limits".into());
    }
    Ok(point)
}
/// Retain surviving face records and append absent generated corners. Point
/// records/definitions remain untouched. No map interpolation or zero filling.
fn remap_corners<R: crate::CornerRow<Corner: Default>>(
    maps: &mut BTreeMap<String, Vec<R>>,
    donors: &[Option<usize>],
    faces: &[Face],
) {
    for map in maps.values_mut() {
        let old = map.clone();
        *map = donors
            .iter()
            .zip(faces)
            .map(|(d, f)| {
                d.map(|i| old[i].clone())
                    .unwrap_or_else(|| R::absent(f.vertices.len()))
            })
            .collect();
    }
}

/// How a bridge picks the direction it runs round its second end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Facing {
    /// The first bridge of a chain: whichever direction pairs with less
    /// twist (BR2-04); Reverse Direction takes the other one.
    Free,
    /// A later bridge of a chain: the end's own order (BRP-ms3-picks-021,
    /// BRP-ms4: the reference keeps the selected polygon's winding even
    /// where that twists the bridge).
    Own,
    /// Close Bridges' last bridge back to the first section: the way the
    /// first bridge ran round it, so the two meet edge to edge.
    Forced,
}

/// The bridges for `count` sections or edge runs, as (from, to, facing),
/// in order (BR2-02). Continuous bridges each neighbouring pair of the
/// chain; off, two at a time, leaving an odd last one alone. Close Bridges
/// joins the last back to the first when there are three or more and
/// Continuous is on (provisional: Close with Continuous off is unmeasured).
pub(crate) fn chain_spans(count: usize, p: &BridgeParameters) -> Vec<(usize, usize, Facing)> {
    if count < 2 {
        return vec![];
    }
    if !p.continuous {
        return (0..count / 2)
            .map(|k| (2 * k, 2 * k + 1, Facing::Free))
            .collect();
    }
    let mut spans: Vec<_> = (0..count - 1)
        .map(|k| (k, k + 1, if k == 0 { Facing::Free } else { Facing::Own }))
        .collect();
    if p.close && count >= 3 {
        spans.push((count - 1, 0, Facing::Forced));
    }
    spans
}

/// Pair two ends, equal or uneven, both in their bridge directions.
pub(crate) fn pair_ends(
    pos: &dyn Fn(u32) -> DVec3,
    a: &[u32],
    b: &[u32],
    closed: bool,
    p: &BridgeParameters,
) -> Result<Pairing> {
    if a.len().saturating_mul(b.len()) > MAX_PHASE_COMPARISONS {
        return Err(format!(
            "Bridge implementation budget: {MAX_PHASE_COMPARISONS} phase comparisons"
        ));
    }
    if a.len() == b.len() {
        return Ok(bridge_pairing::equal(pos, a, b, closed, p.twist));
    }
    bridge_pairing::uneven(pos, a, b, closed, p.segments, p.twist).ok_or_else(|| {
        "Bridge can't pair these two loops in order; select loops that face each other".into()
    })
}

/// The polygons of one bridge from its columns, each column the points
/// from its A end to its B end (`rows` + 1 of them), as (column, row)
/// corners. Neighbouring columns that share an end point give a triangle
/// there (BR2-03). Row by row, in column order; every polygon runs
/// [A side, towards B, across, back].
pub(crate) fn span_corners(grid: &[Vec<u32>], closed: bool) -> Vec<Vec<(usize, usize)>> {
    let n = grid.len();
    let rows = grid.first().map_or(0, |c| c.len().saturating_sub(1));
    let spans = if closed { n } else { n.saturating_sub(1) };
    let mut faces = Vec::with_capacity(rows * spans);
    for r in 0..rows {
        for i in 0..spans {
            let j = (i + 1) % n;
            let mut f = vec![(i, r), (i, r + 1), (j, r + 1), (j, r)];
            f.dedup_by_key(|&mut (c, k)| grid[c][k]);
            while f.len() > 1 && grid[f[0].0][f[0].1] == grid[f[f.len() - 1].0][f[f.len() - 1].1] {
                f.pop();
            }
            faces.push(f);
        }
    }
    faces
}

/// One planned bridge between two sections.
struct Plan {
    a: usize,
    b: usize,
    a_seq: Vec<u32>,
    b_seq: Vec<u32>,
    columns: Vec<Column>,
}

fn reversed(v: &[u32]) -> Vec<u32> {
    v.iter().rev().copied().collect()
}

/// Directions and pairings of every bridge of the chain. A section bridged
/// twice is run round the same way both times as seen from the bridges, so
/// they meet edge to edge (BRP-ms3).
fn plan_spans(m: &Mesh, sections: &[Section], p: &BridgeParameters) -> Result<Vec<Plan>> {
    let pos = |v: u32| m.vertices[v as usize];
    let mut as_b: Vec<Option<Vec<u32>>> = vec![None; sections.len()];
    let mut as_a: Vec<Option<Vec<u32>>> = vec![None; sections.len()];
    let mut plans = Vec::new();
    for (x, y, facing) in chain_spans(sections.len(), p) {
        if sections[x]
            .cycle
            .iter()
            .any(|v| sections[y].cycle.contains(v))
        {
            return Err("Bridge sections cannot share vertices".into());
        }
        let a_seq = as_b[x].clone().unwrap_or_else(|| sections[x].cycle.clone());
        as_a[x].get_or_insert_with(|| a_seq.clone());
        let (b_seq, pairing) = match facing {
            Facing::Free => {
                // Compared untwisted, so Twist never changes the direction.
                // The legacy default (the second loop reversed) wins a tie.
                let untwisted = BridgeParameters { twist: 0, ..*p };
                let rev = reversed(&sections[y].cycle);
                let r = pair_ends(&pos, &a_seq, &rev, true, &untwisted)?;
                let o = pair_ends(&pos, &a_seq, &sections[y].cycle, true, &untwisted)?;
                let b_seq = if (r.cost <= o.cost * (1. + 1e-9)) != p.reverse {
                    rev
                } else {
                    sections[y].cycle.clone()
                };
                let pairing = pair_ends(&pos, &a_seq, &b_seq, true, p)?;
                (b_seq, pairing)
            }
            Facing::Own | Facing::Forced => {
                let mut b_seq = if facing == Facing::Own {
                    sections[y].own.clone()
                } else {
                    as_a[y].clone().unwrap_or_else(|| sections[y].cycle.clone())
                };
                if p.reverse && facing == Facing::Own {
                    b_seq.reverse();
                }
                let pairing = pair_ends(&pos, &a_seq, &b_seq, true, p)?;
                (b_seq, pairing)
            }
        };
        as_b[y] = Some(b_seq.clone());
        plans.push(Plan {
            a: x,
            b: y,
            a_seq,
            b_seq,
            columns: pairing.columns,
        });
    }
    Ok(plans)
}

/// An end tangent shorter than this counts as zero, in the mesh's own units
/// and before Tension (BZT-03).
const NO_DIRECTION: f64 = 1e-10;
/// Two sections' normals closer to parallel than this (the sine of the
/// angle between them) face the same way or opposite ways.
const SAME_FACING: f64 = 1e-9;

fn at_an_angle(a: &Section, b: &Section) -> bool {
    a.normal.cross(b.normal).length() > SAME_FACING
}

/// [`derivatives`], but a column with no tangent at either end or at both
/// runs straight (BZT-01, BZT-02).
fn curved(d: DVec3, u: DVec3, v: DVec3) -> (DVec3, DVec3) {
    let (m0, m1) = derivatives(d, u, v);
    if m0.length().min(m1.length()) < NO_DIRECTION {
        (d, d)
    } else {
        (m0, m1)
    }
}

/// End tangents for the column from `av` (on section `a`) to `bv` (on `b`).
fn column_tangents(
    m: &Mesh,
    a: &Section,
    b: &Section,
    av: u32,
    bv: u32,
    mode: BridgeMode,
) -> Result<(DVec3, DVec3)> {
    let d = m.vertices[bv as usize] - m.vertices[av as usize];
    Ok(match mode {
        BridgeMode::Linear => (d, d),
        // Two sections in one plane (two holes in a wall) give no column a
        // tangent; arc out of the first along its normal and into the
        // second instead. Sections at an angle run straight there (BZT-01).
        BridgeMode::Curve
            if !at_an_angle(a, b)
                && d.dot(a.normal).abs() <= 1e-9 * d.length()
                && d.dot(b.normal).abs() <= 1e-9 * d.length() =>
        {
            (a.normal * d.length(), -b.normal * d.length())
        }
        BridgeMode::Curve => curved(d, a.normal, b.normal),
        BridgeMode::Smooth => {
            let u = departure(m, a, av, d)?;
            let v = departure(m, b, bv, d)?;
            curved(d, u, v)
        }
    })
}

/// A point of an inner ring: its own, or (a falloff weight of 0 on one side)
/// one of the outlines' points.
pub(crate) enum RingPoint {
    New(DVec3),
    At(u32),
}

/// Add one bridge's inner rings to `out` (ring by ring, each in column
/// order) and return its columns of points.
fn span_grid(
    source: &Mesh,
    out: &mut Mesh,
    sections: &[Section],
    plan: &Plan,
    p: &BridgeParameters,
    weights: Option<&[f64]>,
) -> Result<Vec<Vec<u32>>> {
    let rows = p.segments.max(1) as usize;
    let (a, b) = (&sections[plan.a], &sections[plan.b]);
    let mut grid = Vec::with_capacity(plan.columns.len());
    let mut inner = Vec::with_capacity(plan.columns.len());
    for &(i, j) in &plan.columns {
        let (av, bv) = (plan.a_seq[i], plan.b_seq[j]);
        let tangents = column_tangents(source, a, b, av, bv, p.mode)?;
        let (x, y) = (source.vertices[av as usize], source.vertices[bv as usize]);
        let ring: Vec<RingPoint> = (1..rows)
            .map(|k| {
                let even = k as f64 / rows as f64;
                Ok(
                    match bridge_falloff::ring_fraction(even, (av, bv), weights) {
                        t if t <= 0. => RingPoint::At(av),
                        t if t >= 1. => RingPoint::At(bv),
                        t => RingPoint::New(hermite_point(x, y, tangents, p.tension, t)?),
                    },
                )
            })
            .collect::<Result<_>>()?;
        inner.push(ring);
        grid.push(vec![av]);
    }
    for k in 0..rows - 1 {
        for (column, ring) in grid.iter_mut().zip(&inner) {
            column.push(match ring[k] {
                RingPoint::At(end) => end,
                RingPoint::New(point) => {
                    out.vertices.push(point);
                    out.vertices.len() as u32 - 1
                }
            });
        }
    }
    for (column, &(_, j)) in grid.iter_mut().zip(&plan.columns) {
        column.push(plan.b_seq[j]);
    }
    Ok(grid)
}

/// Refuse a chain that would pass the implementation budgets.
fn check_budget(source: &Mesh, plans: &[Plan], p: &BridgeParameters) -> Result<()> {
    let rows = p.segments.max(1) as usize;
    let columns: usize = plans.iter().map(|q| q.columns.len()).sum();
    let polygons = columns.saturating_mul(rows);
    let points = columns.saturating_mul(rows - 1);
    if source.vertices.len().saturating_add(points) > crate::MAX_MESH_ELEMENTS
        || source.faces.len().saturating_add(polygons) > crate::MAX_MESH_ELEMENTS
    {
        return Err(format!(
            "Bridge would pass the mesh size limit of {} elements",
            crate::polygon_subdivide::group_thousands(crate::MAX_MESH_ELEMENTS as u64)
        ));
    }
    let map_count = source.uv_maps.len()
        + source.attributes.uv_records.len()
        + source.attributes.corner_normals.len()
        + source.attributes.corner_weights.len()
        + source.attributes.corner_colors.len()
        + source.attributes.typed_maps.len();
    if polygons.saturating_mul(4).saturating_mul(map_count) > MAX_CORNER_MAP_SLOTS {
        return Err(format!(
            "Bridge implementation budget: {} generated corner-map slots",
            crate::polygon_subdivide::group_thousands(MAX_CORNER_MAP_SLOTS as u64)
        ));
    }
    Ok(())
}

fn edge_uses_of(m: &Mesh) -> EdgeUses {
    let mut edges: EdgeUses = BTreeMap::new();
    for (fi, f) in m.faces.iter().enumerate() {
        for i in 0..f.vertices.len() {
            let a = f.vertices[i];
            let b = f.vertices[(i + 1) % f.vertices.len()];
            edges.entry(edge_key(a, b)).or_default().push((fi, a, b));
        }
    }
    edges
}

pub fn bridge_geometry(
    source: &Mesh,
    selected: &[u32],
    p: BridgeParameters,
) -> Result<BridgeResult> {
    bridge_geometry_weighted(source, selected, p, None)
}

/// [`bridge_geometry`] under a falloff: `weights` has each point's weight,
/// and the rings crowd towards the lower one (FET-10).
pub(crate) fn bridge_geometry_weighted(
    source: &Mesh,
    selected: &[u32],
    p: BridgeParameters,
    weights: Option<&[f64]>,
) -> Result<BridgeResult> {
    source.validate()?;
    if selected.iter().any(|&i| i as usize >= source.faces.len()) {
        return Err("Bridge selection names a missing polygon".into());
    }
    if !p.tension.is_finite() || p.twist == i32::MIN {
        return Err("Bridge requires finite Tension and normalized Twist".into());
    }
    // CM-07: a selected curve becomes one end of the bridge.
    if selected.len() >= 2 && !source.curves_in(selected).is_empty() {
        return bridge_curve::bridge_face_to_curve(source, selected, p);
    }
    let edges = edge_uses_of(source);
    // Nothing selected, or a single polygon: nothing happens, no message
    // (bridge-2026-11-05, BR18/BR19).
    if selected.len() < 2 {
        return Ok(BridgeResult {
            mesh: source.clone(),
            selected: selected.to_vec(),
        });
    }
    let groups = clusters(source, selected, &edges);
    if groups.len() < 2 {
        // BR2-07: the reference stays silent; Operandi says why (UIC rule
        // for refusals).
        return Err(
            "Bridge needs two separate selections (polygons or clusters that share no edge)".into(),
        );
    }
    let sections: Vec<Section> = groups
        .iter()
        .map(|g| section(source, g, &edges))
        .collect::<Result<_>>()?;
    let plans = plan_spans(source, &sections, &p)?;
    check_budget(source, &plans, &p)?;
    // Remove Polygons takes every selected polygon, even an odd last
    // section that Continuous off leaves unbridged (BRP-ms3-continuous-off
    // measures it gone, though the spec's text says it stays; Q-BR2-02).
    let removed: BTreeSet<usize> = if p.remove {
        sections
            .iter()
            .flat_map(|s| s.faces.iter().copied())
            .collect()
    } else {
        BTreeSet::new()
    };
    let mut out = source.clone();
    out.faces.clear();
    let mut donors = Vec::new();
    let mut ownership = Vec::new();
    let mut may_be_flat = Vec::new();
    let mut remap = vec![None; source.faces.len()];
    for (fi, f) in source.faces.iter().enumerate() {
        if removed.contains(&fi) {
            continue;
        }
        remap[fi] = Some(out.faces.len() as u32);
        out.faces.push(f.clone());
        donors.push(Some(fi));
        ownership.push(fi);
    }
    for plan in &plans {
        let grid = span_grid(source, &mut out, &sections, plan, &p, weights)?;
        let donor = sections[plan.a].donor;
        let angled = at_an_angle(&sections[plan.a], &sections[plan.b]);
        for corners in span_corners(&grid, true) {
            // Rings on an outline (weight 0) leave nothing between them.
            if corners.len() < 3 {
                continue;
            }
            let mut f = source.faces[donor].clone();
            f.vertices = corners.iter().map(|&(c, k)| grid[c][k]).collect();
            if p.flip {
                f.vertices.reverse();
            }
            f.uv = None;
            if angled {
                may_be_flat.push(out.faces.len());
            }
            out.faces.push(f);
            donors.push(None);
            ownership.push(donor);
        }
    }
    carry_attributes(source, &mut out, &donors, &ownership, &remap);
    let kind = bridged_kind(source, selected.iter().map(|&f| f as usize));
    let first_new = donors.iter().flatten().count();
    set_new_kind(&mut out, first_new, kind);
    mark_flat_as_a_line(&mut out, &may_be_flat);
    out.validate()?;
    Ok(BridgeResult {
        mesh: out,
        selected: if p.remove {
            vec![]
        } else {
            selected.iter().filter_map(|&f| remap[f as usize]).collect()
        },
    })
}

/// Two straight columns on one line have polygons without any width between
/// them, which the reference keeps between sections at an angle
/// (`b6-3-curve-both`): mark those among `faces` as meant. Between sections
/// in one plane it isn't measured (BMO-Q04) and stays refused.
fn mark_flat_as_a_line(out: &mut Mesh, faces: &[usize]) {
    for &f in faces {
        if out.normal(f) == DVec3::ZERO {
            out.attributes.degenerate_faces.insert(f as u32);
        }
    }
}

/// What a bridge's new polygons are (Jason, 2026-12-26): subdivision
/// (either kind) when every polygon in `ends`, the ones being joined, is
/// that same kind; plain polygons when they aren't or are mixed. Lines and
/// curves among the ends have no say.
pub(crate) fn bridged_kind(
    mesh: &Mesh,
    ends: impl IntoIterator<Item = usize>,
) -> PolygonRepresentation {
    use PolygonRepresentation::{CatmullClark, Face, Subdivs};
    let mut kinds = ends.into_iter().filter(|&f| !mesh.is_polyline(f)).map(|f| {
        mesh.attributes
            .representations
            .get(f)
            .copied()
            .unwrap_or_default()
    });
    match kinds.next() {
        Some(first @ (Subdivs | CatmullClark)) if kinds.all(|k| k == first) => first,
        _ => Face,
    }
}

/// Make every polygon of `out` from index `first_new` on a `kind`. A mesh
/// with no kinds stored is all plain polygons, and so is its bridge.
pub(crate) fn set_new_kind(out: &mut Mesh, first_new: usize, kind: PolygonRepresentation) {
    for r in out.attributes.representations.iter_mut().skip(first_new) {
        *r = kind;
    }
}

/// Corner maps, polygon sets and per-polygon records for `out`, whose
/// faces came from `donors` (None for new ones; `ownership` names the
/// polygon whose records a face takes) and `remap` (old → new index).
pub(crate) fn carry_attributes(
    source: &Mesh,
    out: &mut Mesh,
    donors: &[Option<usize>],
    ownership: &[usize],
    remap: &[Option<u32>],
) {
    let attr = &source.attributes;
    remap_corners(&mut out.uv_maps, donors, &out.faces);
    let at = &mut out.attributes;
    remap_corners(&mut at.uv_records, donors, &out.faces);
    remap_corners(&mut at.corner_normals, donors, &out.faces);
    remap_corners(&mut at.corner_weights, donors, &out.faces);
    remap_corners(&mut at.corner_colors, donors, &out.faces);
    for m in at.typed_maps.values_mut() {
        if !m.corners.is_empty() {
            let old = m.corners.clone();
            m.corners = donors
                .iter()
                .zip(&out.faces)
                .map(|(d, f)| {
                    d.map(|i| old[i].clone())
                        .unwrap_or_else(|| vec![None; f.vertices.len()])
                })
                .collect();
        }
    }
    for set in at.polygon_sets.values_mut() {
        *set = set.iter().filter_map(|&f| remap[f as usize]).collect();
    }
    at.degenerate_faces = attr
        .degenerate_faces
        .iter()
        .filter_map(|&f| remap[f as usize])
        .collect();
    if !attr.representations.is_empty() {
        at.representations = ownership.iter().map(|&i| attr.representations[i]).collect();
    }
    if !attr.smoothing_labels.is_empty() {
        at.smoothing_labels = ownership
            .iter()
            .map(|&i| attr.smoothing_labels[i].clone())
            .collect();
    }
    // R05 explicitly permits retained caps/Flip/Reverse to produce exceptional
    // boundary incidences, and a chain with Remove off gives the middle
    // sections' edges three polygons (BRP-remove0-ms3). Reuse the versioned
    // exact-incidence integrity ledger (historically named
    // extrude_edge_uses), never a global validation bypass.
    at.extrude_edge_uses = exceptional_uses(&out.faces);
}

/// Edges used by more than two polygons, or twice the same way.
pub(crate) fn exceptional_uses(faces: &[Face]) -> BTreeMap<String, Vec<[u32; 3]>> {
    let mut uses: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for (fi, f) in faces.iter().enumerate() {
        for i in 0..f.vertices.len() {
            let x = f.vertices[i];
            let y = f.vertices[(i + 1) % f.vertices.len()];
            uses.entry(edge_key(x, y))
                .or_default()
                .push([fi as u32, x, y]);
        }
    }
    uses.into_iter()
        .filter(|(_, u)| u.len() > 2 || (u.len() == 2 && u[0][1..] == u[1][1..]))
        .map(|((x, y), u)| (format!("{x}:{y}"), u))
        .collect()
}

/// Bridge's last-used values (preset_store.rs).
pub enum BridgePreset {}
impl crate::PresetKey for BridgePreset {
    const NAME: &str = "BridgePreset";
    type Value = BridgeParameters;
}
