//! A kit command without an argument it needs asks for it.
use super::kit_tutorial_tests::{KitApp, app_with_kit, kit_table_and_python_turns, temp};
use crate::*;
use eframe::egui::{Event, Key, Modifiers};

const KIT: &str = r#"
[kit]
id = "args_kit"
name = "Args"
version = "1.0.0"
api_version = 2
licence = "GPL-3.0-or-later"

[[command]]
name = "argsKit.makeOne"
help = "Adds an empty mesh."
run = ["mesh.new name:{name}"]
[[command.arg]]
name = "name"
type = "text"
label = "Mesh Name"
[[command.arg]]
name = "size"
type = "distance"
default = "10cm"
[[command.arg]]
name = "part"
type = "percent"
default = "25%"
[[command.arg]]
name = "turn"
type = "angle"
default = "30"
[[command.arg]]
name = "count"
type = "integer"
default = "3"
[[command.arg]]
name = "both"
type = "boolean"
default = "on"
[[command.arg]]
name = "kind"
type = "choice"
choices = ["Soft", "Quite Hard"]
default = "quite hard"

[[command]]
name = "argsKit.outer"
help = "Runs make without its name."
run = ["argsKit.makeOne"]
"#;

fn app(tag: &str) -> KitApp {
    let kit = temp(&format!("{tag}-kit")).join("args_kit");
    std::fs::create_dir_all(&kit).unwrap();
    std::fs::write(kit.join("kit.toml"), KIT).unwrap();
    app_with_kit("args_kit", tag, &kit)
}

fn press(a: &mut Operandi, key: Key) {
    let ctx = Context::default();
    let size = egui::vec2(1400., 900.);
    // The first frame of a dialog ignores Return (UIC-85).
    for _ in 0..2 {
        let _ = crate::tests::draw(a, &ctx, size, vec![]);
    }
    let event = Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    let _ = crate::tests::draw(a, &ctx, size, vec![event]);
}

fn last_name(a: &Operandi) -> &str {
    &a.editor.scene.items.iter().last().unwrap().name
}

#[test]
fn a_missing_argument_is_asked_for_and_remembered() {
    let _turns = kit_table_and_python_turns();
    let mut a = app("args-asked");
    let count = a.editor.scene.items.len();
    a.execute("argsKit.makeOne size:2m");
    assert_eq!(a.open_dialog(), Some("kit command's dialog"));
    assert_eq!(a.editor.scene.items.len(), count);
    let form = &mut a.kits.asking.as_mut().unwrap().form;
    assert_eq!(form.title, "Make One");
    assert_eq!(form.values.number("size"), 2.);
    assert_eq!(form.values.number("part"), 25.);
    assert_eq!(form.values.number("turn"), 30.);
    assert_eq!(form.values.number("count"), 3.);
    assert!(form.values.bool("both"));
    assert_eq!(form.values.choice("kind"), 1);
    let name = r#"Left {arm} "2""#;
    form.values.set("name", form::Value::Text(name.into()));
    press(&mut a, Key::Enter);
    assert_eq!(a.open_dialog(), None, "{}", a.status);
    assert_eq!(last_name(&a), name);
    assert_eq!(a.editor.scene.items.len(), count + 1);

    // It opens at what was used last; Escape changes nothing.
    a.execute("argsKit.makeOne");
    let form = &a.kits.asking.as_ref().unwrap().form;
    assert_eq!(form.values.text("name"), name);
    assert_eq!(form.values.number("size"), 2.);
    press(&mut a, Key::Escape);
    assert_eq!(a.open_dialog(), None);
    assert_eq!(a.editor.scene.items.len(), count + 1);
}

#[test]
fn only_a_person_is_asked() {
    let _turns = kit_table_and_python_turns();
    let mut a = app("args-refused");
    let count = a.editor.scene.items.len();
    a.execute("argsKit.makeOne name:Given");
    assert_eq!((a.open_dialog(), last_name(&a)), (None, "Given"));
    a.execute("argsKit.outer");
    assert_eq!(a.open_dialog(), None);
    assert!(
        a.status.contains("Missing required argument"),
        "{}",
        a.status
    );
    use operandi_core::Source;
    for source in [Source::Script, Source::Macro, Source::Bridge] {
        let refused = a.execute_reporting(source, "argsKit.makeOne").unwrap_err();
        assert!(refused.contains("Missing required argument"), "{refused}");
        assert_eq!(a.open_dialog(), None);
    }
    a.execute("argsKit.makeOne size:wide");
    assert_eq!(a.open_dialog(), None);
    assert!(a.status.contains("size"), "{}", a.status);
    assert_eq!(a.editor.scene.items.len(), count + 1);
}
