//! A kit greys and lights its own buttons (kit_command_state.rs): by what a
//! command `needs`, and by `operandi.command_state`.
use super::kit_tutorial_tests::kit_table_and_python_turns;
use crate::*;
use operandi_core::Mode;
use operandi_core::command_runtime::CommandState;
use operandi_core::kits::kit_panel;
use operandi_python::{Source, kit_jobs};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const TABLES: &str = r#"
[python]

[[python.command]]
name = "sync"
label = "Sync"

[[python.command]]
name = "link"
label = "Link"
args = ["on"]

[[python.command]]
name = "bridge"
label = "Bridge"
answers = true
needs = { modes = ["edge"], selection = 1 }

[[python.command]]
name = "count"
label = "Count"
args = ["add"]
effect = "query"

[[command]]
name = "stateLines.two"
help = "Adds a mesh once two items are selected."
run = ["mesh.new"]
needs = { modes = ["item"], selection = 2 }

[[menu]]
path = "State/Sync"
command = "ID.sync"

[[menu]]
path = "State/Bridge"
command = "ID.bridge"

[[panel]]
id = "main"
label = "State"

[[panel.button]]
label = "Sync"
command = "ID.sync"

[[panel.button]]
label = "Bridge"
command = "ID.bridge"

[[panel.button]]
label = "Undo"
command = "app.undo"
"#;

const CODE: &str = r#"
import operandi

def start(kit):
    operandi.command_state('sync', enabled=False, reason='Turn on Link first')

def stop():
    operandi.command_state('sync', enabled=False)
    print('stopped cleanly')

def sync():
    print('synced')

def link(on):
    on = on == 'true'
    operandi.command_state('link', lit=on)
    if on:
        operandi.command_state('sync', enabled=True)
    else:
        operandi.command_state('sync', enabled=False)

def bridge():
    return 'bridged'

def count(add='false'):
    if add == 'true':
        operandi.run('mesh.new')
    return len(operandi.items())
"#;

struct Bench {
    app: Operandi,
    root: PathBuf,
    ctx: Context,
    id: &'static str,
}

