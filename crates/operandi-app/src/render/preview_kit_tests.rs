//! The Preview window with a kit's live renderer (RP-Q13): it draws with
//! the Render item's renderer through one live session, pauses and resumes
//! it, sends edits as they come, and goes back to Cycles for a renderer
//! that can't draw live. The renderer is a Python stand-in; the real
//! helper's live test is in operandi-cycles (`live_hydra_tests`).
use crate::Operandi;
#[cfg(unix)]
use crate::render::preview::Status;
use crate::render_kit_tests::TABLE;
use crate::tests::{box_app, draw};
use eframe::egui::{self, Vec2};
use operandi_core::kit_render::{self, KitRenderer};
use std::path::{Path, PathBuf};
use std::time::Duration;
#[cfg(unix)]
use std::time::Instant;

/// A live helper that logs every command and, unless paused, draws one
/// finished picture (sRGB 188, about half linear) for the newest view and
/// scene whenever either changes.
const STAND_IN: &str = r#"#!/usr/bin/env python3
import json, os, struct, sys
folder = sys.argv[-1]
log = open(os.path.join(folder, "commands.log"), "a")
path = os.path.join(folder, "frames-1.bin")
cap = 4096 * 8
with open(path, "wb") as f:
    head = bytearray(4096 + cap * 2)
    head[0:8] = b"OPHYLIV1"
    struct.pack_into("<IIQ", head, 8, 1, 2, cap)
    for k in range(2):
        struct.pack_into("<Q", head, 32 + 64 * k + 32, 4096 + cap * k)
    f.write(head)
print("frames: " + path, flush=True)
seq, slot, view, scene, paused = 0, 1, None, 0, False
def draw():
    global seq, slot
    if view is None or scene == 0 or paused:
        return
    w, h = min(view["width"], 64), min(view["height"], 64)
    slot = 1 - slot
    seq += 2
    with open(path, "r+b") as f:
        at = 32 + 64 * slot
        f.seek(4096 + cap * slot)
        f.write(bytes([188, 188, 188, 255]) * (w * h))
        f.write(struct.pack("<f", 3.5) * (w * h))
        f.seek(at)
        f.write(struct.pack("<QIIQQ", seq, w, h, view["seq"], scene))
        f.seek(at + 40)
        f.write(struct.pack("<I", 1))
    print("frame: %d %d" % (slot, seq), flush=True)
for line in sys.stdin:
    c = json.loads(line)
    log.write(c["cmd"] + "\n")
    log.flush()
    if c["cmd"] == "quit":
        break
    if c["cmd"] in ("scene", "update"):
        scene = c["seq"]
        print("applied: %d" % c["seq"], flush=True)
    elif c["cmd"] == "view":
        view = c
    elif c["cmd"] in ("pause", "resume"):
        paused = c["cmd"] == "pause"
    draw()
"#;

