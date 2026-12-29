//! The places kits add to beyond menus and the toolbox (docs/KITS.md):
//! their own pictures on buttons (kit_icons.rs), the slot at the end of
//! the mode bar (mode_bar_kits.rs) and sections in Properties
//! (kit_property_ui.rs).
use super::kit_icons;
use super::kit_interface_tests::{put_kit, start, tempfile_root::Root, turn};
use crate::form::command_form::Control;
use crate::layouts_tests::data_root;
use crate::tests::{draw, pointer};
use crate::window_layout::mode_bar_overflow::ModeBarPart;
use crate::*;
use operandi_core::editor::kit_edit::{Edit, EditPlan, PackageRecord};
use operandi_core::kits::kit_folder::KitState;
use operandi_core::kits::kit_get::sha256_hex;
use operandi_core::kits::kit_manifest::this_platform;
use operandi_core::kits::kit_setting_rows::SettingDecl;
use operandi_core::kits::kit_worker_package::LOCK_FILE;
use operandi_kit_api::identity::ItemId;
use serde_json::json;
use std::path::Path;

/// Wide enough for the whole mode bar (narrow_window_tests.rs).
const SIZE: Vec2 = vec2(2200., 1000.);
const SQUARE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><rect width="24" height="24" fill="#c84"/></svg>"##;
const WIDE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="24"/>"#;

/// A form of the toy's with one button running its command.
fn form(id: &str, rest: &str, control: &str) -> String {
    format!(
        "{{\"version\":1,\"id\":\"kit.toy.{id}\",\"label\":\"Toy\",{rest}\"controls\":[{{\"command\":\"toy.block\",\"label\":\"Add Block\",{control}\"noLabel\":true}}]}}"
    )
}

fn settle(a: &mut Operandi, ctx: &Context) {
    for _ in 0..4 {
        draw(a, ctx, SIZE, vec![]);
    }
}

fn click(a: &mut Operandi, ctx: &Context, key: &str) {
    settle(a, ctx);
    let at = a
        .form_rects
        .get(key)
        .unwrap_or_else(|| panic!("{key} isn't drawn"))
        .center();
    click_at(a, ctx, at);
}

fn click_at(a: &mut Operandi, ctx: &Context, at: Pos2) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(a, ctx, SIZE, vec![pointer(at, true, Modifiers::NONE)]);
    draw(a, ctx, SIZE, vec![pointer(at, false, Modifiers::NONE)]);
    draw(a, ctx, SIZE, vec![]);
}

