//! Polygon Bevel with Thicken on: which regions get a back copy, what it
//! is made of and what is selected afterwards (PBT-01..11, GitHub #2193).
#[path = "support/small_commands.rs"]
mod small_commands;

use glam::DVec3;
use operandi_core::*;
use small_commands::{face, grid};
use std::collections::BTreeSet;

fn bevel(mesh: &Mesh, picked: &[u32], grouped: bool, thicken: bool) -> BevelResult {
    let options = BevelOptions {
        thicken,
        ..Default::default()
    };
    let result = bevel_geometry(mesh, picked, 0.2, 0., grouped, &options, None).unwrap();
    result.mesh.validate().unwrap();
    // PBT-01: no loose points, whatever the settings.
    assert!(result.mesh.used_points().into_iter().all(|used| used));
    result
}

/// How many polygons and points Thicken adds.
fn added(mesh: &Mesh, picked: &[u32], grouped: bool) -> (usize, usize) {
    let (off, on) = (
        bevel(mesh, picked, grouped, false).mesh,
        bevel(mesh, picked, grouped, true).mesh,
    );
    (
        on.faces.len() - off.faces.len(),
        on.vertices.len() - off.vertices.len(),
    )
}

fn all(mesh: &Mesh) -> Vec<u32> {
    (0..mesh.faces.len() as u32).collect()
}

fn cube() -> Mesh {
    Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap()
}

/// Two loose 2x2 grids side by side.
fn two_parts() -> Mesh {
    let mut mesh = grid(2);
    let other = mesh.clone();
    let points = mesh.vertices.len() as u32;
    let shifted: Vec<DVec3> = other.vertices.iter().map(|v| *v + DVec3::X * 5.).collect();
    mesh.vertices.extend(shifted);
    for f in other.faces.iter() {
        mesh.faces
            .push(face(f.vertices.iter().map(|v| v + points).collect()));
    }
    mesh
}

/// Two squares that touch at one point only.
fn corner_pair() -> Mesh {
    let mut mesh = grid(2);
    mesh.remove_faces(&[1, 2].into_iter().collect::<BTreeSet<usize>>())
        .unwrap();
    let used = mesh.used_points();
    let mut kept = Mesh::default();
    let mut at = vec![0; used.len()];
    for (v, _) in used.iter().enumerate().filter(|(_, used)| **used) {
        at[v] = kept.vertices.len() as u32;
        kept.vertices.push(mesh.vertices[v]);
    }
    for f in mesh.faces.iter() {
        kept.faces
            .push(face(f.vertices.iter().map(|v| at[*v as usize]).collect()));
    }
    assert_eq!((kept.faces.len(), kept.vertices.len()), (2, 7));
    kept
}

/// PBT-03, PBT-06: the measured table, with Group Polygons on and off.
#[test]
fn a_region_gets_a_back_copy_only_when_no_edge_meets_an_unpicked_polygon() {
    let (plane, cube, parts, square) = (grid(4), cube(), two_parts(), grid(1));
    for grouped in [true, false] {
        for (mesh, picked, expected) in [
            (&plane, vec![5], (0, 0)),
            (&plane, vec![5, 6, 9, 10], (0, 0)),
            (&cube, vec![0], (0, 0)),
            (&cube, vec![1, 2, 3, 4, 5], (0, 0)),
            (&plane, all(&plane), (16, 9)),
            (&cube, all(&cube), (6, 8)),
            (&square, vec![0], (1, 0)),
            (&parts, vec![0, 1, 2, 3, 4], (4, 1)),
        ] {
            assert_eq!(
                added(mesh, &picked, grouped),
                expected,
                "{picked:?}, Group {grouped}"
            );
        }
    }
}

/// PBT-04: decided for the whole connected region, also with Group
/// Polygons off: one polygon left out stops all the others.
#[test]
fn one_unpicked_polygon_stops_the_copy_of_its_whole_region() {
    let plane = grid(4);
    for grouped in [true, false] {
        for left_out in [0, 5] {
            let picked: Vec<u32> = (0..16).filter(|f| *f != left_out).collect();
            assert_eq!(added(&plane, &picked, grouped), (0, 0), "Group {grouped}");
        }
    }
}

/// PBT-05: an unpicked polygon that only touches at a point, an open
/// border and a hole don't stop it.
#[test]
fn a_corner_touch_or_a_hole_does_not_stop_the_copy() {
    let pair = corner_pair();
    let mut holed = grid(3);
    holed.remove_faces(&[4].into_iter().collect()).unwrap();
    for grouped in [true, false] {
        assert_eq!(added(&pair, &[0], grouped), (1, 0), "Group {grouped}");
        assert_eq!(added(&holed, &all(&holed), grouped), (8, 0));
    }
}

/// PBT-08: Group on selects the raised polygons and the back copies,
/// Group off only the raised ones.
#[test]
fn group_polygons_decides_whether_the_back_copies_are_selected() {
    let plane = grid(4);
    let picked = all(&plane);
    assert_eq!(bevel(&plane, &picked, true, true).selected.len(), 32);
    assert_eq!(bevel(&plane, &picked, false, true).selected, picked);
}

/// PBT-10: a second step acts on what the first left selected.
#[test]
fn a_second_step_follows_the_selection() {
    let heights = |m: &Mesh| -> Vec<i64> {
        let z: BTreeSet<i64> = m
            .vertices
            .iter()
            .map(|v| (v.z * 1000.).round() as i64)
            .collect();
        z.into_iter().collect()
    };
    let square = grid(1);
    let twice = |mesh: &Mesh, grouped: bool| {
        let one = bevel(mesh, &all(mesh), grouped, true);
        bevel(&one.mesh, &one.selected, grouped, true).mesh
    };
    let both = twice(&square, true);
    let up = heights(&bevel(&square, &[0], true, false).mesh)
        .into_iter()
        .any(|z| z > 0);
    assert_eq!(
        heights(&both),
        if up {
            [-200, 0, 200, 400]
        } else {
            [-400, -200, 0, 200]
        }
    );
    // One closed shape: every edge has two polygons.
    assert!(both.edge_counts().iter().all(|(_, n)| *n == 2));
    // Group off: only the raised side goes on.
    assert_eq!(heights(&twice(&square, false)).len(), 3);
    // A cube: four shells, or walls on the raised sides only.
    assert_eq!(twice(&cube(), true).faces.len(), 24);
    assert_eq!(twice(&cube(), false).faces.len(), 60);
}
