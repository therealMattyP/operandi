//! Kit commands in the app (kit API 2, docs/KITS.md "Kit commands"): the
//! example kit `command_macro` installed, turned on, run every way, and
//! turned off.
use crate::*;
use std::path::{Path, PathBuf};

fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("operandi-kitrun-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn example() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/kits/command_macro")
}

/// One MCP `command_run` call through the running app's bridge path
/// (`mcp_answer`, as a client's request is answered): its result or error.
fn mcp_run(a: &mut Operandi, arguments: serde_json::Value) -> Result<serde_json::Value> {
    let line = serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
        "params": {"name": "command_run", "arguments": arguments}})
    .to_string();
    let r = a.mcp_answer(&line).expect("a request gets an answer");
    let result = &r["result"];
    if result["isError"] == serde_json::json!(true) {
        Err(result["content"][0]["text"].as_str().unwrap().to_owned())
    } else {
        Ok(result["structuredContent"].clone())
    }
}

fn names(a: &Operandi) -> Vec<String> {
    a.editor
        .scene
        .items
        .iter()
        .map(|i| i.name.clone())
        .collect()
}

#[test]
fn the_example_kits_commands_work_everywhere_while_it_is_on() {
    // Kits replace the process-wide kit tables: take turns (render_kit_tests).
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let root = temp("example");
    let mut a = Operandi::empty_at(root.join("data"));
    a.execute(&format!(
        "operandi.kit.install path:{{{}}}",
        example().display()
    ));
    assert!(
        a.status.contains("Installed kit command_macro, off"),
        "{}",
        a.status
    );
    a.execute("command_macro.pair");
    assert_eq!(
        a.status,
        "Unknown command. Use Cube, Sphere, Cylinder, Bevel, Extrude, Move, Rotate, Scale, Drop, Cancel, Undo, Redo, New Mesh or Frame All"
    );
    assert!(a.pie_status("command_macro.pair").unknown, "off: missing");

    a.execute("operandi.kit.enable id:command_macro");
    assert!(
        a.status
            .contains("Kit command_macro is on: commands command_macro.pair, macroDemo.namedMesh"),
        "{}",
        a.status
    );
    assert!(!a.pie_status("command_macro.pair").unknown);
    a.execute("operandi.kit.list");
    assert!(
        a.status
            .contains("command_macro 1.0.0 (on, commands command_macro.pair macroDemo.namedMesh)"),
        "{}",
        a.status
    );

    // Typed: defaults, one undo step named after the command.
    let items = a.editor.scene.items.len();
    let steps = a.editor.history.undo.len();
    a.execute("command_macro.pair");
    assert_eq!(a.editor.scene.items.len(), items + 2, "{}", a.status);
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    assert_eq!(
        a.editor.history.undo.last().unwrap().label,
        "command_macro.pair"
    );
    a.execute("Undo");
    assert_eq!(a.editor.scene.items.len(), items);
    a.execute("Redo");
    assert_eq!(a.editor.scene.items.len(), items + 2);

    // Arguments with spaces, by position; a missing required one.
    a.execute("macroDemo.namedMesh {Road Sign}");
    assert_eq!(
        a.editor.scene.active().unwrap().name,
        "Road Sign",
        "{}",
        a.status
    );
    a.execute("macroDemo.namedMesh");
    assert_eq!(a.open_dialog(), Some("kit command's dialog"));
    a.kits.asking = None;

    // A failing second line takes the first back with it.
    let before = a.editor.scene.clone();
    a.execute("macroDemo.namedMesh {  }");
    assert!(a.status.contains("Name"), "{}", a.status);
    assert_eq!(a.editor.scene, before);

    // What a script's operandi.run does.
    a.execute_reporting(
        operandi_core::Source::Script,
        "command_macro.pair first:Hub second:{Hub Cap}",
    )
    .unwrap();
    assert!(names(&a).contains(&"Hub Cap".to_owned()), "{:?}", names(&a));
    let err = a
        .execute_reporting(operandi_core::Source::Script, "macroDemo.namedMesh")
        .unwrap_err();
    assert!(err.contains("Missing required argument name"), "{err}");

    // help and command.list name the kit.
    a.execute("help macroDemo.namedMesh");
    assert!(
        a.status.contains("Adds an empty mesh and renames it."),
        "{}",
        a.status
    );
    assert!(a.status.contains("From kit Command Macro."), "{}", a.status);
    assert!(a.status.contains("name (Name)"), "{}", a.status);
    a.execute("command.list macroDemo");
    assert_eq!(
        a.status,
        "1 commands: macroDemo.namedMesh (kit Command Macro)"
    );

    // The MCP bridge (the app's own): every line is headless.
    let before = a.editor.history.undo.len();
    mcp_run(
        &mut a,
        serde_json::json!({"command": "command_macro.pair", "args": {"first": "Bridge Left"}}),
    )
    .unwrap();
    assert!(
        names(&a).contains(&"Bridge Left".to_owned()) && names(&a).contains(&"Right".to_owned()),
        "{:?}",
        names(&a)
    );
    assert_eq!(a.editor.history.undo.len(), before + 1);
    let err = mcp_run(
        &mut a,
        serde_json::json!({"command": "macroDemo.namedMesh"}),
    )
    .unwrap_err();
    assert!(err.contains("Missing required argument name"), "{err}");
    // A File > New replaces the editor; its kit commands come back with
    // the next line or request.
    a.execute("New");
    let err = mcp_run(
        &mut a,
        serde_json::json!({"command": "macroDemo.namedMesh"}),
    )
    .unwrap_err();
    assert!(err.contains("Missing required argument name"), "{err}");
    // A bridge of its own (another session) has no kits turned on.
    let mut other = operandi_mcp::Bridge::new();
    let err = other
        .call(
            "command_run",
            &serde_json::json!({"command": "command_macro.pair"}),
        )
        .unwrap_err();
    assert!(err.contains("Unknown command"), "{err}");

    // Off: gone at once; a pie entry naming one shows missing (UIC-221).
    a.execute("operandi.kit.disable id:command_macro");
    assert!(
        a.status.contains("Kit command_macro is off"),
        "{}",
        a.status
    );
    assert!(a.pie_status("command_macro.pair").unknown);
    a.execute("command_macro.pair");
    assert!(a.status.starts_with("Unknown command"), "{}", a.status);
    // The editor's table (the bridge's) drops it too.
    assert!(operandi_core::kit_commands::kit_commands(&a.editor).is_empty());
    let err = mcp_run(&mut a, serde_json::json!({"command": "command_macro.pair"})).unwrap_err();
    assert!(err.contains("Unknown command"), "{err}");
}

