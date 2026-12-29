//! Edge Chamfer's Stop At Edge (CSE-01..08, issue #2593): the whole chamfer
//! stops where the first two sliding points meet on an unselected edge.
use glam::DVec3;
use operandi_core::*;

fn mesh(points: &[[f64; 3]], polygons: &[&[u32]]) -> Mesh {
    let faces = polygons.iter().map(|vertices| Face {
        vertices: vertices.to_vec(),
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    });
    let mesh = Mesh {
        vertices: points.iter().map(|&p| DVec3::from_array(p)).collect(),
        faces: faces.collect(),
        ..Default::default()
    };
    mesh.validate().unwrap();
    mesh
}

/// A prism standing on `floor` (counter-clockwise seen from above is
/// `floor` in reverse order): bottom points 0..n, top points n..2n.
fn prism(floor: &[[f64; 2]], height: f64) -> Mesh {
    let n = floor.len() as u32;
    let mut points: Vec<[f64; 3]> = floor.iter().map(|&[x, z]| [x, 0., z]).collect();
    points.extend(floor.iter().map(|&[x, z]| [x, height, z]));
    let mut polygons: Vec<Vec<u32>> = vec![(0..n).rev().collect(), (n..2 * n).collect()];
    for i in 0..n {
        let j = (i + 1) % n;
        polygons.push(vec![i, j, j + n, i + n]);
    }
    let polygons: Vec<&[u32]> = polygons.iter().map(|p| p.as_slice()).collect();
    mesh(&points, &polygons)
}

fn box_of(x: f64, y: f64, z: f64) -> Mesh {
    prism(&[[0., 0.], [0., z], [x, z], [x, 0.]], y)
}

/// The reporter's shape: a 1 m cube, one upright edge cut off to a face 0.3
/// wide between points 2 and 3.
fn cut_cube() -> Mesh {
    let cut = 0.3 / 2f64.sqrt();
    prism(
        &[[0., 0.], [0., 1.], [1. - cut, 1.], [1., 1. - cut], [1., 0.]],
        1.,
    )
}

fn joined(mut a: Mesh, b: Mesh) -> Mesh {
    let first = a.vertices.len() as u32;
    let moved = b.vertices.iter().map(|&p| p + DVec3::X * 5.);
    let points: Vec<_> = moved.collect();
    a.vertices.extend(points);
    for mut face in b.faces.iter().cloned() {
        face.vertices.iter_mut().for_each(|v| *v += first);
        a.faces.push(face);
    }
    a
}

fn settings(width: f64) -> EdgeBevelSettings {
    EdgeBevelSettings {
        width,
        rows: 1,
        depth: 100.,
        chamfer: true,
        options: Default::default(),
    }
}

fn chamfer(mesh: &Mesh, edges: &[(u32, u32)], settings: &EdgeBevelSettings) -> Mesh {
    let made = edge_bevel_with(mesh, edges, settings, None).unwrap().mesh;
    made.validate().unwrap();
    made
}

/// Below `limit` nothing is held; at it and far past it the shape is the
/// same, with `at` points and polygons (`before` just under it).
#[track_caller]
fn stops(
    mesh: &Mesh,
    edges: &[(u32, u32)],
    limit: f64,
    before: Option<(usize, usize)>,
    at: (usize, usize),
) {
    let count = |m: &Mesh| (m.vertices.len(), m.faces.len());
    let under = chamfer(mesh, edges, &settings(limit * 0.99));
    if let Some(before) = before {
        assert_eq!(count(&under), before, "just before the limit");
    }
    let held = chamfer(mesh, edges, &settings(limit * 5.));
    assert_eq!(count(&held), at, "past the limit");
    let mut weld = settings(limit * 3.);
    weld.options.auto_weld = true;
    assert_eq!(chamfer(mesh, edges, &weld).vertices, held.vertices);
    // The held shape is the one the points were heading for.
    let near = chamfer(mesh, edges, &settings(limit * (1. - 1e-6)));
    for p in &held.vertices {
        assert!(near.vertices.iter().any(|q| q.distance(*p) < 1e-5), "{p}");
    }
}

