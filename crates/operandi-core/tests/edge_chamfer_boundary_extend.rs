//! Edge Chamfer's Boundary Extend (ECO-06, measured 2026-12-22): the flap a
//! selected open rim edge grows. Offset 0.1 and Segments 2 unless a test
//! says otherwise; the expected points and counts are the measured ones.
use glam::DVec3;
use operandi_core::*;

/// Half the unit cube and square.
const H: f64 = 0.5;
/// How closely the measured points were written down.
const CLOSE: f64 = 2e-6;

fn mesh(points: &[[f64; 3]], polygons: &[&[u32]]) -> Mesh {
    Mesh {
        vertices: points.iter().map(|&p| DVec3::from_array(p)).collect(),
        faces: polygons
            .iter()
            .map(|p| Face {
                vertices: p.to_vec(),
                uv: None,
                material: "Paint".into(),
                smooth: false,
                part: None,
                material_label: None,
            })
            .collect(),
        ..Default::default()
    }
}

/// The unit cube without its top; the rim is points 4 to 7. `lean` moves the
/// front rim's Z.
fn open_cube(lean: f64) -> Mesh {
    let z = H + lean;
    mesh(
        &[
            [-H, -H, -H],
            [H, -H, -H],
            [H, -H, H],
            [-H, -H, H],
            [-H, H, -H],
            [H, H, -H],
            [H, H, z],
            [-H, H, z],
        ],
        &[
            &[0, 1, 2, 3],
            &[0, 4, 5, 1],
            &[1, 5, 6, 2],
            &[2, 6, 7, 3],
            &[3, 7, 4, 0],
        ],
    )
}
const FRONT_RIM: (u32, u32) = (6, 7);
const SIDE_RIM: (u32, u32) = (5, 6);
const ALL_RIMS: [(u32, u32); 4] = [(4, 5), (5, 6), (6, 7), (4, 7)];
const UPRIGHT: (u32, u32) = (2, 6);

/// The flat unit square of ECO-06a.
const SQUARE: [[f64; 3]; 4] = [[-H, -H, 0.], [H, -H, 0.], [H, H, 0.], [-H, H, 0.]];
fn square() -> Mesh {
    mesh(&SQUARE, &[&[0, 1, 2, 3]])
}

/// An L-shaped polygon, its inner corner (point 3) at the origin.
fn l_shape() -> Mesh {
    mesh(
        &[
            [-1., -1., 0.],
            [1., -1., 0.],
            [1., 0., 0.],
            [0., 0., 0.],
            [0., 1., 0.],
            [-1., 1., 0.],
        ],
        &[&[0, 1, 2, 3, 4, 5]],
    )
}

fn settings() -> EdgeBevelSettings {
    EdgeBevelSettings {
        width: 0.1,
        rows: 2,
        depth: 100.,
        chamfer: true,
        options: Default::default(),
    }
}

fn run(m: &Mesh, edges: &[(u32, u32)], s: &EdgeBevelSettings) -> EdgeBevelResult {
    let r = edge_bevel_with(m, edges, s, None).unwrap();
    r.mesh.validate().unwrap();
    r
}

fn counts(m: &Mesh) -> (usize, usize) {
    (m.vertices.len(), m.faces.len())
}

fn find(m: &Mesh, p: [f64; 3]) -> Option<u32> {
    let p = DVec3::from_array(p);
    m.vertices
        .iter()
        .position(|q| q.distance(p) < CLOSE)
        .map(|i| i as u32)
}

/// `after` is `before` with nothing moved, plus exactly these points.
fn assert_added(before: &Mesh, after: &Mesh, added: &[[f64; 3]]) {
    let old = before.vertices.len();
    assert_eq!(before.vertices[..], after.vertices[..old]);
    assert_eq!(before.faces[..], after.faces[..before.faces.len()]);
    assert_eq!(after.vertices.len(), old + added.len());
    for &p in added {
        assert!(
            find(after, p).is_some(),
            "{p:?} missing: {:?}",
            &after.vertices[old..]
        );
    }
}

