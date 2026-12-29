//! Oracles SUV-O-* from specifications/subd-uv-colour-edgew-2026-12-15:
//! cage UVs in, Modo's live-surface UVs out. Surface polygons are matched
//! by position, not index.
#![cfg_attr(not(operandi_specs), allow(dead_code, unused_imports))]
use super::super::*;
use crate::Face;
use serde_json::Value;

const TOLERANCE: f64 = 1e-5;

fn vec3(v: &Value) -> DVec3 {
    DVec3::new(
        v[0].as_f64().unwrap(),
        v[1].as_f64().unwrap(),
        v[2].as_f64().unwrap(),
    )
}

fn polygons(v: &Value) -> Vec<Vec<u32>> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|p| {
            p.as_array()
                .unwrap()
                .iter()
                .map(|i| i.as_u64().unwrap() as u32)
                .collect()
        })
        .collect()
}

fn uvs(v: &Value) -> Vec<Vec<Option<DVec2>>> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|p| {
            p.as_array()
                .unwrap()
                .iter()
                .map(|uv| Some(DVec2::new(uv[0].as_f64().unwrap(), uv[1].as_f64().unwrap())))
                .collect()
        })
        .collect()
}

/// The case's cage and settings.
fn cage(case: &Value) -> (Mesh, SubdivisionSettings) {
    let c = &case["cage"];
    let faces = polygons(&c["polygons"]);
    let rep = match case["kind"].as_str().unwrap() {
        "catmull-clark" => PolygonRepresentation::CatmullClark,
        _ => PolygonRepresentation::Subdivs,
    };
    let rule = |name: &str| match name {
        "smooth" => BoundaryRule::Smooth,
        "crease-edges" => BoundaryRule::CreaseEdges,
        _ => BoundaryRule::Crease,
    };
    let mut mesh = Mesh {
        vertices: c["points"].as_array().unwrap().iter().map(vec3).collect(),
        faces: faces
            .into_iter()
            .map(|vertices| Face {
                vertices,
                uv: None,
                material: Default::default(),
                smooth: false,
                part: None,
                material_label: None,
            })
            .collect::<Vec<_>>()
            .into(),
        ..Default::default()
    };
    mesh.attributes.representations = vec![rep; mesh.faces.len()];
    mesh.uv_maps = BTreeMap::from([("Texture".to_string(), uvs(&c["uv_per_corner"]))]).into();
    let level = case["level"].as_u64().unwrap() as u8;
    let settings = SubdivisionSettings {
        subdivision_level: level,
        catmull_clark_level: level,
        boundary_rule: rule(case["mesh_boundary_rule"].as_str().unwrap_or("crease")),
        uv_boundary_rule: rule(case["uv_boundary_rule"].as_str().unwrap()),
        linear_uvs: case["linear_uvs"].as_bool().unwrap(),
        ..Default::default()
    };
    (mesh, settings)
}

/// Every Modo surface polygon has one of ours at the same corners, with
/// the same UV at each corner.
fn check(case: &Value) -> std::result::Result<(), String> {
    let id = case["id"].as_str().unwrap();
    let (mesh, settings) = cage(case);
    let (out, ..) = display_surface_edges(&mesh, &settings)?;
    if !settings.linear_uvs {
        patches_agree(&mesh, &settings).map_err(|e| format!("{id}: {e}"))?;
    }
    let ours = &out.uv_maps["Texture"];
    let s = &case["surface"];
    let points: Vec<DVec3> = s["points"].as_array().unwrap().iter().map(vec3).collect();
    let want = uvs(&s["uv_per_corner"]);
    let near = |a: DVec3, b: DVec3| (a - b).abs().max_element() <= TOLERANCE;
    let mut used = vec![false; out.faces.len()];
    for (i, poly) in polygons(&s["polygons"]).iter().enumerate() {
        let corners: Vec<DVec3> = poly.iter().map(|&v| points[v as usize]).collect();
        let found = out.faces.iter().enumerate().find_map(|(f, face)| {
            if used[f] || face.vertices.len() != corners.len() {
                return None;
            }
            // Corner k of Modo's polygon is our corner (k + shift).
            let n = corners.len();
            (0..n)
                .find(|&shift| {
                    (0..n).all(|k| {
                        near(
                            out.vertices[face.vertices[(k + shift) % n] as usize],
                            corners[k],
                        )
                    })
                })
                .map(|shift| (f, shift))
        });
        let Some((f, shift)) = found else {
            return Err(format!("{id}: no polygon at {corners:?}"));
        };
        used[f] = true;
        let n = corners.len();
        for k in 0..n {
            let got = ours[f][(k + shift) % n].ok_or(format!("{id}: unmapped corner"))?;
            let w = want[i][k].unwrap();
            if (got - w).abs().max_element() > TOLERANCE {
                return Err(format!(
                    "{id}: polygon {i} corner {k} at {}: UV {got} want {w}",
                    corners[k]
                ));
            }
        }
    }
    Ok(())
}

