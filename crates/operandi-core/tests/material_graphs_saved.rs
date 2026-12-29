//! Materials stage 4 (docs/MATERIALX_GRAPHS.md, AR-32): scene files keep
//! a MaterialX copy of every surface, old scenes upgrade
//! on open, and the Shader Tree's layers win wherever that copy differs.
use glam::DVec3;
use operandi_core::materialx::{saved, tree};
use operandi_core::procedural::ProceduralKind;
use operandi_core::shader_eval::{Context, Expr, Input, Principled};
use operandi_core::shader_tree::{
    ItemMask, NewLayer, NodeKind, ShaderTreeEdit, ShadingModel, TagMask, TagType,
};
use operandi_core::{Command, Editor, Scene, persistence};

fn add(e: &mut Editor, layer: NewLayer, selected: Option<u64>) -> u64 {
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Add { layer, selected }))
        .unwrap();
    e.scene.shader_tree.next_id - 1
}

/// Two cubes, one moved and turned; tagged polygons (material, part,
/// selection set); masked groups and one of every texture source,
/// procedural kind and several gradient inputs.
fn rich_scene() -> Editor {
    let mut e = Editor::default();
    for _ in 0..2 {
        e.scene.new_mesh().unwrap();
    }
    let ids: Vec<u64> = e.scene.items.iter().map(|i| i.id).collect();
    let (a, b) = (ids[ids.len() - 2], ids[ids.len() - 1]);
    for (k, id) in [a, b].into_iter().enumerate() {
        let i = e.scene.items.iter().position(|i| i.id == id).unwrap();
        let item = &mut e.scene.items[i];
        item.mesh = operandi_core::cube_geometry(DVec3::ZERO, DVec3::ONE)
            .unwrap()
            .into();
        item.mesh.faces[0].material = "Red".into();
        item.mesh.faces[1].part = Some("Lid".into());
        item.mesh
            .attributes
            .polygon_sets
            .insert("Top".into(), [2u32, 3].into_iter().collect());
        if k == 1 {
            item.transform.translation = DVec3::new(3., 1., -2.);
            item.transform.rotation = DVec3::new(10., 35., 0.);
        }
    }
    e.scene.images.push(operandi_core::backdrop::SceneImage {
        id: 9001,
        name: "Stripes".into(),
        path: concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/relief-stripes.png"
        )
        .into(),
        width: 64,
        height: 64,
        colorspace: Default::default(),
        sequence: None,
    });
    e.scene.next_id = e.scene.next_id.max(9002);
    // Masked groups, each with a material and a texture.
    let masks = [
        (ItemMask::Item(b), TagType::Material, TagMask::All),
        (
            ItemMask::All,
            TagType::Material,
            TagMask::Name("Red".into()),
        ),
        (ItemMask::All, TagType::Part, TagMask::Name("Lid".into())),
        (
            ItemMask::All,
            TagType::SelectionSet,
            TagMask::Name("Top".into()),
        ),
    ];
    for (n, (item, tag_type, tag)) in masks.into_iter().enumerate() {
        let g = add(&mut e, NewLayer::Group, None);
        let node = e.scene.shader_tree.get(g).unwrap().clone();
        let mut node = node;
        if let NodeKind::Group(m) = &mut node.kind {
            m.item = item;
            m.tag_type = tag_type;
            m.tag = tag;
        }
        let at = e
            .scene
            .shader_tree
            .nodes
            .iter()
            .position(|x| x.id == g)
            .unwrap();
        e.scene.shader_tree.nodes[at] = node;
        add(&mut e, NewLayer::Material, Some(g));
        let kind = ProceduralKind::ALL[n % ProceduralKind::ALL.len()];
        add(&mut e, NewLayer::Procedural(kind), Some(g));
        let c = add(&mut e, NewLayer::Constant, Some(g));
        let at = e
            .scene
            .shader_tree
            .nodes
            .iter()
            .position(|x| x.id == c)
            .unwrap();
        if let NodeKind::Texture(t) = &mut e.scene.shader_tree.nodes[at].kind
            && let operandi_core::shader_tree::TextureSource::Constant { color, .. } = &mut t.source
        {
            *color = [0.2 * n as f64, 0.5, 0.1];
        }
    }
    for kind in ProceduralKind::ALL {
        add(&mut e, NewLayer::Procedural(*kind), None);
    }
    for layer in [
        NewLayer::Constant,
        NewLayer::ImageMap,
        NewLayer::Gradient,
        NewLayer::VertexMap,
        NewLayer::Variation,
        NewLayer::Process,
        NewLayer::Occlusion,
        NewLayer::Shader,
    ] {
        add(&mut e, layer, None);
    }
    // The image layer shows the picture; one gradient per input.
    use operandi_core::gradient::GradientInput;
    for input in GradientInput::ALL {
        let g = add(&mut e, NewLayer::Gradient, None);
        let at = e
            .scene
            .shader_tree
            .nodes
            .iter()
            .position(|x| x.id == g)
            .unwrap();
        if let NodeKind::Texture(t) = &mut e.scene.shader_tree.nodes[at].kind
            && let operandi_core::shader_tree::TextureSource::Gradient(g) = &mut t.source
        {
            g.input = *input;
        }
    }
    // Every texture half-covers what's below, with a blend mode and
    // effect of its own, so each one shows in the surface.
    use operandi_core::shader_tree::{BlendMode, TextureEffect};
    let mut k = 0;
    for node in &mut e.scene.shader_tree.nodes {
        if let NodeKind::Texture(t) = &mut node.kind {
            if let operandi_core::shader_tree::TextureSource::ImageMap { image, .. } = &mut t.source
            {
                *image = Some(9001);
            }
            if node.parent.is_none() {
                t.effect = TextureEffect::ALL[k % TextureEffect::ALL.len()];
            }
            node.layer.opacity = 0.5;
            node.layer.blend = BlendMode::ALL[k % BlendMode::ALL.len()];
            k += 1;
        }
    }
    // Version 65 is what is tested, older than the measured drawing.
    e.scene.legacy_textures();
    e.scene.validate().unwrap();
    e
}

