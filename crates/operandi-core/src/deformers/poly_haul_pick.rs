//! Poly Haul on the element under the pointer (#1932; measured by hand
//! 2026-12-22, MOUSE-RESULTS PH, PH2 and PH3): only that element changes,
//! whatever is selected.
//!
//! * Offset: the polygon moves along its normal. A side whose neighbour
//!   stands square to it stretches; any other side gets a new wall.
//! * Extrude: the same with a wall on every side.
//! * Bevel: a polygon is inset; an edge is bevelled (`poly_haul_modes.rs`);
//!   a point becomes a polygon, its new points selected.
//! * Scale: a polygon about its centre, an edge about its middle.
//! * Remove: a polygon goes; an edge or point goes and the polygons round it
//!   join.
//! * Tear: an edge of one polygon comes loose.
//! * Slide: an edge slides on its neighbours' lines, no further than their
//!   far points, and nothing is merged there. The reference moved it only
//!   one way; why isn't known, so it goes both ways here (Q-PH-1932B).
use super::poly_haul_modes::{HaulAmount, HaulOutcome, HaulTarget, PolyHaulMode, keep};
use crate::{ExtrudeMode, ExtrudeUvs, Mesh, Result};
use glam::DVec3;
use std::collections::BTreeSet;

/// How near square two polygons must be (the cosine between their normals).
const SQUARE: f64 = 1e-3;

/// The haul of a picked element, or `None` where the mode's older rule in
/// `poly_haul_modes.rs` applies.
pub(super) fn picked_geometry(
    source: &Mesh,
    selected: &[u32],
    mode: PolyHaulMode,
    target: HaulTarget,
    amount: HaulAmount,
) -> Option<Result<HaulOutcome>> {
    use PolyHaulMode as M;
    if let Err(error) = check(source, target) {
        return Some(Err(error));
    }
    Some(match (mode, target) {
        // No inset yet: a ring of polygons without area helps nobody.
        (M::Bevel, target) if target != HaulTarget::None && amount.inset <= 0. => {
            Ok(keep(source.clone()))
        }
        (M::Offset, HaulTarget::Polygon(f)) => offset(source, selected, f, amount.offset),
        (M::Extrude, HaulTarget::Polygon(f)) => {
            extrude(source, f, amount.offset).map(|(mesh, _)| hauled(source, selected, f, mesh))
        }
        (M::Bevel, HaulTarget::Polygon(f)) => {
            crate::inset_geometry(source, &[f], amount.inset).map(|r| keep(r.mesh))
        }
        (M::Bevel, HaulTarget::Point { point, .. }) => bevel_point(source, point, amount.inset),
        (M::Scale, HaulTarget::Polygon(f)) => super::poly_haul_modes::poly_haul_mode_geometry(
            source,
            &[f],
            mode,
            HaulTarget::None,
            amount,
        ),
        (M::Scale, HaulTarget::Edge(a, b)) => scale_edge(source, a, b, amount.scale),
        (M::Remove, target) if target != HaulTarget::None => remove(source, selected, target),
        (M::Tear, HaulTarget::Edge(a, b)) => tear_edge(source, a, b, amount.vector),
        (M::Slide, HaulTarget::Edge(a, b)) => slide_edge(source, a, b, amount.vector),
        _ => return None,
    })
}

/// The picked element must still be there.
fn check(source: &Mesh, target: HaulTarget) -> Result<()> {
    let point = |v: u32| (v as usize) < source.vertices.len();
    let ok = match target {
        HaulTarget::None => true,
        HaulTarget::Edge(a, b) => point(a) && point(b),
        HaulTarget::Point { point: v, polygon } => {
            point(v) && (polygon as usize) < source.faces.len()
        }
        HaulTarget::Polygon(f) => (f as usize) < source.faces.len(),
    };
    if !ok {
        return Err("Poly Haul: that element no longer exists".into());
    }
    match target {
        HaulTarget::Polygon(f) if source.is_polyline(f as usize) => {
            Err("Poly Haul supports surface polygons only".into())
        }
        _ => Ok(()),
    }
}

