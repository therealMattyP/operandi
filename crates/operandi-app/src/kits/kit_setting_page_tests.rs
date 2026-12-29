//! Preferences > Kits (kit_setting_page.rs): a kit's `[[setting]]` rows
//! shown, changed by hand and by command, kept, reset, and gone with their
//! kit.
use crate::layouts_tests::{data_root, launch};
use crate::settings::preferences::Page;
use crate::tests::{draw, pointer};
use crate::*;
use egui::accesskit::{self, Role};
use operandi_core::kit_folder::KitState;
use operandi_core::kits::{kit_setting_rows, kit_settings};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const SIZE: Vec2 = vec2(1440., 1000.);

const ROWS: &str = r#"
[[setting]]
key = "live"
label = "Live Link"
kind = "check"
hint = "Follows the other program"

[[setting]]
key = "quality"
label = "Quality"
kind = "choice"
choices = ["Draft", "Best One"]

[[setting]]
key = "mix"
label = "Mix"
kind = "percent"
default = 0.5
min = 0
max = 1

[[setting]]
key = "note"
label = "Note"
kind = "text"
section = "Other"

[[setting]]
key = "library"
label = "Library"
kind = "file"
folder = true
section = "Other"
"#;

/// Kit `id`, installed and on, with [`ROWS`].
fn put_kit(data: &Path, id: &str) {
    let dir = data.join("Kits").join(id);
    std::fs::create_dir_all(&dir).unwrap();
    let text = format!(
        "[kit]\nid = \"{id}\"\nname = \"Loom {id}\"\nversion = \"1.0.0\"\napi_version = 2\nlicence = \"MIT\"\n{ROWS}"
    );
    std::fs::write(dir.join("kit.toml"), text).unwrap();
    let path = data.join("kits.toml");
    let mut state = KitState::read(&path);
    state.known.insert(id.into());
    state.enabled.insert(id.into());
    state.write(&path).unwrap();
}

struct Shown {
    a: Operandi,
    ctx: Context,
    id: String,
    folder: PathBuf,
    /// The kit tables are one per process.
    _turn: std::sync::MutexGuard<'static, ()>,
}

impl Drop for Shown {
    fn drop(&mut self) {
        kit_setting_rows::forget_kit(&self.id);
    }
}

impl Shown {
    /// The app with kit `id` on and its page open.
    fn new(id: &str) -> Self {
        let turn = crate::render_kit_tests::TABLE.lock();
        let turn = turn.unwrap_or_else(|e| e.into_inner());
        let root = data_root();
        put_kit(&root, id);
        let ctx = Context::default();
        ctx.enable_accesskit();
        let mut a = launch(&root, &ctx);
        a.load_kits();
        a.open_preferences();
        a.preferences_ui.page = Page::Kit;
        a.preferences_ui.kit = id.into();
        let folder = root.join("kit-settings");
        let mut shown = Self {
            a,
            ctx,
            id: id.into(),
            folder,
            _turn: turn,
        };
        shown.frame(vec![]);
        shown
    }

    fn frame(&mut self, events: Vec<Event>) -> Vec<accesskit::Node> {
        let out = draw(&mut self.a, &self.ctx, SIZE, events);
        let update = out.platform_output.accesskit_update.expect("AccessKit");
        update.nodes.into_iter().map(|(_, n)| n).collect()
    }

    fn at(&mut self, role: Role, label: &str) -> Option<Pos2> {
        // The window is placed by its size in the frame before.
        self.frame(vec![]);
        self.frame(vec![]);
        let nodes = self.frame(vec![]);
        let node = nodes
            .iter()
            .find(|n| n.role() == role && n.label().or(n.value()) == Some(label))?;
        let b = node.bounds().expect("bounds");
        Some(pos2(
            ((b.x0 + b.x1) / 2.) as f32,
            ((b.y0 + b.y1) / 2.) as f32,
        ))
    }

    fn click(&mut self, role: Role, label: &str) {
        let at = self
            .at(role, label)
            .unwrap_or_else(|| panic!("no {role:?} {label}"));
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![pointer(at, true, Modifiers::NONE)]);
        self.frame(vec![pointer(at, false, Modifiers::NONE)]);
    }

    fn pref(&mut self, key: &str, value: &str) -> String {
        let line = format!("pref.value kit.{}.{key} {value}", self.id);
        self.a.execute(&line);
        self.a.status.clone()
    }

    fn kept(&self) -> Value {
        json!(kit_settings::all(&self.folder, &self.id).unwrap())
    }
}

#[test]
fn a_kits_page_is_listed_and_its_rows_take_clicks() {
    let mut s = Shown::new("page_clicks");
    s.a.preferences_ui.page = Page::Input;
    s.click(Role::Button, "Loom page_clicks");
    assert_eq!(s.a.preferences_ui.page, Page::Kit);
    s.click(Role::CheckBox, "Live Link");
    assert_eq!(s.kept(), json!({"live": true}));
    assert_eq!(s.pref("live", "?"), "true");
    // Set from elsewhere: the page follows.
    s.pref("live", "false");
    s.click(Role::CheckBox, "Live Link");
    assert_eq!(s.kept(), json!({"live": true}));
}

