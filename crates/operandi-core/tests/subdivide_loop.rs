//! Subdivide's Loop method (beyond Modo, after Taz's subdivide kit): each
//! triangle becomes four, points placed by Loop's rules.
use glam::DVec3;
use operandi_core::*;

fn tri(v: [u32; 3]) -> Face {
    Face {
        vertices: v.to_vec(),
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// A regular octahedron of radius 1.
fn octahedron() -> Mesh {
    let vertices = vec![
        DVec3::X,
        -DVec3::X,
        DVec3::Y,
        -DVec3::Y,
        DVec3::Z,
        -DVec3::Z,
    ];
    let faces = vec![
        tri([0, 2, 4]),
        tri([2, 1, 4]),
        tri([1, 3, 4]),
        tri([3, 0, 4]),
        tri([2, 0, 5]),
        tri([1, 2, 5]),
        tri([3, 1, 5]),
        tri([0, 3, 5]),
    ];
    Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
}

fn loop_options() -> SubdivideOptions {
    SubdivideOptions {
        method: SubdivideMethod::Loop,
        ..Default::default()
    }
}

fn close(a: DVec3, b: DVec3, what: &str) {
    assert!((a - b).length() < 1e-12, "{what}: {a:?} != {b:?}");
}

#[test]
fn a_closed_octahedron_follows_loops_rules() {
    let mesh = octahedron();
    let out = polygon_subdivide::subdivide_polygons(&mesh, &[], &loop_options(), 0)
        .unwrap()
        .mesh;
    // 8 triangles → 32 triangles; 6 + 12 points.
    assert_eq!(out.faces.len(), 32);
    assert!(out.faces.iter().all(|f| f.vertices.len() == 3));
    assert_eq!(out.vertices.len(), 18);
    // Valence 4: β = (5/8 − (3/8 + cos(π/2)/4)²)/4 = (5/8 − 9/64)/4 = 31/256.
    let beta = 31. / 256.;
    assert_eq!(SubdivideMethod::Loop.label(), "Loop");
    assert!((loop_subdivide::loop_beta(4) - beta).abs() < 1e-15);
    // An original point: its four neighbours sum to zero (they are ±the
    // other two axes), so it shrinks to (1 − 4β).
    close(out.vertices[0], DVec3::X * (1. - 4. * beta), "point +X");
    // An edge point, e.g. +X/+Y: 3/8 (X + Y) + 1/8 (Z − Z) = 3/8 (X + Y).
    let want = (DVec3::X + DVec3::Y) * 3. / 8.;
    assert!(
        out.vertices[6..]
            .iter()
            .any(|&p| (p - want).length() < 1e-12),
        "no edge point at {want:?}"
    );
    // Every result is closed and manifold: each edge used twice.
    for faces in out.edge_faces().values() {
        assert_eq!(faces.len(), 2);
    }
}

#[test]
fn an_open_border_uses_the_border_rules() {
    // One triangle: all three edges are borders, every point a corner of
    // two border edges.
    let mesh = Mesh {
        vertices: vec![DVec3::ZERO, DVec3::X, DVec3::Y],
        faces: vec![tri([0, 1, 2])].into(),
        ..Default::default()
    };
    let out = polygon_subdivide::subdivide_polygons(&mesh, &[], &loop_options(), 0)
        .unwrap()
        .mesh;
    assert_eq!(out.faces.len(), 4);
    // 3/4 p + 1/8 of each border neighbour.
    close(out.vertices[0], (DVec3::X + DVec3::Y) / 8., "corner 0");
    // Border edge points are the middles.
    assert!(
        out.vertices[3..]
            .iter()
            .any(|&p| (p - DVec3::new(0.5, 0.5, 0.)).length() < 1e-12)
    );
}

#[test]
fn quads_are_refused_and_nothing_changes() {
    let mesh = Mesh {
        vertices: vec![DVec3::ZERO, DVec3::X, DVec3::new(1., 1., 0.), DVec3::Y],
        faces: vec![Face {
            vertices: vec![0, 1, 2, 3],
            ..tri([0, 1, 2])
        }]
        .into(),
        ..Default::default()
    };
    let err = polygon_subdivide::subdivide_polygons(&mesh, &[], &loop_options(), 0).unwrap_err();
    assert_eq!(err.to_string(), loop_subdivide::LOOP_TRIANGLES_ONLY);
}

#[test]
fn a_selected_triangle_splits_its_unselected_neighbour_edge() {
    // Two triangles sharing edge 1-2; only the first is subdivided.
    let mesh = Mesh {
        vertices: vec![DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::new(1., 1., 0.)],
        faces: vec![tri([0, 1, 2]), tri([1, 3, 2])].into(),
        ..Default::default()
    };
    let out = polygon_subdivide::subdivide_polygons(&mesh, &[0], &loop_options(), 0).unwrap();
    // The neighbour takes the shared edge's middle as an extra corner.
    assert_eq!(out.new_faces.len(), 4);
    let neighbour = out
        .mesh
        .faces
        .iter()
        .find(|f| f.vertices.contains(&3))
        .unwrap();
    assert_eq!(neighbour.vertices.len(), 4);
    let mid = DVec3::new(0.5, 0.5, 0.);
    assert!(
        neighbour
            .vertices
            .iter()
            .any(|&v| (out.mesh.vertices[v as usize] - mid).length() < 1e-12)
    );
}

#[test]
fn the_script_word_and_the_estimate() {
    assert_eq!(SubdivideMethod::parse("loop"), Some(SubdivideMethod::Loop));
    assert_eq!(SubdivideMethod::Loop.script_name(), "loop");
    let mesh = octahedron();
    assert_eq!(
        polygon_subdivide::subdivided_polygon_count(&mesh, &[], SubdivideMethod::Loop, 2),
        128
    );
}

/// The command runs it, one undo step.
#[test]
fn poly_subdivide_loop_runs_and_undoes() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = octahedron().into();
    e.synchronize_identities().unwrap();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    command_line::run_line(&mut e, "poly.subdivide loop")
        .unwrap()
        .unwrap();
    assert_eq!(e.scene.active().unwrap().mesh.faces.len(), 32);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh.faces.len(), 8);
}
