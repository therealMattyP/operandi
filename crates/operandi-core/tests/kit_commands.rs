//! Kit commands, kit API 2 (docs/KITS.md "Kit commands"): the manifest's
//! `[[command]]` tables, their names, loading them from the Kits folder,
//! and running them without a window (typed lines and `command_run`).
use operandi_core::command_runtime::{self, Call, Origin, Registry};
use operandi_core::kit_commands::{self, KitCommand};
use operandi_core::kit_folder::{self, KitState};
use operandi_core::kit_manifest::KitManifest;
use operandi_core::{Command, Editor, command_exec, command_line};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Interned strings are kept once per process (`interned_bytes`): tests
/// that load kits take turns, so the reload test sees only its own.
pub(super) static INTERNING: Mutex<()> = Mutex::new(());

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("operandi-kitcmds-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn kit_text(id: &str, name: &str, api: u32, commands: &str) -> String {
    format!(
        "[kit]\nid = \"{id}\"\nname = \"{name}\"\nversion = \"1.0.0\"\napi_version = {api}\nlicence = \"GPL-3.0-or-later\"\n\n{commands}"
    )
}

/// One `[[command]]` with `run` and optional `[[command.arg]]` tables.
fn command(name: &str, run: &[&str], args: &str) -> String {
    let run: Vec<String> = run.iter().map(|l| format!("{l:?}")).collect();
    format!(
        "[[command]]\nname = \"{name}\"\nhelp = \"Test command {name}.\"\nrun = [{}]\n{args}\n",
        run.join(", ")
    )
}

fn parse(id: &str, commands: &str) -> Result<KitManifest, String> {
    KitManifest::parse(&kit_text(id, "Test Kit", 2, commands))
}

fn write_kit(root: &Path, id: &str, name: &str, commands: &str) {
    let dir = root.join(id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("kit.toml"), kit_text(id, name, 2, commands)).unwrap();
}

/// Loads every kit in `root` that's on into `e`'s table, replacing what
/// it had there.
fn load_into(e: &mut Editor, root: &Path, on: &[&str]) -> kit_commands::CommandLoad {
    let found = kit_folder::discover(root);
    let state = KitState {
        enabled: on.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    };
    let load = kit_commands::load(&found, &state);
    kit_commands::set_kit_commands(e, load.commands.clone());
    load
}

fn run(e: &mut Editor, line: &str) -> Result<Option<String>, String> {
    command_line::run_line(e, line).unwrap_or_else(|| Err(format!("{line}: not headless")))
}

fn active_name(e: &Editor) -> String {
    e.scene.active().unwrap().name.clone()
}

#[test]
fn the_api_1_example_kit_still_loads() {
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/kits/off_import/kit.toml"),
    )
    .unwrap();
    let m = KitManifest::parse(&text).unwrap();
    assert_eq!(m.kit.api_version, 1);
    assert_eq!(m.importers.len(), 1);
    assert!(m.commands.is_empty());
}

#[test]
fn commands_in_an_api_1_manifest_are_refused() {
    let text = kit_text(
        "old_kit",
        "Old",
        1,
        &command("old_kit.go", &["mesh.new"], ""),
    );
    let e = KitManifest::parse(&text).unwrap_err();
    assert!(e.contains("commands need kit API 2"), "{e}");
}

#[test]
fn the_command_macro_example_parses() {
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/kits/command_macro/kit.toml"),
    )
    .unwrap();
    let m = KitManifest::parse(&text).unwrap();
    let names: Vec<&str> = m.commands.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["command_macro.pair", "macroDemo.namedMesh"]);
    assert_eq!(m.commands[0].args.len(), 2);
    assert_eq!(m.commands[0].run.len(), 2);
}

