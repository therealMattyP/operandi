//! What scripts and kit panels get wrong when the app runs them, found by
//! porting a kit (2026-12-25): each test is one of those reports.
use super::kit_interface_tests::{put_kit, start, tempfile_root::Root, turn};
use super::kit_ui::{Takes, button_line};
use crate::layouts_tests::data_root;
#[cfg(feature = "python")]
use crate::python_ui_tests::{TURN, run_script};
#[cfg(feature = "python")]
use crate::*;
use operandi_core::command_registry::{self, WINDOW_COMMANDS};
use operandi_core::command_runtime::Origin;
use operandi_core::kit_panel;

/// `operandi.select` with a point the mesh doesn't have.
#[cfg(feature = "python")]
#[test]
fn a_refused_select_leaves_the_app_as_it_was() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let (ctx, mut a) = (Context::default(), crate::tests::box_app());
    a.run(Command::Drop);
    let before = a.editor.scene.clone();
    let steps = a.editor.history.undo.len();
    let code = "import operandi\ntry:\n    operandi.select('vertex', vertices=[0, 999])\n\
                except operandi.CommandError as e:\n    print('refused')";
    let out = run_script(&mut a, &ctx, code);
    assert!(out.output.contains("refused"), "{out:?}");
    assert!(a.editor.selection_start.is_none(), "no gesture stays open");
    assert_eq!(a.mcp_refusal("command_run", &serde_json::Value::Null), None);
    assert_eq!(a.editor.scene, before);
    assert_eq!(a.editor.history.undo.len(), steps);
}

/// `edge.addPoint` from a script: one named edge, then the selected ones.
#[cfg(feature = "python")]
#[test]
fn a_script_adds_points_to_edges() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let (ctx, mut a) = (Context::default(), crate::tests::box_app());
    a.run(Command::Drop);
    let points = |a: &Operandi| a.editor.scene.active().unwrap().mesh.vertices.len();
    let had = points(&a);
    let named = "import operandi\noperandi.run('edge.addPoint', a=0, b=1, t=0.25)";
    let out = run_script(&mut a, &ctx, named);
    assert!(out.error.is_none(), "{out:?}");
    assert_eq!(points(&a), had + 1);
    let selected = "import operandi\noperandi.select('edge', edges=[[1, 2]])\n\
                    operandi.run('edge.addPoint position:0.5')";
    let out = run_script(&mut a, &ctx, selected);
    assert!(out.error.is_none(), "{out:?}");
    assert_eq!(points(&a), had + 2);
    // What it can't do is an error, not a quiet success.
    let missing = "import operandi\noperandi.run('edge.addPoint', a=0, b=999, t=0.5)";
    assert!(run_script(&mut a, &ctx, missing).error.is_some());
    let nothing = "import operandi\noperandi.select('edge')\noperandi.run('edge.addPoint')";
    let error = run_script(&mut a, &ctx, nothing).error.unwrap();
    assert!(error.contains("Select edges"), "{error}");
    assert_eq!(points(&a), had + 2);
}

/// `edge.addLoop` from a script cuts a loop through the named edge.
#[cfg(feature = "python")]
#[test]
fn a_script_adds_an_edge_loop() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let (ctx, mut a) = (Context::default(), crate::tests::box_app());
    a.run(Command::Drop);
    let code = "import operandi\noperandi.run('edge.addLoop', a=0, b=1, t=0.5)";
    let out = run_script(&mut a, &ctx, code);
    assert!(out.error.is_none(), "{out:?}");
    let mesh = &a.editor.scene.active().unwrap().mesh;
    assert_eq!((mesh.vertices.len(), mesh.faces.len()), (12, 10));
}

/// A camera turns in ZXY: what `item_get` reads, `put_items` writes back.
#[cfg(feature = "python")]
#[test]
fn a_cameras_rotation_reads_and_writes_back() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let (ctx, mut a) = (Context::default(), crate::tests::box_app());
    a.run(Command::Drop);
    let made = run_script(
        &mut a,
        &ctx,
        "import operandi\noperandi.run('item.create camera')",
    );
    assert!(made.error.is_none(), "{made:?}");
    let mut items = a.editor.scene.items.iter();
    let camera = items.find(|i| i.camera.is_some()).unwrap().id;
    let transform = &mut a.editor.scene.item_mut(camera).unwrap().transform;
    transform.set_rotation_order(RotationOrder::Zxy);
    transform.rotation = DVec3::new(0.3, -1.1, 0.7);
    let before = transform.clone();
    let code = format!(
        "import operandi\nt = operandi.item_get({camera})['transform']\n\
         print(t['rotation_order'])\n\
         operandi.put_items([{{'item': {camera}, 'rotation': t['rotation']}}])"
    );
    let out = run_script(&mut a, &ctx, &code);
    assert!(out.error.is_none() && out.output.contains("ZXY"), "{out:?}");
    assert_eq!(a.editor.scene.item(camera).unwrap().transform, before);
    let code = format!(
        "import operandi\noperandi.put_items([{{'item': {camera}, \
         'rotation': [0.3, -1.1, 0.7], 'rotation_order': 'xyz'}}])"
    );
    assert!(run_script(&mut a, &ctx, &code).error.is_none());
    let after = &a.editor.scene.item(camera).unwrap().transform;
    assert_eq!(after.rotation_order(), RotationOrder::Xyz);
}

