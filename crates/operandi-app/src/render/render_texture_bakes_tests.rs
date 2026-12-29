//! Texture bakes in the app (render_texture_bakes.rs), through a stand-in
//! for Cycles.
use crate::Operandi;
use eframe::egui;
use operandi_core::Command;
use operandi_core::backdrop::ImageColorspace;
use operandi_core::paint::pixels::Format;
use operandi_core::paint::{NewImage, PaintEdit, TextureKind};
use operandi_core::shader_tree::{NodeId, NodeKind, TextureEffect, TextureLayer, TextureSource};
use operandi_cycles::bake::{BakeMeshes, BakeSetup, Baked};
use operandi_cycles::{Image, Pass, RenderControl, Settings};
use std::path::PathBuf;
use std::time::Duration;

const SIDE: usize = 128;
/// The stand-in's UV island: this many columns at the picture's left.
const ISLAND: usize = 16;
/// Right of the island and its border.
const OUTSIDE: usize = ISLAND + operandi_core::bake_items::DEFAULT_BORDER as usize;

/// Stands in for Cycles: normals leaning from the world's y to its z
/// on the island.
fn fake(
    _meshes: &BakeMeshes,
    setup: &BakeSetup,
    s: &Settings,
    _control: &RenderControl,
) -> operandi_core::Result<Baked> {
    assert!(setup.geometry_only && s.passes == [Pass::Normal]);
    let mut baked = blank(s);
    let pixels = baked.covered.len();
    baked.image.passes = vec![(Pass::Normal, [0.0, 0.8, 0.6, 1.0].repeat(pixels))];
    Ok(baked)
}

/// A black bake with the island covered.
fn blank(s: &Settings) -> Baked {
    let (w, h) = (s.width as usize, s.height as usize);
    let image = Image {
        width: s.width,
        height: s.height,
        rgba: vec![0.0; w * h * 4],
        device: "Test".into(),
        used_gpu: false,
        denoised: false,
        samples: s.samples,
        light_groups: Vec::new(),
        passes: Vec::new(),
        values: Vec::new(),
        cryptomatte_manifests: Vec::new(),
    };
    let covered = (0..w * h).map(|i| i % w < ISLAND).collect();
    Baked { image, covered }
}

fn run(a: &mut Operandi, line: &str) {
    a.execute(line);
    assert_eq!(a.last_failure, None, "{line}: {}", a.status);
}

/// The box, every side filling the UV map Bake.
fn app(name: &str) -> (Operandi, egui::Context, PathBuf) {
    let (mut a, ctx, folder) = crate::render_ui::tests::app(&format!("texture-bake-{name}"));
    a.render.baker = fake;
    let mesh = &mut a.editor.scene.active_mut().unwrap().mesh;
    let polygon = |f: &operandi_core::Face| {
        let corners = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
        let uv = |i: usize| Some(glam::DVec2::from(corners[i % 4]));
        (0..f.vertices.len()).map(uv).collect::<Vec<_>>()
    };
    let map: Vec<_> = mesh.faces.iter().map(polygon).collect();
    mesh.uv_maps.clear();
    mesh.uv_maps.insert("Bake".into(), map);
    run(&mut a, "operandi.bake.item.add kind:textures");
    (a, ctx, folder)
}

/// A texture for the box with a new `format` image, listed in the bake item.
fn texture(a: &mut Operandi, name: &str, effect: TextureEffect, format: Format) -> NodeId {
    let mesh = a.editor.scene.active_mut().unwrap().id;
    let image = NewImage {
        name: Some(name.into()),
        resolution: SIDE as u32,
        format,
        ..Default::default()
    };
    a.run(Command::Paint(PaintEdit::AddTexture {
        kind: TextureKind::Color,
        image,
        selected: None,
        item: Some(mesh),
    }));
    let nodes = &a.editor.scene.shader_tree.nodes;
    let id = nodes.iter().map(|n| n.id).max().unwrap();
    layer(a, id).effect = effect;
    run(
        a,
        &format!("operandi.bake.item.link list:textures ids:{id}"),
    );
    id
}

