//! Tests for shader tree edits through the editor.
use super::*;
use crate::{Command, Editor};

fn edit(e: &mut Editor, edit: ShaderTreeEdit) {
    e.dispatch(Command::ShaderTree(edit)).unwrap();
}

#[test]
fn set_image_adds_the_picture_in_one_undo_step() {
    let mut e = Editor::default();
    edit(
        &mut e,
        ShaderTreeEdit::Add {
            layer: NewLayer::ImageMap,
            selected: None,
        },
    );
    let map = e.scene.shader_tree.next_id - 1;
    let before = e.scene.clone();
    edit(
        &mut e,
        ShaderTreeEdit::SetImage {
            node: map,
            image: Some(("/pics/grid.png".into(), 8, 4)),
        },
    );
    assert_eq!(e.scene.images.len(), 1);
    let id = e.scene.images[0].id;
    assert!(matches!(
        &e.scene.shader_tree.get(map).unwrap().kind,
        NodeKind::Texture(TextureLayer { source: TextureSource::ImageMap { image: Some(i), .. }, .. }) if *i == id
    ));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
    // Only Image Maps take an image.
    assert!(
        e.dispatch(Command::ShaderTree(ShaderTreeEdit::SetImage {
            node: 4,
            image: None,
        }))
        .is_err()
    );
}

#[test]
fn each_edit_is_one_undo_step_and_drags_fold() {
    let mut e = Editor::default();
    edit(
        &mut e,
        ShaderTreeEdit::Add {
            layer: NewLayer::Group,
            selected: None,
        },
    );
    let group = e.scene.shader_tree.next_id - 1;
    edit(
        &mut e,
        ShaderTreeEdit::SetEnable {
            ids: vec![group, 4],
            enable: false,
        },
    );
    // One opacity drag: three continuing values, one undo step.
    let mut node = e.scene.shader_tree.get(3).unwrap().clone();
    for (k, opacity) in [0.9, 0.7, 0.5].into_iter().enumerate() {
        node.layer.opacity = opacity;
        edit(
            &mut e,
            ShaderTreeEdit::Replace {
                node: node.clone(),
                continuing: k > 0,
            },
        );
    }
    assert_eq!(e.history.undo.len(), 3);
    assert_eq!(e.scene.shader_tree.get(3).unwrap().layer.opacity, 0.5);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.shader_tree.get(3).unwrap().layer.opacity, 1.);
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.shader_tree.get(4).unwrap().layer.enable);
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.shader_tree.is_default());
    e.dispatch(Command::Redo).unwrap();
    assert!(e.scene.shader_tree.get(group).is_some());
    // A refused edit changes nothing and records nothing.
    let undo = e.history.undo.len();
    assert!(
        e.dispatch(Command::ShaderTree(ShaderTreeEdit::Move {
            ids: vec![group],
            drop: Drop {
                parent: Some(group),
                index: 0,
            },
        }))
        .is_err()
    );
    assert_eq!(e.history.undo.len(), undo);
}

#[test]
fn tree_saves_as_version_15_and_reopens() {
    let mut scene = crate::Scene::default();
    let plain = crate::persistence::encode(&scene).unwrap();
    assert!(String::from_utf8_lossy(&plain).contains("\"version\": 4"));
    let group = scene.shader_tree.add(NewLayer::Group, None).unwrap();
    let map = scene
        .shader_tree
        .add(NewLayer::ImageMap, Some(group))
        .unwrap();
    let mut node = scene.shader_tree.get(group).unwrap().clone();
    node.layer.blend = BlendMode::Screen;
    node.name = "Rust".into();
    if let NodeKind::Group(g) = &mut node.kind {
        g.tag_type = TagType::SelectionSet;
        g.tag = TagMask::Name("Top".into());
    }
    scene.shader_tree.replace(node).unwrap();
    // Image adjustments and the new Material channels round-trip.
    let mut node = scene.shader_tree.get(map).unwrap().clone();
    if let NodeKind::Texture(TextureLayer {
        source: TextureSource::ImageMap { settings, .. },
        ..
    }) = &mut node.kind
    {
        settings.gamma = 2.2;
        settings.swizzle = Swizzle::Red;
        settings.alpha = ImageAlpha::AlphaOnly;
        settings.filtering = Filtering::Bicubic;
        settings.invert_blue = true;
    }
    scene.shader_tree.replace(node).unwrap();
    let mut base = scene.shader_tree.get(4).unwrap().clone();
    if let NodeKind::Material(m) = &mut base.kind {
        m.reflection_fresnel = 0.3;
        m.clearcoat_bump = 0.7;
    }
    scene.shader_tree.replace(base).unwrap();
    // A pre-OpenPBR material, so the older version is what is tested.
    scene.shader_tree.legacy_openpbr();
    scene.legacy_textures();
    let bytes = crate::persistence::encode(&scene).unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(text.contains("\"version\": 15"));
    // A layer without a locator (added straight to the tree) gets one
    // when read (texture_locator.rs).
    let mut expected = scene.clone();
    let mut next = expected.next_id;
    expected.give_layers_locators(&mut next, false).unwrap();
    assert_eq!(crate::persistence::decode(&bytes).unwrap(), expected);
    // An older version number with a tree is refused.
    let old = text.replace("\"version\": 15", "\"version\": 13");
    assert!(crate::persistence::decode(old.as_bytes()).is_err());
}