/// Core knows the app's own commands by a list, so a kit's menu can name
/// one. This keeps the list whole.
#[test]
fn core_lists_every_window_command() {
    let registry = crate::command_handlers::registry();
    let hosts = registry.iter().filter(|r| r.origin == Origin::Host);
    let mut missing: Vec<&str> = hosts
        .flat_map(|r| r.entry.names())
        .filter(|name| !command_registry::is_window_command(name))
        .collect();
    missing.sort_by_key(|n| n.to_ascii_lowercase());
    assert!(
        missing.is_empty(),
        "add to command_registry/window_commands.rs, in sorted place: {missing:#?}"
    );
    let lower: Vec<String> = WINDOW_COMMANDS.iter().map(|c| c.to_lowercase()).collect();
    if let Some(i) = lower.windows(2).position(|w| w[0] >= w[1]) {
        panic!("window_commands.rs: {} is out of place", lower[i + 1]);
    }
}

const PANEL_KIT: &str = r#"
[[command]]
name = "KIT.grow"
help = "Names a mesh after its values."
example = "KIT.grow axis:X amount:0.5"
run = ["mesh.new name:{axis}-{amount}"]

[[command.arg]]
name = "axis"
type = "choice"
choices = ["X", "Y", "Z"]

[[command.arg]]
name = "amount"
type = "percent"

[[menu]]
path = "Toy/Panel"
command = "operandi.panel.popover panel:kit.KIT.tools"

[[panel]]
id = "tools"
label = "Toy Tools"

[[panel.field]]
key = "axis"
label = "Axis"
kind = "choice"
choices = ["X", "Y", "Z"]
default = 1

[[panel.field]]
key = "amount"
label = "Amount"
kind = "percent"
default = 50.0

[[panel.button]]
label = "Grow"
command = "KIT.grow"
"#;

/// A panel's choice and percentage as a kit's own `[[command]]` takes them,
/// in a kit whose menu opens the panel as a popover.
#[test]
fn a_panel_button_gives_a_typed_command_its_name_and_fraction() {
    let _turn = turn();
    let root = Root(data_root());
    put_kit(
        &root.0,
        "panelvals",
        &PANEL_KIT.replace("KIT", "panelvals"),
        &[],
    );
    let (mut a, _ctx) = start(&root.0);
    assert!(a.kits.problems.is_empty(), "{:?}", a.kits.problems);
    assert_eq!(a.kit_ui.menus.len(), 1);
    a.press_kit_panel_button("panelvals.tools", 0);
    assert_eq!(a.last_failure, None);
    let names: Vec<&str> = a
        .editor
        .scene
        .items
        .iter()
        .map(|i| i.name.as_str())
        .collect();
    assert!(names.contains(&"Y-0.5"), "{names:?}");
    // A Python command's arguments have no type: it gets the index and the
    // percentage as shown, as published kits read them.
    let panel = kit_panel::panel("panelvals.tools").unwrap();
    let plain = Takes::untyped(&["axis".into(), "amount".into()]);
    let line = button_line(&panel, 0, &plain).unwrap();
    assert_eq!(line, "panelvals.grow axis:{1} amount:{50.0}");
}

/// One edit and then a selection: Undo and Redo bring both items back.
#[cfg(feature = "python")]
#[test]
fn redo_brings_back_what_a_script_selected_last() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let (ctx, mut a) = (Context::default(), crate::tests::box_app());
    a.run(Command::Drop);
    let first = a.editor.scene.active().unwrap().id;
    for made in ["", "operandi.run('mesh.new')\n"] {
        let code = format!(
            "import operandi\noperandi.run('mesh.new')\n{made}\
             new = operandi.selection()['item']\noperandi.select_items([{first}, new])"
        );
        let out = run_script(&mut a, &ctx, &code);
        assert!(out.error.is_none(), "{out:?}");
        let selected = a.editor.scene.selected_items();
        assert_eq!(selected.len(), 2);
        a.run(Command::Undo);
        a.run(Command::Redo);
        assert_eq!(a.editor.scene.selected_items(), selected);
    }
}

