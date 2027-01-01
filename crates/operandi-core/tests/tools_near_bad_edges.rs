//! Bevel, Thicken, Edge Bevel, Edge Extrude, Vertex Bevel and Merge Vertices
//! on a mesh with bad edges (GitHub #3109, BED-30..72). Acceptance criteria:
//!
//! 1. Away from the bad edge each tool gives a clean mesh's result.
//! 2. Bevel with Group Polygons on folds round an edge three polygons
//!    share: one new point at each end, one wall if a polygon there isn't
//!    picked.
//! 3. Thicken gives each side its own thickness.
//! 4. Edge Bevel, Edge Extrude and Vertex Bevel at such an edge put a new
//!    point on every edge there, the third polygon's too.
//! 5. A polygon facing the other way beside the pick stays that way, and
//!    the new polygons face the way most do. Where the polygons on the
//!    picked edge itself face opposite ways, the tool says so.
//! 6. UVs follow; undo, redo and save and reopen agree; a refusal changes
//!    nothing.
//!
//! The shapes and numbers are the measured ones: a flat 6 x 6 grid at
//! X 1..7, Z 2..8 whose edge between points 17 and 24 is bad.
use glam::{DVec2, DVec3};
use operandi_core::*;

const EDGE: (u32, u32) = (17, 24);
/// The quads on that edge: at smaller X, at larger X, and the standing one.
const LEFT: u32 = 14;
const RIGHT: u32 = 15;
const STANDING: u32 = 36;

