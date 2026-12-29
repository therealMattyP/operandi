//! Basic materials out and back (LXM-01..17, `materials_own.rs`).
use super::tests::{chunks, face, find, hex, reopen, scene_of, triangle, write_ok};
use super::*;
use crate::shader_tree::{
    MaterialChannels, NewLayer, Node, NodeKind, ShaderTree, ShadingModel, TagMask,
};

fn edit(tree: &mut ShaderTree, id: u64, f: impl FnOnce(&mut Node)) {
    let mut node = tree.get(id).unwrap().clone();
    f(&mut node);
    tree.replace(node).unwrap();
}

fn edit_material(tree: &mut ShaderTree, id: u64, f: impl FnOnce(&mut MaterialChannels)) {
    edit(tree, id, |n| match &mut n.kind {
        NodeKind::Material(m) => f(m),
        _ => panic!("expected a material"),
    });
}

/// Two polygons tagged Red and red, each with its own material.
fn painted() -> Scene {
    let mut mesh = triangle();
    mesh.vertices.push(glam::DVec3::new(2., 3., 1.));
    mesh.faces = ["Red", "red"]
        .into_iter()
        .zip([[0, 1, 2], [1, 3, 2]])
        .map(|(tag, corners)| crate::Face {
            material: tag.into(),
            material_label: Some(tag.into()),
            ..face(&corners)
        })
        .collect();
    let mut scene = scene_of(vec![("Painted", mesh)]);
    let tree = &mut scene.shader_tree;
    for (tag, colour) in [("Red", [0.8, 0.1, 0.05]), ("red", [0.25, 0.5, 0.75])] {
        let id = tree.ensure_material(tag, &Default::default()).unwrap();
        edit_material(tree, id, |m| m.diffuse_color = colour);
    }
    scene
}

fn material<'a>(tree: &'a ShaderTree, tag: &str) -> &'a MaterialChannels {
    let id = tree.material_for_tag(tag).unwrap();
    match &tree.get(id).unwrap().kind {
        NodeKind::Material(m) => m,
        _ => panic!("expected a material"),
    }
}

fn near(a: &MaterialChannels, b: &MaterialChannels) {
    use crate::shader_tree::Channel::*;
    assert_eq!(a.shading_model, b.shading_model);
    let (mut a, mut b) = (a.clone(), b.clone());
    for ((name, x), (_, y)) in a.channels().into_iter().zip(b.channels()) {
        // Only relief textures use these, and they aren't written.
        if matches!(name, "Bump Amplitude" | "Displacement Distance") {
            continue;
        }
        let close = match (&x, &y) {
            (Color(p), Color(q)) => p.iter().zip(q.iter()).all(|(p, q)| (p - q).abs() < 1e-6),
            (Percent(p), Percent(q)) => (**p - **q).abs() < 1e-6,
            (Angle(p), Angle(q)) => (**p - **q).abs() < 1e-4,
            (Number(p, ..), Number(q, ..)) => (**p - **q).abs() < 1e-5,
            _ => x.same(&y),
        };
        assert!(close, "{name}");
    }
}

/// LXM-01, 02, 10 and 13: the items, with the measured bytes of a mask, and
/// the texts nowhere but in the ITEM chunk.
#[test]
fn the_shader_tree_items_are_written_as_measured() {
    let bytes = write_ok(&painted());
    let all = chunks(&bytes);
    let items = find(&all, b"ITEM");
    let kind = |p: &[u8]| {
        let end = p.iter().position(|b| *b == 0).unwrap();
        String::from_utf8(p[..end].to_vec()).unwrap()
    };
    let kinds: Vec<String> = items.iter().map(|p| kind(p)).collect();
    assert_eq!(kinds.iter().filter(|k| *k == "mask").count(), 2);
    assert_eq!(kinds.iter().filter(|k| *k == "advancedMaterial").count(), 3);
    assert_eq!(kinds[kinds.len() - 2..], ["defaultShader", "renderOutput"]);
    // CHNS ptag = Red and CHNS ptyp = Material, as measured.
    let ptag = "43484e53000a70746167000052656400";
    let ptyp = "43484e5300107074797000004d6174657269616c0000";
    let masks: Vec<String> = items
        .iter()
        .filter(|p| kind(p) == "mask")
        .map(|p| hex(p))
        .collect();
    assert!(masks.iter().all(|m| m.contains(ptyp)), "{masks:?}");
    assert_eq!(masks.iter().filter(|m| m.contains(ptag)).count(), 1);
    let action = find(&all, b"ACTN")[0];
    assert!(!action.windows(8).any(|w| w == b"Material"));
    assert!(action.windows(10).any(|w| w == b"principled"));
}