/// The materials told of when the file `text` opens, read from disk as
/// File > Open does.
fn told(text: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scene.opscene");
    std::fs::write(&path, text).unwrap();
    persistence::load_with_changed_materials(&path).unwrap().1
}

fn text(scene: &Scene) -> String {
    String::from_utf8(persistence::encode(scene).unwrap()).unwrap()
}

#[test]
fn a_scene_saves_every_surface_as_a_graph_and_reopens_identically() {
    let e = rich_scene();
    let first = text(&e.scene);
    assert!(first.contains("\"version\": 65"), "saved at version 65");
    let graphs = saved::graphs(&e.scene);
    // Masks by item, material, part and set give several surfaces.
    assert!(graphs.graphs.len() >= 5, "{} graphs", graphs.graphs.len());
    assert!(
        graphs
            .graphs
            .iter()
            .all(|g| g.materialx.contains("<operandi_surface ")),
        "every graph is the MaterialX form"
    );
    // Every polygon kind is bound: 2 items × (plain, Red, Lid, Top).
    assert_eq!(graphs.bindings.len(), 8);
    let opened = persistence::decode(first.as_bytes()).unwrap();
    assert!(told(&first).is_empty(), "the layers agree with the graphs");
    assert_eq!(saved::graphs(&opened), graphs);
    // Save -> open -> save gives the same file (AR-32's check).
    assert_eq!(text(&opened), first);
}

#[test]
fn items_with_the_same_material_share_one_graph_wherever_they_are() {
    let mut e = rich_scene();
    let before = saved::graphs(&e.scene);
    assert!(
        before.graphs.iter().any(|g| g.placed),
        "placement goes by reference"
    );
    // Three more copies of the first cube, moved and turned: the same
    // materials, seen from elsewhere.
    let first = e
        .scene
        .items
        .iter()
        .find(|i| i.is_mesh() && !i.mesh.faces.is_empty())
        .unwrap()
        .clone();
    for n in 1..=3 {
        let mut copy = first.clone();
        copy.id = e.scene.next_id;
        e.scene.next_id += 1;
        copy.name = format!("Copy {n}");
        copy.transform.translation = DVec3::new(5. * n as f64, -2., 1.);
        copy.transform.rotation = DVec3::new(0., 20. * n as f64, 5.);
        e.scene.items.push(copy);
    }
    e.scene.index = Default::default();
    e.scene.validate().unwrap();
    let after = saved::graphs(&e.scene);
    assert_eq!(after.graphs.len(), before.graphs.len(), "no new graphs");
    assert_eq!(after.bindings.len(), before.bindings.len() + 12);
    // And each copy still opens exactly as its layers give it.
    let file = text(&e.scene);
    let opened = persistence::decode(file.as_bytes()).unwrap();
    assert!(told(&file).is_empty());
    assert_eq!(text(&opened), file);
}

