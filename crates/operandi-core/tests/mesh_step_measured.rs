//! Mesh Stack steps against the measured scenes of
//! LXO-MESH-OPERATIONS.md (2026-12-31), rebuilt here by hand: the same base
//! mesh, step and settings, compared by where the points and polygons are.
use crate::mesh_stack_tools::{add, cube, ok, only, with_base};
use glam::{DVec2, DVec3};
use operandi_core::{BridgeParameters, Face, Mesh, bridge_geometry, persistence, scene_features};
use serde_json::json;

/// Positions agree to this many steps per unit (the scenes store floats).
const GRID: f64 = 1e3;

fn face(v: &[u32]) -> Face {
    Face {
        vertices: v.to_vec(),
        uv: None,
        material: "M".into(),
        material_label: None,
        smooth: false,
        part: None,
    }
}
fn mesh(points: &[[f64; 3]], polygons: &[&[u32]]) -> Mesh {
    Mesh {
        vertices: points.iter().map(|&p| p.into()).collect(),
        faces: polygons.iter().map(|p| face(p)).collect::<Vec<_>>().into(),
        ..Default::default()
    }
}
/// Each polygon as its corners' positions, from its lowest corner on.
fn shapes(m: &Mesh) -> Vec<Vec<[i64; 3]>> {
    let mut all: Vec<Vec<[i64; 3]>> = m
        .faces
        .iter()
        .map(|f| {
            let mut corners: Vec<[i64; 3]> = f
                .vertices
                .iter()
                .map(|&v| {
                    m.vertices[v as usize]
                        .to_array()
                        .map(|x| (x * GRID).round() as i64)
                })
                .collect();
            let first = (0..corners.len()).min_by_key(|&i| corners[i]).unwrap();
            corners.rotate_left(first);
            corners
        })
        .collect();
    all.sort();
    all
}
/// Index numbers of the edges `wanted` says yes to.
fn edge_numbers(m: &Mesh, wanted: impl Fn(DVec3, DVec3) -> bool) -> String {
    m.edges()
        .iter()
        .enumerate()
        .filter(|(_, (a, b))| wanted(m.vertices[*a as usize], m.vertices[*b as usize]))
        .map(|(i, _)| i.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

/// `p4-edgebevel-shape`: a unit cube, two edges opposite each other, Sharp,
/// Offset 0.2, Mitering Offset 0.05.
#[test]
fn edge_bevel_sharp_step_adds_the_mitering_edges() {
    let mut base = cube();
    for p in &mut base.vertices {
        *p = (*p - DVec3::splat(-0.5)).round();
    }
    let (mut e, id) = with_base(base.clone());
    let op = add(
        &mut e,
        id,
        "edge.bevel.item",
        json!({ "inset": 0.2, "shape": 2, "segments": 4, "mitering": 0.05 }),
    );
    let low = |p: DVec3| p.y == 0. && p.z == 0.;
    let high = |p: DVec3| p.y == 1. && p.z == 1.;
    let edges = edge_numbers(&base, |a, b| (low(a) && low(b)) || (high(a) && high(b)));
    only(&mut e, op, &edges);
    let m = ok(&e, id);
    assert_eq!((m.vertices.len(), m.faces.len()), (24, 18));
    assert_eq!(shapes(&m), shapes(&bevelled_box()));
}
fn bevelled_box() -> Mesh {
    mesh(
        &[
            [0., 0., 1.],
            [1., 0., 1.],
            [0., 1., 0.],
            [1., 1., 0.],
            [0., 0., 0.2],
            [0., 0.2, 0.],
            [1., 0.2, 0.],
            [1., 0., 0.2],
            [0., 1., 0.8],
            [0., 0.8, 1.],
            [1., 0.8, 1.],
            [1., 1., 0.8],
            [0., 0., 0.],
            [1., 0., 0.],
            [0., 1., 1.],
            [1., 1., 1.],
            [0., 0., 0.25],
            [1., 0., 0.25],
            [0., 1., 0.75],
            [1., 1., 0.75],
            [0., 0.25, 0.],
            [1., 0.25, 0.],
            [1., 0.75, 1.],
            [0., 0.75, 1.],
        ],
        &[
            &[3, 19, 22, 1, 17, 21],
            &[0, 23, 18, 2, 20, 16],
            &[0, 1, 22, 23],
            &[20, 2, 3, 21],
            &[2, 18, 19, 3],
            &[16, 17, 1, 0],
            &[7, 4, 12, 13],
            &[13, 12, 5, 6],
            &[11, 8, 14, 15],
            &[15, 14, 9, 10],
            &[4, 7, 17, 16],
            &[8, 11, 19, 18],
            &[6, 5, 20, 21],
            &[10, 9, 23, 22],
            &[20, 5, 12, 4, 16],
            &[23, 9, 14, 8, 18],
            &[17, 7, 13, 6, 21],
            &[19, 11, 15, 10, 22],
        ],
    )
}

/// `p4-bridge`: two squares, Curve, Segments 3, Twist 1. The column from
/// (0, 0, 0) to (1, 2, 1) would arrive without a direction: it's straight.
/// (A file lists corners the other way round, so the base is turned here.)
#[test]
fn bridge_curve_with_a_twist_keeps_a_directionless_column_straight() {
    let base = mesh(
        &[
            [0., 0., 0.],
            [1., 0., 0.],
            [1., 0., 1.],
            [0., 0., 1.],
            [1., 2., 0.],
            [2., 3., 0.],
            [2., 3., 1.],
            [1., 2., 1.],
        ],
        &[&[0, 3, 2, 1], &[4, 5, 6, 7]],
    );
    let (mut e, id) = with_base(base);
    let op = add(
        &mut e,
        id,
        "edge.bridge.item",
        json!({ "selectionType": 1, "segments": 3, "mode": 1, "twist": 1.0 }),
    );
    only(&mut e, op, "0-1");
    let m = ok(&e, id);
    assert_eq!((m.vertices.len(), m.faces.len()), (16, 12));
    assert_eq!(shapes(&m), shapes(&bridged()));
}

/// Mode, the two squares' points, and some of the bridge's measured points.
type BridgeCase = (u32, [[f64; 3]; 8], &'static [[f64; 3]]);

/// A column runs straight when either end has no direction, in Curve (1)
/// and Smooth (2) alike (BZT-01, scenes `b6-3-*`).
#[test]
fn bridge_columns_without_a_direction_run_straight() {
    let cases: [BridgeCase; 3] = [
        // No direction at the first square, for the two columns at x = 0.
        (
            1,
            [
                [0., 0., 0.],
                [1., 1., 0.],
                [1., 1., 1.],
                [0., 0., 1.],
                [1., 2., 0.],
                [2., 2., 0.],
                [2., 2., 1.],
                [1., 2., 1.],
            ],
            &[
                [0.33333, 0.66667, 0.],
                [0.66667, 1.33333, 1.],
                [1.32275, 1.06878, 0.],
                [1.77249, 1.45503, 1.],
            ],
        ),
        // At neither square; the polygon between those columns has no width.
        (
            1,
            [
                [0., 0., 0.],
                [1., 0., 0.],
                [1., 0., 1.],
                [0., 0., 1.],
                [0., 0., 3.5],
                [1., 1., 3.5],
                [1., 1., 4.5],
                [0., 0., 4.5],
            ],
            &[
                [0., 0., 1.16667],
                [0., 0., 3.33333],
                [1.03175, 0.41799, 0.90741],
                [1.06349, 0.77249, 3.59259],
            ],
        ),
        // Smooth, one square right above the other.
        (
            2,
            [
                [0., 0., 0.],
                [1., 0., 0.],
                [1., 0., 1.],
                [0., 0., 1.],
                [0., 2., 0.],
                [1., 2., 0.],
                [1., 2., 1.],
                [0., 2., 1.],
            ],
            &[[0., 0.66667, 0.], [1., 1.33333, 1.]],
        ),
    ];
    for (mode, points, expected) in cases {
        let (mut e, id) = with_base(mesh(&points, &[&[0, 1, 2, 3], &[4, 7, 6, 5]]));
        let op = add(
            &mut e,
            id,
            "edge.bridge.item",
            json!({ "selectionType": 1, "segments": 3, "mode": mode }),
        );
        only(&mut e, op, "0-1");
        let m = ok(&e, id);
        assert_eq!((m.vertices.len(), m.faces.len()), (16, 12));
        for &p in expected {
            let near = m.vertices.iter().any(|v| v.distance(p.into()) < 1e-4);
            assert!(near, "mode {mode}: no point at {p:?}");
        }
    }
}

/// Two squares in one plane, one segment: the sides between them would have
/// no width, and Bridge refuses as before (BMO-Q04).
#[test]
fn a_flat_bridge_in_one_plane_is_still_refused() {
    let points = [
        [0., 0., 0.],
        [1., 0., 0.],
        [1., 1., 0.],
        [0., 1., 0.],
        [0., 3., 0.],
        [1., 3., 0.],
        [1., 4., 0.],
        [0., 4., 0.],
    ];
    let m = mesh(&points, &[&[0, 1, 2, 3], &[4, 5, 6, 7]]);
    let flat = BridgeParameters::default();
    assert!(bridge_geometry(&m, &[0, 1], flat).is_err());
    let curved = BridgeParameters {
        segments: 3,
        ..flat
    };
    assert!(bridge_geometry(&m, &[0, 1], curved).is_ok());
}

fn bridged() -> Mesh {
    mesh(
        &[
            [0., 0., 0.],
            [1., 0., 0.],
            [1., 0., 1.],
            [0., 0., 1.],
            [1., 2., 0.],
            [2., 3., 0.],
            [2., 3., 1.],
            [1., 2., 1.],
            [1.29101, 1.38095, 0.74074],
            [1.06349, 0.83598, 0.],
            [0.33333, 0.66667, 0.33333],
            [0.48677, 1.50794, 1.],
            [1.80423, 2.47619, 0.25926],
            [1.12698, 1.54497, 0.],
            [0.66667, 1.33333, 0.66667],
            [1.41799, 2.63492, 1.],
        ],
        &[
            &[2, 8, 9, 1],
            &[0, 1, 9, 10],
            &[0, 10, 11, 3],
            &[2, 3, 11, 8],
            &[8, 12, 13, 9],
            &[9, 13, 14, 10],
            &[11, 10, 14, 15],
            &[11, 15, 12, 8],
            &[4, 13, 12, 5],
            &[13, 4, 7, 14],
            &[14, 7, 6, 15],
            &[15, 6, 5, 12],
        ],
    )
}

/// LMO-121: with a UV map name the points don't move, whether the mesh has
/// that map or not.
#[test]
fn edge_slide_with_a_uv_map_name_moves_no_point() {
    let mut e_cube = with_base(cube());
    add(&mut e_cube.0, e_cube.1, "uv.create.item", json!({}));
    let mapped = ok(&e_cube.0, e_cube.1);
    for name in ["Texture", "No such map"] {
        let (mut e, id) = with_base(mapped.clone());
        let op = add(
            &mut e,
            id,
            "edge.slide.item",
            json!({ "percent": 0.4, "txuvName": name }),
        );
        only(&mut e, op, "0");
        assert_eq!(ok(&e, id).vertices, mapped.vertices, "{name}");
    }
}

/// A strip of two squares whose polygons use point 3 before point 1, with
/// a UV map at half the size.
fn mapped_strip() -> Mesh {
    let mut m = mesh(
        &[
            [0., 0., 0.],
            [1., 0., 0.],
            [2., 0., 0.],
            [0., 0., 1.],
            [1., 0., 1.],
            [2., 0., 1.],
        ],
        &[&[0, 3, 4, 1], &[1, 4, 5, 2]],
    );
    let rows = m
        .faces
        .iter()
        .map(|f| {
            f.vertices
                .iter()
                .map(|&v| {
                    let p = m.vertices[v as usize];
                    Some(DVec2::new(p.x, p.z) / 2.)
                })
                .collect()
        })
        .collect();
    m.uv_maps.insert("Texture".into(), rows);
    m
}

/// `p4-uv`: the mesh stays first, then its flat copy, whose points come in
/// the mesh's own point order.
#[test]
fn convert_uv_to_mesh_keeps_the_mesh_and_adds_the_flat_one() {
    let base = mapped_strip();
    let (mut e, id) = with_base(base.clone());
    add(&mut e, id, "uvconvert.meshop.item", json!({}));
    let m = ok(&e, id);
    assert_eq!((m.vertices.len(), m.faces.len()), (12, 4));
    assert_eq!(m.vertices[..6], base.vertices[..]);
    let flat: Vec<DVec3> = base
        .vertices
        .iter()
        .map(|p| DVec3::new(p.x / 2., p.z / 2., 0.))
        .collect();
    assert_eq!(m.vertices[6..], flat[..]);
    let corners: Vec<Vec<u32>> = m.faces.iter().map(|f| f.vertices.clone()).collect();
    assert_eq!(
        corners,
        [[0, 3, 4, 1], [1, 4, 5, 2], [6, 9, 10, 7], [7, 10, 11, 8]]
    );
    // Both halves keep the map.
    let rows = &m.uv_maps["Texture"];
    assert_eq!(rows[..2], rows[2..]);
}

/// A step saved before Keep Mesh has no value for it: it still gives the
/// flat copy alone, and saving it again asks for no newer file version.
#[test]
fn a_saved_convert_uv_to_mesh_step_keeps_its_result() {
    let needs = u64::from(scene_features::version_of("uv_to_mesh_keeps_mesh").unwrap());
    let saved = |e: &operandi_core::Editor| -> serde_json::Value {
        serde_json::from_slice(persistence::encode(&e.scene).unwrap().as_ref()).unwrap()
    };
    let (mut e, id) = with_base(mapped_strip());
    let op = add(&mut e, id, "uvconvert.meshop.item", json!({}));
    assert!(saved(&e)["version"].as_u64().unwrap() >= needs);

    let off = json!({ "keepMesh": false }).as_object().unwrap().clone();
    e.dispatch(operandi_core::Command::MeshOpSet { op, values: off })
        .unwrap();
    let file = saved(&e);
    assert!(file["version"].as_u64().unwrap() < needs);
    assert!(!file.to_string().contains("keepMesh"), "as older files");
    let bytes = serde_json::to_vec(&file).unwrap();
    let e = operandi_core::Editor {
        scene: persistence::decode(&bytes).unwrap(),
        ..Default::default()
    };
    let m = ok(&e, id);
    assert_eq!((m.vertices.len(), m.faces.len()), (6, 2));
    assert!(m.vertices.iter().all(|p| p.z == 0.));
}