#[test]
fn names_outside_operandis_namespaces_are_free() {
    // Any space but Operandi's, the kit's own id included.
    for name in [
        "bevelKit.x",
        "name_kit.insetFlip",
        "mcpBridge.start",
        "a1.b.c_d",
    ] {
        parse("name_kit", &command(name, &["mesh.new"], "")).unwrap_or_else(|e| panic!("{e}"));
    }
    let refused = [
        (
            "poly.myThing",
            "\"poly\" is one of Operandi's own namespaces",
        ),
        (
            "Operandi.thing",
            "\"Operandi\" is one of Operandi's own namespaces",
        ),
        ("kit.thing", "\"kit\""),
        ("noDot", "must be <space>.<name>"),
        ("1kit.x", "must be <space>.<name>"),
        ("bevel-kit.x", "must be <space>.<name>"),
        ("bevelKit.", "must be <space>.<name>"),
        ("bevelKit.a b", "must be <space>.<name>"),
    ];
    for (name, says) in refused {
        let e = parse("name_kit", &command(name, &["mesh.new"], "")).unwrap_err();
        assert!(e.contains(says), "{name}: {e}");
    }
    // An old built-in spelling is refused, whatever its namespace.
    for (old, _) in operandi_core::command_names::COMMAND_RENAMES {
        assert!(
            command_runtime::check_kit_command_name(old, &BTreeSet::new()).is_err(),
            "{old}"
        );
    }
    // Twice in one kit, in any case.
    let twice =
        command("name_kit.x", &["mesh.new"], "") + &command("Name_Kit.X", &["mesh.new"], "");
    assert!(
        parse("name_kit", &twice)
            .unwrap_err()
            .contains("declared twice")
    );
}

#[test]
fn bad_command_tables_are_refused_with_a_reason() {
    let arg = |extra: &str| format!("[[command.arg]]\nname = \"size\"\n{extra}\n");
    let cases = [
        (command("t_kit.x", &[], ""), "runs no lines"),
        (
            command("t_kit.x", &["mesh.new name:{nope}"], ""),
            "isn't one of its arguments",
        ),
        (
            command("t_kit.x", &["mesh.new name:{size"], &arg("type = \"text\"")),
            "without }",
        ),
        (
            command("t_kit.x", &["{size}"], &arg("type = \"text\"")),
            "must start with a command",
        ),
        (
            command("t_kit.x", &["mesh.new"], &arg("type = \"colour\"")),
            "has type",
        ),
        (
            command("t_kit.x", &["mesh.new"], &arg("type = \"choice\"")),
            "lists no choices",
        ),
        (
            command(
                "t_kit.x",
                &["mesh.new"],
                &arg("type = \"text\"\nchoices = [\"a\"]"),
            ),
            "isn't type = \"choice\"",
        ),
        (
            command(
                "t_kit.x",
                &["mesh.new"],
                &arg("type = \"integer\"\ndefault = \"1.5\""),
            ),
            "must be a whole number",
        ),
        (
            command(
                "t_kit.x",
                &["mesh.new"],
                &arg("type = \"text\"\nlable = \"Size\""),
            ),
            "unknown field",
        ),
        (
            command("t_kit.x", &["mesh.new"], "")
                .replace("help = \"Test command t_kit.x.\"", "help = \"\""),
            "one line of help",
        ),
    ];
    for (commands, says) in cases {
        let e = parse("t_kit", &commands).unwrap_err();
        assert!(e.contains(says), "{says}: {e}");
    }
}

#[test]
fn a_command_calling_itself_is_refused_naming_the_chain() {
    let direct = command("loop_kit.a", &["loop_kit.a"], "");
    let e = parse("loop_kit", &direct).unwrap_err();
    assert!(
        e.contains("loop_kit.a calls itself: loop_kit.a → loop_kit.a"),
        "{e}"
    );
    let through = command("loop_kit.a", &["mesh.new", "loop_kit.b"], "")
        + &command("loop_kit.b", &["Loop_Kit.C"], "")
        + &command("loop_kit.c", &["loop_kit.a"], "");
    let e = parse("loop_kit", &through).unwrap_err();
    assert!(
        e.contains("loop_kit.a → loop_kit.b → loop_kit.c → loop_kit.a"),
        "{e}"
    );
    // Calling another command of the kit without a loop is fine.
    let chain = command("loop_kit.a", &["loop_kit.b", "loop_kit.b"], "")
        + &command("loop_kit.b", &["mesh.new"], "");
    parse("loop_kit", &chain).unwrap();
}

