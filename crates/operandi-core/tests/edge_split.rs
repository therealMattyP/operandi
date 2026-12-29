//! Edge Split's Gap and Cap Sections (spec MTS-03, MTS-04): the measured
//! shapes, the one deliberate difference, history and refusals.
use glam::DVec3;
use operandi_core::*;

const GAP: EdgeSplitOptions = EdgeSplitOptions {
    caps: false,
    gap: 0.1,
};
const CAPS: EdgeSplitOptions = EdgeSplitOptions {
    caps: true,
    gap: 0.,
};
const BOTH: EdgeSplitOptions = EdgeSplitOptions {
    caps: true,
    gap: 0.1,
};

fn build(vertices: Vec<DVec3>, faces: Vec<Vec<u32>>) -> Mesh {
    Mesh {
        vertices,
        faces: faces
            .into_iter()
            .map(|vertices| Face {
                vertices,
                uv: None,
                material: "Default".into(),
                smooth: false,
                part: None,
                material_label: None,
            })
            .collect(),
        ..Default::default()
    }
}

/// Quads between the given columns and rows, in z = 0, facing +Z.
fn grid(xs: &[f64], ys: &[f64]) -> Mesh {
    let w = xs.len() as u32;
    let points = ys
        .iter()
        .flat_map(|&y| xs.iter().map(move |&x| DVec3::new(x, y, 0.)))
        .collect();
    let mut quads = Vec::new();
    for j in 0..ys.len() as u32 - 1 {
        for i in 0..w - 1 {
            let a = w * j + i;
            quads.push(vec![a, a + 1, a + w + 1, a + w]);
        }
    }
    build(points, quads)
}

fn unit_grid() -> Mesh {
    grid(&[-2., -1., 0., 1., 2.], &[-2., -1., 0., 1., 2.])
}

fn at(m: &Mesh, p: [f64; 3]) -> u32 {
    let p = DVec3::from_array(p);
    m.vertices
        .iter()
        .position(|q| q.distance(p) < 1e-9)
        .unwrap() as u32
}

/// The edges along `points` (z = 0).
fn path(m: &Mesh, points: &[[f64; 2]]) -> Vec<(u32, u32)> {
    let ids: Vec<u32> = points.iter().map(|&[x, y]| at(m, [x, y, 0.])).collect();
    ids.windows(2).map(|w| (w[0], w[1])).collect()
}

fn split(m: &Mesh, edges: &[(u32, u32)], o: EdgeSplitOptions) -> Mesh {
    let out = edge_split_geometry(m, edges, o).unwrap();
    out.validate().unwrap();
    assert!(
        out.used_points().iter().all(|&used| used),
        "no loose points"
    );
    out
}

#[track_caller]
fn has(m: &Mesh, points: &[[f64; 3]]) {
    for &p in points {
        assert!(
            m.vertices
                .iter()
                .any(|q| q.distance(DVec3::from_array(p)) < 1e-5),
            "no point at {p:?} in {:?}",
            m.vertices
        );
    }
}
#[track_caller]
fn has2(m: &Mesh, points: &[[f64; 2]]) {
    let points: Vec<_> = points.iter().map(|&[x, y]| [x, y, 0.]).collect();
    has(m, &points);
}

fn cube() -> Mesh {
    Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap()
}
fn top_edges(m: &Mesh) -> Vec<(u32, u32)> {
    let high = |v: u32| m.vertices[v as usize].y > 0.4;
    let edges = m.edges();
    edges
        .into_iter()
        .filter(|&(a, b)| high(a) && high(b))
        .collect()
}

#[test]
fn runs_open_except_where_they_stop_inside() {
    let m = grid(&[0., 1., 2., 3.], &[0., 1., 2., 3.]);
    let two = path(&m, &[[1., 0.], [1., 1.], [1., 2.]]);
    let out = split(&m, &two, GAP);
    assert_eq!(out.vertices.len(), 18);
    has2(
        &out,
        &[[0.95, 0.], [1.05, 0.], [0.95, 1.], [1.05, 1.], [1., 2.]],
    );
    let three = path(&m, &[[1., 0.], [1., 1.], [1., 2.], [1., 3.]]);
    assert_eq!(split(&m, &three, GAP).vertices.len(), 20);
    // Nothing comes apart: an inside edge, a border edge, a cube edge.
    for edge in [[[1., 1.], [2., 1.]], [[1., 0.], [2., 0.]]] {
        assert_eq!(split(&m, &path(&m, &edge), BOTH), m);
    }
    assert_eq!(split(&cube(), &cube().edges()[..1], BOTH), cube());
}

#[test]
fn a_cross_opens_into_four_quads() {
    let m = grid(&[-1., 0., 1.], &[-1., 0., 1.]);
    let mut edges = path(&m, &[[-1., 0.], [0., 0.], [1., 0.]]);
    edges.extend(path(&m, &[[0., -1.], [0., 0.], [0., 1.]]));
    let out = split(&m, &edges, GAP);
    assert_eq!(out.vertices.len(), 16);
    let near = [-0.05, 0.05];
    let centre: Vec<_> = near.iter().flat_map(|&x| near.map(|y| [x, y])).collect();
    has2(&out, &centre);
}

