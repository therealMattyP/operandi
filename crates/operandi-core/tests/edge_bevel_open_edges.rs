//! Open edges with the Edge Bevel tool (Boundary Extend): the flap Edge
//! Chamfer grows there (ECO-06, `edge_chamfer_boundary_extend.rs`), carried
//! over (the maintainer, 2027-01-02).
use glam::DVec3;
use operandi_core::*;

/// A flat grid of 2 by 2 unit squares; points run along X, then Z.
fn sheet() -> Mesh {
    let quad = |at: u32| Face {
        vertices: vec![at, at + 3, at + 4, at + 1],
        uv: None,
        material: "Paint".into(),
        smooth: false,
        part: None,
        material_label: None,
    };
    Mesh {
        vertices: (0..9)
            .map(|i| DVec3::new(f64::from(i % 3), 0., f64::from(i / 3)))
            .collect(),
        faces: [0, 1, 3, 4].map(quad).to_vec().into(),
        ..Default::default()
    }
}
const RIM: (u32, u32) = (0, 1);
const INNER: (u32, u32) = (1, 4);

fn settings(chamfer: bool) -> EdgeBevelSettings {
    EdgeBevelSettings {
        width: 0.1,
        rows: 2,
        depth: 100.,
        chamfer,
        options: Default::default(),
    }
}

fn bevel(edges: &[(u32, u32)], s: &EdgeBevelSettings) -> Mesh {
    let m = edge_bevel_tool(&sheet(), edges, s, None).unwrap().mesh;
    m.validate().unwrap();
    m
}

fn size(m: &Mesh) -> DVec3 {
    let all = |f: fn(DVec3, DVec3) -> DVec3| m.vertices.iter().copied().reduce(f).unwrap();
    all(DVec3::max) - all(DVec3::min)
}

#[test]
fn an_open_edge_grows_the_same_flap_as_with_edge_chamfer() {
    // The tools end a strip inside the sheet differently, so what the open
    // edges add is compared.
    let inner: Vec<_> = (sheet().edges().into_iter())
        .filter(|&(a, b)| a == 4 || b == 4)
        .collect();
    for (edges, others) in [
        (vec![RIM], vec![]),
        (vec![RIM, INNER], vec![INNER]),
        (sheet().edges(), inner),
    ] {
        let added = |chamfer| {
            let s = settings(chamfer);
            let before = if others.is_empty() {
                sheet()
            } else {
                bevel(&others, &s)
            };
            let after = bevel(&edges, &s);
            (after.faces.len() - before.faces.len(), size(&after))
        };
        let (bevelled, chamfered) = (added(false), added(true));
        assert_eq!(bevelled.0, chamfered.0);
        assert!(bevelled.1.distance(chamfered.1) < 1e-9);
    }
}

/// Width moves the sides of a square edge 1.414 times the value, so the flap
/// is that high too.
#[test]
fn width_makes_the_flap_as_high_as_a_square_edges_sides() {
    let mut s = settings(false);
    s.options.mode = EdgeBevelMode::Width;
    let high = size(&bevel(&[RIM], &s)).z - 2.;
    assert!(
        (high - 0.1 * std::f64::consts::SQRT_2).abs() < 1e-9,
        "{high}"
    );
}

#[test]
fn off_bevels_the_others_and_leaves_open_edges() {
    let mut s = settings(false);
    s.options.boundary_extend = false;
    assert_eq!(bevel(&[RIM], &s), sheet());
    assert_eq!(bevel(&[RIM, INNER], &s), bevel(&[INNER], &s));
}

/// Everything else that bevels keeps refusing, so a saved Mesh Stack step
/// gives what it gave.
#[test]
fn only_the_tool_takes_open_edges() {
    let error = edge_bevel_with(&sheet(), &[RIM], &settings(false), None).unwrap_err();
    assert!(error.contains("between two polygons"), "{error}");
}

#[test]
fn bad_settings_are_refused_on_open_edges_too() {
    let mut s = settings(false);
    s.width = f64::NAN;
    assert!(edge_bevel_tool(&sheet(), &[RIM], &s, None).is_err());
    assert!(edge_bevel_tool(&sheet(), &[], &settings(false), None).is_err());
}

/// The whole tool: it starts on an open edge, previews, drops, undoes,
/// redoes, saves and cancels.
#[test]
fn the_tool_previews_drops_undoes_and_saves() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = sheet().into();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    e.scene.selection.edges = vec![RIM].into();
    let before = e.scene.clone();
    let preview = |e: &mut Editor| {
        let mut p = e.session.live.as_ref().unwrap().params.clone();
        assert!(p.edge_bevel.boundary_extend);
        p.chamfer.offset = 0.1;
        e.dispatch(Command::Preview(p)).unwrap();
        assert_eq!(e.scene.active().unwrap().mesh.faces.len(), 5);
    };
    e.dispatch(Command::Activate(Tool::EdgeBevel)).unwrap();
    preview(&mut e);
    e.dispatch(Command::Drop).unwrap();
    let after = e.scene.clone();
    assert_eq!(after.selection.edges.to_vec(), [RIM]);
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
    e.dispatch(Command::Activate(Tool::EdgeBevel)).unwrap();
    preview(&mut e);
    e.dispatch(Command::Cancel).unwrap();
    assert_eq!(e.scene, before);
}