fn write(data: &Path, name: &str, bytes: impl AsRef<[u8]>) {
    let path = data.join("Kits/toy").join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

// ---------------------------------------------------------------- pictures

#[test]
fn a_kits_own_picture_shows_on_its_toolbox_button() {
    let _turn = turn();
    let root = Root(data_root());
    write(&root.0, "icons/block.svg", SQUARE);
    put_kit(
        &root.0,
        "toy",
        "[[form]]\nfile = \"forms/tab.json\"\ntab = \"Toy Tab\"\n",
        &[(
            "tab.json",
            &form("tab", "", "\"iconFile\":\"icons/block.svg\","),
        )],
    );
    let (mut a, ctx) = start(&root.0);
    assert!(a.kits.problems.is_empty(), "{:?}", a.kits.problems);
    a.category = a.tab_named("form:kit.toy.tab").unwrap();
    settle(&mut a, &ctx);
    let path = a.forms.get("kit.toy.tab").unwrap().controls[0]
        .icon_file
        .clone()
        .unwrap();
    assert!(Path::new(&path).is_absolute(), "{path}");
    assert!(a.workbench_icon_loaded(&path), "drawn with its picture");
    let count = a.editor.scene.items.len();
    click(&mut a, &ctx, "toy.block");
    assert_eq!(a.editor.scene.items.len(), count + 1, "{}", a.status);
}

#[test]
fn a_picture_that_cannot_show_says_why_and_its_button_stays() {
    let _turn = turn();
    let root = Root(data_root());
    let secret = root.0.join("secret.svg");
    std::fs::write(&secret, SQUARE).unwrap();
    write(&root.0, "wide.svg", WIDE);
    write(&root.0, "notes.txt", "hello");
    write(&root.0, "broken.png", "hello");
    write(&root.0, "twin.svg", SQUARE);
    write(&root.0, "twin.light.svg", WIDE);
    #[cfg(unix)]
    std::os::unix::fs::symlink(&secret, root.0.join("Kits/toy/link.svg")).unwrap();
    let cases = [
        ("wide.svg", "must be square"),
        ("gone.svg", "no such file"),
        ("notes.txt", ".png, .jpg or .svg"),
        ("broken.png", "can't show"),
        ("../../secret.svg", "inside the kit folder"),
        ("twin.svg", "twin.light.svg"),
        #[cfg(unix)]
        ("link.svg", "inside the kit folder"),
    ];
    let names: Vec<String> = (0..cases.len()).map(|i| format!("f{i}.json")).collect();
    let texts: Vec<String> = cases
        .iter()
        .enumerate()
        .map(|(i, (name, _))| form(&format!("f{i}"), "", &format!("\"iconFile\":\"{name}\",")))
        .collect();
    let tables: Vec<String> = names
        .iter()
        .map(|n| format!("[[form]]\nfile = \"forms/{n}\"\n"))
        .collect();
    let files: Vec<(&str, &str)> = names
        .iter()
        .zip(&texts)
        .map(|(n, t)| (n.as_str(), t.as_str()))
        .collect();
    put_kit(&root.0, "toy", &tables.join("\n"), &files);
    let (a, _ctx) = start(&root.0);
    assert_eq!(a.kits.problems.len(), cases.len(), "{:#?}", a.kits.problems);
    for (i, (name, says)) in cases.iter().enumerate() {
        let (_, problem) = &a.kits.problems[i];
        assert!(problem.contains(says), "{name}: {problem}");
        let control = &a.forms.get(&format!("kit.toy.f{i}")).unwrap().controls[0];
        assert_eq!(control.icon_file, None);
    }
}

#[test]
fn light_colours_show_the_light_picture_when_there_is_one() {
    let root = Root(data_root());
    write(&root.0, "a.png", "");
    write(&root.0, "a.light.png", "");
    write(&root.0, "b.png", "");
    let dir = root.0.join("Kits/toy");
    let shown = |name: &str, light| kit_icons::for_colours(&dir.join(name), light);
    assert_eq!(shown("a.png", false), dir.join("a.png"));
    assert_eq!(shown("a.png", true), dir.join("a.light.png"));
    assert_eq!(shown("b.png", true), dir.join("b.png"));
}

/// A button that starts a kit's tool wears the tool's picture, unless it
/// has an icon of its own.
#[test]
fn a_kits_tool_brings_its_picture_to_every_button() {
    const CODE: &str = "def run(mesh, values, context): pass\n";
    let _turn = turn();
    let root = Root(data_root());
    let tool = |id: &str, icon: &str| {
        format!(
            "[[tool]]\nid = \"{id}\"\nlabel = \"{id}\"\nevaluate = \"run\"\nicon = \"{icon}\"\n"
        )
    };
    let manifest = format!(
        "[kit]\nid = \"toy\"\nname = \"Toy\"\nversion = \"1.0.0\"\napi_version = 4\n\
         licence = \"MIT\"\n[runtime]\npython = \"run.py\"\n{}{}",
        tool("press", "press.svg"),
        tool("wide", "wide.svg")
    );
    write(&root.0, "kit.toml", manifest);
    let mut lock = format!(
        "target = \"{}\"\npython_tag = \"cpython-313\"\n",
        this_platform()
    );
    for (name, text) in [("run.py", CODE), ("press.svg", SQUARE), ("wide.svg", WIDE)] {
        write(&root.0, name, text);
        let sum = sha256_hex(text.as_bytes());
        lock += &format!(
            "[[file]]\npath = \"{name}\"\nsha256 = \"{sum}\"\nversion = \"1.0.0\"\nlicence = \"MIT\"\n"
        );
    }
    write(&root.0, LOCK_FILE, lock);
    let (mut a, _ctx) = start(&root.0);
    let found = operandi_core::kits::kit_folder::discover(&root.0.join("Kits"));
    assert!(found[0].manifest.is_ok(), "{:?}", found[0].manifest);
    let mut state = KitState::default();
    assert!(a.sync_kit_tool_pictures(&found, &state).is_empty());
    assert!(a.kit_ui.tool_pictures.is_empty(), "the kit is off");

    state.checked.insert("toy".into());
    let problems = a.sync_kit_tool_pictures(&found, &state);
    let [(kit, why)] = &problems[..] else {
        panic!("{problems:?}");
    };
    assert_eq!(kit, "toy");
    assert!(why.contains("Tool wide") && why.contains("square"), "{why}");

    let button = |command: &str, icon: Option<&str>, file: Option<&str>| Control {
        command: Some(command.into()),
        icon: icon.map(str::to_owned),
        icon_file: file.map(str::to_owned),
        ..Default::default()
    };
    let press = root.0.join("Kits").join("toy").join("press.svg");
    let press = press.display().to_string();
    let wears = |c: Control| a.control_picture_file(&c);
    let line = "tool.set kit.Toy.press on";
    assert_eq!(wears(button(line, None, None)), Some(press));
    assert_eq!(wears(button(line, Some("cube"), None)), None);
    let own = wears(button(line, None, Some("own.png")));
    assert_eq!(own.as_deref(), Some("own.png"));
    assert_eq!(wears(button("tool.set kit.toy.wide on", None, None)), None);
    assert_eq!(wears(button("tool.set xfrm.move on", None, None)), None);
}

// ---------------------------------------------------------------- mode bar

const BAR: &str = "\"style\":\"horizontal\",\"slot\":{\"form\":\"bar.mode\",\"at\":\"tail\"},";

fn put_bar(data: &Path, control: &str) {
    write(data, "block.svg", SQUARE);
    put_kit(
        data,
        "toy",
        "[[form]]\nfile = \"forms/bar.json\"\n",
        &[("bar.json", &form("bar", BAR, control))],
    );
}

fn part(a: &Operandi, part: ModeBarPart) -> Option<Rect> {
    let key = format!("part:{}", part.name());
    a.layouts.mode_bar_rects.get(&key).copied()
}

#[test]
fn a_kits_button_sits_at_the_end_of_the_mode_bar_and_goes_with_it() {
    let _turn = turn();
    let root = Root(data_root());
    put_bar(&root.0, "\"iconFile\":\"block.svg\",");
    let (mut a, ctx) = start(&root.0);
    assert!(a.kits.problems.is_empty(), "{:?}", a.kits.problems);
    settle(&mut a, &ctx);
    let kits = part(&a, ModeBarPart::Kits).expect("the kit's button");
    let before = part(&a, ModeBarPart::Render).unwrap();
    let clock = part(&a, ModeBarPart::Timeline).unwrap();
    assert!(before.right() <= kits.left() && kits.right() <= clock.left());
    let count = a.editor.scene.items.len();
    // Past the separator, on the button.
    click_at(&mut a, &ctx, kits.right_center() - vec2(8., 0.));
    assert_eq!(a.editor.scene.items.len(), count + 1, "{}", a.status);

    a.execute("operandi.kit.showInInterface id:toy show:false");
    a.layouts.mode_bar_rects.clear();
    settle(&mut a, &ctx);
    assert_eq!(part(&a, ModeBarPart::Kits), None);
    assert!(part(&a, ModeBarPart::Render).is_some());
}

/// The bar is the same with a kit that adds nothing to it as with none.
#[test]
fn an_empty_slot_leaves_no_trace_on_the_mode_bar() {
    let _turn = turn();
    let root = Root(data_root());
    let (mut a, ctx) = start(&root.0);
    settle(&mut a, &ctx);
    assert!(a.forms.is_operandis("bar.mode"));
    assert!(!a.mode_bar_has_kits());
    assert_eq!(part(&a, ModeBarPart::Kits), None);
}

#[test]
fn a_kits_buttons_never_push_operandis_off_the_mode_bar() {
    let _turn = turn();
    let root = Root(data_root());
    put_bar(&root.0, "\"iconFile\":\"block.svg\",");
    let (mut a, ctx) = start(&root.0);
    for width in [700., 900., 1100., 1300., 1500., 1700., 1920., 2100.] {
        let at = |a: &mut Operandi| {
            for _ in 0..4 {
                draw(a, &ctx, vec2(width, 800.), vec![]);
            }
            a.layouts.mode_bar_hidden.clone()
        };
        a.execute("operandi.kit.showInInterface id:toy show:false");
        let without = at(&mut a);
        a.execute("operandi.kit.showInInterface id:toy");
        let with = at(&mut a);
        // Whatever is hidden, the kit's part went first.
        let mut expected = without.clone();
        if !with.is_empty() {
            expected.push(ModeBarPart::Kits);
        }
        assert_eq!(with, expected, "{width}");
    }
}

#[test]
fn a_picture_only_button_has_its_name_in_the_bars_menu() {
    let _turn = turn();
    let root = Root(data_root());
    put_bar(&root.0, "\"iconFile\":\"block.svg\",");
    let (mut a, ctx) = start(&root.0);
    assert!(a.kits.problems.is_empty(), "{:?}", a.kits.problems);
    settle(&mut a, &ctx);
    let on_bar = part(&a, ModeBarPart::Kits).expect("on the bar");
    let narrow = vec2(1100., 800.);
    for _ in 0..4 {
        draw(&mut a, &ctx, narrow, vec![]);
    }
    let more = a.layouts.mode_bar_overflow_rect.expect("the » button");
    for down in [true, false] {
        draw(
            &mut a,
            &ctx,
            narrow,
            vec![pointer(more.center(), down, Modifiers::NONE)],
        );
    }
    for _ in 0..3 {
        draw(&mut a, &ctx, narrow, vec![]);
    }
    let in_menu = a
        .layouts
        .mode_bar_menu_parts
        .iter()
        .find(|(p, _)| *p == ModeBarPart::Kits)
        .expect("in the menu")
        .1;
    assert!(
        in_menu.width() > on_bar.width() + 20.,
        "{in_menu:?} {on_bar:?}"
    );
}

#[test]
fn a_greyed_bar_button_does_nothing() {
    let _turn = turn();
    let root = Root(data_root());
    let bar = form("bar", BAR, "").replace("toy.block", "toy.weave");
    put_kit(
        &root.0,
        "toy",
        &format!("{FUSSY}[[form]]\nfile = \"forms/bar.json\"\n"),
        &[("bar.json", &bar)],
    );
    let (mut a, ctx) = start(&root.0);
    a.run(Command::Mode(Mode::Edge));
    assert!(!a.line_enabled("toy.weave"));
    let before = a.editor.scene.clone();
    settle(&mut a, &ctx);
    let kits = part(&a, ModeBarPart::Kits).expect("drawn, in grey");
    click_at(&mut a, &ctx, kits.right_center() - vec2(8., 0.));
    assert_eq!(a.editor.scene, before);
}

// -------------------------------------------------------------- Properties

/// A command that is grey outside Polygons mode.
const FUSSY: &str = r#"
[[command]]
name = "toy.weave"
help = "Weaves."
example = "toy.weave"
run = ["mesh.new name:Weave"]
needs = { modes = ["polygon"] }

"#;

const SECTIONS: &str = r#"
[[setting]]
key = "live"
label = "Live"
kind = "check"

[[properties]]
target = "item:light"
tab = "Toy"
label = "Cable"
[[properties.field]]
channel = "visCamera"
label = "Seen by Camera"
kind = "check"
[[properties.field]]
channel = "toy.cable.on"
label = "Has a Cable"
kind = "check"
[[properties.field]]
channel = "crank"
label = "Crank"
kind = "check"
[[properties.field]]
setting = "live"
[[properties.button]]
label = "Name It"
command = "toy.block"
icon = "block.svg"

[[properties]]
target = "item:mesh"
tab = "Mesh"
label = "Weave"
when = "toy.weave"
[[properties.button]]
label = "Add"
command = "toy.block"

[[properties]]
target = "tool:Bevel"
label = "Toy Bevel"
[[properties.field]]
setting = "live"
"#;

fn toy_sections(root: &Root) -> (Operandi, Context) {
    write(&root.0, "block.svg", SQUARE);
    put_kit(&root.0, "toy", &format!("{FUSSY}{SECTIONS}"), &[]);
    let (a, ctx) = start(&root.0);
    assert!(a.kits.problems.is_empty(), "{:?}", a.kits.problems);
    (a, ctx)
}

fn key(section: &str, what: &str) -> String {
    format!("kit-properties:toy/{section}/{what}")
}

/// A light, selected, with its kit tab open.
fn on_a_light(a: &mut Operandi, ctx: &Context) -> u64 {
    a.execute("item.create light.point");
    a.properties_tab = "Toy".into();
    settle(a, ctx);
    a.editor.scene.active().unwrap().id
}

/// A cube in the active mesh.
fn fill(a: &mut Operandi) {
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0)
            .unwrap()
            .into();
    a.editor.synchronize_identities().unwrap();
    a.run(Command::Mode(Mode::Polygon));
}