/// The outside of a corner moves along one edge only (D1), as measured.
#[test]
fn a_loop_round_a_quad_moves_its_outside_corners_one_way() {
    let xs = [-1.5, -0.5, 0.5, 1.5];
    let m = grid(&xs, &xs);
    let round = [
        [-0.5, -0.5],
        [0.5, -0.5],
        [0.5, 0.5],
        [-0.5, 0.5],
        [-0.5, -0.5],
    ];
    let out = split(&m, &path(&m, &round), GAP);
    assert_eq!((out.vertices.len(), out.faces.len()), (20, 9));
    has2(
        &out,
        &[[-0.45, -0.45], [0.45, -0.45], [0.45, 0.45], [-0.45, 0.45]],
    );
    has2(
        &out,
        &[[-0.55, -0.5], [0.5, -0.55], [0.55, 0.5], [-0.5, 0.55]],
    );
    // Selection order and polygon order don't matter.
    let mut turned = m.clone();
    turned.faces.reverse();
    for f in &mut turned.faces {
        f.vertices.rotate_left(1);
    }
    let mut edges = path(&m, &round);
    edges.reverse();
    let other = split(&turned, &edges, GAP);
    for p in &out.vertices {
        has(&other, &[p.to_array()]);
    }
    // Flipped polygons pick the other edge.
    let mut flipped = m.clone();
    for f in &mut flipped.faces {
        f.vertices.reverse();
    }
    let other = split(&flipped, &path(&m, &round), GAP);
    has2(
        &other,
        &[[-0.5, -0.55], [0.55, -0.5], [0.5, 0.55], [-0.55, 0.5]],
    );
}

#[test]
fn open_turns_and_branches_follow_the_same_rule() {
    let m = unit_grid();
    let out = split(&m, &path(&m, &[[-1., 0.], [0., 0.], [0., 1.]]), GAP);
    has2(&out, &[[-0.05, 0.05], [0., -0.05], [-1., 0.], [0., 1.]]);
    assert_eq!(out.vertices.len(), m.vertices.len() + 1);
    let mut branch = path(&m, &[[-1., 0.], [0., 0.], [1., 0.]]);
    branch.extend(path(&m, &[[0., 0.], [0., 1.]]));
    let out = split(&m, &branch, GAP);
    has2(&out, &[[-0.05, 0.05], [0.05, 0.05], [0., -0.05]]);
    assert_eq!(out.vertices.len(), m.vertices.len() + 2);
}

#[test]
fn points_slide_along_the_edge_not_square_to_the_cut() {
    // The border rises 0.5 per 1 past the middle column.
    let mut m = grid(&[-1., 0., 1.], &[-1., 0., 1.]);
    m.vertices[6].y -= 0.5;
    m.vertices[8].y += 0.5;
    let out = split(&m, &path(&m, &[[0., -1.], [0., 0.], [0., 1.]]), GAP);
    has2(&out, &[[-0.044721, 0.977639], [0.044721, 1.02236]]);
    // Uneven neighbours: a fixed distance on both sides.
    let m = grid(&[-1., 0., 3.], &[-1., 0., 1.]);
    let out = split(&m, &path(&m, &[[0., -1.], [0., 0.], [0., 1.]]), GAP);
    has2(&out, &[[-0.05, 0.], [0.05, 0.], [-0.05, 1.], [0.05, 1.]]);
}

#[test]
fn a_wide_gap_stops_at_the_edges_ends_and_a_negative_one_is_zero() {
    let m = unit_grid();
    let run = path(&m, &[[-1., 0.], [0., 0.], [0., 1.]]);
    let wide = EdgeSplitOptions { gap: 3., ..GAP };
    let out = split(&m, &run, wide);
    has2(&out, &[[-1.5, 1.5], [0., -1.]]);
    let back = EdgeSplitOptions { gap: -0.1, ..GAP };
    assert_eq!(split(&m, &run, back), split(&m, &run, Default::default()));
    let bad = EdgeSplitOptions {
        gap: f64::NAN,
        ..GAP
    };
    assert!(edge_split_geometry(&m, &run, bad).is_err());
}

#[test]
fn caps_close_both_sides_of_a_loop_and_leave_open_runs() {
    let c = cube();
    let out = split(&c, &top_edges(&c), CAPS);
    assert_eq!(out.faces.len(), 8);
    let (lower, upper): (Vec<usize>, Vec<usize>) = (6..8).partition(|&f| out.normal(f).y > 0.);
    assert_eq!((lower.len(), upper.len()), (1, 1));
    // Every edge now lies between two polygons.
    assert!(out.edge_counts().values().all(|&n| n == 2));
    let xs = [-1.5, -0.5, 0.5, 1.5];
    let m = grid(&xs, &xs);
    let round = [
        [-0.5, -0.5],
        [0.5, -0.5],
        [0.5, 0.5],
        [-0.5, 0.5],
        [-0.5, -0.5],
    ];
    assert_eq!(split(&m, &path(&m, &round), CAPS).faces.len(), 11);
    let open = path(&m, &round[..4]);
    assert_eq!(split(&m, &open, CAPS), split(&m, &open, Default::default()));
}