/// `mesh` after polygon `f` was hauled up: a selected `f` clears the
/// selection, otherwise it stays (PH2 4 and 5).
fn hauled(source: &Mesh, selected: &[u32], f: u32, mesh: Mesh) -> HaulOutcome {
    let faces = if selected.contains(&f) {
        Vec::new()
    } else {
        still_there(source, selected, &mesh)
    };
    HaulOutcome {
        faces: Some(faces),
        ..keep(mesh)
    }
}

/// The `selected` polygons of `source` that are in `after` with the same
/// corners in the same places.
fn still_there(source: &Mesh, selected: &[u32], after: &Mesh) -> Vec<u32> {
    if selected.is_empty() {
        return Vec::new();
    }
    let ring = |mesh: &Mesh, f: usize| -> Vec<[u64; 3]> {
        mesh.faces[f]
            .vertices
            .iter()
            .map(|&v| mesh.vertices[v as usize].to_array().map(f64::to_bits))
            .collect()
    };
    let places: std::collections::HashMap<_, _> = (0..after.faces.len())
        .map(|f| (ring(after, f), f as u32))
        .collect();
    selected
        .iter()
        .filter_map(|&f| places.get(&ring(source, f as usize)).copied())
        .collect()
}

fn normal(source: &Mesh, f: u32) -> Result<DVec3> {
    source
        .normal(f as usize)
        .try_normalize()
        .ok_or_else(|| "Poly Haul: that polygon has no area".into())
}

/// `f` moved along its normal with a wall on every side, and its new slot.
fn extrude(source: &Mesh, f: u32, distance: f64) -> Result<(Mesh, u32)> {
    if !distance.is_finite() {
        return Err("Poly Haul Offset must be finite".into());
    }
    if distance == 0. {
        return Ok((source.clone(), f));
    }
    let r = crate::extrude_geometry(
        source,
        &[f],
        normal(source, f)? * distance,
        1,
        ExtrudeMode::Auto,
        ExtrudeUvs::default(),
        None,
        None,
    )?;
    let cap = r.caps.first().copied().unwrap_or(f);
    Ok((r.mesh, cap))
}

fn offset(source: &Mesh, selected: &[u32], f: u32, distance: f64) -> Result<HaulOutcome> {
    let up = normal(source, f)?;
    // The sides that stretch, and whether every side has a neighbour.
    let ring = &source.faces[f as usize].vertices;
    let mut stretch = Vec::new();
    let mut surrounded = true;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        let lean = (0..source.faces.len())
            .filter(|&g| g != f as usize && !source.is_polyline(g))
            .find(|&g| has_edge(&source.faces[g].vertices, a, b))
            .map(|g| source.normal(g).normalize_or_zero().dot(up));
        match lean {
            Some(d) if d.abs() <= SQUARE => stretch.push((a, b)),
            Some(_) => {}
            None => surrounded = false,
        }
    }
    // Not measured, so the older stretch stays: a polygon on an open rim,
    // and pushing in one with both kinds of side (Q-PH-1932A).
    let mixed = !stretch.is_empty() && stretch.len() < ring.len();
    if !surrounded || stretch.len() == ring.len() || (mixed && distance < 0.) {
        let mesh = crate::poly_haul_geometry(source, &[f], distance)?;
        return Ok(HaulOutcome {
            faces: selected.contains(&f).then(Vec::new),
            ..keep(mesh)
        });
    }
    let (mut mesh, _) = extrude(source, f, distance)?;
    if distance != 0. && !stretch.is_empty() {
        // A wall in line with its neighbour is that neighbour, stretched.
        mesh = crate::edge_delete_geometry(&mesh, &stretch)?;
    }
    Ok(hauled(source, selected, f, mesh))
}

fn has_edge(ring: &[u32], a: u32, b: u32) -> bool {
    (0..ring.len()).any(|i| {
        let (x, y) = (ring[i], ring[(i + 1) % ring.len()]);
        (x, y) == (a, b) || (x, y) == (b, a)
    })
}

fn bevel_point(source: &Mesh, point: u32, inset: f64) -> Result<HaulOutcome> {
    let (mesh, points) = crate::vertex_bevel_geometry(source, &[point], inset)?;
    Ok(HaulOutcome {
        points: Some(points),
        ..keep(mesh)
    })
}

