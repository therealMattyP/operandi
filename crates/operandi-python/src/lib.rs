//! Python scripting (master plan F15 / A23, kits plan K3): an embedded
//! CPython and the `operandi` module scripts import.
//!
//! What a script can do, all through the same doors as the command line,
//! menus and the MCP bridge (UIC-160..165):
//! - `operandi.run("line")` runs any registered command and reports the
//!   command's own result: success, or failure with its message. Nothing
//!   is inferred from the undo list.
//! - `operandi.query("line")` runs a query (UIC-163) and gives its answer
//!   (JSON answers come back as Python values).
//! - `with operandi.undo_group("name"):` folds every step the block makes
//!   into one undo step, named `name`.
//! - A whole script is one undo step too (UIC-227: a command that runs
//!   commands is one step), named after the script, or after its one
//!   group when it made just that.
//! - `operandi.mesh_get` / `operandi.mesh_set` read and write a mesh
//!   item's points and polygons in bulk (K9), one undo step per write.
//!
//! How it runs. Python lives on one worker thread for the life of the
//! process (it is Python's main thread). A script runs there; each call
//! into Operandi is a [`Request`] sent to whoever started the script,
//! which answers it on its own thread through a [`Host`]: the app between
//! frames (so the window stays live and Stop works), a test or the
//! headless bridge in a loop ([`run_blocking`]). A Python error never
//! crosses into Rust as a panic: the script ends with its traceback in
//! [`Outcome::error`]. [`Script::stop`] raises `KeyboardInterrupt` in the
//! script.
//!
//! Without the `python` feature the crate still builds; every script then
//! reports that Python isn't in this build.
use operandi_core::Editor;
use operandi_core::kit_scene_data;
use operandi_core::kits::kit_setting_rows;
use operandi_core::kits::mesh_packet::item::{
    MeshRead, PacketWrite, ReadOptions, Written, packet_read,
};
use operandi_core::script_mesh::MeshData;
use operandi_kit_worker::{JobEvent, JobPort, Jobs};
use serde::{Deserialize, Serialize};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

#[cfg(feature = "python")]
mod embed;
pub mod kit_jobs;
#[cfg_attr(not(feature = "python"), allow(dead_code))]
mod kit_wire;
pub mod kit_worker;
#[cfg(feature = "python")]
mod meshop;
#[cfg(feature = "python")]
mod put_entry;
mod queries;
#[cfg(feature = "python")]
mod volume_hooks;
#[cfg(feature = "python")]
mod whole_mesh;

use queries::Queries;
pub use queries::QueryStart;

/// Makes this build's Python the engine Python Mesh Ops run on
/// (operandi-core `meshop_python.rs`). Without the `python` feature it
/// does nothing and the ops say Python isn't in this build. Safe to call
/// more than once; the interpreter itself starts with the first run.
pub fn install_meshop_engine() {
    #[cfg(feature = "python")]
    {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            operandi_core::meshop_python::install_engine(std::sync::Arc::new(meshop::Engine));
        });
    }
}

/// The app's start-up for Python Mesh Ops: the engine and the
/// installation's approval key in `data_root` (so approvals last between
/// sessions). A key that can't be kept is logged; approvals then last
/// until Operandi quits.
pub fn setup_meshops(data_root: &std::path::Path) {
    install_meshop_engine();
    if let Err(e) =
        operandi_core::meshop_python::use_trust_key_file(&data_root.join("python_meshop.key"))
    {
        eprintln!("Python Mesh Op approvals won't last after quitting: {e}");
    }
}

/// What a finished script left.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    /// It ran to the end without an exception.
    pub ok: bool,
    /// Everything it printed (stdout and stderr, in order), including
    /// what [`Script::take_output`] already handed out.
    pub output: String,
    /// The traceback of the exception that ended it.
    pub error: Option<String>,
    /// What a kit command that answers returned, as JSON.
    pub answer: Option<String>,
    /// It ended with `operandi.Cancelled`, or was stopped after Cancel in
    /// its progress window.
    pub canceled: Option<Canceled>,
}

/// What became of a canceled script's changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Canceled {
    /// All of them are undone.
    Undone,
    /// Undo no longer reached back to its start, so some may remain.
    SomeRemain,
}

/// One piece of printed text.
#[derive(Clone, Debug, PartialEq)]
pub struct Printed {
    pub text: String,
    /// From stderr (shown in red, as errors are).
    pub error: bool,
}

