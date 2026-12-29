//! The example kits the guide's kit tutorials build (docs/guide/src/kits/):
//! each is installed, turned on and used the way its tutorial says, with
//! its Python running, so a tutorial can't teach something that stopped
//! working.
use crate::*;
use operandi_core::kit_panel;
use operandi_python::kit_jobs;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::MutexGuard;
use std::time::{Duration, Instant};

/// Long enough for a busy build machine to run a kit's few lines.
const PYTHON_WAIT: Duration = Duration::from_secs(60);

pub(super) fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("operandi-kittut-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Kits replace the process-wide kit tables (render_kit_tests), and turning
/// one on or off runs its Python, which has one thread: take turns. The
/// tables first, then Python: two tests that take them in opposite orders
/// wait for each other forever.
pub(super) fn kit_table_and_python_turns() -> (MutexGuard<'static, ()>, MutexGuard<'static, ()>) {
    let table = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let python = crate::python_ui_tests::TURN
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    (table, python)
}

/// An app with one kit on, which turns the kit off when the test ends,
/// passed or failed. Python and its timers are shared by the whole test
/// process: a kit left on keeps ticking, and its ticks land in whichever
/// test draws a frame next.
pub(super) struct KitApp {
    app: Operandi,
    id: String,
}

impl std::ops::Deref for KitApp {
    type Target = Operandi;
    fn deref(&self) -> &Operandi {
        &self.app
    }
}

impl std::ops::DerefMut for KitApp {
    fn deref_mut(&mut self) -> &mut Operandi {
        &mut self.app
    }
}

impl Drop for KitApp {
    fn drop(&mut self) {
        let line = format!("operandi.kit.disable id:{}", self.id);
        self.app.execute(&line);
        // No assert here: a second panic would hide the test's own.
        if !finish_python(&mut self.app) {
            eprintln!("kit {}: its Python didn't stop", self.id);
        }
    }
}

/// An app with example kit `id` installed and on, its Python started.
fn app_with(id: &str) -> KitApp {
    let kit = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/kits")
        .join(id);
    app_with_kit(id, id, &kit)
}

/// [`app_with`] for the kit in the folder `kit`; `tag` names its data
/// folder, one per test.
pub(super) fn app_with_kit(id: &str, tag: &str, kit: &Path) -> KitApp {
    kit_jobs::own_queue_on_this_thread();
    let mut a = KitApp {
        app: Operandi::empty_at(temp(tag).join("data")),
        id: id.into(),
    };
    a.load_palettes();
    a.execute(&format!("operandi.kit.install path:{{{}}}", kit.display()));
    assert!(a.status.contains("Installed"), "{}", a.status);
    a.execute(&format!("operandi.kit.enable id:{id}"));
    assert!(a.kits.problems.is_empty(), "{:?}", a.kits.problems);
    run_python(&mut a);
    a
}

/// Runs the kit jobs that wait, as the app's frames do.
pub(super) fn run_python(a: &mut Operandi) {
    assert!(finish_python(a), "the kit's Python didn't finish");
}

/// [`run_python`] without the assert: whether everything finished in time.
fn finish_python(a: &mut Operandi) -> bool {
    let ctx = Context::default();
    let end = Instant::now() + PYTHON_WAIT;
    while a.python.running() || kit_jobs::waiting() {
        if Instant::now() >= end {
            return false;
        }
        a.python_frame(&ctx);
        std::thread::yield_now();
    }
    true
}

/// How many timers the kit has running; with `stop`, stops them too.
fn kit_timers(a: &mut Operandi, kit: &str, stop: bool) -> String {
    let each = if stop { "t.stop()" } else { "None" };
    a.execute(&format!(
        "operandi.python.run code:{{import operandi; \
         ts = list(dict(operandi._kit_timers.get('{kit}') or ()).values()); \
         [{each} for t in ts]; print(len(ts))}}"
    ));
    run_python(a);
    let last = a.python.last.as_ref().expect("the script ran");
    assert!(last.ok, "{:?}", last.error);
    last.output.trim().to_owned()
}

fn panel_value(panel: &str, key: &str) -> serde_json::Value {
    let p = kit_panel::panel(panel).expect("the kit's panel");
    if key == "status" {
        json!(p.status)
    } else {
        p.values[key].clone()
    }
}

/// Presses button `label` of a kit panel and lets its Python finish.
fn press(a: &mut Operandi, panel: &str, label: &str) {
    let p = kit_panel::panel(panel).expect("the kit's panel");
    let index = p.decl.buttons.iter().position(|b| b.label == label);
    a.press_kit_panel_button(panel, index.expect("the button"));
    run_python(a);
}

fn set_value(a: &mut Operandi, panel: &str, key: &str, value: &str) {
    a.execute(&format!(
        "operandi.kit.panelSet panel:{panel} key:{key} value:{{{value}}}"
    ));
}

fn item<'a>(a: &'a Operandi, name: &str) -> &'a operandi_core::Item {
    let found = a.editor.scene.items.iter().find(|i| i.name == name);
    found.unwrap_or_else(|| panic!("no item {name}: {}", a.status))
}

#[test]
fn key_light_adds_a_named_light_as_one_undo_step() {
    let _turns = kit_table_and_python_turns();
    let mut a = app_with("key_light");
    let (items, undo) = (a.editor.scene.items.len(), a.editor.history.undo.len());
    set_value(&mut a, "key_light.light", "name", "Rim Light");
    set_value(&mut a, "key_light.light", "intensity", "20");
    press(&mut a, "key_light.light", "Add Light");
    let light = item(&a, "Rim Light").light.as_ref().expect("a light");
    assert_eq!(light.intensity, 20.0);
    assert_eq!(a.editor.history.undo.len(), undo + 1);
    a.execute("app.undo");
    assert_eq!(a.editor.scene.items.len(), items);
}