/// Two `app_command` lines that run scripts, the second sent while the
/// first still runs: it waits its turn.
#[cfg(feature = "python")]
#[test]
fn a_script_sent_while_another_runs_waits_its_turn() {
    use std::sync::{Arc, Mutex};
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let (ctx, mut a) = (Context::default(), crate::tests::box_app());
    a.run(Command::Drop);
    let answers: Arc<Mutex<Vec<serde_json::Value>>> = Arc::default();
    for name in ["first", "second", "third"] {
        let code =
            format!("import operandi, time; time.sleep(0.1); operandi.run('mesh.new name:{name}')");
        let line = format!("operandi.python.run code:{{{code}}}");
        let call = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": "app_command", "arguments": {"line": line}}});
        let answers = answers.clone();
        a.mcp_queue(
            &call.to_string(),
            Box::new(move |v| answers.lock().unwrap().extend(v)),
        );
    }
    assert_eq!(answers.lock().unwrap().len(), 1, "two of them wait");
    let give_up = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while (answers.lock().unwrap().len() < 3 || a.python.running())
        && std::time::Instant::now() < give_up
    {
        a.python_frame(&ctx);
        a.serve_mcp(&ctx);
    }
    let answers = answers.lock().unwrap();
    assert_eq!(answers.len(), 3);
    for answer in answers.iter() {
        assert_ne!(answer["result"]["isError"], true, "{answer}");
    }
    let names: Vec<&str> = a
        .editor
        .scene
        .items
        .iter()
        .map(|i| i.name.as_str())
        .collect();
    let places = ["first", "second", "third"].map(|n| names.iter().position(|i| *i == n));
    assert!(
        places.iter().all(Option::is_some) && places.is_sorted(),
        "{names:?}"
    );
}

/// #2781: a `python_run` sent while a script asks Operandi things. Waiting
/// inside the call froze the app for a minute: the script needs the app's
/// frames to end. It waits on later frames, and the order they came in stays.
#[cfg(feature = "python")]
#[test]
fn a_python_run_sent_while_a_script_runs_waits_without_holding_up_the_app() {
    use serde_json::{Value, json};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let (ctx, mut a) = (Context::default(), crate::tests::box_app());
    a.run(Command::Drop);
    let busy = "import operandi, time\nend = time.monotonic() + 0.5\n\
                while time.monotonic() < end:\n    operandi.items()\n    time.sleep(0.01)\n\
                operandi.run('mesh.new name:first')";
    let line = |code: &str| json!({"line": format!("operandi.python.run code:{{{code}}}")});
    let second = "import operandi; operandi.run('mesh.new name:second'); print('hello')";
    let third = "import operandi; operandi.run('mesh.new name:third')";
    let calls = [
        ("app_command", line(busy)),
        ("python_run", json!({"code": second})),
        ("app_command", line(third)),
    ];
    let answers: Arc<Mutex<Vec<Value>>> = Arc::default();
    let sent = Instant::now();
    for (id, (tool, arguments)) in calls.into_iter().enumerate() {
        let call = json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": {"name": tool, "arguments": arguments}});
        let answers = answers.clone();
        a.mcp_queue(
            &call.to_string(),
            Box::new(move |v| answers.lock().unwrap().extend(v)),
        );
    }
    assert_eq!(answers.lock().unwrap().len(), 1, "two of them wait");
    let give_up = Instant::now() + Duration::from_secs(30);
    while (answers.lock().unwrap().len() < 3 || a.python.running()) && Instant::now() < give_up {
        a.python_frame(&ctx);
        a.serve_mcp(&ctx);
    }
    assert!(sent.elapsed() < Duration::from_secs(30), "the app froze");
    let answers = answers.lock().unwrap();
    let ids: Vec<&Value> = answers.iter().map(|answer| &answer["id"]).collect();
    assert_eq!(ids, [0, 1, 2]);
    for answer in answers.iter() {
        assert_ne!(answer["result"]["isError"], true, "{answer}");
    }
    let output = &answers[1]["result"]["structuredContent"]["output"];
    assert_eq!(output, "hello\n");
    let items = &a.editor.scene.items;
    let place = |name: &str| items.iter().position(|item| item.name == name);
    let places = ["first", "second", "third"].map(place);
    assert!(
        places.iter().all(Option::is_some) && places.is_sorted(),
        "{places:?}"
    );
}