/// A call from a script into Operandi. A kit in its own process sends the
/// same ones (kit_wire.rs).
#[derive(Debug, Deserialize, Serialize)]
pub enum Request {
    /// A command line; the answer text for a line that answers.
    Run(String),
    /// A query line; its answer.
    Query(String),
    /// `undo_group` opened, with its name.
    GroupBegin(String),
    /// The innermost `undo_group` closed.
    GroupEnd,
    /// `operandi.mesh_get`: the item (default the active one), and whether
    /// to read it after its Mesh Operations.
    MeshGet(Option<u64>, bool),
    /// `operandi.mesh_get(data=True)`: the mesh's maps and per-polygon
    /// data as JSON (`script_mesh::mesh_extra`).
    MeshExtra(Option<u64>, bool),
    /// A file's meshes, read without importing (interchange/file_meshes.rs).
    FileMeshes(String),
    /// One item's animation (animation/script_anim.rs).
    AnimGet(u64),
    /// Writes an item's channels or removes its rig pieces: id and JSON.
    AnimSet(u64, String),
    /// Every item a file would import, with its animation, unimported.
    FileItems(String),
    /// How files are turned when read: Import's up axis.
    FileAxes,
    /// The undo history's labels and marks.
    History,
    /// An export of the scene (scene.saveAs's arguments as JSON); its notes.
    Export(String),
    /// A file's materials, read without importing (script_mesh/material.rs).
    FileMaterials(String),
    /// One material's Shader Tree layers, by tag.
    MaterialGet(String),
    /// Writes a material's layers back: tag and JSON data.
    MaterialSet(String, String),
    MeshSet {
        item: Option<u64>,
        points: Vec<[f64; 3]>,
        polygons: Option<Vec<Vec<u32>>>,
        /// Per-polygon data (`operandi_core::script_mesh::POLYGON_DATA`).
        #[serde(with = "kit_wire::json")]
        data: serde_json::Map<String, serde_json::Value>,
    },
    /// `operandi.mesh_read`: a mesh item (default the active one) whole.
    PacketRead(Option<u64>, ReadOptions),
    /// `operandi.mesh_write`.
    PacketWrite(PacketWrite),
    /// `operandi.put_items`: many items as one undo step (item_put.rs).
    PutItems(
        String,
        #[serde(with = "kit_wire::built_here")] operandi_core::item_put::PreparedPuts,
    ),
    /// [`Self::PutItems`] as a kit's own process sends it; built on arrival
    /// (`kit_wire::request`).
    PutEntries(String, Vec<operandi_core::item_put::ItemPut>),
    /// One of the MCP bridge's own calls (`item_get`, `select`,
    /// `tool_run` ...) by name, with its arguments as a JSON object.
    Bridge(
        String,
        #[serde(with = "kit_wire::json")] serde_json::Map<String, serde_json::Value>,
    ),
    /// Something to ask or tell the person (`operandi.ask` ...): its
    /// `kind` and what that needs, as operandi.py checked it.
    Ask(#[serde(with = "kit_wire::json")] serde_json::Value),
    /// What a kit keeps between sessions (`operandi.settings`): all of it,
    /// or a change to one key.
    Settings(
        String,
        #[serde(with = "kit_wire::json")] Option<SettingChange>,
    ),
    /// What a kit keeps in the scene (`operandi.scene_data`): all of it, or
    /// a change to one key.
    SceneData(
        String,
        #[serde(with = "kit_wire::json")] Option<SettingChange>,
    ),
    /// The kinds of change a kit wants to hear about from now on
    /// (`operandi.on`); none ends it.
    Listen(String, Vec<String>),
    /// The changes waiting for a kit, as a JSON list.
    TakeChanges(String),
    /// How a kit's command shows from now on (`operandi.command_state`),
    /// from the kit named, if the caller is one.
    CommandState(Option<String>, CommandChange),
    /// A command that only answers begins or ends (queries.rs).
    QueryBegin(QueryStart),
    QueryEnd,
}

/// What `operandi.command_state` changes; `None` leaves that part as it is.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct CommandChange {
    pub command: String,
    pub enabled: Option<bool>,
    /// Why it is off.
    pub reason: Option<String>,
    pub lit: Option<bool>,
}

/// A change to one value a kit keeps, by its key.
#[derive(Debug, Deserialize, Serialize)]
pub enum SettingChange {
    Keep(String, serde_json::Value),
    Forget(String),
}

impl SettingChange {
    /// Its key, and the value to keep there.
    fn parts(self) -> (String, Option<serde_json::Value>) {
        match self {
            SettingChange::Keep(key, value) => (key, Some(value)),
            SettingChange::Forget(key) => (key, None),
        }
    }
}

/// Why a function that hears about changes can't make one: its own edit
/// would be the next change it hears about, for ever.
const READS_ONLY: &str = "A function given to operandi.on can only read. \
     To edit, call operandi.post(fn) in it";

/// The bridge calls that only read, besides the `_get` ones.
const READ_CALLS: [&str; 5] = [
    "layout_check",
    "mesh_check",
    "pymeshop_list",
    "pymeshop_validate",
    "scene_info",
];

impl Request {
    /// Whether it changes the scene (or opens a tool that will).
    fn edits(&self) -> bool {
        match self {
            Request::Run(line) => line_edits(line),
            Request::Bridge(name, _) => {
                !(name.ends_with("_get") || READ_CALLS.contains(&name.as_str()))
            }
            Request::MaterialSet(..)
            | Request::AnimSet(..)
            | Request::MeshSet { .. }
            | Request::PacketWrite(..)
            | Request::PutItems(..)
            | Request::PutEntries(..)
            | Request::SceneData(_, Some(_)) => true,
            _ => false,
        }
    }
}

/// A command line that edits, by its command's class (UIC-225). A kit's own
/// commands aren't in the table: they run as jobs of their own.
fn line_edits(line: &str) -> bool {
    use operandi_core::{CommandClass, command_registry};
    command_registry::find_line(line).is_some_and(|(entry, _)| {
        entry.flags.tool
            || matches!(entry.class(), None | Some(CommandClass::Undoable))
            || matches!(entry.name, "app.undo" | "app.redo")
    })
}

/// The answer to a [`Request`].
#[derive(Debug, Deserialize, Serialize)]
pub enum Reply {
    Text(Option<String>),
    Mesh(u64, MeshData),
    /// A whole mesh as a packet (`operandi_core::kits::mesh_packet::item`).
    Packet(MeshPacket),
    /// What `operandi.mesh_write` did.
    Written(Written),
    /// The line is a kit command that answers: the script calls the kit's
    /// function itself, now.
    Kit(KitCall),
    /// The person hasn't answered yet: never sent, the script goes on
    /// waiting until [`Host::asked`] has the answer.
    Waiting,
    /// What a kit command that ran elsewhere answered, as JSON.
    Answer(Option<String>),
    Failed(String),
}

/// A mesh for a script. The app's turn only takes hold of it; whoever sends
/// or reads it makes the bytes.
#[derive(Debug)]
pub enum MeshPacket {
    Taken(Box<MeshRead>),
    Bytes(Vec<u8>),
}

impl MeshPacket {
    pub fn into_bytes(self) -> Result<Vec<u8>, String> {
        match self {
            Self::Taken(mesh) => mesh.encode(),
            Self::Bytes(bytes) => Ok(bytes),
        }
    }
}

/// What became of a [`Request::Ask`].
#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    /// Nobody is there to ask: the script takes its headless answer.
    Nobody,
    /// It is on screen; [`Host::asked`] gives the answer later.
    Waiting,
    /// Answered at once.
    Answer(serde_json::Value),
}

