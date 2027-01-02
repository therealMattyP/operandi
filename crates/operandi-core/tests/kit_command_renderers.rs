//! Renderers that run a command of their kit (`[[renderer]]` with
//! `command`; docs/guide/src/kits/renderers.md, "Render with a command"):
//! the manifest's checks, the scene kept for a frame, and how a frame ends.
use operandi_core::kit_folder::{self, KitState};
use operandi_core::kit_manifest::KitManifest;
use operandi_core::kit_render::{self, HelperLine, KitRenderer, SettingValue};
use operandi_core::kits::kit_render_job::{
    self, FrameScene, JobFile, OUTPUT_FOLDER, REPORT_FILE, frozen_scene,
};
use operandi_core::render_snapshot::Snapshot;
use operandi_core::{Command, Editor, Mesh};
use std::cell::Cell;
use std::path::{Path, PathBuf};

const KIT: &str = "[kit]\nid = \"moon\"\nname = \"Moon\"\nversion = \"1.0.0\"\napi_version = 3\nlicence = \"MIT\"\n\n[python]\n\n[[python.command]]\nname = \"frame\"\nlabel = \"Frame\"\nargs = [\"job\"]\n\n";
const RENDERER: &str = "[[renderer]]\nname = \"fast\"\nlabel = \"Fast\"\ncommand = \"frame\"\n";

fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("operandi-byjob-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The renderer a kit with `more` in its `[[renderer]]` gets.
fn renderer(tag: &str, more: &str) -> KitRenderer {
    let root = folder(tag);
    let kit = root.join("Kits/moon");
    std::fs::create_dir_all(kit.join("python/moon")).unwrap();
    std::fs::write(kit.join("kit.toml"), format!("{KIT}{RENDERER}{more}")).unwrap();
    std::fs::write(kit.join("python/moon/__init__.py"), "").unwrap();
    let mut state = KitState::default();
    state.enabled.insert("moon".into());
    let found = kit_folder::discover(&root.join("Kits"));
    let mut report = kit_render::load(&found, &state, &root.join("caches"));
    assert!(report.problems.is_empty(), "{:?}", report.problems);
    let _ = std::fs::remove_dir_all(&root);
    report.renderers.remove(0)
}

fn refused(kit: &str, renderer: &str) -> String {
    KitManifest::parse(&format!("{kit}{renderer}")).unwrap_err()
}

#[test]
fn a_command_stands_in_for_the_helper() {
    let r = renderer(
        "manifest",
        "snapshot = \"none\"\n[[renderer.setting]]\nkey = \"size\"\nlabel = \"Size\"\ntype = \"int\"\ndefault = 3\nmin = 1\n",
    );
    assert_eq!(r.command.as_deref(), Some("frame"));
    assert!(r.runnable() && !r.reads_snapshot);
    assert_eq!(r.settings.len(), 1);
    assert_eq!(r.settings[0].default, SettingValue::Int(3));
    let plain = renderer("reads", "");
    assert!(plain.reads_snapshot && !plain.ignores("samples"));
    assert!(renderer("ignores", "ignores = [\"samples\"]\n").ignores("samples"));
    let row = "transparent_background";
    assert!(!plain.uses(row));
    assert!(renderer("uses", "uses = [\"transparent_background\"]\n").uses(row));
    assert!(renderer("shadow", "uses = [\"shadow_color\"]\n").uses("shadow_color"));
    let r = renderer(
        "button",
        "[[renderer.button]]\nlabel = \"Undo\"\ncommand = \"undo\"\nenabled_by = \"gone\"\n",
    );
    assert_eq!(r.buttons[0].command, "undo");
    assert_eq!(r.buttons[0].enabled_by, None);
    let button = |lines: &str| refused(KIT, &format!("{RENDERER}[[renderer.button]]\n{lines}"));
    let why = button("label = \"Go\"\ncommand = \"moon.gone\"\n");
    assert!(why.contains("Renderer \"fast\", button \"Go\""), "{why}");
    let why = button("label = \"\"\ncommand = \"undo\"\n");
    assert!(why.contains("needs a label"), "{why}");
}

#[test]
fn a_manifest_that_cant_render_says_why() {
    let says = |text: String, part: &str| assert!(text.contains(part), "{text}");
    let bare = "[[renderer]]\nname = \"fast\"\nlabel = \"Fast\"\n";
    says(refused(KIT, bare), "names no helper and no command");
    let helper = "[renderer.helper]\nany = \"run.sh\"\n";
    says(
        refused(KIT, &format!("{RENDERER}{helper}")),
        "give a helper or a command, not both",
    );
    for flag in ["live = true", "discover = true"] {
        says(
            refused(KIT, &format!("{RENDERER}{flag}\n")),
            "need a helper, not a command",
        );
    }
    says(
        refused(KIT, &format!("{bare}snapshot = \"none\"\n{helper}")),
        "only a renderer with a command can say snapshot = \"none\"",
    );
    says(
        refused(KIT, &RENDERER.replace("\"frame\"", "\"gone\"")),
        "must be one of this kit's [[python.command]]s",
    );
    says(
        refused(&KIT.replace("[\"job\"]", "[]"), RENDERER),
        "needs \"job\" in its args",
    );
    says(
        refused(KIT, &format!("{RENDERER}ignores = [\"weather\"]\n")),
        "ignores can't hold \"weather\"; it takes samples",
    );
    says(
        refused(KIT, &format!("{RENDERER}uses = [\"weather\"]\n")),
        "uses can't hold \"weather\"; it takes shadow_color, transparent_background",
    );
    let setting =
        "[[renderer.setting]]\nkey = \"a\"\nlabel = \"A\"\ntype = \"bool\"\ndefault = true\n";
    says(
        refused(KIT, &format!("{RENDERER}{setting}{setting}")),
        "two settings have the key \"a\"",
    );
    says(
        refused(
            KIT,
            &format!("{RENDERER}{}", setting.replace("true", "\"no\"")),
        ),
        "setting 1 \"a\" needs a key",
    );
}

fn line(e: &mut Editor, text: &str) {
    operandi_core::command_line::run_line(e, text)
        .expect("a command")
        .unwrap();
}

/// A new box, and its id.
fn add_box(e: &mut Editor) -> u64 {
    line(e, "mesh.new");
    let id = e.scene.selection.item.unwrap();
    e.scene.item_mut(id).unwrap().mesh = Mesh::box_mesh(glam::DVec3::ZERO, glam::DVec3::ONE, 0)
        .unwrap()
        .into();
    id
}

fn editor_with_box() -> (Editor, u64) {
    let mut e = Editor::default();
    let id = add_box(&mut e);
    (e, id)
}

fn snapshot(e: &mut Editor, args: serde_json::Value) -> Result<serde_json::Value, String> {
    let args = args.as_object().unwrap().clone();
    operandi_core::command_registry::scene_snapshot::answer(e, "operandi.scene.snapshot", &args)
        .unwrap()
        .map(|t| serde_json::from_str(&t).unwrap())
}

#[test]
fn a_frame_keeps_the_scene_it_started_with() {
    let r = renderer("frozen", "");
    let (mut e, id) = editor_with_box();
    e.dispatch(Command::NewCamera).unwrap();
    let camera = e.scene.selection.item.unwrap();
    let kept = FrameScene::new(&r, &e.scene, Some(camera), None);
    let job = kept.frozen.id().to_owned();
    // Edits, a time change and even an empty scene come too late.
    e.scene.item_mut(id).unwrap().name = "Later".into();
    e.scene.time.current = operandi_core::time_tick::Tick::from_seconds(3.0);
    let whole = snapshot(
        &mut e,
        serde_json::json!({"job": job.clone(), "geometry": "all"}),
    )
    .unwrap();
    assert_ne!(whole["meshes"][0]["name"], "Later");
    assert_eq!(whole["meshes"][0]["points"].as_array().unwrap().len(), 8);
    assert_eq!(whole["time"]["current"], 0.0);
    e.scene = operandi_core::Scene::default();
    let whole = snapshot(&mut e, serde_json::json!({"job": job.clone()})).unwrap();
    assert_eq!(whole["meshes"].as_array().unwrap().len(), 1);
    assert_eq!(frozen_scene(&job).unwrap().render_camera, Some(camera));
    // It goes with the frame.
    drop(kept);
    let gone = snapshot(&mut e, serde_json::json!({"job": job})).unwrap_err();
    assert!(gone.contains("no render"), "{gone}");
}

#[test]
fn render_selected_keeps_only_its_meshes_visible() {
    let r = renderer("only", "");
    let (mut e, first) = editor_with_box();
    let second = add_box(&mut e);
    e.scene.item_mut(second).unwrap().visible = false;
    let only = [second].into_iter().collect();
    let kept = FrameScene::new(&r, &e.scene, None, Some(&only));
    let scene = frozen_scene(kept.frozen.id()).unwrap();
    assert!(!scene.item(first).unwrap().visible);
    assert!(scene.item(second).unwrap().visible);
}

#[test]
fn the_job_file_has_every_setting_changed_or_not() {
    let r = renderer(
        "job",
        "snapshot = \"none\"\n[[renderer.setting]]\nkey = \"size\"\nlabel = \"Size\"\ntype = \"int\"\ndefault = 3\n[[renderer.setting]]\nkey = \"fog\"\nlabel = \"Fog\"\ntype = \"bool\"\ndefault = false\n",
    );
    let (mut e, _) = editor_with_box();
    let changed = [("size".to_owned(), SettingValue::Int(9))].into();
    e.scene
        .render
        .renderer_settings
        .insert(r.id.clone(), changed);
    let from = FrameScene::new(&r, &e.scene, None, None);
    let dir = folder("jobfile");
    let snapshot = Snapshot::default();
    JobFile::new(&r, &from, &snapshot, &dir)
        .write(&dir)
        .unwrap();
    let text = std::fs::read_to_string(dir.join("job.json")).unwrap();
    let job: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        job["settings"],
        serde_json::json!({"size": 9, "fog": false})
    );
    assert_eq!(job["renderer"], "fast");
    assert!(job["scene"].is_null(), "{job}");
    assert!(dir.join(OUTPUT_FOLDER).is_dir());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Runs a frame whose kit does `act` when asked.
fn frame(
    tag: &str,
    more: &str,
    cancel: bool,
    act: &dyn Fn(&Path),
) -> (Result<kit_render::FrameRun, String>, Vec<HelperLine>) {
    let r = renderer(&format!("run-{tag}"), more);
    let dir = folder(tag);
    std::fs::create_dir_all(dir.join(OUTPUT_FOLDER)).unwrap();
    let asked = Cell::new(0);
    let mut lines = Vec::new();
    let run = kit_render_job::run_frame(
        &r,
        &dir,
        &["combined".into()],
        &|folder| {
            asked.set(asked.get() + 1);
            act(folder);
        },
        &|| cancel,
        &mut |l| lines.push(l.clone()),
    );
    assert_eq!(asked.get(), 1, "the kit is asked once");
    let _ = std::fs::remove_dir_all(&dir);
    (run, lines)
}

fn report(folder: &Path, text: &str) {
    std::fs::write(folder.join(REPORT_FILE), text).unwrap();
}

fn picture(folder: &Path) {
    let to = folder.join(OUTPUT_FOLDER).join("combined.exr");
    std::fs::write(to, b"a picture").unwrap();
}

#[test]
fn a_frame_ends_when_the_kit_says_so() {
    let (run, lines) = frame("done", "", false, &|f| {
        picture(f);
        report(f, "progress: 0.5\nnote: hello\nsomething else\ndone: \n");
    });
    assert_eq!(run.unwrap().notes, ["hello"]);
    assert_eq!(lines.len(), 2);
    let (run, _) = frame("failed", "", false, &|f| {
        report(f, "failed: no licence\n");
    });
    assert_eq!(run.unwrap_err(), "Fast: no licence");
    let (run, _) = frame("refused", "", false, &|f| {
        kit_render_job::fail(f, "two\nlines");
    });
    assert_eq!(run.unwrap_err(), "Fast: two lines");
    let (run, _) = frame("empty", "", false, &|f| report(f, "done:\n"));
    assert!(run.unwrap_err().contains("wrote no combined picture"));
}

#[test]
fn a_silent_kit_never_holds_the_render_forever() {
    let (run, _) = frame("late", "timeout_seconds = 1\n", false, &|_| ());
    assert!(run.unwrap_err().contains("took longer than 1 s"));
    let grace = "cancel_grace_seconds = 0\n";
    let (run, _) = frame("cancelled", grace, true, &|_| ());
    assert!(run.unwrap_err().contains("cancelled before anything"));
    // What was drawn by then is kept.
    let (run, _) = frame("kept", grace, true, &picture);
    assert!(run.unwrap().cancelled);
}

#[test]
fn a_renderer_can_be_named_to_set_its_settings() {
    // Old values a kit kept elsewhere go in before anyone picks it.
    let _turn = crate::kit_renderers::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    kit_render::set_kit_renderers(vec![renderer(
        "named",
        "[[renderer.setting]]\nkey = \"size\"\nlabel = \"Size\"\ntype = \"int\"\ndefault = 3\n",
    )]);
    let mut e = Editor::default();
    line(
        &mut e,
        "operandi.render.rendererSetting renderer:moon.fast key:size value:7",
    );
    assert_eq!(e.scene.render.renderer, "cycles");
    let kept = &e.scene.render.renderer_settings["moon.fast"]["size"];
    assert_eq!(*kept, SettingValue::Int(7));
    kit_render::set_kit_renderers(Vec::new());
}