#[test]
fn shading_model_and_match_specular_need_version_17() {
    for (model, matching) in [
        (ShadingModel::PhysicallyBased, true),
        (ShadingModel::EnergyConserving, true),
        (ShadingModel::Principled, false),
    ] {
        let mut scene = crate::Scene::default();
        let mut base = scene.shader_tree.get(4).unwrap().clone();
        if let NodeKind::Material(m) = &mut base.kind {
            m.shading_model = model;
            m.match_specular = matching;
        }
        scene.shader_tree.replace(base).unwrap();
        // A pre-OpenPBR material, so the older version is what is tested.
        scene.shader_tree.legacy_openpbr();
        let bytes = crate::persistence::encode(&scene).unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.contains("\"version\": 17"), "{model:?}");
        assert_eq!(crate::persistence::decode(&bytes).unwrap(), scene);
        let old = text.replace("\"version\": 17", "\"version\": 16");
        assert!(crate::persistence::decode(old.as_bytes()).is_err());
    }
    // The defaults don't need the new version.
    let mut scene = crate::Scene::default();
    let mut base = scene.shader_tree.get(4).unwrap().clone();
    if let NodeKind::Material(m) = &mut base.kind {
        m.roughness = 0.1;
    }
    scene.shader_tree.replace(base).unwrap();
    scene.shader_tree.legacy_openpbr();
    let text = String::from_utf8(crate::persistence::encode(&scene).unwrap()).unwrap();
    assert!(text.contains("\"version\": 15"));
}

#[test]
fn older_files_load_as_principled_with_match_specular_on() {
    // A version 16 file has no match_specular field.
    let mut scene = crate::Scene::default();
    let mut base = scene.shader_tree.get(4).unwrap().clone();
    if let NodeKind::Material(m) = &mut base.kind {
        m.reflection_amount = 1.;
    }
    scene.shader_tree.replace(base).unwrap();
    let bytes = crate::persistence::encode(&scene).unwrap();
    let mut doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    doc["version"] = 16.into();
    fn strip(v: &mut serde_json::Value) {
        match v {
            serde_json::Value::Object(map) => {
                map.remove("match_specular");
                map.values_mut().for_each(strip);
            }
            serde_json::Value::Array(list) => list.iter_mut().for_each(strip),
            _ => {}
        }
    }
    strip(&mut doc);
    let text = serde_json::to_string(&doc).unwrap();
    assert!(!text.contains("match_specular"));
    let read = crate::persistence::decode(text.as_bytes()).unwrap();
    let NodeKind::Material(m) = &read.shader_tree.get(4).unwrap().kind else {
        panic!()
    };
    assert_eq!(m.shading_model, ShadingModel::Principled);
    assert!(m.match_specular);
    assert_eq!(m.reflection_amount, 1.);
}

/// A version 14 document: `scene` encoded, then the fields version 15
/// added taken out and the version number set back.
fn as_version_14(scene: &crate::Scene) -> Vec<u8> {
    let bytes = crate::persistence::encode(scene).unwrap();
    let mut doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    doc["version"] = 14.into();
    fn strip(v: &mut serde_json::Value) {
        match v {
            serde_json::Value::Object(map) => {
                for key in ["reflection_fresnel", "clearcoat_bump", "settings"] {
                    map.remove(key);
                }
                map.values_mut().for_each(strip);
            }
            serde_json::Value::Array(list) => list.iter_mut().for_each(strip),
            _ => {}
        }
    }
    strip(&mut doc);
    serde_json::to_vec(&doc).unwrap()
}