/// `after` has exactly these polygons (indices into `points`), whichever
/// corner each starts at.
fn assert_polygons(after: &Mesh, points: &[[f64; 3]], polygons: &[&[usize]]) {
    let turned = |mut ring: Vec<u32>| {
        let least = (0..ring.len()).min_by_key(|&i| ring[i]).unwrap();
        ring.rotate_left(least);
        ring
    };
    let mut expected: Vec<_> = polygons
        .iter()
        .map(|p| turned(p.iter().map(|&i| find(after, points[i]).unwrap()).collect()))
        .collect();
    let mut found: Vec<_> = after
        .faces
        .iter()
        .map(|f| turned(f.vertices.clone()))
        .collect();
    expected.sort();
    found.sort();
    assert_eq!(found, expected);
}

#[test]
fn one_rim_grows_a_flap_in_even_rows() {
    let cube = open_cube(0.);
    let grown = run(&cube, &[FRONT_RIM], &settings());
    assert_eq!(counts(&grown.mesh), (12, 7));
    assert_added(
        &cube,
        &grown.mesh,
        &[[-H, 0.55, H], [H, 0.55, H], [-H, 0.6, H], [H, 0.6, H]],
    );
    // The flap faces the way the front does.
    for f in 5..7 {
        assert!(grown.mesh.normal(f).normalize().distance(DVec3::Z) < 1e-12);
        assert_eq!(grown.mesh.faces[f].material, "Paint");
    }
    for (rows, expected) in [(1, (10, 6)), (3, (14, 8))] {
        let s = EdgeBevelSettings { rows, ..settings() };
        assert_eq!(counts(&run(&cube, &[FRONT_RIM], &s).mesh), expected);
    }
}

#[test]
fn a_leaning_face_carries_on_in_its_own_plane() {
    let cube = open_cube(0.4);
    let one = run(&cube, &[FRONT_RIM], &settings()).mesh;
    assert_added(
        &cube,
        &one,
        &[
            [-H, 0.546424, 0.91857],
            [H, 0.546424, 0.91857],
            [-H, 0.592848, 0.937139],
            [H, 0.592848, 0.937139],
        ],
    );
    // Two flaps in different planes share their corner's points.
    for edges in [[FRONT_RIM, SIDE_RIM], [SIDE_RIM, FRONT_RIM]] {
        let two = run(&cube, &edges, &settings()).mesh;
        assert_eq!(counts(&two), (14, 9));
        for p in [
            [H, 0.55, 0.909629],
            [H, 0.6, 0.919258],
            [-H, 0.592848, 0.937139],
            [H, 0.6, -H],
        ] {
            assert!(find(&two, p).is_some(), "{p:?}");
        }
    }
    let four = run(&cube, &ALL_RIMS, &settings()).mesh;
    assert_eq!(counts(&four), (16, 13));
    for x in [-H, H] {
        assert!(find(&four, [x, 0.6, 0.919258]).is_some());
        assert!(find(&four, [x, 0.6, -H]).is_some());
    }
}