fn channel(a: &Operandi, item: u64, name: &str) -> String {
    let target = operandi_core::channels::Target::Item(item);
    operandi_core::channels::get(&a.editor.scene, target, name).unwrap()
}

/// Clicks a check row's box.
fn tick(a: &mut Operandi, ctx: &Context, row: &str) {
    click(a, ctx, row);
}

#[test]
fn a_kits_tab_edits_the_item_in_one_undo_step_and_the_change_is_saved() {
    let _turn = turn();
    let root = Root(data_root());
    let (mut a, ctx) = toy_sections(&root);
    let id = on_a_light(&mut a, &ctx);
    assert_eq!(a.kit_property_tabs(), ["Toy"]);
    let was = channel(&a, id, "visCamera");
    let steps = a.editor.history.undo.len();
    tick(&mut a, &ctx, &key("Cable", "visCamera"));
    let now = channel(&a, id, "visCamera");
    assert_ne!(now, was, "{}", a.status);
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    let saved = operandi_core::persistence::encode(&a.editor.scene).unwrap();
    let opened = operandi_core::persistence::decode(&saved).unwrap();
    assert_eq!(opened.item(id), a.editor.scene.item(id));
    a.execute("Undo");
    assert_eq!(channel(&a, id, "visCamera"), was);
    a.execute("Redo");
    assert_eq!(channel(&a, id, "visCamera"), now);

    let count = a.editor.scene.items.len();
    click(&mut a, &ctx, &key("Cable", "Name It"));
    assert_eq!(a.editor.scene.items.len(), count + 1);
}

