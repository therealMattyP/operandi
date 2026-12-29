//! Normals in OBJ and Alembic files (docs/questions/export-normals.md), and
//! vertex normal maps through every format's world space.
use super::*;
use crate::{PolygonRepresentation, Transform};
use std::f64::consts::FRAC_PI_2;

fn holding(mesh: Mesh) -> Scene {
    let mut scene = Scene::default();
    scene.new_mesh().unwrap();
    scene.items[0].mesh = mesh.into();
    scene
}

fn cube() -> Mesh {
    Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap()
}

/// `scene` through a file: the first mesh as it comes back.
fn round_trip(scene: &Scene, format: ExportFormat) -> Mesh {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(format!("out.{}", format.extension()));
    export(&path, scene, format).unwrap();
    let back = import(&path).unwrap().scene;
    let item = back.items.iter().find(|i| !i.mesh.faces.is_empty());
    (*item.unwrap().mesh).clone()
}

/// The file's own normals per polygon corner.
fn file_normals(mesh: &Mesh) -> Vec<Vec<DVec3>> {
    mesh.attributes.corner_normals[IMPORTED_NORMAL_MAP]
        .iter()
        .map(|row| row.normals().map(Option::unwrap).collect())
        .collect()
}

const BOTH: [ExportFormat; 2] = [ExportFormat::Obj, ExportFormat::Alembic];

#[test]
fn a_box_stays_sharp_until_the_smoothing_angle_passes_its_edges() {
    for format in BOTH {
        for (angle, amount, flat) in [
            (40., 100., true),
            (89., 100., true),
            (91., 100., false),
            (180., 0., true),
        ] {
            let mut scene = holding(cube());
            scene.smoothing.angle = angle;
            scene.smoothing.amount = amount;
            let mesh = round_trip(&scene, format);
            for (f, row) in file_normals(&mesh).iter().enumerate() {
                let own = mesh.normal(f).normalize();
                for (n, &v) in row.iter().zip(&mesh.faces[f].vertices) {
                    let round = mesh.vertices[v as usize].normalize();
                    let want = if flat { own } else { round };
                    assert!(n.distance(want) < 1e-5, "{format:?} {angle} {n}");
                }
            }
        }
    }
}

#[test]
fn an_obj_names_each_normal_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("box.obj");
    let mut scene = holding(cube());
    let mut second = scene.items[0].clone();
    second.id += 1000;
    second.transform.translation.x = 3.;
    scene.items.push(second);
    export(&path, &scene, ExportFormat::Obj).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text.matches("\nvn ").count(), 6);
    assert!(!text.contains("vn -0 ") && !text.contains(" -0\n"));
}

/// The rough cage of a smoothed mesh gets no normals, as before.
#[test]
fn a_smoothed_meshs_cage_has_no_normals() {
    let mut mesh = cube();
    mesh.attributes.representations = vec![PolygonRepresentation::CatmullClark; 6];
    let scene = holding(mesh);
    for format in BOTH {
        let mesh = round_trip(&scene, format);
        assert!(mesh.attributes.corner_normals.is_empty(), "{format:?}");
    }
}

/// A vertex normal map goes along with an item that is turned, stretched and
/// mirrored. It used to be written as if the item had never moved.
#[test]
fn a_normal_map_follows_the_items_transform() {
    let mut mesh = cube();
    // Every corner leans a different way.
    let lean = |f: usize, c: usize| DVec3::new(1., f as f64 * 0.3, c as f64 * 0.5).normalize();
    let rows = (0..6).map(|f| (0..4).map(|c| lean(f, c)).collect());
    let name = "Leaning".to_string();
    (mesh.attributes.corner_normals).insert(name.clone(), rows.collect());
    mesh.attributes.normal_map_order.push(name);
    let mut scene = holding(mesh.clone());
    scene.items[0].transform = Transform {
        translation: DVec3::X,
        rotation: DVec3::new(0., FRAC_PI_2, 0.3),
        scale: DVec3::new(-2., 1., 0.5),
        ..Default::default()
    };
    let world = scene.world_matrix(scene.items[0].id).unwrap();
    let turned = DMat3::from_mat4(world).inverse().transpose();
    // FBX writes the same rows but reads no normals back, so as they are.
    let written = &world_meshes(&scene).unwrap()[0];
    let rows = surface_normals::corner_normals(written);
    let direct = (written.mesh.clone(), rows);
    let read = BOTH.map(|format| {
        let mesh = round_trip(&scene, format);
        let rows = file_normals(&mesh);
        (mesh, rows)
    });
    for (back, rows) in read.iter().chain([&direct]) {
        let mut seen = 0;
        for (f, face) in mesh.faces.iter().enumerate() {
            for (c, &v) in face.vertices.iter().enumerate() {
                let at = world.transform_point3(mesh.vertices[v as usize]);
                let want = (turned * lean(f, c)).normalize();
                // The same polygon keeps its number; its corners may turn.
                let corners = &back.faces[f].vertices;
                let same = |&v: &u32| back.vertices[v as usize].distance(at) < 1e-5;
                let i = corners.iter().position(same).expect("the point");
                let got = rows[f][i];
                assert!(got.distance(want) < 1e-5, "{f} {c} {got} {want}");
                seen += 1;
            }
        }
        assert_eq!(seen, 24);
    }
}
