//! Kits' own forms and keys (kit_forms.rs, kit_keys.rs; docs/KITS.md
//! "Forms and keys"): they join Operandi's menus, toolbox, pies and Input
//! Map while their kit is on, never take a key in use, and leave nothing
//! behind.
use crate::app_menu::Entry;
use crate::kits::kit_keys::KitKeyState;
use crate::layouts_tests::{data_root, frames, launch};
use crate::toolbox::ToolSet;
use crate::*;
use operandi_core::kit_folder::KitState;
use std::path::Path;

const TAB: &str = "kit.toy.tab";
const LINE: &str = "toy.block";
/// A chord nothing in the factory map has.
const FREE: &str = "Ctrl+Shift+Alt+B";

pub(crate) fn turn() -> std::sync::MutexGuard<'static, ()> {
    crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// Writes kit `id` (its command, `tables` and form files) and turns it on.
pub(crate) fn put_kit(data: &Path, id: &str, tables: &str, files: &[(&str, &str)]) {
    let dir = data.join("Kits").join(id);
    std::fs::create_dir_all(dir.join("forms")).unwrap();
    std::fs::write(
        dir.join("kit.toml"),
        format!(
            "[kit]\nid = \"{id}\"\nname = \"The {id}\"\nversion = \"1.0.0\"\napi_version = 2\n\
             licence = \"MIT\"\n\n[[command]]\nname = \"{id}.block\"\nhelp = \"Adds a mesh.\"\n\
             example = \"{id}.block\"\nrun = [\"mesh.new name:Block\"]\n\n{tables}"
        ),
    )
    .unwrap();
    for (name, text) in files {
        std::fs::write(dir.join("forms").join(name), text).unwrap();
    }
    let path = data.join("kits.toml");
    let mut state = KitState::read(&path);
    state.known.insert(id.into());
    state.enabled.insert(id.into());
    state.write(&path).unwrap();
}

fn form(id: &str, rest: &str) -> String {
    format!(
        "{{\"version\":1,\"id\":\"{id}\",\"label\":\"Toy\",{rest}\"controls\":[{{\"command\":\"{LINE}\",\"label\":\"Add Block\",\"shortcut\":\"{LINE}\"}}]}}"
    )
}

fn slot(target: &str) -> String {
    format!("\"slot\":{{\"form\":\"{target}\",\"at\":\"tail\"}},")
}

/// The toy: a tab, an Item menu entry, a pie entry and a key.
fn put_toy(data: &Path) {
    let tables = format!(
        "[[form]]\nfile = \"forms/tab.json\"\ntab = \"Toy Tab\"\n\n\
         [[form]]\nfile = \"forms/menu.json\"\n\n[[form]]\nfile = \"forms/pie.json\"\n\n\
         [[keymap]]\nline = \"{LINE}\"\nchord = \"{FREE}\"\n"
    );
    put_kit(
        data,
        "toy",
        &tables,
        &[
            ("tab.json", &form(TAB, "")),
            ("menu.json", &form("kit.toy.menu", &slot("menu.item"))),
            ("pie.json", &form("kit.toy.pie", &slot("pie.quickLaunch"))),
        ],
    );
}

pub(crate) fn start(root: &Path) -> (Operandi, Context) {
    let ctx = Context::default();
    let mut a = launch(root, &ctx);
    a.load_kits();
    frames(&mut a, &ctx, 2);
    (a, ctx)
}

fn toy() -> (tempfile_root::Root, Operandi, Context) {
    let root = tempfile_root::Root(data_root());
    put_toy(&root.0);
    let (a, ctx) = start(&root.0);
    (root, a, ctx)
}

