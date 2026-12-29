//! Painting stage 6: painting in the UV view (PNT-215), acceptance 30,
//! driven through real frames and pointer events in the UV layout.
use crate::tests::{draw, pointer};
use crate::*;
use std::sync::Arc;

const SIZE: egui::Vec2 = egui::vec2(1400., 900.);

fn app() -> Operandi {
    crate::layouts::ship_paint_layout_in_tests();
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.run(Command::InsertUnit {
        tool: Tool::Sphere,
        destination: operandi_core::UnitDestination::ExistingMesh,
    });
    a.execute("operandi.paint.addTexture kind:color resolution:256 color:0,0,0");
    a
}

fn frames(a: &mut Operandi, ctx: &Context, n: usize) {
    for _ in 0..n {
        let _ = draw(a, ctx, SIZE, vec![]);
    }
}

fn uv_rect(a: &Operandi) -> Rect {
    a.uv_views
        .values()
        .map(|v| v.rect)
        .find(|r| r.is_positive())
        .expect("a UV view is on screen")
}

fn white(px: &operandi_core::paint::pixels::PaintImage) -> usize {
    (0..px.pixel_count())
        .filter(|&i| px.get(i)[0] > 0.5)
        .count()
}

#[test]
fn acceptance_30_painting_in_the_uv_view_changes_the_image_and_the_3d_view_at_once() {
    let mut a = app();
    let ctx = Context::default();
    frames(&mut a, &ctx, 2);
    a.execute(&crate::Operandi::restore_line("UV"));
    a.execute("operandi.paint.paintbrush");
    a.execute("operandi.paint.set size:12");
    frames(&mut a, &ctx, 3);
    let r = uv_rect(&a);
    let image = a.current_image().unwrap();
    let before = a.editor.scene.paint.buffers[&image].clone();
    let steps = a.editor.history.undo.len();
    let c = r.center();
    let mut events = vec![
        vec![Event::PointerMoved(c)],
        vec![pointer(c, true, Modifiers::NONE)],
    ];
    for k in 1..12 {
        events.push(vec![Event::PointerMoved(c + vec2(k as f32 * 4., 0.))]);
    }
    for e in events {
        let _ = draw(&mut a, &ctx, SIZE, e);
    }
    // Live: the scene's image (what the 3D view draws) already changed.
    std::thread::sleep(std::time::Duration::from_millis(40));
    let _ = draw(
        &mut a,
        &ctx,
        SIZE,
        vec![Event::PointerMoved(c + vec2(50., 0.))],
    );
    let live = a.editor.scene.paint.buffers[&image].clone();
    assert!(!Arc::ptr_eq(&live, &before), "{}", a.status);
    assert!(white(&live) > 0, "paint shows during the stroke");
    let _ = draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(c + vec2(50., 0.), false, Modifiers::NONE)],
    );
    frames(&mut a, &ctx, 1);
    assert_eq!(
        a.editor.history.undo.len(),
        steps + 1,
        "one step: {}",
        a.status
    );
    assert_eq!(
        a.editor.history.undo.last().unwrap().label,
        "Paintbrush Stroke"
    );
    let after = a.editor.scene.paint.buffers[&image].clone();
    // The UV view's centre is UV (0.5, 0.5): the middle row of the image.
    let (w, h) = (after.width as usize, after.height as usize);
    let mid = (h / 2) * w + w / 2 + 2;
    assert!(after.get(mid)[0] > 0.5, "painted where the UV view showed");
    // The 3D view's material reads the same image.
    let mut resident = crate::gpu_scene::Resident::default();
    let scene = &a.editor.scene;
    resident.sync_materials(scene, false);
    let item = scene.active().unwrap();
    let _ = resident.item(
        item,
        scene.world_matrix(item.id).unwrap(),
        None,
        None,
        &scene.smoothing,
    );
    let m = resident
        .gpu_materials()
        .expect("the viewport reads the image");
    assert!(
        m.images
            .iter()
            .any(|img| img.rgba.chunks(4).any(|p| p[0] > 200)),
        "the 3D view's texture carries the paint"
    );
    // The UV selection didn't change while painting.
    a.execute("app.undo");
    assert!(Arc::ptr_eq(&a.editor.scene.paint.buffers[&image], &before));
}