#[test]
fn every_saved_graph_reads_back_as_the_surface_it_came_from() {
    let e = rich_scene();
    let graphs = saved::graphs(&e.scene);
    for g in &graphs.graphs {
        let p = tree::read(&g.materialx).unwrap();
        assert_eq!(
            tree::write(&p, &e.scene, &g.name),
            g.materialx,
            "{}",
            g.name
        );
    }
}

#[test]
fn older_scenes_upgrade_on_open_and_keep_their_look() {
    // The icon studio's 250 scenes were saved at version 44, before graphs.
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/icon-studio/icons");
    let mut count = 0;
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|f| f.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "opscene"))
        .collect();
    files.push(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/viewport-image-textures/image-layers.opscene"
        )
        .into(),
    );
    for path in files {
        let (old, changed) = persistence::load_with_changed_materials(&path).unwrap();
        assert!(changed.is_empty(), "{}: {changed:?}", path.display());
        let upgraded = text(&old);
        assert!(
            upgraded.contains("\"material_graphs\""),
            "{} saves its graphs",
            path.display()
        );
        let again = persistence::decode(upgraded.as_bytes()).unwrap();
        assert!(told(&upgraded).is_empty(), "{}", path.display());
        assert_eq!(
            saved::graphs(&again),
            saved::graphs(&old),
            "{}",
            path.display()
        );
        assert_eq!(text(&again), upgraded, "{}", path.display());
        count += 1;
    }
    assert!(count > 200, "{count} scenes");
}

/// The rich scene's file with every graph's roughness set to `r`, as a
/// build with different layer sums (or an outside edit) would save it.
fn with_saved_roughness(e: &Editor, r: f64) -> String {
    let mut doc: serde_json::Value = serde_json::from_str(&text(&e.scene)).unwrap();
    for g in doc["material_graphs"]["graphs"].as_array_mut().unwrap() {
        let mut p = tree::read(g["materialx"].as_str().unwrap()).unwrap();
        for (input, expr) in &mut p.inputs {
            if *input == Input::Roughness {
                *expr = Expr::scalar(r);
            }
        }
        g["materialx"] = tree::write(&p, &e.scene, "Edited").into();
    }
    serde_json::to_string_pretty(&doc).unwrap()
}

/// The last mesh with polygons (texture locators are items too, after it).
fn moved_cube(scene: &Scene) -> u64 {
    scene
        .items
        .iter()
        .rfind(|i| i.is_mesh() && !i.mesh.faces.is_empty())
        .unwrap()
        .id
}

/// What the Shader Tree gives `item`'s untagged polygons.
fn layers(scene: &Scene, item: u64) -> Principled {
    let ancestors = scene.item_ancestors(item);
    let locators = scene.locator_frames(item);
    let ctx = Context {
        item,
        ancestors: &ancestors,
        material: "",
        part: None,
        sets: &[],
        locators: &locators,
    };
    scene.shading_tree().evaluate(&ctx).principled()
}

/// The surface saved in `scene`'s file for `item`'s untagged polygons.
fn copy_in_file(scene: &Scene, item: u64) -> Expr {
    let graphs = saved::graphs(scene);
    let b = (graphs.bindings.iter())
        .find(|b| b.item == item && b.material.is_empty() && b.part.is_none() && b.sets.is_empty())
        .unwrap();
    roughness(&tree::read(&graphs.graphs[b.graph].materialx).unwrap())
}

fn roughness(p: &Principled) -> Expr {
    let (_, r) = (p.inputs.iter())
        .find(|(i, _)| *i == Input::Roughness)
        .unwrap();
    r.clone()
}

/// The maintainer, 2026-12-27: a saved copy that differs from the layers
/// changes nothing; the user is told, and the next save replaces it.
#[test]
fn the_layers_win_over_a_saved_copy_that_differs() {
    let e = rich_scene();
    let item = moved_cube(&e.scene);
    let file = with_saved_roughness(&e, 0.123);
    assert_eq!(told(&file), ["Red", "Default"]);
    let mut opened = persistence::decode(file.as_bytes()).unwrap();
    assert_eq!(layers(&opened, item), layers(&e.scene, item));
    // Every surface a save or a render makes comes from the layers.
    assert_eq!(saved::graphs(&opened), saved::graphs(&e.scene));
    assert_ne!(copy_in_file(&opened, item), Expr::scalar(0.123));
    // Moving the item there and back brings no other look back.
    let index = opened.items.iter().position(|i| i.id == item).unwrap();
    let home = opened.items[index].transform.translation;
    opened.items[index].transform.translation = home + DVec3::X;
    assert_ne!(copy_in_file(&opened, item), Expr::scalar(0.123));
    opened.items[index].transform.translation = home;
    // Saved again, the copy is the layers' and there is nothing to tell.
    let resaved = text(&opened);
    assert_eq!(resaved, text(&e.scene));
    assert!(told(&resaved).is_empty());
}

