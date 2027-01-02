//! Edge Chamfer on open rim edges: Boundary Extend (ECO-06, measured
//! 2026-12-22).
//!
//! A rim edge has a polygon on one side only, so there is no corner to cut.
//! * On (the default): a flap grows from the rim in its polygon's plane,
//!   away from the polygon. It is Offset high (Mode Width: Offset times
//!   0.7071) in Segments even rows; Square and Sharp make one row. Depth and
//!   Offset in Parallel don't change it (ECO-06c).
//! * Flaps that meet at a rim point share their points there, on the mitre
//!   of the two (ECO-06b). A free end goes straight out from its edge.
//! * Where another chamfer cut the rim short, the flap runs along what is
//!   left of the rim. It is built on the finished chamfer, so lines Mitering
//!   put on the rim carry on through the flap; Mitering adds nothing for the
//!   rim edge itself (EBC-Q-BEX2).
//! * Off: rim edges are left as they are, where the reference cuts small
//!   holes at their corners (EBC-Q-BEX1).
//!
//! The Edge Bevel tool does the same (the maintainer, 2027-01-02: Edge
//! Chamfer's options move there). That is carried over from Edge Chamfer,
//! not measured on Edge Bevel (docs/questions/edge-bevel-open-edges.md).
use crate::edge_bevel::{EdgeBevelMode, EdgeBevelResult, EdgeBevelSettings, EdgeBevelShape};
use crate::topology::edge_key;
use crate::{Face, Mesh, NormalRow, Result};
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{FRAC_1_SQRT_2, SQRT_2};

/// How far off the rim's line a point may be and still lie on it, relative
/// to the edge's length.
const ON_RIM: f64 = 1e-7;

/// Flaps nearer to folding back over each other than this (1 + the cosine
/// between their directions) have no mitre point: both ends stay free.
const FOLDED_BACK: f64 = 1e-9;

/// A selected edge with one polygon, in that polygon's order.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RimEdge {
    face: usize,
    from: u32,
    to: u32,
}

/// The selected edges that belong to exactly one polygon. Edges of
/// polylines aren't rims.
pub(crate) fn rim_edges(mesh: &Mesh, selected: &BTreeSet<(u32, u32)>) -> Vec<RimEdge> {
    let mut touched = vec![false; mesh.vertices.len()];
    for v in selected.iter().flat_map(|&(a, b)| [a, b]) {
        if let Some(t) = touched.get_mut(v as usize) {
            *t = true;
        }
    }
    let mut uses: BTreeMap<(u32, u32), (usize, RimEdge)> = BTreeMap::new();
    for (face, f) in mesh.faces.iter().enumerate() {
        for (from, to) in sides(&f.vertices) {
            if touched[from as usize]
                && touched[to as usize]
                && selected.contains(&edge_key(from, to))
            {
                let use_ = uses
                    .entry(edge_key(from, to))
                    .or_insert((0, RimEdge { face, from, to }));
                use_.0 += 1;
            }
        }
    }
    uses.into_values()
        .filter(|(count, rim)| *count == 1 && !mesh.is_polyline(rim.face))
        .map(|(_, rim)| rim)
        .collect()
}

/// The selected edges that aren't rims.
pub(crate) fn others(selected: &BTreeSet<(u32, u32)>, rims: &[RimEdge]) -> Vec<(u32, u32)> {
    let mut left = selected.clone();
    for rim in rims {
        left.remove(&edge_key(rim.from, rim.to));
    }
    left.into_iter().collect()
}

/// A polygon's directed sides.
fn sides(polygon: &[u32]) -> impl Iterator<Item = (u32, u32)> + '_ {
    let n = polygon.len();
    (0..n).map(move |i| (polygon[i], polygon[(i + 1) % n]))
}

/// What is left of a rim edge on the chamfered mesh (or one piece of it),
/// and the flap to grow there.
struct Piece {
    face: usize,
    from: u32,
    to: u32,
    /// Out of the polygon, in its plane, square to the edge.
    out: DVec3,
    /// The flap's height at `from` and `to`.
    height: [f64; 2],
}