#[test]
fn a_channel_the_item_lacks_is_grey_until_it_has_it() {
    let _turn = turn();
    let root = Root(data_root());
    let (mut a, ctx) = toy_sections(&root);
    let id = on_a_light(&mut a, &ctx);
    let before = a.editor.scene.clone();
    tick(&mut a, &ctx, &key("Cable", "toy.cable.on"));
    tick(&mut a, &ctx, &key("Cable", "crank"));
    assert_eq!(a.editor.scene, before);

    // The kit's own data on the item (API 4)...
    let plan = EditPlan {
        operations: vec![Edit::Attach {
            item: ItemId(id),
            package: "toy.cable".into(),
            record: PackageRecord::new(1, json!({"on": false})),
        }],
    };
    plan.replay(&mut a.editor).unwrap();
    tick(&mut a, &ctx, &key("Cable", "toy.cable.on"));
    assert_eq!(channel(&a, id, "toy.cable.on"), "true", "{}", a.status);
    a.execute("Undo");
    assert_eq!(channel(&a, id, "toy.cable.on"), "false");
    // A choice goes by the channel's word for it, not by its place here.
    let row = SettingDecl {
        key: "value".into(),
        label: "Order".into(),
        kind: "choice".into(),
        default: None,
        min: None,
        max: None,
        choices: vec!["XYZ".into(), "XZY".into()],
        extensions: vec![],
        folder: false,
        hint: None,
        section: None,
    };
    let _ = ctx.run(Default::default(), |ctx| {
        CentralPanel::default().show(ctx, |ui| {
            a.set_kit_section_channel(ui, id, "rotOrder", &row, &json!(1), false);
        });
    });
    assert_eq!(channel(&a, id, "rotOrder"), "XZY", "{}", a.status);
    // ...and a user channel.
    a.execute(&format!(
        "operandi.rig.userChannelAdd item:{id} name:crank type:boolean default:0"
    ));
    tick(&mut a, &ctx, &key("Cable", "crank"));
    assert_eq!(channel(&a, id, "crank"), "1", "{}", a.status);
}