/// A kit command that answers (`answers = true`), ready to call.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct KitCall {
    pub kit: String,
    /// The command's name, which is its function's.
    pub command: String,
    #[serde(with = "kit_wire::json")]
    pub args: serde_json::Map<String, serde_json::Value>,
    /// It only answers: a change it tries is refused.
    pub query: bool,
}

impl KitCall {
    /// The call as a job of its own.
    fn source(&self) -> Source {
        let label = format!("{}.{}", self.kit, self.command);
        let make = match self.query {
            true => kit_jobs::query_job,
            false => kit_jobs::answering_job,
        };
        let job = make(&self.kit, &self.command, &label, &self.args);
        Source::kit(job.code, &self.kit, label)
    }
}

/// Script → host traffic.
#[derive(Debug)]
#[cfg_attr(not(feature = "python"), allow(dead_code))]
pub(crate) enum Msg {
    Request(Request),
    Print(Printed),
    /// The kit command this job ran answered (JSON).
    Answer(String),
    /// A call that couldn't be read: its refusal.
    Refuse(String),
    Done(Outcome),
}

/// Who answers a script's calls: the app, or an editor alone.
pub trait Host {
    /// Runs one command line as typed (UIC-160) and returns the command's
    /// own result: `Ok(Some(text))` for a line that answers.
    fn run(&mut self, line: &str) -> Result<Option<String>, String>;
    /// The editor the line runs on (undo groups, bulk mesh data).
    fn editor(&mut self) -> &mut Editor;
    /// The kit command `line` names when it is one that answers, with its
    /// arguments read; `None` for every other line, which [`Host::run`]
    /// then runs.
    fn kit_call(&mut self, _line: &str) -> Option<Result<KitCall, String>> {
        None
    }
    /// The kit command `line` names when a function in the kit's own process
    /// runs it, started; `None` for every other line.
    fn kit_script(&mut self, _line: &str) -> Option<Result<Script, String>> {
        None
    }
    /// Whether `line` names a kit command that only answers
    /// (`effect = "query"`), which `operandi.query` may then run.
    fn is_kit_query(&mut self, _line: &str) -> bool {
        false
    }
    /// Shows a kit's command as `change` says (`operandi.command_state`).
    /// Hosts without a window have no button to change.
    fn kit_command_state(
        &mut self,
        _kit: Option<&str>,
        _change: CommandChange,
    ) -> Result<(), String> {
        Ok(())
    }
    /// Answers a query line; refuses a line that isn't one.
    fn query(&mut self, line: &str) -> Result<String, String> {
        query_editor(self.editor(), line)
    }
    /// Runs one of the MCP bridge's calls (`operandi.item_get`,
    /// `operandi.select`, `operandi.tool_run` ...) and returns its JSON
    /// answer. Only hosts that carry the bridge's calls answer; the rest
    /// refuse.
    fn bridge(
        &mut self,
        name: &str,
        _args: &serde_json::Map<String, serde_json::Value>,
    ) -> Result<serde_json::Value, String> {
        Err(format!(
            "{name} isn't available here: run the script through the MCP bridge (python_run) or the app"
        ))
    }
    /// Asks or tells the person something. Hosts without a window have
    /// nobody to ask.
    fn ask(&mut self, _what: &serde_json::Value) -> Result<Asked, String> {
        Ok(Asked::Nobody)
    }
    /// The folder kits' settings are kept in. Without one a script keeps
    /// them only while Python runs.
    fn kit_settings_folder(&mut self) -> Option<std::path::PathBuf> {
        None
    }
    /// A script gave the setting `key` of `kit` another value.
    fn kit_setting_changed(&mut self, _kit: &str, _key: &str) {}
    /// Notes which kinds of change `kit` hears about. Only the app looks
    /// for changes.
    fn listen(&mut self, _kit: &str, kinds: &[String]) -> Result<(), String> {
        if kinds.is_empty() {
            return Ok(());
        }
        Err("operandi.on needs the running app".into())
    }
    /// The changes waiting for `kit`, oldest first.
    fn take_changes(&mut self, _kit: &str) -> Vec<serde_json::Value> {
        Vec::new()
    }
    /// The answer to the question [`Host::ask`] left waiting; `None` while
    /// the person is still deciding.
    fn asked(&mut self) -> Option<Result<serde_json::Value, String>> {
        Some(Err("Nothing was asked".into()))
    }
}

/// A query on an editor alone: answers and changes nothing (UIC-163).
pub fn query_editor(e: &Editor, line: &str) -> Result<String, String> {
    answer_editor(e, line).unwrap_or_else(|| {
        let name = line.split_whitespace().next().unwrap_or(line);
        Err(format!("{name} isn't a query"))
    })
}

/// The answer to `line` when it is a query (`transform.channel` with
/// `value:?`, `operandi.anim.query`); `None` for a line that acts.
pub fn answer_editor(e: &Editor, line: &str) -> Option<Result<String, String>> {
    use operandi_core::{command_exec, command_line, command_registry};
    // A kit command asked with `?` (kit API 2).
    if let Some(answer) = operandi_core::kit_commands::answer_line(e, line)
        && line
            .split_whitespace()
            .next()
            .is_some_and(|n| operandi_core::kit_commands::find(e, n).is_some())
    {
        return Some(answer);
    }
    let words = match command_line::tokens(line) {
        Ok(w) => w,
        Err(e) => return Some(Err(e.into())),
    };
    let name = words.first()?;
    let entry = command_registry::find(name)?;
    // Only a command with a headless form can answer here. Any other
    // (tools, selection, forms, `command.list`) is not a query: the app runs
    // it as a typed line. Reading its arguments here refused it ("can't run
    // from a script") before the app ever saw it.
    command_exec::spec(entry.name)?;
    // Words the headless form doesn't take can still be a line the app
    // reads (`edge.addPoint position:0.5`), so they aren't refused here:
    // running the line says what is wrong with it.
    let args = command_line::json_args(entry.name, &words[1..]).ok()?;
    command_exec::answer(e, name, &args)
}

