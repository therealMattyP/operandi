//! Tubes along selected edges and straight tubes (#3122, our own design).
use glam::DVec3;
use operandi_core::*;

/// An editor on a 2 m cube in Edge mode with `edges` selected, given by
/// their ends' places.
fn cube_with(edges: &[(DVec3, DVec3)]) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let mut mesh = Mesh::default();
    for i in 0..8 {
        let side = |bit: i32| if i & bit == 0 { -1. } else { 1. };
        mesh.vertices.push(DVec3::new(side(1), side(2), side(4)));
    }
    for ids in [
        [0, 4, 6, 2],
        [1, 3, 7, 5],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 2, 3, 1],
        [4, 5, 7, 6],
    ] {
        mesh.faces.push(Face {
            vertices: ids.to_vec(),
            uv: None,
            material: "Default".into(),
            smooth: false,
            part: None,
            material_label: None,
        });
    }
    let id = e.scene.selection.item.unwrap();
    e.scene.item_mut(id).unwrap().mesh = mesh.into();
    e.scene.selection.mode = Mode::Edge;
    pick(&mut e, edges);
    e
}
fn pick(e: &mut Editor, edges: &[(DVec3, DVec3)]) {
    let mesh = e.scene.active().unwrap().mesh.clone();
    let id = |p: DVec3| mesh.vertices.iter().position(|&v| v == p).unwrap() as u32;
    let ids: Vec<(u32, u32)> = edges
        .iter()
        .map(|&(a, b)| (id(a).min(id(b)), id(a).max(id(b))))
        .collect();
    e.scene.selection.edges = ids.into();
}
fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}
fn top() -> Vec<(DVec3, DVec3)> {
    let p = [
        v(-1., 1., -1.),
        v(1., 1., -1.),
        v(1., 1., 1.),
        v(-1., 1., 1.),
    ];
    (0..4).map(|i| (p[i], p[(i + 1) % 4])).collect()
}
/// Starts Tube and takes the edges, with `sides` and `radius`.
fn along(e: &mut Editor, sides: u32, radius: f64) -> TubeParameters {
    e.dispatch(Command::ArmShape(ShapeKind::Tube)).unwrap();
    let base = TubeParameters {
        sides,
        radius,
        ..Default::default()
    };
    let tube = e.tube_along_edges(&base).unwrap();
    e.dispatch(Command::ConfigureShape(ShapeParameters::Tube(tube.clone())))
        .unwrap();
    tube
}
fn preview(e: &Editor) -> Mesh {
    e.session.shape.as_ref().unwrap().preview.clone().unwrap()
}
/// Distance from `p` to the line through `a` and `b`.
fn from_line(p: DVec3, a: DVec3, b: DVec3) -> f64 {
    let d = (b - a).normalize();
    ((p - a) - d * (p - a).dot(d)).length()
}
/// Every wall point lies on a round pipe: `radius` from both edges it joins.
fn is_round(mesh: &Mesh, points: &[DVec3], closed: bool, sides: usize, radius: f64) {
    let n = points.len();
    assert_eq!(mesh.vertices.len(), n * sides);
    for (k, ring) in mesh.vertices.chunks(sides).enumerate() {
        for &p in ring {
            if closed || k + 1 < n {
                let d = from_line(p, points[k], points[(k + 1) % n]);
                assert!((d - radius).abs() < 1e-9, "ring {k}: {d}");
            }
            if closed || k > 0 {
                let d = from_line(p, points[(k + n - 1) % n], points[k]);
                assert!((d - radius).abs() < 1e-9, "ring {k}: {d}");
            }
        }
    }
}

#[test]
fn a_loop_of_edges_gives_one_closed_tube_with_clean_corners() {
    let mut e = cube_with(&top());
    let tube = along(&mut e, 8, 0.1);
    assert!(tube.closed && tube.more.is_empty());
    assert_eq!((tube.points.len(), tube.segments), (4, 1));
    let mesh = preview(&e);
    assert_eq!(mesh.faces.len(), 4 * 8, "one row per edge, no caps");
    is_round(&mesh, &tube.points, true, 8, 0.1);
    // It adds to the mesh as one undo step; the cube stays.
    e.dispatch(Command::Drop).unwrap();
    let counts = |e: &Editor| e.scene.active().unwrap().mesh.faces.len();
    assert_eq!(counts(&e), 6 + 32);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(counts(&e), 6);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(counts(&e), 6 + 32);
}