#[test]
fn flaps_of_a_flat_square_meet_on_a_mitre() {
    let run = |edges: &[(u32, u32)]| run(&square(), edges, &settings()).mesh;
    let (o, i) = (0.6, 0.55);
    let points = |added: &[[f64; 2]]| {
        let added = added.iter().map(|&[x, y]| [x, y, 0.]);
        SQUARE.into_iter().chain(added).collect::<Vec<_>>()
    };
    let one = points(&[[-H, -o], [-H, -i], [H, -o], [H, -i]]);
    assert_polygons(
        &run(&[(0, 1)]),
        &one,
        &[&[0, 1, 2, 3], &[1, 0, 5, 7], &[7, 5, 4, 6]],
    );
    let two = points(&[[-H, -o], [-H, -i], [o, -o], [i, -i], [o, H], [i, H]]);
    assert_polygons(
        &run(&[(0, 1), (1, 2)]),
        &two,
        &[
            &[0, 1, 2, 3],
            &[1, 0, 5, 7],
            &[7, 5, 4, 6],
            &[2, 1, 7, 9],
            &[9, 7, 6, 8],
        ],
    );
    let three = run(&[(0, 1), (1, 2), (2, 3)]);
    assert_eq!(counts(&three), (12, 7));
    let four = points(&[
        [-o, -o],
        [-i, -i],
        [o, -o],
        [i, -i],
        [o, o],
        [i, i],
        [-o, o],
        [-i, i],
    ]);
    assert_polygons(
        &run(&[(0, 1), (1, 2), (2, 3), (0, 3)]),
        &four,
        &[
            &[0, 1, 2, 3],
            &[1, 0, 5, 7],
            &[7, 5, 4, 6],
            &[2, 1, 7, 9],
            &[9, 7, 6, 8],
            &[3, 2, 9, 11],
            &[11, 9, 8, 10],
            &[0, 3, 11, 5],
            &[5, 11, 10, 4],
        ],
    );
}

#[test]
fn flaps_meet_inside_an_l() {
    let grown = run(&l_shape(), &[(2, 3), (3, 4)], &settings()).mesh;
    assert_added(
        &l_shape(),
        &grown,
        &[
            [0.05, 0.05, 0.],
            [0.1, 0.1, 0.],
            [1., 0.05, 0.],
            [1., 0.1, 0.],
            [0.05, 1., 0.],
            [0.1, 1., 0.],
        ],
    );
}

/// ECO-06e: rim edges that meet at 60 and at 120 degrees.
#[test]
fn corners_that_are_not_square() {
    let regular = |sides: u32| {
        let points: Vec<[f64; 3]> = (0..sides)
            .map(|i| std::f64::consts::TAU * f64::from(i) / f64::from(sides))
            .map(|a| [a.cos(), a.sin(), 0.])
            .collect();
        mesh(&points, &[&(0..sides).collect::<Vec<_>>()])
    };
    let triangle = mesh(
        &[[0., 0., 0.], [1., 0., 0.], [0.5, 0.75_f64.sqrt(), 0.]],
        &[&[0, 1, 2]],
    );
    let sharp = run(&triangle, &[(0, 1), (1, 2)], &settings()).mesh;
    assert_eq!(counts(&sharp), (9, 5));
    assert!(find(&sharp, [1.173205, -0.1, 0.]).is_some());
    assert!(find(&sharp, [1.0866025, -0.05, 0.]).is_some());
    let wide = run(&regular(6), &[(0, 1), (1, 2)], &settings()).mesh;
    assert_eq!(counts(&wide), (12, 5));
    assert!(find(&wide, [0.557735, 0.966025, 0.]).is_some());
}

/// A chamfer ending at the rim cuts the rim short; the flap runs along the
/// rest of it.
#[test]
fn a_flap_beside_a_chamfer() {
    let cube = open_cube(0.);
    let r = run(&cube, &[FRONT_RIM, UPRIGHT], &settings());
    assert_eq!(counts(&r.mesh), (16, 9));
    for p in [[-H, 0.6, H], [0.4, 0.6, H], [-H, H, H], [0.4, H, H]] {
        assert!(find(&r.mesh, p).is_some(), "{p:?}");
    }
    assert!(find(&r.mesh, [H, 0.6, H]).is_none());
    // The rim edge was cut, so it isn't selected any more.
    assert!(r.selected_after.is_empty());
    // A far edge is chamfered on its own.
    let far = run(&cube, &[FRONT_RIM, (0, 1)], &settings());
    assert_eq!(counts(&far.mesh), (16, 9));
    // Both rims of the chamfered corner: each flap keeps its own end.
    let both = run(&cube, &[FRONT_RIM, SIDE_RIM, UPRIGHT], &settings());
    assert!(find(&both.mesh, [0.4, 0.6, H]).is_some());
    assert!(find(&both.mesh, [H, 0.6, 0.4]).is_some());
}

