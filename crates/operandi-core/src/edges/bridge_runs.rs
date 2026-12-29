//! ME-T04 Bridge for edge selections, with bridge-parity-2026-12-02
//! (BR2-06): selected border runs (or loops) are bridged in the order they
//! were selected, as one chain like polygon sections, and runs of
//! different lengths fan out at the shorter one.
//!
//! The bridge always runs against both borders' corner order, so its
//! polygons face the same way as the polygons it joins and the surface
//! stays one consistently wound piece. That leaves nothing for Reverse
//! Direction or Flip Polygons to change (either would give an invalid,
//! inside-out join), and Remove Polygons has nothing to remove, so all
//! three are ignored here and greyed in the panel (BRI-Q08, provisional).
//! When two sides face opposite ways the only valid bridge would cross
//! itself, so it is refused with a reason instead.
use crate::bridge::{
    Facing, bridged_kind, chain_spans, derivatives, hermite_point, pair_ends, set_new_kind,
    span_corners,
};
use crate::edge_commands::{CornerBlend, OutFace, corner_among, edge_uses, finish, rebuild};
use crate::topology::edge_key;
use crate::{BridgeMode, BridgeParameters, Mesh, Result};
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};

/// Most Segments an edge bridge takes.
const MAX_SEGMENTS: u32 = 256;
/// A side whose polygons lead towards the other side by less than this
/// (the cosine) leaves straight across instead.
const MIN_LEAD: f64 = 0.1;

/// One selected border run for Bridge: its points in its border polygons'
/// corner order, whether it closes into a loop, and per span the border
/// polygon it borrows tags and UVs from.
struct EdgeRun {
    points: Vec<u32>,
    closed: bool,
    faces: Vec<usize>,
    /// Where the run's first edge comes in the selection (runs are bridged
    /// in this order, BR2-06).
    picked: usize,
    /// The run lies on lines (curves, two-point polygons), not on polygon
    /// borders: it has no side to face, so the bridge takes whichever way
    /// round doesn't cross and leaves straight across (#1475, BRI-Q1475,
    /// provisional).
    line: bool,
}

/// Every selectable edge's border polygons, as `edge_uses` gives them,
/// plus the edges of lines (polylines) that no polygon uses, each in its
/// line's own point order, so lines can be bridged too (#1475).
fn bridge_uses(mesh: &Mesh) -> (crate::edge_commands::EdgeUses, BTreeSet<(u32, u32)>) {
    let mut uses = edge_uses(mesh);
    let mut lines = BTreeSet::new();
    for (fi, f) in mesh.faces.iter().enumerate() {
        if !mesh.is_polyline(fi) || f.vertices.len() < 2 {
            continue;
        }
        let closed = matches!(
            mesh.attributes.representations.get(fi),
            Some(crate::PolygonRepresentation::Polyline { closed: true, .. })
        );
        let n = f.vertices.len();
        let spans = if closed && n > 2 { n } else { n - 1 };
        for i in 0..spans {
            let (x, y) = (f.vertices[i], f.vertices[(i + 1) % n]);
            let key = edge_key(x, y);
            if let std::collections::btree_map::Entry::Vacant(slot) = uses.entry(key) {
                slot.insert(vec![(fi, x, y)]);
                lines.insert(key);
            }
        }
    }
    (uses, lines)
}