#[test]
fn separate_runs_give_separate_tubes_and_open_ones_keep_their_caps() {
    let mut edges = top();
    edges.push((v(-1., -1., -1.), v(1., -1., -1.)));
    edges.push((v(1., -1., -1.), v(1., -1., 1.)));
    let mut e = cube_with(&edges);
    let tube = along(&mut e, 6, 0.1);
    let closed: Vec<(usize, bool)> = tube.paths().map(|(p, c)| (p.len(), c)).collect();
    assert_eq!(closed, [(4, true), (3, false)]);
    assert!(tube.caps);
    // 4 rows round the loop, 2 along the open run and its 2 caps.
    assert_eq!(preview(&e).faces.len(), 4 * 6 + 2 * 6 + 2);
}

#[test]
fn it_follows_a_moved_item_and_a_tilted_work_plane() {
    let mut e = cube_with(&top());
    let id = e.scene.selection.item.unwrap();
    e.scene.item_mut(id).unwrap().transform.translation = v(5., 0., 0.);
    e.scene.workplane.center = v(0., 2., 0.);
    e.scene.workplane.rotation = Some(glam::DQuat::from_rotation_x(0.5));
    e.scene.workplane.fixed = true;
    let tube = along(&mut e, 8, 0.1);
    let world: Vec<DVec3> = (tube.points.iter())
        .map(|&p| e.scene.workplane_origin_frame().transform_point3(p))
        .collect();
    for (p, (a, _)) in world.iter().zip(top()) {
        assert!(p.distance(a + v(5., 0., 0.)) < 1e-9, "{p}");
    }
    is_round(&preview(&e), &world, true, 8, 0.1);
}

#[test]
fn symmetry_does_not_double_a_tube_on_both_sides() {
    let mut edges = vec![
        (v(-1., -1., -1.), v(-1., -1., 1.)),
        (v(1., -1., -1.), v(1., -1., 1.)),
    ];
    for both in [true, false] {
        let mut e = cube_with(&edges);
        e.dispatch(Command::Symmetry(Symmetry::x())).unwrap();
        along(&mut e, 5, 0.1);
        // Both sides are there either way: picked, or mirrored.
        assert_eq!(preview(&e).faces.len(), 2 * 7, "both picked: {both}");
        edges.pop();
    }
    // A loop across the plane is its own mirror image.
    let mut e = cube_with(&top());
    e.dispatch(Command::Symmetry(Symmetry::x())).unwrap();
    along(&mut e, 5, 0.1);
    assert_eq!(preview(&e).faces.len(), 4 * 5);
}

#[test]
fn without_edges_it_says_what_to_do_and_changes_nothing() {
    let mut e = cube_with(&[]);
    assert!(!e.has_tube_edges());
    let base = TubeParameters::default();
    assert!(e.tube_along_edges(&base).unwrap_err().contains("Edge mode"));
    // Edges picked before, but another mode now.
    pick(&mut e, &top());
    assert!(e.has_tube_edges());
    e.scene.selection.mode = Mode::Vertex;
    assert!(!e.has_tube_edges() && e.tube_along_edges(&base).is_err());
}

/// A loop that isn't flat: the rows share the turn, so none is twisted much.
#[test]
fn a_bent_loop_closes_without_a_twisted_row() {
    let points = vec![
        v(-1., 0., -1.),
        v(1., 1., -1.),
        v(1., 0., 1.),
        v(0., 2., 1.5),
        v(-1., 1., 1.),
    ];
    let tube = TubeParameters {
        points: points.clone(),
        closed: true,
        straight: true,
        segments: 1,
        sides: 12,
        radius: 0.05,
        ..Default::default()
    };
    let mesh = tube_geometry(&tube).unwrap();
    is_round(&mesh, &points, true, 12, 0.05);
    let turn = |k: usize| {
        let (a, b) = (mesh.vertices[k * 12], mesh.vertices[(k + 1) % 5 * 12]);
        let d = (points[(k + 1) % 5] - points[k]).normalize();
        let across = |p: DVec3, c: DVec3| {
            let o = p - c;
            (o - d * o.dot(d)).normalize()
        };
        across(a, points[k])
            .dot(across(b, points[(k + 1) % 5]))
            .clamp(-1., 1.)
            .acos()
    };
    let turns: Vec<f64> = (0..5).map(turn).collect();
    let (low, high) = (
        turns.iter().copied().fold(f64::MAX, f64::min),
        turns.iter().copied().fold(0., f64::max),
    );
    assert!(high - low < 1e-6, "{turns:?}");
}