/// Every measured setting comes back, on the right tag (capitals count),
/// and a second export has the same bytes.
#[test]
fn materials_round_trip() {
    let mut scene = painted();
    let tree = &mut scene.shader_tree;
    let models = [ShadingModel::Traditional, ShadingModel::PhysicallyBased];
    for (tag, model) in ["Red", "red"].into_iter().zip(models) {
        let id = tree.material_for_tag(tag).unwrap();
        edit_material(tree, id, |m| {
            m.shading_model = model;
            m.diffuse_amount = 0.22;
            m.specular_color = [0.9, 0.8, 0.7];
            m.specular_amount = 0.35;
            m.roughness = 0.6;
            m.metallic = 0.4;
            m.transparent_color = [0.1, 0.2, 0.3];
            m.transparent_amount = 0.15;
            m.luminous_color = [0.3, 0.6, 0.9];
            m.luminous_intensity = 12.5;
            m.subsurface_color = [0.7, 0.5, 0.3];
            m.subsurface_amount = 0.45;
            m.smoothing = 0.5;
            m.smoothing_angle = 180.;
            m.double_sided = true;
        });
    }
    let base = tree.material_for_tag("Default").unwrap();
    edit_material(tree, base, |m| {
        m.shading_model = ShadingModel::EnergyConserving;
        m.diffuse_color = [0.2; 3];
    });
    let group = tree.get(tree.material_for_tag("red").unwrap()).unwrap();
    let group = group.parent.unwrap();
    edit(tree, group, |n| {
        n.layer.opacity = 0.5;
        n.layer.enable = false;
    });
    let mut notes = Vec::new();
    let bytes = write(&scene, &mut notes).unwrap();
    assert!(notes.is_empty(), "{notes:?}");
    let back = reopen(&bytes);
    for tag in ["Red", "red", "Default"] {
        near(
            material(&scene.shader_tree, tag),
            material(&back.shader_tree, tag),
        );
    }
    let tree = &back.shader_tree;
    let id = tree.material_for_tag("red").unwrap();
    let group = tree.get(tree.get(id).unwrap().parent.unwrap()).unwrap();
    assert_eq!((group.layer.opacity, group.layer.enable), (0.5, false));
    assert_eq!(write_ok(&back), bytes, "second export differs");
}

/// LXM-01: masks above the Base Material, in the tree's own order.
#[test]
fn layers_keep_their_order() {
    let scene = painted();
    let tags = |s: &Scene| -> Vec<Option<String>> {
        s.shader_tree
            .children(None)
            .filter_map(|n| match &n.kind {
                NodeKind::Group(g) => match &g.tag {
                    TagMask::Name(tag) => Some(Some(tag.clone())),
                    _ => None,
                },
                NodeKind::Material(_) => Some(None),
                _ => None,
            })
            .collect()
    };
    let back = reopen(&write_ok(&scene));
    assert_eq!(tags(&back), tags(&scene));
}

/// An untouched Shader Tree is written (LXM-12, 13: no black polygons, no
/// missing output) and reads back as the untouched tree.
#[test]
fn an_untouched_tree_stays_untouched() {
    let bytes = write_ok(&scene_of(vec![("Plain", triangle())]));
    assert!(bytes.windows(12).any(|w| w == b"renderOutput"));
    let back = reopen(&bytes);
    let default = ShaderTree::default();
    assert_eq!(back.shader_tree.nodes.len(), default.nodes.len());
    near(
        material(&back.shader_tree, "Default"),
        material(&default, "Default"),
    );
}

/// What wasn't measured is left out by name.
#[test]
fn the_notes_name_what_a_material_loses() {
    let mut scene = painted();
    let tree = &mut scene.shader_tree;
    let id = tree.material_for_tag("Red").unwrap();
    let name = tree.get(id).unwrap().name.clone();
    edit_material(tree, id, |m| {
        m.refractive_index = 1.5;
        m.sheen = 0.3;
    });
    let layer = tree.add(NewLayer::Constant, None).unwrap();
    let texture = tree.get(layer).unwrap().name.clone();
    let mut notes = Vec::new();
    write(&scene, &mut notes).unwrap();
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains(&format!("{name}: Sheen, Refractive Index")));
    assert!(notes[0].contains(&texture), "{notes:?}");
}

/// LXM-10: a mask takes the tag its polygons are written with.
#[test]
fn masks_follow_the_polygons_own_label() {
    let mut scene = painted();
    let mut mesh = (*scene.items[0].mesh).clone();
    for f in mesh.faces.iter_mut().filter(|f| f.material == "Red") {
        f.material_label = Some("Ruby".into());
    }
    scene.items[0].mesh = mesh.into();
    let back = reopen(&write_ok(&scene));
    assert!(back.shader_tree.material_for_tag("Red").is_none());
    near(
        material(&back.shader_tree, "Ruby"),
        material(&scene.shader_tree, "Red"),
    );
}

/// Writes the painted mesh for a check in the reference: Red and red, each
/// with its own colour and model.
#[test]
#[ignore = "writes a file for a hand check (OPERANDI_LXO_MATERIALS_OUT)"]
fn write_research_file() {
    let out = std::env::var_os("OPERANDI_LXO_MATERIALS_OUT").expect("an output path");
    let mut scene = painted();
    let id = scene.shader_tree.material_for_tag("red").unwrap();
    edit_material(&mut scene.shader_tree, id, |m| {
        m.shading_model = ShadingModel::Traditional;
        m.diffuse_amount = 0.5;
        m.smoothing_angle = 60.;
        m.double_sided = true;
    });
    std::fs::write(out, write_ok(&scene)).unwrap();
}
