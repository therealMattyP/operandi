//! Texture bakes (render/bake_items/textures.rs): what a texture says about
//! its bake, what is wrong with one, the list and its undo, and save/reopen
//! at native version 186.
use glam::DVec2;
use operandi_core::backdrop::ImageColorspace;
use operandi_core::bake_items::checks::bake_problems;
use operandi_core::bake_items::textures::{TextureBake, TextureMap};
use operandi_core::bake_items::{BakeItem, BakeKind};
use operandi_core::paint::{NewImage, PaintEdit, TextureKind};
use operandi_core::shader_eval::Context;
use operandi_core::shader_tree::{
    BlendMode, GroupMask, MaterialChannels, NewLayer, NodeId, NodeKind, ShadingModel, TagMask,
    TextureEffect, TextureLayer, TextureSource,
};
use operandi_core::texture_locator::{TangentType, TextureItem, TextureLocator};
use operandi_core::*;

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("a headless command line")
}
fn ok(e: &mut Editor, text: &str) {
    line(e, text).unwrap_or_else(|err| panic!("{text}: {err}"));
}
fn fails(e: &mut Editor, text: &str) -> String {
    let before = e.scene.clone();
    let err = line(e, text).expect_err(text);
    assert!(e.scene == before, "{text} changed the scene");
    err
}
fn item(e: &Editor) -> &BakeItem {
    &e.scene.bake_items[0]
}

/// A new mesh item: a unit square filling each UV map of `maps`.
fn square(e: &mut Editor, name: &str, maps: &[&str]) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    let corners = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]].map(DVec2::from);
    item.mesh.vertices = corners.iter().map(|c| c.extend(0.)).collect();
    let face = Face {
        vertices: vec![0, 1, 2, 3],
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    };
    item.mesh.faces = vec![face].into();
    for map in maps {
        let uvs = vec![corners.map(Some).to_vec()];
        item.mesh.uv_maps.insert((*map).into(), uvs);
    }
    item.id
}

/// An Image Map layer with a new image of its own, laid out by `mesh`'s
/// first UV map.
fn texture(e: &mut Editor, name: &str, effect: TextureEffect, mesh: u64) -> NodeId {
    let image = NewImage {
        name: Some(name.into()),
        resolution: 64,
        ..Default::default()
    };
    e.dispatch(Command::Paint(PaintEdit::AddTexture {
        kind: TextureKind::Color,
        image,
        selected: None,
        item: Some(mesh),
    }))
    .unwrap();
    let id = e
        .scene
        .shader_tree
        .nodes
        .iter()
        .map(|n| n.id)
        .max()
        .unwrap();
    layer(e, id).effect = effect;
    id
}

fn layer(e: &mut Editor, id: NodeId) -> &mut TextureLayer {
    let node = e.scene.shader_tree.nodes.iter_mut().find(|n| n.id == id);
    match &mut node.unwrap().kind {
        NodeKind::Texture(t) => t,
        _ => panic!("not a texture"),
    }
}

fn locator(e: &mut Editor, id: NodeId, change: impl FnOnce(&mut TextureLocator)) {
    let at = layer(e, id).locator.unwrap();
    let item = e.scene.item_mut(at).unwrap();
    match &mut item.texture {
        Some(TextureItem::Locator(l)) => change(l),
        _ => panic!("not a texture locator"),
    }
}

/// Low (UV maps Bake and Other), High (no UV map), a normal and a
/// displacement texture for Low, and a bake item into both.
fn scene() -> (Editor, [u64; 2], [NodeId; 2]) {
    let mut e = Editor::default();
    let low = square(&mut e, "Low", &["Bake", "Other"]);
    let high = square(&mut e, "High", &[]);
    let normal = texture(&mut e, "Bumps", TextureEffect::Normal, low);
    let height = texture(&mut e, "Height", TextureEffect::Displacement, low);
    ok(
        &mut e,
        "operandi.bake.item.add kind:textures fromSource:true distance:0.5",
    );
    ok(
        &mut e,
        "operandi.bake.item.link list:textures ids:{Bumps},{Height}",
    );
    ok(&mut e, "operandi.bake.item.link list:sources ids:High");
    (e, [low, high], [normal, height])
}

