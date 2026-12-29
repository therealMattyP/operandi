//! SA-002..008: independent source-face fans. Source corner order is semantic.
//! Results own a complete candidate mesh and source-to-result correspondence;
//! neither scene state nor a viewport is required to evaluate the operation.
use crate::*;
use glam::{DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq)]
pub struct SpikeResult {
    pub mesh: Mesh,
    /// Result face IDs per source face, including unchanged faces.
    pub descendants: Vec<Vec<u32>>,
}

/// Empty `selected` means all polygons of this mesh, never all scene items.
/// Limits are Operandi allocation guards, not reference Strength clamps.
pub fn spike_geometry(source: &Mesh, selected: &[u32], strength: f64) -> Result<SpikeResult> {
    spike_geometry_weighted(source, selected, strength, None)
}

/// A face's falloff weight: the mean of its corners' weights (1 without a
/// falloff).
fn face_weight(source: &Mesh, weights: Option<&[f64]>, f: usize) -> f64 {
    weights.map_or(1., |w| {
        let vs = &source.faces[f].vertices;
        vs.iter().map(|&v| w[v as usize]).sum::<f64>() / vs.len() as f64
    })
}

fn check_source(source: &Mesh, strength: f64) -> Result<()> {
    source.validate()?;
    if source.attributes.has_typed_data() {
        return Err("This tool cannot yet remap typed maps/named sets; source retained".into());
    }
    if !strength.is_finite() {
        return Err("Spike Strength must be finite".into());
    }
    if source.faces.is_empty() {
        return Err("Spike needs one or more polygons".into());
    }
    Ok(())
}

/// The faces to spike: the selection (everything when empty) without the
/// faces whose falloff weight is 0.
fn spiked_faces(source: &Mesh, selected: &[u32], weights: Option<&[f64]>) -> Result<BTreeSet<u32>> {
    let selected: BTreeSet<_> = if selected.is_empty() {
        (0..source.faces.len() as u32).collect()
    } else {
        let unique: BTreeSet<_> = selected.iter().copied().collect();
        if unique.len() != selected.len()
            || unique.iter().any(|&f| f as usize >= source.faces.len())
        {
            return Err("Invalid or duplicate Spike polygon selection".into());
        }
        unique
    };
    Ok(selected
        .into_iter()
        .filter(|&f| face_weight(source, weights, f as usize) > 0.)
        .collect())
}

/// Refuses what Spike can't do with these faces: exceptional boundaries,
/// too much to allocate, and partly assigned maps.
fn check_supported(source: &Mesh, selected: &BTreeSet<u32>) -> Result<()> {
    // Refuse any selected face sharing a vertex with an exceptional boundary.
    // Spike reads selected-face corners only, but this guard also covers adjacent
    // topology rather than relying on selected-face IDs alone.
    let exceptional_vertices: BTreeSet<u32> = source
        .attributes
        .extrude_edge_uses
        .values()
        .flatten()
        .flat_map(|r| [r[1], r[2]])
        .collect();
    if selected.iter().any(|&f| {
        source.faces[f as usize]
            .vertices
            .iter()
            .any(|v| exceptional_vertices.contains(v))
    }) {
        return Err("Spike on an exceptional winding boundary is unsupported".into());
    }
    let corners: usize = selected
        .iter()
        .map(|&f| source.faces[f as usize].vertices.len())
        .sum();
    if corners > 100_000
        || source.vertices.len() + selected.len() > crate::MAX_MESH_ELEMENTS
        || source.faces.len() - selected.len() + corners > crate::MAX_MESH_ELEMENTS
    {
        return Err("Spike exceeds the 100,000 selected-corner or mesh allocation budget".into());
    }
    let maps = 1
        + source.uv_maps.len()
        + source.attributes.uv_records.len()
        + source.attributes.corner_normals.len();
    if corners.saturating_mul(3).saturating_mul(maps) > 8_000_000 {
        return Err("Spike exceeds the 8,000,000 generated corner-attribute budget".into());
    }
    // Sparse non-UV maps have no admitted interpolation law. Refuse before
    // building a candidate instead of silently filling or discarding samples.
    for &fi in selected {
        let f = &source.faces[fi as usize];
        for map in source.attributes.point_weights.values() {
            if !f.vertices.iter().all(|v| map.contains_key(v)) {
                // Spec: SA-Q03
                return Err("Spike can't handle partly assigned weight maps yet".into());
            }
        }
        for map in source.attributes.point_colors.values() {
            if !f.vertices.iter().all(|v| map.contains_key(v)) {
                // Spec: SA-Q03
                return Err("Spike can't handle partly assigned color maps yet".into());
            }
        }
        for map in source.attributes.corner_normals.values() {
            if map[fi as usize].iter().any(|n| n.is_none()) {
                // Spec: SA-Q03
                return Err("Spike can't handle partly assigned normal maps yet".into());
            }
        }
    }
    Ok(())
}

