//! Extrude on a curve (#1868, CM-05, CM-13): the curve is replaced by a
//! strip of quads. The curve is sampled along its smooth shape
//! (`curve_tool_samples::extrude_samples`; a Line keeps its own points),
//! each sample is copied by the extrude offset, one row per Extrude
//! Segment, and the curve polygon is removed.
//!
//! Our own choices, not measured: points used only by the removed curve
//! are removed with it (a sample on one of them reuses it first); with no
//! offset the curve stays as it was; a closed curve is refused (CM-Q8).
//! The new quads take the curve's material and part and have no UVs.
use crate::curve_tool_samples::extrude_samples;
use crate::*;
use glam::DVec3;
use std::collections::BTreeSet;

/// Relative distance under which a sample sits on one of the curve's points.
const SAME_POINT: f64 = 1e-9;

/// Extrude's result on curves.
#[derive(Clone, Debug, PartialEq)]
pub struct CurveRibbon {
    pub mesh: Mesh,
    /// Each old polygon's index in `mesh` (None: a curve swept away).
    pub faces: Vec<Option<u32>>,
    /// The new strips' quads.
    pub strips: Vec<u32>,
}

/// Refuses curves Extrude can't sweep: closed ones (not measured, CM-Q8).
pub fn check_ribbon_curves(mesh: &Mesh, curves: &[u32]) -> Result<()> {
    for &c in curves {
        match mesh.attributes.representations.get(c as usize) {
            Some(PolygonRepresentation::Polyline { closed: false, .. }) => {}
            Some(PolygonRepresentation::Polyline { closed: true, .. }) => {
                return Err("Extrude can't sweep a closed curve yet. Nothing changed".into());
            }
            _ => return Err("Extrude sweeps curves only".into()),
        }
    }
    Ok(())
}

/// CM-05: sweeps each curve of `curves` by `offset` in `sides` rows.
pub fn extrude_curves(
    mesh: &Mesh,
    curves: &[u32],
    offset: DVec3,
    sides: u32,
) -> Result<CurveRibbon> {
    check_ribbon_curves(mesh, curves)?;
    let unchanged = || CurveRibbon {
        mesh: mesh.clone(),
        faces: (0..mesh.faces.len() as u32).map(Some).collect(),
        strips: Vec::new(),
    };
    if curves.is_empty() || offset == DVec3::ZERO || !offset.is_finite() {
        return Ok(unchanged());
    }
    let rows = sides.max(1) as usize;
    let swept: BTreeSet<usize> = curves.iter().map(|&c| c as usize).collect();
    let mut out = mesh.clone();
    let mut strips: Vec<(usize, Vec<u32>)> = Vec::new();
    for &c in &swept {
        let base = bottom_row(mesh, c, &mut out);
        if base.len() < 2 {
            continue;
        }
        let mut grid = vec![base.clone()];
        for k in 1..=rows {
            let lift = offset * (k as f64 / rows as f64);
            grid.push(
                base.iter()
                    .map(|&v| {
                        out.vertices.push(out.vertices[v as usize] + lift);
                        (out.vertices.len() - 1) as u32
                    })
                    .collect(),
            );
        }
        for k in 0..rows {
            for i in 0..base.len() - 1 {
                let (a, b) = (&grid[k], &grid[k + 1]);
                strips.push((c, vec![a[i], a[i + 1], b[i + 1], b[i]]));
            }
        }
    }
    let gone: BTreeSet<usize> = strips.iter().map(|(c, _)| *c).collect();
    out.faces.clear();
    let (mut donors, mut ownership) = (Vec::new(), Vec::new());
    let mut faces = vec![None; mesh.faces.len()];
    for (fi, f) in mesh.faces.iter().enumerate() {
        if !gone.contains(&fi) {
            faces[fi] = Some(out.faces.len() as u32);
            out.faces.push(f.clone());
            donors.push(Some(fi));
            ownership.push(fi);
        }
    }
    let first = out.faces.len() as u32;
    for (c, vertices) in &strips {
        let mut f = mesh.faces[*c].clone();
        f.vertices = vertices.clone();
        f.uv = None;
        out.faces.push(f);
        donors.push(None);
        ownership.push(*c);
    }
    let remap: Vec<Option<u32>> = faces.clone();
    crate::edges::bridge::carry_attributes(mesh, &mut out, &donors, &ownership, &remap);
    // The strips are faces, not curves (they take only the curve's tags).
    let reps = &mut out.attributes.representations;
    for r in reps.iter_mut().skip(first as usize) {
        *r = PolygonRepresentation::Face;
    }
    let curve_points: BTreeSet<u32> = gone
        .iter()
        .flat_map(|&c| mesh.faces[c].vertices.iter().copied())
        .collect();
    let cleaned = crate::polygons::mesh_cleanup::remove_unreferenced(&out, Some(&curve_points))?;
    cleaned.mesh.validate()?;
    Ok(CurveRibbon {
        mesh: cleaned.mesh,
        faces,
        strips: (first..first + strips.len() as u32).collect(),
    })
}

/// The samples of curve `c` as points of `out`: one of the curve's own
/// points where a sample sits on it, else a new point.
fn bottom_row(mesh: &Mesh, c: usize, out: &mut Mesh) -> Vec<u32> {
    let own = &mesh.faces[c].vertices;
    let points: Vec<DVec3> = own.iter().map(|&v| mesh.vertices[v as usize]).collect();
    let kind = match mesh.attributes.representations.get(c) {
        Some(PolygonRepresentation::Polyline { curve, .. }) => *curve,
        _ => CurveKind::Line,
    };
    let scale = points
        .iter()
        .fold(1f64, |m, p| m.max(p.abs().max_element()));
    extrude_samples(&points, kind)
        .into_iter()
        .map(|q| {
            match own
                .iter()
                .find(|&&v| mesh.vertices[v as usize].distance(q) <= SAME_POINT * scale)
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