/// `app.undo` / `app.redo` with a truthful result: refused when there is
/// nothing to undo or redo (the step count is the editor's own list).
/// `None` for other lines.
pub fn check_undo_redo(e: &Editor, line: &str) -> Option<Result<(), String>> {
    match line.split_whitespace().next()? {
        "app.undo" | "Undo" if e.history.undo.is_empty() => Some(Err("Nothing to undo".into())),
        "app.redo" | "Redo" if e.history.redo.is_empty() => Some(Err("Nothing to redo".into())),
        "app.undo" | "Undo" | "app.redo" | "Redo" => Some(Ok(())),
        _ => None,
    }
}

/// An editor on its own as a host: headless commands only (tests, the
/// headless MCP bridge).
pub struct EditorHost<'a>(pub &'a mut Editor);

impl Host for EditorHost<'_> {
    fn run(&mut self, line: &str) -> Result<Option<String>, String> {
        if let Some(ok) = check_undo_redo(self.0, line) {
            ok?;
            let undo = line.starts_with("app.undo") || line.starts_with("Undo");
            let cmd = if undo {
                operandi_core::Command::Undo
            } else {
                operandi_core::Command::Redo
            };
            return self.0.dispatch(cmd).map(|_| None);
        }
        operandi_core::command_line::run_line(self.0, line).unwrap_or_else(|| {
            use operandi_core::{command_line, command_registry};
            let words = command_line::tokens(line)?;
            let name = words.first().map(String::as_str).unwrap_or(line);
            // The registry also knows commands that have no headless form (UIC-160).
            let entry = command_registry::find_line(line)
                .map(|(entry, _)| entry)
                .or_else(|| command_registry::find(name));
            match entry {
                Some(entry) => Err(format!(
                    "{} is unavailable in this Python session. Use app_command through the running app's MCP bridge.",
                    entry.name
                )),
                None => Err(format!("Unknown command {name}")),
            }
        })
    }
    fn editor(&mut self) -> &mut Editor {
        self.0
    }
}

/// Whether this build has Python, and why not when it doesn't.
pub fn available() -> Result<(), String> {
    #[cfg(feature = "python")]
    {
        embed::ensure()
    }
    #[cfg(not(feature = "python"))]
    {
        Err(NOT_BUILT.into())
    }
}

#[cfg(feature = "python")]
const STDLIB_PROBE: &str = include_str!("../../../scripts/python-app-check.py");

/// Exercise the interpreter in a shipped package without opening a window.
pub fn check_bundled() -> Result<String, String> {
    #[cfg(feature = "python")]
    {
        let home = embed::bundled_home().ok_or("Bundled Python home is missing")?;
        let expected = serde_json::to_string(home.to_string_lossy().as_ref())
            .map_err(|err| err.to_string())?;
        let source = format!("expected_home = {expected}\n{STDLIB_PROBE}");
        let outcome = run_blocking(
            &mut EditorHost(&mut Editor::default()),
            Source::file_text(source, "<bundled Python check>"),
        );
        if outcome.ok {
            Ok(outcome.output)
        } else {
            Err(outcome.error.unwrap_or(outcome.output))
        }
    }
    #[cfg(not(feature = "python"))]
    Err(NOT_BUILT.into())
}

/// Console lines to try (the Script Console shows them when empty, and
/// docs/PYTHON_SCRIPTING.md lists them); a test runs every one.
pub const TRY_THESE: &[&str] = &[
    "operandi.run(\"mesh.new\")",
    "operandi.mesh_set([(-.5,-.5,-.5),(.5,-.5,-.5),(.5,.5,-.5),(-.5,.5,-.5),(-.5,-.5,.5),(.5,-.5,.5),(.5,.5,.5),(-.5,.5,.5)], [[0,3,2,1],[4,5,6,7],[0,1,5,4],[2,3,7,6],[1,2,6,5],[0,4,7,3]])",
    "cube = operandi.mesh_get()[\"item\"]",
    "operandi.set_channel(cube, \"pos.Y\", 2)",
    "operandi.query(\"transform.channel\", name=\"pos.Y\", value=\"?\", item=cube)",
    "operandi.set_time(0); operandi.set_key(cube, \"pos.Y\")",
    "operandi.set_time(24); operandi.set_channel(cube, \"pos.Y\", 0); operandi.set_key(cube, \"pos.Y\")",
    "operandi.set_time(12); operandi.query(\"operandi.anim.query\", item=cube, frames=\"12\")[\"channels\"][0][\"values\"][\"12\"]",
    "with operandi.undo_group(\"Nudge\"): operandi.set_channel(cube, \"pos.X\", 1); operandi.set_channel(cube, \"pos.Z\", 1)",
    "operandi.undo()",
    "len(operandi.mesh_get(cube)[\"points\"])",
    "help(operandi)",
];

/// The refusal while another script runs.
pub const BUSY: &str = "A script is already running";

#[cfg(not(feature = "python"))]
const NOT_BUILT: &str = "Python isn't in this build (feature `python`)";

/// The Python version, e.g. "3.13.2".
pub fn version() -> Option<String> {
    #[cfg(feature = "python")]
    {
        embed::version()
    }
    #[cfg(not(feature = "python"))]
    {
        None
    }
}

/// What a script is: a file's text with its name for tracebacks, or a
/// console line (an expression's value prints; names persist between
/// console lines).
#[derive(Clone, Debug)]
pub struct Source {
    pub code: String,
    /// Shown in tracebacks (a file path, or `<console>`).
    pub name: String,
    pub console: bool,
    /// The undo label instead of "Script <file>" (a kit's job).
    pub label: Option<String>,
    /// It tells a kit what changed, so its calls that edit are refused.
    pub reads_only: bool,
}

impl Source {
    pub fn file_text(code: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            name: name.into(),
            console: false,
            label: None,
            reads_only: false,
        }
    }
    /// A kit's job (kit API 2): `label` names its undo step.
    pub fn kit(code: impl Into<String>, kit: &str, label: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            name: format!("<kit {kit}>"),
            console: false,
            label: Some(label.into()),
            reads_only: false,
        }
    }
    pub fn console(code: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            name: "<console>".into(),
            console: true,
            label: None,
            reads_only: false,
        }
    }
}