/// Two apps in one process (tests run in parallel) each keep their own
/// kit commands: one app's kit can't answer for another's command of the
/// same name. Kit commands used to live in one table per process, where
/// the first match won; reloading one app's kits put the other's first,
/// and `macroDemo.namedMesh` with no name ran another app's version.
#[test]
fn two_apps_keep_their_own_kit_commands() {
    // Kits replace the process-wide kit tables: take turns (render_kit_tests).
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let root = temp("two-apps");
    let mut a = Operandi::empty_at(root.join("a"));
    a.execute(&format!(
        "operandi.kit.install path:{{{}}}",
        example().display()
    ));
    a.execute("operandi.kit.enable id:command_macro");
    // The second app's kit: the same name, needing no argument.
    let loose = root.join("loose_macro");
    std::fs::create_dir_all(&loose).unwrap();
    std::fs::write(
        loose.join("kit.toml"),
        "[kit]\nid = \"loose_macro\"\nname = \"Loose Macro\"\nversion = \"0.1.0\"\napi_version = 2\nlicence = \"MIT\"\n\n[[command]]\nname = \"macroDemo.namedMesh\"\nhelp = \"Needs no name.\"\nrun = [\"mesh.new name:Loose\"]\n",
    )
    .unwrap();
    let mut b = Operandi::empty_at(root.join("b"));
    b.execute(&format!(
        "operandi.kit.install path:{{{}}}",
        loose.display()
    ));
    b.execute("operandi.kit.enable id:loose_macro");
    // The first app reads its kits again after the second turned its on.
    a.execute("operandi.kit.disable id:command_macro");
    a.execute("operandi.kit.enable id:command_macro");

    let err = mcp_run(
        &mut a,
        serde_json::json!({"command": "macroDemo.namedMesh"}),
    )
    .unwrap_err();
    assert!(err.contains("Missing required argument name"), "{err}");
    mcp_run(
        &mut b,
        serde_json::json!({"command": "macroDemo.namedMesh"}),
    )
    .unwrap();
    assert!(names(&b).contains(&"Loose".to_owned()), "{:?}", names(&b));
    assert!(!names(&a).contains(&"Loose".to_owned()), "{:?}", names(&a));
    // help names each app's own kit.
    a.execute("help macroDemo.namedMesh");
    assert!(a.status.contains("From kit Command Macro."), "{}", a.status);
    b.execute("help macroDemo.namedMesh");
    assert!(b.status.contains("From kit Loose Macro."), "{}", b.status);
    b.execute("operandi.kit.disable id:loose_macro");
    let err = mcp_run(
        &mut a,
        serde_json::json!({"command": "macroDemo.namedMesh"}),
    )
    .unwrap_err();
    assert!(err.contains("Missing required argument name"), "{err}");
}

