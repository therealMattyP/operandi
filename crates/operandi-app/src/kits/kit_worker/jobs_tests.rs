//! A kit with a program of its own, in a whole app without a window. Its
//! process is the real app program, so these tests need it built:
//! `scripts/kit-compat.sh` builds it and runs them.
use crate::commands::python_ui::Line;
use crate::*;
use operandi_core::kits::kit_get::sha256_hex;
use operandi_core::kits::kit_manifest::this_platform;
use operandi_core::kits::kit_worker_package::{LOCK_FILE, WorkerPackage};
use operandi_python::kit_jobs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(60);

/// The app program beside this test program.
fn app_program() -> PathBuf {
    let test = std::env::current_exe().unwrap();
    test.parent()
        .and_then(Path::parent)
        .expect("a test program is in target/<profile>/deps")
        .join(format!("operandi-app{}", std::env::consts::EXE_SUFFIX))
}

struct Bench {
    app: Operandi,
    root: PathBuf,
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Bench {
    fn new(tag: &str) -> Self {
        kit_jobs::own_queue_on_this_thread();
        let root = std::env::temp_dir().join(format!("operandi-jobs-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let mut app = Operandi::empty_at(data);
        app.load_palettes();
        app.kit_pythons.workers.set_program(app_program());
        Self { app, root }
    }

    /// Installs a kit with `entry` as its program and `tables` in its
    /// `kit.toml`, and turns it on as the Kit Manager's dialog does.
    fn turn_on(&mut self, id: &str, tables: &str, entry: &str) {
        let source = self.root.join(id);
        std::fs::create_dir_all(&source).unwrap();
        let manifest = format!(
            "[kit]\nid = \"{id}\"\nname = \"Jobs\"\nversion = \"1.0.0\"\napi_version = 4\nlicence = \"MIT\"\n\n[runtime]\npython = \"entry.py\"\n{tables}"
        );
        let version = operandi_python::version().unwrap();
        let minor = version.split('.').nth(1).unwrap();
        let lock = format!(
            "target = {:?}\npython_tag = \"cpython-3{minor}\"\n\n[[file]]\npath = \"entry.py\"\nsha256 = {:?}\nversion = \"1\"\nlicence = \"MIT\"\n",
            this_platform(),
            sha256_hex(entry.as_bytes())
        );
        std::fs::write(source.join("kit.toml"), manifest).unwrap();
        std::fs::write(source.join(LOCK_FILE), lock).unwrap();
        std::fs::write(source.join("entry.py"), entry).unwrap();
        self.app.execute(&format!(
            "operandi.kit.install path:{{{}}}",
            source.display()
        ));
        let installed = self.app.environment.paths().kits().join(id);
        assert!(installed.is_dir(), "{}", self.app.status);
        let digest = WorkerPackage::read(&installed).unwrap().digest;
        self.app.enable_reviewed_worker(id.into(), digest);
        self.until("the kit runs", |app| {
            app.kit_pythons.workers.status(id) == (true, "Worker on")
        });
    }

    /// Draws frames until `done`.
    fn until(&mut self, what: &str, done: impl Fn(&mut Operandi) -> bool) {
        let ctx = Context::default();
        let end = Instant::now() + WAIT;
        while !done(&mut self.app) {
            assert!(
                Instant::now() < end,
                "never: {what}; {}; {:?}",
                self.app.status,
                self.app.python.log
            );
            self.app.kit_worker_frame(&ctx);
            self.app.python_frame(&ctx);
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn labels(&self) -> Vec<String> {
        let steps = self.app.editor.history.undo.iter();
        steps.map(|step| step.label.clone()).collect()
    }
}

fn printed(app: &Operandi, text: &str) -> bool {
    let line = Line::Output(text.into());
    app.python.log.contains(&line)
}

const TURNS: &str = r#"
import operandi

def callback(request):
    return {'kind': 'echo', 'value': request}

ticks = 0

def tick():
    global ticks
    ticks += 1
    if ticks == 2:
        operandi.run('mesh.new')
        timer.stop()

def start(kit):
    global timer
    print('started ' + kit.id)
    operandi.run('mesh.new')
    operandi.post(lambda: operandi.run('mesh.new'), 'Handed Over')
    timer = operandi.every(0.05, tick, 'Tick')

def stop():
    operandi.run('mesh.new')
    print('stopped')
"#;

#[test]
#[ignore = "needs the app program: scripts/kit-compat.sh"]
fn a_kits_start_timers_and_stop_take_the_apps_turns_with_the_app_program() {
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut bench = Bench::new("turns");
    let before = bench.labels();
    bench.turn_on("jobs_turns", "", TURNS);
    bench.until("the timer ticked twice", |app| {
        let steps = app.editor.history.undo.iter();
        steps.filter(|step| step.label == "Tick").count() == 1
    });
    assert!(printed(&bench.app, "started jobs_turns"));
    let made = bench.labels()[before.len()..].to_vec();
    assert_eq!(made, ["Start Jobs", "Handed Over", "Tick"]);

    // Off at once for the person; its own stop() still gets its turn.
    bench.app.execute("operandi.kit.disable id:jobs_turns");
    assert!(!bench.app.kit_pythons.workers.status("jobs_turns").0);
    bench.until("the kit stopped", |app| printed(app, "stopped"));
    assert_eq!(bench.labels().last().unwrap(), "Stop Jobs");
    bench.until("its process ended", |app| {
        app.kit_pythons.workers.all_left()
    });
}

const COMMANDS: &str = r#"
import operandi

def grow(amount, size, turn, both, kind, name):
    operandi.run('mesh.new')
    operandi.run('mesh.new')
    print(repr((amount, size, turn, both, kind, name)))

def count(of):
    return {'of': of, 'items': len(operandi.items())}

def cheat():
    operandi.command_state('jobsKit.grow', enabled=False, reason='Cheated')
    operandi.run('mesh.new')

def twice():
    first = operandi.run('jobsKit.count', of='x', check=False)
    print('own: ' + str(first))
"#;

const TABLES: &str = r#"
[[command]]
name = "jobsKit.grow"
help = "Adds two meshes."
label = "Grow"
callback = "grow"
[[command.arg]]
name = "amount"
type = "percent"
default = "50%"
[[command.arg]]
name = "size"
type = "distance"
default = "10cm"
[[command.arg]]
name = "turn"
type = "angle"
default = "30"
[[command.arg]]
name = "both"
type = "boolean"
default = "on"
[[command.arg]]
name = "kind"
type = "choice"
choices = ["Soft", "Hard"]
default = "Soft"
[[command.arg]]
name = "name"
type = "text"
default = ""

[[command]]
name = "jobsKit.count"
help = "Counts the items."
callback = "count"
effect = "query"
[[command.arg]]
name = "of"
type = "text"

[[command]]
name = "jobsKit.cheat"
help = "Says it only answers."
callback = "cheat"
effect = "query"

[[command]]
name = "jobsKit.twice"
help = "Calls its own command."
callback = "twice"
effect = "side_effect"

[[menu]]
path = "Jobs/Grow"
command = "jobsKit.grow"
"#;

#[test]
#[ignore = "needs the app program: scripts/kit-compat.sh"]
fn a_kits_function_runs_as_a_command_with_the_app_program() {
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut bench = Bench::new("commands");
    bench.turn_on("jobs_commands", TABLES, COMMANDS);
    let before = bench.labels().len();
    let why = |app: &Operandi| app.line_state("jobsKit.grow").unwrap().unavailable;
    assert_eq!(why(&bench.app), None);

    // Typed or from a menu: one undo step, plain values.
    bench
        .app
        .execute("jobsKit.grow size:2m kind:hard name:{a b}");
    let said = "(0.5, 2.0, 30.0, True, 'Hard', 'a b')";
    bench.until("grown", |app| printed(app, said) && !app.python.running());
    assert_eq!(bench.labels()[before..], ["Grow"]);
    bench.app.execute("jobsKit.grow size:2parsecs");
    assert!(bench.app.status.contains("size"), "{}", bench.app.status);
    bench.app.execute("jobsKit.count of:them");
    bench.until("answered", |app| app.status.contains("\"of\""));

    // A script waits for it, gets its value, and stays one undo step.
    let items = bench.app.editor.scene.items.len();
    let code = "operandi.run('mesh.new')\na = operandi.run('jobsKit.grow')\nb = operandi.run('jobsKit.count', of='me')\nprint(str(a) + str(b))\n";
    let script = operandi_python::Source::file_text(format!("import operandi\n{code}"), "s.py");
    bench.app.python_start(script);
    let answer = format!("None{{'of': 'me', 'items': {}}}", items + 3);
    bench.until("the script has its answers", |app| printed(app, &answer));
    bench.until("the script ended", |app| !app.python.running());
    assert_eq!(bench.labels()[before..], ["Grow", "Script s.py"]);

    // An AI app's `command_run` waits for it too.
    let call = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"command_run","arguments":{"command":"jobsKit.count","args":{"of":"us"}}}}"#;
    let answer = bench.app.mcp_answer(call).unwrap();
    let value = &answer["result"]["structuredContent"]["value"];
    assert_eq!(value["of"], "us", "{answer}");

    // Its own command while it runs one: refused, not stuck.
    bench.app.execute("jobsKit.twice");
    bench.until("refused", |app| printed(app, "own: False"));

    // It greys its own button, and a query can't change the scene.
    let before = (bench.labels(), bench.app.editor.scene.items.len());
    bench.app.execute("jobsKit.cheat");
    bench.until("the query was refused", |app| {
        app.status
            .contains("is a query, so it can't change the scene")
    });
    let after = (bench.labels(), bench.app.editor.scene.items.len());
    assert_eq!(after, before);
    assert_eq!(why(&bench.app).as_deref(), Some("Cheated"));
    bench.app.execute("jobsKit.grow");
    assert_eq!(bench.app.status, "jobsKit.grow: Cheated");
    let asked = bench.app.kit_script("jobsKit.grow").map(|run| run.err());
    assert_eq!(asked, Some(Some("jobsKit.grow: Cheated".into())));

    bench.app.kit_pythons.workers.stop("jobs_commands");
    assert_eq!(why(&bench.app).as_deref(), Some("Kit jobs_commands is off"));
    bench.app.execute("jobsKit.grow");
    assert!(bench.app.status.contains("is off"), "{}", bench.app.status);
}

const MESH_TABLES: &str = r#"
[[meshop]]
name = "tent"
label = "Tent"
callback = "tent"
effect = "mesh"
time = true

[[meshop.field]]
key = "height"
label = "Height"
kind = "distance"
default = 2.0

[[command]]
name = "jobsMesh.raise"
help = "Lifts the mesh."
label = "Raise"
callback = "raise_it"
"#;

const MESH_ENTRY: &str = r#"
import operandi

def tent(mesh, values, context):
    assert context.time == 0.0
    top = mesh.add_point((0.5, values['height'], 0.5))
    corners = mesh.polygons[0]
    del mesh.polygons[0]
    for a, b in zip(corners, corners[1:] + corners[:1]):
        mesh.add_polygon((a, b, top), material='Canvas')

def raise_it():
    mesh = operandi.mesh_read()
    mesh.points = [(x, y + 1, z) for x, y, z in mesh.points]
    mesh.weights['Lift'] = {0: 1.0}
    print('notes ' + str(operandi.mesh_write(mesh)))
    print('polygons ' + str(len(operandi.mesh_read(evaluated=True).polygons)))
"#;

#[test]
#[ignore = "needs the app program: scripts/kit-compat.sh"]
fn a_kits_whole_mesh_step_and_command_with_the_app_program() {
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut bench = Bench::new("mesh");
    bench.turn_on("jobs_mesh", MESH_TABLES, MESH_ENTRY);
    bench.app.execute("mesh.new");
    let editor = &mut bench.app.editor;
    let id = editor.scene.selection.item.unwrap();
    let square = vec![[0., 0., 0.], [0., 0., 1.], [1., 0., 1.], [1., 0., 0.]];
    editor
        .set_mesh_data(None, square, Some(vec![vec![0, 1, 2, 3]]))
        .unwrap();
    editor
        .scene
        .item_mut(id)
        .unwrap()
        .mesh
        .attributes
        .vertex_sets = [("Pegs".into(), [0, 1].into())].into();
    bench.app.execute("meshop.create type:jobs_mesh.tent.item");
    let shown = |app: &Operandi| {
        let shown = app
            .editor
            .evaluated(operandi_core::evaluate::Purpose::Final);
        shown.item(id).unwrap().mesh.open().clone()
    };
    let tent = shown(&bench.app);
    assert_eq!((tent.vertices.len(), tent.faces.len()), (5, 4));
    assert_eq!(tent.vertices[4].y, 2.0);
    assert!(tent.faces.iter().all(|f| f.material == "Canvas"));
    assert_eq!(tent.attributes.vertex_sets["Pegs"], [0, 1].into());

    // Its command reads and writes the item from its own program.
    let before = bench.labels().len();
    bench.app.execute("jobsMesh.raise");
    bench.until("raised", |app| {
        printed(app, "polygons 4") && !app.python.running()
    });
    assert!(printed(&bench.app, "notes []"));
    assert_eq!(bench.labels()[before..], ["Raise"]);
    let mesh = bench.app.editor.scene.item(id).unwrap().mesh.open();
    assert_eq!(mesh.vertices[2].y, 1.0);
    assert_eq!(mesh.attributes.point_weights["Lift"], [(0, 1.0)].into());
    assert_eq!(mesh.attributes.vertex_sets["Pegs"], [0, 1].into());

    // Off: the step passes its input through.
    bench.app.kit_pythons.workers.stop("jobs_mesh");
    assert_eq!(shown(&bench.app).faces.len(), 1);
}

const PICKY_TABLES: &str = r#"
[[tool]]
id = "raise"
label = "Raise"
evaluate = "raise_points"

[[tool.field]]
key = "height"
kind = "distance"
default = 0.0
"#;

const PICKY_ENTRY: &str = r#"
def raise_points(mesh, values, context):
    if values['height'] > 5:
        raise ValueError('Raise goes no higher than 5 m')
    for p, (x, y, z) in enumerate(mesh.points):
        mesh.points[p] = (x, y + values['height'], z)
"#;

/// A tool that says no to a value is still there for the next value: the
/// sentence shows, the mesh keeps its last good result and the kit stays on.
#[test]
#[ignore = "needs the app program: scripts/kit-compat.sh"]
fn a_kits_tool_that_refuses_a_value_stays_on_with_the_app_program() {
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut bench = Bench::new("picky");
    bench.turn_on("jobs_picky", PICKY_TABLES, PICKY_ENTRY);
    let editor = &mut bench.app.editor;
    editor.dispatch(Command::NewMesh).unwrap();
    let id = editor.scene.selection.item.unwrap();
    editor.scene.item_mut(id).unwrap().mesh = crate::drag_anywhere_tests::grid().into();
    let base = editor.scene.item(id).unwrap().mesh.vertices[0].y;
    let height =
        move |app: &Operandi| app.editor.scene.item(id).unwrap().mesh.open().vertices[0].y - base;
    bench.app.execute("tool.set kit.jobs_picky.raise on");
    bench
        .app
        .execute("tool.attr kit.jobs_picky.raise height 2m");
    bench.until("the first value", |app| (height(app) - 2.).abs() < 1e-9);
    bench
        .app
        .execute("tool.attr kit.jobs_picky.raise height 6m");
    bench.until("the kit's sentence", |app| {
        app.status.contains("Raise goes no higher than 5 m")
    });
    assert!(
        (height(&bench.app) - 2.).abs() < 1e-9,
        "the last good result stays"
    );
    bench
        .app
        .execute("tool.attr kit.jobs_picky.raise height 3m");
    bench.until("the next value", |app| (height(app) - 3.).abs() < 1e-9);
    assert_eq!(
        bench.app.kit_pythons.workers.status("jobs_picky"),
        (true, "Worker on")
    );
    bench.app.execute("tool.set kit.jobs_picky.raise off");
}

const ASKS: &str = r#"
import operandi

def pick():
    return operandi.ask('Which one?', ('First', 'Second', 'Cancel'))

def give_up():
    operandi.run('mesh.new')
    operandi.run('mesh.new')
    raise operandi.Cancelled()
"#;

const ASKS_TABLES: &str = r#"
[[command]]
name = "jobsKit.pick"
help = "Asks which one."
callback = "pick"
effect = "side_effect"

[[command]]
name = "jobsKit.giveUp"
help = "Adds two meshes, then cancels."
label = "Give Up"
callback = "give_up"
"#;

/// A question from a kit's own process waits as one from a script here does,
/// also when a script called the kit's command.
#[test]
#[ignore = "needs the app program: scripts/kit-compat.sh"]
fn a_kit_in_its_own_process_asks_the_person_with_the_app_program() {
    use eframe::egui::{Event, Key, Modifiers};
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut bench = Bench::new("asks");
    bench.turn_on("jobs_asks", ASKS_TABLES, ASKS);
    let code = "import operandi\nprint('picked ' + str(operandi.run('jobsKit.pick')))\n";
    let script = operandi_python::Source::file_text(code, "s.py");
    bench.app.python_start(script);
    let ctx = Context::default();
    let frame = |app: &mut Operandi, events: Vec<Event>| {
        let _ = crate::tests::draw(app, &ctx, egui::vec2(1400., 900.), events);
    };
    bench.until("the question is up", |app| app.python.ask.needs_frame());
    // The first frame of a dialog ignores Return (UIC-85).
    for _ in 0..2 {
        frame(&mut bench.app, vec![]);
    }
    assert_eq!(bench.app.open_dialog(), Some("script's question"));
    let enter = Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    frame(&mut bench.app, vec![enter]);
    bench.until("the script has the answer", |app| printed(app, "picked 0"));
    assert_eq!(bench.app.open_dialog(), None);

    // One that ends itself by canceling takes back what it did.
    let before = (bench.labels(), bench.app.editor.scene.items.len());
    bench.app.execute("jobsKit.giveUp");
    bench.until("it gave up", |app| app.status.contains("canceled"));
    assert_eq!(bench.app.status, "Give Up canceled; nothing changed");
    let after = (bench.labels(), bench.app.editor.scene.items.len());
    assert_eq!(after, before);
}

/// The example kit's tool: started from the menu's line, changed, dropped
/// and undone, with its own process making every mesh.
#[test]
#[ignore = "needs the app program: scripts/kit-compat.sh"]
fn a_kits_modeling_tool_with_the_app_program() {
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    const MANIFEST: &str = include_str!("../../../../../examples/kits/panel_press/kit.toml");
    const PRESS: &str = include_str!("../../../../../examples/kits/panel_press/press.py");
    let (_, tables) = MANIFEST.split_once("python = \"press.py\"").unwrap();
    let mut bench = Bench::new("tool");
    bench.turn_on("jobs_tool", tables, PRESS);
    let entries = bench.app.kit_menu_entries();
    let made: Vec<_> = entries
        .iter()
        .map(|e| (e.decl.path.as_str(), e.decl.command.as_str()))
        .collect();
    let line = "tool.set kit.jobs_tool.press on";
    assert_eq!(made, [("Kits/Jobs/Panel Press", line)]);

    let editor = &mut bench.app.editor;
    editor.dispatch(Command::NewMesh).unwrap();
    let id = editor.scene.selection.item.unwrap();
    editor.scene.item_mut(id).unwrap().mesh = crate::drag_anywhere_tests::grid().into();
    editor.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    editor.scene.selection.faces = vec![4].into();
    let before = bench.labels().len();
    let faces = |app: &Operandi| app.editor.scene.item(id).unwrap().mesh.faces.len();
    bench.app.execute(line);
    // One frame never waits for the kit: the values show later.
    bench
        .app
        .execute("tool.attr kit.jobs_tool.press width 20cm");
    bench.app.execute("tool.attr kit.jobs_tool.press depth 1m");
    let middle = |app: &Operandi| {
        let mesh = app.editor.scene.item(id).unwrap().mesh.open();
        mesh.vertices[mesh.faces[4].vertices[0] as usize]
    };
    let there = DVec3::new(1.2, 1.2, 1.);
    bench.until("the newest values", |app| {
        middle(app).distance(there) < 1e-9
    });
    // Drop straight after a change keeps that change.
    bench.app.execute("tool.attr kit.jobs_tool.press depth 2m");
    bench.app.execute("tool.set kit.jobs_tool.press off");
    assert_eq!(middle(&bench.app).z, 2.);
    assert_eq!(*bench.app.editor.scene.selection.faces, [4]);
    assert_eq!(bench.labels().len(), before + 1, "{:?}", bench.labels());

    // An AI app runs it in one call.
    let ask = |bench: &mut Bench, name: &str, arguments: serde_json::Value| {
        let call = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": name, "arguments": arguments}});
        let answer = bench.app.mcp_answer(&call.to_string()).unwrap();
        assert!(answer["error"].is_null(), "{answer}");
        assert_ne!(answer["result"]["isError"], true, "{answer}");
    };
    let values = serde_json::json!({"width": 0.1});
    ask(
        &mut bench,
        "tool_run",
        serde_json::json!({"tool": "kit.jobs_tool.press", "params": values}),
    );
    assert_eq!(faces(&bench.app), 17);
    bench.app.execute("app.undo");
    assert_eq!(faces(&bench.app), 13);

    // The same function as a Mesh Stack step, on the polygon selected now.
    bench.app.execute("meshop.create type:jobs_tool.press.item");
    let item = bench.app.editor.scene.item(id).unwrap();
    let op = item.mesh_stack.as_ref().unwrap().ops.last().unwrap().id;
    ask(
        &mut bench,
        "meshop_set",
        serde_json::json!({"op": format!("op:{id}:{op}"), "values": values}),
    );
    let shown = bench
        .app
        .editor
        .evaluated(operandi_core::evaluate::Purpose::Final);
    assert_eq!(shown.item(id).unwrap().mesh.faces.len(), 17);

    // Undo and redo work with the kit off.
    bench.app.kit_pythons.workers.stop("jobs_tool");
    assert!(bench.app.kit_menu_entries().is_empty());
    bench.app.execute(line);
    assert!(
        bench.app.status.contains("No kit that is on"),
        "{}",
        bench.app.status
    );
    for _ in 0..3 {
        bench.app.execute("app.undo");
    }
    assert_eq!(faces(&bench.app), 9, "{:?}", bench.labels());
    bench.app.execute("app.redo");
    assert_eq!((faces(&bench.app), middle(&bench.app).z), (13, 2.));
}

/// The example kit that hears clicks: studs from a script's events, undone
/// one by one, dropped, and made again by an AI app in one call.
#[test]
#[ignore = "needs the app program: scripts/kit-compat.sh"]
fn a_kits_click_tool_with_the_app_program() {
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    const MANIFEST: &str = include_str!("../../../../../examples/kits/stud_placer/kit.toml");
    const STUDS: &str = include_str!("../../../../../examples/kits/stud_placer/studs.py");
    let (_, tables) = MANIFEST.split_once("python = \"studs.py\"").unwrap();
    let mut bench = Bench::new("clicks");
    bench.turn_on("jobs_clicks", tables, STUDS);
    let before = bench.app.editor.scene.items.len();
    let studs = |app: &Operandi| {
        let items = &app.editor.scene.items;
        let made = items.iter().find(|i| i.name == "Studs");
        made.map_or(0, |i| i.mesh.faces.len() / 6)
    };
    bench.app.execute("tool.set kit.jobs_clicks.place on");
    let click = |x: f64| {
        format!(
            "{{\"kind\":\"press\",\"position\":[{x},0,0]}},\
             {{\"kind\":\"drag\",\"position\":[{x},0,1]}},\
             {{\"kind\":\"release\",\"position\":[{x},0,1]}}"
        )
    };
    let line = |events: &str| format!("tool.event kit.jobs_clicks.place {{[{events}]}}");
    bench.app.execute(&line(&click(0.)));
    assert_eq!(studs(&bench.app), 1, "{}", bench.app.status);
    bench.app.execute(&line(&click(2.)));
    assert_eq!(studs(&bench.app), 2, "{}", bench.app.status);
    let drawn = |app: &Operandi| {
        let live = app.editor.session.live.as_ref().unwrap();
        live.params.kit_event.as_ref().unwrap().draw.len()
    };
    assert_eq!(drawn(&bench.app), 2);
    // Taking hold of the first one's mark moves it.
    let hold = r#"{"kind":"press","handle":0,"position":[0,0,1]},
        {"kind":"drag","handle":0,"position":[5,0,0]},{"kind":"release","handle":0}"#;
    bench.app.execute(&line(hold));
    let far = |app: &Operandi| {
        let made = app.editor.scene.items.iter().find(|i| i.name == "Studs");
        let mesh = made.unwrap().mesh.open();
        mesh.vertices.iter().map(|p| p.x).fold(f64::MIN, f64::max)
    };
    assert!((far(&bench.app) - 5.05).abs() < 1e-9, "{}", far(&bench.app));
    bench.app.execute("app.undo");
    assert!((far(&bench.app) - 2.05).abs() < 1e-9);
    // A new value goes to every stud, when the kit gets to it.
    bench
        .app
        .execute("tool.attr kit.jobs_clicks.place size 20cm");
    bench.until("wider studs", |app| (far(app) - 2.1).abs() < 1e-9);
    let backspace = r#"{"kind":"key","key":"backspace"}"#;
    bench.app.execute(&line(backspace));
    assert_eq!(studs(&bench.app), 1);
    bench.app.execute("app.undo");
    assert_eq!(studs(&bench.app), 2);
    let steps = bench.labels().len();
    bench.app.execute("tool.set kit.jobs_clicks.place off");
    assert_eq!(bench.labels().len(), steps + 1, "{:?}", bench.labels());
    bench.app.execute("app.undo");
    assert_eq!(bench.app.editor.scene.items.len(), before);

    let events: serde_json::Value =
        serde_json::from_str(&format!("[{},{}]", click(0.), click(3.))).unwrap();
    let call = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": "tool_run", "arguments":
            {"tool": "kit.jobs_clicks.place", "params": {"height": 0.5}, "events": events}}});
    let answer = bench.app.mcp_answer(&call.to_string()).unwrap();
    assert_ne!(answer["result"]["isError"], true, "{answer}");
    assert_eq!(studs(&bench.app), 2, "{answer}");
    assert!(bench.app.editor.session.live.is_none());
    bench.app.execute("app.undo");
    assert_eq!(bench.app.editor.scene.items.len(), before);
}