/// Split selected border edges into simple runs (paths or loops), each in
/// its border polygons' corner order, in the order they were selected.
/// Edges inside the surface are refused: they already have polygons on
/// both sides, so a bridge there would give an edge three polygons
/// (BRP-e-same-surface: the reference does that; known difference).
fn edge_runs(mesh: &Mesh, edges: &[(u32, u32)]) -> Result<Vec<EdgeRun>> {
    let (uses, lines) = bridge_uses(mesh);
    let mut picked: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    for (k, &(a, b)) in edges.iter().enumerate() {
        picked.entry(edge_key(a, b)).or_insert(k);
    }
    let mut next: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for &(a, b) in picked.keys() {
        match uses.get(&(a, b)).map(Vec::len) {
            Some(1) => {}
            Some(_) => {
                return Err(
                    "Bridge needs border edges (one polygon each); edges inside the surface already have polygons on both sides"
                        .into(),
                );
            }
            None => return Err("Bridge needs edges of the mesh's polygons or lines".into()),
        }
        next.entry(a).or_default().push(b);
        next.entry(b).or_default().push(a);
    }
    if next.values().any(|n| n.len() > 2) {
        return Err("Bridge needs simple edge runs (no point joins three selected edges)".into());
    }
    let mut seen = BTreeSet::new();
    let ends: Vec<u32> = next
        .iter()
        .filter(|(_, n)| n.len() == 1)
        .map(|(&v, _)| v)
        .chain(next.keys().copied())
        .collect();
    let mut runs = Vec::new();
    for start in ends {
        if !seen.insert(start) {
            continue;
        }
        let mut points = vec![start];
        let (mut prev, mut v) = (u32::MAX, start);
        let mut closed = false;
        while let Some(&w) = next[&v].iter().find(|&&w| w != prev) {
            if w == start {
                closed = points.len() > 2;
                break;
            }
            if !seen.insert(w) {
                break;
            }
            points.push(w);
            (prev, v) = (v, w);
        }
        // Turn the run to its border polygons' corner order (the mesh is
        // consistently wound, so every span agrees with the first).
        let n = points.len();
        let spans = if closed { n } else { n - 1 };
        if uses[&edge_key(points[0], points[1])][0].1 != points[0] {
            points.reverse();
            if closed {
                // Keep the same starting point after turning the loop.
                points.rotate_right(1);
            }
        }
        let faces = (0..spans)
            .map(|i| uses[&edge_key(points[i], points[(i + 1) % n])][0].0)
            .collect();
        let picked = (0..spans)
            .map(|i| picked[&edge_key(points[i], points[(i + 1) % n])])
            .min()
            .unwrap_or(usize::MAX);
        let line = (0..spans).all(|i| lines.contains(&edge_key(points[i], points[(i + 1) % n])));
        runs.push(EdgeRun {
            points,
            closed,
            faces,
            picked,
            line,
        });
    }
    runs.sort_by_key(|r| r.picked);
    Ok(runs)
}

/// The direction a bridge leaves `run` at chain position `i`: in the plane
/// of the run's polygon(s) at that point, across the edge, turned towards
/// `d` (the bridge's way across). Falls back to `d` itself.
fn edge_departure(mesh: &Mesh, run: &EdgeRun, i: usize, d: DVec3) -> DVec3 {
    if run.line {
        return d.normalize_or_zero();
    }
    let n = run.points.len();
    let spans = run.faces.len();
    // The one or two spans that meet at point i.
    let adjacent: Vec<usize> = if run.closed {
        vec![(i + n - 1) % n, i]
    } else {
        [i.checked_sub(1), (i < spans).then_some(i)]
            .into_iter()
            .flatten()
            .collect()
    };
    let mut sum = DVec3::ZERO;
    for s in adjacent {
        let (x, y) = (run.points[s], run.points[(s + 1) % n]);
        let edge = mesh.vertices[y as usize] - mesh.vertices[x as usize];
        let mut u = mesh.normal(run.faces[s]).cross(edge).normalize_or_zero();
        if u.dot(d) < 0. {
            u = -u;
        }
        sum += u;
    }
    if sum.length() < 1e-12 {
        d.normalize_or_zero()
    } else {
        sum.normalize()
    }
}

/// One planned bridge between two runs: their points in bridge order and
/// which joins which.
struct Plan {
    a: usize,
    b: usize,
    a_seq: Vec<u32>,
    b_seq: Vec<u32>,
    columns: Vec<(usize, usize)>,
}