#[test]
fn a_locked_items_rows_are_grey() {
    let _turn = turn();
    let root = Root(data_root());
    let (mut a, ctx) = toy_sections(&root);
    let id = on_a_light(&mut a, &ctx);
    a.editor.scene.item_mut(id).unwrap().common.assembly.lock =
        operandi_core::item_common::Choice::Yes;
    assert!(a.editor.scene.item(id).unwrap().is_locked());
    let before = a.editor.scene.clone();
    tick(&mut a, &ctx, &key("Cable", "visCamera"));
    assert_eq!(a.editor.scene, before);
}

#[test]
fn a_setting_row_is_the_same_value_as_the_preference() {
    let _turn = turn();
    let root = Root(data_root());
    let (mut a, ctx) = toy_sections(&root);
    on_a_light(&mut a, &ctx);
    let steps = a.editor.history.undo.len();
    tick(&mut a, &ctx, &key("Cable", "live"));
    a.execute("pref.value kit.toy.live ?");
    assert_eq!(a.status, "true");
    assert_eq!(a.editor.history.undo.len(), steps, "not part of the scene");
}

#[test]
fn sections_show_for_their_kind_of_item_and_go_with_the_kit() {
    let _turn = turn();
    let root = Root(data_root());
    let (mut a, ctx) = toy_sections(&root);
    // Nothing selected: nothing shown, nothing breaks.
    a.editor.scene.selection.item = None;
    settle(&mut a, &ctx);
    assert!(a.kit_property_tabs().is_empty());
    on_a_light(&mut a, &ctx);
    a.execute("mesh.new");
    // The mesh section waits for its `when`, in a tab meshes have.
    a.properties_tab = "Mesh".into();
    a.run(Command::Mode(Mode::Edge));
    settle(&mut a, &ctx);
    assert!(a.kit_property_tabs().is_empty());
    assert!(!a.form_rects.contains_key(&key("Weave", "Add")));
    a.run(Command::Mode(Mode::Polygon));
    settle(&mut a, &ctx);
    assert!(a.form_rects.contains_key(&key("Weave", "Add")));

    on_a_light(&mut a, &ctx);
    assert_eq!(a.kit_property_tabs(), ["Toy"]);
    a.execute("operandi.kit.showInInterface id:toy show:false");
    assert!(a.kit_property_tabs().is_empty());
    settle(&mut a, &ctx);
    a.execute("operandi.kit.showInInterface id:toy");
    assert_eq!(a.kit_property_tabs(), ["Toy"]);
    a.execute("operandi.kit.disable id:toy");
    assert!(a.kit_ui.sections.is_empty());
}