/// The example kit's falloff through a live tool and a Mesh Stack step,
/// weighed by its own process.
#[test]
#[ignore = "needs the app program: scripts/kit-compat.sh"]
fn a_kits_falloff_with_the_app_program() {
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    const MANIFEST: &str = include_str!("../../../../../examples/kits/box_falloff/kit.toml");
    const BOX: &str = include_str!("../../../../../examples/kits/box_falloff/box.py");
    let (_, tables) = MANIFEST.split_once("python = \"box.py\"").unwrap();
    let mut bench = Bench::new("falloff");
    bench.turn_on("jobs_falloff", tables, BOX);
    let editor = &mut bench.app.editor;
    editor.dispatch(Command::NewMesh).unwrap();
    let id = editor.scene.selection.item.unwrap();
    editor.scene.item_mut(id).unwrap().mesh = crate::drag_anywhere_tests::grid().into();
    editor.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    // The grid's points are 1 m apart from (0, 0): the box has the middle
    // of its first side and fades to nothing 2 m from there.
    let depths = |app: &Operandi, purpose: Option<operandi_core::evaluate::Purpose>| {
        let of = |scene: &operandi_core::Scene| {
            let mesh = scene.item(id).unwrap().mesh.open();
            let row = mesh.vertices.iter().filter(|p| p.y.abs() < 1e-9);
            let mut row: Vec<_> = row.map(|p| (p.x, p.z)).collect();
            row.sort_by(|a, b| a.0.total_cmp(&b.0));
            row.into_iter().map(|(_, z)| z).collect::<Vec<_>>()
        };
        match purpose {
            Some(purpose) => of(&app.editor.evaluated(purpose)),
            None => of(&app.editor.scene),
        }
    };
    let flat = depths(&bench.app, None);
    let faded: Vec<f64> = (0..flat.len())
        .map(|n| (1.0 - n as f64 / 2.0).max(0.0))
        .collect();
    let name = "falloff.kit.jobs_falloff.box";
    let sizes = "sizeX:2 sizeY:9 sizeZ:9 soft:1";
    bench.app.execute(&format!("{name} {sizes}"));
    bench.app.execute("tool.set TransformMove on");
    bench.app.execute("tool.attr TransformMove delta2 1m");
    bench.until("the kit's weights", |app| depths(app, None) == faded);
    // Drop straight after a change keeps that change.
    bench.app.execute("Falloff none");
    bench
        .app
        .execute(&format!("{name} sizeX:0.5 sizeY:9 sizeZ:9 soft:0"));
    bench.app.execute("tool.set TransformMove off");
    let mut first = vec![0.0; flat.len()];
    first[0] = 1.0;
    assert_eq!(depths(&bench.app, None), first, "{}", bench.app.status);
    bench.app.execute("app.undo");
    assert_eq!(depths(&bench.app, None), flat);

    // An AI app: the tool under the falloff, in one call.
    let call = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": "tool_run", "arguments":
            {"tool": "TransformMove", "params": {"delta": [0.0, 0.0, 1.0]}, "falloffs":
                [{"type": name, "sizeX": 2, "sizeY": 9, "sizeZ": 9, "soft": 1}]}}});
    let answer = bench.app.mcp_answer(&call.to_string()).unwrap();
    assert_ne!(answer["result"]["isError"], true, "{answer}");
    assert_eq!(depths(&bench.app, None), faded, "{answer}");
    bench.app.execute("app.undo");

    // The same falloff on a Mesh Stack step.
    bench.app.execute("meshop.create type:xfrm.push.item");
    let stack = bench.app.editor.scene.item(id).unwrap();
    let op = stack.mesh_stack.as_ref().unwrap().ops.last().unwrap().id;
    let set = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": "meshop_set", "arguments":
            {"op": format!("op:{id}:{op}"), "values": {"dist": 1.0}}}});
    let answer = bench.app.mcp_answer(&set.to_string()).unwrap();
    assert_ne!(answer["result"]["isError"], true, "{answer}");
    let made = Some(operandi_core::evaluate::Purpose::Final);
    let everywhere = depths(&bench.app, made);
    assert!(everywhere.iter().all(|z| z.abs() == 1.0), "{everywhere:?}");
    bench.app.execute(&format!("meshop.falloffAdd type:{name}"));
    let items = bench.app.editor.scene.items.iter();
    let falloff = items.filter(|i| i.falloff.is_some()).map(|i| i.id).max();
    let falloff = falloff.unwrap_or_else(|| panic!("{}", bench.app.status));
    let values = serde_json::json!({"sizeX": 2, "sizeY": 9, "sizeZ": 9, "soft": 1});
    bench.app.execute(&format!(
        "meshop.falloffSet falloff:{falloff} values:{{{values}}}"
    ));
    let weighed: Vec<f64> = depths(&bench.app, made).iter().map(|z| z.abs()).collect();
    assert_eq!(weighed, faded, "{}", bench.app.status);
    // Off, the step does without it.
    bench.app.kit_pythons.workers.stop("jobs_falloff");
    assert_eq!(depths(&bench.app, made), everywhere);
}