#[test]
fn a_rim_that_only_got_a_flap_stays_selected() {
    let cube = open_cube(0.);
    let r = run(&cube, &[(7, 6), (5, 6)], &settings());
    assert_eq!(r.selected_after, [SIDE_RIM, FRONT_RIM]);
    let far = run(&cube, &[FRONT_RIM, (0, 1)], &settings());
    let ends = far.selected_after.iter().map(|&(a, b)| {
        let at = |v: u32| far.mesh.vertices[v as usize];
        (at(a).min(at(b)), at(a).max(at(b)))
    });
    let rim = (DVec3::new(-H, H, H), DVec3::splat(H));
    assert_eq!(ends.collect::<Vec<_>>(), [rim]);
}

#[test]
fn the_other_settings() {
    let cube = open_cube(0.);
    let with = |change: &dyn Fn(&mut EdgeBevelSettings)| {
        let mut s = settings();
        change(&mut s);
        run(&cube, &[FRONT_RIM], &s).mesh
    };
    let width = with(&|s| s.options.mode = EdgeBevelMode::Width);
    assert_eq!(counts(&width), (12, 7));
    assert!(find(&width, [H, H + 0.070711, H]).is_some());
    assert!(find(&width, [H, H + 0.070711 / 2., H]).is_some());
    for shape in [EdgeBevelShape::Square, EdgeBevelShape::Sharp] {
        let one_row = with(&|s| s.options.shape = shape);
        assert_eq!(counts(&one_row), (10, 6));
        assert!(find(&one_row, [H, 0.6, H]).is_some());
    }
    let plain = with(&|_| ());
    assert_eq!(with(&|s| s.depth = 50.), plain);
    assert_eq!(with(&|s| s.options.parallel = false), plain);
    let material = with(&|s| {
        s.options.use_material = true;
        s.options.material = "Trim".into();
    });
    let names: Vec<&str> = material.faces.iter().map(|f| f.material.as_str()).collect();
    assert_eq!(names[..5], ["Paint"; 5]);
    assert_eq!(names[5..], ["Trim"; 2]);
}

/// EBC-Q-BEX2: Mitering does nothing on a rim edge; beside a chamfer its
/// line carries on through the flap.
#[test]
fn mitering_leaves_a_rim_edge_alone() {
    let cube = open_cube(0.);
    let mut s = settings();
    s.options.support = 0.05;
    assert_eq!(
        run(&cube, &[FRONT_RIM], &s).mesh,
        run(&cube, &[FRONT_RIM], &settings()).mesh
    );
    let both = run(&cube, &[FRONT_RIM, UPRIGHT], &s).mesh;
    assert!(find(&both, [0.35, H, H]).is_some());
    assert!(find(&both, [0.35, 0.6, H]).is_some());
    s.width = 0.;
    assert_eq!(run(&cube, &[FRONT_RIM], &s).mesh, cube);
}

#[test]
fn off_leaves_rim_edges_alone() {
    let cube = open_cube(0.);
    let mut s = settings();
    s.options.boundary_extend = false;
    for edges in [&[FRONT_RIM][..], &[FRONT_RIM, SIDE_RIM], &ALL_RIMS] {
        assert_eq!(run(&cube, edges, &s).mesh, cube);
    }
    // EBC-Q-BEX1: with another edge selected the rim edge is skipped.
    for other in [UPRIGHT, (0, 1)] {
        assert_eq!(
            run(&cube, &[FRONT_RIM, other], &s).mesh,
            run(&cube, &[other], &s).mesh
        );
    }
}

/// Every edge of an open mesh, as with nothing selected.
#[test]
fn every_edge_of_an_open_cube() {
    let cube = open_cube(0.);
    let edges = cube.edges();
    let r = run(&cube, &edges, &settings());
    assert!(find(&r.mesh, [0.4, 0.6, H]).is_some());
    assert!(r.selected_after.is_empty());
}

