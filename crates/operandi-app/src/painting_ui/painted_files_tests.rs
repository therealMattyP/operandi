//! Unsaved paint in renders (#2638): the Preview, the live Cycles view and
//! final renders read it from temporary files.
use crate::Operandi;
use crate::painted_files::PaintedFiles;
use eframe::egui;
use operandi_core::paint::pixels::{self, PaintImage};
use operandi_core::{Command, Tool};
use std::path::Path;
use std::sync::Arc;

const RED: [f32; 4] = [1., 0., 0., 1.];

/// A box with an unsaved blue Color Texture; the texture's image.
fn app() -> (Operandi, u64) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.run(Command::InsertUnit {
        tool: Tool::Box,
        destination: operandi_core::UnitDestination::ExistingMesh,
    });
    a.execute("operandi.paint.addTexture kind:color resolution:64 color:0,0,1");
    let image = a.editor.scene.images.last().unwrap().id;
    (a, image)
}

/// Fills `image`, as a finished stroke leaves it: new pixels, same id.
fn fill(a: &mut Operandi, image: u64, color: [f32; 4]) {
    let mut px = PaintImage::clone(&a.editor.scene.paint.buffers[&image]);
    for i in 0..px.pixel_count() {
        px.set(i, color);
    }
    a.editor.scene.paint.buffers.insert(image, Arc::new(px));
}

/// The one image file the meshes of `scene` read.
fn rendered_file(scene: &operandi_core::Scene) -> String {
    let meshes = operandi_cycles::scene_meshes(scene).unwrap();
    let shader = meshes[0].shader.as_ref().unwrap();
    assert_eq!(shader.images.len(), 1);
    shader.images[0].clone()
}

#[test]
fn a_render_reads_unsaved_paint_from_a_file() {
    let (mut a, image) = app();
    fill(&mut a, image, RED);
    let mut scene = a.editor.scene.clone();
    a.name_painted_files(&mut scene);
    let file = rendered_file(&scene);
    let read = pixels::io::load(Path::new(&file)).unwrap();
    assert_eq!(read.get(0), RED);
    // The document still has no file, and is still unsaved.
    assert_eq!(a.editor.scene.image(image).unwrap().path, "");
    assert!(a.editor.image_changed(image));
}

#[test]
fn each_picture_has_its_own_file_and_undo_finds_the_old_one() {
    let (mut a, image) = app();
    let name = |a: &mut Operandi| {
        let mut scene = a.editor.scene.clone();
        a.name_painted_files(&mut scene);
        scene.image(image).unwrap().path.clone()
    };
    let blue = a.editor.scene.paint.buffers[&image].clone();
    let first = name(&mut a);
    assert_eq!(name(&mut a), first, "nothing changed");
    fill(&mut a, image, RED);
    assert_ne!(name(&mut a), first);
    a.editor.scene.paint.buffers.insert(image, blue);
    assert_eq!(name(&mut a), first);
}

#[test]
fn a_final_render_sees_the_files_and_the_document_never_does() {
    let (mut a, image) = app();
    let before = a.editor.scene.images.clone();
    let file = a.with_painted_files(|a| rendered_file(&a.editor.scene));
    assert!(Path::new(&file).exists());
    assert_eq!(a.editor.scene.images, before);
    assert_eq!(a.editor.scene.image(image).unwrap().path, "");
}

#[test]
fn a_saved_image_renders_from_its_own_file() {
    let (mut a, image) = app();
    let dir = std::env::temp_dir().join(format!("operandi-painted-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let own = dir.join("own.png");
    assert!(a.save_image_to(image, &own));
    let mut scene = a.editor.scene.clone();
    a.name_painted_files(&mut scene);
    assert_eq!(rendered_file(&scene), own.display().to_string());
    // Painted again: the file on disk is out of date.
    fill(&mut a, image, RED);
    let mut scene = a.editor.scene.clone();
    a.name_painted_files(&mut scene);
    assert_ne!(rendered_file(&scene), own.display().to_string());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_finished_stroke_restarts_the_preview() {
    let (mut a, image) = app();
    let before = a.editor.scene.clone();
    assert!(!crate::preview::renders_differently(
        &before,
        &a.editor.scene
    ));
    fill(&mut a, image, RED);
    assert!(crate::preview::renders_differently(
        &before,
        &a.editor.scene
    ));
}

#[test]
fn old_files_go_and_closing_takes_the_rest() {
    const STROKES: usize = 12;
    const KEPT: usize = 8;
    let (mut a, image) = app();
    let mut files = PaintedFiles::default();
    let mut paths = Vec::new();
    for _ in 0..STROKES {
        fill(&mut a, image, RED);
        let mut scene = a.editor.scene.clone();
        files.name_in(&a.editor, &mut scene).unwrap();
        paths.push(scene.image(image).unwrap().path.clone());
    }
    let there = |p: &String| Path::new(p).exists();
    assert!(!paths[..STROKES - KEPT].iter().any(there));
    assert!(paths[STROKES - KEPT..].iter().all(there));
    drop(files);
    assert!(!paths.iter().any(there));
}

/// Stands in for Cycles: grey, or red when the picture the box reads is.
fn reads_the_picture(
    meshes: &[operandi_cycles::RenderMesh],
    settings: &operandi_cycles::Settings,
    _: Option<Vec<f32>>,
    _: &operandi_cycles::RenderControl,
) -> operandi_core::Result<operandi_cycles::Image> {
    let file = &meshes[0].shader.as_ref().unwrap().images[0];
    let color = pixels::io::load(Path::new(file))?.get(0);
    let (width, height) = (settings.width, settings.height);
    Ok(operandi_cycles::Image {
        width,
        height,
        rgba: color.repeat((width * height) as usize),
        device: "test".into(),
        used_gpu: false,
        denoised: false,
        samples: settings.samples,
        light_groups: Vec::new(),
        passes: Vec::new(),
        values: Vec::new(),
        cryptomatte_manifests: Default::default(),
    })
}

#[test]
fn the_open_preview_follows_the_paint() {
    const POLLS: u32 = 5_000; // 20 s at 4 ms
    let (mut a, image) = app();
    let ctx = egui::Context::default();
    a.camera.view = crate::camera::View::Perspective;
    a.preview.set_renderer(reads_the_picture);
    for _ in 0..2 {
        crate::tests::draw(&mut a, &ctx, egui::vec2(1000., 700.), vec![]);
    }
    a.open_preview();
    a.poll_preview(&ctx);
    a.preview_status_click();
    let settle = |a: &mut Operandi, color: [f32; 4]| {
        for _ in 0..POLLS {
            a.poll_preview(&ctx);
            if a.preview.first_pixel() == Some(color) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
        panic!("the Preview never showed {color:?}: {:?}", a.preview.error);
    };
    settle(&mut a, [0., 0., 1., 1.]);
    fill(&mut a, image, RED);
    settle(&mut a, RED);
    a.close_preview();
}
