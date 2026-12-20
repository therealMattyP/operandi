//! MeshCarry step 4: the edge commands' `rebuild` (and so Polygon
//! Subdivide, Triangulate and every tool built on it) now runs on the
//! shared helper, `mesh_carry::rebuilt`. The functions as they were before
//! (main b6f950445, `edges/edge_commands.rs`) are kept below word for word,
//! renamed `old_*`, and random meshes and family trees must come out
//! equal, refusals included. Polygon Subdivide's own check reuses
//! `old_rebuild`.
use crate::edges::edge_commands::{rebuild, rebuild_with_face_uv};
use crate::geometry::mesh_carry::test_meshes::{Random, damage, valid_mesh};
use crate::geometry::mesh_carry::{CornerBlend, OutFace};
use crate::topology::edge_key;
use crate::{Face, Mesh, Result};
use glam::{DVec2, DVec3};
use std::collections::BTreeSet;

/// Random meshes each check runs on.
const ROUNDS: u64 = 400;

/// Strip from `mesh`, now and then, the data that makes a rebuild refuse
/// (legacy per-polygon UVs, corner maps with values), so most rounds reach
/// the carrying itself. `keep_percent` of rounds keep each kind.
pub(crate) fn mostly_rebuildable(r: &mut Random, mesh: &mut Mesh, keep_percent: u64) {
    if !r.chance(keep_percent) {
        for f in mesh.faces.iter_mut() {
            f.uv = None;
        }
    }
    if !r.chance(keep_percent) {
        let a = &mut mesh.attributes;
        a.corner_weights.clear();
        a.corner_colors.clear();
        a.corner_normals.clear();
        a.normal_map_order.clear();
        for m in a.typed_maps.values_mut() {
            m.corners.clear();
        }
    }
}

/// A random family tree over `mesh`: copies of polygons, pieces of them
/// with donor, blended and bare corners, a few new points (some duplicates
/// of old ones), now and then a number past the end.
fn random_tree(r: &mut Random, mesh: &Mesh) -> (Vec<DVec3>, Vec<OutFace>, Vec<(u32, u32)>) {
    let old_points = mesh.vertices.len() as u32;
    let added = r.below(4) as u32;
    let mut vertices = mesh.vertices.clone();
    vertices.extend((0..added).map(|i| DVec3::new(i as f64, 0.5, r.unit())));
    let points = old_points + added;
    let mut copies = Vec::new();
    for new in old_points..points {
        if r.chance(60) {
            copies.push((new, r.below(old_points as usize + 1) as u32));
        }
    }
    let mut faces = Vec::new();
    for f in 0..mesh.faces.len() {
        let n = mesh.faces[f].vertices.len();
        let point = |r: &mut Random| r.below(points as usize) as u32;
        match r.below(5) {
            0 => {}
            1 | 2 => {
                let vs = mesh.faces[f].vertices.clone();
                faces.push(OutFace::copy(mesh, f, vs));
            }
            _ => {
                let corners = n + r.below(2);
                let bare = r.chance(10);
                let blended = r.chance(80);
                let mut face = OutFace {
                    template: f,
                    vertices: (0..corners).map(|_| point(r)).collect(),
                    donors: Vec::new(),
                    blends: Vec::new(),
                };
                for c in 0..corners {
                    let donor = r.chance(50) || (bare && r.chance(50));
                    // Now and then a donor in another polygon, or past one.
                    let source = if r.chance(10) {
                        r.below(mesh.faces.len() + 1)
                    } else {
                        f
                    };
                    face.donors
                        .push(donor.then(|| (source, (c + r.below(2)) % (n + 1))));
                    if blended {
                        let blend: CornerBlend = vec![((f, c % n), 0.25), ((f, (c + 1) % n), 0.75)];
                        face.blends.push((!donor && !bare).then_some(blend));
                    }
                }
                faces.push(face);
            }
        }
    }
    if faces.len() > 1 && r.chance(30) {
        faces.swap(0, 1);
    }
    (vertices, faces, copies)
}

/// The same family tree again (the type is not `Clone`: tools build it
/// once).
fn twin(faces: &[OutFace]) -> Vec<OutFace> {
    faces
        .iter()
        .map(|f| OutFace {
            template: f.template,
            vertices: f.vertices.clone(),
            donors: f.donors.clone(),
            blends: f.blends.clone(),
        })
        .collect()
}

/// Legacy UVs a tool might hand in: on every other template.
fn legacy(f: &OutFace) -> Option<Vec<DVec2>> {
    f.template.is_multiple_of(2).then(|| {
        f.vertices
            .iter()
            .map(|&v| DVec2::new(v as f64, 0.5))
            .collect()
    })
}