fn face(vertices: &[u32]) -> Face {
    Face {
        vertices: vertices.to_vec(),
        uv: None,
        material: "M".into(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

fn clean() -> Mesh {
    let mut m = Mesh::default();
    for z in 0..7 {
        for x in 0..7 {
            m.vertices
                .push(DVec3::new(f64::from(x) + 1., 0., f64::from(z) + 2.));
        }
    }
    for z in 0..6u32 {
        for x in 0..6u32 {
            let a = z * 7 + x;
            m.faces.push(face(&[a, a + 7, a + 8, a + 1]));
        }
    }
    m
}

fn recorded(mut m: Mesh) -> Mesh {
    m.attributes.extrude_edge_uses = interchange::edge_exceptions(&m);
    m.validate().unwrap();
    m
}

/// A quad stands on the edge, 1 high, facing smaller X.
fn with_standing() -> Mesh {
    let mut m = clean();
    m.vertices.push(DVec3::new(4., 1., 5.));
    m.vertices.push(DVec3::new(4., 1., 4.));
    m.faces.push(face(&[17, 24, 49, 50]));
    recorded(m)
}

/// The quad at smaller X is flipped.
fn with_flipped() -> Mesh {
    let mut m = clean();
    m.faces[LEFT as usize].vertices.reverse();
    recorded(m)
}

fn bevel(m: &Mesh, picked: &[u32], grouped: bool) -> Result<Mesh> {
    let options = BevelOptions::default();
    bevel_geometry(m, picked, 0.2, 0.1, grouped, &options, None).map(|r| r.mesh)
}

fn thicken(m: &Mesh, picked: &[u32]) -> Result<Mesh> {
    let p = SmoothShiftParameters {
        offset: 0.2,
        thicken: true,
        ..Default::default()
    };
    smooth_shift_geometry(m, picked, p, None).map(|r| r.mesh)
}

fn edge_bevel(m: &Mesh, picked: &[(u32, u32)], rows: u32) -> Result<Mesh> {
    edge_bevel_geometry(m, picked, 0.1, rows, 0., false).map(|r| r.0)
}

fn edge_extrude(m: &Mesh, picked: &[(u32, u32)]) -> Result<Mesh> {
    edge_extrude_geometry(m, picked, 0.2, 0.1).map(|r| r.0)
}

fn vertex_bevel(m: &Mesh, picked: &[u32]) -> Result<Mesh> {
    vertex_bevel_geometry(m, picked, 0.1).map(|r| r.0)
}

fn merge(m: &Mesh, picked: &[u32]) -> Result<Mesh> {
    let options = MergeOptions::default();
    let merge = VertexCommand::Merge {
        distance: 1.1,
        options,
    };
    vertex_command_geometry(m, picked, merge).map(|r| r.0)
}

type Run = fn(&Mesh) -> Result<Mesh>;
type Corners = Vec<[i64; 3]>;

/// A polygon's corner positions in ten-thousandths, from its lowest one on.
fn corners(m: &Mesh, f: usize) -> Corners {
    let at = |&v: &u32| (m.vertices[v as usize] * 1e4).round().to_array();
    let mut ring: Corners = (m.faces[f].vertices.iter())
        .map(|v| at(v).map(|x| x as i64))
        .collect();
    let low = (0..ring.len()).min_by_key(|&c| ring[c]).unwrap();
    ring.rotate_left(low);
    ring
}

fn polygons(m: &Mesh) -> Vec<Corners> {
    let mut all: Vec<_> = (0..m.faces.len()).map(|f| corners(m, f)).collect();
    all.sort();
    all
}

fn has_point(m: &Mesh, x: f64, y: f64, z: f64) -> bool {
    let at = DVec3::new(x, y, z);
    m.vertices.iter().any(|p| p.distance(at) < 1e-5)
}

fn counts(m: &Mesh) -> [usize; 2] {
    m.validate().unwrap();
    [m.vertices.len(), m.faces.len()]
}

#[test]
fn away_from_the_bad_edge_the_result_is_a_clean_meshs() {
    let tools: [(&str, Run); 8] = [
        ("Bevel", |m| bevel(m, &[5, 11], true)),
        ("Bevel at its end", |m| bevel(m, &[9], true)),
        ("Bevel, no group", |m| bevel(m, &[5, 11], false)),
        ("Thicken", |m| thicken(m, &[5, 11])),
        ("Edge Bevel", |m| edge_bevel(m, &[(12, 19), (33, 40)], 1)),
        ("Edge Extrude", |m| edge_extrude(m, &[(12, 19), (33, 40)])),
        ("Vertex Bevel", |m| vertex_bevel(m, &[12, 33])),
        ("Merge", |m| merge(m, &[12, 19])),
    ];
    for (name, run) in tools {
        let plain = run(&clean()).unwrap();
        let want = polygons(&plain);
        for source in [with_standing(), with_flipped()] {
            let out = run(&source).unwrap_or_else(|e| panic!("{name}: {e}"));
            out.validate().unwrap();
            // Only the polygon that isn't in the clean mesh differs.
            let odd: Vec<_> = (polygons(&out).into_iter())
                .filter(|p| !want.contains(p))
                .collect();
            assert_eq!(odd.len(), 1, "{name}: {odd:?}");
            // Thicken's walls stand on edges that keep both polygons.
            let bad = |m: &Mesh| m.attributes.extrude_edge_uses.len();
            assert_eq!(bad(&out), bad(&plain) + bad(&source), "{name}");
        }
    }
}

#[test]
fn a_grouped_bevel_folds_round_a_shared_edge() {
    let m = with_standing();
    // BED-38: the shared point is where the moved polygons meet; BED-37: no
    // wall at the edge.
    let all = bevel(&m, &[LEFT, RIGHT, STANDING], true).unwrap();
    assert_eq!(counts(&all), [59, 46]);
    assert!(has_point(&all, 3.8, 0.2, 4.1) && has_point(&all, 3.8, 0.2, 4.9));
    // BED-37, BED-39: with two picked there is one wall.
    let wall = |m: &Mesh| {
        let on_edge = |f: &&Face| f.vertices.contains(&EDGE.0) && f.vertices.contains(&EDGE.1);
        m.faces.iter().filter(on_edge).count()
    };
    let flat = bevel(&m, &[LEFT, RIGHT], true).unwrap();
    assert_eq!(counts(&flat), [57, 44]);
    assert!(has_point(&flat, 4., 0.2, 4.1) && has_point(&flat, 4., 0.2, 4.9));
    // The wall and the standing quad.
    assert_eq!(wall(&flat), 2);
    let corner = bevel(&m, &[RIGHT, STANDING], true).unwrap();
    assert_eq!(counts(&corner), [57, 44]);
    assert!(has_point(&corner, 3.8, 0.2, 4.1) && has_point(&corner, 3.8, 0.2, 4.9));
    assert_eq!(wall(&corner), 2);
    // BED-35: without the group each by itself.
    let apart = bevel(&m, &[LEFT, RIGHT, STANDING], false).unwrap();
    assert_eq!(counts(&apart), [63, 49]);
    // More than one segment isn't measured there.
    let two = BevelOptions {
        segments: 2,
        ..Default::default()
    };
    let err = bevel_geometry(&m, &[LEFT, RIGHT], 0.2, 0.1, true, &two, None).unwrap_err();
    assert!(err.contains("1 Segment"), "{err}");
}

#[test]
fn thicken_gives_each_side_its_own_thickness() {
    let m = with_standing();
    // BED-40..42.
    let all = thicken(&m, &[LEFT, RIGHT, STANDING]).unwrap();
    assert_eq!(counts(&all), [61, 49]);
    assert!(has_point(&all, 4., 0.2, 4.) && has_point(&all, 3.8, 0., 4.));
    let corner = thicken(&m, &[RIGHT, STANDING]).unwrap();
    assert_eq!(counts(&corner), [59, 47]);
    let triangles = corner.faces.iter().filter(|f| f.vertices.len() == 3);
    assert_eq!(triangles.count(), 1);
    // BED-60: a flipped neighbour goes the other way, with one wall between.
    let parted = thicken(&with_flipped(), &[LEFT, RIGHT]).unwrap();
    assert_eq!(counts(&parted), [57, 45]);
    assert!(has_point(&parted, 4., 0.2, 4.) && has_point(&parted, 4., -0.2, 4.));
}

#[test]
fn edge_and_point_tools_cut_the_third_polygon_too() {
    let m = with_standing();
    let next = (EDGE.1, 31);
    let bevelled = [
        (vec![EDGE], [57, 40]),
        (vec![next], [56, 40]),
        (vec![(24, 25)], [56, 40]),
        (vec![EDGE, next], [58, 42]),
    ];
    for (picked, want) in bevelled {
        let out = edge_bevel(&m, &picked, 1).unwrap();
        assert_eq!(counts(&out), want, "{picked:?}");
        // BED-50: the upright edge gets a point as well.
        assert!(has_point(&out, 4., 0.1, 5.), "{picked:?}");
    }
    // BED-51, BED-57: no bad edge is left, and the end pieces are clean.
    let out = edge_bevel(&m, &[EDGE], 1).unwrap();
    assert!(out.attributes.extrude_edge_uses.is_empty());
    let extruded = [
        (vec![EDGE], [59, 43]),
        (vec![next], [58, 44]),
        (vec![(24, 25)], [58, 44]),
        (vec![EDGE, next], [61, 45]),
    ];
    for (picked, want) in extruded {
        let out = edge_extrude(&m, &picked).unwrap();
        assert_eq!(counts(&out), want, "{picked:?}");
        assert!(has_point(&out, 4., 0.1, 5.), "{picked:?}");
    }
    // BED-52: raised along the mean of all polygons on the picked edges.
    let out = edge_extrude(&m, &[EDGE]).unwrap();
    assert!(has_point(&out, 3.91056, 0.17889, 4.));
    let out = edge_extrude(&m, &[EDGE, next]).unwrap();
    assert!(has_point(&out, 3.95149, 0.19403, 5.));
    // BED-55, BED-56.
    let out = vertex_bevel(&m, &[EDGE.0, EDGE.1]).unwrap();
    assert_eq!(counts(&out), [59, 39]);
    assert!(out.faces.iter().filter(|f| f.vertices.len() == 5).count() >= 2);
    let out = merge(&m, &[EDGE.0, EDGE.1]).unwrap();
    assert_eq!(counts(&out), [50, 37]);
    assert!(has_point(&out, 4., 0., 4.5));
    // More than one flat segment isn't measured there.
    let err = edge_bevel(&m, &[EDGE], 2).unwrap_err();
    assert!(err.contains("one flat segment"), "{err}");
}

/// BED-53: the strip joins the first polygon in the list that runs one way
/// along the edge with the first that runs the other way.
#[test]
fn the_strip_joins_the_first_polygon_of_each_direction() {
    // Ordinary neighbours are beside all but the standing quad.
    let ordered = |standing_first: bool| {
        let mut m = with_standing();
        if standing_first {
            m.faces.rotate_right(1);
        }
        recorded(m)
    };
    let strip_side = |out: &Mesh, x: f64, y: f64| {
        let has = |x: f64, y: f64, z: f64| {
            let at = DVec3::new(x, y, z);
            move |v: &u32, out: &Mesh| out.vertices[*v as usize].distance(at) < 1e-9
        };
        out.faces[37..].iter().any(|f| {
            [(3.9, 0., 4.), (3.9, 0., 5.), (x, y, 4.), (x, y, 5.)]
                .iter()
                .all(|&(x, y, z)| f.vertices.iter().any(|v| has(x, y, z)(v, out)))
        })
    };
    let last = edge_bevel(&ordered(false), &[EDGE], 1).unwrap();
    assert!(strip_side(&last, 4.1, 0.));
    let first = edge_bevel(&ordered(true), &[EDGE], 1).unwrap();
    assert!(strip_side(&first, 4., 0.1));
    // BED-57: the end pieces share the strip's ends and nothing overlaps.
    for out in [&last, &first] {
        assert_eq!(counts(out), [57, 40]);
        assert!(out.attributes.extrude_edge_uses.is_empty());
    }
    // Only the three polygons, with nothing round them: one end piece each.
    let mut alone = with_standing();
    let keep = [LEFT, RIGHT, STANDING].map(|f| alone.faces[f as usize].clone());
    alone.faces.clear();
    alone.faces.extend(keep);
    let out = edge_bevel(&recorded(alone), &[EDGE], 1).unwrap();
    assert_eq!(out.faces.len(), 6);
    assert!(out.attributes.extrude_edge_uses.is_empty());
}

/// Four polygons on the edge, or all three with others beside them, aren't
/// measured with every tool: refused, and nothing changes.
#[test]
fn what_is_not_measured_is_refused() {
    let mut four = with_standing();
    four.vertices.push(DVec3::new(4., -1., 5.));
    four.vertices.push(DVec3::new(4., -1., 4.));
    four.faces.push(face(&[24, 17, 52, 51]));
    let four = recorded(four);
    let err = edge_bevel(&four, &[EDGE], 1).unwrap_err();
    assert!(err.contains("three or more polygons share"), "{err}");
    let m = with_standing();
    let err = edge_bevel_geometry(&m, &[EDGE], 0.1, 1, 0., true).unwrap_err();
    assert!(err.contains("Edge Chamfer"), "{err}");
}

#[test]
fn a_flipped_neighbour_stays_flipped_and_a_flipped_edge_is_refused() {
    let m = with_flipped();
    // BED-72: the clean mesh's result, but for the flipped polygon.
    let tools: [(&str, Run); 4] = [
        ("Edge Bevel", |m| edge_bevel(m, &[(24, 31)], 1)),
        ("Edge Bevel, rows", |m| edge_bevel(m, &[(24, 25)], 3)),
        ("Edge Extrude", |m| edge_extrude(m, &[(24, 31)])),
        ("Vertex Bevel", |m| vertex_bevel(m, &[17, 24])),
    ];
    for (name, run) in tools {
        let out = run(&m).unwrap_or_else(|e| panic!("{name}: {e}"));
        out.validate().unwrap();
        let mut want = run(&clean()).unwrap();
        want.faces[LEFT as usize].vertices.reverse();
        assert_eq!(polygons(&out), polygons(&want), "{name}");
    }
    // BED-71.
    for err in [
        bevel(&m, &[LEFT, RIGHT], true).unwrap_err(),
        edge_bevel(&m, &[EDGE], 1).unwrap_err(),
        edge_extrude(&m, &[EDGE]).unwrap_err(),
    ] {
        assert!(err.contains("face opposite ways"), "{err}");
    }
    // BED-60, BED-64.
    assert_eq!(counts(&bevel(&m, &[LEFT, RIGHT], false).unwrap()), [57, 44]);
    assert_eq!(counts(&merge(&m, &[EDGE.0, EDGE.1]).unwrap()), [48, 36]);
}

#[test]
fn uvs_follow_onto_the_third_polygon() {
    let mut m = with_standing();
    // Each corner's UV is its place seen from the side the polygon faces.
    let rows = (m.faces.iter().enumerate())
        .map(|(f, face)| {
            let at = |&v: &u32| m.vertices[v as usize];
            let uv = |p: DVec3| {
                let across = if f == STANDING as usize { p.y } else { p.x };
                Some(DVec2::new(across, p.z))
            };
            face.vertices.iter().map(|v| uv(at(v))).collect()
        })
        .collect();
    m.uv_maps.insert("Texture".into(), rows);
    m.validate().unwrap();
    for out in [
        edge_bevel(&m, &[EDGE], 1).unwrap(),
        edge_bevel(&m, &[(24, 31)], 1).unwrap(),
        edge_extrude(&m, &[(24, 31)]).unwrap(),
        vertex_bevel(&m, &[EDGE.0, EDGE.1]).unwrap(),
    ] {
        out.validate().unwrap();
        let rows = &out.uv_maps["Texture"][STANDING as usize];
        let ring = &out.faces[STANDING as usize].vertices;
        for (&v, uv) in ring.iter().zip(rows) {
            let p = out.vertices[v as usize];
            assert!(uv.unwrap().distance(DVec2::new(p.y, p.z)) < 1e-9);
        }
    }
}

fn editor(mesh: Mesh) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.synchronize_identities().unwrap();
    e
}

fn mesh(e: &Editor) -> &Mesh {
    &e.scene.active().unwrap().mesh
}

#[test]
fn the_tools_undo_redo_and_reopen() {
    let source = with_standing();
    let mut e = editor(source.clone());
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    e.scene.selection.edges = vec![EDGE].into();
    e.dispatch(Command::Activate(Tool::EdgeBevel)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.chamfer.offset = 0.1;
    p.chamfer.segments = 1;
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    let made = mesh(&e).clone();
    assert_eq!(counts(&made), [57, 40]);
    let saved = persistence::encode(&e.scene).unwrap();
    let reopened = persistence::decode(&saved).unwrap();
    assert_eq!(reopened.items, e.scene.items);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(*mesh(&e), source);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(*mesh(&e), made);
}
