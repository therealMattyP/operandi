//! Triangulate (`poly.cdt`, after Taz's triangulate kit): Constrained and
//! Conforming Delaunay, the Quad Rule and Convex Partitioning.
use glam::{DVec2, DVec3};
use operandi_core::polygons::cdt_triangulate::{
    EdgeSizeMode, QuadRule, TriangulateOptions, TriangulateType, triangulate_geometry,
};
use operandi_core::*;
use std::collections::BTreeMap;

fn face(vertices: Vec<u32>) -> Face {
    Face {
        vertices,
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

fn mesh(points: &[[f64; 3]], faces: &[&[u32]]) -> Mesh {
    Mesh {
        vertices: points.iter().map(|&p| DVec3::from_array(p)).collect(),
        faces: faces.iter().map(|f| face(f.to_vec())).collect(),
        ..Default::default()
    }
}

fn flat(points: &[[f64; 2]]) -> Mesh {
    let p: Vec<[f64; 3]> = points.iter().map(|&[x, y]| [x, y, 0.]).collect();
    let ids: Vec<u32> = (0..p.len() as u32).collect();
    mesh(&p, &[&ids])
}

/// An L of six corners in z = 0.
fn l_shape() -> Mesh {
    flat(&[[0., 0.], [2., 0.], [2., 1.], [1., 1.], [1., 2.], [0., 2.]])
}

fn opts(kind: TriangulateType) -> TriangulateOptions {
    TriangulateOptions {
        kind,
        ..Default::default()
    }
}

fn area(m: &Mesh, f: usize) -> DVec3 {
    let v = &m.faces[f].vertices;
    let p = |i: usize| m.vertices[v[i] as usize];
    (1..v.len() - 1)
        .map(|i| (p(i) - p(0)).cross(p(i + 1) - p(0)))
        .sum::<DVec3>()
        / 2.
}

fn total_area(m: &Mesh) -> DVec3 {
    (0..m.faces.len()).map(|f| area(m, f)).sum()
}

fn min_angle_degrees(m: &Mesh, f: usize) -> f64 {
    let v = &m.faces[f].vertices;
    let p = |i: usize| m.vertices[v[i % v.len()] as usize];
    (0..v.len())
        .map(|i| {
            let (a, b, c) = (p(i + v.len() - 1), p(i), p(i + 1));
            (a - b).angle_between(c - b).to_degrees()
        })
        .fold(f64::INFINITY, f64::min)
}

/// How many polygons use each undirected edge.
fn edge_uses(m: &Mesh) -> BTreeMap<(u32, u32), usize> {
    let mut uses = BTreeMap::new();
    for f in m.faces.iter() {
        let n = f.vertices.len();
        for i in 0..n {
            let (a, b) = (f.vertices[i], f.vertices[(i + 1) % n]);
            *uses.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    uses
}

/// Total length of the edges used by one polygon only: the outline of a
/// patch without T-junctions.
fn open_length(m: &Mesh) -> f64 {
    edge_uses(m)
        .iter()
        .filter(|&(_, &n)| n == 1)
        .map(|(&(a, b), _)| m.vertices[a as usize].distance(m.vertices[b as usize]))
        .sum()
}

#[test]
fn constrained_splits_an_l_into_four_triangles_over_its_corners() {
    let m = l_shape();
    let out = triangulate_geometry(&m, &[], &opts(TriangulateType::Constrained)).unwrap();
    assert_eq!(out.changed, 1);
    assert_eq!(out.mesh.vertices.len(), 6, "no new points");
    assert_eq!(out.mesh.faces.len(), 4);
    assert_eq!(out.new_faces, vec![0, 1, 2, 3]);
    for f in 0..4 {
        assert_eq!(out.mesh.faces[f].vertices.len(), 3);
        assert!(
            area(&out.mesh, f).z > 1e-9,
            "triangle {f} keeps the winding"
        );
    }
    assert!((total_area(&out.mesh) - total_area(&m)).length() < 1e-12);
    assert!(edge_uses(&out.mesh).values().all(|&n| n <= 2));
}

#[test]
fn constrained_is_delaunay_on_a_convex_polygon() {
    // A long thin hexagon where a fan would make slivers.
    let m = flat(&[
        [0., 0.],
        [3., -0.4],
        [6., 0.],
        [6.3, 0.5],
        [3., 1.],
        [0., 0.6],
    ]);
    let out = triangulate_geometry(&m, &[], &opts(TriangulateType::Constrained)).unwrap();
    let o = &out.mesh;
    for f in o.faces.iter() {
        let [a, b, c] = [0, 1, 2].map(|k| o.vertices[f.vertices[k] as usize].truncate());
        // Circumcircle test: no other corner strictly inside.
        let d = 2. * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
        let sq = |p: DVec2| p.length_squared();
        let centre = DVec2::new(
            (sq(a) * (b.y - c.y) + sq(b) * (c.y - a.y) + sq(c) * (a.y - b.y)) / d,
            (sq(a) * (c.x - b.x) + sq(b) * (a.x - c.x) + sq(c) * (b.x - a.x)) / d,
        );
        let r = centre.distance(a);
        for p in &o.vertices {
            assert!(
                p.truncate().distance(centre) >= r - 1e-9,
                "{p} inside the circumcircle of {:?}",
                f.vertices
            );
        }
    }
}

#[test]
fn the_quad_rule_picks_the_diagonal() {
    // Corner 0..3 of a kite: 0-2 is the long diagonal (4), 1-3 the short (2).
    let m = flat(&[[0., 0.], [2., -1.], [4., 0.], [2., 1.]]);
    let diagonal = |rule: QuadRule| {
        let o = TriangulateOptions {
            quad: rule,
            ..Default::default()
        };
        let out = triangulate_geometry(&m, &[], &o).unwrap();
        let uses = edge_uses(&out.mesh);
        uses.iter()
            .find(|&(_, &n)| n == 2)
            .map(|(&e, _)| e)
            .unwrap()
    };
    assert_eq!(diagonal(QuadRule::Split13), (0, 2));
    assert_eq!(diagonal(QuadRule::Split24), (1, 3));
    assert_eq!(diagonal(QuadRule::Shortest), (1, 3));
    assert_eq!(diagonal(QuadRule::Longest), (0, 2));
}

#[test]
fn a_concave_quad_ignores_the_quad_rule_and_stays_inside() {
    // A dart: corner 3 is reflex, so only 1-3 lies inside.
    let m = flat(&[[0., 0.], [2., 1.], [0., 2.], [0.5, 1.]]);
    for rule in QuadRule::ALL {
        let o = TriangulateOptions {
            quad: rule,
            ..Default::default()
        };
        let out = triangulate_geometry(&m, &[], &o).unwrap();
        for f in 0..2 {
            assert!(area(&out.mesh, f).z > 0., "{rule:?}");
        }
    }
}

#[test]
fn triangles_are_left_as_they_are() {
    let m = flat(&[[0., 0.], [1., 0.], [0., 1.]]);
    for kind in [
        TriangulateType::Constrained,
        TriangulateType::ConvexPartition,
    ] {
        let out = triangulate_geometry(&m, &[], &opts(kind)).unwrap();
        assert_eq!(out.changed, 0);
        assert!(out.mesh == m);
    }
}

#[test]
fn conforming_meets_the_minimum_angle_and_edge_size() {
    let m = flat(&[[0., 0.], [4., 0.], [4., 1.], [0., 1.]]);
    let o = TriangulateOptions {
        kind: TriangulateType::Conforming,
        edge: EdgeSizeMode::Length,
        size: 0.5,
        min_angle: 25.,
        ..Default::default()
    };
    let out = triangulate_geometry(&m, &[], &o).unwrap();
    let r = &out.mesh;
    assert_eq!(out.incomplete, 0);
    assert!(r.vertices.len() > 4);
    assert!((total_area(r) - total_area(&m)).length() < 1e-9);
    for f in 0..r.faces.len() {
        assert_eq!(r.faces[f].vertices.len(), 3);
        assert!(area(r, f).z > 0.);
        assert!(min_angle_degrees(r, f) > 25. - 1e-6, "triangle {f}");
    }
    for &(a, b) in edge_uses(r).keys() {
        let len = r.vertices[a as usize].distance(r.vertices[b as usize]);
        assert!(len < 2. * 0.5, "edge {a}-{b} is {len}");
    }
    assert!(r.vertices.iter().all(|p| p.z.abs() < 1e-12));
    // No T-junction: the open edges are exactly the outline.
    assert!((open_length(r) - 10.).abs() < 1e-9);
}

#[test]
fn conforming_puts_edge_points_into_the_unselected_neighbour() {
    // Two unit squares side by side; only the left one is triangulated.
    let m = mesh(
        &[
            [0., 0., 0.],
            [1., 0., 0.],
            [2., 0., 0.],
            [2., 1., 0.],
            [1., 1., 0.],
            [0., 1., 0.],
        ],
        &[&[0, 1, 4, 5], &[1, 2, 3, 4]],
    );
    let o = TriangulateOptions {
        kind: TriangulateType::Conforming,
        edge: EdgeSizeMode::Length,
        size: 0.3,
        ..Default::default()
    };
    let out = triangulate_geometry(&m, &[0], &o).unwrap();
    let r = &out.mesh;
    assert!(
        r.faces[1].vertices.len() > 4,
        "the neighbour takes the points"
    );
    assert!(r.faces[1].vertices.len() > 4 && !out.new_faces.contains(&1));
    assert!((open_length(r) - 6.).abs() < 1e-9, "no T-junction");
    assert!(edge_uses(r).values().all(|&n| n <= 2));
    // Both selected: still one welded patch.
    let both = triangulate_geometry(&m, &[0, 1], &o).unwrap();
    assert!((open_length(&both.mesh) - 6.).abs() < 1e-9);
    assert!(both.mesh.faces.iter().all(|f| f.vertices.len() == 3));
}

#[test]
fn conforming_blends_uvs_and_point_weights_onto_new_points() {
    let mut m = flat(&[[0., 0.], [3., 0.], [3., 2.], [0., 2.]]);
    let uv: Vec<Option<DVec2>> = m.faces[0]
        .vertices
        .iter()
        .map(|&v| Some(m.vertices[v as usize].truncate() / 4.))
        .collect();
    m.uv_maps.insert("Texture".into(), vec![uv]);
    let weights: BTreeMap<u32, f64> = (0..4).map(|v| (v, m.vertices[v as usize].x)).collect();
    m.attributes.point_weights.insert("Weight".into(), weights);
    m.validate().unwrap();
    let o = TriangulateOptions {
        kind: TriangulateType::Conforming,
        edge: EdgeSizeMode::Length,
        size: 0.6,
        ..Default::default()
    };
    let r = triangulate_geometry(&m, &[], &o).unwrap().mesh;
    assert!(r.vertices.len() > 8);
    let uvs = &r.uv_maps["Texture"];
    for (f, face) in r.faces.iter().enumerate() {
        for (c, &v) in face.vertices.iter().enumerate() {
            let want = r.vertices[v as usize].truncate() / 4.;
            let got = uvs[f][c].expect("every corner has a UV");
            assert!(got.distance(want) < 1e-9, "corner {f}/{c}");
        }
    }
    let w = &r.attributes.point_weights["Weight"];
    for (v, p) in r.vertices.iter().enumerate() {
        assert!((w[&(v as u32)] - p.x).abs() < 1e-9, "point {v}");
    }
}

#[test]
fn convex_partitioning_uses_as_few_pieces_as_possible() {
    let out =
        triangulate_geometry(&l_shape(), &[], &opts(TriangulateType::ConvexPartition)).unwrap();
    assert_eq!(out.mesh.faces.len(), 2);
    assert_eq!(out.mesh.vertices.len(), 6);
    // A comb with three teeth: four reflex corners, four pieces (the two
    // beside the middle tooth share one diagonal).
    let comb = flat(&[
        [0., 0.],
        [5., 0.],
        [5., 2.],
        [4., 2.],
        [4., 1.],
        [3., 1.],
        [3., 2.],
        [2., 2.],
        [2., 1.],
        [1., 1.],
        [1., 2.],
        [0., 2.],
    ]);
    let out = triangulate_geometry(&comb, &[], &opts(TriangulateType::ConvexPartition)).unwrap();
    assert_eq!(out.mesh.faces.len(), 4);
    assert!((total_area(&out.mesh) - total_area(&comb)).length() < 1e-12);
    // A convex polygon stays whole.
    let hexagon = flat(&[[0., 0.], [2., 0.], [3., 1.], [2., 2.], [0., 2.], [-1., 1.]]);
    let out = triangulate_geometry(&hexagon, &[], &opts(TriangulateType::ConvexPartition)).unwrap();
    assert_eq!(out.changed, 0);
}

#[test]
fn a_crossed_polygon_is_left_and_named() {
    // A bow tie next to an L.
    let mut m = l_shape();
    let base = m.vertices.len() as u32;
    m.vertices
        .extend([[5., 0., 0.], [8., 3., 0.], [8., 0., 0.], [5., 1., 0.]].map(DVec3::from_array));
    let mut faces = m.faces.to_vec();
    faces.push(face((base..base + 4).collect()));
    m.faces = faces.into();
    for kind in TriangulateType::ALL {
        let out = triangulate_geometry(&m, &[], &opts(kind)).unwrap();
        assert_eq!(out.changed, 1, "{kind:?}");
        assert_eq!(out.skipped.len(), 1);
        assert_eq!(out.skipped[0].0, 1);
        assert_eq!(out.mesh.faces[1].vertices, m.faces[1].vertices);
    }
}

#[test]
fn a_diagonal_the_mesh_already_has_is_never_used_twice() {
    // A square whose 0-2 diagonal is already an edge of a triangle above it.
    let m = mesh(
        &[
            [0., 0., 0.],
            [1., 0., 0.],
            [1., 1., 0.],
            [0., 1., 0.],
            [0.5, 0.5, 1.],
        ],
        &[&[0, 1, 2, 3], &[0, 2, 4]],
    );
    for kind in TriangulateType::ALL {
        let o = TriangulateOptions {
            kind,
            quad: QuadRule::Split13,
            ..Default::default()
        };
        if let Ok(out) = triangulate_geometry(&m, &[0], &o) {
            assert!(
                edge_uses(&out.mesh).values().all(|&n| n <= 2),
                "{kind:?} made a three-polygon edge"
            );
        }
    }
}

#[test]
fn a_tiny_edge_size_is_refused_up_front() {
    let m = flat(&[[0., 0.], [100., 0.], [100., 100.], [0., 100.]]);
    let o = TriangulateOptions {
        kind: TriangulateType::Conforming,
        edge: EdgeSizeMode::Length,
        size: 0.01,
        ..Default::default()
    };
    let e = triangulate_geometry(&m, &[], &o).unwrap_err();
    assert!(e.contains("too small"), "{e}");
}

#[test]
fn options_are_checked() {
    let bad = [
        TriangulateOptions {
            scale: 1.5,
            ..Default::default()
        },
        TriangulateOptions {
            size: -1.,
            ..Default::default()
        },
        TriangulateOptions {
            min_angle: 40.,
            ..Default::default()
        },
    ];
    for o in bad {
        assert!(triangulate_geometry(&l_shape(), &[], &o).is_err());
    }
}

fn editor_with(m: Mesh) -> Editor {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = m.into();
    e.scene.selection.mode = Mode::Polygon;
    e.synchronize_identities().unwrap();
    e
}

#[test]
fn the_command_is_one_undo_step_and_selects_the_new_polygons() {
    let mut e = editor_with(l_shape());
    let before = e.scene.active().unwrap().mesh.to_owned_value();
    e.dispatch(Command::Triangulate(opts(TriangulateType::Constrained)))
        .unwrap();
    assert_eq!(e.scene.active().unwrap().mesh.faces.len(), 4);
    assert_eq!(e.scene.selection.faces, vec![0, 1, 2, 3]);
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.active().unwrap().mesh.to_owned_value() == before);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh.faces.len(), 4);
}

#[test]
fn the_command_names_a_polygon_it_left() {
    let mut m = l_shape();
    let base = m.vertices.len() as u32;
    m.vertices
        .extend([[5., 0., 0.], [8., 3., 0.], [8., 0., 0.], [5., 1., 0.]].map(DVec3::from_array));
    let mut faces = m.faces.to_vec();
    faces.push(face((base..base + 4).collect()));
    m.faces = faces.into();
    let mut e = editor_with(m);
    e.dispatch(Command::Triangulate(opts(TriangulateType::Constrained)))
        .unwrap();
    let note = e.command_note.take().unwrap();
    assert!(note.contains("polygon 1"), "{note}");
    // Only the crossed polygon selected: nothing to do, and it says why.
    e.scene.selection.faces = vec![1].into();
    let err = e
        .dispatch(Command::Triangulate(opts(TriangulateType::Constrained)))
        .unwrap_err();
    assert!(err.contains("polygon 1"), "{err}");
}

#[test]
fn conforming_twice_on_a_box_side_leaves_no_flat_triangles() {
    // Regression: points put on the shared diagonal of two triangles are
    // collinear only up to rounding; spade joined three of them.
    let m = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE * 2., 1).unwrap();
    let first = triangulate_geometry(&m, &[0], &opts(TriangulateType::Constrained)).unwrap();
    let o = TriangulateOptions {
        kind: TriangulateType::Conforming,
        edge: EdgeSizeMode::Length,
        size: 0.5,
        min_angle: 25.,
        ..Default::default()
    };
    let out = triangulate_geometry(&first.mesh, &first.new_faces, &o).unwrap();
    assert!(out.skipped.is_empty(), "{:?}", out.skipped);
    out.mesh.validate().unwrap();
    assert!(
        edge_uses(&out.mesh).values().all(|&n| n == 2),
        "the box stays closed"
    );
}

#[test]
fn constrained_handles_corners_in_line_on_a_tilted_polygon() {
    // A square in a tilted plane, each side cut into five: twenty corners,
    // sixteen of them in line with their neighbours.
    let (u, v) = (DVec3::new(1., 0.3, 0.7), DVec3::new(-0.2, 1., 0.45));
    let mut points = Vec::new();
    for (a, b) in [(0., 0.), (1., 0.), (1., 1.), (0., 1.)].iter().zip([
        (1., 0.),
        (1., 1.),
        (0., 1.),
        (0., 0.),
    ]) {
        for k in 0..5 {
            let t = k as f64 / 5.;
            let x = a.0 + (b.0 - a.0) * t;
            let y = a.1 + (b.1 - a.1) * t;
            points.push((u * x + v * y).to_array());
        }
    }
    let ids: Vec<u32> = (0..20).collect();
    let m = mesh(&points, &[&ids]);
    for kind in [TriangulateType::Constrained, TriangulateType::Conforming] {
        let out = triangulate_geometry(&m, &[], &opts(kind)).unwrap();
        assert!(out.skipped.is_empty(), "{kind:?}: {:?}", out.skipped);
        out.mesh.validate().unwrap();
        assert!((total_area(&out.mesh) - total_area(&m)).length() < 1e-9);
        assert!((open_length(&out.mesh) - 4. * (u.length() + v.length()) / 2.).abs() < 1e-9);
    }
}

#[test]
fn cdt_preserves_source_tags_through_undo_redo_and_reopen() {
    let mut m = l_shape();
    m.faces[0].part = Some("Outer skin".into());
    m.faces[0].material = "Steel".into();
    m.faces[0].material_label = Some("Brushed steel".into());
    m.faces[0].smooth = true;
    m.attributes.smoothing_labels = vec![Some("Body".into())];
    m.attributes.polygon_sets.insert("Panel".into(), [0].into());
    for kind in TriangulateType::ALL {
        let mut e = editor_with(m.clone());
        e.scene.selection.faces = vec![0].into();
        let before = e.scene.clone();
        e.dispatch(Command::Triangulate(opts(kind))).unwrap();
        let after = e.scene.clone();
        let out = &after.active().unwrap().mesh;
        assert!(out.faces.len() > 1);
        assert_eq!(out.attributes.polygon_sets["Panel"].len(), out.faces.len());
        for (i, f) in out.faces.iter().enumerate() {
            assert_eq!(
                (&f.material, &f.part, &f.material_label, f.smooth),
                (
                    &m.faces[0].material,
                    &m.faces[0].part,
                    &m.faces[0].material_label,
                    true
                )
            );
            assert_eq!(out.attributes.smoothing_labels[i].as_deref(), Some("Body"));
        }
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(e.scene, before);
        e.dispatch(Command::Redo).unwrap();
        assert_eq!(e.scene, after);
        assert_eq!(
            persistence::decode(&persistence::encode(&after).unwrap()).unwrap(),
            after
        );
    }
}

#[test]
fn cdt_edits_a_selected_hidden_mesh() {
    // #2764: a hidden mesh is edited while it is selected.
    let mut e = editor_with(l_shape());
    e.scene.active_mut().unwrap().visible = false;
    e.dispatch(Command::Triangulate(Default::default()))
        .unwrap();
    assert_eq!(e.scene.active().unwrap().mesh.faces.len(), 4);
    assert!(!e.scene.active().unwrap().visible);
}

#[test]
fn cdt_refuses_unfinished_gestures() {
    let mut e = editor_with(l_shape());
    e.dispatch(Command::PenStart).unwrap();
    let before = e.scene.clone();
    let mark = e.history_mark();
    assert!(
        e.dispatch(Command::Triangulate(Default::default()))
            .is_err()
    );
    assert_eq!(e.scene, before);
    assert!(e.session.pen_draft.is_some());
    assert!(!e.recorded_since(mark));
}

#[test]
fn cdt_preserves_the_whole_mesh_target_outside_polygon_mode() {
    for mode in [Mode::Vertex, Mode::Edge, Mode::Item] {
        let mut e = editor_with(l_shape());
        e.scene.selection.mode = mode;
        e.dispatch(Command::Triangulate(Default::default()))
            .unwrap();
        assert_eq!(e.scene.active().unwrap().mesh.faces.len(), 4);
    }
}

#[test]
fn cdt_keeps_legacy_uvs_and_shared_interior_uv_assignments() {
    let mut m = flat(&[[0., 0.], [2., 0.], [2., 2.], [0., 2.]]);
    let uv: Vec<_> = m.vertices.iter().map(|p| p.truncate() / 2.).collect();
    m.faces[0].uv = Some(uv.clone());
    m.uv_maps
        .insert("Paint".into(), vec![uv.iter().copied().map(Some).collect()]);
    m.attributes.uv_records.insert(
        "Paint".into(),
        vec![vec![Some(0), Some(1), Some(2), Some(3)]],
    );
    let out = triangulate_geometry(&m, &[], &opts(TriangulateType::Conforming))
        .unwrap()
        .mesh;
    let mut records = BTreeMap::new();
    for (fi, f) in out.faces.iter().enumerate() {
        for (c, &v) in f.vertices.iter().enumerate() {
            let p = out.vertices[v as usize];
            assert!(f.uv.as_ref().unwrap()[c].distance(p.truncate() / 2.) < 1e-9);
            if p.x > 0. && p.x < 2. && p.y > 0. && p.y < 2. {
                let id = out.attributes.uv_records["Paint"][fi][c].unwrap();
                assert_eq!(*records.entry(v).or_insert(id), id);
            }
        }
    }
    assert!(!records.is_empty());
    m.attributes.uv_records.get_mut("Paint").unwrap()[0][0] = Some(u32::MAX);
    let constrained = triangulate_geometry(&m, &[], &TriangulateOptions::default()).unwrap();
    assert!(
        constrained.mesh.attributes.uv_records["Paint"]
            .iter()
            .flatten()
            .any(|r| *r == Some(u32::MAX))
    );
    assert!(
        triangulate_geometry(&m, &[], &opts(TriangulateType::Conforming))
            .unwrap_err()
            .contains("UV record")
    );
}

#[test]
fn cdt_split_edges_keep_sets_and_do_not_close_open_curves() {
    let mut m = mesh(
        &[
            [0., 0., 0.],
            [2., 0., 0.],
            [2., 2., 0.],
            [0., 2., 0.],
            [1., -1., 0.],
        ],
        &[&[0, 1, 2, 3], &[0, 4, 1]],
    );
    m.attributes.representations = vec![
        PolygonRepresentation::Face,
        PolygonRepresentation::Polyline {
            closed: false,
            curve: CurveKind::Line,
        },
    ];
    m.attributes
        .edge_sets
        .insert("Bottom".into(), [(0, 1)].into());
    let r = triangulate_geometry(&m, &[0], &opts(TriangulateType::Conforming))
        .unwrap()
        .mesh;
    assert_eq!(r.faces[1].vertices, vec![0, 4, 1]);
    let mut bottom: Vec<_> = r
        .vertices
        .iter()
        .enumerate()
        .filter(|(_, v)| v.y == 0.)
        .collect();
    bottom.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
    assert!(bottom.len() > 2);
    let expected = bottom
        .windows(2)
        .map(|w| {
            let (a, b) = (w[0].0 as u32, w[1].0 as u32);
            (a.min(b), a.max(b))
        })
        .collect();
    assert_eq!(r.attributes.edge_sets["Bottom"], expected);
}

#[test]
fn cdt_stack_matches_the_direct_edit_and_gates_its_fields() {
    use crate::mesh_stack_tools::{add, cube, direct, ok, only, with_base};
    use serde_json::json;
    let name = "poly.cdt.meshop.item";
    let def = meshop_types::op_def(name).unwrap();
    for (i, kind) in TriangulateType::ALL.into_iter().enumerate() {
        let params = json!({"type":i,"edge":1,"edgeSize":0.4,"quad":1});
        for (field, enabled) in [
            ("quad", i == 0),
            ("angle", i == 1),
            ("edgeSize", i == 1),
            ("edgeScale", false),
        ] {
            assert_eq!(def.field_unavailable(field, &params).is_none(), enabled);
        }
        let (mut e, id) = with_base(cube());
        let op = add(&mut e, id, name, params);
        only(&mut e, op, "0");
        let options = TriangulateOptions {
            kind,
            quad: QuadRule::Split24,
            edge: EdgeSizeMode::Length,
            size: 0.4,
            ..Default::default()
        };
        let expected = direct(cube(), &[0], Command::Triangulate(options));
        assert_eq!(ok(&e, id), expected);
        let reopened = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
        let reloaded = mesh_stack::Runtime::default()
            .current(&reopened, reopened.item(id).unwrap())
            .unwrap();
        assert_eq!(*reloaded.mesh, expected);
    }
}

#[test]
fn cdt_lists_each_source_and_its_pieces_in_order() {
    let m = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap();
    let r = triangulate_geometry(&m, &[4, 1], &Default::default()).unwrap();
    assert_eq!(r.new_faces, vec![1, 6, 4, 7]);
}

#[test]
fn cdt_refused_face_contributes_no_boundary_points() {
    // The short arm stays coarse while the long arm needs boundary cuts.
    // An existing mesh edge occupies the proposed diagonal of the short arm.
    let mut m = flat(&[[0., 0.], [5., 0.], [5., 1.], [1., 1.], [1., 2.], [0., 2.]]);
    let options = TriangulateOptions {
        kind: TriangulateType::Conforming,
        edge: EdgeSizeMode::Length,
        size: 2.,
        ..Default::default()
    };
    let trial = triangulate_geometry(&m, &[0], &options).unwrap();
    assert!(trial.mesh.vertices.len() > m.vertices.len());
    let n = m.vertices.len() as u32;
    let boundary = edge_uses(&m);
    let diagonal = edge_uses(&trial.mesh)
        .into_keys()
        .find(|&(a, b)| b < n && !boundary.contains_key(&(a, b)))
        .unwrap();
    let base = m.vertices.len() as u32;
    m.vertices
        .extend([[9., 0., 0.], [10., 0., 0.], [10., 1., 0.], [9., 1., 0.]].map(DVec3::from_array));
    m.faces.push(face(vec![diagonal.0, diagonal.1]));
    m.faces.push(face((base..base + 4).collect()));
    m.attributes.representations = vec![
        PolygonRepresentation::Face,
        PolygonRepresentation::Polyline {
            closed: false,
            curve: CurveKind::Line,
        },
        PolygonRepresentation::Face,
    ];
    let solo = triangulate_geometry(&m, &[0], &options).unwrap();
    assert_eq!(solo.changed, 0);
    assert_eq!(solo.skipped.len(), 1);
    assert_eq!(solo.mesh, m);
    let mixed = triangulate_geometry(&m, &[0, 2], &options).unwrap();
    assert_eq!(mixed.changed, 1);
    assert_eq!(mixed.skipped[0].0, 0);
    assert_eq!(
        mixed.mesh,
        triangulate_geometry(&m, &[2], &options).unwrap().mesh
    );
}

#[test]
fn cdt_stack_explains_a_skipped_face() {
    use crate::mesh_stack_tools::{add, with_base};
    let m = flat(&[[0., 0.], [3., 3.], [3., 0.], [0., 1.]]);
    let (mut e, id) = with_base(m.clone());
    add(&mut e, id, "poly.cdt.meshop.item", serde_json::json!({}));
    let result = e
        .mesh_stack
        .current(&e.scene, e.scene.item(id).unwrap())
        .unwrap();
    assert_eq!(*result.mesh, m);
    assert!(
        matches!(&result.statuses[..], [mesh_stack::OpStatus::Noted(notes)] if notes.iter().any(|n| n.text.contains("polygon 0")))
    );
}