/// A running script. Answer its calls with [`Script::pump`] until it
/// gives its [`Outcome`].
pub struct Script {
    msgs: Receiver<Msg>,
    link: Link,
    /// A kit command this script called, running somewhere else: the call is
    /// answered when it ends.
    inner: Option<Box<Script>>,
    printed: Vec<Printed>,
    output: String,
    /// History marks when each open `undo_group` began, outermost first.
    groups: Vec<(u64, String)>,
    /// The history mark when the script started (first pump).
    start: Option<u64>,
    /// The undo label for the whole script (UIC-227).
    label: String,
    /// A kit's job: even one step takes `label`.
    kit: bool,
    reads_only: bool,
    answer: Option<String>,
    /// The script waits for the person ([`Reply::Waiting`]).
    waiting: bool,
    /// Stopped after Cancel.
    canceled: bool,
    queries: Queries,
    done: Option<Outcome>,
}

/// Reads or changes what a kit keeps; no text says there is no folder.
fn settings_reply(host: &mut dyn Host, kit: &str, change: Option<SettingChange>) -> Reply {
    let Some(folder) = host.kit_settings_folder() else {
        return Reply::Text(None);
    };
    let answer = match change {
        None => kit_setting_rows::all(&folder, kit).map(serde_json::Value::Object),
        Some(change) => {
            let (key, value) = change.parts();
            kit_setting_rows::set(&folder, kit, &key, value).map(|changed| {
                if changed {
                    host.kit_setting_changed(kit, &key);
                }
                serde_json::Value::Bool(true)
            })
        }
    };
    match answer {
        Ok(answer) => Reply::Text(Some(answer.to_string())),
        Err(e) => Reply::Failed(e),
    }
}

fn scene_data_reply(e: &mut Editor, kit: &str, change: Option<SettingChange>) -> Reply {
    let Some(change) = change else {
        let kept = kit_scene_data::all(&e.scene, kit);
        return Reply::Text(Some(serde_json::Value::Object(kept).to_string()));
    };
    let (key, value) = change.parts();
    let set = operandi_core::kit_manifest::check_id(kit)
        .and_then(|()| e.set_kit_scene_data(kit, key, value));
    match set {
        Ok(()) => Reply::Text(None),
        Err(e) => Reply::Failed(e),
    }
}

/// Undoes every step since `mark` and forgets them, so Redo doesn't bring a
/// canceled job back. `false` when some changes may remain.
fn undo_since(host: &mut dyn Host, mark: u64) -> bool {
    loop {
        let left = host.editor().steps_since(mark);
        if left == 0 {
            break;
        }
        if host.run("app.undo").is_err() || host.editor().steps_since(mark) >= left {
            return false;
        }
    }
    let history = &mut host.editor().history;
    history.redo.retain(|step| step.mark <= mark);
    history.dropped_mark <= mark
}

/// Where a script runs, for its answers and Stop.
enum Link {
    /// This process's Python thread.
    #[cfg_attr(not(feature = "python"), allow(dead_code))]
    Here(Sender<Reply>),
    /// A kit's own process.
    Kit(JobPort),
}

impl Link {
    fn answer(&self, reply: Reply) {
        match self {
            // The script may have ended meanwhile; nothing to tell.
            Self::Here(replies) => drop(replies.send(reply)),
            Self::Kit(job) => job.answer(move || {
                kit_wire::encode(&reply)
                    .or_else(|e| kit_wire::encode(&Reply::Failed(e)))
                    .unwrap_or_default()
            }),
        }
    }
}

/// The undo label of a script: the file's name, or the console line.
fn label_of(source: &Source) -> String {
    if let Some(label) = &source.label {
        return label.clone();
    }
    if source.console {
        let line: String = source
            .code
            .lines()
            .next()
            .unwrap_or("")
            .chars()
            .take(40)
            .collect();
        format!("Console: {line}")
    } else {
        let name = std::path::Path::new(&source.name)
            .file_name()
            .map_or(source.name.clone(), |n| n.to_string_lossy().into_owned());
        format!("Script {name}")
    }
}

impl Script {
    /// Starts `source` on the Python thread. Refused while another script
    /// runs (one at a time) or when this build has no Python.
    pub fn start(source: Source) -> Result<Script, String> {
        #[cfg(feature = "python")]
        {
            let (label, kit) = (label_of(&source), source.label.is_some());
            let reads_only = source.reads_only;
            let (msgs, replies) = embed::start(source)?;
            let mut script = Self::new(msgs, Link::Here(replies), label, kit);
            script.reads_only = reads_only;
            Ok(script)
        }
        #[cfg(not(feature = "python"))]
        {
            let _ = source;
            Err(NOT_BUILT.into())
        }
    }

    /// Whether it, or a function it called and waits for, runs on this
    /// process's Python thread. A script in a kit's own process leaves the
    /// thread free.
    pub fn in_this_process(&self) -> bool {
        let inner = self.inner.as_deref();
        matches!(self.link, Link::Here(_)) || inner.is_some_and(Self::in_this_process)
    }

    /// Starts `source` in a kit's own process. Everything else about it is as
    /// if it ran here. Refused while that kit runs another.
    pub fn start_in(jobs: &Jobs, source: Source) -> Result<Script, String> {
        let (label, kit) = (label_of(&source), source.label.is_some());
        let job = kit_wire::encode(&kit_wire::JobCode {
            code: source.code,
            name: source.name,
        })?;
        let (sender, msgs) = std::sync::mpsc::channel();
        let port = jobs.start(job, move |event| {
            let msg = match event {
                JobEvent::Call(bytes) => {
                    kit_wire::request(&bytes).map_or_else(Msg::Refuse, Msg::Request)
                }
                JobEvent::Print { text, error } => Msg::Print(Printed { text, error }),
                JobEvent::Answer(json) => Msg::Answer(json),
                JobEvent::Done { error, canceled } => Msg::Done(Outcome {
                    ok: error.is_none(),
                    error,
                    canceled: canceled.then_some(Canceled::Undone),
                    ..Default::default()
                }),
            };
            // The host may have dropped the script; nothing to tell.
            let _ = sender.send(msg);
        })?;
        let mut script = Self::new(msgs, Link::Kit(port), label, kit);
        script.reads_only = source.reads_only;
        Ok(script)
    }