#[test]
fn a_tools_section_shows_while_the_tool_is_on() {
    let _turn = turn();
    let root = Root(data_root());
    let (mut a, ctx) = toy_sections(&root);
    let row = key("Toy Bevel", "live");
    settle(&mut a, &ctx);
    assert!(!a.form_rects.contains_key(&row));
    fill(&mut a);
    a.execute("Bevel");
    assert!(a.line_state("Bevel").unwrap().on, "{}", a.status);
    settle(&mut a, &ctx);
    assert!(a.form_rects.contains_key(&row));
}

#[test]
fn an_unknown_tool_is_a_problem_and_a_button_gets_the_selected_items() {
    let _turn = turn();
    let root = Root(data_root());
    let button = "[[properties.button]]\nlabel = \"Go\"\ncommand = \"toy.block\"\n";
    put_kit(
        &root.0,
        "toy",
        &format!("[[properties]]\ntarget = \"tool:Kettle\"\nlabel = \"T\"\n{button}"),
        &[],
    );
    let (mut a, _ctx) = start(&root.0);
    assert!(a.kits.problems[0].1.contains("no tool Kettle"));
    a.execute("item.create light.point");
    let id = a.editor.scene.active().unwrap().id;
    assert_eq!(a.with_items("do {items}"), format!("do {id}"));
}

#[test]
fn material_section_follows_the_displayed_layer_and_renderer() {
    let _turn = turn();
    let root = Root(data_root());
    put_kit(
        &root.0,
        "toy",
        r#"
[[properties]]
target = "material"
renderer = "toy.fast"
label = "Finish"
[[properties.button]]
label = "Edit"
command = "toy.block"
"#,
        &[],
    );
    let (mut a, ctx) = start(&root.0);
    assert!(a.kits.problems.is_empty(), "{:?}", a.kits.problems);
    let row = key("Finish", "Edit");
    a.upper_frame.show_page(1);
    a.properties_tab = crate::material_layout::MATERIAL_REF_TAB.into();
    a.shading.selected = vec![4];
    settle(&mut a, &ctx);
    assert!(!a.form_rects.contains_key(&row));
    a.editor.scene.render.renderer = "toy.fast".into();
    settle(&mut a, &ctx);
    assert!(a.form_rects.contains_key(&row));
    for selection in [vec![3], vec![3, 4]] {
        a.shading.selected = selection;
        settle(&mut a, &ctx);
        assert!(!a.form_rects.contains_key(&row));
    }
}

#[test]
fn material_button_passes_exact_arguments_to_python() {
    use operandi_python::kit_jobs;
    let _turn = turn();
    kit_jobs::own_queue_on_this_thread();
    let root = Root(data_root());
    write(
        &root.0,
        "python/toy.py",
        "def inspect(layer=None, group=None, tag=None):\n    pass\n",
    );
    put_kit(
        &root.0,
        "toy",
        r#"
[python]
[[python.command]]
name = "inspect"
label = "Inspect"
args = ["layer", "group", "tag"]
[[properties]]
target = "material"
label = "Finish"
[[properties.button]]
label = "Inspect"
command = "toy.inspect"
material_context = true
"#,
        &[],
    );
    let (mut a, ctx) = start(&root.0);
    assert!(a.kits.problems.is_empty(), "{:?}", a.kits.problems);
    kit_jobs::forget("toy");
    let tag = r#"Bottle "Blue" {items} layer:8"#;
    let tree = &mut a.editor.scene.shader_tree;
    let layer = tree
        .ensure_material(tag, &operandi_core::Material::default())
        .unwrap();
    let group = tree.get(layer).unwrap().parent.unwrap();
    // Draw just the sections, so the app can't consume the job before we inspect it.
    let mut frame = |id, events| {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| a.kit_material_sections(ui, id));
        });
        a.form_rects[&key("Finish", "Inspect")].center()
    };
    for (id, args) in [
        (
            layer,
            json!({"layer":layer.to_string(), "group":group.to_string(), "tag":tag}),
        ),
        (4, json!({"layer":"4"})),
    ] {
        let at = frame(id, vec![]);
        frame(id, vec![Event::PointerMoved(at)]);
        frame(id, vec![pointer(at, true, Modifiers::NONE)]);
        frame(id, vec![pointer(at, false, Modifiers::NONE)]);
        let job = kit_jobs::next().expect("queued the Material button");
        let expected = kit_jobs::command_job("toy", "inspect", "", args.as_object().unwrap());
        assert_eq!(job.code, expected.code);
    }
}