/// A profile whose steps miss the corners still gets a ring at each.
#[test]
fn a_profile_never_cuts_a_corner() {
    let points = vec![v(0., 0., 0.), v(3., 0., 0.), v(3., 1., 0.), v(3., 1., 4.)];
    for repeat in [true, false] {
        let tube = TubeParameters {
            points: points.clone(),
            straight: true,
            segments: 3,
            sides: 8,
            profile: TubeProfile {
                shape: Some(ProfileShape::ALL[1].into()),
                repeat,
                ..Default::default()
            },
            ..Default::default()
        };
        let mesh = tube_geometry(&tube).unwrap();
        for &p in &points {
            let near = (mesh.vertices.chunks(8))
                .any(|r| (r.iter().sum::<DVec3>() / 8.).distance(p) < 1e-6);
            assert!(near, "no ring at {p}, repeat {repeat}");
        }
    }
}

#[test]
fn points_are_numbered_through_all_the_tubes() {
    let p = |x: f64| v(x, 0., 0.);
    let mut t = TubeParameters {
        points: vec![p(0.), p(1.)],
        more: vec![TubePath {
            points: vec![p(5.), p(6.), p(7.)],
            closed: true,
        }],
        ..Default::default()
    };
    let xs = |t: &TubeParameters| t.all_points().map(|p| p.x).collect::<Vec<_>>();
    // After the first tube's last point, not before the second's first.
    assert_eq!(t.insert_point(Some(1), p(2.)), 2);
    assert_eq!((t.points.len(), xs(&t)[2]), (3, 2.));
    assert_eq!(t.insert_point(None, p(8.)), 6);
    assert_eq!(t.more[0].points.len(), 4);
    *t.point_mut(3).unwrap() = p(4.);
    assert_eq!(xs(&t), [0., 1., 2., 4., 6., 7., 8.]);
    assert!(!t.closed_at(2) && t.closed_at(3));
    // "And every later one" stops at the tube's end.
    t.remove_point(2, true);
    assert_eq!(xs(&t), [0., 1., 4., 6., 7., 8.]);
    // A tube left without a span goes; the next one takes its place.
    t.remove_point(0, false);
    assert_eq!((xs(&t), t.closed), (vec![4., 6., 7., 8.], true));
    assert!(t.more.is_empty());
    // One tube alone keeps its last point, as while drawing.
    t.remove_point(1, true);
    assert_eq!(xs(&t), [4.]);
    t.remove_point(0, false);
    assert_eq!(t.point_count(), 0);
}

/// A new start forgets every tube's points and keeps the settings, and old
/// saved settings still read.
#[test]
fn the_next_tube_starts_empty() {
    let mut edges = top();
    edges.push((v(-1., -1., -1.), v(1., -1., -1.)));
    let mut e = cube_with(&edges);
    along(&mut e, 7, 0.1);
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::ArmShape(ShapeKind::Tube)).unwrap();
    let ShapeParameters::Tube(t) = &e.session.shape.as_ref().unwrap().requested else {
        panic!("not a tube");
    };
    assert_eq!((t.point_count(), t.more.len(), t.sides), (0, 0, 7));
    // A tube drawn by hand next isn't closed or straight because of them.
    let drawn = (t.closed, t.straight, t.caps, t.segments);
    assert_eq!(drawn, (false, false, true, 10));
    let old: TubeParameters = serde_json::from_str(r#"{"radius":0.3}"#).unwrap();
    assert!(!old.straight && old.more.is_empty());
}