/// `chamfer` is the other selected edges' finished chamfer of `mesh` (or
/// `mesh` itself): adds the flaps of `rims`, unless Boundary Extend is off,
/// and keeps the rim edges that are still whole selected (ECO-06d).
pub(crate) fn extend(
    mut chamfer: EdgeBevelResult,
    mesh: &Mesh,
    rims: &[RimEdge],
    settings: &EdgeBevelSettings,
    weights: Option<&[f64]>,
    what: &str,
) -> Result<EdgeBevelResult> {
    let pieces: Vec<Piece> = rims
        .iter()
        .flat_map(|rim| pieces(&chamfer.mesh, mesh, rim, settings, weights))
        .collect();
    let whole = |p: &&Piece| {
        rims.iter().any(|r| {
            r.face == p.face
                && chamfer.mesh.vertices[p.from as usize] == mesh.vertices[r.from as usize]
                && chamfer.mesh.vertices[p.to as usize] == mesh.vertices[r.to as usize]
        })
    };
    let kept: Vec<_> = pieces.iter().filter(whole).collect();
    let selected = kept.iter().map(|p| edge_key(p.from, p.to));
    chamfer.selected_after.extend(selected);
    chamfer.selected_after.sort_unstable();
    chamfer.selected_after.dedup();
    if settings.options.boundary_extend && settings.width > 0. {
        add_flaps(&mut chamfer.mesh, &pieces, settings)?;
        chamfer
            .mesh
            .validate()
            .map_err(|e| format!("{what} produced an invalid mesh ({e}); nothing changed"))?;
    }
    Ok(chamfer)
}

/// The sides of the rim's polygon that still lie along the rim edge.
fn pieces(
    now: &Mesh,
    before: &Mesh,
    rim: &RimEdge,
    settings: &EdgeBevelSettings,
    weights: Option<&[f64]>,
) -> Vec<Piece> {
    let start = before.vertices[rim.from as usize];
    let along = before.vertices[rim.to as usize] - start;
    let length = along.length();
    let out = along.cross(before.normal(rim.face)).normalize_or_zero();
    // The chamfer keeps the source polygons' slots.
    let Some(polygon) = now.faces.get(rim.face) else {
        return Vec::new();
    };
    if length == 0. || out == DVec3::ZERO {
        return Vec::new();
    }
    let share = |v: u32| {
        let d = now.vertices[v as usize] - start;
        let t = d.dot(along) / (length * length);
        let on = (-ON_RIM..=1. + ON_RIM).contains(&t) && d.distance(along * t) <= length * ON_RIM;
        on.then_some(t)
    };
    let full = match settings.options.mode {
        EdgeBevelMode::Inset => settings.width,
        // As far as the sides of a square edge move (EBC-B3-01).
        EdgeBevelMode::Width if settings.chamfer => settings.width * FRAC_1_SQRT_2,
        EdgeBevelMode::Width => settings.width * SQRT_2,
    };
    // A falloff scales the height as it does a chamfer's width (FAL-T-02).
    let height = |t: f64| {
        weights.map_or(full, |w| {
            let (a, b) = (w[rim.from as usize], w[rim.to as usize]);
            full * (a + (b - a) * t.clamp(0., 1.))
        })
    };
    sides(&polygon.vertices)
        .filter_map(|(from, to)| {
            let (t0, t1) = (share(from)?, share(to)?);
            (t1 - t0 > ON_RIM).then(|| Piece {
                face: rim.face,
                from,
                to,
                out,
                height: [height(t0), height(t1)],
            })
        })
        .collect()
}

/// The piece that follows each piece round the rim, through the polygons at
/// the point they share.
fn followers(mesh: &Mesh, pieces: &[Piece]) -> Vec<Option<usize>> {
    let starts: BTreeMap<(usize, u32), usize> = pieces
        .iter()
        .enumerate()
        .map(|(i, p)| ((p.face, p.from), i))
        .collect();
    let point_faces = mesh.point_faces();
    let next = |piece: &Piece| {
        let (mut face, mut from, v) = (piece.face, piece.from, piece.to);
        let around = point_faces.of(v);
        for _ in 0..around.len() {
            let ring = &mesh.faces[face].vertices;
            let i = sides(ring).position(|side| side == (from, v))?;
            let to = ring[(i + 2) % ring.len()];
            if let Some(&found) = starts.get(&(face, v)).filter(|&&s| pieces[s].to == to) {
                return Some(found);
            }
            face = around.iter().map(|&f| f as usize).find(|&f| {
                f != face
                    && !mesh.is_polyline(f)
                    && sides(&mesh.faces[f].vertices).any(|side| side == (to, v))
            })?;
            from = to;
        }
        None
    };
    pieces.iter().map(next).collect()
}