/// The real kit loader registers the renderer. Supply its list response
/// directly so the test needs no helper executable or Python.
fn finish_kit(root: &Root) -> (Operandi, Context) {
    use operandi_core::kit_render::{self, RendererSetting, SettingKind, SettingValue};
    put_kit(&root.0, "toy", "", &[]);
    write(
        &root.0,
        "kit.toml",
        r#"
[kit]
id = "toy"
name = "Toy"
version = "1.0.0"
api_version = 3
licence = "MIT"
[[renderer]]
name = "fast"
label = "Fast"
[renderer.helper]
linux-x86_64 = "helper"
[[properties]]
target = "material"
label = "Finish"
renderer = "toy.fast"
material_map = "finishes"
[[properties.field]]
material = "polished"
label = "Polished"
kind = "check"
[[properties.field]]
material = "coat"
label = "Extra Coat"
kind = "check"
enabled_by = "polished"
[[properties.field]]
material = "edge"
label = "Edge"
kind = "choice"
choices = ["Both", "Outer", "Inner"]
[[properties.field]]
material = "radius"
label = "Radius"
kind = "distance"
min = 0.0
max = 1.0
"#,
    );
    write(&root.0, "helper", "");
    let (mut a, ctx) = start(&root.0);
    assert!(a.kits.problems.is_empty(), "{:?}", a.kits.problems);
    let mut renderer = kit_render::renderer("toy.fast").unwrap();
    renderer.settings.push(RendererSetting {
        color: None,
        key: "finishes".into(),
        label: "Finishes".into(),
        kind: SettingKind::String,
        default: SettingValue::Text("{}".into()),
    });
    renderer.settings.push(RendererSetting {
        color: None,
        key: "passes".into(),
        label: "Passes".into(),
        kind: SettingKind::Int,
        default: SettingValue::Int(1),
    });
    kit_render::set_kit_renderers(vec![renderer]);
    a.editor.scene.render.renderer = "toy.fast".into();
    (a, ctx)
}

fn tick_material_field(
    a: &mut Operandi,
    ctx: &Context,
    layer: operandi_core::shader_tree::NodeId,
    field: &str,
) {
    let mut frame = |events| {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| a.kit_material_sections(ui, layer));
        });
        a.form_rects[&key("Finish", field)].center()
    };
    let at = frame(vec![]);
    frame(vec![Event::PointerMoved(at)]);
    frame(vec![pointer(at, true, Modifiers::NONE)]);
    frame(vec![pointer(at, false, Modifiers::NONE)]);
}

#[test]
fn material_inline_fields_follow_tags_and_undo_and_reopen() {
    use operandi_core::{Material, kit_render, persistence};
    let _turn = turn();
    let root = Root(data_root());
    let (mut a, ctx) = finish_kit(&root);
    let tag = r#"Clear "Blue" {items} layer:8"#;
    let tree = &mut a.editor.scene.shader_tree;
    let first = tree.ensure_material(tag, &Material::default()).unwrap();
    let other = tree.ensure_material("Other", &Material::default()).unwrap();
    let steps = a.editor.history.undo.len();
    tick_material_field(&mut a, &ctx, 4, "polished");
    tick_material_field(&mut a, &ctx, first, "coat");
    assert_eq!(a.editor.history.undo.len(), steps);
    tick_material_field(&mut a, &ctx, first, "polished");
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    let values = |a: &Operandi| {
        let map = &a.editor.scene.render.renderer_settings["toy.fast"]["finishes"];
        serde_json::from_str::<serde_json::Value>(&map.to_string()).unwrap()
    };
    assert_eq!(values(&a), json!({(tag): {"polished": true}}));
    tick_material_field(&mut a, &ctx, first, "coat");
    tick_material_field(&mut a, &ctx, other, "coat");
    assert_eq!(a.editor.history.undo.len(), steps + 2);
    tick_material_field(&mut a, &ctx, other, "polished");
    let both = json!({(tag): {"polished":true, "coat":true}, "Other":{"polished":true}});
    assert_eq!(values(&a), both);
    a.execute("Undo");
    assert!(values(&a).get("Other").is_none());
    a.execute("Redo");
    assert_eq!(values(&a), both);
    let saved = persistence::encode(&a.editor.scene).unwrap();
    let opened = persistence::decode(&saved).unwrap();
    assert_eq!(
        opened.render.renderer_settings,
        a.editor.scene.render.renderer_settings
    );
    tick_material_field(&mut a, &ctx, other, "polished");
    tick_material_field(&mut a, &ctx, first, "coat");
    tick_material_field(&mut a, &ctx, first, "polished");
    assert!(a.editor.scene.render.renderer_settings.is_empty());
    kit_render::set_kit_renderers(Vec::new());
}

