//! Straighten UV edges through its command line (STR-01..08, from
//! Maxon's and Blender's public docs).
use glam::{DVec2, DVec3};
use operandi_core::command_line::run_line;
use operandi_core::*;

fn face(v: &[u32]) -> Face {
    Face {
        vertices: v.to_vec(),
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// A row of three quads; the bottom points' UVs wobble in V.
fn row() -> Mesh {
    let mut m = Mesh::default();
    for j in 0..2 {
        for i in 0..4 {
            m.vertices.push(DVec3::new(i as f64, 0., j as f64));
        }
    }
    let wobble = [0., 0.04, -0.03, 0.02];
    let uv = |i: usize, j: usize| {
        Some(DVec2::new(
            i as f64 * 0.2,
            j as f64 * 0.2 + if j == 0 { wobble[i] } else { 0. },
        ))
    };
    let mut rows = Vec::new();
    for i in 0..3u32 {
        m.faces.push(face(&[i, i + 1, i + 5, i + 4]));
        let i = i as usize;
        rows.push(vec![uv(i, 0), uv(i + 1, 0), uv(i + 1, 1), uv(i, 1)]);
    }
    m.uv_maps.insert("Texture".into(), rows);
    m.attributes.current_uv_map = Some("Texture".into());
    m.validate().unwrap();
    m
}

fn editor(mesh: Mesh) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    e
}

fn uvs(e: &Editor) -> Vec<Vec<Option<DVec2>>> {
    e.scene.active().unwrap().mesh.uv_maps["Texture"].clone()
}

#[test]
fn str01_str07_str08_the_bottom_chain_goes_straight_in_one_undo_step() {
    let mut e = editor(row());
    e.scene.selection.edges = vec![(0, 1), (1, 2), (2, 3)].into();
    let before = uvs(&e);
    run_line(&mut e, "operandi.uv.straighten").unwrap().unwrap();
    let after = uvs(&e);
    // Every bottom corner now has the same V (the ends' midpoint, 0.01).
    for f in 0..3 {
        for c in 0..2 {
            assert!((after[f][c].unwrap().y - 0.01).abs() < 1e-9, "{after:?}");
        }
        // STR-07: the top row stays.
        assert_eq!(after[f][2], before[f][2]);
        assert_eq!(after[f][3], before[f][3]);
    }
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(uvs(&e), before);
}

#[test]
fn str02_nothing_to_straighten_refuses() {
    let mut e = editor(row());
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    assert!(run_line(&mut e, "operandi.uv.straighten").unwrap().is_err());
    let mut e = editor(row());
    // Edges 0-1 and 1-5 and 1-2 meet at point 1: a branch.
    e.scene.selection.edges = vec![(0, 1), (1, 5), (1, 2)].into();
    let err = run_line(&mut e, "operandi.uv.straighten")
        .unwrap()
        .unwrap_err();
    assert!(err.contains("no open chain"), "{err}");
}
