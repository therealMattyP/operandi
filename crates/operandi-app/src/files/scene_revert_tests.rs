//! File > Revert (scene_revert.rs): what it asks, what it puts back, and
//! what it leaves alone.
use super::scene_revert::COMMAND;
use crate::tests::{draw, key};
use crate::*;

fn app() -> Operandi {
    let mut a = Operandi::empty();
    a.initialize_new_document();
    a
}

/// A scene with one more mesh than a new one, saved as `name`.
fn saved(name: &str) -> (Operandi, PathBuf) {
    let mut a = app();
    a.run(Command::NewMesh);
    let dir = a.environment.paths().data_root().join("revert-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    assert!(a.save(path.clone()), "{}", a.status);
    (a, path)
}

fn meshes(a: &Operandi) -> usize {
    a.editor.scene.items.iter().filter(|i| i.is_mesh()).count()
}

/// Draws the question's first frame, then one with `pressed`.
fn answer(a: &mut Operandi, pressed: Key) {
    let ctx = Context::default();
    theme::install(&ctx);
    let size = vec2(1200., 800.);
    draw(a, &ctx, size, vec![]);
    draw(a, &ctx, size, vec![]);
    draw(a, &ctx, size, vec![key(pressed)]);
}

#[test]
fn a_scene_never_saved_has_nothing_to_revert_to() {
    let mut a = app();
    a.run(Command::NewMesh);
    let before = a.editor.scene.clone();
    let state = a.line_state(COMMAND).expect("a known command");
    assert!(state.unavailable.is_some_and(|w| w.contains("never saved")));
    a.execute(COMMAND);
    assert!(!a.has_modal());
    assert!(a.status.contains("never saved"), "{}", a.status);
    assert_eq!(a.editor.scene, before);
}

#[test]
fn ok_goes_back_to_the_file_in_the_same_tab() {
    let (mut a, path) = saved("ok.opscene");
    let file = std::fs::read(&path).unwrap();
    let on_disk = a.editor.scene.clone();
    // Another scene is open beside it, with changes of its own.
    a.request_file(FileAction::New);
    a.run(Command::NewMesh);
    let other = a.editor.scene.clone();
    assert!(a.switch_scene(0));

    a.run(Command::NewMesh);
    a.activate(Tool::Box);
    assert!(a.dirty() && a.scene_busy());
    let tab = a.scenes.active_tab().id;
    let revision = a.editor.revision;
    a.execute(COMMAND);
    assert!(a.scenes.confirm_revert && a.has_modal(), "it asks first");
    answer(&mut a, Key::Enter);

    assert!(!a.has_modal());
    assert_eq!(meshes(&a), 2);
    assert_eq!(a.editor.scene.items, on_disk.items);
    assert!(!a.dirty() && !a.dirty_exactly() && !a.scene_busy());
    assert!(a.editor.history.undo.is_empty() && a.editor.history.redo.is_empty());
    assert_eq!(a.path.as_deref(), Some(path.as_path()));
    assert_eq!((a.scenes.active_tab().id, a.scenes.tabs.len()), (tab, 2));
    assert!(a.editor.revision > revision, "views and renders draw again");
    assert_eq!(
        std::fs::read(&path).unwrap(),
        file,
        "the file isn't written"
    );
    // It is an ordinary open scene: it edits, undoes and saves.
    a.run(Command::NewMesh);
    assert!(a.dirty());
    a.run(Command::Undo);
    assert_eq!(meshes(&a), 2);
    a.save_current();
    assert!(!a.dirty(), "{}", a.status);

    assert!(a.switch_scene(1));
    assert_eq!(a.editor.scene, other);
    assert!(a.dirty());
}

#[test]
fn cancel_changes_nothing() {
    let (mut a, path) = saved("cancel.opscene");
    a.run(Command::NewMesh);
    let before = a.editor.scene.clone();
    let steps = a.editor.history.undo.len();
    a.execute(COMMAND);
    answer(&mut a, Key::Escape);
    assert!(!a.has_modal());
    assert_eq!(a.editor.scene, before);
    assert_eq!(a.editor.history.undo.len(), steps);
    assert!(a.dirty());
    assert_eq!(a.path.as_deref(), Some(path.as_path()));
}

/// The file is read first, so one that is gone or damaged costs nothing.
#[test]
fn an_unreadable_file_leaves_the_scene_and_its_changes() {
    let (mut a, path) = saved("broken.opscene");
    a.run(Command::NewMesh);
    let before = a.editor.scene.clone();
    let steps = a.editor.history.undo.len();
    for damaged in [true, false] {
        if damaged {
            std::fs::write(&path, b"{\"format\": \"Operandi\", \"version\": 34").unwrap();
        } else {
            std::fs::remove_file(&path).unwrap();
        }
        a.execute(COMMAND);
        answer(&mut a, Key::Enter);
        let (title, message) = *a.file_error.take().expect("a dialog");
        assert_eq!(title, "Revert");
        assert!(message.contains("broken.opscene"), "{message}");
        assert_eq!(a.editor.scene, before);
        assert_eq!(a.editor.history.undo.len(), steps);
        assert!(a.dirty());
        assert_eq!(a.path.as_deref(), Some(path.as_path()));
    }
}

/// Discarded changes aren't offered again as a crashed session's.
#[test]
fn the_recovery_copy_goes_with_the_changes() {
    let (mut a, _) = saved("journal.opscene");
    a.run(Command::NewMesh);
    a.journal();
    assert!(a.journal_path().exists());
    a.revert_scene();
    a.finish_journal();
    assert!(!a.journal_path().exists());
    let mut b = Operandi::with_environment(a.environment.clone());
    b.initialize_new_document();
    b.read_recovery();
    assert!(b.recovery.is_none());
}

/// Nothing to lose: no question. The file may be newer than the scene.
#[test]
fn a_clean_scene_reads_a_file_changed_on_disk_without_asking() {
    let (mut a, path) = saved("newer.opscene");
    a.revert_scene();
    assert!(!a.dirty() && a.editor.history.undo.is_empty());
    let mut newer = a.editor.clone();
    newer.scene.new_mesh().unwrap();
    persistence::save(&path, &newer.scene).unwrap();
    a.execute(COMMAND);
    assert!(!a.has_modal());
    assert_eq!(meshes(&a), 3);
    assert!(!a.dirty());
}

/// Undo can't always take back a change to a light (a long drag can push
/// its start out of the history); Revert can, a kit's own channels too.
#[test]
fn a_lights_settings_and_channels_go_back() {
    let (mut a, _) = saved("light.opscene");
    a.revert_scene();
    let before = a.editor.scene.clone();
    let light = before.items.iter().find(|i| i.light.is_some());
    let id = light.expect("a new scene has a light").id;
    a.execute(&format!("item.channel intensity 7 item:{id}"));
    let brighter = a.editor.scene.clone();
    assert_ne!(brighter, before, "{}", a.status);
    a.execute(&format!(
        "operandi.rig.userChannelAdd item:{id} name:halo type:float default:2"
    ));
    assert_ne!(a.editor.scene, brighter, "{}", a.status);
    a.revert_scene();
    assert_eq!(a.editor.scene, before);
}

/// The view stays where the work was, and one that looks through a camera
/// shows the file's camera instead of moving it.
#[test]
fn the_view_stays_and_a_moved_camera_goes_back() {
    let (mut a, _) = saved("view.opscene");
    let ctx = Context::default();
    theme::install(&ctx);
    let size = vec2(1200., 800.);
    draw(&mut a, &ctx, size, vec![]);
    a.camera.distance *= 3.;
    let placed = a.camera.placement();
    a.run(Command::NewMesh);
    a.revert_scene();
    assert_eq!(a.camera.placement(), placed);

    let camera = |a: &Operandi| {
        let item = a.editor.scene.items.iter().find(|i| i.camera.is_some());
        item.expect("a new scene has a camera").clone()
    };
    let before = camera(&a);
    a.enter_camera_view();
    draw(&mut a, &ctx, size, vec![]);
    a.camera.distance *= 2.;
    a.camera.yaw += 0.5;
    a.revert_scene();
    for _ in 0..3 {
        draw(&mut a, &ctx, size, vec![]);
    }
    assert_eq!(camera(&a), before);
    assert!(!a.dirty());
}

/// Paint that was never saved goes too: the picture is its file again.
#[test]
fn unsaved_paint_goes_back_to_the_picture_file() {
    let (mut a, path) = saved("paint.opscene");
    let picture = path.with_file_name("paint.png");
    a.execute("operandi.image.new resolution:64 color:1,0,0 name:RevertSkin");
    let id = a.editor.paint.last_image.expect("an image was made");
    a.painting.doc.selected_image = Some(id);
    a.execute(&format!(
        "operandi.image.saveAs filename:{{{}}}",
        picture.display()
    ));
    assert!(a.editor.changed_images().is_empty(), "{}", a.status);
    assert!(a.save(path), "{}", a.status);

    a.execute("operandi.image.invert");
    assert_eq!(a.editor.changed_images(), [id], "{}", a.status);
    assert_eq!(a.editor.image_pixels(id).unwrap().get(0), [0., 1., 1., 1.]);
    a.execute(COMMAND);
    assert!(
        a.scenes.confirm_revert,
        "unsaved paint is something to lose"
    );
    answer(&mut a, Key::Enter);
    assert!(a.editor.changed_images().is_empty());
    assert_eq!(a.editor.image_pixels(id).unwrap().get(0), [1., 0., 0., 1.]);
}

#[test]
fn tool_settings_stay_in_the_menu_and_the_bridge() {
    let (mut a, _) = saved("settings.opscene");
    let bevel = Some("Kept".to_string());
    a.editor.bevel_state.clone_from(&bevel);
    a.run(Command::NewMesh);
    a.execute(COMMAND);
    answer(&mut a, Key::Enter);
    assert_eq!((meshes(&a), &a.editor.bevel_state), (2, &bevel));

    a.run(Command::NewMesh);
    let line = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"scene_revert","arguments":{}}}"#;
    let reply = a.mcp_answer(line).expect("a request gets an answer");
    assert_ne!(reply["result"]["isError"], true, "{reply}");
    assert_eq!((meshes(&a), &a.editor.bevel_state), (2, &bevel));
}