fn scale_edge(source: &Mesh, a: u32, b: u32, scale: f64) -> Result<HaulOutcome> {
    if !scale.is_finite() {
        return Err("Poly Haul Scale must be finite".into());
    }
    let mut out = source.clone();
    let middle = (source.vertices[a as usize] + source.vertices[b as usize]) / 2.;
    for v in [a, b] {
        let p = &mut out.vertices[v as usize];
        *p = middle + (*p - middle) * scale;
    }
    out.validate()?;
    Ok(keep(out))
}

fn remove(source: &Mesh, selected: &[u32], target: HaulTarget) -> Result<HaulOutcome> {
    let mesh = match target {
        HaulTarget::Polygon(f) => {
            let mut out = source.clone();
            out.remove_faces(&[f as usize].into_iter().collect())?;
            out.validate()?;
            out
        }
        HaulTarget::Edge(a, b) => crate::edge_delete_geometry(source, &[(a, b)])?,
        HaulTarget::Point { point, .. } => {
            let round: Vec<_> = source
                .edges()
                .into_iter()
                .filter(|&(a, b)| a == point || b == point)
                .collect();
            crate::edge_delete_geometry(source, &round)?
        }
        HaulTarget::None => return Err("Poly Haul: click what to remove".into()),
    };
    let faces = still_there(source, selected, &mesh);
    Ok(HaulOutcome {
        faces: Some(faces),
        ..keep(mesh)
    })
}

fn tear_edge(source: &Mesh, a: u32, b: u32, vector: DVec3) -> Result<HaulOutcome> {
    let polygon = (0..source.faces.len())
        .filter(|&f| !source.is_polyline(f))
        .find(|&f| {
            let ring = &source.faces[f].vertices;
            (0..ring.len()).any(|i| (ring[i], ring[(i + 1) % ring.len()]) == (a, b))
        })
        .ok_or("Poly Haul: that edge is on no polygon")?;
    let points: BTreeSet<u32> = [a, b].into();
    let points: Vec<u32> = points.into_iter().collect();
    let (mesh, _) = crate::vertex_tear_geometry(source, &points, &[polygon as u32], vector)?;
    Ok(keep(mesh))
}

fn slide_edge(source: &Mesh, a: u32, b: u32, vector: DVec3) -> Result<HaulOutcome> {
    if !vector.is_finite() {
        return Err("Poly Haul Slide must be finite".into());
    }
    let at = |v: u32| source.vertices[v as usize];
    // How far each end may go on each neighbouring polygon: its side there.
    let sides = source
        .faces
        .iter()
        .enumerate()
        .filter(|(f, _)| !source.is_polyline(*f))
        .filter_map(|(_, face)| {
            let ring = &face.vertices;
            let n = ring.len();
            let i = (0..n).find(|&i| {
                let (x, y) = (ring[i], ring[(i + 1) % n]);
                (x, y) == (a, b) || (x, y) == (b, a)
            })?;
            let (from, to) = (ring[i], ring[(i + 1) % n]);
            Some([
                (from, at(ring[(i + n - 1) % n]) - at(from)),
                (to, at(ring[(i + 2) % n]) - at(to)),
            ])
        });
    let reach = |line: DVec3| line.normalize_or_zero().dot(vector);
    let best = sides
        .max_by(|x, y| {
            let score = |s: &[(u32, DVec3); 2]| s.iter().map(|&(_, line)| reach(line)).sum::<f64>();
            score(x).total_cmp(&score(y))
        })
        .ok_or("Poly Haul: that edge is on no polygon")?;
    let mut out = source.clone();
    for (v, line) in best {
        out.vertices[v as usize] += line.normalize_or_zero() * reach(line).clamp(0., line.length());
    }
    for f in 0..out.faces.len() {
        if !out.is_polyline(f) && out.normal(f) == DVec3::ZERO {
            out.attributes.degenerate_faces.insert(f as u32);
        }
    }
    out.validate()?;
    Ok(keep(out))
}
