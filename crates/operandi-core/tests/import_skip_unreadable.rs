//! #1195: the shared import check (`finish_mesh`) skips any polygon the
//! validator would refuse, for whatever reason, instead of failing the
//! whole file, and counts them in the import notes.
use glam::{DVec2, DVec3};
use operandi_core::{Face, Mesh, interchange};

fn face(vertices: &[u32]) -> Face {
    Face {
        vertices: vertices.to_vec(),
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// A good quad (point 0..3) followed by `bad` polygons.
fn mesh_with(bad: Vec<Face>) -> Mesh {
    let mut faces = vec![face(&[0, 1, 2, 3])];
    faces.extend(bad);
    Mesh {
        vertices: vec![
            DVec3::new(0., 0., 0.),
            DVec3::new(1., 0., 0.),
            DVec3::new(1., 1., 0.),
            DVec3::new(0., 1., 0.),
        ],
        faces: faces.into(),
        ..Default::default()
    }
}

#[test]
fn a_polygon_with_the_wrong_number_of_corner_uvs_is_skipped_not_fatal() {
    let mut odd = face(&[0, 1, 2]);
    odd.uv = Some(vec![DVec2::ZERO; 2]);
    let mut nan = face(&[0, 2, 3]);
    nan.uv = Some(vec![DVec2::new(f64::NAN, 0.); 3]);
    let mut mesh = mesh_with(vec![odd, nan, face(&[0, 1, 3])]);
    let mut notes = Vec::new();
    interchange::finish_mesh(&mut mesh, "m", &mut notes).expect("imports");
    assert_eq!(mesh.faces.len(), 2, "the quad and the good triangle stay");
    assert!(mesh.validate().is_ok());
    assert!(
        notes
            .iter()
            .any(|n| n.contains("2 polygon(s) that can't be held were skipped")),
        "{notes:?}"
    );
}

#[test]
fn good_polygons_alone_add_no_skip_note() {
    let mut mesh = mesh_with(vec![face(&[0, 1, 3])]);
    let mut notes = Vec::new();
    interchange::finish_mesh(&mut mesh, "m", &mut notes).expect("imports");
    assert_eq!(mesh.faces.len(), 2);
    assert!(!notes.iter().any(|n| n.contains("skipped")), "{notes:?}");
}