    fn new(msgs: Receiver<Msg>, link: Link, label: String, kit: bool) -> Self {
        Script {
            msgs,
            link,
            inner: None,
            printed: Vec::new(),
            output: String::new(),
            groups: Vec::new(),
            start: None,
            label,
            kit,
            reads_only: false,
            answer: None,
            waiting: false,
            canceled: false,
            queries: Queries::default(),
            done: None,
        }
    }

    /// Raises `KeyboardInterrupt` in the running script (Stop, Ctrl+C).
    /// A script inside a long C call (a sleep) stops when it returns.
    pub fn stop(&self) {
        if let Some(inner) = &self.inner {
            inner.stop();
        }
        match &self.link {
            #[cfg(feature = "python")]
            Link::Here(_) => embed::interrupt(),
            #[cfg(not(feature = "python"))]
            Link::Here(_) => {}
            Link::Kit(job) => job.cancel(),
        }
    }

    /// Stop after Cancel: ends the script and takes back what it did.
    pub fn cancel(&mut self) {
        self.canceled = true;
        self.stop();
    }

    /// Whether it waits for the person to answer something, itself or in a
    /// kit command it called.
    pub fn waiting(&self) -> bool {
        self.waiting || self.inner.as_ref().is_some_and(|inner| inner.waiting())
    }

    /// Printed text since the last call.
    pub fn take_output(&mut self) -> Vec<Printed> {
        std::mem::take(&mut self.printed)
    }

    /// Answers the script's calls for up to `budget`, then returns; gives
    /// the outcome once the script has ended. Returns at once while the
    /// script waits for the person ([`Script::waiting`]).
    pub fn pump(&mut self, host: &mut dyn Host, budget: Duration) -> Option<Outcome> {
        let e = host.editor();
        let start = *self.start.get_or_insert(e.history_mark());
        // The script is one undo step however many it makes, so the history
        // limits mustn't drop its beginning (#2219). A script inside
        // another is part of that one's step.
        let outer = e.history.open_group;
        e.history.open_group = outer.or(Some(start));
        let outcome = self.serve_until(host, Instant::now() + budget);
        host.editor().history.open_group = outer;
        outcome
    }

    /// Answers the script until it ends or `until` comes.
    fn serve_until(&mut self, host: &mut dyn Host, until: Instant) -> Option<Outcome> {
        loop {
            if let Some(done) = self.done.take() {
                return Some(done);
            }
            if self.waiting {
                let reply = match host.asked()? {
                    Ok(answer) => Reply::Text(Some(answer.to_string())),
                    Err(e) => Reply::Failed(e),
                };
                self.waiting = false;
                self.link.answer(reply);
            }
            let wait = until.saturating_duration_since(Instant::now());
            if self.inner.is_some() {
                if !self.pump_inner(host, wait) {
                    return None;
                }
                continue;
            }
            match self.msgs.recv_timeout(wait) {
                Ok(msg) => self.handle(host, msg),
                Err(RecvTimeoutError::Timeout) => return None,
                Err(RecvTimeoutError::Disconnected) => {
                    return Some(self.finish(Outcome {
                        ok: false,
                        output: String::new(),
                        error: Some("The Python thread stopped".into()),
                        answer: None,
                        canceled: None,
                    }));
                }
            }
        }
    }

    /// The kit command this script waits for; `true` once it ended and the
    /// script has its answer.
    fn pump_inner(&mut self, host: &mut dyn Host, budget: Duration) -> bool {
        let Some(mut inner) = self.inner.take() else {
            return true;
        };
        let outcome = inner.pump(host, budget);
        for p in inner.take_output() {
            self.print(p);
        }
        let Some(outcome) = outcome else {
            self.inner = Some(inner);
            return false;
        };
        self.link.answer(match outcome.error {
            None => Reply::Answer(outcome.answer),
            Some(error) => {
                let last = error.trim_end().lines().last().unwrap_or("failed");
                Reply::Failed(format!("{}: {last}", inner.label))
            }
        });
        true
    }

    fn print(&mut self, printed: Printed) {
        self.output.push_str(&printed.text);
        self.printed.push(printed);
    }

    /// Runs a kit command this script called as a script of its own; `None`
    /// when it started, and the answer follows.
    fn run_inside(&mut self, started: Result<Script, String>) -> Option<Reply> {
        match started {
            Ok(mut script) => {
                script.reads_only |= self.reads_only;
                script.queries = self.queries.for_inner();
                self.inner = Some(Box::new(script));
                None
            }
            Err(e) => Some(Reply::Failed(e)),
        }
    }

    fn handle(&mut self, host: &mut dyn Host, msg: Msg) {
        match msg {
            Msg::Print(p) => self.print(p),
            Msg::Refuse(e) => self.link.answer(Reply::Failed(e)),
            Msg::Answer(json) => self.answer = Some(json),
            Msg::Request(r) => {
                let reply = self.answer_request(host, r);
                match reply {
                    Some(Reply::Waiting) => self.waiting = true,
                    Some(reply) => self.link.answer(reply),
                    None => {}
                }
            }
            Msg::Done(outcome) => {
                let mut finished = self.finish(outcome);
                if finished.canceled.is_some() || (self.canceled && !finished.ok) {
                    let undone = self.start.is_none_or(|mark| undo_since(host, mark));
                    finished.canceled = Some(if undone {
                        Canceled::Undone
                    } else {
                        Canceled::SomeRemain
                    });
                    self.done = Some(finished);
                    return;
                }
                // UIC-227: the script is one undo step. One step already
                // (a single command or group) keeps its own name.
                let e = host.editor();
                // A kit's job always carries the kit's label.
                let least = if self.kit { 0 } else { 1 };
                if let Some(mark) = self.start
                    && !self.queries.whole()
                    && e.steps_since(mark) > least
                {
                    operandi_core::command_exec::fold_steps(e, mark, &self.label);
                } else if let Some(mark) = self.start {
                    operandi_core::command_exec::keep_last_selection(e, mark);
                }
                self.done = Some(finished);
            }
        }
    }

