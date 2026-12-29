//! Hard edges (KC-60..69): `hardedge.set`, `hardedge.select`, and smooth
//! shading breaking at the edges they mark.
use glam::DVec3;
use operandi_core::hard_edge_map::{hard_edges, set_hard_edges};
use operandi_core::shading::{SmoothingGroups, SmoothingSettings, mesh_corner_normals};
use operandi_core::vertex_normals::{NormalCommand, NormalRequest};
use operandi_core::*;
use std::collections::BTreeSet;

type Edges = BTreeSet<(u32, u32)>;

fn mesh_of(vertices: Vec<DVec3>, faces: Vec<Vec<u32>>) -> Mesh {
    let face = |vertices| Face {
        vertices,
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    };
    let mesh = Mesh {
        vertices,
        faces: faces.into_iter().map(face).collect::<Vec<_>>().into(),
        ..Default::default()
    };
    mesh.validate().unwrap();
    mesh
}

/// `n` x `n` quads facing up; point (x, z) is `at(n, x, z)`.
fn grid(n: u32, height: impl Fn(f64, f64) -> f64) -> Mesh {
    let mut points = Vec::new();
    for z in 0..=n {
        for x in 0..=n {
            let (x, z) = (f64::from(x), f64::from(z));
            points.push(DVec3::new(x, height(x, z), z));
        }
    }
    let mut faces = Vec::new();
    for z in 0..n {
        for x in 0..n {
            let p = |x, z| at(n, x, z);
            faces.push(vec![p(x, z), p(x, z + 1), p(x + 1, z + 1), p(x + 1, z)]);
        }
    }
    mesh_of(points, faces)
}

fn at(n: u32, x: u32, z: u32) -> u32 {
    z * (n + 1) + x
}

/// The measured bumpy 4 x 4 grid of KC-63's test 1.
fn bumpy() -> Mesh {
    grid(4, |x, z| {
        -0.12 * (x - 2.).powi(2) - 0.05 * (z - 1.7).powi(2)
    })
}

fn hard(mesh: &Mesh, edges: &[(u32, u32)]) -> Mesh {
    let mut mesh = mesh.clone();
    set_hard_edges(&mut mesh, edges.iter().copied().collect());
    mesh
}

/// The corner normals at `point`, by polygon.
fn normals_at(mesh: &Mesh, s: &SmoothingSettings, point: u32) -> Vec<(usize, DVec3)> {
    let normals = mesh_corner_normals(mesh, s);
    let mut out = Vec::new();
    for (f, face) in mesh.faces.iter().enumerate() {
        if let Some(c) = face.vertices.iter().position(|&v| v == point) {
            out.push((f, normals[f][c]));
        }
    }
    out
}

fn assert_near(a: DVec3, b: [f64; 3]) {
    assert!(
        (a - DVec3::from_array(b)).length() < 2e-5,
        "{a} is not {b:?}"
    );
}

fn editor(mesh: Mesh, mode: Mode) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.dispatch(Command::Mode(mode)).unwrap();
    e
}

fn run(e: &mut Editor, line: &str) {
    if let Err(err) = command_line::run_line(e, line).expect("headless") {
        panic!("{line}: {err}");
    }
}

fn listed(e: &Editor) -> Edges {
    hard_edges(&e.scene.active().unwrap().mesh)
        .cloned()
        .unwrap_or_default()
}

#[test]
fn a_hard_line_splits_its_middle_and_not_its_ends() {
    let s = SmoothingSettings::default();
    let (a, b, c) = (at(4, 2, 1), at(4, 2, 2), at(4, 2, 3));
    let one = hard(&bumpy(), &[(a, b)]);
    for (point, want) in [(a, [0., 0.99757, -0.06966]), (b, [0., 0.99955, 0.02991])] {
        assert_eq!(normals_at(&one, &s, point), normals_at(&bumpy(), &s, point));
        for (_, n) in normals_at(&one, &s, point) {
            assert_near(n, want);
        }
    }
    let two = hard(&bumpy(), &[(a, b), (b, c)]);
    for (f, n) in normals_at(&two, &s, b) {
        let side = if f % 4 < 2 { -0.11909 } else { 0.11909 };
        assert_near(n, [side, 0.99244, 0.02970]);
    }
    for end in [a, c] {
        assert_eq!(normals_at(&two, &s, end), normals_at(&bumpy(), &s, end));
    }
}

