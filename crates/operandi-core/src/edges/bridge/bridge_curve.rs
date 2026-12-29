//! Bridge between a face and a curve (#1868, CM-07, CM-14, CM-15).
//!
//! Measured: the curve is cut into Steps + 1 equal-length segments (a Line
//! keeps its own points); each curve point joins one face corner, so there
//! is one new face per curve segment and as many quads as the face has
//! edges, the rest triangles; both curve ends join the same corner; with
//! fewer curve segments than face edges there is one face per face edge.
//! The face and the curve are removed and nothing is selected afterwards.
//!
//! **Our own rule, not measured** (Jason, 2026-12-24, CM-Q6): which corner
//! each curve point joins. Points and corners are matched by how far along
//! they are (fraction of the curve's length, fraction of the way round the
//! face), starting and ending at the face's first corner, going round the
//! face in its own winding. The curve runs whichever way gives the shorter
//! joins. Bridge's other settings (Segments, Twist, Mode, Tension) aren't
//! measured with a curve and don't apply.
use super::{
    BridgeParameters, BridgeResult, EdgeUses, bridged_kind, carry_attributes, clusters, section,
    set_new_kind,
};
use crate::curve_tool_samples::{BRIDGE_STEPS, bridge_samples};
use crate::topology::edge_key;
use crate::*;
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};

/// Relative distance under which a sample sits on one of the curve's points.
const SAME_POINT: f64 = 1e-9;

/// Bridge for a selection holding one open curve and one face cluster.
pub(super) fn bridge_face_to_curve(
    source: &Mesh,
    selected: &[u32],
    p: BridgeParameters,
) -> Result<BridgeResult> {
    let (curve, faces) = split_selection(source, selected)?;
    let edges = surface_edge_uses(source);
    let groups = clusters(source, &faces, &edges);
    if groups.len() != 1 {
        return Err(
            "Bridge joins a curve to one face (or one group of connected faces); \
             select one of each. Nothing changed"
                .into(),
        );
    }
    let s = section(source, &groups[0], &edges)?;
    let curve_points: BTreeSet<u32> = source.faces[curve].vertices.iter().copied().collect();
    if s.own.iter().any(|v| curve_points.contains(v)) {
        return Err(
            "Bridge can't join a curve to a face it shares a point with. Nothing changed".into(),
        );
    }
    let mut out = source.clone();
    let samples = curve_samples(source, curve, &mut out);
    let corners = s.own.clone();
    let positions =
        |v: &[u32]| -> Vec<DVec3> { v.iter().map(|&i| out.vertices[i as usize]).collect() };
    let forward = joins(&positions(&corners), &positions(&samples));
    let backward_samples: Vec<u32> = samples.iter().rev().copied().collect();
    let backward = joins(&positions(&corners), &positions(&backward_samples));
    let (samples, plan) = if length(&backward) < length(&forward) {
        (backward_samples, backward)
    } else {
        (samples, forward)
    };
    let removed: BTreeSet<usize> = if p.remove {
        s.faces.iter().copied().chain([curve]).collect()
    } else {
        BTreeSet::new()
    };
    out.faces.clear();
    let (mut donors, mut ownership) = (Vec::new(), Vec::new());
    let mut remap = vec![None; source.faces.len()];
    for (fi, f) in source.faces.iter().enumerate() {
        if !removed.contains(&fi) {
            remap[fi] = Some(out.faces.len() as u32);
            out.faces.push(f.clone());
            donors.push(Some(fi));
            ownership.push(fi);
        }
    }
    for step in &plan.steps {
        let mut f = source.faces[s.donor].clone();
        f.vertices = step.corners(&corners, &samples);
        if p.flip {
            f.vertices.reverse();
        }
        f.uv = None;
        out.faces.push(f);
        donors.push(None);
        ownership.push(s.donor);
    }
    carry_attributes(source, &mut out, &donors, &ownership, &remap);
    let kind = bridged_kind(source, s.faces.iter().copied());
    set_new_kind(&mut out, donors.iter().flatten().count(), kind);
    let mesh = if p.remove {
        crate::polygons::mesh_cleanup::remove_unreferenced(&out, Some(&curve_points))?.mesh
    } else {
        out
    };
    mesh.validate()?;
    Ok(BridgeResult {
        mesh,
        selected: if p.remove {
            vec![]
        } else {
            selected.iter().filter_map(|&f| remap[f as usize]).collect()
        },
    })
}

/// The selected curve and the selected faces. Refuses what isn't measured:
/// two curves, a closed curve (CM-Q8).
fn split_selection(source: &Mesh, selected: &[u32]) -> Result<(usize, Vec<u32>)> {
    let curves = source.curves_in(selected);
    if curves.len() != 1 {
        return Err(
            "Bridge joins one curve to a face; select only one curve. Nothing changed".into(),
        );
    }
    let curve = curves[0] as usize;
    if let Some(PolygonRepresentation::Polyline { closed: true, .. }) =
        source.attributes.representations.get(curve)
    {
        return Err("Bridge can't join a closed curve yet. Nothing changed".into());
    }
    let faces = source.without_curves(selected);
    if faces.is_empty() {
        return Err("Bridge joins a curve to a face; select a face too. Nothing changed".into());
    }
    Ok((curve, faces))
}

