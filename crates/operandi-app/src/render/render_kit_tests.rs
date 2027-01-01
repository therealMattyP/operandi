//! Renderer kits slice A in the app: the Renderer choice's command, and a
//! render through a kit's helper (a shell script standing in for one).
use crate::Operandi;
#[cfg(unix)]
use crate::render_ui::RenderOverrides;
use crate::tests::{box_app, draw};
use eframe::egui::{self, Vec2};
#[cfg(unix)]
use operandi_core::kit_render;
#[cfg(unix)]
use operandi_core::kit_render::KitRenderer;
#[cfg(unix)]
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::time::Duration;

/// The kit renderer table is one per process: tests that fill it take
/// turns.
pub(crate) static TABLE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Reading the Kits folder replaces the kit tables of the whole process, so
/// the kit of a test running beside this one would vanish. Fails the test
/// that does so while nobody holds [`TABLE`].
pub(crate) fn check_turn() {
    let held = matches!(TABLE.try_lock(), Err(std::sync::TryLockError::WouldBlock));
    assert!(
        held,
        "a test that installs, turns on or reloads kits holds render_kit_tests::TABLE meanwhile"
    );
}

#[cfg(unix)]
fn folder(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("operandi-render-kit-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A kit renderer whose helper copies `picture` (an 8 × 6 PNG with a red
/// left half) to combined.png, reporting as it goes.
#[cfg(unix)]
fn stand_in(dir: &Path) -> KitRenderer {
    let kit = dir.join("kit");
    std::fs::create_dir_all(&kit).unwrap();
    let mut img = image::RgbaImage::new(8, 6);
    for (x, _, p) in img.enumerate_pixels_mut() {
        *p = if x < 4 {
            image::Rgba([255, 0, 0, 255])
        } else {
            image::Rgba([0, 0, 255, 128])
        };
    }
    img.save(kit.join("picture.png")).unwrap();
    let helper = kit.join("render.sh");
    std::fs::write(
        &helper,
        "#!/bin/sh\n[ -f \"$2/scene.json\" ] || exit 4\necho 'status: Tracing'\necho 'progress: 0.5'\necho \"note: Hello from the kit, previews=$OPERANDI_RENDER_PREVIEWS\"\ncp \"$OPERANDI_KIT_DIR/picture.png\" \"$3/combined.png\"\n",
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    KitRenderer {
        id: "standin.r".into(),
        name: "r".into(),
        settings: Vec::new(),
        unavailable: None,
        kit_id: "standin".into(),
        kit_name: "Stand-in".into(),
        kit_dir: kit,
        label: "Stand-in".into(),
        outputs: vec!["combined".into(), "depth".into()],
        command: None,
        live_command: None,
        ignores: Vec::new(),
        uses: Vec::new(),
        reads_snapshot: true,
        helper: Some(helper),
        timeout: Duration::from_secs(60),
        cancel_grace: Duration::from_secs(2),
        cache_dir: dir.join("cache"),
        env: Vec::new(),
        live: false,
        renderer_displacement: false,
        buttons: Vec::new(),
    }
}

fn app() -> (Operandi, egui::Context) {
    let mut a = box_app();
    a.camera.view = crate::camera::View::Perspective;
    let ctx = egui::Context::default();
    for _ in 0..2 {
        draw(&mut a, &ctx, Vec2::new(800., 600.), vec![]);
    }
    (a, ctx)
}

#[cfg(unix)]
fn wait(a: &mut Operandi, ctx: &egui::Context) {
    for _ in 0..12_000 {
        if !a.render.busy() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
        a.poll_render(ctx);
    }
    panic!("render never finished");
}

#[test]
fn the_renderer_command_sets_queries_and_undoes() {
    let (mut a, _) = app();
    a.execute("operandi.render.renderer name:moon.moonray");
    assert_eq!(a.editor.scene.render.renderer, "moon.moonray");
    a.execute("operandi.render.renderer name:?");
    assert!(a.status.contains("moon.moonray"), "{}", a.status);
    a.execute("app.undo");
    assert_eq!(a.editor.scene.render.renderer, "cycles");
}

#[cfg(unix)]
#[test]
fn a_kit_renderer_renders_through_its_helper_like_an_mcp_render() {
    let _turn = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder("ok");
    let renderer = stand_in(&dir);
    let (mut a, ctx) = app();
    a.render.set_renderer(
        |_, _, _, _| Err("Cycles must not run for a kit renderer".into()),
        dir.join("renders"),
    );
    a.execute("operandi.render.renderer name:standin.r");
    kit_render::set_kit_renderers(vec![renderer]);
    // What an MCP `render` call sets: a size and a file to write.
    let out = dir.join("out.png");
    a.render.overrides = Some(RenderOverrides {
        size: Some([8, 6]),
        path: Some(out.clone()),
        ..Default::default()
    });
    a.begin_render(1.0, false);
    assert!(a.render.busy(), "{}", a.status);
    assert!(a.status.contains("Rendering with Stand-in"), "{}", a.status);
    wait(&mut a, &ctx);
    kit_render::set_kit_renderers(Vec::new());
    assert!(a.status.contains("Hello from the kit"), "{}", a.status);
    let p = a.render.picture.as_ref().expect("a picture");
    assert_eq!((p.width, p.height), (8, 6));
    // Left half red, right half the blue at half coverage (sRGB decoded).
    assert!(p.rgba[0] > 0.9 && p.rgba[2] < 0.1);
    let right = 7 * 4;
    assert!(p.rgba[right + 2] > 0.1 && (p.rgba[right + 3] - 0.5).abs() < 0.01);
    assert!(out.is_file(), "saved through the usual path");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn only_interactive_renders_request_intermediate_pictures() {
    let _turn = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder("previews");
    let renderer = stand_in(&dir);
    let (mut a, ctx) = app();
    a.render.set_renderer(
        |_, _, _, _| Err("Cycles must not run for a kit renderer".into()),
        dir.join("renders"),
    );
    a.execute("operandi.render.renderer name:standin.r");
    let (w, h, _) = a.render_frame(1.0).unwrap();
    image::RgbaImage::new(w, h)
        .save(renderer.kit_dir.join("picture.png"))
        .unwrap();
    kit_render::set_kit_renderers(vec![renderer]);
    // F9, a frame with an output path (as in a range), then F9 again.
    let frame = RenderOverrides {
        path: Some(dir.join("frame.png")),
        ..Default::default()
    };
    for (overrides, note) in [
        (None, "previews=1"),
        (Some(frame), "previews=0"),
        (None, "previews=1"),
    ] {
        a.render.overrides = overrides;
        a.begin_render(1.0, false);
        assert!(a.render.busy(), "{}", a.status);
        wait(&mut a, &ctx);
        assert!(a.status.contains(note), "{}", a.status);
    }
    kit_render::set_kit_renderers(Vec::new());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_missing_renderer_refuses_to_render() {
    let (mut a, _) = app();
    a.execute("operandi.render.renderer name:gone.away");
    a.begin_render(1.0, false);
    assert!(!a.render.busy());
    assert!(
        a.status
            .contains("renders with gone.away, from a kit that isn't installed"),
        "{}",
        a.status
    );
    assert!(
        crate::preview_ui::preview_kit_note(&a.editor.scene)
            .unwrap()
            .starts_with("Preview uses Cycles; gone.away previews")
    );
}