#[test]
fn a_hard_edge_ending_on_the_open_border_splits_there() {
    let s = SmoothingSettings::default();
    let (border, inside) = (at(4, 2, 0), at(4, 2, 1));
    let mesh = hard(&bumpy(), &[(border, inside)]);
    let n = normals_at(&mesh, &s, border);
    assert_eq!(n.len(), 2);
    assert!((n[0].1 - n[1].1).length() > 0.1);
    // An edge of the border itself never matters.
    let edge = (at(4, 1, 0), border);
    let mesh = hard(&bumpy(), &[edge]);
    assert_eq!(
        mesh_corner_normals(&mesh, &s),
        mesh_corner_normals(&bumpy(), &s)
    );
}

/// How many polygons each centre corner of a closed fan of 8 averages.
#[test]
fn two_opposite_hard_edges_shorten_the_average_in_a_fan() {
    // A tall cone: neighbours turn 30 degrees.
    let half = std::f64::consts::PI / 8.;
    let tilt = ((15f64).to_radians().sin() / half.sin()).asin();
    let height = tilt.tan() * half.cos();
    let mut points = vec![DVec3::new(0., height, 0.)];
    for i in 0..8 {
        let a = std::f64::consts::TAU * f64::from(i) / 8.;
        points.push(DVec3::new(a.cos(), 0., -a.sin()));
    }
    let faces = (0..8u32).map(|i| vec![0, i + 1, (i + 1) % 8 + 1]).collect();
    let fan = mesh_of(points, faces);
    let flat: Vec<DVec3> = (0..8).map(|f| fan.normal(f).normalize()).collect();
    let turn = flat[0].angle_between(flat[1]).to_degrees();
    assert!((turn - 30.).abs() < 1e-6, "{turn}");
    let s = SmoothingSettings::default();
    let average = |faces: &[usize]| {
        let sum: DVec3 = faces.iter().map(|&f| flat[f]).sum();
        sum.normalize().to_array()
    };
    assert_near(normals_at(&fan, &s, 0)[0].1, average(&[7, 0, 1]));
    let one = hard(&fan, &[(0, 1)]);
    assert_eq!(normals_at(&one, &s, 0), normals_at(&fan, &s, 0));
    let two = normals_at(&hard(&fan, &[(0, 1), (0, 5)]), &s, 0);
    assert_near(two[0].1, average(&[0, 1]));
    assert_near(two[1].1, average(&[0, 1, 2]));
    assert_near(two[7].1, average(&[6, 7]));
}

#[test]
fn a_hard_inside_edge_parts_a_bow_tie() {
    // Three triangles a side, tilted opposite ways, meeting at point 0.
    let mut points = vec![DVec3::ZERO];
    let mut faces = Vec::new();
    for side in [1., -1.] {
        let first = points.len() as u32;
        for i in 0..4 {
            let z = side * (f64::from(i) - 1.5);
            points.push(DVec3::new(side, -0.2, -z));
        }
        faces.extend((0..3).map(|i| vec![0, first + i, first + i + 1]));
    }
    let mesh = mesh_of(points, faces);
    let s = SmoothingSettings::default();
    for (_, n) in normals_at(&mesh, &s, 0) {
        assert_near(n, [0., 1., 0.]);
    }
    // Hard border edges don't count.
    let border = hard(&mesh, &[(0, 1), (0, 4)]);
    assert_eq!(normals_at(&border, &s, 0), normals_at(&mesh, &s, 0));
    for (f, n) in normals_at(&hard(&mesh, &[(0, 2)]), &s, 0) {
        let x = if f < 3 { 0.19612 } else { -0.19612 };
        assert_near(n, [x, 0.98058, 0.]);
    }
}

#[test]
fn hard_wins_over_groups_and_angle_until_the_switch_is_off() {
    let (a, b, c) = (at(4, 2, 1), at(4, 2, 2), at(4, 2, 3));
    let mesh = hard(&bumpy(), &[(a, b), (b, c)]);
    let wide = SmoothingSettings {
        angle: 180.,
        ..Default::default()
    };
    let force = SmoothingSettings {
        groups: SmoothingGroups::Force,
        ..Default::default()
    };
    let no_angle = SmoothingSettings {
        crease_by_angle: false,
        ..Default::default()
    };
    for s in [wide, force, no_angle] {
        for (f, n) in normals_at(&mesh, &s, b) {
            assert_eq!(n.x < 0., f % 4 < 2);
        }
        let off = SmoothingSettings {
            crease_by_hard_edges: false,
            ..s
        };
        assert_eq!(
            mesh_corner_normals(&mesh, &off),
            mesh_corner_normals(&bumpy(), &off)
        );
    }
}