#[test]
fn a_second_kit_claiming_a_name_loads_without_it() {
    // Kits replace the process-wide kit tables: take turns (render_kit_tests).
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let root = temp("clash");
    let data = root.join("data");
    let mut a = Operandi::empty_at(data.clone());
    a.execute(&format!(
        "operandi.kit.install path:{{{}}}",
        example().display()
    ));
    // A later folder name, the same command in another case.
    let other = root.join("zzz_macro");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(
        other.join("kit.toml"),
        "[kit]\nid = \"zzz_macro\"\nname = \"Late Macro\"\nversion = \"0.1.0\"\napi_version = 2\nlicence = \"MIT\"\n\n[[command]]\nname = \"MACRODEMO.namedmesh\"\nhelp = \"Clashes.\"\nrun = [\"mesh.new\"]\n\n[[command]]\nname = \"zzz_macro.mine\"\nhelp = \"Its own.\"\nrun = [\"mesh.new name:Mine\"]\n",
    )
    .unwrap();
    a.execute(&format!(
        "operandi.kit.install path:{{{}}}",
        other.display()
    ));
    a.execute("operandi.kit.enable id:command_macro");
    a.execute("operandi.kit.enable id:zzz_macro");
    assert!(
        a.status
            .contains("MACRODEMO.namedmesh is already Command Macro's command"),
        "{}",
        a.status
    );
    a.execute("operandi.kit.list");
    assert!(
        a.status
            .contains("(on, commands MACRODEMO.namedmesh zzz_macro.mine, MACRODEMO.namedmesh is already Command Macro's command)"),
        "{}",
        a.status
    );
    a.execute("zzz_macro.mine");
    assert_eq!(
        a.editor.scene.active().unwrap().name,
        "Mine",
        "{}",
        a.status
    );
    a.execute("help macrodemo.NamedMesh");
    assert!(a.status.contains("From kit Command Macro."), "{}", a.status);
    // The first kit off: the second takes the name.
    a.execute("operandi.kit.disable id:command_macro");
    a.execute("help macroDemo.namedMesh");
    assert!(a.status.contains("From kit Late Macro."), "{}", a.status);
    a.execute("operandi.kit.disable id:zzz_macro");
    a.execute("operandi.kit.reload");
    assert_eq!(a.status, "Kits read again: 0 file types from kits");
}