#[test]
fn two_kits_claiming_one_name_keep_the_first_by_folder() {
    let _t = INTERNING.lock().unwrap_or_else(|e| e.into_inner());
    let root = temp_dir("clash");
    write_kit(
        &root,
        "aaa_clash",
        "First Kit",
        &command("clashKit.go", &["mesh.new"], ""),
    );
    // The same name in another case clashes too; its other command loads.
    write_kit(
        &root,
        "bbb_clash",
        "Second Kit",
        &(command("CLASHKIT.GO", &["mesh.new"], "")
            + &command("clashKit.other", &["mesh.new"], "")),
    );
    let mut e = Editor::default();
    let load = load_into(&mut e, &root, &["aaa_clash", "bbb_clash"]);
    let names: Vec<(&str, &str)> = load
        .commands
        .iter()
        .map(|c| (c.kit_id.as_str(), c.decl.name.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            ("aaa_clash", "clashKit.go"),
            ("bbb_clash", "clashKit.other")
        ]
    );
    assert_eq!(
        load.problems,
        [(
            "bbb_clash".to_owned(),
            "CLASHKIT.GO is already First Kit's command".to_owned()
        )]
    );
    // Only the second on: it keeps the name.
    let load = load_into(&mut e, &root, &["bbb_clash"]);
    assert_eq!(load.commands.len(), 2);
    assert!(load.problems.is_empty());
    assert_eq!(
        kit_commands::find(&e, "clashKit.go").unwrap().kit_id,
        "bbb_clash"
    );
    load_into(&mut e, &root, &[]);
    assert!(kit_commands::find(&e, "clashKit.go").is_none());
}

fn macro_kit(root: &Path) {
    let text_arg = |name: &str, default: Option<&str>| {
        let default = default.map_or(String::new(), |d| format!("default = \"{d}\"\n"));
        format!(
            "[[command.arg]]\nname = \"{name}\"\ntype = \"text\"\n{default}label = \"{name} label\"\n"
        )
    };
    let commands = command(
        "macroTest.pair",
        &["mesh.new name:{first}", "mesh.new name:{second}"],
        &(text_arg("first", Some("Left")) + &text_arg("second", Some("Right"))),
    ) + &command(
        "macroTest.named",
        &["mesh.new", "item.name {name}"],
        &text_arg("name", None),
    ) + &command(
        // A failing second line: an empty name.
        "macroTest.broken",
        &["mesh.new name:Temp", "item.name {{  }}"],
        "",
    ) + &command(
        "macroTest.light",
        &["item.channel intensity {value}"],
        &text_arg("value", Some("?")),
    ) + &command(
        // Asked only when the caller passes ?.
        "macroTest.intensity",
        &["item.channel intensity {value}"],
        &text_arg("value", None),
    ) + &command(
        "macroTest.twice",
        &["macroTest.named {name}", "macroTest.pair"],
        &text_arg("name", None),
    ) + &command(
        // Needs the window: no headless form.
        "macroTest.windowed",
        &["mesh.new", "tool.set prim.cube on"],
        "",
    );
    write_kit(root, "macro_test", "Macro Test Kit", &commands);
}

#[test]
fn kit_commands_run_typed_as_one_undo_step() {
    let _t = INTERNING.lock().unwrap_or_else(|e| e.into_inner());
    let root = temp_dir("typed");
    macro_kit(&root);
    let mut e = Editor::default();
    let load = load_into(&mut e, &root, &["macro_test"]);
    assert!(load.problems.is_empty(), "{:?}", load.problems);

    // Defaults, then values by position and by name; spaces braced.
    let steps = e.history.undo.len();
    run(&mut e, "macroTest.pair").unwrap();
    assert_eq!(e.scene.items.len(), 2);
    assert_eq!(active_name(&e), "Right");
    assert_eq!(e.history.undo.len(), steps + 1, "one undo step");
    assert_eq!(e.history.undo.last().unwrap().label, "macroTest.pair");
    run(&mut e, "macrotest.PAIR {Front Wheel} second:{Back Wheel}").unwrap();
    assert_eq!(active_name(&e), "Back Wheel");
    let names: Vec<&str> = e.scene.items.iter().map(|i| i.name.as_str()).collect();
    assert!(names.contains(&"Front Wheel"), "{names:?}");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.items.len(), 2, "both meshes go with one Undo");
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene.items.len(), 4);

    // A required argument.
    let err = run(&mut e, "macroTest.named").unwrap_err();
    assert_eq!(err, "macroTest.named: Missing required argument name");
    run(&mut e, "macroTest.named {Road Sign}").unwrap();
    assert_eq!(active_name(&e), "Road Sign");
    let err = run(&mut e, "macroTest.named a nope:1").unwrap_err();
    assert!(err.contains("unknown argument nope"), "{err}");

    // A failing second line undoes the first; its message is the error.
    let before = e.clone();
    let err = run(&mut e, "macroTest.broken").unwrap_err();
    assert!(err.contains("Name"), "{err}");
    assert!(e == before, "the scene is as it was");

    // One kit command calling others of its kit: still one step.
    let steps = e.history.undo.len();
    run(&mut e, "macroTest.twice Hub").unwrap();
    assert_eq!(e.history.undo.len(), steps + 1);
    assert_eq!(e.history.undo.last().unwrap().label, "macroTest.twice");

    // A command with a window-only line can't run here.
    let err = run(&mut e, "macroTest.windowed").unwrap_err();
    assert!(err.contains("needs the running app"), "{err}");
    assert!(
        kit_commands::find(&e, "macroTest.windowed")
            .unwrap()
            .entry
            .json
            .is_none()
    );
    // Another editor (another session in this process) has none of them.
    let mut other = Editor::default();
    assert!(run(&mut other, "macroTest.pair").is_err());
    assert!(kit_commands::find(&other, "macroTest.pair").is_none());
}