#[test]
#[cfg(operandi_specs)]
fn surface_uvs_match_every_oracle() {
    let path = std::path::Path::new(env!("OPERANDI_SPECS_DIR"))
        .join("specifications/subd-uv-colour-edgew-2026-12-15/cases.json");
    let all: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let cases = all["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 36);
    let failures: Vec<String> = cases.iter().filter_map(|c| check(c).err()).collect();
    assert!(
        failures.is_empty(),
        "{} failed: {failures:#?}",
        failures.len()
    );
}

/// Without the specs: a seam keeps the two islands apart, and an
/// unmapped polygon's pieces stay unmapped.
#[test]
fn a_seam_splits_the_smoothing_and_unmapped_polygons_stay_unmapped() {
    // Two quads side by side; the right one is its own island (+1 in U).
    let quad = |vertices: Vec<u32>| Face {
        vertices,
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    };
    let mut mesh = Mesh {
        vertices: [[0., 0.], [1., 0.], [2., 0.], [0., 1.], [1., 1.], [2., 1.]]
            .map(|[x, y]| DVec3::new(x, y, 0.))
            .to_vec(),
        faces: vec![quad(vec![0, 1, 4, 3]), quad(vec![1, 2, 5, 4])].into(),
        ..Default::default()
    };
    mesh.attributes.representations = vec![PolygonRepresentation::CatmullClark; 2];
    let uv = |x: f64, y: f64| Some(DVec2::new(x, y));
    let rows = vec![
        vec![uv(0., 0.), uv(1., 0.), uv(1., 1.), uv(0., 1.)],
        vec![uv(2., 0.), uv(3., 0.), uv(3., 1.), uv(2., 1.)],
    ];
    mesh.uv_maps = BTreeMap::from([("Texture".to_string(), rows)]).into();
    let settings = SubdivisionSettings {
        catmull_clark_level: 1,
        ..Default::default()
    };
    let (out, ..) = display_surface_edges(&mesh, &settings).unwrap();
    let got = &out.uv_maps["Texture"];
    // Every corner of each one-quad island pins (SUV-04/05), so the pieces
    // are the plain split: nothing of the other island leaks in.
    for piece in &got[..4] {
        assert!(
            piece.iter().all(|c| c.unwrap().x <= 1.0 + 1e-12),
            "{piece:?}"
        );
    }
    for piece in &got[4..] {
        assert!(
            piece.iter().all(|c| c.unwrap().x >= 2.0 - 1e-12),
            "{piece:?}"
        );
    }
    let mut unmapped = mesh.clone();
    let mut rows: Vec<Vec<Option<DVec2>>> = unmapped.uv_maps["Texture"].to_vec();
    rows[1][2] = None;
    unmapped.uv_maps = BTreeMap::from([("Texture".to_string(), rows)]).into();
    let (out, ..) = display_surface_edges(&unmapped, &settings).unwrap();
    let got = &out.uv_maps["Texture"];
    assert!(got[..4].iter().flatten().all(Option::is_some));
    assert!(got[4..].iter().flatten().all(Option::is_none));
}

/// Where `mesh` draws as patches, the patches' UV grids give the stored
/// surface's UVs at every sample (the piece corners).
fn patches_agree(mesh: &Mesh, settings: &SubdivisionSettings) -> std::result::Result<(), String> {
    let Some(scheme) = patches::scheme(mesh, settings) else {
        return Ok(());
    };
    let rows = &mesh.uv_maps["Texture"];
    let grids = patch_uv_grids(mesh, rows, scheme, settings);
    let (out, sources, _) = display_surface_edges(mesh, settings)?;
    let blocks = source_blocks(&sources, mesh.faces.len());
    let got = &out.uv_maps["Texture"];
    let bern = |t: f64| [(1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t];
    for (f, face) in mesh.faces.iter().enumerate() {
        if !is_smooth_polygon(mesh, f) {
            continue;
        }
        let block = blocks[f].clone();
        let per_corner = block.len() / face.vertices.len();
        for k in 0..face.vertices.len() {
            let pieces = &got[block.start + k * per_corner..][..per_corner];
            let Some(grid) = grids.at(f, k) else {
                if pieces.iter().flatten().any(Option::is_some) {
                    return Err(format!("polygon {f} corner {k}: no grid, mapped pieces"));
                }
                continue;
            };
            let g = |i: usize| DVec2::new(grid[i][0] as f64, grid[i][1] as f64);
            // Per piece corner, the UV the patch shows there.
            let want: Vec<[DVec2; 4]> = match scheme {
                patches::Scheme::Polygonal => {
                    [[0, 3, 4, 1], [6, 7, 4, 3], [8, 5, 4, 7], [2, 1, 4, 5]]
                        .iter()
                        .map(|c| c.map(g))
                        .collect()
                }
                patches::Scheme::Curved => {
                    let l = settings.subdivision_level as usize;
                    let at = |i: usize, j: usize| {
                        let (bu, bv) = (bern(i as f64 / l as f64), bern(j as f64 / l as f64));
                        (0..9).map(|n| g(n) * bu[n / 3] * bv[n % 3]).sum::<DVec2>()
                    };
                    (0..l * l)
                        .map(|n| {
                            let (i, j) = (n / l, n % l);
                            [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]
                        })
                        .collect()
                }
            };
            for (piece, want) in pieces.iter().zip(&want) {
                for (c, w) in piece.iter().zip(want) {
                    let c = c.ok_or(format!("polygon {f} corner {k}: unmapped piece"))?;
                    if (c - *w).abs().max_element() > TOLERANCE {
                        return Err(format!("polygon {f} corner {k}: patch UV {w}, surface {c}"));
                    }
                }
            }
        }
    }
    Ok(())
}

/// Without the specs: the patches' UV grids match the stored surface on a
/// 3 × 3 grid of quads with a seam, a bent island and an unmapped polygon,
/// for both kinds and both UV boundary rules.
#[test]
fn patch_uv_grids_match_the_stored_surface() {
    let quad = |vertices: Vec<u32>| Face {
        vertices,
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    };
    let at = |x: u32, y: u32| y * 4 + x;
    let vertices = (0..16)
        .map(|i| DVec3::new((i % 4) as f64, (i / 4) as f64, ((i * 7) % 5) as f64 * 0.1))
        .collect();
    let mut faces = Vec::new();
    let mut rows = Vec::new();
    for y in 0..3 {
        for x in 0..3 {
            let corners = [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)];
            faces.push(quad(corners.iter().map(|&(a, b)| at(a, b)).collect()));
            // Column 2 is its own island; the rest is bent a little.
            let shift = if x == 2 { 5.0 } else { 0.0 };
            rows.push(
                corners
                    .iter()
                    .map(|&(a, b)| {
                        let (a, b) = (a as f64, b as f64);
                        Some(DVec2::new(a + shift + 0.05 * b * b, b * 0.9 + 0.03 * a * a))
                    })
                    .collect::<Vec<_>>(),
            );
        }
    }
    rows[4][1] = None;
    for rep in [
        PolygonRepresentation::Subdivs,
        PolygonRepresentation::CatmullClark,
    ] {
        for uv_rule in [BoundaryRule::Crease, BoundaryRule::Smooth] {
            let mut mesh = Mesh {
                vertices: Vec::clone(&vertices),
                faces: faces.clone().into(),
                ..Default::default()
            };
            mesh.attributes.representations = vec![rep; 9];
            mesh.uv_maps = BTreeMap::from([("Texture".to_string(), rows.clone())]).into();
            let settings = SubdivisionSettings {
                subdivision_level: 3,
                catmull_clark_level: patches::POLYGONAL_LEVEL,
                uv_boundary_rule: uv_rule,
                ..Default::default()
            };
            assert!(patches::scheme(&mesh, &settings).is_some());
            if let Err(e) = patches_agree(&mesh, &settings) {
                panic!("{rep:?} {uv_rule:?}: {e}");
            }
        }
    }
}