fn bake(e: &Editor, layer: NodeId) -> TextureBake {
    TextureBake::new(&e.scene, item(e), layer).unwrap()
}

fn says(e: &Editor, stops: bool, text: &str) {
    let found = bake_problems(&e.scene, item(e));
    let one = found.iter().any(|p| p.stops == stops && p.text == text);
    assert!(one, "{text}: {found:?}");
}

#[test]
fn the_texture_says_the_map_the_uv_map_and_the_green() {
    let (mut e, [low, high], [normal, height]) = scene();
    assert_eq!(item(&e).name, "Texture Bake Item");
    assert_eq!(item(&e).textures, [normal, height]);
    assert_eq!(bake_problems(&e.scene, item(&e)), []);
    let made = bake(&e, normal);
    assert_eq!(made.map, TextureMap::TangentNormal);
    assert_eq!(made.item.uv_map, "Bake", "from the locator");
    assert_eq!(
        (made.invert_green, made.tangent),
        (false, TangentType::DpduDpdv)
    );
    // With no meshes listed the ones with the texture's UV map are targets.
    let plan = made.plan(&e.scene);
    // Its old picture doesn't bake into the new one.
    let shown = |s: &Scene, id| s.shader_tree.get(id).unwrap().layer.enable;
    assert!(!shown(&plan.scene, normal) && shown(&plan.scene, height));
    assert!(shown(&e.scene, normal), "the scene stays");
    assert_eq!((plan.targets, plan.sources), (vec![low], Some(vec![high])));
    assert_eq!(plan.outputs.len(), 1);
    let displacement = bake(&e, height);
    assert_eq!(displacement.map, TextureMap::Displacement);
    assert_eq!(displacement.plan(&e.scene).outputs.len(), 1);

    locator(&mut e, normal, |l| {
        l.uv_map = Some("Other".into());
        l.tangent = TangentType::DpduCross;
    });
    let texture = layer(&mut e, normal);
    texture.effect = TextureEffect::Normal;
    if let TextureSource::ImageMap { settings, .. } = &mut texture.source {
        settings.invert_green = true;
    }
    let made = bake(&e, normal);
    assert_eq!(made.item.uv_map, "Other");
    assert_eq!(
        (made.invert_green, made.tangent),
        (true, TangentType::DpduCross)
    );
    layer(&mut e, normal).effect = TextureEffect::ObjectNormal;
    let made = bake(&e, normal);
    assert_eq!(made.map, TextureMap::WorldNormal);
    assert!(!made.invert_green);
    // Switched off in the Shader Tree it still bakes.
    let nodes = &mut e.scene.shader_tree.nodes;
    nodes
        .iter_mut()
        .find(|n| n.id == normal)
        .unwrap()
        .layer
        .enable = false;
    assert_eq!(bake_problems(&e.scene, item(&e)), []);
}

#[test]
fn a_texture_without_a_uv_map_takes_the_listed_targets_first_one() {
    let (mut e, _, [normal, height]) = scene();
    for texture in [normal, height] {
        locator(&mut e, texture, |l| l.uv_map = None);
    }
    says(
        &e,
        true,
        "Pick a UV Map in its Texture Locator, or list the meshes to bake into",
    );
    ok(&mut e, "operandi.bake.item.link list:targets ids:Low");
    assert_eq!(bake(&e, normal).item.uv_map, "Bake");
    assert_eq!(bake_problems(&e.scene, item(&e)), []);
    square(&mut e, "Another", &["Different"]);
    ok(&mut e, "operandi.bake.item.link list:targets ids:Another");
    says(
        &e,
        true,
        "Pick a UV Map in its Texture Locator: the targets' first ones differ",
    );
}