    /// Passes a question on. A report of progress also joins the steps so
    /// far into one, so a long job doesn't push its own beginning out of
    /// the undo history before Cancel needs it.
    fn ask(&mut self, host: &mut dyn Host, what: &serde_json::Value) -> Result<Asked, String> {
        if what["kind"] == "progress"
            && let Some(mark) = self.start
        {
            let e = host.editor();
            // An open tool counts its own steps, and so does an open group.
            if self.groups.is_empty() && e.history.tool_steps.is_none() && e.steps_since(mark) > 1 {
                operandi_core::command_exec::fold_steps(e, mark, &self.label);
            }
        }
        host.ask(what)
    }

    /// The outcome with everything printed. A group the script left open
    /// (killed mid-block) is folded too.
    fn finish(&mut self, mut outcome: Outcome) -> Outcome {
        outcome.output = std::mem::take(&mut self.output);
        outcome.answer = self.answer.take();
        self.groups.clear();
        outcome
    }

    /// A command line the script runs; `None` when its answer comes later.
    fn run_line(&mut self, host: &mut dyn Host, line: &str) -> Option<Reply> {
        if self.reads_only && line_edits(line) {
            return Some(Reply::Failed(READS_ONLY.into()));
        }
        if let Some(started) = host.kit_script(line) {
            return self.run_inside(started);
        }
        match (host.kit_call(line), &self.link) {
            (Some(Err(e)), _) => Some(Reply::Failed(e)),
            (Some(Ok(call)), Link::Here(_)) => Some(Reply::Kit(call)),
            // The kit's function is in this process, the script isn't.
            (Some(Ok(call)), Link::Kit(_)) => self.run_inside(Script::start(call.source())),
            (None, _) => Some(match host.run(line) {
                Ok(text) => Reply::Text(text),
                Err(e) => Reply::Failed(e),
            }),
        }
    }

    fn serve(&mut self, host: &mut dyn Host, request: Request) -> Reply {
        if self.reads_only && request.edits() {
            return Reply::Failed(READS_ONLY.into());
        }
        match request {
            Request::Run(line) => match host.run(&line) {
                Ok(text) => Reply::Text(text),
                Err(e) => Reply::Failed(e),
            },
            Request::PutEntries(label, entries) => match host.editor().put_items(&label, entries) {
                Ok(ids) => ids_reply(&ids),
                Err(e) => Reply::Failed(e),
            },
            Request::Query(line) => match host.query(&line) {
                Ok(text) => Reply::Text(Some(text)),
                Err(e) => Reply::Failed(e),
            },
            Request::GroupBegin(name) => {
                let from = host.editor().history_mark();
                self.groups.push((from, name));
                Reply::Text(None)
            }
            Request::GroupEnd => self.end_group(host.editor()),
            Request::MeshGet(item, evaluated) => {
                let e = host.editor();
                let id = item.or(e.scene.selection.item);
                match operandi_core::script_mesh::mesh_data(e, id, evaluated) {
                    Ok(d) => Reply::Mesh(id.unwrap_or_default(), d),
                    Err(e) => Reply::Failed(e),
                }
            }
            Request::MeshExtra(item, evaluated) => {
                match operandi_core::script_mesh::mesh_extra(host.editor(), item, evaluated) {
                    Ok(map) => Reply::Text(Some(serde_json::Value::Object(map).to_string())),
                    Err(e) => Reply::Failed(e),
                }
            }
            Request::FileMaterials(path) => {
                match operandi_core::script_mesh::material::file_materials(std::path::Path::new(
                    &path,
                )) {
                    Ok(v) => Reply::Text(Some(v.to_string())),
                    Err(e) => Reply::Failed(e),
                }
            }
            Request::MaterialGet(tag) => {
                match operandi_core::script_mesh::material::material_data(
                    &host.editor().scene,
                    &tag,
                ) {
                    Ok(v) => Reply::Text(Some(v.to_string())),
                    Err(e) => Reply::Failed(e),
                }
            }
            Request::MaterialSet(tag, json) => done(
                serde_json::from_str(&json)
                    .map_err(|e| e.to_string())
                    .and_then(|data| host.editor().set_material_data(&tag, &data)),
            ),
            Request::Export(args) => match serde_json::from_str(&args)
                .map_err(|e| e.to_string())
                .and_then(|a| operandi_core::command_exec::export_notes(host.editor(), &a))
            {
                Ok(notes) => Reply::Text(Some(serde_json::json!(notes).to_string())),
                Err(e) => Reply::Failed(e),
            },
            Request::AnimGet(id) => {
                match operandi_core::animation::script_anim::anim_data(&host.editor().scene, id) {
                    Ok(v) => Reply::Text(Some(v.to_string())),
                    Err(e) => Reply::Failed(e),
                }
            }
            Request::AnimSet(id, json) => match serde_json::from_str(&json)
                .map_err(|e| e.to_string())
                .and_then(|data| host.editor().set_anim_data(id, &data))
            {
                Ok(()) => Reply::Text(None),
                Err(e) => Reply::Failed(e),
            },
            Request::FileItems(path) => {
                match operandi_core::interchange::file_items::file_items(std::path::Path::new(
                    &path,
                )) {
                    Ok(v) => Reply::Text(Some(v.to_string())),
                    Err(e) => Reply::Failed(e),
                }
            }
            Request::FileAxes => {
                let m = operandi_core::interchange::io_options().file_to_scene();
                let cols = [m.x_axis, m.y_axis, m.z_axis].map(|c| [c.x, c.y, c.z]);
                Reply::Text(Some(serde_json::json!(cols).to_string()))
            }
            Request::History => history_reply(host.editor()),
            Request::FileMeshes(path) => {
                match operandi_core::script_mesh::file_meshes(std::path::Path::new(&path)) {
                    Ok(v) => Reply::Text(Some(v.to_string())),
                    Err(e) => Reply::Failed(e),
                }
            }
            Request::MeshSet {
                item,
                points,
                polygons,
                data,
            } => match host
                .editor()
                .set_mesh_data_with(item, points, polygons, &data)
            {
                Ok(()) => Reply::Text(None),
                Err(e) => Reply::Failed(e),
            },
            Request::PacketRead(item, options) => packet_reply(host.editor(), item, options),
            Request::PacketWrite(write) => written_reply(host.editor(), &write),
            Request::Bridge(name, args) => match host.bridge(&name, &args) {
                Ok(answer) => Reply::Text(Some(answer.to_string())),
                Err(e) => Reply::Failed(e),
            },
            Request::Ask(what) => match self.ask(host, &what) {
                Ok(Asked::Nobody) => Reply::Text(None),
                Ok(Asked::Waiting) => Reply::Waiting,
                Ok(Asked::Answer(answer)) => Reply::Text(Some(answer.to_string())),
                Err(e) => Reply::Failed(e),
            },
            Request::Settings(kit, change) => settings_reply(host, &kit, change),
            Request::SceneData(kit, change) => scene_data_reply(host.editor(), &kit, change),
            Request::Listen(kit, kinds) => done(host.listen(&kit, &kinds)),
            Request::TakeChanges(kit) => {
                Reply::Text(Some(serde_json::json!(host.take_changes(&kit)).to_string()))
            }
            Request::CommandState(kit, change) => {
                done(host.kit_command_state(kit.as_deref(), change))
            }
            Request::QueryBegin(start) => {
                self.queries.begin(start);
                Reply::Text(None)
            }
            Request::QueryEnd => {
                self.queries.end();
                Reply::Text(None)
            }
            Request::PutItems(label, puts) => match host.editor().put_prepared(&label, puts) {
                Ok(ids) => ids_reply(&ids),
                Err(e) => Reply::Failed(e),
            },
        }
    }