#[test]
fn the_reported_shape_stops_where_the_upright_edges_meet() {
    let m = cut_cube();
    let uprights = [(2, 7), (3, 8)];
    stops(&m, &uprights, 0.15, Some((14, 9)), (12, 8));
    let all = [(2, 7), (3, 8), (7, 8), (6, 7), (8, 9)];
    stops(&m, &all, 0.15, Some((18, 14)), (16, 13));
}

#[test]
fn parallel_edges_meet_in_the_middle_and_a_single_one_runs_to_the_end() {
    // The top's two long edges, 0.4 apart.
    let m = box_of(1., 1., 0.4);
    let (left, right) = ((4, 7), (5, 6));
    stops(&m, &[left, right], 0.2, None, (10, 7));
    stops(&m, &[left], 0.4, None, (8, 6));
    let low = box_of(1., 0.15, 0.4);
    stops(&low, &[left, right], 0.15, None, (8, 6));
}

#[test]
fn the_tightest_strip_holds_every_shell() {
    let one = joined(box_of(1., 1., 0.1), box_of(1., 1., 1.));
    stops(&one, &[(4, 7), (12, 15)], 0.1, None, (18, 13));
}

#[test]
fn three_edges_at_a_corner_stop_at_the_far_corners() {
    stops(
        &box_of(1., 1., 1.),
        &[(6, 5), (6, 7), (6, 2)],
        1.,
        None,
        (4, 4),
    );
}

#[test]
fn slanted_edges_use_up_their_length_faster() {
    // The face between the uprights narrows from 0.3 at the top to 0.1.
    let mut m = cut_cube();
    let middle = (m.vertices[2] + m.vertices[3]) / 2.;
    for v in [2, 3] {
        m.vertices[v] = middle + (m.vertices[v] - middle) / 3.;
    }
    let edges = [(2, 7), (3, 8)];
    let face = m
        .faces
        .iter()
        .position(|f| f.vertices == [2, 3, 8, 7])
        .unwrap();
    let points: Vec<DVec3> = m.faces[face]
        .vertices
        .iter()
        .map(|&v| m.vertices[v as usize])
        .collect();
    let (along, up) = (
        (points[1] - points[0]).normalize(),
        (points[3] - points[0]).normalize(),
    );
    let limit = 0.1 * along.cross(up).length() / 2.;
    assert!((limit - 0.0498).abs() < 5e-5, "{limit}");
    stops(&m, &edges, limit, None, (13, 9));
}

#[test]
fn segments_and_parallel_off_keep_the_rule() {
    let m = cut_cube();
    let edges = [(2, 7), (3, 8)];
    let mut rounded = settings(9.);
    rounded.rows = 4;
    let far = chamfer(&m, &edges, &rounded);
    rounded.width = 0.15;
    assert_eq!(far, chamfer(&m, &edges, &rounded));
    let mut along = settings(9.);
    along.options.parallel = false;
    assert_eq!(
        chamfer(&m, &edges, &along).vertices.len(),
        chamfer(&m, &edges, &settings(9.)).vertices.len()
    );
}

#[test]
fn every_edge_of_a_mesh_has_no_limit() {
    let m = box_of(1., 1., 1.);
    let all: Vec<_> = m.edges().into_iter().collect();
    let under = chamfer(&m, &all, &settings(0.3));
    assert!(chamfer(&m, &all, &settings(0.4)).vertices != under.vertices);
}