impl Drop for Bench {
    fn drop(&mut self) {
        self.app
            .execute(&format!("operandi.kit.disable id:{}", self.id));
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Bench {
    /// An app with the kit above on, as `id`: kits' modules and panels are
    /// one per process.
    fn new(id: &'static str) -> Self {
        kit_jobs::own_queue_on_this_thread();
        let root = std::env::temp_dir().join(format!("operandi-{id}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (data, kit) = (root.join("data"), root.join(id));
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(kit.join("python").join(id)).unwrap();
        std::fs::write(kit.join("python").join(id).join("__init__.py"), CODE).unwrap();
        let manifest = format!(
            "[kit]\nid = \"{id}\"\nname = \"State Toy\"\nversion = \"1.0.0\"\napi_version = 2\nlicence = \"MIT\"\n{}",
            TABLES.replace("ID", id)
        );
        std::fs::write(kit.join("kit.toml"), manifest).unwrap();
        let mut app = Operandi::empty_at(data);
        app.load_palettes();
        app.execute(&format!("operandi.kit.install path:{{{}}}", kit.display()));
        app.execute(&format!("operandi.kit.enable id:{id}"));
        assert!(app.status.contains("is on"), "{}", app.status);
        let mut bench = Self {
            app,
            root,
            ctx: Context::default(),
            id,
        };
        bench.settle();
        bench
    }

    /// Frames until every waiting job and script has ended.
    fn settle(&mut self) {
        let end = Instant::now() + Duration::from_secs(30);
        while self.app.python.running() || kit_jobs::waiting() {
            assert!(Instant::now() < end, "{:?}", self.app.python.log);
            self.app.python_frame(&self.ctx);
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn run(&mut self, command: &str) {
        self.app.execute(&format!("{}.{command}", self.id));
        self.settle();
    }

    /// Runs `code` as a script; what it printed.
    fn script(&mut self, code: &str) -> String {
        let code = format!("import operandi\n{}", code.replace("ID", self.id));
        self.app.python_start(Source::file_text(code, "s.py"));
        self.settle();
        let last = self.app.python.last.take().unwrap();
        assert!(last.ok, "{:?}", last.error);
        last.output
    }

    fn state(&self, command: &str) -> CommandState {
        self.app
            .line_state(&format!("{}.{command}", self.id))
            .unwrap()
    }

    fn why(&self, command: &str) -> Option<String> {
        self.state(command).unavailable
    }
}

#[test]
fn a_kit_greys_and_lights_its_own_commands() {
    let _turns = kit_table_and_python_turns();
    let mut b = Bench::new("state_push");
    let off = Some("Turn on Link first".to_owned());
    assert_eq!(b.why("sync"), off);
    b.run("sync");
    assert_eq!(b.app.status, "state_push.sync: Turn on Link first");
    let asked =
        "print(operandi.enabled('ID.sync')['reason'], operandi.run('ID.sync', check=False))";
    assert_eq!(b.script(asked), "Turn on Link first False\n");

    b.run("link on:true");
    assert_eq!(b.state("link"), CommandState::lit(true));
    assert_eq!(b.state("sync"), CommandState::default());
    b.run("sync");
    assert_eq!(b.app.status, "State Toy Sync…");
    b.run("link on:false");
    assert!(!b.state("link").on);
    assert_eq!(b.why("sync").as_deref(), Some("Not available now"));

    // From a script: the full name, and only a kit's command.
    b.script("operandi.command_state('ID.sync', lit=True)");
    assert!(b.state("sync").on && b.why("sync").is_some());
    let wrong = "
for name, kit in (('mesh.new', None), ('ID.nope', None), ('ID.sync', 'other_kit'), ('stateLines.two', 'other_kit')):
    try:
        operandi.command_state(name, enabled=True, kit=kit)
        print('taken')
    except operandi.CommandError as e:
        print(e)
try:
    operandi.command_state('ID.sync', reason='why')
except ValueError as e:
    print(e)";
    let said = b.script(wrong);
    let said: Vec<&str> = said.lines().collect();
    assert_eq!(said[0], "No kit has a command mesh.new");
    assert_eq!(said[1], "No kit has a command state_push.nope");
    assert_eq!(
        said[2],
        "state_push.sync is kit state_push's command, not other_kit's"
    );
    assert!(said[3].contains("not other_kit's"), "{said:?}");
    assert_eq!(said[4], "reason goes with enabled=False");

    // Off: its last words change nothing, and it starts clean.
    b.app.execute("operandi.kit.disable id:state_push");
    b.settle();
    let clean = crate::commands::python_ui::Line::Output("stopped cleanly".into());
    assert!(b.app.python.log.contains(&clean), "{:?}", b.app.python.log);
    assert!(b.app.line_state("state_push.sync").is_none());
    b.app.execute("operandi.kit.enable id:state_push");
    assert_eq!(b.state("sync"), CommandState::default(), "not started yet");
    b.settle();
    assert_eq!(b.why("sync"), off);
}

#[test]
fn a_command_waits_for_what_it_needs() {
    let _turns = kit_table_and_python_turns();
    let mut b = Bench::new("state_needs");
    b.app.execute("mesh.new");
    b.app.editor.scene.selection.mode = Mode::Item;
    assert_eq!(b.why("bridge").as_deref(), Some("Needs Edge mode"));
    b.run("bridge");
    assert_eq!(b.app.status, "state_needs.bridge: Needs Edge mode");
    b.app.editor.scene.selection.mode = Mode::Edge;
    assert_eq!(b.why("bridge").as_deref(), Some("Select an edge first"));
    let run = "print(operandi.run('ID.bridge', check=False))";
    assert_eq!(b.script(run), "False\n");
    b.app.editor.scene.selection.edges = vec![(0, 1)].into();
    assert_eq!(b.why("bridge"), None);
    assert_eq!(b.script(run), "bridged\n");

    // Commands made of lines, in the app and without it.
    let line = "stateLines.two";
    let why = |a: &Operandi| a.line_state(line).unwrap().unavailable;
    assert_eq!(why(&b.app).as_deref(), Some("Needs Item mode"));
    b.app.editor.scene.selection.mode = Mode::Item;
    let short = "Select at least 2 items first";
    assert_eq!(why(&b.app).as_deref(), Some(short));
    let items = b.app.editor.scene.items.len();
    b.app.execute(line);
    assert_eq!(b.app.status, format!("{line}: {short}"));
    b.app.share_kit_commands();
    let headless = operandi_core::command_line::run_line(&mut b.app.editor, line);
    assert_eq!(headless, Some(Err(format!("{line}: {short}"))));
    assert_eq!(b.app.editor.scene.items.len(), items);
}

#[test]
fn a_query_answers_and_cannot_change_the_scene() {
    let _turns = kit_table_and_python_turns();
    let mut b = Bench::new("state_query");
    let before = (
        b.app.editor.history.undo.len(),
        b.app.editor.scene.items.len(),
    );
    let count = before.1;
    let script = "
print(operandi.query('ID.count'), operandi.run('ID.count'))
try:
    operandi.query('ID.count', add=True)
except operandi.CommandError as e:
    print(e)
print(operandi.enabled('ID.count')['enabled'])";
    let refused = "state_query.count is a query, so it can't change the scene";
    assert_eq!(
        b.script(script),
        format!("{count} {count}\n{refused}\nTrue\n")
    );
    b.run("count");
    assert_eq!(b.app.status, format!("State Toy Count: {count}"));
    b.run("count add:true");
    assert!(b.app.status.ends_with(refused), "{}", b.app.status);
    let after = (
        b.app.editor.history.undo.len(),
        b.app.editor.scene.items.len(),
    );
    assert_eq!(after, before);
    // The script itself may still change things afterwards.
    b.script("operandi.query('ID.count')\noperandi.run('mesh.new')");
    assert_eq!(b.app.editor.history.undo.len(), before.0 + 1);
}

/// What the person does while a query runs stays their own step.
#[test]
fn a_step_made_during_a_query_keeps_its_name() {
    let _turns = kit_table_and_python_turns();
    let mut b = Bench::new("state_during");
    b.app.execute("state_during.count");
    b.app.python_frame(&b.ctx);
    let label = |a: &Operandi| a.editor.history.undo.last().map(|s| s.label.clone());
    b.app.execute("mesh.new");
    let made = label(&b.app);
    b.settle();
    assert_eq!(label(&b.app), made);
}

#[test]
fn the_kits_menu_and_panel_show_it() {
    let _turns = kit_table_and_python_turns();
    let mut b = Bench::new("state_shown");
    b.app.editor.scene.selection.mode = Mode::Item;
    let rows = |a: &Operandi| {
        let panel = kit_panel::panel("state_shown.main").unwrap();
        let (mut sections, values) = crate::kit_ui::panel_sections(&panel);
        a.show_button_states(&panel, &mut sections);
        let rows: Vec<form::Row> = sections.into_iter().flat_map(|s| s.rows).collect();
        rows.iter()
            .map(|row| (row.lit, values.why_disabled(row, &rows)))
            .collect::<Vec<_>>()
    };
    let menu = |a: &Operandi| {
        let item = |action, title, why, checked, command_key| {
            crate::app_menu::Entry::Item(crate::app_menu::Item {
                action,
                enabled: true,
                title,
                why,
                checked,
                command_key,
            })
        };
        let mut menus = Vec::new();
        a.kit_menus(&mut menus, &item);
        let mut out = Vec::new();
        fn walk(entries: &[crate::app_menu::Entry], out: &mut Vec<(bool, Option<String>)>) {
            for entry in entries {
                match entry {
                    crate::app_menu::Entry::Item(i) => out.push((i.checked, i.why.clone())),
                    crate::app_menu::Entry::Submenu(m) => walk(&m.entries, out),
                    _ => {}
                }
            }
        }
        menus.iter().for_each(|m| walk(&m.entries, &mut out));
        out
    };
    let grey = |why: &str| (false, Some(why.to_owned()));
    let start = [grey("Turn on Link first"), grey("Needs Edge mode")];
    assert_eq!(menu(&b.app), start);
    // Operandi's own command on a kit's button stays as it was.
    let undo = (false, None);
    assert_eq!(rows(&b.app), [&start[..], &[undo]].concat());
    b.script("operandi.command_state('ID.sync', enabled=True, lit=True)");
    assert_eq!(rows(&b.app)[0], (true, None));
    assert_eq!(menu(&b.app)[0], (true, None));
}