    fn end_group(&mut self, e: &mut Editor) -> Reply {
        let Some((from, name)) = self.groups.pop() else {
            return Reply::Failed("No undo group is open".into());
        };
        // Only the outermost group folds; inner ones are part of it.
        if self.groups.is_empty() && e.steps_since(from) > 0 {
            operandi_core::command_exec::fold_steps(e, from, &name);
        }
        Reply::Text(None)
    }
}

/// The reply to a request that has nothing to say when it worked.
fn done(result: Result<(), String>) -> Reply {
    match result {
        Ok(()) => Reply::Text(None),
        Err(e) => Reply::Failed(e),
    }
}

fn history_reply(e: &Editor) -> Reply {
    let step = |s: &std::sync::Arc<operandi_core::Checkpoint>| serde_json::json!({"label": s.label, "mark": s.mark});
    let v = serde_json::json!({
        "mark": e.history_mark(),
        "undo": e.history.undo.iter().map(step).collect::<Vec<_>>(),
        "redo": e.history.redo.iter().rev().map(step).collect::<Vec<_>>(),
    });
    Reply::Text(Some(v.to_string()))
}

fn packet_reply(e: &Editor, item: Option<u64>, options: ReadOptions) -> Reply {
    match packet_read(e, item, options) {
        Ok(mesh) => Reply::Packet(MeshPacket::Taken(Box::new(mesh))),
        Err(e) => Reply::Failed(e),
    }
}

fn written_reply(e: &mut Editor, write: &PacketWrite) -> Reply {
    match e.write_mesh_packet(write) {
        Ok(written) => Reply::Written(written),
        Err(e) => Reply::Failed(e),
    }
}

fn ids_reply(ids: &[u64]) -> Reply {
    Reply::Text(Some(
        ids.iter().map(u64::to_string).collect::<Vec<_>>().join(" "),
    ))
}

/// Runs `source` to the end on this thread's `host` (tests, the headless
/// bridge, the app's `python_run`). A refusal to start comes back as a
/// failed outcome. Waits its turn (up to a minute) while another script
/// runs: never call it on the thread that answers that script, or both
/// wait for each other (the app checks [`Script::in_this_process`] first).
pub fn run_blocking(host: &mut dyn Host, source: Source) -> Outcome {
    let give_up = Instant::now() + Duration::from_secs(60);
    let script = loop {
        match Script::start(source.clone()) {
            Ok(s) => break s,
            Err(e) if e == BUSY && Instant::now() < give_up => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => {
                return Outcome {
                    ok: false,
                    output: String::new(),
                    error: Some(e),
                    answer: None,
                    canceled: None,
                };
            }
        }
    };
    run_to_end(host, script)
}

/// Runs a started script to its end, answering its calls.
pub fn run_to_end(host: &mut dyn Host, mut script: Script) -> Outcome {
    loop {
        if let Some(outcome) = script.pump(host, Duration::from_millis(50)) {
            return outcome;
        }
    }
}

#[cfg(all(test, feature = "python"))]
mod meshop_history_tests;
#[cfg(all(test, feature = "python"))]
mod meshop_preset_tests;
#[cfg(all(test, feature = "python"))]
mod meshop_tests;
#[cfg(all(test, feature = "python"))]
mod tests;
#[cfg(all(test, feature = "python"))]
mod whole_mesh_tests;

#[cfg(test)]
mod answer_tests {
    use super::*;

    /// Regression: a command with no headless form (a tool, a selection
    /// command, a form edit) used to come back as a failed query ("can't
    /// run from a script"), so a script in the app couldn't run it at all.
    #[test]
    fn a_command_without_a_headless_form_is_not_a_query() {
        let e = Editor::default();
        for line in [
            "tool.set prim.cube on",
            "tool.drop",
            "select.all",
            "operandi.form.add {mesh.new} form:menu.system",
            "command.list",
        ] {
            assert!(answer_editor(&e, line).is_none(), "{line}");
        }
        // Queries still answer, and a line that acts is still refused.
        assert!(answer_editor(&e, "operandi.anim.query").is_some_and(|a| a.is_ok()));
        assert!(query_editor(&e, "tool.set prim.cube on").is_err());
    }
}