/// A copy can't keep a scene from opening: its layers are the material.
#[test]
fn a_damaged_copy_opens_from_the_layers() {
    let e = rich_scene();
    let good = text(&e.scene);
    let damage = |f: &dyn Fn(&mut serde_json::Value)| {
        let mut doc: serde_json::Value = serde_json::from_str(&good).unwrap();
        f(&mut doc["material_graphs"]);
        doc.to_string()
    };
    for file in [
        damage(&|g| g["graphs"][0]["materialx"] = "<materialx>".into()),
        damage(&|g| g["bindings"][0]["graph"] = 999.into()),
    ] {
        assert_eq!(told(&file).len(), 1);
        let opened = persistence::decode(file.as_bytes()).unwrap();
        assert_eq!(text(&opened), good);
    }
}

#[test]
fn a_version_from_before_the_copy_may_not_hold_one() {
    // A version 64 build never wrote graphs.
    let old = text(&rich_scene().scene).replace("\"version\": 65", "\"version\": 64");
    let err = persistence::decode(old.as_bytes()).unwrap_err();
    assert!(err.contains("version 65"), "{err}");
}

/// Every MaterialX material Operandi imports is whole in the Shader Tree
/// (as layers or a graph layer): nothing lives only in the saved copy, so
/// the layers winning can't lose an import.
#[test]
fn imported_materials_live_in_the_layers() {
    let dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/materialx-examples");
    let mut files = Vec::new();
    let mut folders = vec![dir];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|x| x == "mtlx") {
                files.push(path);
            }
        }
    }
    let mut count = 0;
    for path in files {
        let doc = operandi_core::materialx::read(&path).unwrap();
        for name in operandi_core::materialx::material_names(&doc) {
            let folder = path.parent().unwrap();
            let Ok((preset, _)) =
                operandi_core::materialx::import::preset(&doc, Some(&name), folder, &|_| {
                    Some((2, 2))
                })
            else {
                continue; // Shaders with no Cycles translation yet.
            };
            let mut e = Editor::default();
            e.scene.new_mesh().unwrap();
            let item = e.scene.items.last_mut().unwrap();
            item.mesh = operandi_core::cube_geometry(DVec3::ZERO, DVec3::ONE)
                .unwrap()
                .into();
            // Its layers go into a group that shades everything.
            let group = add(&mut e, NewLayer::Group, None);
            let node = (e.scene.shader_tree.nodes.iter_mut()).find(|n| n.id == group);
            if let NodeKind::Group(mask) = &mut node.unwrap().kind {
                (mask.item, mask.tag) = (ItemMask::All, TagMask::All);
            }
            let before = saved::graphs(&e.scene);
            e.dispatch(Command::LoadPreset {
                preset: Box::new(preset),
                group: Some(group),
            })
            .unwrap();
            let after = saved::graphs(&e.scene);
            assert_ne!(after, before, "{name} shades the cube");
            let file = text(&e.scene);
            assert!(told(&file).is_empty(), "{name}: the layers give it all");
            // And with the copy taken out of the file, nothing is lost.
            let mut bare: serde_json::Value = serde_json::from_str(&file).unwrap();
            bare.as_object_mut().unwrap().remove("material_graphs");
            let opened = persistence::decode(bare.to_string().as_bytes()).unwrap();
            assert_eq!(saved::graphs(&opened), after, "{name}");
            count += 1;
        }
    }
    assert!(count >= 50, "{count} materials");
}

#[test]
fn a_new_scene_saves_no_graphs() {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let t = text(&e.scene);
    assert!(!t.contains("material_graphs"));
    assert!(!t.contains("\"version\": 65"));
}