#[test]
fn material_inline_repairs_one_invalid_field_and_undo_restores_it() {
    use operandi_core::kit_render::{self, SettingValue};
    let _turn = turn();
    let root = Root(data_root());
    let (mut a, ctx) = finish_kit(&root);
    let layer = a
        .editor
        .scene
        .shader_tree
        .ensure_material("A", &Default::default())
        .unwrap();
    let mut values = json!({"A":{"polished":"bad","future":42},"B":{"polished":true}});
    a.editor
        .scene
        .render
        .renderer_settings
        .entry("toy.fast".into())
        .or_default()
        .insert("finishes".into(), SettingValue::Text(values.to_string()));
    let before = a.editor.scene.render.renderer_settings.clone();
    let steps = a.editor.history.undo.len();

    // Drawing the fallback must neither save it nor enable a dependent row.
    tick_material_field(&mut a, &ctx, layer, "coat");
    assert_eq!(a.editor.scene.render.renderer_settings, before);
    assert_eq!(a.editor.history.undo.len(), steps);
    tick_material_field(&mut a, &ctx, layer, "polished");
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    values["A"]["polished"] = json!(true);
    let after = a.editor.scene.render.renderer_settings.clone();
    let saved = after["toy.fast"]["finishes"].to_string();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&saved).unwrap(),
        values
    );
    a.execute("Undo");
    assert_eq!(a.editor.scene.render.renderer_settings, before);
    a.execute("Redo");
    assert_eq!(a.editor.scene.render.renderer_settings, after);
    kit_render::set_kit_renderers(Vec::new());
}

#[test]
fn material_map_keeps_unknown_values_and_refuses_bad_data() {
    use operandi_core::kit_render::{self, SettingValue};
    use operandi_core::kits::kit_material_map::MaterialMap;
    let _turn = turn();
    let root = Root(data_root());
    let (a, _ctx) = finish_kit(&root);
    let mut render = a.editor.scene.render.clone();
    let read = |s: &operandi_core::render_settings::RenderSettings| {
        MaterialMap::read(s, "toy", "finishes", Some("A"))
    };
    assert!(MaterialMap::read(&render, "other", "finishes", Some("A")).is_err());
    assert!(MaterialMap::read(&render, "toy", "missing", Some("A")).is_err());
    let manifest = std::fs::read_to_string(root.0.join("Kits/toy/kit.toml")).unwrap();
    let kit = operandi_core::kit_manifest::KitManifest::parse(&manifest).unwrap();
    let fields = &kit.properties[0].fields;
    let edge = fields[2].row().unwrap();
    let radius = fields[3].row().unwrap();
    assert!(
        read(&render)
            .unwrap()
            .edit(&render, &radius, &json!(1.1))
            .is_err()
    );
    for bad in ["broken", "[]", r#"{"A":true}"#] {
        render
            .renderer_settings
            .entry("toy.fast".into())
            .or_default()
            .insert("finishes".into(), SettingValue::Text(bad.into()));
        assert!(read(&render).is_err());
    }
    let old = json!({"A":{"future":42,"radius":"bad"},"B":{"edge":"Inner"}});
    render
        .renderer_settings
        .get_mut("toy.fast")
        .unwrap()
        .insert("finishes".into(), SettingValue::Text(old.to_string()));
    assert!(read(&render).unwrap().value(&radius).is_err());
    let after = read(&render)
        .unwrap()
        .edit(&render, &edge, &json!(1))
        .unwrap();
    let mut expected = old;
    expected["A"]["edge"] = json!("Outer");
    let saved = after.renderer_settings["toy.fast"]["finishes"].to_string();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&saved).unwrap(),
        expected
    );
    assert_eq!(read(&after).unwrap().value(&edge).unwrap(), json!(1));
    let map = read(&after).unwrap();
    assert!(map.edit(&after, &radius, &json!(1.1)).is_err());
    let fixed = read(&after)
        .unwrap()
        .edit(&after, &radius, &json!(0.25))
        .unwrap();
    assert_eq!(read(&fixed).unwrap().value(&radius).unwrap(), json!(0.25));
    let reset = read(&after)
        .unwrap()
        .edit(&after, &radius, &radius.default_value())
        .unwrap();
    let saved = reset.renderer_settings["toy.fast"]["finishes"].to_string();
    expected["A"].as_object_mut().unwrap().remove("radius");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&saved).unwrap(),
        expected
    );
    kit_render::set_kit_renderers(Vec::new());
}

#[test]
fn material_map_replaces_only_its_own_raw_render_row() {
    let _turn = turn();
    let root = Root(data_root());
    let (mut a, ctx) = finish_kit(&root);
    a.upper_frame.show_page(1);
    a.select_render_item();
    a.properties_tab = crate::render_item_ui::SETTINGS_TAB.into();
    settle(&mut a, &ctx);
    crate::ui_inventory::take_rects();
    draw(&mut a, &ctx, SIZE, vec![]);
    let rows = crate::ui_inventory::take_rects();
    operandi_core::kit_render::set_kit_renderers(Vec::new());
    assert!(rows.contains_key("Passes"), "{:?}", rows.keys());
    assert!(!rows.contains_key("Finishes"));
}