#[test]
fn a_vertex_normal_map_wins_and_stays() {
    let mut e = editor(bumpy(), Mode::Item);
    e.dispatch(Command::VertexNormals(Box::new(NormalCommand {
        request: NormalRequest::Recalculate,
        options: Default::default(),
    })))
    .unwrap();
    let s = SmoothingSettings::default();
    let before = e.scene.active().unwrap().mesh.clone();
    run(&mut e, "hardedge.set");
    let after = &e.scene.active().unwrap().mesh;
    assert!(hard_edges(after).is_some());
    assert_eq!(
        after.attributes.corner_normals,
        before.attributes.corner_normals
    );
    assert_eq!(
        mesh_corner_normals(after, &s),
        mesh_corner_normals(&before, &s)
    );
}

#[test]
fn edges_mode_marks_the_selected_edges_with_undo() {
    let mut e = editor(bumpy(), Mode::Edge);
    let picked = [(at(4, 2, 1), at(4, 2, 2)), (at(4, 2, 2), at(4, 2, 3))];
    e.scene.selection.edges = picked.to_vec().into();
    run(&mut e, "hardedge.set hard");
    assert_eq!(listed(&e), Edges::from(picked));
    // The selection stays, and the map is no selection set.
    assert_eq!(e.scene.selection.edges.to_vec(), picked);
    let mesh = &e.scene.active().unwrap().mesh;
    assert!(selection_sets::set_names(mesh, SetKind::Edge).is_empty());
    e.dispatch(Command::Undo).unwrap();
    assert!(listed(&e).is_empty());
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(listed(&e), Edges::from(picked));
    e.scene.selection.edges = vec![picked[0]].into();
    run(&mut e, "hardedge.set type:soft mode:auto");
    assert_eq!(listed(&e), Edges::from([picked[1]]));
}

#[test]
fn other_modes_follow_the_measured_rules() {
    // Vertices mode: every edge touching the point.
    let mut e = editor(bumpy(), Mode::Vertex);
    e.scene.selection.vertices = vec![at(4, 2, 2)].into();
    run(&mut e, "hardedge.set");
    assert_eq!(listed(&e).len(), 4);
    // Items mode: every edge, even with some still selected.
    let mut e = editor(bumpy(), Mode::Edge);
    e.scene.selection.edges = vec![(0, 1)].into();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    run(&mut e, "hardedge.set");
    assert_eq!(listed(&e).len(), 40);
    // Nothing selected: every edge.
    let mut e = editor(bumpy(), Mode::Edge);
    run(&mut e, "hardedge.set");
    assert_eq!(listed(&e).len(), 40);
    run(&mut e, "hardedge.set soft");
    assert!(listed(&e).is_empty());
}

#[test]
fn polygons_mode_marks_the_outline() {
    // A 5 x 5 grid has 60 edges, 20 on its border (KC-61a).
    let flat = || grid(5, |_, _| 0.);
    let block = |x: u32, z: u32| [(x, z), (x + 1, z), (x, z + 1), (x + 1, z + 1)];
    for (block, [soft, again, fresh]) in [(block(1, 1), [48, 56, 8]), (block(0, 0), [52, 56, 4])] {
        for (all_first, command, want) in [
            (true, "hardedge.set soft", soft),
            (true, "hardedge.set hard", again),
            (false, "hardedge.set hard", fresh),
        ] {
            let mut e = editor(flat(), Mode::Item);
            if all_first {
                run(&mut e, "hardedge.set");
                assert_eq!(listed(&e).len(), 60);
            }
            e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
            let faces: Vec<u32> = block.iter().map(|(x, z)| z * 5 + x).collect();
            e.scene.selection.faces = faces.into();
            run(&mut e, command);
            assert_eq!(listed(&e).len(), want, "{command} after {all_first}");
        }
    }
    // Nothing selected: both leave only the border as it was.
    for command in ["hardedge.set soft", "hardedge.set hard"] {
        let mut e = editor(flat(), Mode::Item);
        run(&mut e, "hardedge.set");
        e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
        run(&mut e, command);
        assert_eq!(listed(&e).len(), 20);
    }
}