#[test]
fn a_texture_that_cannot_bake_is_left_out_by_name() {
    let (mut e, _, [normal, height]) = scene();
    layer(&mut e, normal).effect = TextureEffect::LayerMask;
    let why = "Its Effect is Layer Mask, which can't be baked";
    says(&e, false, &format!("Bumps: {why}, left out"));
    // Alone it stops the item.
    ok(
        &mut e,
        "operandi.bake.item.link list:textures mode:remove ids:Height",
    );
    says(&e, true, why);
    ok(
        &mut e,
        "operandi.bake.item.link list:textures mode:set ids:Height",
    );
    locator(&mut e, height, |l| l.repeat = [2.0, 1.0]);
    says(
        &e,
        false,
        "Its Texture Locator doesn't show the image straight on the UV map, so the bake won't line up",
    );
    let distance = "A displacement bake from a source needs a Distance and no Cage";
    ok(&mut e, "operandi.bake.item.set cage:Shell");
    says(&e, true, distance);
    ok(&mut e, "operandi.bake.item.set cage:{} distance:0");
    says(&e, true, distance);
    // The surface's own Displacement layers need no reach.
    ok(&mut e, "operandi.bake.item.set fromSource:false");
    let found = bake_problems(&e.scene, item(&e));
    assert!(!found.iter().any(|p| p.stops), "{found:?}");
    ok(&mut e, "operandi.bake.item.set fromSource:true");
    ok(
        &mut e,
        "operandi.bake.item.link list:textures mode:remove ids:Height",
    );
    says(&e, true, "Pick the textures to bake into");
}

#[test]
fn each_kind_has_its_own_settings_and_lists() {
    let (mut e, _, [normal, _]) = scene();
    fails(&mut e, "operandi.bake.item.set width:512");
    fails(&mut e, "operandi.bake.item.set uvMap:Bake");
    fails(&mut e, "operandi.bake.item.add kind:textures save:true");
    fails(&mut e, "operandi.bake.item.add kind:pictures");
    fails(
        &mut e,
        "operandi.bake.item.link list:outputs ids:{Final Color Output}",
    );
    // A layer that shows no image can't be listed.
    fails(
        &mut e,
        "operandi.bake.item.link list:textures ids:{Base Material}",
    );
    ok(
        &mut e,
        &format!("operandi.bake.item.link list:textures mode:set ids:{normal}"),
    );
    assert_eq!(item(&e).textures, [normal]);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(item(&e).textures.len(), 2);
    let read = line(&mut e, "operandi.bake.item.query").unwrap().unwrap();
    let read: serde_json::Value = serde_json::from_str(&read).unwrap();
    assert_eq!(read[0]["kind"], "textures");
    assert_eq!(read[0]["textures"][0], normal);
    ok(&mut e, "operandi.bake.item.add");
    assert_eq!(e.scene.bake_items[1].kind, BakeKind::Outputs);
    let link = format!("operandi.bake.item.link item:{{Bake Item}} list:textures ids:{normal}");
    fails(&mut e, &link);
}

#[test]
fn texture_bakes_save_and_reopen_as_version_186() {
    let version = |scene: &Scene| {
        let bytes = persistence::encode(scene).unwrap();
        let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        (doc["version"].as_u64().unwrap(), bytes)
    };
    let (mut e, ..) = scene();
    e.scene.legacy_textures();
    let (number, saved) = version(&e.scene);
    assert_eq!(number, 186);
    let reopened = persistence::decode(&saved).unwrap();
    assert_eq!(reopened.bake_items, e.scene.bake_items);
    let older = String::from_utf8(saved).unwrap();
    let older = older.replacen("\"version\":186", "\"version\":185", 1);
    let older = older.replacen("\"version\": 186", "\"version\": 185", 1);
    assert!(persistence::decode(older.as_bytes()).is_err());
}