#[test]
fn edge_bevel_still_refuses_a_rim_edge() {
    let s = EdgeBevelSettings {
        chamfer: false,
        ..settings()
    };
    let error = edge_bevel_with(&open_cube(0.), &[FRONT_RIM], &s, None).unwrap_err();
    assert!(error.contains("between two polygons"), "{error}");
}

/// A falloff scales the flap's height as it does a chamfer's width; where it
/// is zero the flap closes on the rim.
#[test]
fn a_falloff_scales_the_height() {
    let mut weights = [1.; 4];
    weights[1] = 0.;
    let grown = edge_bevel_with(&square(), &[(0, 1)], &settings(), Some(&weights))
        .unwrap()
        .mesh;
    grown.validate().unwrap();
    assert_added(&square(), &grown, &[[-H, -0.55, 0.], [-H, -0.6, 0.]]);
    assert!(grown.faces[1..].iter().all(|f| f.vertices.len() == 3));
    let none = edge_bevel_with(&square(), &[(0, 1)], &settings(), Some(&[0.; 4])).unwrap();
    assert_eq!(none.mesh, square());
}

/// Sets, UV rows and the other per-polygon records stay in step.
#[test]
fn the_flap_joins_its_polygons_sets() {
    let mut source = square();
    source
        .attributes
        .polygon_sets
        .insert("Sheet".into(), [0].into());
    source.uv_maps.insert(
        "Texture".into(),
        vec![vec![Some(glam::DVec2::new(0.25, 0.5)); 4]],
    );
    let grown = run(&source, &[(0, 1)], &settings()).mesh;
    assert_eq!(
        grown.attributes.polygon_sets["Sheet"]
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        [0, 1, 2]
    );
    let rows = &grown.uv_maps["Texture"];
    assert_eq!(rows[0], source.uv_maps["Texture"][0]);
    assert_eq!(rows[1..], [vec![None; 4], vec![None; 4]]);
}

/// The whole tool: it starts on a rim edge, previews, drops, undoes,
/// redoes, saves and cancels, and remembers the tick box.
#[test]
fn the_tool_previews_drops_undoes_and_saves() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = open_cube(0.).into();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    e.scene.selection.edges = vec![FRONT_RIM].into();
    let before = e.scene.clone();
    let preview = |e: &mut Editor, extend: bool| {
        let mut p = e.session.live.as_ref().unwrap().params.clone();
        p.chamfer.offset = 0.1;
        p.chamfer.segments = 2;
        p.edge_bevel.boundary_extend = extend;
        e.dispatch(Command::Preview(p)).unwrap();
        counts(&e.scene.active().unwrap().mesh)
    };
    e.dispatch(Command::Activate(Tool::EdgeChamfer)).unwrap();
    let first = &e.session.live.as_ref().unwrap().params;
    assert!(first.edge_bevel.boundary_extend);
    assert_eq!(preview(&mut e, true), (12, 7));
    assert_eq!(preview(&mut e, false), (8, 5));
    assert_eq!(preview(&mut e, true), (12, 7));
    e.dispatch(Command::Drop).unwrap();
    let after = e.scene.clone();
    assert_eq!(after.selection.edges.to_vec(), [FRONT_RIM]);
    let reopened = persistence::decode(&persistence::encode(&after).unwrap()).unwrap();
    assert_eq!(
        reopened.active().unwrap().mesh.faces,
        after.active().unwrap().mesh.faces
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene, after);
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Activate(Tool::EdgeChamfer)).unwrap();
    preview(&mut e, false);
    e.dispatch(Command::Cancel).unwrap();
    assert_eq!(e.scene, before);
}

/// Options saved before Boundary Extend existed read as on, the default.
#[test]
fn older_saved_options_read_as_on() {
    let mut saved = serde_json::to_value(EdgeBevelOptions::default()).unwrap();
    saved.as_object_mut().unwrap().remove("boundary_extend");
    let read: EdgeBevelOptions = serde_json::from_value(saved).unwrap();
    assert!(read.boundary_extend);
}