#[test]
fn each_selected_mesh_uses_its_own_selection() {
    let mut e = editor(bumpy(), Mode::Item);
    let first = e.scene.active().unwrap().id;
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = bumpy().into();
    let second = e.scene.active().unwrap().id;
    e.dispatch(Command::SelectItems(vec![first, second]))
        .unwrap();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    assert_eq!(e.scene.active_meshes().len(), 2);
    let count = |e: &Editor, id| {
        let mesh = &e.scene.item(id).unwrap().mesh;
        hard_edges(mesh).map_or(0, BTreeSet::len)
    };
    let active = e.scene.selection.item.unwrap();
    let other = if active == first { second } else { first };
    e.scene.selection.edges = vec![(0, 1)].into();
    run(&mut e, "hardedge.set");
    assert_eq!((count(&e, active), count(&e, other)), (1, 0));
    e.scene.selection.edges = Default::default();
    run(&mut e, "hardedge.set");
    assert_eq!((count(&e, active), count(&e, other)), (40, 40));
}

#[test]
fn select_replaces_adds_and_removes() {
    let marked = (at(4, 2, 1), at(4, 2, 2));
    let mut e = editor(hard(&bumpy(), &[marked]), Mode::Polygon);
    run(&mut e, "hardedge.select");
    assert_eq!(e.scene.selection.mode, Mode::Edge);
    assert_eq!(e.scene.selection.edges.to_vec(), [marked]);
    run(&mut e, "hardedge.select type:soft mode:add");
    assert_eq!(e.scene.selection.edges.len(), 40);
    run(&mut e, "hardedge.select type:hard mode:remove");
    assert_eq!(e.scene.selection.edges.len(), 39);
    run(&mut e, "hardedge.select soft");
    assert_eq!(e.scene.selection.edges.len(), 39);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(listed(&e).len(), 1);
}

#[test]
fn wrong_words_are_refused_and_change_nothing() {
    let mut e = editor(bumpy(), Mode::Edge);
    let before = e.scene.clone();
    for line in [
        "hardedge.set type:medium",
        "hardedge.set mode:boundary",
        "hardedge.select mode:toggle",
    ] {
        let ran = command_line::run_line(&mut e, line).expect("headless");
        assert!(ran.is_err(), "{line}");
        assert_eq!(e.scene, before);
    }
}

#[test]
fn hard_edges_and_the_switch_survive_save_and_reopen() {
    let feature = scene_features::version_of("hard_edges").unwrap();
    let version = |bytes: &[u8]| {
        let file: serde_json::Value = serde_json::from_slice(bytes).unwrap();
        file["version"].as_u64().unwrap()
    };
    let plain = editor(bumpy(), Mode::Edge);
    let bytes = persistence::encode(&plain.scene).unwrap();
    assert!(version(&bytes) < u64::from(feature));
    let mut e = editor(bumpy(), Mode::Edge);
    run(&mut e, "hardedge.set");
    let mut off = editor(bumpy(), Mode::Edge);
    run(&mut off, "smoothing.set crease_by_hard_edges:false");
    assert!(!off.scene.smoothing.crease_by_hard_edges);
    for scene in [&e.scene, &off.scene] {
        let bytes = persistence::encode(scene).unwrap();
        assert_eq!(version(&bytes), u64::from(feature));
        assert_eq!(&persistence::decode(&bytes).unwrap(), scene);
    }
}

#[test]
fn freezing_keeps_hard_edges_on_the_small_edges() {
    let mut mesh = hard(
        &bumpy(),
        &[(at(4, 2, 1), at(4, 2, 2)), (at(4, 2, 2), at(4, 2, 3))],
    );
    let faces = mesh.faces.len();
    for kind in [
        PolygonRepresentation::Subdivs,
        PolygonRepresentation::CatmullClark,
    ] {
        mesh.attributes.representations = vec![kind; faces];
        let settings = subdivision::SubdivisionSettings {
            subdivision_level: 2,
            catmull_clark_level: 2,
            ..Default::default()
        };
        let frozen = subdivision::freeze(&mesh, &settings).unwrap();
        let edges = hard_edges(&frozen).unwrap();
        assert_eq!(edges.len(), 8, "{kind:?}");
        for &(a, b) in edges {
            for p in [a, b] {
                assert!((frozen.vertices[p as usize].x - 2.).abs() < 1e-9);
            }
        }
    }
}