/// The number typed stays; undo and drop work on the held shape.
#[test]
fn the_tool_keeps_the_typed_offset() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = cut_cube().into();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    e.scene.selection.edges = vec![(2, 7), (3, 8)].into();
    let before = e.scene.active().unwrap().mesh.clone();
    e.dispatch(Command::Activate(Tool::EdgeChamfer)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.chamfer.offset = 5.;
    e.dispatch(Command::Preview(p)).unwrap();
    assert_eq!(e.session.live.as_ref().unwrap().params.chamfer.offset, 5.);
    assert_eq!(e.scene.active().unwrap().mesh.vertices.len(), 12);
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh.vertices.len(), 12);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh.vertices, before.vertices);
}

/// Counts at `width` with `change` made to the settings.
fn counts(
    mesh: &Mesh,
    edges: &[(u32, u32)],
    width: f64,
    change: impl Fn(&mut EdgeBevelOptions),
) -> (usize, usize) {
    let mut s = settings(width);
    change(&mut s.options);
    let made = chamfer(mesh, edges, &s);
    (made.vertices.len(), made.faces.len())
}

fn has_point(mesh: &Mesh, at: [f64; 3]) -> bool {
    let at = DVec3::from_array(at);
    mesh.vertices.iter().any(|p| p.distance(at) < 1e-6)
}

/// CSE-03: at different speeds each point has half the edge, so the shape
/// holds before the two meet.
#[test]
fn points_at_different_speeds_hold_before_they_meet() {
    // The front uprights 0.4 apart at the floor; the right one leans out.
    let mut m = box_of(0.4, 1., 1.);
    let lean: f64 = 0.6;
    m.vertices[6].x += lean;
    m.vertices[7].x += lean;
    m.validate().unwrap();
    // Points 1 and 2 on the floor's front edge, 5 and 6 above them.
    let edges = [(1, 5), (2, 6)];
    let fastest = (1. + lean * lean).sqrt();
    let limit = 0.2 / fastest;
    assert!((limit - 0.1715).abs() < 5e-5, "{limit}");
    let held = chamfer(&m, &edges, &settings(1.));
    assert_eq!(
        held.vertices,
        chamfer(&m, &edges, &settings(limit)).vertices
    );
    assert!(
        has_point(&held, [limit, 0., 1.]),
        "the slower one stops short"
    );
    assert!(has_point(&held, [0.2, 0., 1.]));
}

/// CSE-02: an edge between two selected ones, at 45° to one of them: the
/// point goes the shorter way, the faster one sets the limit.
#[test]
fn a_point_between_two_speeds_goes_the_slower_way() {
    // Edge 0-1 (0.8 long, along Z) between a front polygon where the
    // selected 0-2 is square to it and a side polygon where 0-3 is at 45°.
    let m = mesh(
        &[
            [0., 0., 0.],
            [0., 0., 0.8],
            [3., 0., 0.],
            [0., -3., -3.],
            [3., 0., 0.8],
            [0., -3., 0.8],
        ],
        &[
            &[0, 1, 4, 2],
            &[0, 3, 5, 1],
            &[0, 2, 3],
            &[1, 5, 4],
            &[2, 4, 5, 3],
        ],
    );
    let edges = [(0, 2), (0, 3)];
    let limit = 0.8 / 2f64.sqrt();
    for (offset, at) in [(0.05, 0.05), (0.5544, 0.5544), (0.6, limit), (3., limit)] {
        let made = chamfer(&m, &edges, &settings(offset));
        assert!(has_point(&made, [0., 0., at]), "Offset {offset}");
    }
}

/// CSE-09.
#[test]
fn with_stop_off_points_cross_and_a_lone_one_stops_at_the_end() {
    let m = box_of(1., 1., 0.4);
    let off = |o: &mut EdgeBevelOptions| o.stop_at_edge = false;
    assert_eq!(counts(&m, &[(4, 7)], 0.39, off), (10, 7));
    assert_eq!(counts(&m, &[(4, 7)], 0.41, off), (8, 6));
    let both = [(4, 7), (5, 6)];
    assert_eq!(counts(&m, &both, 0.3, off), (12, 8));
    let mut s = settings(0.3);
    s.options.stop_at_edge = false;
    let crossed = chamfer(&m, &both, &s);
    assert!(has_point(&crossed, [0., 1., 0.3]) && has_point(&crossed, [0., 1., 0.1]));
}