#[test]
fn the_window_fits_a_small_app_window_with_a_kits_page() {
    let mut s = Shown::new("page_fits");
    for size in [SIZE, vec2(1000., 600.)] {
        for _ in 0..3 {
            draw(&mut s.a, &s.ctx, size, vec![]);
        }
        let window = s.ctx.memory(|m| m.area_rect(Id::new("Preferences")));
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        let window = window.expect("Preferences drawn");
        assert!(screen.contains_rect(window), "{size:?}: {window:?}");
    }
}

#[test]
fn an_edit_waits_for_the_end_of_its_press() {
    let mut s = Shown::new("page_drag");
    let key = (s.id.clone(), "mix".to_owned());
    s.a.kit_ui
        .setting_edits
        .insert(key, form::Value::Number(80.));
    s.a.keep_kit_setting_edits(true);
    assert_eq!(s.kept(), json!({}), "still dragging");
    s.a.keep_kit_setting_edits(false);
    assert_eq!(s.kept(), json!({"mix": 0.8}));
}

#[test]
fn any_text_and_a_chosen_folder_are_kept_as_they_are() {
    let mut s = Shown::new("page_text");
    for text in ["", " a  b ", "say \"hi\" {there", "}", "name:x", "C:\\a b"] {
        let key = (s.id.clone(), "note".to_owned());
        s.a.kit_ui
            .setting_edits
            .insert(key, form::Value::Text(text.into()));
        s.a.keep_kit_setting_edits(false);
        let all = kit_setting_rows::all(&s.folder, &s.id).unwrap();
        assert_eq!(all["note"], text, "{}", s.a.status);
    }
    let chosen = std::env::temp_dir().join("a library");
    let answer: crate::file_chooser::HeldAnswer = Default::default();
    s.a.held_panel = Some(answer.clone());
    s.click(Role::Button, "Browse…");
    *answer.borrow_mut() = Some(Some(chosen.clone()));
    s.a.poll_choice(&s.ctx);
    let all = kit_setting_rows::all(&s.folder, &s.id).unwrap();
    assert_eq!(all["library"], json!(chosen.to_string_lossy()));
}

#[test]
fn commands_refuse_what_does_not_fit() {
    let mut s = Shown::new("page_command");
    s.pref("quality", "{best one}");
    s.pref("mix", "25%");
    assert_eq!(s.pref("mix", "?"), "0.25");
    assert_eq!(s.pref("QUALITY", "?"), "Best One");
    // What `operandi.pref` gives.
    let read = |key: &str| s.a.pref_answer(&format!("kit.page_command.{key}"));
    assert_eq!(read("mix").unwrap(), json!(0.25));
    assert_eq!(read("quality").unwrap(), json!("Best One"));
    assert!(read("speed").unwrap_err().contains("the kit has"));
    for (key, value, says) in [
        ("mix", "2", "0 to 1"),
        ("live", "maybe", "true or false"),
        ("quality", "Worst", "Draft, Best One"),
        ("speed", "1", "the kit has kit.page_command.live"),
    ] {
        let line = format!("pref.value kit.page_command.{key} {value}");
        // What a script gets, too.
        let said = s.a.execute_reporting(Source::Typed, &line).unwrap_err();
        assert!(said.contains(says), "{key}: {said}");
    }
    assert_eq!(s.kept(), json!({"quality": "Best One", "mix": 0.25}));
}

#[test]
fn reset_leaves_what_the_kit_keeps_for_itself() {
    let mut s = Shown::new("page_reset");
    let own = |s: &Shown| kit_settings::set(&s.folder, &s.id, "own", Some(json!(1))).unwrap();
    own(&s);
    s.pref("live", "true");
    s.click(Role::Button, "Reset Panel");
    assert_eq!(s.kept(), json!({"own": 1}));
    s.pref("live", "true");
    s.a.reset_all_preferences();
    assert_eq!(s.kept(), json!({"own": 1}));
}

#[test]
fn the_page_goes_with_its_kit_and_its_values_come_back() {
    let mut s = Shown::new("page_off");
    s.pref("live", "true");
    s.a.execute("operandi.kit.disable id:page_off");
    s.frame(vec![]);
    assert_eq!(s.a.preferences_ui.page, Page::Input);
    assert_eq!(s.at(Role::Button, "Loom page_off"), None);
    let said = s.pref("live", "?");
    assert!(said.contains("No kit \"page_off\""), "{said}");
    s.a.execute("operandi.kit.enable id:page_off");
    assert_eq!(s.pref("live", "?"), "true");
    assert!(s.at(Role::Button, "Loom page_off").is_some());
}

#[test]
fn a_damaged_settings_file_is_shown_not_written_over() {
    let mut s = Shown::new("page_damaged");
    std::fs::create_dir_all(&s.folder).unwrap();
    let file = s.folder.join("page_damaged.json");
    std::fs::write(&file, "{ half").unwrap();
    s.frame(vec![]);
    assert_eq!(s.at(Role::CheckBox, "Live Link"), None);
    assert!(s.pref("live", "true").contains("isn't valid"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ half");
}