/// What baking `layer` gives on polygons tagged `material`: the numbers the
/// renderer is handed (TBE-01).
fn value(e: &Editor, layer: NodeId, material: &str) -> [f64; 3] {
    let plan = bake(e, layer).plan(&e.scene);
    let wanted = plan.outputs[0].effect.material_value().unwrap();
    let context = Context {
        item: plan.targets[0],
        ancestors: &[],
        material,
        part: None,
        sets: &[],
        locators: &[],
    };
    let surface = plan.scene.shader_tree.evaluate(&context);
    let value = surface.material_value(wanted).unwrap();
    value.constant().expect("plain numbers")
}

fn base(e: &mut Editor, change: impl FnOnce(&mut MaterialChannels)) {
    let mut nodes = e.scene.shader_tree.nodes.iter_mut();
    let material = nodes.find_map(|n| match &mut n.kind {
        NodeKind::Material(m) => Some(m),
        _ => None,
    });
    change(material.unwrap());
}

/// A Constant layer directly under (`above`: over) `beside`.
fn constant(e: &mut Editor, beside: NodeId, above: bool, color: [f64; 3], value: f64) -> NodeId {
    let effect = layer(e, beside).effect;
    let tree = &mut e.scene.shader_tree;
    let parent = tree.get(beside).unwrap().parent;
    let id = tree.add(NewLayer::Constant, parent).unwrap();
    let texture = layer(e, id);
    texture.effect = effect;
    texture.source = TextureSource::Constant { color, value };
    let nodes = &mut e.scene.shader_tree.nodes;
    let from = nodes.iter().position(|n| n.id == id).unwrap();
    let node = nodes.remove(from);
    let at = nodes.iter().position(|n| n.id == beside).unwrap();
    nodes.insert(at + usize::from(!above), node);
    id
}

fn set_layer(e: &mut Editor, id: NodeId, blend: BlendMode, opacity: f64) {
    let mut nodes = e.scene.shader_tree.nodes.iter_mut();
    let node = nodes.find(|n| n.id == id).unwrap();
    (node.layer.blend, node.layer.opacity) = (blend, opacity);
}

fn near(got: [f64; 3], want: [f64; 3]) {
    let close = (0..3).all(|i| (got[i] - want[i]).abs() < 1e-9);
    assert!(close, "{got:?}, not {want:?}");
}

const COLOR: [f64; 3] = [0.8, 0.4, 0.2];
const OVER: [f64; 3] = [0.1, 0.7, 0.3];

/// TBE-02: the material's own numbers, by shading model.
#[test]
fn a_value_bake_gives_the_materials_own_number() {
    use TextureEffect::*;
    let (mut e, _, [texture, _]) = scene();
    let set = |m: &mut MaterialChannels| {
        m.diffuse_color = COLOR;
        m.diffuse_amount = 0.8;
        m.roughness = 0.45;
        m.metallic = 0.37;
        m.specular_amount = 0.35;
        m.luminous_color = [3.0, 0.6, 0.1];
        m.luminous_intensity = 2.5;
        m.transparent_amount = 0.15;
        m.fresnel = 0.6;
    };
    base(&mut e, set);
    let grey = |v: f64| [v; 3];
    let cases = [
        (DiffuseColor, COLOR),
        (Roughness, grey(0.45)),
        (Metallic, grey(0.37)),
        (SpecularAmount, grey(0.35)),
        (LuminousColor, [3.0, 0.6, 0.1]),
        (LuminousAmount, grey(2.5)),
        (TransparentAmount, grey(0.15)),
        (Bump, grey(0.0)),
        (Stencil, grey(0.0)),
        (DriverB, grey(0.0)),
    ];
    for (effect, want) in cases {
        layer(&mut e, texture).effect = effect;
        near(value(&e, texture, "Default"), want);
    }
    for (model, amount, fresnel) in [
        (ShadingModel::Principled, 1.0, 1.0),
        (ShadingModel::PhysicallyBased, 0.8, 0.6),
    ] {
        base(&mut e, |m| m.shading_model = model);
        layer(&mut e, texture).effect = DiffuseAmount;
        near(value(&e, texture, "Default"), grey(amount));
        layer(&mut e, texture).effect = SpecularFresnel;
        near(value(&e, texture, "Default"), grey(fresnel));
    }
}