#[test]
fn fill_in_the_uv_view_is_one_click() {
    let mut a = app();
    let ctx = Context::default();
    frames(&mut a, &ctx, 2);
    a.execute(&crate::Operandi::restore_line("UV"));
    a.execute("operandi.paint.fill");
    frames(&mut a, &ctx, 3);
    let r = uv_rect(&a);
    let image = a.current_image().unwrap();
    let steps = a.editor.history.undo.len();
    for e in [
        vec![Event::PointerMoved(r.center())],
        vec![pointer(r.center(), true, Modifiers::NONE)],
        vec![pointer(r.center(), false, Modifiers::NONE)],
    ] {
        let _ = draw(&mut a, &ctx, SIZE, e);
    }
    frames(&mut a, &ctx, 1);
    let labels: Vec<String> = a
        .editor
        .history
        .undo
        .iter()
        .map(|u| u.label.clone())
        .collect();
    assert_eq!(
        a.editor.history.undo.len(),
        steps + 1,
        "{} {labels:?}",
        a.status
    );
    let px = &a.editor.scene.paint.buffers[&image];
    assert_eq!(white(px), px.pixel_count(), "the whole black image filled");
}

#[test]
fn without_a_paint_tool_the_uv_view_selects_as_before() {
    let mut a = app();
    let ctx = Context::default();
    frames(&mut a, &ctx, 2);
    a.execute(&crate::Operandi::restore_line("UV"));
    frames(&mut a, &ctx, 3);
    let r = uv_rect(&a);
    let image = a.current_image().unwrap();
    let before = a.editor.scene.paint.buffers[&image].clone();
    let c = r.center();
    for e in [
        vec![Event::PointerMoved(c)],
        vec![pointer(c, true, Modifiers::NONE)],
        vec![Event::PointerMoved(c + vec2(30., 0.))],
        vec![pointer(c + vec2(30., 0.), false, Modifiers::NONE)],
    ] {
        let _ = draw(&mut a, &ctx, SIZE, e);
    }
    assert!(Arc::ptr_eq(&a.editor.scene.paint.buffers[&image], &before));
    assert!(!a.painting.brush.uv_live);
}

/// Two Color Textures, "First" and "Second", with the Paintbrush on in the
/// UV layout. Returns each one's (layer, image); Second is the target.
fn two_textures() -> (Operandi, Context, [(u64, u64); 2]) {
    let mut a = app();
    let mut made = Vec::new();
    for name in ["First", "Second"] {
        a.execute(&format!(
            "operandi.paint.addTexture kind:color resolution:64 color:0,0,0 name:{name}"
        ));
        made.push((
            a.editor.paint.last_layer.unwrap(),
            a.editor.paint.last_image.unwrap(),
        ));
    }
    let ctx = Context::default();
    frames(&mut a, &ctx, 2);
    a.execute(&crate::Operandi::restore_line("UV"));
    a.execute("operandi.paint.paintbrush");
    a.execute("operandi.paint.set size:12");
    frames(&mut a, &ctx, 3);
    (a, ctx, [made[0], made[1]])
}

/// The image drawn behind the UV map in the next frame, found by the
/// texture the frame's shapes really use.
fn backdrop(a: &mut Operandi, ctx: &Context) -> Option<u64> {
    let out = draw(a, ctx, SIZE, vec![]);
    let drawn: Vec<egui::TextureId> = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Mesh(m) => Some(m.texture_id),
            egui::Shape::Rect(r) => r.brush.as_ref().map(|b| b.fill_texture_id),
            _ => None,
        })
        .collect();
    a.editor.scene.images.iter().map(|i| i.id).find(|&id| {
        a.editor.scene.paint.buffers.get(&id).is_some_and(|px| {
            let t = crate::painting_viewer::texture_of(ctx, "uv-paint-backdrop", id, px);
            drawn.contains(&t.id())
        })
    })
}

