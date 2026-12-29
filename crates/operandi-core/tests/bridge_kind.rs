//! What kind of polygons Bridge makes (Jason, 2026-12-26): the kind of the
//! polygons it joins when they are all the same subdivision kind, plain
//! polygons when they aren't or are mixed.
use glam::DVec3;
use operandi_core::PolygonRepresentation::{CatmullClark, Face as Plain, Subdivs};
use operandi_core::*;

/// A row of quads on z = 0, one per kind, all facing +Z. Quad `x` spans
/// x..x + 1.
fn row(kinds: &[PolygonRepresentation]) -> Mesh {
    let n = kinds.len() as u32;
    let mut mesh = Mesh {
        vertices: (0..2)
            .flat_map(|y| (0..=n).map(move |x| DVec3::new(x as f64, y as f64, 0.)))
            .collect(),
        faces: (0..n)
            .map(|x| Face {
                vertices: vec![x, x + 1, x + n + 2, x + n + 1],
                uv: None,
                material: "Default".into(),
                material_label: None,
                smooth: false,
                part: None,
            })
            .collect(),
        ..Default::default()
    };
    mesh.attributes.representations = kinds.to_vec();
    mesh.validate().unwrap();
    mesh
}

/// Enough segments for the bridge to arc off the row's plane; a straight one
/// would be flat with no area.
fn arched() -> BridgeParameters {
    BridgeParameters {
        segments: 4,
        ..Default::default()
    }
}

/// The kinds of the polygons a polygon bridge adds.
fn bridged(mesh: &Mesh, selected: &[u32]) -> Vec<PolygonRepresentation> {
    let out = bridge_geometry(mesh, selected, arched()).unwrap().mesh;
    let kept = mesh.faces.len() - selected.len();
    assert!(out.faces.len() > kept);
    out.attributes.representations[kept..].to_vec()
}

#[test]
fn the_joined_polygons_decide_not_their_neighbours() {
    for (ends, between) in [(Subdivs, Plain), (CatmullClark, Plain), (Plain, Subdivs)] {
        let mesh = row(&[ends, between, ends]);
        assert_eq!(bridged(&mesh, &[0, 2]), vec![ends; 16], "{ends:?}");
    }
}

#[test]
fn mixed_polygons_make_plain_ones() {
    for (a, b) in [
        (Subdivs, Plain),
        (Plain, Subdivs),
        (Subdivs, CatmullClark),
        (CatmullClark, Plain),
    ] {
        // The neighbour is subdivision, so copying it would show.
        let mesh = row(&[a, Subdivs, b]);
        assert_eq!(bridged(&mesh, &[0, 2]), vec![Plain; 16], "{a:?} {b:?}");
    }
    // Mixed inside one of the two sides.
    let mesh = row(&[Subdivs, Plain, Subdivs, Subdivs, Subdivs]);
    assert_eq!(bridged(&mesh, &[0, 1, 3, 4]), vec![Plain; 24]);
}

#[test]
fn an_edge_bridge_follows_the_polygons_at_its_edges() {
    for (a, b, expected) in [
        (Subdivs, Subdivs, Subdivs),
        (CatmullClark, CatmullClark, CatmullClark),
        (Plain, Plain, Plain),
        (Subdivs, Plain, Plain),
        (Subdivs, CatmullClark, Plain),
    ] {
        // Take the middle quad out to leave a gap between two borders.
        let mut mesh = row(&[a, Plain, b]);
        mesh.faces.remove(1);
        mesh.attributes.representations.remove(1);
        let (out, _) = edge_bridge_geometry(&mesh, &[(1, 5), (2, 6)], 2, 0).unwrap();
        let kinds = &out.attributes.representations;
        assert_eq!(kinds[..2], [a, b]);
        assert_eq!(kinds[2..], [expected; 2], "{a:?} {b:?}");
    }
}

#[test]
fn apply_undo_and_redo_keep_the_kinds() {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = row(&[CatmullClark, Plain, CatmullClark]).into();
    e.synchronize_identities().unwrap();
    e.scene.selection.mode = Mode::Polygon;
    e.scene.selection.faces = vec![0, 2].into();
    let before = e.scene.clone();
    e.dispatch(Command::ArmBridge).unwrap();
    e.dispatch(Command::ConfigureBridge(arched())).unwrap();
    e.dispatch(Command::Apply).unwrap();
    let after = e.scene.clone();
    let kinds = |s: &Scene| s.active().unwrap().mesh.attributes.representations.clone();
    assert_eq!(kinds(&after)[1..], [CatmullClark; 16]);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(kinds(&e.scene), kinds(&before));
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(kinds(&e.scene), kinds(&after));
}
