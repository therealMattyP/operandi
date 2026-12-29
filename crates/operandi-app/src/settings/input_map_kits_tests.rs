//! Kits' commands in the Input Map (input_map_kits.rs): found by label and
//! by command, given a key like any action, and kept while the kit is off.
use crate::input_devices::key_dispatch::KeyPress;
use crate::input_map_editor::{Recording, Scope};
use crate::kits::kit_interface_tests::{put_kit, start, tempfile_root::Root, turn};
use crate::layouts_tests::data_root;
use crate::tests::{draw, pointer};
use crate::*;
use egui::accesskit::{self, Role};

const LINE: &str = "toy.fasten";
const LABEL: &str = "Nail It (The toy)";
/// A chord nothing in the factory map has.
const FREE: &str = "Ctrl+Alt+Shift+K";

/// A kit whose menu names its command, and also lists one of Operandi's.
fn toy() -> (Root, Operandi, Context) {
    let root = Root(data_root());
    let tables = format!(
        "[[command]]\nname = \"{LINE}\"\nhelp = \"Adds a mesh.\"\n\
         example = \"{LINE}\"\nrun = [\"mesh.new name:Nail\"]\n\n\
         [[menu]]\npath = \"Toy/Nail It\"\ncommand = \"{LINE}\"\n\n\
         [[menu]]\npath = \"Toy/New Layer\"\ncommand = \"mesh.new\"\n"
    );
    put_kit(&root.0, "toy", &tables, &[]);
    let (a, ctx) = start(&root.0);
    ctx.enable_accesskit();
    assert!(a.kits.problems.is_empty(), "{:?}", a.kits.problems);
    (root, a, ctx)
}

fn frame(a: &mut Operandi, ctx: &Context, events: Vec<Event>) -> Vec<accesskit::Node> {
    draw(a, ctx, vec2(1440., 1000.), events)
        .platform_output
        .accesskit_update
        .expect("AccessKit enabled")
        .nodes
        .into_iter()
        .map(|(_, n)| n)
        .collect()
}

/// Whether the Input Map, searched for `text`, shows the kit's command.
fn finds(a: &mut Operandi, ctx: &Context, text: &str) -> bool {
    a.input_map_ui.search = text.into();
    frame(a, ctx, vec![]);
    let nodes = frame(a, ctx, vec![]);
    let says = |n: &accesskit::Node| n.label() == Some(LABEL) || n.value() == Some(LABEL);
    nodes.iter().any(says)
}

/// Clicks the first enabled button labelled `label`.
fn click(a: &mut Operandi, ctx: &Context, label: &str) {
    frame(a, ctx, vec![]);
    let nodes = frame(a, ctx, vec![]);
    let node = nodes
        .iter()
        .find(|n| n.role() == Role::Button && n.label() == Some(label) && !n.is_disabled())
        .unwrap_or_else(|| panic!("{label} button"));
    let b = node.bounds().expect("bounds");
    let at = pos2(((b.x0 + b.x1) / 2.) as f32, ((b.y0 + b.y1) / 2.) as f32);
    frame(a, ctx, vec![Event::PointerMoved(at)]);
    frame(a, ctx, vec![pointer(at, true, Modifiers::NONE)]);
    frame(a, ctx, vec![pointer(at, false, Modifiers::NONE)]);
}

/// What pressing [`FREE`] runs.
fn pressed(a: &mut Operandi, ctx: &Context) -> Vec<String> {
    let scope = a.key_scope(ctx);
    let (modifiers, key) = input::chord(FREE).unwrap();
    let press = KeyPress {
        key,
        modifiers,
        digit: false,
        location: None,
    };
    a.key_event_commands(&scope, press)
}

