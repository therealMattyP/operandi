//! Image Preview window (IP-01..09).
use super::*;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/viewport-image-textures")
        .join(name)
}

/// An app with the image-layers fixture, image paths made absolute.
fn image_app() -> Operandi {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = root.join("fixtures/viewport-image-textures/image-layers.opscene");
    let mut a = Operandi::empty();
    let mut scene = operandi_core::persistence::load(&path).unwrap();
    for image in &mut scene.images {
        if Path::new(&image.path).is_relative() {
            image.path = root.join(&image.path).to_string_lossy().into_owned();
        }
    }
    a.editor.scene = scene;
    a
}

/// Wait for the background read to finish.
fn settle(a: &mut Operandi) {
    let start = std::time::Instant::now();
    while matches!(a.image_preview.shown, Shown::Loading(_)) {
        a.image_preview.poll();
        assert!(start.elapsed().as_secs() < 20, "the picture never arrived");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[test]
fn preview_opens_apart_from_the_render_window() {
    let mut a = Operandi::empty();
    let slots = a.render.history.slots.len();
    let path = fixture("uv-grid.png");
    a.show_image_preview(&path, None);
    settle(&mut a);
    assert!(a.image_preview.open);
    assert_eq!(a.image_preview.path.as_deref(), Some(path.as_path()));
    let Shown::Ready(p) = &a.image_preview.shown else {
        panic!("not shown");
    };
    let (w, h) = image::image_dimensions(&path).unwrap();
    assert_eq!((p.width, p.height), (w, h));
    // IP-02: no history slot, the Render window stays shut.
    assert_eq!(a.render.history.slots.len(), slots);
    assert!(!a.render.open);
    assert!(!a.render.focus);
    assert_eq!(a.image_preview.title(None), "Image Preview — uv-grid.png");
    assert_eq!(a.image_preview.title(Some("Grid")), "Image Preview — Grid");
}

#[test]
fn same_image_closes_another_swaps() {
    let mut a = Operandi::empty();
    let one = fixture("uv-grid.png");
    let two = fixture("planar-stripes.png");
    a.show_image_preview(&one, None);
    a.show_image_preview(&two, None);
    assert!(a.image_preview.open, "IP-03: a second image swaps in");
    assert_eq!(a.image_preview.path.as_deref(), Some(two.as_path()));
    a.show_image_preview(&two, None);
    assert!(!a.image_preview.open, "IP-03: the same image closes it");
    a.show_image_preview(&two, None);
    assert!(a.image_preview.open, "and opens it again");
}

#[test]
fn unreadable_file_says_why() {
    let mut a = Operandi::empty();
    let path = Path::new("/no/such/picture.png");
    a.show_image_preview(path, None);
    settle(&mut a);
    assert!(a.image_preview.open, "IP-08: the window still opens");
    let Shown::Failed(e) = &a.image_preview.shown else {
        panic!("no message");
    };
    assert!(e.starts_with("Can't read /no/such/picture.png: "), "{e}");
    assert_eq!(a.render.history.slots.len(), 0);
}

#[test]
fn reload_and_replace_show_new_pixels() {
    let mut a = image_app();
    let image = a.editor.scene.images[0].clone();
    let path = PathBuf::from(&image.path);
    a.show_image_preview(&path, Some(image.id));
    settle(&mut a);
    // IP-09: Reload reads it again.
    a.execute(&format!("clip.reload {{{}}}", image.name));
    assert!(
        matches!(a.image_preview.shown, Shown::Loading(_)),
        "{}",
        a.status
    );
    settle(&mut a);
    // Another file's reload leaves it be.
    a.image_preview.reloaded(&["/elsewhere.png".into()]);
    assert!(matches!(a.image_preview.shown, Shown::Ready(_)));
    // Replace: the scene image's file changes; the preview follows.
    let other = fixture("planar-stripes.png");
    a.editor.scene.images[0].path = other.to_string_lossy().into_owned();
    a.follow_replaced_clip();
    assert_eq!(a.image_preview.path.as_deref(), Some(other.as_path()));
    settle(&mut a);
    let Shown::Ready(p) = &a.image_preview.shown else {
        panic!("not shown");
    };
    assert_eq!(
        (p.width, p.height),
        image::image_dimensions(&other).unwrap()
    );
}

#[test]
fn window_draws_fitted_and_closes_with_its_button() {
    let mut a = Operandi::empty();
    let ctx = egui::Context::default();
    crate::theme::install(&ctx);
    a.show_image_preview(&fixture("uv-grid.png"), None);
    settle(&mut a);
    for _ in 0..3 {
        crate::tests::draw(&mut a, &ctx, vec2(1200., 800.), vec![]);
    }
    assert!(a.image_preview.open);
    assert!(a.image_preview.zoom.is_none(), "IP-05: fitted");
    assert!(a.image_preview.texture.is_some(), "the picture is drawn");
    assert!(!a.render.open);
    a.close_image_preview();
    assert!(!a.image_preview.open);
    assert!(matches!(a.image_preview.shown, Shown::Nothing));
}

#[test]
fn big_pictures_shrink_to_the_texture_limit() {
    let path = fixture("uv-grid.png");
    let (w, h) = image::image_dimensions(&path).unwrap();
    let side = (w.max(h) / 4).max(1) as usize;
    let p = decode(&path, Some(side)).unwrap();
    assert_eq!((p.width, p.height), (w, h), "keeps the file's size");
    assert!(p.image.size[0] <= side && p.image.size[1] <= side);
}

#[test]
fn drag_zoom_and_pan_move_the_picture() {
    let mut p = ImagePreview::default();
    let area = Rect::from_min_size(Pos2::ZERO, vec2(400., 300.));
    let at = Pos2::new(300., 100.);
    let z = p.zoom_to(area, at, 1., 2.);
    assert_eq!(z, 2.);
    assert_eq!(p.zoom, Some(2.));
    // The point under the pointer stays put.
    assert_eq!(p.pan, zoom_about(area, Vec2::ZERO, at, 1., 2.));
    assert_eq!(p.zoom_to(area, at, 2., 1e9), *ZOOM_RANGE.end());
}