/// The test's data folder, deleted with it.
pub(crate) mod tempfile_root {
    pub struct Root(pub std::path::PathBuf);
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

/// The titles of a menu's entries.
fn titles(a: &Operandi, id: &str) -> Vec<String> {
    a.context_menu_entries(id)
        .into_iter()
        .filter_map(|e| match e {
            Entry::Item(item) => Some(item.title),
            _ => None,
        })
        .collect()
}

fn in_menu(a: &Operandi) -> bool {
    titles(a, "menu.item")
        .iter()
        .any(|t| t.starts_with("Add Block"))
}

fn in_pie(a: &Operandi) -> bool {
    let pie = a.pie_named("pie.quickLaunch").unwrap();
    pie.entries.iter().flatten().any(|e| e.command == LINE)
}

fn tab_names(a: &Operandi) -> Vec<String> {
    a.set_tabs(ToolSet::Model)
        .into_iter()
        .map(|c| a.category_tab_label(c))
        .collect()
}

fn has_tab(a: &Operandi) -> bool {
    tab_names(a).iter().any(|t| t == "Toy Tab")
}

/// What pressing Ctrl+Shift+Alt+B over a view runs.
fn pressed(a: &mut Operandi, ctx: &Context) -> Vec<String> {
    let scope = a.key_scope(ctx);
    let (modifiers, key) = crate::input::chord(FREE).unwrap();
    a.key_event_commands(
        &scope,
        crate::input_devices::key_dispatch::KeyPress {
            key,
            modifiers,
            digit: false,
            location: None,
        },
    )
}

fn key_state(a: &Operandi) -> KitKeyState {
    a.kit_keys().remove(0).1
}

fn all_there(a: &mut Operandi, ctx: &Context) -> [bool; 4] {
    [
        has_tab(a),
        in_menu(a),
        in_pie(a),
        pressed(a, ctx) == [LINE.to_owned()],
    ]
}

#[test]
fn a_kits_forms_and_key_come_with_it_and_go_with_it() {
    let _turn = turn();
    let (_root, mut a, ctx) = toy();
    assert!(a.kits.problems.is_empty(), "{:?}", a.kits.problems);
    assert_eq!(all_there(&mut a, &ctx), [true; 4]);
    // The menu entry shows the kit's key.
    let entry = titles(&a, "menu.item").pop().unwrap();
    assert!(entry.len() > "Add Block".len(), "{entry}");

    let before = tab_names(&a);
    a.category = a.tab_named(&format!("form:{TAB}")).unwrap();
    a.execute("operandi.kit.disable id:toy");
    assert_eq!(all_there(&mut a, &ctx), [false; 4]);
    assert!(a.forms.ids().iter().all(|id| !id.starts_with("kit.")));
    assert_eq!(a.shown_category(), a.layouts.tool_set.first_category());
    frames(&mut a, &ctx, 2);

    a.execute("operandi.kit.enable id:toy");
    assert_eq!(all_there(&mut a, &ctx), [true; 4]);
    assert_eq!(tab_names(&a), before);
}

#[test]
fn a_hidden_kit_keeps_its_commands_and_stays_hidden_after_a_restart() {
    let _turn = turn();
    let (root, mut a, ctx) = toy();
    a.execute("operandi.kit.showInInterface id:toy show:false");
    assert_eq!(all_there(&mut a, &ctx), [false; 4]);
    let count = a.editor.scene.items.len();
    a.execute(LINE);
    assert_eq!(a.editor.scene.items.len(), count + 1, "{}", a.status);

    let (mut b, ctx) = start(&root.0);
    assert_eq!(all_there(&mut b, &ctx), [false; 4]);
    b.execute("operandi.kit.showInInterface id:toy");
    assert_eq!(all_there(&mut b, &ctx), [true; 4]);
    b.execute("operandi.kit.showInInterface id:nothing show:false");
    assert!(b.status.contains("no kit nothing"), "{}", b.status);
}

#[test]
fn the_kit_manager_switch_hides_and_shows() {
    let _turn = turn();
    let (_root, mut a, ctx) = toy();
    let mut values = form::Values::default();
    values.set("toy.interface", form::Value::Bool(false));
    a.kit_manager_pressed("toy.interface", &values);
    assert_eq!(all_there(&mut a, &ctx), [false; 4]);
    values.set("toy.interface", form::Value::Bool(true));
    a.kit_manager_pressed("toy.interface", &values);
    assert_eq!(all_there(&mut a, &ctx), [true; 4]);
}

#[test]
fn removing_a_kit_forgets_its_choices() {
    let _turn = turn();
    let (root, mut a, _ctx) = toy();
    a.execute(&format!(
        "operandi.kit.keyOn id:toy command:{LINE} on:false"
    ));
    a.execute("operandi.kit.showInInterface id:toy show:false");
    a.execute("operandi.kit.remove id:toy");
    let state = KitState::read(&root.0.join("kits.toml"));
    assert!(state.hidden_interface.is_empty() && state.keys_off.is_empty());
}

#[test]
fn a_persons_copy_of_a_kit_form_outlives_the_kit() {
    let _turn = turn();
    let (root, mut a, _ctx) = toy();
    assert_eq!(a.form_group(TAB), "The toy");
    let mut mine = a.forms.get(TAB).unwrap().clone();
    mine.label = "Mine".into();
    a.forms.save(mine).unwrap();
    assert!(a.forms.is_changed(TAB));
    a.execute("operandi.kit.disable id:toy");
    assert_eq!(a.forms.get(TAB).unwrap().label, "Mine");
    // Its command isn't known while the kit is off (UIC-221).
    assert!(a.line_state(LINE).is_none());
    assert!(!has_tab(&a));

    let (mut b, _ctx) = start(&root.0);
    assert_eq!(b.forms.get(TAB).unwrap().label, "Mine");
    b.execute("operandi.kit.enable id:toy");
    b.execute(&format!("operandi.form.revert {TAB}"));
    assert_eq!(b.forms.get(TAB).unwrap().label, "Toy", "{}", b.status);
    assert!(has_tab(&b));
}

#[test]
fn a_copy_of_a_hidden_kits_form_fills_no_slot() {
    let _turn = turn();
    let (_root, mut a, _ctx) = toy();
    let mut mine = a.forms.get("kit.toy.menu").unwrap().clone();
    mine.label = "Mine".into();
    a.forms.save(mine).unwrap();
    assert!(in_menu(&a));
    a.execute("operandi.kit.showInInterface id:toy show:false");
    assert!(!in_menu(&a));
}

#[test]
fn a_kit_key_never_takes_one_in_use() {
    let _turn = turn();
    let (_root, mut a, ctx) = toy();
    assert_eq!(key_state(&a), KitKeyState::Works);
    // The person gives the key to something else: the kit's steps aside.
    a.execute(&format!("operandi.key.bind key:{FREE} command:mesh.new"));
    assert_eq!(key_state(&a), KitKeyState::Taken("mesh.new".into()));
    assert_eq!(pressed(&mut a, &ctx), ["mesh.new"]);
    // And comes back when it is free again.
    a.execute(&format!("operandi.key.unbind key:{FREE}"));
    assert_eq!(pressed(&mut a, &ctx), [LINE]);
    a.execute(&format!("operandi.key.query key:{FREE}"));
    assert!(a.status.contains("from the The toy kit"), "{}", a.status);
    // Turned off by hand, and on again.
    a.execute(&format!(
        "operandi.kit.keyOn id:toy command:{LINE} on:false"
    ));
    assert_eq!(key_state(&a), KitKeyState::Off, "{}", a.status);
    assert!(pressed(&mut a, &ctx).is_empty());
    a.execute(&format!("operandi.kit.keyOn id:toy command:{LINE}"));
    assert_eq!(pressed(&mut a, &ctx), [LINE]);
}

/// Every shipped key, asked for by a kit, stays Operandi's.
#[test]
fn a_kit_cannot_have_any_shipped_key() {
    let _turn = turn();
    let root = tempfile_root::Root(data_root());
    let mut chords: Vec<String> = crate::input::default_bindings()
        .into_values()
        .filter(|chord| !chord.is_empty() && chord != "Escape")
        .collect();
    chords.sort();
    chords.dedup();
    // A kit can ask for 200 keys, so it takes a few.
    for (i, some) in chords.chunks(150).enumerate() {
        let tables: Vec<String> = some
            .iter()
            .map(|chord| format!("[[keymap]]\nline = \"mesh.new\"\nchord = {chord:?}\n"))
            .collect();
        put_kit(&root.0, &format!("toy{i}"), &tables.join("\n"), &[]);
    }
    let (a, _ctx) = start(&root.0);
    let keys = a.kit_keys();
    assert_eq!(keys.len(), chords.len(), "{:?}", a.kits.problems);
    let working: Vec<&String> = keys
        .iter()
        .filter(|(_, state)| *state == KitKeyState::Works)
        .map(|(key, _)| &key.binding.chord)
        .collect();
    assert!(working.is_empty(), "{working:?}");
}

#[test]
fn of_two_kits_the_first_has_the_key_and_a_layouts_key_waits_for_it() {
    let _turn = turn();
    let root = tempfile_root::Root(data_root());
    let key = |id: &str, more: &str| {
        format!("[[keymap]]\nline = \"{id}.block\"\nchord = \"{FREE}\"\n{more}")
    };
    put_kit(&root.0, "ant", &key("ant", "layout = \"Nowhere\"\n"), &[]);
    put_kit(&root.0, "bee", &key("bee", ""), &[]);
    put_kit(&root.0, "cat", &key("cat", ""), &[]);
    let (mut a, ctx) = start(&root.0);
    let states: Vec<KitKeyState> = a.kit_keys().into_iter().map(|(_, s)| s).collect();
    assert_eq!(
        states,
        [
            KitKeyState::OtherLayout("Nowhere".into()),
            KitKeyState::Works,
            KitKeyState::Taken("bee.block (The bee)".into()),
        ]
    );
    assert_eq!(pressed(&mut a, &ctx), ["bee.block"]);
    a.layouts.current = "Nowhere".into();
    assert_eq!(pressed(&mut a, &ctx), ["ant.block"]);
}

#[test]
fn a_kits_pie_opens_on_its_key() {
    let _turn = turn();
    let root = tempfile_root::Root(data_root());
    put_kit(
        &root.0,
        "toy",
        &format!(
            "[[form]]\nfile = \"forms/pie.json\"\n\n[[keymap]]\nline = \"operandi.pie.open kit.toy.pie\"\nchord = \"{FREE}\"\n"
        ),
        &[("pie.json", &form("kit.toy.pie", "\"style\":\"pie\","))],
    );
    let (mut a, ctx) = start(&root.0);
    let (modifiers, key) = crate::input::chord(FREE).unwrap();
    let _ = ctx.run(
        egui::RawInput {
            modifiers,
            events: vec![Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            ..Default::default()
        },
        |ctx| {
            assert!(a.pie_keys(ctx), "{}", a.status);
        },
    );
    assert_eq!(a.pie.as_ref().unwrap().pie.name, "kit.toy.pie");
}

#[test]
fn a_kit_never_moves_a_pies_entries_and_says_when_it_is_full() {
    let _turn = turn();
    let root = tempfile_root::Root(data_root());
    put_kit(
        &root.0,
        "toy",
        "[[form]]\nfile = \"forms/pie.json\"\n",
        &[("pie.json", &form("kit.toy.pie", &slot("pie.view")))],
    );
    let (a, _ctx) = start(&root.0);
    let shipped = a.forms.get("pie.view").unwrap();
    let plain = crate::pie_forms::pie_from_form(&a.forms, shipped);
    assert_eq!(a.pie_named("pie.view").unwrap(), plain);
    let (_, problem) = &a.kits.problems[0];
    assert!(problem.contains("no room"), "{problem}");
}

#[test]
fn a_bad_form_or_key_is_a_problem_in_the_kit_manager_and_the_rest_still_works() {
    let _turn = turn();
    let root = tempfile_root::Root(data_root());
    let tables = [
        "missing", "broken", "alien", "stranger", "mac", "tab", "good",
    ]
    .map(|f| format!("[[form]]\nfile = \"forms/{f}.json\"\n"))
    .join("\n");
    let key = |chord: &str, more: &str| {
        format!("[[keymap]]\nline = \"{LINE}\"\nchord = \"{chord}\"\n{more}\n")
    };
    let tables = format!(
        "{}{}{}{}",
        tables.replace(
            "tab.json\"\n",
            "tab.json\"\ntab = \"T\"\ntool_set = \"Attic\"\n"
        ),
        key("Nonsense", ""),
        key("Escape", ""),
        key(FREE, "panel = \"moon\"\n"),
    );
    put_kit(
        &root.0,
        "toy",
        &tables,
        &[
            ("broken.json", "{"),
            ("alien.json", &form("menu.item", "")),
            (
                "stranger.json",
                &form("kit.toy.stranger", &slot("kit.other.form")),
            ),
            (
                "mac.json",
                r#"{"version":1,"id":"kit.toy.mac","controls":[{"command":"toy.block","keyEquivalent":"s"}]}"#,
            ),
            ("tab.json", &form(TAB, "")),
            ("good.json", &form("kit.toy.menu", &slot("menu.item"))),
        ],
    );
    let (a, _ctx) = start(&root.0);
    let problems: Vec<&str> = a.kits.problems.iter().map(|(_, p)| p.as_str()).collect();
    for part in [
        "forms/missing.json",
        "forms/broken.json",
        "must start with kit.toy.",
        "names kit.other.form",
        "[[keymap]]",
        "Attic",
        "Nonsense",
        "Escape is",
        "moon",
    ] {
        assert_eq!(
            problems.iter().filter(|p| p.contains(part)).count(),
            1,
            "{part}: {problems:#?}"
        );
    }
    assert_eq!(problems.len(), 9, "{problems:#?}");
    assert!(in_menu(&a), "the good form still shows");
    // Operandi's own Item menu is untouched by the one that took its id.
    assert!(a.forms.is_operandis("menu.item") && a.forms.kit_form("menu.item").is_none());
}

/// Turning a kit off finds the open tab again by its form, not its place.
#[test]
fn the_persons_tabs_and_the_kits_dont_mix_up() {
    let _turn = turn();
    let (_root, mut a, ctx) = toy();
    a.category = a.tab_named(&format!("form:{TAB}")).unwrap();
    a.execute("operandi.toolbox.addTab form:toolbox.duplicate set:Model");
    let mine = a.category;
    assert_eq!(a.tab_form(mine), "toolbox.duplicate");
    assert!(has_tab(&a));
    // The kit's tab moved to a set of the person's choosing shows once.
    a.execute(&format!("operandi.toolbox.addTab form:{TAB} set:UV"));
    assert!(!has_tab(&a));
    assert!(a.set_tabs(ToolSet::Uv).contains(&a.category));
    a.execute("operandi.kit.disable id:toy");
    assert_eq!(a.set_tabs(ToolSet::Uv), ToolSet::Uv.tabs());
    a.execute(&format!("operandi.toolbox.removeTab form:{TAB}"));
    a.execute("operandi.kit.enable id:toy");
    assert!(has_tab(&a));
    frames(&mut a, &ctx, 2);
}

#[test]
fn the_input_map_and_kit_manager_draw_with_kit_keys() {
    let _turn = turn();
    let (_root, mut a, ctx) = toy();
    a.open_input_map();
    frames(&mut a, &ctx, 2);
    a.execute(&format!(
        "operandi.key.bind key:{FREE} command:{{Add Locator}}"
    ));
    a.execute("operandi.kit.manager");
    frames(&mut a, &ctx, 2);
}