/// D2, deliberate: each cap uses its side's own moved corners, and no
/// point stays behind at an original corner.
#[test]
fn caps_with_a_gap_use_the_moved_corners() {
    let c = cube();
    let out = split(&c, &top_edges(&c), BOTH);
    assert_eq!((out.vertices.len(), out.faces.len()), (12, 8));
    let mut heights = Vec::new();
    for f in &out.faces[6..] {
        let ps: Vec<DVec3> = f
            .vertices
            .iter()
            .map(|&v| out.vertices[v as usize])
            .collect();
        let (x, y) = (ps[0].x.abs(), ps[0].y);
        assert!(ps.iter().all(|p| (p.x.abs() - x).abs() < 1e-9
            && (p.z.abs() - x).abs() < 1e-9
            && (p.y - y).abs() < 1e-9));
        heights.push(((x * 100.).round() as i32, (y * 100.).round() as i32));
    }
    heights.sort();
    assert_eq!(heights, [(45, 50), (50, 45)]);
}

#[test]
fn caps_take_the_tags_and_corner_data_beside_them() {
    let mut c = cube();
    for f in &mut c.faces {
        f.material = "Paint".into();
    }
    let rows = c.faces.iter().map(|f| {
        let n = f.vertices.len();
        (0..n)
            .map(|k| Some(glam::DVec2::new(k as f64, 0.5)))
            .collect()
    });
    c.uv_maps.insert("Texture".into(), rows.collect());
    let out = split(&c, &top_edges(&c), BOTH);
    assert!(out.faces.iter().all(|f| f.material == "Paint"));
    assert!(
        out.uv_maps["Texture"][6..]
            .iter()
            .flatten()
            .all(|uv| uv.is_some())
    );
}

fn editor(m: Mesh, edges: Vec<(u32, u32)>) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = m.into();
    e.scene.selection.mode = Mode::Edge;
    e.scene.selection.edges = edges.into();
    e
}

#[test]
fn the_command_is_one_undo_step_and_leaves_nothing_selected() {
    let c = cube();
    let mut e = editor(c.clone(), top_edges(&c));
    let steps = e.history.undo.len();
    e.dispatch(Command::SplitEdges(BOTH)).unwrap();
    assert_eq!(e.history.undo.len(), steps + 1);
    assert_eq!(e.scene.active().unwrap().mesh.faces.len(), 8);
    assert!(e.scene.selection.edges.is_empty());
    let after = e.scene.clone();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(*e.scene.active().unwrap().mesh, c);
    assert_eq!(e.scene.selection.edges.len(), 4);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene, after);
    // Open runs too, and edges that separate nothing.
    let m = unit_grid();
    for run in [
        vec![[-1., 0.], [0., 0.], [0., 1.]],
        vec![[0., 0.], [0., 1.]],
    ] {
        let mut e = editor(m.clone(), path(&m, &run));
        e.dispatch(Command::SplitEdges(GAP)).unwrap();
        assert!(e.scene.selection.edges.is_empty());
    }
}

#[test]
fn gap_is_world_metres_on_a_scaled_mesh() {
    let c = cube();
    let mut e = editor(c.clone(), top_edges(&c));
    e.scene.active_mut().unwrap().transform.scale = DVec3::splat(2.);
    e.dispatch(Command::SplitEdges(GAP)).unwrap();
    has(
        &e.scene.active().unwrap().mesh,
        &[[0.475, 0.5, 0.475], [0.5, 0.475, 0.5]],
    );
}

#[test]
fn refusals_leave_the_scene_alone() {
    let c = cube();
    let mut e = editor(c.clone(), Vec::new());
    let before = e.scene.clone();
    assert!(e.dispatch(Command::SplitEdges(BOTH)).is_err());
    assert_eq!(e.scene, before);
}

/// From a polygon selection the outline splits; when nothing opens, the
/// selection and the history stay as they were.
#[test]
fn from_polygons_a_split_that_opens_nothing_records_nothing() {
    let m = grid(&[0., 1.], &[0., 1.]);
    let mut e = editor(m.clone(), Vec::new());
    e.scene.selection.mode = Mode::Polygon;
    e.scene.selection.faces = vec![0].into();
    let (steps, before) = (e.history.undo.len(), e.scene.clone());
    e.dispatch(Command::SplitEdges(GAP)).unwrap();
    assert_eq!(e.history.undo.len(), steps);
    assert_eq!(e.scene, before);
}