/// One short stroke in the middle of the UV square.
fn stroke(a: &mut Operandi, ctx: &Context) {
    let c = uv_rect(a).center();
    let to = c + vec2(14., 0.);
    for e in [
        vec![Event::PointerMoved(c)],
        vec![pointer(c, true, Modifiers::NONE)],
        vec![Event::PointerMoved(to)],
        vec![pointer(to, false, Modifiers::NONE)],
        vec![],
    ] {
        let _ = draw(a, ctx, SIZE, e);
    }
}

/// The File menu's entry for `line`, as shown.
fn file_entry(a: &Operandi, line: &str) -> String {
    let menus = a.menu_model(&Context::default());
    let file = menus.iter().find(|m| m.id == "menu.file").unwrap();
    file.leaves()
        .iter()
        .find(|i| match i.action {
            crate::app_menu::Action::Line(n) => {
                crate::app_menu::action_line(n).as_deref() == Some(line)
            }
            _ => false,
        })
        .unwrap()
        .title
        .clone()
}

fn save_to(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("operandi-paint-uv-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

#[test]
fn the_uv_backdrop_shows_the_image_the_brush_paints() {
    let (mut a, ctx, [first, second]) = two_textures();
    // The Images window's pick says what the image commands act on; the
    // brush paints the Shader Tree's layer, and that is what shows.
    a.execute(&format!("operandi.image.select image:{}", first.1));
    a.execute(&format!("operandi.paint.target layer:{}", second.0));
    for (layer, image) in [second, first, second] {
        a.execute(&format!("operandi.paint.target layer:{layer}"));
        let others = |a: &Operandi| {
            [first, second]
                .into_iter()
                .filter(|&(_, i)| i != image)
                .map(|(_, i)| a.editor.scene.paint.buffers[&i].clone())
                .collect::<Vec<_>>()
        };
        let (was, kept) = (a.editor.scene.paint.buffers[&image].clone(), others(&a));
        assert_eq!(backdrop(&mut a, &ctx), Some(image));
        stroke(&mut a, &ctx);
        assert!(
            !Arc::ptr_eq(&a.editor.scene.paint.buffers[&image], &was),
            "{}",
            a.status
        );
        assert!(others(&a).iter().zip(&kept).all(|(x, y)| Arc::ptr_eq(x, y)));
        assert_eq!(backdrop(&mut a, &ctx), Some(image), "after the stroke too");
        assert_eq!(a.current_image(), Some(first.1), "the pick stays");
        a.execute("app.undo");
    }
}

#[test]
fn save_image_names_the_image_it_writes() {
    let (mut a, ctx, [first, second]) = two_textures();
    for ((_, image), name) in [(first, "uv-first.png"), (second, "uv-second.png")] {
        a.execute(&format!(
            "operandi.image.saveAs image:{image} filename:{}",
            save_to(name).display()
        ));
    }
    let (first_file, second_file) = (save_to("uv-first.png"), save_to("uv-second.png"));
    a.execute(&format!("operandi.image.select image:{}", first.1));
    a.execute(&format!("operandi.paint.target layer:{}", second.0));
    stroke(&mut a, &ctx);
    let (one, two) = (
        std::fs::read(&first_file).unwrap(),
        std::fs::read(&second_file).unwrap(),
    );
    // The picked image is the one saved, and the entries say so.
    let named = |a: &Operandi, id: u64| {
        let name = a.image_name(id);
        assert_eq!(
            file_entry(a, "operandi.image.save"),
            format!("Save Image “{name}”")
        );
        assert_eq!(
            file_entry(a, "operandi.image.saveAs"),
            format!("Save Image “{name}” As…")
        );
    };
    named(&a, first.1);
    a.execute("operandi.image.save");
    assert!(
        a.editor.image_changed(second.1),
        "the paint isn't saved yet"
    );
    assert_eq!(std::fs::read(&first_file).unwrap(), one);
    assert_eq!(std::fs::read(&second_file).unwrap(), two);
    // Picking the painted one saves the paint, and only there.
    a.execute(&format!("operandi.image.select image:{}", second.1));
    named(&a, second.1);
    a.execute("operandi.image.save");
    assert!(!a.editor.image_changed(second.1), "{}", a.status);
    assert_eq!(std::fs::read(&first_file).unwrap(), one);
    assert_ne!(std::fs::read(&second_file).unwrap(), two);
}

#[test]
fn a_new_texture_is_not_an_images_window_pick() {
    // Nothing was clicked in Images, so Save Image follows the brush from
    // layer to layer, also right after Add Color Texture.
    let (mut a, _, [first, second]) = two_textures();
    assert_eq!(a.current_image(), Some(second.1));
    a.execute(&format!("operandi.paint.target layer:{}", first.0));
    assert_eq!(a.current_image(), Some(first.1));
    // And a new texture replaces an older pick.
    a.execute(&format!("operandi.image.select image:{}", first.1));
    a.execute("operandi.paint.addTexture kind:color resolution:64 name:Third");
    assert_eq!(a.current_image(), a.editor.paint.last_image);
}

#[test]
fn an_images_pick_stays_with_its_scene() {
    let (mut a, _, [first, second]) = two_textures();
    a.execute(&format!("operandi.image.select image:{}", first.1));
    let path = save_to("uv-pick.opscene");
    for (image, name) in [(first.1, "pick-1.png"), (second.1, "pick-2.png")] {
        a.execute(&format!(
            "operandi.image.saveAs image:{image} filename:{}",
            save_to(name).display()
        ));
    }
    assert!(a.save(path.clone()), "{}", a.status);
    // Another scene numbers its images from the same start.
    a.request_file(FileAction::New);
    assert_eq!(a.current_image(), None);
    assert!(a.switch_scene(0));
    assert_eq!(a.current_image(), Some(first.1));
    // Closed and opened again, nothing is picked: the paint target's.
    a.close_active_scene();
    a.close_active_scene();
    a.open(path);
    a.execute(&format!("operandi.paint.target layer:{}", second.0));
    assert_eq!(a.current_image(), Some(second.1), "{}", a.status);
}

/// #2622: without a paint tool the image shows once Show Image is on, also
/// one that nothing has read from its file yet.
#[test]
fn show_image_shows_a_texture_file_without_a_paint_tool() {
    let mut a = app();
    let ctx = Context::default();
    a.execute(&crate::Operandi::restore_line("UV"));
    frames(&mut a, &ctx, 3);
    assert!(a.painting.brush.tool.is_none());
    let image = a.paint_target_image().unwrap();
    assert_eq!(backdrop(&mut a, &ctx), None, "off until asked for");
    // As after opening a scene: the image is a file, its pixels unread.
    let file = std::env::temp_dir().join(format!("operandi-uv-show-{}.png", std::process::id()));
    image::RgbaImage::from_pixel(8, 8, image::Rgba([200, 40, 40, 255]))
        .save(&file)
        .unwrap();
    let scene = &mut a.editor.scene;
    scene.paint.buffers.remove(&image);
    let entry = scene.images.iter_mut().find(|i| i.id == image).unwrap();
    entry.path = file.display().to_string();
    let show = |a: &mut Operandi, on: bool| {
        for v in a.uv_views.values_mut() {
            v.show_image = Some(on);
        }
    };
    show(&mut a, true);
    frames(&mut a, &ctx, 2);
    assert_eq!(backdrop(&mut a, &ctx), Some(image));
    show(&mut a, false);
    assert_eq!(backdrop(&mut a, &ctx), None);
    let _ = std::fs::remove_file(&file);
}