#[test]
fn older_files_keep_their_values_and_their_look() {
    // A version 14 scene: a saved tree whose Base Material has the old
    // starting values (Specular stored as the reflectance 4 %), a red
    // material with 30 % reflectance, and an Image Map.
    let mut scene = crate::Scene::default();
    let red = crate::Material {
        color: [1., 0., 0.],
        specular: 0.3,
        ..Default::default()
    };
    scene.materials.insert("Red".into(), red);
    scene.map_materials_into_default_tree().unwrap();
    let old = MaterialChannels {
        specular_amount: 0.04,
        ..MaterialChannels::before_tier1()
    };
    let mut base = scene.shader_tree.get(4).unwrap().clone();
    base.kind = NodeKind::Material(Box::new(old.clone()));
    scene.shader_tree.replace(base).unwrap();
    scene.shader_tree.add(NewLayer::ImageMap, None).unwrap();
    let red_id = scene.shader_tree.material_for_tag("Red").unwrap();
    let mut red_node = scene.shader_tree.get(red_id).unwrap().clone();
    if let NodeKind::Material(m) = &mut red_node.kind {
        m.specular_amount = 0.3;
    }
    scene.shader_tree.replace(red_node).unwrap();
    scene.legacy_textures();

    let read = crate::persistence::decode(&as_version_14(&scene)).unwrap();
    // Stored values stay; only the genuinely new channels take their
    // defaults, and Specular becomes the amount that renders the same.
    let NodeKind::Material(m) = &read.shader_tree.get(4).unwrap().kind else {
        panic!()
    };
    assert_eq!(m.diffuse_color, [0.8; 3]);
    assert_eq!(m.fresnel, 0.);
    assert_eq!(m.refractive_index, 1.5);
    assert_eq!(m.subsurface_color, [1.; 3]);
    assert_eq!(m.subsurface_distance, 0.01);
    assert_eq!(m.reflection_fresnel, 0.);
    assert_eq!(m.clearcoat_bump, 1.);
    assert!((m.specular_amount - 0.5).abs() < 1e-12);
    let f0 = |s: f64| crate::material::specular_reflectance(s);
    assert!((f0(read.materials["Red"].specular) - 0.3).abs() < 1e-12);
    let NodeKind::Material(r) = &read.shader_tree.get(red_id).unwrap().kind else {
        panic!()
    };
    assert!((f0(r.specular_amount) - 0.3).abs() < 1e-12);
    assert!(read.shader_tree.nodes.iter().any(|n| matches!(
        &n.kind,
        NodeKind::Texture(TextureLayer { source: TextureSource::ImageMap { settings, .. }, .. })
            if **settings == ImageSettings { measured: false, ..ImageSettings::default() }
    )));
    // The untouched old Base Material still renders as the clay.
    let ctx = crate::shader_eval::Context {
        item: 1,
        ancestors: &[],
        material: "Default",
        part: None,
        sets: &[],
        locators: &[],
    };
    let p = read.shader_tree.evaluate(&ctx).principled().normalized();
    assert!(crate::shader_eval::Principled::clay_surfaces().contains(&p));
    // Saving again writes version 15 and doesn't convert twice.
    let again = crate::persistence::decode(&crate::persistence::encode(&read).unwrap()).unwrap();
    assert_eq!(again, read);
}

#[test]
fn older_material_table_converts_and_renders_the_same() {
    // A version 4 file with only a material table (no tree saved).
    let mut scene = crate::Scene::default();
    scene.materials.insert(
        "Default".into(),
        crate::Material {
            color: [0.8; 3],
            specular: 0.04,
            ..Default::default()
        },
    );
    let read = crate::persistence::decode(&as_version_14(&scene)).unwrap();
    assert!((read.materials["Default"].specular - 0.5).abs() < 1e-12);
    assert_eq!(read.materials["Default"].color, [0.8; 3]);
    // Mapped into the default tree it is the old default: clay.
    let tree = read.render_shader_tree();
    let ctx = crate::shader_eval::Context {
        item: 1,
        ancestors: &[],
        material: "Default",
        part: None,
        sets: &[],
        locators: &[],
    };
    let p = tree.evaluate(&ctx).principled().normalized();
    let clay = crate::shader_eval::Principled::clay_surfaces();
    assert!(clay.contains(&p));
}

#[test]
fn set_material_adds_and_updates_the_tag_group() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let mesh = crate::Mesh {
        vertices: vec![glam::DVec3::ZERO, glam::DVec3::X, glam::DVec3::Y],
        faces: vec![crate::Face {
            vertices: vec![0, 1, 2],
            uv: None,
            material: Default::default(),
            smooth: true,
            part: None,
            material_label: None,
        }]
        .into(),
        ..Default::default()
    };
    e.scene.items[0].mesh = mesh.into();
    e.scene.selection.mode = crate::Mode::Polygon;
    e.scene.selection.faces = vec![0].into();
    let blue = crate::Material {
        color: [0., 0., 1.],
        ..Default::default()
    };
    e.dispatch(Command::SetMaterial(crate::MaterialAssignment {
        name: "Blue".into(),
        expected: None,
        material: Some(blue),
    }))
    .unwrap();
    let tree = &e.scene.shader_tree;
    let id = tree.material_for_tag("Blue").unwrap();
    let NodeKind::Material(m) = &tree.get(id).unwrap().kind else {
        panic!()
    };
    assert_eq!(m.diffuse_color, [0., 0., 1.]);
    // Undo takes the tag, the table entry and the group away together.
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.shader_tree.material_for_tag("Blue").is_none());
}
