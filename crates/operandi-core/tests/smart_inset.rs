//! Smart Inset (Taz' Smart Inset kit, beyond Modo): Safe and Padding modes.
use glam::{DVec2, DVec3};
use operandi_core::*;

fn face(v: &[u32]) -> Face {
    Face {
        vertices: v.to_vec(),
        uv: None,
        material: "Wall".into(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

fn polygon(points: &[[f64; 2]]) -> Mesh {
    Mesh {
        vertices: points.iter().map(|p| DVec3::new(p[0], p[1], 0.)).collect(),
        faces: vec![face(&(0..points.len() as u32).collect::<Vec<_>>())].into(),
        ..Default::default()
    }
}

fn square() -> Mesh {
    polygon(&[[0., 0.], [1., 0.], [1., 1.], [0., 1.]])
}

/// An L with arms of width 1.
fn l_shape() -> Mesh {
    polygon(&[[0., 0.], [2., 0.], [2., 1.], [1., 1.], [1., 2.], [0., 2.]])
}

/// A U: two prongs joined at the bottom; a deep inset splits it.
fn u_shape() -> Mesh {
    polygon(&[
        [0., 0.],
        [3., 0.],
        [3., 3.],
        [2., 3.],
        [2., 0.4],
        [1., 0.4],
        [1., 3.],
        [0., 3.],
    ])
}

fn params(mode: SmartInsetMode, offset: f64) -> SmartInsetParameters {
    SmartInsetParameters {
        mode,
        offset,
        ..Default::default()
    }
}

fn area(m: &Mesh, f: usize) -> f64 {
    let ring = &m.faces[f].vertices;
    let n = ring.len();
    (0..n)
        .map(|i| {
            let a = m.vertices[ring[i] as usize];
            let b = m.vertices[ring[(i + 1) % n] as usize];
            a.x * b.y - b.x * a.y
        })
        .sum::<f64>()
        * 0.5
}

/// True when two edges of the polygon (not neighbours) cross.
fn self_crosses(m: &Mesh, f: usize) -> bool {
    let ring: Vec<DVec2> = m.faces[f]
        .vertices
        .iter()
        .map(|&v| m.vertices[v as usize].truncate())
        .collect();
    let n = ring.len();
    let cross = |a: DVec2, b: DVec2, c: DVec2, d: DVec2| {
        let o = |p: DVec2, q: DVec2, r: DVec2| (q - p).perp_dot(r - p);
        o(a, b, c) * o(a, b, d) < -1e-12 && o(c, d, a) * o(c, d, b) < -1e-12
    };
    (0..n).any(|i| {
        (0..n).any(|j| {
            let near = i == j || (i + 1) % n == j || (j + 1) % n == i;
            !near && cross(ring[i], ring[(i + 1) % n], ring[j], ring[(j + 1) % n])
        })
    })
}

#[test]
fn safe_square_frames_a_quad_cap_with_four_sides() {
    let r = smart_inset_geometry(&square(), &[0], &params(SmartInsetMode::Safe, 0.2)).unwrap();
    assert_eq!(r.mesh.faces.len(), 5);
    assert_eq!(r.selected, vec![0]);
    let cap = &r.mesh.faces[0];
    assert_eq!(cap.vertices.len(), 4);
    // Corners move 0.2 in from both edges, less the 1% safety threshold.
    let q = r.mesh.vertices[cap.vertices[0] as usize];
    assert!(
        (q.x - 0.198).abs() < 1e-9 && (q.y - 0.198).abs() < 1e-9,
        "{q:?}"
    );
    assert!(area(&r.mesh, 0) > 0.);
    for f in 1..5 {
        assert_eq!(r.mesh.faces[f].vertices.len(), 4);
        assert!(area(&r.mesh, f) > 0., "side {f} faces the same way");
        assert_eq!(r.mesh.faces[f].material, "Wall");
    }
}

#[test]
fn safe_stops_corners_before_they_cross() {
    // Asked far past the middle: Safe clamps where Inset crosses over.
    let r = smart_inset_geometry(&l_shape(), &[0], &params(SmartInsetMode::Safe, 5.)).unwrap();
    let cap = &r.mesh.faces[0];
    assert!(cap.vertices.len() >= 6);
    assert!(!self_crosses(&r.mesh, 0), "cap crosses itself");
    assert!(area(&r.mesh, 0) >= -1e-9);
    for &v in &cap.vertices {
        let p = r.mesh.vertices[v as usize];
        assert!(
            (0. ..=2.).contains(&p.x) && (0. ..=2.).contains(&p.y),
            "{p:?} left the L"
        );
    }
    // A small inset of the L keeps one corner per outline corner.
    let small = smart_inset_geometry(&l_shape(), &[0], &params(SmartInsetMode::Safe, 0.1)).unwrap();
    assert_eq!(small.mesh.faces[0].vertices.len(), 6);
    assert_eq!(small.mesh.faces.len(), 7);
}

#[test]
fn padding_square_is_a_parallel_offset() {
    let r = smart_inset_geometry(&square(), &[0], &params(SmartInsetMode::Padding, 0.2)).unwrap();
    assert_eq!(r.mesh.faces.len(), 5);
    let cap = &r.mesh.faces[0];
    assert_eq!(cap.vertices.len(), 4);
    let mut corners: Vec<(i64, i64)> = cap
        .vertices
        .iter()
        .map(|&v| {
            let p = r.mesh.vertices[v as usize];
            ((p.x * 1000.).round() as i64, (p.y * 1000.).round() as i64)
        })
        .collect();
    corners.sort();
    assert_eq!(
        corners,
        vec![(200, 200), (200, 800), (800, 200), (800, 800)]
    );
    for f in 0..5 {
        assert!(area(&r.mesh, f) > 0., "polygon {f} faces the other way");
    }
}

#[test]
fn padding_splits_a_concave_polygon_into_islands() {
    // 0.35 from every edge: the 0.4 bridge at the bottom closes up.
    let r = smart_inset_geometry(&u_shape(), &[0], &params(SmartInsetMode::Padding, 0.35)).unwrap();
    assert_eq!(r.selected.len(), 2, "two prongs, two caps");
    for &c in &r.selected {
        assert!(area(&r.mesh, c as usize) > 0.);
        assert!(!self_crosses(&r.mesh, c as usize));
    }
    // Split islands can't share the one outline: their caps stand alone.
    assert_eq!(r.mesh.faces.len(), 2);
    // A shallow inset keeps one island.
    let one =
        smart_inset_geometry(&u_shape(), &[0], &params(SmartInsetMode::Padding, 0.1)).unwrap();
    assert_eq!(one.selected.len(), 1);
    assert_eq!(one.mesh.faces[0].vertices.len(), 8);
}

#[test]
fn padding_without_connect_leaves_only_the_caps() {
    let mut p = params(SmartInsetMode::Padding, 0.2);
    p.connect = false;
    let r = smart_inset_geometry(&square(), &[0], &p).unwrap();
    assert_eq!(r.mesh.faces.len(), 1);
    assert_eq!(r.mesh.faces[0].vertices.len(), 4);
}

#[test]
fn padding_that_shrinks_away_leaves_the_polygon() {
    let before = square();
    let r = smart_inset_geometry(&before, &[0], &params(SmartInsetMode::Padding, 0.8)).unwrap();
    assert_eq!(r.mesh.faces.len(), 1);
    assert_eq!(r.mesh.faces[0].vertices, before.faces[0].vertices);
}

#[test]
fn zero_or_negative_offset_changes_nothing() {
    for offset in [0., -0.3] {
        for mode in SmartInsetMode::ALL {
            let r = smart_inset_geometry(&square(), &[0], &params(mode, offset)).unwrap();
            assert_eq!(r.mesh, square());
        }
    }
}

#[test]
fn nothing_selected_insets_every_polygon_and_bad_input_is_refused() {
    let cube = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap();
    let r = smart_inset_geometry(&cube, &[], &params(SmartInsetMode::Safe, 0.1)).unwrap();
    assert_eq!(r.mesh.faces.len(), 6 * 5);
    assert!(r.selected.is_empty());
    assert!(r.mesh.validate().is_ok());
    let p = params(SmartInsetMode::Safe, 0.1);
    assert!(smart_inset_geometry(&square(), &[3], &p).is_err());
    assert!(
        smart_inset_geometry(&square(), &[0], &params(SmartInsetMode::Safe, f64::NAN)).is_err()
    );
}

#[test]
fn reversed_polygons_keep_their_facing() {
    let mut m = square();
    m.faces[0].vertices.reverse();
    for mode in SmartInsetMode::ALL {
        let r = smart_inset_geometry(&m, &[0], &params(mode, 0.2)).unwrap();
        for f in 0..r.mesh.faces.len() {
            assert!(area(&r.mesh, f) < 0., "{mode:?}: polygon {f} flipped");
        }
    }
}

#[test]
fn new_corners_follow_the_polygon_uvs() {
    let mut m = square();
    let uv = |x: f64, y: f64| Some(DVec2::new(x, y));
    m.uv_maps.insert(
        "Texture".into(),
        vec![vec![uv(0., 0.), uv(1., 0.), uv(1., 1.), uv(0., 1.)]],
    );
    let r = smart_inset_geometry(&m, &[0], &params(SmartInsetMode::Padding, 0.25)).unwrap();
    let rows = &r.mesh.uv_maps["Texture"];
    for (corner, &v) in rows[0].iter().zip(&r.mesh.faces[0].vertices) {
        let p = r.mesh.vertices[v as usize];
        assert!((corner.unwrap() - p.truncate()).length() < 1e-9);
    }
}

#[test]
fn mode_names_round_trip() {
    for m in SmartInsetMode::ALL {
        assert_eq!(SmartInsetMode::from_name(m.name()), Some(m));
        assert_eq!(SmartInsetMode::from_name(m.label()), Some(m));
    }
    assert_eq!(SmartInsetMode::from_name("nope"), None);
}

fn cube_editor() -> Editor {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE * 2., 1)
        .unwrap()
        .into();
    e.scene.selection.mode = Mode::Polygon;
    e.synchronize_identities().unwrap();
    e
}

fn editor_mesh(e: &Editor) -> Mesh {
    e.scene.active().unwrap().mesh.to_owned_value()
}

#[test]
fn the_tool_previews_drops_and_undoes_in_one_step() {
    let mut e = cube_editor();
    e.scene.selection.faces = vec![2].into();
    let before = editor_mesh(&e);
    e.dispatch(Command::Activate(Tool::SmartInset)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.smart_inset.mode = SmartInsetMode::Padding;
    p.smart_inset.offset = 0.5;
    e.dispatch(Command::Preview(p.clone())).unwrap();
    // Changing the mode mid-session re-runs from the base, not on top.
    p.smart_inset.mode = SmartInsetMode::Safe;
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    let m = editor_mesh(&e);
    assert_eq!(m.faces.len(), 10);
    assert_eq!(e.scene.selection.faces, vec![2]);
    e.dispatch(Command::Undo).unwrap();
    assert!(editor_mesh(&e) == before);
}

#[test]
fn the_tool_runs_from_edge_mode_and_cancel_keeps_the_mesh() {
    let mut e = cube_editor();
    // SBB-Q1 (#86): a polygon tool started in Vertex or Edge mode works on
    // every polygon, as main's other polygon tools do.
    e.scene.selection.mode = Mode::Edge;
    e.dispatch(Command::Activate(Tool::SmartInset)).unwrap();
    e.dispatch(Command::Cancel).unwrap();
    assert_eq!(e.scene.selection.mode, Mode::Edge);
    e.scene.selection.mode = Mode::Polygon;
    let before = editor_mesh(&e);
    e.dispatch(Command::Activate(Tool::SmartInset)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.smart_inset.offset = 0.3;
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Cancel).unwrap();
    assert!(editor_mesh(&e) == before);
}

/// A flat 3x3 grid of unit quads in XY, facing +Z.
fn grid3() -> Mesh {
    let mut vertices = Vec::new();
    for y in 0..4 {
        for x in 0..4 {
            vertices.push(DVec3::new(x as f64, y as f64, 0.));
        }
    }
    let at = |x: u32, y: u32| y * 4 + x;
    let mut faces = Vec::new();
    for y in 0..3 {
        for x in 0..3 {
            faces.push(face(&[
                at(x, y),
                at(x + 1, y),
                at(x + 1, y + 1),
                at(x, y + 1),
            ]));
        }
    }
    Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
}

fn grouped(offset: f64) -> SmartInsetParameters {
    SmartInsetParameters {
        group: true,
        ..params(SmartInsetMode::Safe, offset)
    }
}

/// #1829: Group off (the kit's way) insets each selected polygon on its own.
#[test]
fn group_off_insets_each_polygon_alone() {
    let all: Vec<u32> = (0..9).collect();
    let r = smart_inset_geometry(&grid3(), &all, &params(SmartInsetMode::Safe, 0.1)).unwrap();
    assert_eq!(r.mesh.faces.len(), 9 + 9 * 4);
}

/// #1829: Group on insets the selection as one: only its outline moves in,
/// one side polygon per outline edge, and the inner points stay put.
#[test]
fn group_insets_the_selection_as_one() {
    let all: Vec<u32> = (0..9).collect();
    let r = smart_inset_geometry(&grid3(), &all, &grouped(0.25)).unwrap();
    assert_eq!(r.mesh.faces.len(), 9 + 12, "nine caps and twelve sides");
    assert_eq!(r.selected.len(), 9, "the caps stay selected");
    for v in [5usize, 6, 9, 10] {
        assert_eq!(
            r.mesh.vertices[v],
            grid3().vertices[v],
            "inner point {v} stays"
        );
    }
    let lowest = r
        .selected
        .iter()
        .flat_map(|&f| r.mesh.faces[f as usize].vertices.clone());
    let min_x = lowest
        .map(|v| r.mesh.vertices[v as usize].x)
        .fold(f64::INFINITY, f64::min);
    assert!(
        (min_x - 0.25).abs() < 1e-9,
        "outline moved in by Offset: {min_x}"
    );
}

/// #1829: two selected polygons that don't touch are two groups.
#[test]
fn group_keeps_separate_runs_apart() {
    let r = smart_inset_geometry(&grid3(), &[0, 8], &grouped(0.1)).unwrap();
    assert_eq!(r.mesh.faces.len(), 9 + 8);
}

/// #1829: Safe's promise holds for a group: a huge Offset stops before any
/// polygon in the group turns over.
#[test]
fn group_stops_before_a_fold() {
    let r = smart_inset_geometry(&grid3(), &[0, 1, 2], &grouped(5.0)).unwrap();
    for &f in &r.selected {
        assert!(area(&r.mesh, f as usize) > 0., "cap {f} turned over");
    }
}

/// #1829: Group is a Safe option; Padding works polygon by polygon.
#[test]
fn padding_ignores_group() {
    let p = SmartInsetParameters {
        group: true,
        ..params(SmartInsetMode::Padding, 0.1)
    };
    let all: Vec<u32> = (0..9).collect();
    let r = smart_inset_geometry(&grid3(), &all, &p).unwrap();
    assert_eq!(r.mesh.faces.len(), 9 + 9 * 4);
}