#[test]
fn rebuild_matches_the_old_code() {
    let mut built = 0;
    for round in 0..ROUNDS {
        let mut r = Random(round ^ 0x4eb1);
        let mut mesh = valid_mesh(&mut r);
        if r.chance(10) {
            damage(&mut r, &mut mesh);
        }
        mostly_rebuildable(&mut r, &mut mesh, 25);
        let (vertices, faces, copies) = random_tree(&mut r, &mesh);
        let with_uv = r.chance(30);
        let run = |old: bool, faces: Vec<OutFace>| {
            let vertices = vertices.clone();
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match (old, with_uv) {
                (true, false) => old_rebuild(&mesh, vertices, faces, &copies, "Test"),
                (false, false) => rebuild(&mesh, vertices, faces, &copies, "Test"),
                (true, true) => {
                    old_rebuild_with_face_uv(&mesh, vertices, faces, &copies, "Test", legacy)
                }
                (false, true) => {
                    rebuild_with_face_uv(&mesh, vertices, faces, &copies, "Test", legacy)
                }
            }))
            .map_err(|_| "panicked")
        };
        let old = run(true, twin(&faces));
        let new = run(false, faces);
        built += usize::from(matches!(old, Ok(Ok(_))));
        assert_eq!(old, new, "round {round}");
    }
    // Most rounds must reach the carrying to test anything.
    assert!(
        built > ROUNDS as usize / 3,
        "only {built} rounds rebuilt a mesh"
    );
}

// The functions as they were before this change, for comparison only.

/// Provisional UV rule for new corners (Jason, 2026-11-01): within one
/// source polygon, blend the UVs of the corners the new point was cut
/// between. Staying inside one polygon keeps UV seams intact. Absent if any
/// blended source corner has no UV.
fn old_blend_uv(rows: &[Vec<Option<DVec2>>], blend: &CornerBlend) -> Option<DVec2> {
    blend.iter().try_fold(DVec2::ZERO, |sum, &((f, c), w)| {
        Some(sum + *rows.get(f)?.get(c)?.as_ref()? * w)
    })
}

/// UV rows for `faces`: donors copy, blends interpolate, other new corners
/// are refused when the map has any UVs (as `old_remap_rows`).
fn old_remap_uv_rows(
    rows: &[Vec<Option<DVec2>>],
    faces: &[OutFace],
    what: &str,
) -> Result<Vec<Vec<Option<DVec2>>>> {
    let assigned = rows.iter().flatten().any(Option::is_some);
    let mut out = Vec::with_capacity(faces.len());
    for f in faces {
        let mut row = Vec::with_capacity(f.donors.len());
        for (c, donor) in f.donors.iter().enumerate() {
            match (donor, f.blends.get(c).and_then(Option::as_ref)) {
                (Some((sf, sc)), _) => {
                    row.push(rows.get(*sf).and_then(|r| r.get(*sc)).cloned().flatten())
                }
                (None, Some(blend)) => row.push(old_blend_uv(rows, blend)),
                (None, None) if assigned => {
                    return Err(format!(
                        "{what} cannot yet interpolate UVs or corner maps for new points; nothing changed"
                    ));
                }
                (None, None) => row.push(None),
            }
        }
        out.push(row);
    }
    Ok(out)
}

/// UV record ids for `faces`: donors copy; a blended corner with a UV gets a
/// fresh id of its own (records only say which corners share a UV).
fn old_remap_record_rows(
    rows: &[Vec<Option<u32>>],
    uvs: &[Vec<Option<DVec2>>],
    faces: &[OutFace],
    what: &str,
) -> Result<Vec<Vec<Option<u32>>>> {
    let mut next = rows
        .iter()
        .flatten()
        .flatten()
        .max()
        .map_or(0, |m| u64::from(*m) + 1);
    let assigned = rows.iter().flatten().any(Option::is_some);
    let mut out = Vec::with_capacity(faces.len());
    for (fi, f) in faces.iter().enumerate() {
        let mut row = Vec::with_capacity(f.donors.len());
        for (c, donor) in f.donors.iter().enumerate() {
            match (donor, f.blends.get(c).and_then(Option::as_ref)) {
                (Some((sf, sc)), _) => {
                    row.push(rows.get(*sf).and_then(|r| r.get(*sc)).cloned().flatten())
                }
                (None, Some(_)) => row.push(if uvs[fi][c].is_some() {
                    let id = u32::try_from(next)
                        .map_err(|_| format!("{what} exhausted UV record ids"))?;
                    next += 1;
                    Some(id)
                } else {
                    None
                }),
                (None, None) if assigned => {
                    return Err(format!(
                        "{what} cannot yet interpolate UVs or corner maps for new points; nothing changed"
                    ));
                }
                (None, None) => row.push(None),
            }
        }
        out.push(row);
    }
    Ok(out)
}
fn old_remap_rows<T: Clone>(
    rows: &[Vec<Option<T>>],
    faces: &[OutFace],
    what: &str,
) -> Result<Vec<Vec<Option<T>>>> {
    let assigned = rows.iter().flatten().any(Option::is_some);
    let mut out = Vec::with_capacity(faces.len());
    for f in faces {
        let mut row = Vec::with_capacity(f.donors.len());
        for donor in &f.donors {
            match donor {
                Some((sf, sc)) => {
                    row.push(rows.get(*sf).and_then(|r| r.get(*sc)).cloned().flatten())
                }
                None if assigned => {
                    return Err(format!(
                        "{what} cannot yet interpolate UVs or corner maps for new points; nothing changed"
                    ));
                }
                None => row.push(None),
            }
        }
        out.push(row);
    }
    Ok(out)
}