pub(super) fn folder(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("operandi-preview-kit-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(unix)]
pub(super) fn has_python() -> bool {
    let found = std::process::Command::new("python3")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !found {
        eprintln!("skipped: no python3 for the stand-in helper");
    }
    found
}

/// A Hydra-like renderer whose helper is the stand-in.
pub(super) fn live_renderer(dir: &Path, live: bool) -> KitRenderer {
    let helper = dir.join("helper.py");
    std::fs::write(&helper, STAND_IN).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    KitRenderer {
        id: "hydra.storm".into(),
        name: "storm".into(),
        settings: Vec::new(),
        unavailable: None,
        kit_id: "hydra".into(),
        kit_name: "Hydra".into(),
        kit_dir: dir.to_path_buf(),
        label: "Storm (Hydra)".into(),
        outputs: vec!["combined".into()],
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
        live,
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

/// Polls the Preview until `done`. Other tests' apps reload the (empty)
/// kit folder meanwhile, so `table` goes back before each poll.
#[cfg(unix)]
fn poll_until(
    a: &mut Operandi,
    ctx: &egui::Context,
    table: &[KitRenderer],
    what: &str,
    done: impl Fn(&Operandi) -> bool,
) {
    let end = Instant::now() + Duration::from_secs(20);
    while !done(a) {
        kit_render::set_kit_renderers(table.to_vec());
        assert!(
            Instant::now() < end,
            "timed out waiting for {what}: {:?}, error {:?}",
            a.preview.status(),
            a.preview.error
        );
        a.poll_preview(ctx);
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The commands the helper got, in order.
#[cfg(unix)]
fn commands(a: &Operandi) -> Vec<String> {
    let folder = a.preview.kit_folder().expect("a live session");
    std::fs::read_to_string(folder.join("commands.log"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

#[cfg(unix)]
#[test]
fn the_preview_draws_with_a_live_kit_renderer_and_pauses_it() {
    if !has_python() {
        return;
    }
    let _turn = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder("live");
    let table = vec![live_renderer(&dir, true)];
    let (mut a, ctx) = app();
    kit_render::set_kit_renderers(table.clone());
    a.execute("operandi.render.renderer name:hydra.storm");
    assert!(
        crate::preview_ui::preview_kit_note(&a.editor.scene).is_none(),
        "no 'Preview uses Cycles' note for a live renderer"
    );
    a.open_preview();
    a.preview_status_click();
    assert_eq!(a.preview.kit_label(), Some("Storm (Hydra)"));
    poll_until(&mut a, &ctx, &table, "the finished picture", |a| {
        a.preview.status() == Status::Finished
    });
    let px = a.preview.first_pixel().expect("a picture");
    assert!((px[0] - 0.5).abs() < 0.01, "linear from sRGB: {px:?}");
    assert!(!a.preview.busy(), "no Cycles render runs beside it");
    // Finished: the Status button starts a new session.
    let first = a.preview.kit_folder();
    a.preview_status_click();
    assert_eq!(a.preview.status(), Status::Rendering);
    assert_ne!(a.preview.kit_folder(), first, "a fresh session");
    // Pause holds the helper; Resume carries on with the same session.
    // The snapshot builder holds the session while it sends the scene,
    // and a pause and resume that both wait behind it go out as just the
    // resume (the newest counts). Wait for the builder, without polling
    // (a poll could finish the picture and turn Pause into Restart), so
    // the pause is sent at once.
    let second = a.preview.kit_folder();
    let end = Instant::now() + Duration::from_secs(20);
    while !a.preview.kit_scene_sent() {
        assert!(
            Instant::now() < end,
            "timed out waiting for the scene to go"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    a.preview_status_click();
    assert_eq!(a.preview.status(), Status::Paused);
    a.preview_status_click();
    assert_eq!(a.preview.kit_folder(), second);
    poll_until(&mut a, &ctx, &table, "the picture after resuming", |a| {
        a.preview.status() == Status::Finished
    });
    // An edit goes to the same helper as only what changed.
    a.editor.scene.items[0].transform.translation.x += 0.5;
    poll_until(&mut a, &ctx, &table, "the edit to arrive", |a| {
        commands(a).iter().any(|c| c == "update")
    });
    // The protocol fixes no order between the camera and the scene (the
    // camera waits while the builder sends the scene, the UI never does),
    // so only what it does fix is checked: the whole scene comes before
    // any update, and the pause before the resume.
    let cmds = commands(&a);
    let at = |cmd: &str| cmds.iter().position(|c| c == cmd);
    assert!(at("view").is_some(), "the camera went: {cmds:?}");
    assert!(at("scene") < at("update"), "scene, then updates: {cmds:?}");
    assert!(
        at("pause").is_some() && at("pause") < at("resume"),
        "pause, then resume: {cmds:?}"
    );
    assert_eq!(
        cmds.iter().filter(|c| *c == "scene").count(),
        1,
        "one whole scene, then updates: {cmds:?}"
    );
    a.close_preview();
    assert!(a.preview.kit_label().is_none(), "closing ends the session");
    kit_render::set_kit_renderers(Vec::new());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_renderer_that_cant_draw_live_leaves_the_preview_on_cycles() {
    let _turn = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder("not-live");
    let (mut a, _) = app();
    kit_render::set_kit_renderers(vec![live_renderer(&dir, false)]);
    a.execute("operandi.render.renderer name:hydra.storm");
    assert!(crate::render::preview_kit::live_renderer(&a.editor.scene).is_none());
    assert!(
        crate::preview_ui::preview_kit_note(&a.editor.scene)
            .unwrap()
            .starts_with("Preview uses Cycles")
    );
    kit_render::set_kit_renderers(Vec::new());
    let _ = std::fs::remove_dir_all(&dir);
}