const HEARS: &str = r#"
import operandi

def callback(request):
    return {'kind': 'echo', 'value': request}

def heard(event):
    print('heard ' + event['kind'] + ' ' + event['cause'])
    try:
        operandi.run('mesh.new')
    except operandi.CommandError as e:
        print('refused: ' + str('operandi.post' in str(e)))

def start(kit):
    operandi.on('item_added', heard)
"#;

/// A kit in its own process hears of changes, can't edit while it does, and
/// is forgotten once it is off.
#[test]
#[ignore = "needs the app program: scripts/kit-compat.sh"]
fn a_kit_in_its_own_process_hears_of_changes_with_the_app_program() {
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut bench = Bench::new("hears");
    bench.turn_on("jobs_hears", "", HEARS);
    bench.until("it listens", |app| {
        app.kit_pythons.changes.listens("jobs_hears")
    });
    let before = bench.app.editor.scene.items.len();
    bench.app.execute("mesh.new");
    bench.until("it heard", |app| printed(app, "heard item_added edit"));
    bench.until("its edit was refused", |app| printed(app, "refused: True"));
    assert_eq!(bench.app.editor.scene.items.len(), before + 1);
    bench.app.execute("operandi.kit.disable id:jobs_hears");
    bench.until("it is forgotten", |app| {
        !app.kit_pythons.changes.listens("jobs_hears")
    });
}