/// CSE-10: every point stops by itself.
#[test]
fn in_mode_width_each_point_stops_by_itself() {
    let width = |o: &mut EdgeBevelOptions| o.mode = EdgeBevelMode::Width;
    let square = 0.5f64.sqrt();
    let m = joined(box_of(1., 1., 0.1), box_of(1., 1., 1.));
    let edges = [(4, 7), (12, 15)];
    let mut s = settings(0.5);
    width(&mut s.options);
    let made = chamfer(&m, &edges, &s);
    assert!(
        has_point(&made, [5., 1., 0.5 * square]),
        "the roomy one goes on"
    );
    let two = box_of(1., 1., 0.4);
    let both = [(4, 7), (5, 6)];
    assert_eq!(counts(&two, &both, 0.19 / square, width), (12, 8));
    assert_eq!(counts(&two, &both, 0.9, width), (10, 7));
}

/// CSE-11: held where the first weighted point has used up its room.
#[test]
fn a_falloff_holds_where_its_first_point_stops() {
    let m = box_of(1., 1., 0.4);
    let both = [(4, 7), (5, 6)];
    let mut weights = vec![0.4; 8];
    weights[4] = 0.8;
    weights[7] = 0.8;
    let made = |offset| {
        let s = settings(offset);
        edge_bevel_with(&m, &both, &s, Some(&weights)).unwrap().mesh
    };
    assert!(has_point(&made(0.2), [0., 1., 0.16]));
    let held = made(2.);
    assert!(has_point(&held, [0., 1., 0.2]) && has_point(&held, [0., 1., 0.3]));
    assert_eq!(held.vertices, made(0.25).vertices);
}

/// CSE-12, CSE-13: a rim edge counts in the limit, but its flap grows on.
#[test]
fn a_rim_holds_the_edges_beside_it_while_its_flap_grows() {
    // A box 0.3 high without its lid; the front's rim and bottom edge.
    let mut m = box_of(1., 0.3, 1.);
    m.faces.remove(1);
    let (rim, bottom) = ((5, 6), (1, 2));
    let made = chamfer(&m, &[rim, bottom], &settings(0.5));
    assert!(has_point(&made, [0., 0.15, 1.]), "the bottom edge holds");
    assert!(has_point(&made, [0., 0.8, 1.]), "the flap doesn't");
    let mut off = settings(0.5);
    off.options.boundary_extend = false;
    let made = chamfer(&m, &[rim, bottom], &off);
    assert!(has_point(&made, [0., 0.15, 1.]) && !has_point(&made, [0., 0.8, 1.]));
    // The rim alone has no limit.
    assert!(has_point(
        &chamfer(&m, &[rim], &settings(5.)),
        [0., 5.3, 1.]
    ));
}

/// CSE-07 leaves this open (EBC-Q-CSE1): refused as before, never turned
/// inside out.
#[test]
fn a_closed_loop_round_one_polygon_is_still_refused_where_it_would_turn_over() {
    let m = box_of(1., 1., 0.5);
    let top = [(4, 5), (5, 6), (6, 7), (4, 7)];
    chamfer(&m, &top, &settings(0.2));
    assert!(edge_bevel_with(&m, &top, &settings(0.6), None).is_err());
}

/// Mitering above 0: the main points hold (its extra lines have no measured
/// rule, EBC-Q-CSE2).
#[test]
fn mitering_holds_the_main_points() {
    let m = box_of(1., 1., 1.);
    let mitred = |offset| {
        let mut s = settings(offset);
        s.options.support = 0.05;
        chamfer(&m, &[(4, 7), (5, 6)], &s)
    };
    assert!(has_point(&mitred(0.3), [0., 1., 0.3]));
    assert_eq!(mitred(0.8).vertices, mitred(0.5).vertices);
}
