//! The Preview window drawn by a kit's `live_command` (preview_kit.rs,
//! operandi_core::kits::kit_live_command), with the example kit
//! `dot_render` and its real Python: the picture follows settings and
//! edits, Pause holds it, and a kit that fails says why.
use crate::kits::kit_tutorial_tests::{
    KitApp, app_with_kit, kit_table_and_python_turns, run_python, temp,
};
use crate::render::preview::Status;
use crate::tests::draw;
use crate::*;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub(super) const WAIT: Duration = Duration::from_secs(60);

pub(super) fn example() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/kits/dot_render")
}

/// The example kit with its live command replaced by `code`.
pub(super) fn kit_with(tag: &str, code: &str) -> PathBuf {
    let kit = temp(&format!("{tag}-kit"));
    std::fs::create_dir_all(kit.join("python/dot_render")).unwrap();
    std::fs::copy(example().join("kit.toml"), kit.join("kit.toml")).unwrap();
    std::fs::write(
        kit.join("python/dot_render/__init__.py"),
        format!("import operandi, os, threading\ndef renderFrame(job): pass\n{code}"),
    )
    .unwrap();
    kit
}

/// The app with a box in view and its Preview open on the kit in `kit`.
fn app(tag: &str, kit: &Path) -> (KitApp, Context) {
    let mut a = app_with_kit("dot_render", tag, kit);
    let ctx = show_preview(&mut a);
    (a, ctx)
}

/// A box in view and the Preview open on it, drawn by the kit that is on.
fn show_preview(a: &mut Operandi) -> Context {
    operandi_python::kit_jobs::own_posts("dot_render");
    a.execute("mesh.new");
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0)
            .unwrap()
            .into();
    a.camera.view = crate::camera::View::Perspective;
    a.execute("operandi.render.renderer name:dot_render.dots");
    let ctx = Context::default();
    for _ in 0..2 {
        draw(a, &ctx, Vec2::new(800., 600.), vec![]);
    }
    a.open_preview();
    a.preview_status_click();
    ctx
}

/// The app's frames until `done`.
fn until(a: &mut Operandi, ctx: &Context, what: &str, done: impl Fn(&Operandi) -> bool) {
    let end = Instant::now() + WAIT;
    while !done(a) {
        assert!(
            Instant::now() < end,
            "timed out waiting for {what}: {:?}, error {:?}",
            a.preview.status(),
            a.preview.error
        );
        a.python_frame(ctx);
        a.poll_preview(ctx);
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn finished(a: &Operandi) -> bool {
    a.preview.status() == Status::Finished
}

#[test]
fn the_preview_follows_settings_and_edits() {
    let _turns = kit_table_and_python_turns();
    let (mut a, ctx) = app("livecmd-ok", &example());
    assert_eq!(a.preview.kit_label(), Some("Dots"));
    until(&mut a, &ctx, "the picture", finished);
    let small = a.preview.lit_pixels();
    assert!((9..=8 * 9).contains(&small), "eight dots of 3 x 3: {small}");
    a.execute("operandi.render.rendererSetting key:size value:9");
    until(&mut a, &ctx, "bigger dots", |a| {
        finished(a) && a.preview.lit_pixels() > small * 4
    });
    let one_box = a.preview.lit_pixels();
    a.execute("mesh.new");
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::Mesh::box_mesh(DVec3::new(0.3, 0.2, 0.1), DVec3::ONE * 0.5, 0)
            .unwrap()
            .into();
    until(&mut a, &ctx, "the second box", |a| {
        finished(a) && a.preview.lit_pixels() > one_box
    });
    assert!(a.preview.error.is_none());
    a.close_preview();
    assert!(a.preview.kit_label().is_none(), "closing ends the session");
}

#[test]
fn a_picture_file_shows_and_pause_reaches_the_kit() {
    let _turns = kit_table_and_python_turns();
    let folder = temp("livecmd-file-picture");
    let white = folder.join("white.png");
    let pixel = image::RgbaImage::from_pixel(1, 1, image::Rgba([255; 4]));
    pixel.save(&white).unwrap();
    let code = format!(
        r#"
def drawLive(session):
    live = operandi.live_session(session)
    def follow():
        while not live.ended:
            for o in live.orders(wait=0.1):
                if o["cmd"] in ("pause", "resume"):
                    with open(os.path.join({log:?}, o["cmd"]), "w"): pass
            if live.scene and live.view:
                name = os.path.join(live.folder, "white.png")
                with open({white:?}, "rb") as f, open(name + ".tmp", "wb") as t:
                    t.write(f.read())
                os.replace(name + ".tmp", name)
                live.show_file("white.png", finished=True)
    threading.Thread(target=follow, daemon=True).start()
"#,
        log = folder.to_str().unwrap(),
        white = white.to_str().unwrap(),
    );
    let (mut a, ctx) = app("livecmd-file", &kit_with("livecmd-file", &code));
    until(&mut a, &ctx, "the picture", finished);
    assert_eq!(a.preview.lit_pixels(), 1);
    // Finished: the button starts again, then holds.
    a.preview_status_click();
    until(&mut a, &ctx, "the kit's turn", |a| {
        a.preview.kit_scene_sent()
    });
    if a.preview.status() == Status::Rendering {
        a.preview_status_click();
        until(&mut a, &ctx, "the pause", |_| folder.join("pause").exists());
        a.preview_status_click();
        until(&mut a, &ctx, "the resume", |_| {
            folder.join("resume").exists()
        });
    }
    a.close_preview();
}

#[test]
fn a_kit_that_fails_or_is_turned_off_says_why() {
    let _turns = kit_table_and_python_turns();
    let raises =
        "def drawLive(session):\n    raise operandi.CommandError(\"Dots is out of ink\")\n";
    let (mut a, ctx) = app("livecmd-raise", &kit_with("livecmd-raise", raises));
    until(&mut a, &ctx, "the error", |a| a.preview.error.is_some());
    assert_eq!(a.preview.error.as_deref(), Some("Dots: Dots is out of ink"));
    drop(a);
    // One that starts and then never says anything.
    let quiet = "def drawLive(session): pass\n";
    let (mut a, ctx) = app("livecmd-off", &kit_with("livecmd-off", quiet));
    // Its command is asked for, then runs.
    a.python_frame(&ctx);
    run_python(&mut a);
    assert!(a.preview.error.is_none());
    a.execute("operandi.kit.disable id:dot_render");
    until(&mut a, &ctx, "the end", |a| a.preview.error.is_some());
    assert_eq!(
        a.preview.error.as_deref(),
        Some("Dots: its kit was turned off or reloaded")
    );
}

/// Python runs one script at a time. A kit's job that finds it busy waits:
/// thrown away, the live session it starts or reads the scene for would
/// wait for it for ever, and say nothing.
#[test]
fn a_kit_waits_while_python_runs_something_else() {
    let _turns = kit_table_and_python_turns();
    let mut a = app_with_kit("dot_render", "livecmd-busy", &example());
    let busy = || {
        let sleep = operandi_python::Source::console("import time; time.sleep(0.5)");
        operandi_python::Script::start(sleep).unwrap()
    };
    let _script = busy();
    let ctx = show_preview(&mut a);
    until(&mut a, &ctx, "the picture", finished);
    let _script = busy();
    a.execute("operandi.render.rendererSetting key:size value:9");
    let small = a.preview.lit_pixels();
    until(&mut a, &ctx, "bigger dots", |a| {
        finished(a) && a.preview.lit_pixels() > small * 4
    });
}