#[test]
fn line_up_spaces_the_selected_items_and_says_when_it_cant() {
    let _turns = kit_table_and_python_turns();
    let mut a = app_with("line_up");
    a.execute("select.drop item");
    press(&mut a, "line_up.row", "Arrange");
    assert!(
        a.status.contains("select two or more items"),
        "{}",
        a.status
    );
    for name in ["One", "Two", "Three"] {
        a.execute(&format!("mesh.new name:{name}"));
    }
    let ids = ["One", "Two", "Three"].map(|n| item(&a, n).id);
    a.execute("select.item");
    for id in ids {
        a.execute(&format!("select.item item:{id} mode:add"));
    }
    let undo = a.editor.history.undo.len();
    set_value(&mut a, "line_up.row", "gap", "2.5");
    press(&mut a, "line_up.row", "Arrange");
    let at = ["One", "Two", "Three"].map(|n| item(&a, n).transform.translation.x);
    assert_eq!(at, [0.0, 2.5, 5.0], "{}", a.status);
    assert_eq!(
        panel_value("line_up.row", "status"),
        json!("Lined up 3 items")
    );
    assert_eq!(a.editor.history.undo.len(), undo + 1);
    assert_eq!(
        a.editor.history.undo.last().unwrap().label,
        "Line Up Arrange"
    );
}

#[test]
fn save_reminder_reports_unsaved_changes_without_an_undo_step() {
    let _turns = kit_table_and_python_turns();
    let mut a = app_with("save_reminder");
    // Seen running, then stopped: on a slow machine a tick could come due
    // during this test and land in another one. The button does its job.
    assert_eq!(kit_timers(&mut a, "save_reminder", true), "1");
    let undo = a.editor.history.undo.len();
    press(&mut a, "save_reminder.reminder", "Check Now");
    assert_eq!(
        panel_value("save_reminder.reminder", "status"),
        json!("Everything is saved")
    );
    assert_eq!(a.editor.history.undo.len(), undo);
    a.execute("mesh.new name:Block");
    press(&mut a, "save_reminder.reminder", "Check Now");
    assert_eq!(
        panel_value("save_reminder.reminder", "status"),
        json!("Unsaved changes for 0 min")
    );
}

#[test]
fn turning_a_kit_off_ends_its_timers() {
    let _turns = kit_table_and_python_turns();
    let mut a = app_with("save_reminder");
    assert_eq!(kit_timers(&mut a, "save_reminder", false), "1");
    a.execute("operandi.kit.disable id:save_reminder");
    run_python(&mut a);
    assert_eq!(kit_timers(&mut a, "save_reminder", false), "0");
}

#[test]
fn spawn_points_writes_its_items_to_the_chosen_file() {
    let _turns = kit_table_and_python_turns();
    let mut a = app_with("spawn_points");
    a.execute("item.create spawn_points.spawn");
    a.execute("item.name Start");
    a.execute("transform.channel name:pos.X value:3");
    assert_eq!(
        item(&a, "Start").transform.translation.x,
        3.0,
        "{}",
        a.status
    );
    a.execute("item.channel team Blue");
    let file = temp("spawn-file").join("spawns.json");
    set_value(
        &mut a,
        "spawn_points.export",
        "file",
        &file.display().to_string(),
    );
    press(&mut a, "spawn_points.export", "Export");
    let text = std::fs::read_to_string(&file).unwrap_or_else(|_| panic!("{}", a.status));
    let written: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        written["spawn_points"],
        json!([{"name": "Start", "team": "Blue", "delay": 2.0, "position": [3.0, 0.0, 0.0]}])
    );
}

/// Item `id`'s points and polygon count after its Mesh Stack.
fn stacked(a: &Operandi, id: u64) -> (Vec<glam::DVec3>, usize) {
    let shown = a.editor.evaluated(operandi_core::evaluate::Purpose::Final);
    let mesh = shown.item(id).unwrap().mesh.open();
    (mesh.vertices.to_vec(), mesh.faces.len())
}

fn top(points: &[glam::DVec3]) -> f64 {
    points.iter().map(|p| p.y).fold(f64::MIN, f64::max)
}

#[test]
fn mesh_toys_operations_run_in_the_mesh_stack() {
    let _turns = kit_table_and_python_turns();
    let mut a = app_with("mesh_toys");
    a.execute("mesh.new name:Block");
    a.execute("meshop.create type:prim.cube.item");
    let id = item(&a, "Block").id;
    let (cube, polygons) = stacked(&a, id);
    assert_eq!((cube.len(), polygons), (8, 6), "{}", a.status);

    // A cube's six polygons become pyramids: a tip each, four sides each.
    a.execute("meshop.create type:mesh_toys.spikes.item");
    let (spiked, polygons) = stacked(&a, id);
    assert_eq!((spiked.len(), polygons), (14, 24), "{}", a.status);
    assert!((top(&spiked) - top(&cube) - 0.2).abs() < 1e-6);
    a.execute("app.undo");

    // Ripple moves points only, and height 0.1 is as far as they go.
    a.execute("meshop.create type:mesh_toys.ripple.item");
    let (rippled, polygons) = stacked(&a, id);
    assert_eq!((rippled.len(), polygons), (8, 6));
    assert_ne!(cube, rippled, "{}", a.status);
    let moved = |(b, a): (&glam::DVec3, &glam::DVec3)| (a.y - b.y).abs() <= 0.1 + 1e-6;
    assert!(cube.iter().zip(&rippled).all(moved));
}