/// Directions and pairings of every bridge of the chain. A run starts in
/// its corner order and each run it bridges to is taken against its own
/// (so the bridge faces like its polygons); a run bridged twice is run
/// round the same way both times as seen from the bridges, so they meet
/// edge to edge (BRP-e-three-runs).
fn plan_spans(mesh: &Mesh, runs: &[EdgeRun], p: &BridgeParameters) -> Result<Vec<Plan>> {
    let pos = |v: u32| mesh.vertices[v as usize];
    let mut as_b: Vec<Option<Vec<u32>>> = vec![None; runs.len()];
    let mut as_a: Vec<Option<Vec<u32>>> = vec![None; runs.len()];
    let mut plans = Vec::new();
    for (x, y, facing) in chain_spans(runs.len(), p) {
        let (ra, rb) = (&runs[x], &runs[y]);
        if ra.closed != rb.closed {
            return Err(
                "Bridge needs edge runs that are all open or all closed loops (not a mix)".into(),
            );
        }
        let mut a_seq = as_b[x].clone().unwrap_or_else(|| ra.points.clone());
        let along = rb.points.clone();
        let against: Vec<u32> = along.iter().rev().copied().collect();
        let b_seq = if facing == Facing::Forced {
            as_a[y].clone().unwrap_or(against)
        } else {
            // "Along" is never built between polygon borders (it can't be
            // wound validly); it is only measured, to catch sides that
            // face opposite ways.
            let untwisted = BridgeParameters { twist: 0, ..*p };
            let ag = pair_ends(&pos, &a_seq, &against, ra.closed, &untwisted)?;
            let al = pair_ends(&pos, &a_seq, &along, ra.closed, &untwisted)?;
            let crosses = al.cost < ag.cost * (1. - 1e-6);
            if !crosses {
                against
            } else if rb.line {
                // A line faces no way: take it the way round that doesn't
                // cross (#1475).
                along
            } else if ra.line && as_b[x].is_none() && as_a[x].is_none() {
                a_seq.reverse();
                against
            } else {
                return Err(
                    "Bridge would cross itself: the two sides' polygons face opposite ways. Flip one side's polygons, then bridge"
                        .into(),
                );
            }
        };
        as_a[x].get_or_insert_with(|| a_seq.clone());
        let pairing = pair_ends(&pos, &a_seq, &b_seq, ra.closed, p)?;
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

/// Position of each point in its run.
fn run_index(run: &EdgeRun) -> BTreeMap<u32, usize> {
    run.points
        .iter()
        .enumerate()
        .map(|(k, &v)| (v, k))
        .collect()
}

/// End tangents for every column of `plan`. Curve leaves each run in one
/// shared direction (its points' average departure); Smooth leaves each
/// point in its own (provisional, BRI-Q07).
fn plan_tangents(
    mesh: &Mesh,
    runs: &[EdgeRun],
    plan: &Plan,
    mode: BridgeMode,
) -> Vec<(DVec3, DVec3)> {
    let p_of = |v: u32| mesh.vertices[v as usize];
    let (ra, rb) = (&runs[plan.a], &runs[plan.b]);
    let (ia, ib) = (run_index(ra), run_index(rb));
    let mut departures = Vec::with_capacity(plan.columns.len());
    let (mut curve_a, mut curve_b) = (DVec3::ZERO, DVec3::ZERO);
    for &(i, j) in &plan.columns {
        let (from, to) = (plan.a_seq[i], plan.b_seq[j]);
        let d = p_of(to) - p_of(from);
        let pair = (
            edge_departure(mesh, ra, ia[&from], d),
            edge_departure(mesh, rb, ib[&to], d),
        );
        curve_a += pair.0;
        curve_b += pair.1;
        departures.push(pair);
    }
    // Departures that cancel out (round a loop) give no shared direction.
    let n = plan.columns.len();
    let average = |sum: DVec3| {
        if sum.length() > 1e-9 * n as f64 {
            sum.normalize()
        } else {
            DVec3::ZERO
        }
    };
    let (curve_a, curve_b) = (average(curve_a), average(curve_b));
    plan.columns
        .iter()
        .zip(&departures)
        .map(|(&(i, j), &own)| {
            let d = p_of(plan.b_seq[j]) - p_of(plan.a_seq[i]);
            if mode == BridgeMode::Linear {
                return (d, d);
            }
            let (u, v) = if mode == BridgeMode::Curve {
                let flip = |u: DVec3| if u.dot(d) < 0. { -u } else { u };
                (flip(curve_a), flip(curve_b))
            } else {
                own
            };
            // A side whose polygons don't lead towards the other side (a
            // lid's rim, say, seen from straight below) leaves straight
            // across instead of bulging sideways.
            let across = d.normalize_or_zero();
            let lead = |w: DVec3| if w.dot(across) < MIN_LEAD { across } else { w };
            derivatives(d, lead(u), lead(v))
        })
        .collect()
}

/// One bridge's columns of points (inner points appended to `vertices`,
/// ring by ring) and, per point, its provisional UV blend (SQ-UV-01: each
/// column blends from its A point's UV to its B point's UV, each taken from
/// that run's own polygons).
type Grid = (Vec<Vec<u32>>, Vec<Vec<Option<CornerBlend>>>);

fn plan_grid(
    mesh: &Mesh,
    runs: &[EdgeRun],
    plan: &Plan,
    p: &BridgeParameters,
    vertices: &mut Vec<DVec3>,
) -> Result<Grid> {
    let rows = p.segments.max(1) as usize;
    let (ra, rb) = (&runs[plan.a], &runs[plan.b]);
    let tangents = plan_tangents(mesh, runs, plan, p.mode);
    let mut grid = Vec::with_capacity(plan.columns.len());
    let mut uv_grid = Vec::with_capacity(plan.columns.len());
    let mut inner = Vec::with_capacity(plan.columns.len());
    for (&(i, j), &t) in plan.columns.iter().zip(&tangents) {
        let (from, to) = (plan.a_seq[i], plan.b_seq[j]);
        let (x, y) = (mesh.vertices[from as usize], mesh.vertices[to as usize]);
        let ring: Vec<DVec3> = (1..rows)
            .map(|r| hermite_point(x, y, t, p.tension, r as f64 / rows as f64))
            .collect::<Result<_>>()?;
        inner.push(ring);
        let ua = corner_among(mesh, &ra.faces, from, mesh.normal(ra.faces[0]));
        let ub = corner_among(mesh, &rb.faces, to, mesh.normal(rb.faces[0]));
        let mut uv_column = vec![ua.map(|c| vec![(c, 1.)])];
        for r in 1..rows {
            let t = r as f64 / rows as f64;
            uv_column.push(ua.zip(ub).map(|(c0, c1)| vec![(c0, 1. - t), (c1, t)]));
        }
        uv_column.push(ub.map(|c| vec![(c, 1.)]));
        uv_grid.push(uv_column);
        grid.push(vec![from]);
    }
    for r in 0..rows - 1 {
        for (column, ring) in grid.iter_mut().zip(&inner) {
            let id = u32::try_from(vertices.len()).map_err(|_| "Mesh point budget exceeded")?;
            vertices.push(ring[r]);
            column.push(id);
        }
    }
    for (column, &(_, j)) in grid.iter_mut().zip(&plan.columns) {
        column.push(plan.b_seq[j]);
    }
    Ok((grid, uv_grid))
}

/// Whether line element `fi` closes into a loop.
fn line_closed(mesh: &Mesh, fi: usize) -> bool {
    matches!(
        mesh.attributes.representations.get(fi),
        Some(crate::PolygonRepresentation::Polyline { closed: true, .. })
    )
}

/// BRL-01/06: with Remove Polygons on, the lines a bridge joins are
/// deleted, but only lines whose every edge is selected (bridging part of a
/// line leaves it). Polygon borders keep their polygons.
fn removed_lines(
    mesh: &Mesh,
    runs: &[EdgeRun],
    edges: &[(u32, u32)],
    p: &BridgeParameters,
) -> BTreeSet<usize> {
    if !p.remove {
        return BTreeSet::new();
    }
    let picked: BTreeSet<(u32, u32)> = edges.iter().map(|&(x, y)| edge_key(x, y)).collect();
    runs.iter()
        .filter(|r| r.line)
        .flat_map(|r| r.faces.iter().copied())
        .filter(|&fi| {
            let v = &mesh.faces[fi].vertices;
            let n = v.len();
            let spans = if line_closed(mesh, fi) && n > 2 {
                n
            } else {
                n - 1
            };
            (0..spans).all(|i| picked.contains(&edge_key(v[i], v[(i + 1) % n])))
        })
        .collect()
}

/// The way a bridge between two lines faces (#1475). Open lines: each
/// polygon runs a, a_next, b(a_next), b(a), with A (the line picked first)
/// in its own point order (BRL-03); `span_corners` winds the other way, so
/// they turn round. Lines that close into loops: the band faces away from
/// the loops' middle (BRL-08, BRL-10; BRL-Q2 open for loops that don't
/// share an axis). Flip Polygons turns every one round (BRL-04). Bridges
/// touching a polygon border keep that border's facing.
fn orient_line_bridge(
    mesh: &Mesh,
    runs: &[EdgeRun],
    plan: &Plan,
    vertices: &[DVec3],
    new: &mut [OutFace],
    flip: bool,
) {
    let (ra, rb) = (&runs[plan.a], &runs[plan.b]);
    if !(ra.line && rb.line) {
        return;
    }
    let sources: BTreeSet<usize> = ra.faces.iter().chain(&rb.faces).copied().collect();
    let mut turn = if sources.iter().any(|&fi| line_closed(mesh, fi)) {
        let points: BTreeSet<u32> = sources
            .iter()
            .flat_map(|&fi| mesh.faces[fi].vertices.iter().copied())
            .collect();
        let middle = points
            .iter()
            .map(|&v| mesh.vertices[v as usize])
            .sum::<DVec3>()
            / points.len().max(1) as f64;
        let outward: f64 = new
            .iter()
            .map(|f| {
                let corners: Vec<DVec3> =
                    f.vertices.iter().map(|&v| vertices[v as usize]).collect();
                let centre = corners.iter().sum::<DVec3>() / corners.len().max(1) as f64;
                newell(&corners).dot(centre - middle)
            })
            .sum();
        outward < 0.
    } else {
        true
    };
    turn ^= flip;
    if turn {
        for f in new {
            f.vertices.reverse();
            f.donors.reverse();
            f.blends.reverse();
        }
    }
}

/// A polygon's area-weighted normal (Newell's method).
fn newell(corners: &[DVec3]) -> DVec3 {
    let n = corners.len();
    (0..n)
        .map(|i| corners[i].cross(corners[(i + 1) % n]))
        .sum::<DVec3>()
}

/// The A run's polygon a bridge polygon starting at point `v` takes its
/// tags from: the run's span from that point (its last span at the end).
fn template_face(run: &EdgeRun, v: u32) -> usize {
    let k = run.points.iter().position(|&x| x == v).unwrap_or(0);
    run.faces[k.min(run.faces.len() - 1)]
}

/// ME-T04 / BR2-06 Bridge for edge selections: join the selected border
/// runs (or loops), in selection order, by `segments` rows of polygons (0
/// behaves like 1). Mode, Tension, Twist (loops), Continuous and Close
/// apply as in polygon mode. Returns the mesh and the selected edges, which
/// stay the source edges (bridge-2026-11-05, BR16/BR17).
pub(crate) fn bridge_edge_runs(
    mesh: &Mesh,
    edges: &[(u32, u32)],
    p: BridgeParameters,
) -> Result<(Mesh, Vec<(u32, u32)>)> {
    mesh.validate()?;
    if p.segments > MAX_SEGMENTS {
        return Err(format!(
            "Bridge Segments must be 0–{MAX_SEGMENTS} for edge bridges"
        ));
    }
    if !p.tension.is_finite() || p.twist == i32::MIN {
        return Err("Bridge requires finite Tension and normalized Twist".into());
    }
    let runs = edge_runs(mesh, edges)?;
    if runs.len() < 2 {
        // BR2-07: the reference stays silent; Operandi says why.
        return Err("Bridge needs two separate selected edge runs".into());
    }
    let plans = plan_spans(mesh, &runs, &p)?;
    let mut vertices = mesh.vertices.clone();
    let removed = removed_lines(mesh, &runs, edges, &p);
    let mut faces: Vec<OutFace> = (0..mesh.faces.len())
        .filter(|f| !removed.contains(f))
        .map(|f| OutFace::copy(mesh, f, mesh.faces[f].vertices.clone()))
        .collect();
    let kept = faces.len();
    for plan in &plans {
        let (grid, uv_grid) = plan_grid(mesh, &runs, plan, &p, &mut vertices)?;
        let ra = &runs[plan.a];
        let first = faces.len();
        for corners in span_corners(&grid, ra.closed) {
            let template = template_face(ra, grid[corners[0].0][0]);
            faces.push(OutFace {
                template,
                vertices: corners.iter().map(|&(c, k)| grid[c][k]).collect(),
                donors: vec![None; corners.len()],
                blends: corners
                    .iter()
                    .map(|&(c, k)| uv_grid[c][k].clone())
                    .collect(),
            });
        }
        orient_line_bridge(mesh, &runs, plan, &vertices, &mut faces[first..], p.flip);
    }
    let mut out = rebuild(mesh, vertices, faces, &[], "Bridge")?;
    // The bridge is subdivision only when all the polygons it joins are. One
    // from a line (#1475) copies the line's tags, never its being a line.
    let kind = bridged_kind(mesh, runs.iter().flat_map(|r| r.faces.iter().copied()));
    set_new_kind(&mut out, kept, kind);
    // A run bridged twice (the middle of a chain) gives its edges three
    // polygons, as the reference does (BRP-e-three-runs); record them in
    // the exact-incidence ledger.
    // Lines (#1475) aren't polygons and use no edges, as `Mesh::validate`
    // counts them.
    out.attributes.extrude_edge_uses = out.edge_uses();
    Ok((
        finish(out, "Bridge")?,
        edges.iter().map(|&(x, y)| edge_key(x, y)).collect(),
    ))
}