/// The source without its faces and per-face rows, ready to be refilled.
fn without_faces(source: &Mesh) -> Mesh {
    let mut out = source.clone();
    out.faces.clear();
    for map in out.uv_maps.values_mut() {
        map.clear();
    }
    out.attributes.representations.clear();
    out.attributes.smoothing_labels.clear();
    out.attributes.degenerate_faces.clear();
    for map in out.attributes.uv_records.values_mut() {
        map.clear();
    }
    for map in out.attributes.corner_normals.values_mut() {
        map.clear();
    }
    out
}

/// The next free UV record identity of each map.
fn next_uv_records(source: &Mesh) -> Result<BTreeMap<String, u32>> {
    let mut next_records = BTreeMap::new();
    for (name, records) in &source.attributes.uv_records {
        let next = records
            .iter()
            .flatten()
            .flatten()
            .max()
            .copied()
            .map(|id| {
                id.checked_add(1)
                    .ok_or("Spike UV identity budget exhausted")
            })
            .transpose()?
            .unwrap_or(0);
        next_records.insert(name.clone(), next);
    }
    Ok(next_records)
}

/// Adds face `fi`'s apex point (`lift` is strength times the face's falloff
/// weight) with its point data, and returns it.
fn add_apex(source: &Mesh, fi: usize, lift: f64, out: &mut Mesh) -> Result<u32> {
    let face = &source.faces[fi];
    let n = face.vertices.len();
    let p0 = source.vertices[face.vertices[0] as usize];
    let p1 = source.vertices[face.vertices[1] as usize];
    let last = source.vertices[face.vertices[n - 1] as usize];
    let cross = (p1 - p0).cross(last - p0);
    let length = cross.length();
    let normal = if length == 0. {
        DVec3::ZERO
    } else {
        cross / length
    };
    let center = source.center(fi);
    let mean_edge = (0..n)
        .map(|i| {
            source.vertices[face.vertices[i] as usize]
                .distance(source.vertices[face.vertices[(i + 1) % n] as usize])
                / n as f64
        })
        .sum::<f64>();
    // CM-06 (#1868): a curve's tip is the average of its points, with no
    // lift: a curve has no surface to lift it off.
    let point = if length == 0. || source.is_polyline(fi) {
        center
    } else {
        center + normal * (lift * mean_edge)
    };
    if !point.is_finite() || point.abs().max_element() > 1e9 {
        return Err("Spike apex exceeds finite coordinate limits".into());
    }
    let id = out.vertices.len() as u32;
    out.vertices.push(point);
    // The tip gets no value in any morph, relative or absolute: it is a
    // new free point (MRF-47, CASE-65; replaces SA-007's stored zero).

    for (name, map) in &source.attributes.point_weights {
        let value = face.vertices.iter().map(|v| map[v] / n as f64).sum();
        out.attributes
            .point_weights
            .get_mut(name)
            .unwrap()
            .insert(id, value);
    }
    for (name, map) in &source.attributes.point_colors {
        let value = face.vertices.iter().map(|v| map[v] / n as f64).sum();
        out.attributes
            .point_colors
            .get_mut(name)
            .unwrap()
            .insert(id, value);
    }
    Ok(id)
}

/// The UV record identity of face `fi`'s apex corner in each map (none for
/// an unspiked face or a map the face isn't fully assigned in).
fn apex_uv_ids(
    source: &Mesh,
    fi: usize,
    spiked: bool,
    next_records: &mut BTreeMap<String, u32>,
) -> Result<BTreeMap<String, Option<u32>>> {
    source
        .attributes
        .uv_records
        .keys()
        .map(|name| {
            let assigned = source.uv_maps[name][fi].iter().all(Option::is_some);
            let id = if spiked && assigned {
                let next = next_records.get_mut(name).unwrap();
                let id = *next;
                *next = next
                    .checked_add(1)
                    .ok_or("Spike UV identity budget exhausted")?;
                Some(id)
            } else {
                None
            };
            Ok((name.clone(), id))
        })
        .collect()
}