/// Opt-in probe: what saving the graphs costs on many textured items.
/// `cargo test --release --workspace -- material_graphs_saved::probe --ignored --nocapture`
#[test]
#[ignore]
fn probe_save_cost_with_many_items() {
    let base = rich_scene();
    let mesh_ids: Vec<u64> = base
        .scene
        .items
        .iter()
        .filter(|i| i.is_mesh() && !i.mesh.faces.is_empty())
        .map(|i| i.id)
        .collect();
    let template = base.scene.item(mesh_ids[1]).unwrap().clone();
    for count in [100usize, 1000] {
        let mut scene = base.scene.clone();
        for n in 0..count {
            let mut item = template.clone();
            item.id = scene.next_id;
            scene.next_id += 1;
            item.name = format!("Copy {n}");
            item.transform.translation = DVec3::new(n as f64 * 2., 0., 0.);
            scene.items.push(item);
        }
        scene.index = Default::default();
        let t = std::time::Instant::now();
        let graphs = saved::graphs(&scene);
        let graph_time = t.elapsed();
        let without = {
            let mut s = scene.clone();
            s.shader_tree = Default::default();
            s.materials.clear();
            persistence::encode(&s).unwrap().len()
        };
        let t = std::time::Instant::now();
        let with = persistence::encode(&scene).unwrap().len();
        let save_time = t.elapsed();
        eprintln!(
            "{count} items: {} graphs, {} bindings, graphs {graph_time:?}, save {save_time:?}, file {} KB (no materials {} KB)",
            graphs.graphs.len(),
            graphs.bindings.len(),
            with / 1024,
            without / 1024
        );
    }
}

/// Every Material layer of `scene` set to `model`.
fn set_shading_model(scene: &mut Scene, model: ShadingModel) {
    for node in &mut scene.shader_tree.nodes {
        if let NodeKind::Material(m) = &mut node.kind {
            m.shading_model = model;
        }
    }
}

/// A Physically Based scene's file as a build from before SPA-01 wrote it:
/// every graph reflects as Principled does (IOR 1.5, level = the amount).
fn physically_based_file_before_spa_01(e: &mut Editor) -> String {
    set_shading_model(&mut e.scene, ShadingModel::PhysicallyBased);
    let mut principled = e.scene.clone();
    set_shading_model(&mut principled, ShadingModel::Principled);
    let reflects = saved::graphs(&principled);
    let mut doc: serde_json::Value = serde_json::from_str(&text(&e.scene)).unwrap();
    let graphs = doc["material_graphs"]["graphs"].as_array_mut().unwrap();
    assert_eq!(graphs.len(), reflects.graphs.len());
    for (graph, old) in graphs.iter_mut().zip(&reflects.graphs) {
        let mut surface = tree::read(graph["materialx"].as_str().unwrap()).unwrap();
        let old = tree::read(&old.materialx).unwrap();
        for ((input, value), (old_input, old_value)) in surface.inputs.iter_mut().zip(old.inputs) {
            assert_eq!(*input, old_input);
            if matches!(input, Input::Ior | Input::SpecularIorLevel) {
                *value = old_value;
            }
        }
        graph["materialx"] = tree::write(&surface, &e.scene, "Old").into();
    }
    doc.to_string()
}

/// The maintainer, 2026-12-23: existing scenes take SPA-01's stronger
/// reflection too, in renders and exports as in the viewport.
#[test]
fn files_from_before_spa_01_take_the_full_specular_amount() {
    let mut e = rich_scene();
    let file = physically_based_file_before_spa_01(&mut e);
    let opened = persistence::decode(file.as_bytes()).unwrap();
    assert!(told(&file).is_empty(), "nothing to tell of");
    assert_eq!(saved::graphs(&opened), saved::graphs(&e.scene));
}

/// Only the reflection goes without a word: any other difference is told.
#[test]
fn an_old_file_that_differs_in_more_than_its_reflection_is_told_of() {
    let mut e = rich_scene();
    let file = physically_based_file_before_spa_01(&mut e);
    let mut doc: serde_json::Value = serde_json::from_str(&file).unwrap();
    for g in doc["material_graphs"]["graphs"].as_array_mut().unwrap() {
        let mut p = tree::read(g["materialx"].as_str().unwrap()).unwrap();
        for (input, value) in &mut p.inputs {
            if *input == Input::Roughness {
                *value = Expr::scalar(0.123);
            }
        }
        g["materialx"] = tree::write(&p, &e.scene, "Edited").into();
    }
    assert!(!told(&doc.to_string()).is_empty());
}
