//! Tangent basis maps (SPEC-RARE-VMAPS v0.2, RVM-02..04).
use glam::{DVec2, DVec3};
use operandi_core::*;
use serde_json::json;
use tangent_basis::TANGENT_BASIS;

/// A mesh of flat faces on the ground with UV map "Texture", u along x
/// and v along -z where `uv` says so.
fn mesh(points: &[[f64; 2]], faces: &[&[u32]], uv: impl Fn(usize) -> bool) -> Mesh {
    let mut mesh = Mesh {
        vertices: points.iter().map(|p| DVec3::new(p[0], 0., p[1])).collect(),
        ..Default::default()
    };
    let face = |ring: &&[u32]| Face {
        vertices: ring.to_vec(),
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    };
    mesh.faces = faces.iter().map(face).collect::<Vec<_>>().into();
    let rows = faces.iter().enumerate().map(|(f, ring)| {
        let at = |&v: &u32| points[v as usize];
        ring.iter()
            .map(|v| uv(f).then(|| DVec2::new(at(v)[0], -at(v)[1])))
            .collect()
    });
    mesh.uv_maps.insert("Texture".into(), rows.collect());
    mesh
}

fn editor(mesh: Mesh) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e
}

fn create(e: &mut Editor, args: serde_json::Value) -> Result<()> {
    command_exec::run(e, "operandi.tangentBasis.create", args.as_object().unwrap()).map(|_| ())
}

fn basis<'a>(e: &'a Editor, name: &str) -> &'a TypedMap {
    &e.scene.active().unwrap().mesh.attributes.typed_maps[name]
}

/// A quad facing up.
const QUAD: [[f64; 2]; 4] = [[0., 0.], [0., 1.], [1., 1.], [1., 0.]];

fn near(got: &Option<Vec<f64>>, want: [f64; 6]) {
    let got = got.as_ref().expect("a value");
    assert!(
        got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-6),
        "{got:?} is not {want:?}"
    );
}

#[test]
fn a_quad_gets_the_directions_of_its_uvs() {
    let mut e = editor(mesh(&QUAD, &[&[0, 1, 2, 3]], |_| true));
    assert!(e.scene.active().unwrap().mesh.normal(0).y > 0.);
    create(&mut e, json!({})).unwrap();
    let map = basis(&e, "Texture");
    assert_eq!((map.kind.as_str(), map.dimension), (TANGENT_BASIS, 6));
    assert!(map.points.is_empty());
    for corner in &map.corners[0] {
        near(corner, [1., 0., 0., 0., 0., -1.]);
    }
    e.dispatch(Command::Undo).unwrap();
    let mesh = &e.scene.active().unwrap().mesh;
    assert!(mesh.attributes.typed_maps.is_empty());
}

#[test]
fn mirrored_uvs_turn_the_bitangent_round() {
    let mut m = mesh(&QUAD, &[&[0, 1, 2, 3]], |_| true);
    for uv in m.uv_maps.get_mut("Texture").unwrap()[0]
        .iter_mut()
        .flatten()
    {
        uv.y = -uv.y;
    }
    let mut e = editor(m);
    create(&mut e, json!({"uvMap": "Texture"})).unwrap();
    near(
        &basis(&e, "Texture").corners[0][0],
        [1., 0., 0., 0., 0., 1.],
    );
}

#[test]
fn a_quad_without_uvs_gets_the_measured_values() {
    let mut e = editor(mesh(&QUAD, &[&[0, 1, 2, 3]], |_| false));
    create(&mut e, json!({})).unwrap();
    for corner in &basis(&e, "Texture").corners[0] {
        near(corner, [1., 0., 0., 0., 0., -1.]);
    }
}

#[test]
fn only_triangles_and_quads_get_values() {
    // A pentagon, a triangle and a quad apart from each other.
    let points = [
        [0., 0.],
        [0., 1.],
        [0.5, 1.5],
        [1., 1.],
        [1., 0.],
        [2., 0.],
        [2., 1.],
        [3., 1.],
        [4., 0.],
        [4., 1.],
        [5., 1.],
        [5., 0.],
    ];
    let faces: [&[u32]; 3] = [&[0, 1, 2, 3, 4], &[5, 6, 7], &[8, 9, 10, 11]];
    let mut e = editor(mesh(&points, &faces, |_| true));
    create(&mut e, json!({})).unwrap();
    let corners = &basis(&e, "Texture").corners;
    assert!(corners[0].iter().all(Option::is_none));
    assert!(corners[1..].iter().flatten().all(Option::is_some));
}

#[test]
fn the_basis_follows_smooth_normals() {
    let mut m = cube_geometry(DVec3::ZERO, DVec3::ONE).unwrap();
    let rows = m.faces.iter().map(|f| {
        let uv = [DVec2::ZERO, DVec2::X, DVec2::ONE, DVec2::Y];
        uv[..f.vertices.len()].iter().copied().map(Some).collect()
    });
    let rows = rows.collect();
    m.uv_maps.insert("Texture".into(), rows);
    let smoothing = shading::SmoothingSettings {
        angle: 180.,
        ..Default::default()
    };
    let normals = shading::mesh_corner_normals(&m, &smoothing);
    let map = tangent_basis::tangent_basis(&m, "Texture", &smoothing).unwrap();
    for (row, normals) in map.corners.iter().zip(&normals) {
        for (value, n) in row.iter().zip(normals) {
            let v = value.as_ref().unwrap();
            let (t, b) = (DVec3::new(v[0], v[1], v[2]), DVec3::new(v[3], v[4], v[5]));
            assert!((t.length() - 1.).abs() < 1e-5 && (b.length() - 1.).abs() < 1e-5);
            assert!(t.dot(b).abs() < 1e-5 && t.dot(*n).abs() < 1e-5);
        }
    }
}

#[test]
fn making_it_again_rewrites_it_and_other_maps_are_safe() {
    let mut e = editor(mesh(&QUAD, &[&[0, 1, 2, 3]], |_| true));
    create(&mut e, json!({})).unwrap();
    let first = basis(&e, "Texture").clone();
    create(&mut e, json!({})).unwrap();
    assert_eq!(*basis(&e, "Texture"), first);
    assert!(create(&mut e, json!({"uvMap": "Nope"})).is_err());
    let mut m = mesh(&QUAD, &[&[0, 1, 2, 3]], |_| true);
    let other = TypedMap {
        kind: "vector3".into(),
        dimension: 3,
        zero_default: false,
        points: Default::default(),
        corners: Vec::new(),
    };
    m.attributes
        .typed_maps
        .insert("Texture".into(), other.clone());
    let mut e = editor(m);
    assert!(create(&mut e, json!({})).is_err());
    assert_eq!(*basis(&e, "Texture"), other);
}