/// Adds face `fi`'s result faces with their corner data: a fan around
/// `apex`, or the face unchanged. A curve fans like a closed polygon, its
/// last point joined back to its first, and every piece stays a curve of
/// the same type (CM-06, #1868).
fn add_faces(
    source: &Mesh,
    fi: usize,
    apex: Option<u32>,
    apex_uv_ids: &BTreeMap<String, Option<u32>>,
    out: &mut Mesh,
    descendants: &mut [Vec<u32>],
) {
    let face = &source.faces[fi];
    let n = face.vertices.len();
    // Compute each apex assignment once per source face, not per triangle.
    let uv_means: BTreeMap<_, _> = source
        .uv_maps
        .iter()
        .map(|(name, map)| {
            (
                name,
                map[fi]
                    .iter()
                    .copied()
                    .collect::<Option<Vec<_>>>()
                    .map(|v| v.into_iter().sum::<DVec2>() / n as f64),
            )
        })
        .collect();
    let normal_means: BTreeMap<_, _> = source
        .attributes
        .corner_normals
        .iter()
        .map(|(name, map)| {
            (
                name,
                map[fi]
                    .normals()
                    .collect::<Option<Vec<_>>>()
                    .map(|v| v.into_iter().sum::<DVec3>() / n as f64),
            )
        })
        .collect();
    let legacy_mean = face
        .uv
        .as_ref()
        .map(|uv| uv.iter().copied().sum::<DVec2>() / n as f64);
    for i in 0..if apex.is_some() { n } else { 1 } {
        let j = (i + 1) % n;
        let mut result = face.clone();
        if let Some(a) = apex {
            result.vertices = vec![face.vertices[i], face.vertices[j], a];
            result.uv = face
                .uv
                .as_ref()
                .map(|uv| vec![uv[i], uv[j], legacy_mean.unwrap()]);
        }
        let id = out.faces.len() as u32;
        descendants[fi].push(id);
        out.faces.push(result);
        if !source.attributes.smoothing_labels.is_empty() {
            out.attributes
                .smoothing_labels
                .push(source.attributes.smoothing_labels[fi].clone());
        }

        if !source.attributes.representations.is_empty() {
            out.attributes
                .representations
                .push(source.attributes.representations[fi]);
        }
        for (name, map) in &source.uv_maps {
            let values = if apex.is_some() {
                vec![map[fi][i], map[fi][j], uv_means[name]]
            } else {
                map[fi].clone()
            };
            out.uv_maps.get_mut(name).unwrap().push(values);
        }
        for (name, map) in &source.attributes.uv_records {
            out.attributes
                .uv_records
                .get_mut(name)
                .unwrap()
                .push(if apex.is_some() {
                    vec![map[fi][i], map[fi][j], apex_uv_ids[name]]
                } else {
                    map[fi].clone()
                });
        }
        for (name, map) in &source.attributes.corner_normals {
            let values = if apex.is_some() {
                [map[fi][i], map[fi][j], normal_means[name].into()]
                    .into_iter()
                    .collect()
            } else {
                map[fi].clone()
            };
            out.attributes
                .corner_normals
                .get_mut(name)
                .unwrap()
                .push(values);
        }
        let flat = !out.is_polyline(id as usize) && out.normal(id as usize) == DVec3::ZERO;
        if (apex.is_none() && source.attributes.degenerate_faces.contains(&(fi as u32))) || flat {
            out.attributes.degenerate_faces.insert(id);
        }
    }
}

/// Unselected exceptional faces have a single explicit descendant; remap
/// their ledger face IDs instead of treating vector offsets as stable IDs.
fn remap_edge_uses(out: &mut Mesh, descendants: &[Vec<u32>]) -> Result<()> {
    for records in out.attributes.extrude_edge_uses.values_mut() {
        for record in records {
            let mapped = &descendants[record[0] as usize];
            if mapped.len() != 1 {
                return Err("Cannot preserve exceptional incidence through Spike".into());
            }
            record[0] = mapped[0];
        }
    }
    Ok(())
}

/// Spike with a falloff: each face's tip height scales by the mean of its
/// corners' weights, and a face whose weights are all 0 stays unspiked
/// (FAL-B3-03).
pub fn spike_geometry_weighted(
    source: &Mesh,
    selected: &[u32],
    strength: f64,
    weights: Option<&[f64]>,
) -> Result<SpikeResult> {
    check_source(source, strength)?;
    let selected = spiked_faces(source, selected, weights)?;
    check_supported(source, &selected)?;
    let mut out = without_faces(source);
    let mut next_records = next_uv_records(source)?;
    let mut descendants = vec![Vec::new(); source.faces.len()];
    for fi in 0..source.faces.len() {
        let apex = if selected.contains(&(fi as u32)) {
            let lift = strength * face_weight(source, weights, fi);
            Some(add_apex(source, fi, lift, &mut out)?)
        } else {
            None
        };
        let ids = apex_uv_ids(source, fi, apex.is_some(), &mut next_records)?;
        add_faces(source, fi, apex, &ids, &mut out, &mut descendants);
    }
    remap_edge_uses(&mut out, &descendants)?;
    out.validate()?;
    Ok(SpikeResult {
        mesh: out,
        descendants,
    })
}
