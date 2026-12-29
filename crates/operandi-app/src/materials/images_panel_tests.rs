//! The Images list (images_panel.rs, issue #1743 part 3): the clip
//! command lines behind its menu, Delete's question when the image is in
//! use, and the list drawn as a side panel.
use crate::*;

fn repo_root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The image-layers fixture (images uv-grid, planar-stripes, reset-badge,
/// alpha-disc), paths made absolute.
fn image_app() -> Operandi {
    let root = repo_root();
    let path = root.join("fixtures/viewport-image-textures/image-layers.opscene");
    let mut a = Operandi::empty();
    let mut scene = operandi_core::persistence::load(&path).unwrap();
    for image in &mut scene.images {
        if std::path::Path::new(&image.path).is_relative() {
            image.path = root.join(&image.path).to_string_lossy().into_owned();
        }
    }
    a.editor.scene = scene;
    a
}

fn names(a: &Operandi) -> Vec<String> {
    a.editor
        .scene
        .images
        .iter()
        .map(|i| i.name.clone())
        .collect()
}

fn id_of(a: &Operandi, name: &str) -> u64 {
    a.editor
        .scene
        .images
        .iter()
        .find(|i| i.name == name)
        .unwrap()
        .id
}

#[test]
fn rename_keeps_the_file_and_undoes_in_one_step() {
    let mut a = image_app();
    let path = a.editor.scene.images[0].path.clone();
    let steps = a.editor.history.undo.len();
    a.execute("operandi.clip.rename image:{uv-grid} name:{Checker}");
    assert_eq!(names(&a)[0], "Checker", "{}", a.status);
    assert_eq!(a.editor.scene.images[0].path, path);
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    // A name another image has is refused; nothing changes.
    a.execute("operandi.clip.rename image:{Checker} name:{alpha-disc}");
    assert_eq!(names(&a)[0], "Checker");
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    a.run(Command::Undo);
    assert_eq!(names(&a)[0], "uv-grid");
}

#[test]
fn delete_asks_first_only_when_something_shows_the_image() {
    let mut a = image_app();
    let id = id_of(&a, "uv-grid");
    let users = crate::materials::images_panel::image_users(&a.editor.scene, id);
    assert!(users > 0, "the fixture shows uv-grid on a layer");
    a.delete_image(id);
    assert_eq!(a.images_panel.confirm_delete, Some(id));
    assert_eq!(names(&a).len(), 4, "nothing deleted before the answer");
    // Asked by command line (or answered Yes), it goes in one step.
    let mut b = image_app();
    b.execute("operandi.clip.delete image:{uv-grid}");
    assert_eq!(names(&b), ["planar-stripes", "reset-badge", "alpha-disc"]);
    assert!(
        b.editor.scene.shader_tree.nodes.iter().all(|n| b
            .editor
            .scene
            .shader_tree
            .layer_image(n.id)
            != Some(id)),
        "no layer still shows the deleted image"
    );
    b.run(Command::Undo);
    assert_eq!(names(&b).len(), 4);
}

#[test]
fn replace_moves_every_user_to_the_new_file() {
    let mut a = image_app();
    let old = id_of(&a, "uv-grid");
    let users = crate::materials::images_panel::image_users(&a.editor.scene, old);
    let dir = std::env::temp_dir().join(format!("operandi-images-panel-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("brick_diffuse.png");
    std::fs::copy(&a.editor.scene.images[0].path, &file).unwrap();
    a.execute(&format!(
        "operandi.clip.replace image:{{uv-grid}} filename:{{{}}}",
        file.display()
    ));
    assert!(!names(&a).contains(&"uv-grid".to_string()), "{}", a.status);
    let new = a.editor.scene.images.last().unwrap();
    assert_eq!(new.name, "brick_diffuse");
    assert!(new.width > 0, "the new picture's size is read");
    assert_eq!(
        crate::materials::images_panel::image_users(&a.editor.scene, new.id),
        users
    );
    a.run(Command::Undo);
    assert_eq!(
        crate::materials::images_panel::image_users(&a.editor.scene, old),
        users
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unknown_images_and_missing_arguments_say_so() {
    let mut a = image_app();
    let steps = a.editor.history.undo.len();
    a.execute("operandi.clip.delete image:{nope}");
    assert!(a.status.contains("nope"), "{}", a.status);
    a.execute("operandi.clip.rename image:{uv-grid}");
    assert_eq!(names(&a)[0], "uv-grid");
    assert_eq!(a.editor.history.undo.len(), steps);
}

#[test]
fn the_list_draws_one_row_per_image() {
    let mut a = image_app();
    let ctx = egui::Context::default();
    for _ in 0..2 {
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let rect = ui.max_rect();
                a.images_panel(ui, rect);
            });
        });
    }
    assert_eq!(a.images_panel.tree.rects.len(), 4);
}

/// MIT-37, IP-01/IP-02: double-clicking a row shows the picture in the
/// Image Preview, never as a Render window history slot.
#[test]
fn double_click_shows_the_image_preview() {
    let mut a = image_app();
    let id = id_of(&a, "uv-grid");
    let slots = a.render.history.slots.len();
    let mut panel = std::mem::take(&mut a.images_panel);
    a.images_event(&mut panel, crate::tree_list::TreeEvent::DoubleClick(id));
    assert!(a.image_preview.open);
    assert_eq!(a.image_preview.clip, Some(id));
    assert!(!a.render.open);
    assert_eq!(a.render.history.slots.len(), slots);
    // IP-03: again closes it.
    a.images_event(&mut panel, crate::tree_list::TreeEvent::DoubleClick(id));
    assert!(!a.image_preview.open);
}