/// The example kit whose rule is a selection in the Mesh Stack and a tool:
/// added, changed, kept while the kit is off, and clicked.
#[test]
#[ignore = "needs the app program: scripts/kit-compat.sh"]
fn a_kits_selection_step_with_the_app_program() {
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    const MANIFEST: &str = include_str!("../../../../../examples/kits/same_way/kit.toml");
    const PYTHON: &str = include_str!("../../../../../examples/kits/same_way/same_way.py");
    let (_, tables) = MANIFEST.split_once("python = \"same_way.py\"").unwrap();
    let mut bench = Bench::new("picks");
    bench.turn_on("jobs_picks", tables, PYTHON);

    let editor = &mut bench.app.editor;
    editor.dispatch(Command::NewMesh).unwrap();
    let id = editor.scene.selection.item.unwrap();
    editor.scene.item_mut(id).unwrap().mesh = crate::drag_anywhere_tests::grid().into();
    let edges = editor.scene.item(id).unwrap().mesh.open().edges();
    // Every edge of the flat grid runs one of two ways: half of them each.
    let half = edges.len() / 2;

    bench.app.execute("meshop.create type:setvmap.subd.item");
    let editor = &mut bench.app.editor;
    let item = editor.scene.item(id).unwrap();
    let op = item.mesh_stack.as_ref().unwrap().ops[0].id;
    let values = [("MapValue".into(), 1.0.into())].into_iter().collect();
    let op = operandi_core::mesh_stack_editor::OpRef { item: id, op };
    editor.dispatch(Command::MeshOpSet { op, values }).unwrap();
    bench.app.execute("selop.create type:index.selop.item");
    bench
        .app
        .execute("selop.create type:jobs_picks.edges.selop");
    let picked = |app: &mut Operandi| {
        let shown = app
            .editor
            .evaluated(operandi_core::evaluate::Purpose::Final);
        shown.item(id).unwrap().mesh.open().attributes.creases.len()
    };
    let status = |app: &Operandi| {
        let item = app.editor.scene.item(id).unwrap();
        let result = app.editor.mesh_stack.current(&app.editor.scene, item);
        format!("{:?}", result.unwrap().statuses)
    };
    let edit = |app: &mut Operandi, index: usize, values: serde_json::Value| {
        let args = serde_json::json!({"index": index, "values": values});
        operandi_core::command_exec::run(&mut app.editor, "selop.edit", args.as_object().unwrap())
            .unwrap();
    };
    edit(&mut bench.app, 0, serde_json::json!({"index": "0"}));
    assert_eq!(picked(&mut bench.app), half, "{}", status(&bench.app));
    // A quarter turn finds the others as well.
    let quarter = std::f64::consts::FRAC_PI_2;
    edit(&mut bench.app, 1, serde_json::json!({"angle": quarter}));
    assert_eq!(picked(&mut bench.app), 2 * half, "{}", status(&bench.app));
    bench.app.execute("app.undo");
    assert_eq!(picked(&mut bench.app), half);

    // The tool selects on the mesh itself: the stack goes first.
    for _ in 0..5 {
        bench.app.execute("app.undo");
    }
    let stack = &bench.app.editor.scene.item(id).unwrap().mesh_stack;
    assert!(stack.is_none(), "{:?}", bench.labels());
    let press = format!(
        r#"{{"kind":"press","position":[0.5,0.01,0],"hit":{{"item":{id},"polygon":0,"position":[0.5,0.01,0],"normal":[0,0,1]}}}},{{"kind":"release"}}"#
    );
    bench.app.execute("tool.set kit.jobs_picks.click on");
    bench
        .app
        .execute(&format!("tool.event kit.jobs_picks.click {{[{press}]}}"));
    let selection = &bench.app.editor.scene.selection;
    assert_eq!(selection.mode, Mode::Edge, "{}", bench.app.status);
    assert_eq!(selection.edges.len(), half);
    bench.app.execute("tool.set kit.jobs_picks.click off");
    assert_eq!(bench.app.editor.scene.selection.edges.len(), half);

    // With the kit off, the step is kept and says what it needs.
    bench.app.execute("meshop.create type:setvmap.subd.item");
    bench
        .app
        .execute("selop.create type:jobs_picks.edges.selop");
    bench.app.kit_pythons.workers.stop("jobs_picks");
    picked(&mut bench.app);
    let said = status(&bench.app);
    assert!(said.contains("needs the kit"), "{said}");
}