/// Build the output mesh from `vertices` and `faces`, carrying per-polygon
/// tags/attributes from templates and corner data from donors. `copies`
/// lists `(new point, source point)` duplicates whose point records follow.
pub(crate) fn old_rebuild(
    source: &Mesh,
    vertices: Vec<DVec3>,
    faces: Vec<OutFace>,
    copies: &[(u32, u32)],
    what: &str,
) -> Result<Mesh> {
    if source.faces.iter().any(|f| f.uv.is_some()) {
        return Err(format!(
            "{what} cannot yet remap legacy per-polygon UVs; nothing changed"
        ));
    }
    old_rebuild_with_face_uv(source, vertices, faces, copies, what, |_| None)
}

/// As `rebuild`, with the caller supplying legacy UVs for each output face.
fn old_rebuild_with_face_uv(
    source: &Mesh,
    vertices: Vec<DVec3>,
    faces: Vec<OutFace>,
    copies: &[(u32, u32)],
    what: &str,
    legacy_uv: impl Fn(&OutFace) -> Option<Vec<DVec2>>,
) -> Result<Mesh> {
    let mut out = source.clone();
    out.vertices = vertices;
    let at = &source.attributes;
    for (name, rows) in &source.uv_maps {
        out.uv_maps
            .insert(name.clone(), old_remap_uv_rows(rows, &faces, what)?);
    }
    let o = &mut out.attributes;
    for (name, rows) in &at.uv_records {
        let uvs = out
            .uv_maps
            .get(name)
            .ok_or("UV record map has no coordinate map")?;
        o.uv_records.insert(
            name.clone(),
            old_remap_record_rows(rows, uvs, &faces, what)?,
        );
    }
    for (name, rows) in &at.corner_weights {
        o.corner_weights
            .insert(name.clone(), old_remap_rows(rows, &faces, what)?);
    }
    for (name, rows) in &at.corner_colors {
        o.corner_colors
            .insert(name.clone(), old_remap_rows(rows, &faces, what)?);
    }
    for (name, rows) in &at.corner_normals {
        let rows = old_remap_rows(&crate::normal_rows_to_options(rows), &faces, what)?;
        o.corner_normals
            .insert(name.clone(), crate::normal_rows_from_options(rows));
    }
    for (name, map) in &at.typed_maps {
        if !map.corners.is_empty() {
            let corners = old_remap_rows(&map.corners, &faces, what)?;
            o.typed_maps.get_mut(name).unwrap().corners = corners;
        }
    }
    if !at.smoothing_labels.is_empty() {
        o.smoothing_labels = faces
            .iter()
            .map(|f| at.smoothing_labels[f.template].clone())
            .collect();
    }
    if !at.representations.is_empty() {
        o.representations = faces
            .iter()
            .map(|f| at.representations[f.template])
            .collect();
    }
    let follow = |set: &BTreeSet<u32>| -> BTreeSet<u32> {
        faces
            .iter()
            .enumerate()
            .filter(|(_, f)| set.contains(&(f.template as u32)))
            .map(|(i, _)| i as u32)
            .collect()
    };
    for set in o.polygon_sets.values_mut() {
        *set = follow(set);
    }
    // Zero-area polygons flagged on purpose (Inset 0, a Spin's in-between
    // state) follow their polygon; the flag is dropped below once the
    // polygon has area again.
    o.degenerate_faces = follow(&at.degenerate_faces);
    for &(new, old) in copies {
        for set in o.vertex_sets.values_mut() {
            if set.contains(&old) {
                set.insert(new);
            }
        }
        for m in o.point_uvs.values_mut() {
            if let Some(&v) = m.get(&old) {
                m.insert(new, v);
            }
        }
        for m in o.relative_morphs.values_mut() {
            if let Some(&v) = m.get(&old) {
                m.insert(new, v);
            }
        }
        for m in o.point_weights.values_mut() {
            if let Some(&v) = m.get(&old) {
                m.insert(new, v);
            }
        }
        for m in o.point_colors.values_mut() {
            if let Some(&v) = m.get(&old) {
                m.insert(new, v);
            }
        }
        for m in o.typed_maps.values_mut() {
            if let Some(v) = m.points.get(&old).cloned() {
                m.points.insert(new, v);
            }
        }
    }
    out.faces = faces
        .into_iter()
        .map(|f| Face {
            uv: legacy_uv(&f),
            vertices: f.vertices,
            ..source.faces[f.template].clone()
        })
        .collect();
    let flagged = std::mem::take(&mut out.attributes.degenerate_faces);
    out.attributes.degenerate_faces = flagged
        .into_iter()
        .filter(|&f| out.normal(f as usize) == DVec3::ZERO)
        .collect();
    let edges: BTreeSet<(u32, u32)> = out.edges().into_iter().collect();
    out.attributes
        .creases
        .retain(|c| edges.contains(&edge_key(c.a, c.b)));
    Ok(out)
}
