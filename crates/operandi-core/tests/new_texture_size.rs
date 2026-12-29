//! The size and place a new texture's locator starts with (MLF-Q05 in
//! docs/questions/materials-findings-2026-12-24.md).
use glam::DVec3;
use operandi_core::procedural::ProceduralKind;
use operandi_core::shader_tree::{NewLayer, NodeId, NodeKind, ShaderTreeEdit};
use operandi_core::*;

/// An editor with one box item per (centre, size), all on `material`.
fn boxes(list: &[(DVec3, DVec3)], material: &str) -> Editor {
    let mut e = Editor::default();
    for &(centre, size) in list {
        e.dispatch(Command::NewMesh).unwrap();
        let mut mesh = Mesh::box_mesh(centre, size, 0).unwrap();
        for f in &mut mesh.faces {
            f.material = material.into();
        }
        e.scene.active_mut().unwrap().mesh = mesh.into();
    }
    e
}

/// Add `layer` over the layer `at` (the base material's place when `None`)
/// and give its locator's position and size.
fn add(e: &mut Editor, layer: NewLayer, at: Option<NodeId>) -> (DVec3, DVec3) {
    let before: Vec<NodeId> = e.scene.shader_tree.nodes.iter().map(|n| n.id).collect();
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Add {
        layer,
        selected: at,
    }))
    .unwrap();
    let node = (e.scene.shader_tree.nodes.iter()).find(|n| !before.contains(&n.id));
    let NodeKind::Texture(t) = &node.unwrap().kind else {
        panic!("not a texture");
    };
    let t = &e.scene.item(t.locator.unwrap()).unwrap().transform;
    (t.translation, t.scale)
}

fn close(a: DVec3, b: DVec3) -> bool {
    a.distance(b) < 1e-9
}

#[test]
fn a_pattern_is_a_tenth_of_the_longest_side() {
    let place = DVec3::X * 5.;
    let cases = [
        (DVec3::ZERO, DVec3::ONE, 0.1),
        (DVec3::ZERO, DVec3::new(2., 1., 1.), 0.2),
        (DVec3::ZERO, DVec3::new(4., 2., 6.), 0.6),
        (DVec3::ZERO, DVec3::splat(0.1), 0.01),
        (place, DVec3::ONE, 0.1),
    ];
    for (centre, size, want) in cases {
        let mut e = boxes(&[(centre, size)], "Default");
        let (at, scale) = add(&mut e, NewLayer::Procedural(ProceduralKind::Noise), None);
        assert!(close(scale, DVec3::splat(want)), "{size}: {scale}");
        assert!(close(at, centre), "{size}: {at}");
    }
}

/// The item's own move and scale don't count, and nothing at all is 1 m.
#[test]
fn only_the_shape_counts() {
    let mut e = boxes(&[(DVec3::ZERO, DVec3::ONE)], "Default");
    let item = e.scene.active_mut().unwrap();
    item.transform.translation = DVec3::splat(7.);
    item.transform.scale = DVec3::splat(3.);
    let (at, scale) = add(&mut e, NewLayer::Procedural(ProceduralKind::Noise), None);
    assert!(close(at, DVec3::ZERO) && close(scale, DVec3::splat(0.1)));
    let (at, scale) = add(
        &mut Editor::default(),
        NewLayer::Procedural(ProceduralKind::Noise),
        None,
    );
    assert!(close(at, DVec3::ZERO) && close(scale, DVec3::ONE));
}

/// Everything the layer covers counts, whatever is selected.
#[test]
fn every_covered_mesh_counts() {
    let two = [
        (DVec3::ZERO, DVec3::ONE),
        (DVec3::X * 10., DVec3::splat(4.)),
    ];
    // From -0.5 to 12 along X.
    let mut e = boxes(&two, "Default");
    let (_, scale) = add(&mut e, NewLayer::Procedural(ProceduralKind::Noise), None);
    assert!(close(scale, DVec3::splat(1.25)), "{scale}");
}

#[test]
fn a_gradient_fills_the_box_and_is_1_m_where_it_is_flat() {
    let centre = DVec3::new(5., 3., -2.);
    let size = DVec3::new(4., 2., 6.);
    for layer in [NewLayer::Gradient, NewLayer::Constant] {
        let mut e = boxes(&[(centre, size)], "Default");
        let (at, scale) = add(&mut e, layer, None);
        assert!(close(at, centre) && close(scale, size), "{at} {scale}");
    }
    let mut e = boxes(&[(DVec3::ZERO, DVec3::new(6., 1., 6.))], "Default");
    let item = e.scene.active_mut().unwrap();
    // The box's floor alone: nothing along Y.
    let mut mesh = (*item.mesh).clone();
    let floor: Vec<DVec3> = [(-3., -3.), (3., -3.), (3., 3.), (-3., 3.)]
        .map(|(x, z)| DVec3::new(x, 0., z))
        .into();
    mesh.vertices = floor;
    mesh.faces.truncate(1);
    mesh.faces[0].vertices = vec![0, 1, 2, 3];
    item.mesh = mesh.into();
    let (_, scale) = add(&mut e, NewLayer::Gradient, None);
    assert!(close(scale, DVec3::new(6., 1., 6.)), "{scale}");
}

/// An Image Map is placed by UVs and keeps 1 m; one undo takes a new layer
/// and its locator away together.
#[test]
fn an_image_map_keeps_1_m_and_undo_takes_the_layer_back() {
    let mut e = boxes(&[(DVec3::ZERO, DVec3::splat(4.))], "Default");
    let before = e.scene.clone();
    let (_, scale) = add(&mut e, NewLayer::ImageMap, None);
    assert!(close(scale, DVec3::ONE));
    e.dispatch(Command::Undo).unwrap();
    add(&mut e, NewLayer::Procedural(ProceduralKind::Noise), None);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.items, before.items);
    assert_eq!(e.scene.shader_tree, before.shader_tree);
}