/// TBE-04: only what lies under the texture counts, blended as it shows.
#[test]
fn only_layers_under_the_texture_count() {
    let (mut e, _, [texture, _]) = scene();
    base(&mut e, |m| m.diffuse_color = COLOR);
    layer(&mut e, texture).effect = TextureEffect::DiffuseColor;
    let above = constant(&mut e, texture, true, [1.0; 3], 1.0);
    near(value(&e, texture, "Default"), COLOR);
    let under = constant(&mut e, texture, false, OVER, 0.15);
    near(value(&e, texture, "Default"), OVER);
    set_layer(&mut e, under, BlendMode::Normal, 0.5);
    near(value(&e, texture, "Default"), [0.45, 0.55, 0.25]);
    set_layer(&mut e, under, BlendMode::Multiply, 1.0);
    near(value(&e, texture, "Default"), [0.08, 0.28, 0.06]);
    // The texture's own blend and opacity don't matter, nor its picture.
    set_layer(&mut e, texture, BlendMode::Multiply, 0.3);
    near(value(&e, texture, "Default"), [0.08, 0.28, 0.06]);
    set_layer(&mut e, under, BlendMode::Normal, 1.0);
    let mask = constant(&mut e, under, false, [0.25; 3], 0.25);
    layer(&mut e, mask).effect = TextureEffect::LayerMask;
    near(value(&e, texture, "Default"), [0.625, 0.475, 0.225]);
    let _ = above;
}

/// TBE-10: a normal bake counts the relief between the texture and the
/// Material, and nothing above the one or below the other.
#[test]
fn a_normal_bake_counts_the_layers_from_the_texture_to_the_material() {
    use operandi_core::shader_eval::Ch;
    const LEAN: [f64; 3] = [0.75, 0.5, 0.933];
    let (mut e, _, [texture, _]) = scene();
    let relief = |e: &Editor| {
        let plan = bake(e, texture).plan(&e.scene);
        let context = Context {
            item: plan.targets[0],
            ancestors: &[],
            material: "Default",
            part: None,
            sets: &[],
            locators: &[],
        };
        let surface = plan.scene.shader_tree.evaluate(&context);
        [Ch::NormalMap, Ch::Bump].map(|ch| surface.channels[ch as usize].constant())
    };
    let flat = relief(&e);
    let material = |n: &operandi_core::shader_tree::Node| matches!(n.kind, NodeKind::Material(_));
    let nodes = &e.scene.shader_tree.nodes;
    let material = nodes.iter().find(|n| material(n)).unwrap().id;
    for effect in [TextureEffect::Normal, TextureEffect::Bump] {
        let other = constant(&mut e, texture, true, LEAN, 0.7);
        layer(&mut e, other).effect = effect;
        assert_eq!(relief(&e), flat, "{effect:?} above");
        let mut place = |after: NodeId| {
            let nodes = &mut e.scene.shader_tree.nodes;
            let from = nodes.iter().position(|n| n.id == other).unwrap();
            let node = nodes.remove(from);
            let at = nodes.iter().position(|n| n.id == after).unwrap();
            nodes.insert(at + 1, node);
            relief(&e)
        };
        assert_ne!(place(texture), flat, "{effect:?} under");
        assert_eq!(place(material), flat, "{effect:?} below the Material");
    }
}