fn layer(a: &mut Operandi, id: NodeId) -> &mut TextureLayer {
    let nodes = &mut a.editor.scene.shader_tree.nodes;
    match &mut nodes.iter_mut().find(|n| n.id == id).unwrap().kind {
        NodeKind::Texture(t) => t,
        _ => panic!("not a texture"),
    }
}

/// Bakes the item and runs frames until nothing bakes.
fn bake(a: &mut Operandi, ctx: &egui::Context) {
    run(a, "operandi.bake.item.bake");
    for _ in 0..12_000 {
        a.bake_frame();
        if a.render.bakes.is_none() {
            return;
        }
        a.poll_render(ctx);
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the bake never finished: {}", a.status);
}

/// The 8-bit colour of `texture`'s image at column `x` of a middle row.
fn stored(a: &mut Operandi, texture: NodeId, x: usize) -> [u8; 4] {
    let pixels = a.editor.layer_picture(texture).unwrap();
    pixels
        .get(SIDE / 2 * SIDE + x)
        .map(|v| (v * 255.0).round() as u8)
}

#[test]
fn a_normal_bake_fills_the_image_as_one_undo_step_and_leaves_its_file() {
    let (mut a, ctx, folder) = app("normal");
    let id = texture(&mut a, "Bumps", TextureEffect::Normal, Format::Rgba);
    let image = operandi_core::paint::layer_image(&a.editor.scene, id).unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("bumps.png");
    a.editor.save_image(image, &file).unwrap();
    let saved = std::fs::read(&file).unwrap();
    let steps = a.editor.history.undo.len();
    let before = stored(&mut a, id, 0);
    bake(&mut a, &ctx);
    assert_eq!(a.status, "Finished 1 bake");
    assert_ne!(stored(&mut a, id, 0), [128, 128, 255, 255]);
    assert_eq!(stored(&mut a, id, OUTSIDE - 2), stored(&mut a, id, 0));
    assert_eq!(stored(&mut a, id, OUTSIDE), [128, 128, 255, 255]);
    assert!(a.editor.image_changed(image));
    assert_eq!(std::fs::read(&file).unwrap(), saved);
    let slot = a.render.picture.as_ref().unwrap().slot.unwrap();
    assert!(a.render.history.get(slot).is_some(), "in the Render window");
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    a.run(Command::Undo);
    assert_eq!(stored(&mut a, id, 0), before);
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn green_and_the_colorspace_are_stored_as_the_texture_reads_them() {
    let (mut a, ctx, folder) = app("green");
    let id = texture(&mut a, "World", TextureEffect::ObjectNormal, Format::Rgb);
    bake(&mut a, &ctx);
    // The scene's directions, black outside.
    assert_eq!(stored(&mut a, id, 0), [128, 230, 204, 255]);
    assert_eq!(stored(&mut a, id, OUTSIDE), [0, 0, 0, 255]);
    let image = operandi_core::paint::layer_image(&a.editor.scene, id);
    let images = a.editor.scene.images.iter_mut();
    let image = { images }.find(|i| Some(i.id) == image).unwrap();
    image.colorspace = ImageColorspace::Srgb;
    bake(&mut a, &ctx);
    assert_eq!(stored(&mut a, id, 0), [188, 243, 231, 255]);

    let id = texture(&mut a, "Bumps", TextureEffect::Normal, Format::Rgba);
    bake(&mut a, &ctx);
    let up = stored(&mut a, id, 0);
    let TextureSource::ImageMap { settings, .. } = &mut layer(&mut a, id).source else {
        panic!("not an image")
    };
    settings.invert_green = true;
    bake(&mut a, &ctx);
    let down = stored(&mut a, id, 0);
    assert_eq!((down[0], down[2]), (up[0], up[2]));
    assert!(up[1].abs_diff(255 - down[1]) <= 1, "{up:?} {down:?}");
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_displacement_needs_no_render_and_a_bad_texture_is_named() {
    let (mut a, ctx, folder) = app("height");
    a.render.baker = |_, _, _, _| Err("Cycles was asked".into());
    let box_id = a.editor.scene.active_mut().unwrap().id;
    let id = texture(&mut a, "Height", TextureEffect::Displacement, Format::Gray);
    texture(&mut a, "Shine", TextureEffect::LayerMask, Format::Gray);
    // The box baked onto itself: no height anywhere.
    run(
        &mut a,
        "operandi.bake.item.set fromSource:true distance:0.5",
    );
    run(
        &mut a,
        &format!("operandi.bake.item.link list:sources ids:{box_id}"),
    );
    bake(&mut a, &ctx);
    assert!(a.status.starts_with("Finished 1 bake"), "{}", a.status);
    assert!(a.status.contains("Shine"), "{}", a.status);
    assert_eq!(stored(&mut a, id, SIDE / 2), [128, 128, 128, 255]);
    // A grey image can't hold a direction.
    layer(&mut a, id).effect = TextureEffect::Normal;
    bake(&mut a, &ctx);
    assert!(a.status.contains("grey image"), "{}", a.status);
    let _ = std::fs::remove_dir_all(&folder);
}

/// A value bake asks for the one value and keeps it as the renderer reads
/// it: a colour with the sRGB curve, a number plain. Clear outside.
#[test]
fn a_value_is_stored_for_its_effect_and_clear_outside() {
    let (mut a, ctx, folder) = app("value");
    a.render.baker = |_, setup, s, _| {
        assert!(!setup.geometry_only && s.values.len() == 1);
        let pixels = (s.width * s.height) as usize;
        let mut baked = blank(s);
        baked.image.values = vec![(s.values[0], [0.8, 0.4, 0.2, 1.0].repeat(pixels))];
        Ok(baked)
    };
    let color = texture(&mut a, "Paint", TextureEffect::DiffuseColor, Format::Rgba);
    let rough = texture(&mut a, "Shine", TextureEffect::Roughness, Format::Rgba);
    bake(&mut a, &ctx);
    assert_eq!(a.status, "Finished 2 bakes");
    assert_eq!(stored(&mut a, color, 0), [231, 170, 124, 255]);
    assert_eq!(stored(&mut a, rough, 0), [204, 204, 204, 255]);
    assert_eq!(stored(&mut a, rough, OUTSIDE - 2), [204, 204, 204, 255]);
    assert_eq!(stored(&mut a, rough, OUTSIDE), [0; 4]);
    let _ = std::fs::remove_dir_all(&folder);
}

/// With Cycles itself: the plain numbers, whatever the light and the
/// texture's old picture, and the same when baked again.
#[cfg(feature = "cycles")]
#[test]
fn cycles_bakes_the_materials_values_into_textures() {
    let (mut a, ctx, folder) = app("cycles-values");
    a.render.baker = operandi_cycles::render_card::bake_final;
    a.editor.scene.render.samples = 4;
    let color = texture(&mut a, "Paint", TextureEffect::DiffuseColor, Format::Rgba);
    let rough = texture(&mut a, "Shine", TextureEffect::Roughness, Format::Rgba);
    let clear = texture(
        &mut a,
        "Clear",
        TextureEffect::TransparentAmount,
        Format::Rgba,
    );
    let gone = texture(&mut a, "Gone", TextureEffect::Dissolve, Format::Rgba);
    for node in &mut a.editor.scene.shader_tree.nodes {
        if let NodeKind::Material(m) = &mut node.kind {
            m.diffuse_color = [0.8, 0.4, 0.2];
            m.roughness = 0.45;
            m.transparent_amount = 0.6;
            m.dissolve = 0.3;
        }
    }
    for _ in 0..2 {
        bake(&mut a, &ctx);
        assert_eq!(a.status, "Finished 4 bakes");
        for (id, want) in [
            (color, [231, 170, 124, 255_u8]),
            (rough, [115, 115, 115, 255]),
            (clear, [153, 153, 153, 255]),
            (gone, [77, 77, 77, 255]),
        ] {
            let got = stored(&mut a, id, SIDE / 2);
            let near = (0..4).all(|k| got[k].abs_diff(want[k]) <= 1);
            assert!(near, "{got:?}, not {want:?}");
        }
    }
    let _ = std::fs::remove_dir_all(&folder);
}

/// The whole way with Cycles itself: a flat side baked onto itself has the
/// flat normal, also with a leaning normal layer over the texture. Under
/// the texture that layer bakes (TBE-10).
#[cfg(feature = "cycles")]
#[test]
fn cycles_bakes_a_normal_into_a_texture() {
    use operandi_core::shader_tree::NewLayer;
    let (mut a, ctx, folder) = app("cycles");
    a.render.baker = operandi_cycles::render_card::bake_final;
    a.editor.scene.render.samples = 4;
    let id = texture(&mut a, "Bumps", TextureEffect::Normal, Format::Rgba);
    let bakes = |a: &mut Operandi, want: [u8; 4]| {
        bake(a, &ctx);
        assert_eq!(a.status, "Finished 1 bake");
        let middle = stored(a, id, SIDE / 2);
        let near = (0..4).all(|k| middle[k].abs_diff(want[k]) <= 1);
        assert!(near, "{middle:?}, not {want:?}");
    };
    let flat = [128, 128, 255, 255];
    bakes(&mut a, flat);
    // Leans 30 degrees along U.
    let tree = &mut a.editor.scene.shader_tree;
    let parent = tree.get(id).unwrap().parent;
    let leaning = tree.add(NewLayer::Constant, parent).unwrap();
    let texture = layer(&mut a, leaning);
    texture.effect = TextureEffect::Normal;
    texture.source = TextureSource::Constant {
        color: [0.75, 0.5, 0.933],
        value: 1.0,
    };
    let place = |a: &mut Operandi, under: usize| {
        let nodes = &mut a.editor.scene.shader_tree.nodes;
        let from = nodes.iter().position(|n| n.id == leaning).unwrap();
        let node = nodes.remove(from);
        let at = nodes.iter().position(|n| n.id == id).unwrap();
        nodes.insert(at + under, node);
    };
    place(&mut a, 0);
    bakes(&mut a, flat);
    place(&mut a, 1);
    bakes(&mut a, [191, 128, 238, 255]);
    let _ = std::fs::remove_dir_all(&folder);
}

/// TBE-10 with Cycles itself: a surface's own Displacement layers bake as
/// their value, 0 without any, with or without a source.
#[cfg(feature = "cycles")]
#[test]
fn cycles_bakes_displacement_layers_as_their_value() {
    use operandi_core::shader_tree::NewLayer;
    let (mut a, ctx, folder) = app("cycles-height");
    a.render.baker = operandi_cycles::render_card::bake_final;
    a.editor.scene.render.samples = 4;
    let mesh = a.editor.scene.active_mut().unwrap().id;
    let id = texture(&mut a, "Height", TextureEffect::Displacement, Format::Gray);
    let baked = |a: &mut Operandi| {
        bake(a, &ctx);
        assert_eq!(a.status, "Finished 1 bake");
        stored(a, id, SIDE / 2)[0]
    };
    assert_eq!(baked(&mut a), 0);
    let tree = &mut a.editor.scene.shader_tree;
    let parent = tree.get(id).unwrap().parent;
    let under = tree.add(NewLayer::Constant, parent).unwrap();
    let nodes = &mut tree.nodes;
    let from = nodes.iter().position(|n| n.id == under).unwrap();
    let node = nodes.remove(from);
    let at = nodes.iter().position(|n| n.id == id).unwrap();
    nodes.insert(at + 1, node);
    let texture = layer(&mut a, under);
    texture.effect = TextureEffect::Displacement;
    texture.source = TextureSource::Constant {
        color: [1.0; 3],
        value: 0.3,
    };
    let near = |got: u8| assert!(got.abs_diff(77) <= 1, "{got}");
    near(baked(&mut a));
    // The box as its own source: its layer's value, not the height 0.5.
    let source = "operandi.bake.item.set fromSource:true distance:0.5";
    run(&mut a, source);
    run(
        &mut a,
        &format!("operandi.bake.item.link list:sources ids:{mesh}"),
    );
    near(baked(&mut a));
    let _ = std::fs::remove_dir_all(&folder);
}
