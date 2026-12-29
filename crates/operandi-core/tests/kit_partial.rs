//! A mistake in one part of an installed kit leaves out that part, not the
//! kit (`kits/kit_partial.rs`; found by porting a kit, 2026-12-25).
use operandi_core::kit_folder::{self, FoundKit, KitState};
use operandi_core::kits::kit_commands;
use operandi_core::kits::kit_worker_package::WorkerPackage;
use std::path::Path;

/// Two good commands, a menu entry and a panel for each.
const PARTS: &str = r#"
[[command]]
name = "toy.size"
help = "Say a size"
run = ["mesh.new"]
[[command.arg]]
name = "amount"
type = "float"

[[command]]
name = "toy.hello"
help = "Say hello"
run = ["mesh.new"]

[[menu]]
path = "Toy/Size"
command = "toy.size amount:1"

[[menu]]
path = "Toy/Hello"
command = "toy.hello"

[[panel]]
id = "one"
label = "One"
[[panel.field]]
key = "amount"
label = "Amount"
kind = "number"
[[panel.button]]
label = "Size"
command = "toy.size"
[[panel.button]]
label = "Hello"
command = "toy.hello"

[[panel]]
id = "two"
label = "Two"
[[panel.button]]
label = "Hello"
command = "toy.hello"
"#;

fn manifest(api: u32, parts: &str) -> String {
    format!(
        "[kit]\nid = \"toy\"\nname = \"Toy\"\nversion = \"1.0.0\"\napi_version = {api}\nlicence = \"MIT\"\n{parts}"
    )
}

/// The kit as the Kits folder lists it.
fn found(text: &str) -> FoundKit {
    let kits = tempfile::tempdir().unwrap();
    put(kits.path(), text);
    kit_folder::discover(kits.path()).pop().unwrap()
}

fn put(kits: &Path, text: &str) {
    std::fs::create_dir_all(kits.join("toy")).unwrap();
    std::fs::write(kits.join("toy/kit.toml"), text).unwrap();
}

/// A kit's commands, its menu entries, and its panels with their buttons.
type Parts<'a> = (Vec<&'a str>, Vec<&'a str>, Vec<(&'a str, Vec<&'a str>)>);

fn parts(kit: &FoundKit) -> Parts<'_> {
    let m = kit.manifest.as_ref().unwrap();
    (
        m.commands.iter().map(|c| c.name.as_str()).collect(),
        m.menus.iter().map(|c| c.path.as_str()).collect(),
        m.panels
            .iter()
            .map(|p| {
                let buttons = p.buttons.iter().map(|b| b.label.as_str());
                (p.id.as_str(), buttons.collect())
            })
            .collect(),
    )
}

fn swap(from: &str, to: &str) -> String {
    assert!(PARTS.contains(from), "{from}");
    PARTS.replacen(from, to, 1)
}

#[test]
fn a_kit_without_a_mistake_is_whole() {
    for api in [2, 4] {
        let kit = found(&manifest(api, PARTS));
        assert_eq!(kit.problems, Vec::<String>::new());
        let whole = (
            vec!["toy.size", "toy.hello"],
            vec!["Toy/Size", "Toy/Hello"],
            vec![("one", vec!["Size", "Hello"]), ("two", vec!["Hello"])],
        );
        assert_eq!(parts(&kit), whole);
    }
}

#[test]
fn a_wrong_argument_type_leaves_out_its_command_and_what_runs_it() {
    let text = swap("type = \"float\"", "type = \"number\"");
    for api in [2, 4] {
        let kit = found(&manifest(api, &text));
        let rest = (
            vec!["toy.hello"],
            vec!["Toy/Hello"],
            vec![("one", vec!["Hello"]), ("two", vec!["Hello"])],
        );
        assert_eq!(parts(&kit), rest);
        assert_eq!(kit.problems.len(), 3, "{:#?}", kit.problems);
        let why = &kit.problems[0];
        assert!(why.starts_with("Command \"toy.size\" is left out"), "{why}");
        assert!(why.contains("amount has type \"number\"; use"), "{why}");
        assert!(kit.problems[1].contains("\"Toy/Size\" is left out: toy.size"));
        assert!(kit.problems[2].contains("Panel \"one\": button \"Size\""));
    }
}

#[test]
fn an_unknown_field_in_a_panel_leaves_out_that_panel() {
    let text = swap("label = \"Amount\"", "label = \"Amount\"\ntooltip = \"?\"");
    for api in [2, 4] {
        let kit = found(&manifest(api, &text));
        let (commands, menus, panels) = parts(&kit);
        assert_eq!((commands.len(), menus.len()), (2, 2));
        assert_eq!(panels, [("two", vec!["Hello"])]);
        let [why] = &kit.problems[..] else {
            panic!("{:#?}", kit.problems)
        };
        assert!(why.starts_with("Panel \"one\" is left out"), "{why}");
        assert!(why.contains("unknown field `tooltip`"), "{why}");
    }
}