/// Edge uses of the mesh's faces only: a curve's points don't make a loop.
fn surface_edge_uses(m: &Mesh) -> EdgeUses {
    let mut edges: EdgeUses = BTreeMap::new();
    for (fi, f) in m.faces.iter().enumerate() {
        if m.is_polyline(fi) {
            continue;
        }
        for i in 0..f.vertices.len() {
            let a = f.vertices[i];
            let b = f.vertices[(i + 1) % f.vertices.len()];
            edges.entry(edge_key(a, b)).or_default().push((fi, a, b));
        }
    }
    edges
}

/// CM-14: the curve's points for Bridge, first to last, as point indices
/// of `out`. A sample on one of the curve's own points uses that point;
/// the rest are new points.
fn curve_samples(source: &Mesh, curve: usize, out: &mut Mesh) -> Vec<u32> {
    let own = &source.faces[curve].vertices;
    let points: Vec<DVec3> = own.iter().map(|&v| source.vertices[v as usize]).collect();
    let kind = match source.attributes.representations.get(curve) {
        Some(PolygonRepresentation::Polyline { curve, .. }) => *curve,
        _ => CurveKind::Line,
    };
    let scale = points
        .iter()
        .fold(1f64, |m, p| m.max(p.abs().max_element()));
    bridge_samples(&points, kind, BRIDGE_STEPS)
        .into_iter()
        .map(|q| {
            match own
                .iter()
                .find(|&&v| source.vertices[v as usize].distance(q) <= SAME_POINT * scale)
            {
                Some(&v) => v,
                None => {
                    out.vertices.push(q);
                    (out.vertices.len() - 1) as u32
                }
            }
        })
        .collect()
}

/// One new face: from face corner `corner` and curve point `sample`, the
/// step advances round the face, along the curve, or both.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Step {
    corner: usize,
    sample: usize,
    round_face: bool,
    along_curve: bool,
}

impl Step {
    /// The face's points, wound like the removed face (so the new faces
    /// meet the face's old neighbours the right way round).
    fn corners(&self, corners: &[u32], samples: &[u32]) -> Vec<u32> {
        let n = corners.len();
        let q = |j: usize| corners[j % n];
        let (j, k) = (self.corner, self.sample);
        match (self.round_face, self.along_curve) {
            (true, true) => vec![q(j), q(j + 1), samples[k + 1], samples[k]],
            (true, false) => vec![q(j), q(j + 1), samples[k]],
            _ => vec![q(j), samples[k + 1], samples[k]],
        }
    }
}

/// The joins between a closed loop of `corners` and an open run of
/// `samples`, and the points each join links.
struct Plan {
    steps: Vec<Step>,
    links: Vec<(DVec3, DVec3)>,
}

fn length(plan: &Plan) -> f64 {
    plan.links.iter().map(|(a, b)| a.distance(*b)).sum()
}

/// How far along each point of a run is (0 at the first, 1 at the last).
fn fractions(points: &[DVec3]) -> Vec<f64> {
    let mut along = vec![0.];
    for w in points.windows(2) {
        along.push(along[along.len() - 1] + w[0].distance(w[1]));
    }
    let total = along[along.len() - 1];
    let n = along.len().max(2) - 1;
    along
        .iter()
        .enumerate()
        .map(|(i, &a)| {
            if total > 0. {
                a / total
            } else {
                i as f64 / n as f64
            }
        })
        .collect()
}

/// For each point of the longer run `long` (fractions), which point of the
/// shorter run `short` it joins: starts at 0, ends at the last, moves by 0
/// or 1 each step, and otherwise the nearest by fraction.
fn match_runs(long: &[f64], short: &[f64]) -> Vec<usize> {
    let (l, s) = (long.len() - 1, short.len() - 1);
    let mut at = vec![0; long.len()];
    for k in 1..=l {
        let nearest = (0..=s)
            .min_by(|&a, &b| {
                (short[a] - long[k])
                    .abs()
                    .total_cmp(&(short[b] - long[k]).abs())
            })
            .unwrap_or(0);
        let low = at[k - 1].max(s.saturating_sub(l - k));
        let high = (at[k - 1] + 1).min(s);
        at[k] = nearest.clamp(low, high.max(low));
    }
    at
}

/// The steps joining a face loop to a curve run (our rule, CM-Q6).
fn joins(corner_points: &[DVec3], sample_points: &[DVec3]) -> Plan {
    let mut loop_points = corner_points.to_vec();
    loop_points.push(corner_points[0]);
    let (face, curve) = (fractions(&loop_points), fractions(sample_points));
    let mut steps = Vec::new();
    let mut links = Vec::new();
    if curve.len() >= face.len() {
        let at = match_runs(&curve, &face);
        for k in 0..curve.len() - 1 {
            steps.push(Step {
                corner: at[k],
                sample: k,
                round_face: at[k + 1] != at[k],
                along_curve: true,
            });
            links.push((loop_points[at[k]], sample_points[k]));
        }
        links.push((
            loop_points[at[at.len() - 1]],
            sample_points[sample_points.len() - 1],
        ));
    } else {
        let at = match_runs(&face, &curve);
        for j in 0..face.len() - 1 {
            steps.push(Step {
                corner: j,
                sample: at[j],
                round_face: true,
                along_curve: at[j + 1] != at[j],
            });
            links.push((loop_points[j], sample_points[at[j]]));
        }
        links.push((loop_points[0], sample_points[sample_points.len() - 1]));
    }
    Plan { steps, links }
}