/// TBE-10: a displacement bake gives what the Displacement layers between
/// the texture and the Material add up to, 0 without any.
#[test]
fn a_displacement_bake_gives_the_layers_own_value() {
    let (mut e, _, [normal, height]) = scene();
    let none = [0.0; 3];
    near(value(&e, height, "Default"), none);
    layer(&mut e, normal).effect = TextureEffect::Bump;
    near(value(&e, height, "Default"), none);
    constant(&mut e, height, true, [1.0; 3], 0.9);
    near(value(&e, height, "Default"), none);
    let under = constant(&mut e, height, false, [1.0; 3], 0.3);
    near(value(&e, height, "Default"), [0.3; 3]);
    // Below the Material it does nothing.
    let nodes = &mut e.scene.shader_tree.nodes;
    let from = nodes.iter().position(|n| n.id == under).unwrap();
    let node = nodes.remove(from);
    let material = |n: &operandi_core::shader_tree::Node| matches!(n.kind, NodeKind::Material(_));
    let at = nodes.iter().position(material).unwrap();
    nodes.insert(at + 1, node);
    near(value(&e, height, "Default"), none);
}

/// TBE-07: a material the texture isn't in bakes with all its layers, also
/// those above the texture.
#[test]
fn another_material_keeps_the_layers_above_the_texture() {
    let (mut e, _, [texture, _]) = scene();
    base(&mut e, |m| m.diffuse_color = COLOR);
    layer(&mut e, texture).effect = TextureEffect::DiffuseColor;
    let mut group = |name: &str| {
        let tree = &mut e.scene.shader_tree;
        let id = tree.add(NewLayer::Group, None).unwrap();
        let node = tree.nodes.iter_mut().find(|n| n.id == id).unwrap();
        node.kind = NodeKind::Group(GroupMask {
            tag: TagMask::Name(name.into()),
            ..Default::default()
        });
        id
    };
    let (mine, other) = (group("Mine"), group("Other"));
    let nodes = &mut e.scene.shader_tree.nodes;
    nodes.iter_mut().find(|n| n.id == texture).unwrap().parent = Some(mine);
    // Under the Shader: Other, then Mine, then the Base Material.
    for id in [other, mine] {
        let at = nodes.iter().position(|n| n.id == id).unwrap();
        let node = nodes.remove(at);
        let base = |n: &operandi_core::shader_tree::Node| matches!(n.kind, NodeKind::Material(_));
        let at = nodes.iter().position(base).unwrap();
        nodes.insert(at, node);
    }
    let id = e
        .scene
        .shader_tree
        .add(NewLayer::Constant, Some(other))
        .unwrap();
    layer(&mut e, id).effect = TextureEffect::DiffuseColor;
    layer(&mut e, id).source = TextureSource::Constant {
        color: OVER,
        value: 0.0,
    };
    near(value(&e, texture, "Other"), OVER);
    near(value(&e, texture, "Mine"), COLOR);
}

/// The picture is stored as the renderer reads it back.
#[test]
fn the_colorspace_decides_the_curve() {
    let (mut e, _, [texture, _]) = scene();
    let stores = |e: &mut Editor, effect, space, float| {
        layer(e, texture).effect = effect;
        let image = bake(e, texture).image;
        let mut images = e.scene.images.iter_mut();
        images.find(|i| i.id == image).unwrap().colorspace = space;
        bake(e, texture).stores_srgb(&e.scene, float)
    };
    use ImageColorspace::*;
    use TextureEffect::{DiffuseColor, Normal, Roughness};
    let cases = [
        (DiffuseColor, Default, false, true),
        (DiffuseColor, Default, true, false),
        (DiffuseColor, Raw, false, false),
        (Roughness, Default, false, false),
        (Roughness, Srgb, false, true),
        (Normal, Default, false, false),
    ];
    for (effect, space, float, srgb) in cases {
        assert_eq!(
            stores(&mut e, effect, space, float),
            srgb,
            "{effect:?} {space:?} {float}"
        );
    }
}