#[test]
fn a_kits_command_is_found_by_label_and_by_command() {
    let _turn = turn();
    let (_root, mut a, ctx) = toy();
    a.open_input_map();
    for text in ["nail it", "NAIL", "toy.fasten", "the toy"] {
        assert!(finds(&mut a, &ctx, text), "{text}");
    }
    assert!(!finds(&mut a, &ctx, "bevel"));
    // A layout's keys list it too, where Jason looked.
    a.input_map_ui.scope = Scope::Layout;
    assert!(finds(&mut a, &ctx, "nail it"));
    // Operandi's own command on the kit's menu isn't the kit's.
    assert!(!a.input_map_ui.kit_lines.contains_key("mesh.new"));
    // Turned off while the window is open, it goes.
    a.execute("operandi.kit.disable id:toy");
    assert!(!finds(&mut a, &ctx, "nail it"));
}

#[test]
fn a_key_pressed_for_a_kits_command_runs_it_and_is_kept() {
    let _turn = turn();
    let (root, mut a, ctx) = toy();
    a.open_input_map();
    assert!(finds(&mut a, &ctx, "nail it"));
    click(&mut a, &ctx, "—");
    assert_eq!(
        a.input_map_ui.recording,
        Some(Recording::Action(LINE.into()))
    );
    let (modifiers, key) = input::chord(FREE).unwrap();
    let press = Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    frame(&mut a, &ctx, vec![press]);
    assert_eq!(a.status, format!("{LABEL}: {FREE} (not saved yet)"));
    click(&mut a, &ctx, "Save Input Map");
    assert_eq!(a.status, "Input map saved");
    assert_eq!(pressed(&mut a, &ctx), [LINE]);

    // After a restart, by key, and by its key.
    let (mut b, ctx) = start(&root.0);
    ctx.enable_accesskit();
    // As the app does at its start.
    b.global_keys = input::load_keys(&b.environment.paths().input_map());
    b.refresh_bindings();
    assert_eq!(pressed(&mut b, &ctx), [LINE]);
    b.open_input_map();
    assert!(finds(&mut b, &ctx, FREE));
    b.input_map_ui.view = crate::settings::input_map_views::View::ByKey;
    assert!(finds(&mut b, &ctx, "nail it"));
}

#[test]
fn a_kits_command_warns_about_a_key_in_use() {
    let _turn = turn();
    let (_root, mut a, _ctx) = toy();
    a.open_input_map();
    a.assign(LINE, "R".into());
    assert_eq!(a.input_map_ui.clash.as_ref().unwrap().others, ["Scale"]);
}

#[test]
fn the_key_of_a_kit_that_is_off_stays_in_the_list() {
    let _turn = turn();
    let (_root, mut a, ctx) = toy();
    a.open_input_map();
    a.assign(LINE, FREE.into());
    a.save_input_map();
    a.execute("operandi.kit.disable id:toy");
    a.open_input_map();
    assert!(a.input_map_actions().contains(&LINE.to_owned()));
    assert!(a.input_map_works_in(LINE).contains("kit is off"));
    // Saving other changes keeps it, and it works when the kit is back.
    a.assign("Move", "Ctrl+Alt+Shift+M".into());
    a.save_input_map();
    a.execute("operandi.kit.enable id:toy");
    assert_eq!(pressed(&mut a, &ctx), [LINE]);
    a.open_input_map();
    assert_eq!(a.action_label(LINE), LABEL);
    assert!(!a.input_map_works_in(LINE).contains("off"));
}

#[test]
fn a_layout_can_have_its_own_key_for_a_kits_command() {
    let _turn = turn();
    let (_root, mut a, ctx) = toy();
    a.open_input_map();
    a.input_map_ui.scope = Scope::Layout;
    a.assign(LINE, FREE.into());
    assert_eq!(a.input_map_shown()[LINE], FREE);
    a.save_input_map();
    assert_eq!(pressed(&mut a, &ctx), [LINE]);
    a.execute("layout.restore UV");
    frame(&mut a, &ctx, vec![]);
    assert!(pressed(&mut a, &ctx).is_empty());
    // From a script, in any case.
    a.execute(&format!(
        "operandi.layout.setKey action:TOY.fasten key:{FREE}"
    ));
    assert_eq!(pressed(&mut a, &ctx), [LINE], "{}", a.status);
}