#[test]
fn kit_commands_run_through_command_run_and_answer_queries() {
    let _t = INTERNING.lock().unwrap_or_else(|e| e.into_inner());
    let root = temp_dir("json");
    macro_kit(&root);
    let mut e = Editor::default();
    load_into(&mut e, &root, &["macro_test"]);
    let args = |v: Value| -> Map<String, Value> { v.as_object().unwrap().clone() };

    // command_run: what the MCP bridge calls.
    let steps = e.history.undo.len();
    command_exec::run(
        &mut e,
        "macroTest.pair",
        &args(json!({"second": "Rear Axle"})),
    )
    .unwrap();
    assert_eq!(active_name(&e), "Rear Axle");
    assert_eq!(e.history.undo.len(), steps + 1);
    let err = command_exec::run(&mut e, "macroTest.named", &Map::new()).unwrap_err();
    assert!(err.contains("Missing required argument name"), "{err}");
    let err =
        command_exec::run(&mut e, "macroTest.named", &args(json!({"nmae": "x"}))).unwrap_err();
    assert!(err.contains("has no argument \"nmae\""), "{err}");
    let err = command_exec::run(&mut e, "macroTest.windowed", &Map::new()).unwrap_err();
    assert!(err.contains("needs the running app"), "{err}");

    // Its help: what command_help reads.
    let spec = command_exec::spec_in(&e, "macroTest.named").unwrap();
    assert_eq!(spec.about, "Test command macroTest.named.");
    assert_eq!(spec.args[0].name, "name");
    assert!(spec.args[0].required);
    let pair = command_exec::spec_in(&e, "macroTest.pair").unwrap();
    assert!(!pair.args[0].required);
    assert!(
        pair.args[0].about.contains("default Left"),
        "{}",
        pair.args[0].about
    );

    // A query: one line, its answer.
    run(&mut e, "item.create light.point").unwrap();
    run(&mut e, "macroTest.light 4").unwrap();
    assert_eq!(
        run(&mut e, "macroTest.light").unwrap().as_deref(),
        Some("4")
    );
    assert_eq!(
        command_exec::answer(&e, "macroTest.light", &args(json!({"value": "?"})))
            .unwrap()
            .unwrap(),
        "4"
    );
    assert!(command_exec::answer(&e, "macroTest.light", &args(json!({"value": 2}))).is_none());
    // The caller asks: `?` as a bare word or as `arg:?`, on a one-line
    // command whose argument has no `?` default. Nothing changes.
    let before = e.clone();
    for line in ["macroTest.intensity ?", "macroTest.intensity value:?"] {
        assert_eq!(run(&mut e, line).unwrap().as_deref(), Some("4"), "{line}");
        assert!(e == before, "{line} changed the scene");
        assert_eq!(
            kit_commands::answer_line(&e, line).unwrap().unwrap(),
            "4",
            "{line}"
        );
    }
    run(&mut e, "macroTest.intensity 6").unwrap();
    assert_eq!(
        run(&mut e, "macroTest.intensity ?").unwrap().as_deref(),
        Some("6")
    );
    // Multi-line commands asked with ? are refused, either way.
    for line in ["macroTest.pair ?", "macroTest.pair second:?"] {
        let err = run(&mut e, line).unwrap_err();
        assert!(
            err.contains("can't answer ?: it runs 2 lines"),
            "{line}: {err}"
        );
    }
    let help = command_exec::help(&e, Some("macroTest.named")).unwrap();
    assert_eq!(help["about"], "Test command macroTest.named.");
    load_into(&mut e, &root, &[]);
    assert!(
        command_exec::run(&mut e, "macroTest.pair", &Map::new())
            .unwrap_err()
            .contains("Unknown command")
    );
}