/// Where a flap end's outer point is, from the rim point: on the mitre with
/// the neighbouring flap (ECO-06b), or straight out.
fn reach(out: DVec3, neighbour: Option<DVec3>, height: f64) -> DVec3 {
    match neighbour {
        Some(other) if 1. + out.dot(other) > FOLDED_BACK => {
            (out + other) / (1. + out.dot(other)) * height
        }
        _ => out * height,
    }
}

/// Grow every piece's flap.
fn add_flaps(mesh: &mut Mesh, pieces: &[Piece], settings: &EdgeBevelSettings) -> Result<()> {
    let options = &settings.options;
    let square = options.shape != EdgeBevelShape::Round;
    let rows = if square { 1 } else { settings.rows };
    let next = followers(mesh, pieces);
    let mut before: Vec<Option<usize>> = vec![None; pieces.len()];
    for (i, n) in next.iter().enumerate() {
        if let Some(n) = n {
            before[*n] = Some(i);
        }
    }
    let folds = |a: usize, b: usize| 1. + pieces[a].out.dot(pieces[b].out) <= FOLDED_BACK;
    let column = |mesh: &mut Mesh, at: u32, shift: DVec3| -> Result<Vec<u32>> {
        // No height here (a falloff's edge): the flap closes on the rim.
        if shift.length() <= f64::EPSILON * settings.width {
            return Ok(vec![at; rows as usize]);
        }
        let from = mesh.vertices[at as usize];
        (1..=rows)
            .map(|k| {
                let id = u32::try_from(mesh.vertices.len())
                    .map_err(|_| "Mesh point budget exceeded".to_string())?;
                mesh.vertices
                    .push(from + shift * (f64::from(k) / f64::from(rows)));
                Ok(id)
            })
            .collect()
    };
    // Each piece's points at its start; a piece's end uses its follower's.
    let mut starts = Vec::with_capacity(pieces.len());
    for (i, p) in pieces.iter().enumerate() {
        let neighbour = before[i].map(|b| pieces[b].out);
        starts.push(column(mesh, p.from, reach(p.out, neighbour, p.height[0]))?);
    }
    for (i, p) in pieces.iter().enumerate() {
        let end = match next[i] {
            Some(n) if !folds(i, n) => starts[n].clone(),
            _ => column(mesh, p.to, p.out * p.height[1])?,
        };
        let (mut a, mut b) = (p.from, p.to);
        for (&c, &d) in starts[i].iter().zip(&end) {
            let mut polygon = vec![b, a, c, d];
            polygon.dedup();
            if polygon.len() > 1 && polygon.first() == polygon.last() {
                polygon.pop();
            }
            if polygon.len() > 2 {
                add_polygon(mesh, polygon, p.face, settings);
            }
            (a, b) = (c, d);
        }
    }
    Ok(())
}

/// Add a flap polygon that copies polygon `like`'s material, part, sets and
/// type. Its corner maps stay unassigned, as Edge Extend's (EBC-Q-BEX3).
fn add_polygon(mesh: &mut Mesh, vertices: Vec<u32>, like: usize, settings: &EdgeBevelSettings) {
    let (corners, index) = (vertices.len(), mesh.faces.len() as u32);
    let mut face = Face {
        vertices,
        uv: None,
        ..mesh.faces[like].clone()
    };
    if settings.options.use_material {
        face.material = settings.options.material.as_str().into();
        face.material_label = Some(settings.options.material.as_str().into());
    }
    mesh.faces.push(face);
    for map in mesh.uv_maps.values_mut() {
        map.push(vec![None; corners]);
    }
    let at = &mut *mesh.attributes;
    if let Some(label) = at.smoothing_labels.get(like).cloned() {
        at.smoothing_labels.push(label);
    }
    if let Some(&kind) = at.representations.get(like) {
        at.representations.push(kind);
    }
    for set in at.polygon_sets.values_mut() {
        if set.contains(&(like as u32)) {
            set.insert(index);
        }
    }
    for map in at.uv_records.values_mut() {
        map.push(vec![None; corners]);
    }
    for map in at.corner_weights.values_mut() {
        map.push(vec![None; corners]);
    }
    for map in at.corner_colors.values_mut() {
        map.push(vec![None; corners]);
    }
    for map in at.corner_normals.values_mut() {
        map.push(NormalRow::absent(corners));
    }
    for map in at.typed_maps.values_mut() {
        if !map.corners.is_empty() {
            map.corners.push(vec![None; corners]);
        }
    }
}
