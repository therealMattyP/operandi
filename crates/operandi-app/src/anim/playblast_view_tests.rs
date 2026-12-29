//! Which view a playblast records (playblast_view.rs, #2867).
use crate::tests::{box_app, draw};
use crate::*;
use std::path::Path;

const SIZE: Vec2 = vec2(1400., 900.);
const RED: Color32 = Color32::RED;
const BLUE: Color32 = Color32::BLUE;

fn frame(a: &mut Operandi, ctx: &Context) {
    let _ = draw(a, ctx, SIZE, vec![]);
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("operandi-pb-view-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn playblast(a: &mut Operandi, ctx: &Context, dir: &Path, more: &str) {
    a.execute(&format!(
        "operandi.view.playblast start:0 end:1 format:images open:false name:Shot {more} folder:{{{}}}",
        dir.display()
    ));
    frame(a, ctx);
}

/// Two views side by side, the active one showing `kind`: the app and the
/// 3D view's key.
fn beside(ctx: &Context, kind: &str) -> (Operandi, u32) {
    let mut a = box_app();
    a.execute("item.add camera");
    frame(&mut a, ctx);
    let model = a.active_view;
    a.split_view();
    frame(&mut a, ctx);
    a.execute(&format!("operandi.panel.kind {{{kind}}}"));
    frame(&mut a, ctx);
    assert_ne!(a.active_view, model);
    assert_eq!(a.views.viewports(), [model], "{}", a.status);
    (a, model)
}

/// Draw frames until the job ends, answering each screenshot with a window
/// that is red in `view` and blue everywhere else.
fn record(a: &mut Operandi, ctx: &Context, view: u32) {
    let area = a.corner.areas[&view];
    let mut image = egui::ColorImage::filled([SIZE.x as usize, SIZE.y as usize], BLUE);
    for y in area.top().ceil() as usize..area.bottom() as usize {
        for x in area.left().ceil() as usize..area.right() as usize {
            image.pixels[y * SIZE.x as usize + x] = RED;
        }
    }
    let image = std::sync::Arc::new(image);
    for _ in 0..12 {
        let Some(shot) = a.anim_ui.job.as_ref().and_then(|job| job.shot) else {
            frame(a, ctx);
            continue;
        };
        let events = vec![Event::Screenshot {
            viewport_id: egui::ViewportId::ROOT,
            user_data: egui::UserData::new(super::anim_ui::PlayblastShot(shot)),
            image: image.clone(),
        }];
        let _ = draw(a, ctx, SIZE, events);
    }
    assert!(!a.playblasting(), "{}", a.status);
}

fn assert_all_red(dir: &Path) {
    let files: Vec<_> = std::fs::read_dir(dir.join("Shot_frames"))
        .unwrap()
        .map(|f| f.unwrap().path())
        .collect();
    assert_eq!(files.len(), 2);
    for file in files {
        let picture = image::open(&file).unwrap().to_rgb8();
        let (w, h) = picture.dimensions();
        // Near the corners, but in from where scaling blends the edge.
        let (dx, dy) = (w / 20, h / 20);
        for (x, y) in [(dx, dy), (w / 2, h / 2), (w - dx, h - dy)] {
            assert_eq!(picture.get_pixel(x, y).0, [255, 0, 0], "{x}, {y}");
        }
    }
}

#[test]
fn a_playblast_records_the_3d_view_beside_an_active_uv_view() {
    let ctx = Context::default();
    for (name, more) in [("uv", ""), ("uv-camera", "camera:render")] {
        let (mut a, model) = beside(&ctx, "UV View");
        let (active, through) = (a.active_view, a.cameras[&model].through);
        let dir = folder(name);
        playblast(&mut a, &ctx, &dir, more);
        assert!(a.playblasting(), "{}", a.status);
        assert_eq!(a.active_view, active, "the active view stays");
        assert_eq!(a.cameras[&model].through, !more.is_empty());
        record(&mut a, &ctx, model);
        assert_all_red(&dir);
        assert_eq!(a.active_view, active);
        assert_eq!(a.cameras[&model].through, through, "its camera is back");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn a_playblast_keeps_to_its_view_when_another_is_activated() {
    let ctx = Context::default();
    let (mut a, model) = beside(&ctx, "UV View");
    let other = a.active_view;
    a.activate_view(model);
    frame(&mut a, &ctx);
    let dir = folder("keeps");
    playblast(&mut a, &ctx, &dir, "camera:render");
    assert!(a.camera.through, "{}", a.status);
    a.activate_view(other);
    record(&mut a, &ctx, model);
    assert_all_red(&dir);
    assert_eq!(a.active_view, other);
    assert!(!a.cameras[&model].through, "its camera is back");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_playblast_without_a_3d_view_says_so_and_writes_nothing() {
    let ctx = Context::default();
    for kind in ["UV View", "Empty"] {
        let mut a = box_app();
        a.execute("item.add camera");
        frame(&mut a, &ctx);
        a.execute(&format!("operandi.panel.kind {{{kind}}}"));
        // At once, before the new panel has been drawn, and after.
        for more in ["camera:render", "alpha:true"] {
            let dir = folder("none");
            playblast(&mut a, &ctx, &dir, more);
            assert!(a.status.contains("needs a 3D view"), "{}", a.status);
            assert!(!a.playblasting());
            assert!(!dir.exists());
        }
    }
}

#[test]
fn a_playblast_stops_when_its_view_goes_away() {
    let ctx = Context::default();
    let (mut a, model) = beside(&ctx, "UV View");
    let restore = a.editor.scene.time.current;
    let dir = folder("gone");
    playblast(&mut a, &ctx, &dir, "");
    assert!(a.playblasting(), "{}", a.status);
    a.close_view(model);
    frame(&mut a, &ctx);
    frame(&mut a, &ctx);
    assert!(!a.playblasting());
    assert!(a.status.contains("no longer on screen"), "{}", a.status);
    assert_eq!(a.editor.scene.time.current, restore);
    let _ = std::fs::remove_dir_all(&dir);
}