#[test]
fn reloading_a_kit_doesnt_grow_memory() {
    let _t = INTERNING.lock().unwrap_or_else(|e| e.into_inner());
    let root = temp_dir("reload");
    macro_kit(&root);
    let mut e = Editor::default();
    load_into(&mut e, &root, &["macro_test"]);
    let after_first = kit_commands::interned_bytes();
    let kit_size = std::fs::metadata(root.join("macro_test/kit.toml"))
        .unwrap()
        .len() as usize;
    for _ in 0..100 {
        load_into(&mut e, &root, &["macro_test"]);
    }
    let grown = kit_commands::interned_bytes() - after_first;
    assert!(grown <= kit_size, "grew {grown} bytes over 100 reloads");
    assert_eq!(grown, 0, "the same kit interns nothing new");
}

#[test]
fn the_registry_takes_kit_commands_and_lets_them_go() {
    let _t = INTERNING.lock().unwrap_or_else(|e| e.into_inner());
    struct Host;
    fn noop(_: &mut Host, _: &Call<'_>) {}
    let root = temp_dir("registry");
    macro_kit(&root);
    let load = load_into(&mut Editor::default(), &root, &["macro_test"]);
    let mut r: Registry<Host> = Registry::built_in();
    let before = r.iter().count();
    for kit in &load.commands {
        r.register_kit(&kit.kit_id, kit.entry, Some(noop)).unwrap();
    }
    let found = r.find("MACROTEST.PAIR").unwrap();
    assert_eq!(found.origin, Origin::Kit("macro_test".into()));
    assert!(r.state(&Host, "macroTest.pair first:a").is_some());
    // A second kit can't take the name, in any case.
    let e = r
        .register_kit("other_kit", load.commands[0].entry, Some(noop))
        .unwrap_err();
    assert!(e.contains("already kit macro_test's command"), "{e}");
    // Built-in namespaces stay closed on this path too.
    let mut poly: KitCommand = load.commands[0].clone();
    poly.entry.name = "poly.myThing";
    assert!(
        r.register_kit("x", poly.entry, Some(noop))
            .unwrap_err()
            .contains("\"poly\"")
    );
    // Off: gone at once; a line naming one is unknown (UIC-221: red).
    assert_eq!(r.unregister_kit("macro_test"), load.commands.len());
    assert_eq!(r.iter().count(), before);
    assert!(r.find("macroTest.pair").is_none());
    assert!(r.state(&Host, "macroTest.pair").is_none());
    assert!(r.find("poly.flip").is_some(), "built-ins are still found");
}

/// The getting-started tutorial's kit (docs/kits/getting-started.md),
/// as a reader builds it: install the folder, turn it on, import its
/// sample through the Python helper, weld with its command, undo. Skipped
/// where there's no `python3` (its helper is a script).
#[cfg(unix)]
#[test]
fn the_tutorial_kit_imports_and_welds() {
    if std::process::Command::new("python3")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("skipped: no python3 for the tutorial kit's helper");
        return;
    }
    let _t = INTERNING.lock().unwrap_or_else(|e| e.into_inner());
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/kits/tri_import");
    let root = temp_dir("tutorial");
    assert_eq!(
        kit_folder::install(&example, &root, false).unwrap(),
        "tri_import"
    );
    let state = KitState {
        enabled: ["tri_import".to_string()].into(),
        ..Default::default()
    };
    let found = kit_folder::discover(&root);
    let importers = operandi_core::kit_import::load(&found, &state);
    assert!(importers.problems.is_empty(), "{:?}", importers.problems);
    let imported =
        operandi_core::kit_import::run(&importers.importers[0], &example.join("samples/quad.tri"))
            .unwrap();
    assert_eq!(imported.notes, ["Read 2 triangles"]);
    assert_eq!(imported.scene.items[0].name, "quad");
    let mesh = &imported.scene.items[0].mesh;
    assert_eq!((mesh.vertices.len(), mesh.faces.len()), (6, 2));

    let err = operandi_core::kit_import::run(
        &importers.importers[0],
        &example.join("samples/broken.tri"),
    )
    .unwrap_err();
    assert!(
        err.ends_with("line 3: expected 9 numbers, found 8"),
        "{err}"
    );

    let mut e = Editor {
        scene: imported.scene,
        ..Editor::default()
    };
    let load = load_into(&mut e, &root, &["tri_import"]);
    assert!(load.problems.is_empty(), "{:?}", load.problems);
    let steps = e.history.undo.len();
    run(&mut e, "tri_import.weld").unwrap();
    assert_eq!(
        e.scene.items[0].mesh.vertices.len(),
        4,
        "shared corners weld"
    );
    assert_eq!(e.history.undo.len(), steps + 1);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.items[0].mesh.vertices.len(), 6);
}