#[test]
fn a_command_that_runs_a_left_out_one_goes_too() {
    let text = swap("type = \"float\"", "type = \"number\"").replacen(
        "help = \"Say hello\"\nrun = [\"mesh.new\"]",
        "help = \"Say hello\"\nrun = [\"mesh.new\", \"toy.size amount:1\"]",
        1,
    );
    let kit = found(&manifest(2, &text));
    let (commands, menus, panels) = parts(&kit);
    assert!(commands.is_empty() && menus.is_empty(), "{commands:?}");
    assert!(panels.iter().all(|(_, buttons)| buttons.is_empty()));
    let says = |part: &str| kit.problems.iter().any(|p| p.contains(part));
    assert!(says("\"toy.hello\" is left out: it runs toy.size"));
}

#[test]
fn a_wrong_python_command_leaves_operandis_own_of_that_name_alone() {
    let text = "[python]\n[[python.command]]\nname = \"undo\"\nlabel = \"\"\n\
                [[python.command]]\nname = \"fine\"\nlabel = \"Fine\"\n\
                [[menu]]\npath = \"Toy/Mine\"\ncommand = \"toy.undo\"\n\
                [[menu]]\npath = \"Toy/Fine\"\ncommand = \"toy.fine\"\n\
                [[menu]]\npath = \"Toy/App\"\ncommand = \"undo\"\n";
    let kit = found(&manifest(2, text));
    assert_eq!(parts(&kit).1, ["Toy/Fine", "Toy/App"]);
    let python = kit.manifest.unwrap().python.unwrap();
    assert_eq!(python.commands.len(), 1);
    assert_eq!(python.path, "python");
}

#[test]
fn the_second_of_two_commands_with_a_name_is_left_out() {
    let text = swap("name = \"toy.hello\"", "name = \"toy.size\"");
    let text = text.replace("command = \"toy.hello\"", "command = \"toy.size\"");
    let kit = found(&manifest(2, &text));
    let (commands, menus, panels) = parts(&kit);
    assert_eq!(commands, ["toy.size"]);
    // The first is still there for what runs it.
    assert_eq!((menus.len(), panels[0].1.len()), (2, 2));
    assert_eq!(kit.problems.len(), 1, "{:#?}", kit.problems);
}

#[test]
fn a_mistake_elsewhere_still_stops_the_kit() {
    for (parts, says) in [
        ("[permissions]\nnetwork = [\"example.com:80\"]", "computer"),
        ("[permissions]\nwebsites = []", "unknown field"),
        ("[[comand]]\nname = \"toy.x\"", "unknown field"),
        ("command = 3", "invalid type"),
    ] {
        // `command = 3` must sit before the first table.
        let text = match parts.starts_with('[') {
            true => manifest(2, parts),
            false => format!("{parts}\n{}", manifest(2, "")),
        };
        let error = found(&text).manifest.unwrap_err();
        assert!(error.contains(says), "{parts}: {error}");
    }
    // A kit for a later Operandi isn't loaded in part.
    let error = found(&manifest(9, &swap("type = \"float\"", "type = \"colour\"")));
    assert!(error.manifest.unwrap_err().contains("needs kit API 9"));
}

#[test]
fn the_rest_registers_and_the_problems_reach_the_person() {
    let kits = tempfile::tempdir().unwrap();
    let text = swap("type = \"float\"", "type = \"number\"");
    put(kits.path(), &manifest(2, &text));
    let found = kit_folder::discover(kits.path());
    let mut state = KitState::default();
    assert!(kit_commands::load(&found, &state).problems.is_empty());
    state.enabled.insert("toy".into());
    let load = kit_commands::load(&found, &state);
    assert_eq!(load.commands.len(), 1);
    assert_eq!(load.problems.len(), 3);
    assert!(load.problems.iter().all(|(id, _)| id == "toy"));
}

#[test]
fn installing_and_packing_still_refuse_any_mistake() {
    let root = tempfile::tempdir().unwrap();
    for api in [2, 4] {
        let text = swap("type = \"float\"", "type = \"number\"");
        put(root.path(), &manifest(api, &text));
        let source = root.path().join("toy");
        let kits = root.path().join("Kits");
        for error in [
            kit_folder::install(&source, &kits, false).unwrap_err(),
            kit_folder::write_package(&source, &root.path().join("toy.opkit")).unwrap_err(),
        ] {
            assert!(error.contains("has type \"number\""), "{error}");
        }
        assert!(!kits.exists());
    }
    assert!(WorkerPackage::read(&root.path().join("toy")).is_err());
    let package = WorkerPackage::read_installed(&root.path().join("toy")).unwrap();
    assert_eq!(package.problems.len(), 3);
}