/// Kit API 4: a `[[command]]` a function in the kit's own program runs.
fn callback(extra: &str) -> String {
    format!("[[command]]\nname = \"cb_kit.go\"\nhelp = \"Goes.\"\n{extra}\n")
}

#[test]
fn a_callback_command_says_what_it_does_and_not_how() {
    let parse = |api, commands: &str| {
        KitManifest::parse(&kit_text("cb_kit", "Callbacks", api, commands))
            .map(|m| m.commands)
            .unwrap_err()
    };
    let e = parse(2, &callback("callback = \"go\""));
    assert!(e.contains("callback needs kit API 4"), "{e}");
    let e = parse(2, &callback("run = [\"mesh.new\"]\nlabel = \"Go\""));
    assert!(e.contains("belong to a command with a callback"), "{e}");
}

#[test]
fn a_callback_gets_plain_values() {
    use kit_commands::{ArgDecl, CommandDecl};
    let arg = |name: &str, ty: &str, default: Option<&str>| ArgDecl {
        name: name.into(),
        ty: ty.into(),
        default: default.map(Into::into),
        choices: (ty == "choice").then(|| vec!["Soft".into(), "Hard".into()]),
        label: None,
    };
    let kit = KitCommand {
        kit_id: "cb_kit".into(),
        kit_name: "Callbacks".into(),
        kit_dir: PathBuf::new(),
        entry: *operandi_core::command_registry::find("mesh.new").unwrap(),
        decl: CommandDecl {
            name: "cb_kit.go".into(),
            help: "Goes.".into(),
            example: None,
            undo: true,
            args: vec![
                arg("count", "integer", None),
                arg("ratio", "float", Some("0.5")),
                arg("amount", "percent", Some("25%")),
                arg("size", "distance", Some("10cm")),
                arg("turn", "angle", Some("90deg")),
                arg("both", "boolean", Some("off")),
                arg("kind", "choice", Some("soft")),
                arg("name", "text", Some("")),
            ],
            run: vec![],
            callback: Some("go".into()),
            effect: None,
            label: None,
            needs: Default::default(),
        },
    };
    let values = |words: &[&str]| {
        let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
        kit.values(&kit.bind_words(&words)?).map(Value::Object)
    };
    let want = json!({"count": 3, "ratio": 0.5, "amount": 0.25, "size": 0.1,
        "turn": 90.0, "both": false, "kind": "Soft", "name": ""});
    assert_eq!(values(&["3"]).unwrap(), want);
    let given = values(&["3", "size:2", "kind:HARD", "both:yes", "name:?"]).unwrap();
    assert_eq!(given["size"], 2.0, "a plain number is metres");
    assert_eq!(
        (&given["kind"], &given["both"]),
        (&json!("Hard"), &json!(true))
    );
    assert_eq!(given["name"], "?", "text is text, never a query");
    for (words, says) in [
        (&["size:2"][..], "Missing required argument count"),
        (&["2.5"], "count"),
        (&["3", "size:?"], "size can't be \"?\""),
        (&["3", "kind:odd"], "kind"),
    ] {
        let e = values(words).unwrap_err();
        assert!(e.contains(says), "{says}: {e}");
    }
}
