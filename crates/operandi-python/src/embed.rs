//! The embedded interpreter: one Python thread for the process, the
//! native `_operandi` module, and the `operandi` module written in Python
//! (operandi.py) on top of it.
use crate::{Msg, Outcome, Printed, Reply, Request, SettingChange, Source};
use operandi_kit_worker::{Outbox, Post};
use pyo3::buffer::PyBuffer;
use pyo3::prelude::*;
use pyo3::types::PyDict;
use std::cell::RefCell;
use std::ffi::{CString, c_long};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};

/// The `operandi` module's Python half.
const OPERANDI_PY: &str = include_str!("operandi.py");

pub(crate) struct Job {
    pub(crate) source: Source,
    pub(crate) msgs: Sender<Msg>,
    pub(crate) replies: Receiver<Reply>,
    /// Set by a Stop, which may come before the script's first line runs.
    pub(crate) stopped: Arc<AtomicBool>,
}

struct Worker {
    jobs: Mutex<Sender<Job>>,
    /// The Python thread's id (`PyThread_get_thread_ident`), for Stop.
    ident: AtomicU64,
    busy: AtomicBool,
    stopped: Arc<AtomicBool>,
    version: String,
}

/// The way out of a kit's own process; empty in Operandi itself.
static OUTBOX: OnceLock<Outbox> = OnceLock::new();

static WORKER: OnceLock<Result<Worker, String>> = OnceLock::new();

/// A running script's link to its host: where its calls go, and where
/// the answers come back (out while a call waits for its answer).
type Link = (Sender<Msg>, Option<Receiver<Reply>>);

thread_local! {
    /// The running script's link to its host (Python thread only).
    static CURRENT: RefCell<Option<Link>> = const { RefCell::new(None) };
    /// The console's names, kept between console lines.
    static CONSOLE: RefCell<Option<Py<PyDict>>> = const { RefCell::new(None) };
}

fn worker() -> Result<&'static Worker, String> {
    WORKER.get_or_init(spawn).as_ref().map_err(Clone::clone)
}

pub(crate) fn ensure() -> Result<(), String> {
    worker().map(|_| ())
}

pub(crate) fn version() -> Option<String> {
    worker().ok().map(|w| w.version.clone())
}

pub(crate) fn start(source: Source) -> Result<(Receiver<Msg>, Sender<Reply>), String> {
    let w = worker()?;
    if w.busy.swap(true, Ordering::SeqCst) {
        return Err(crate::BUSY.into());
    }
    let (msgs_tx, msgs_rx) = mpsc::channel();
    let (replies_tx, replies_rx) = mpsc::channel();
    let job = Job {
        source,
        msgs: msgs_tx,
        replies: replies_rx,
        stopped: w.stopped.clone(),
    };
    w.stopped.store(false, Ordering::SeqCst);
    let sent = w.jobs.lock().unwrap_or_else(|e| e.into_inner()).send(job);
    if sent.is_err() {
        w.busy.store(false, Ordering::SeqCst);
        return Err("The Python thread stopped".into());
    }
    Ok((msgs_rx, replies_tx))
}

pub(crate) fn interrupt() {
    let Ok(w) = worker() else {
        return;
    };
    if !w.busy.load(Ordering::SeqCst) {
        return;
    }
    w.stopped.store(true, Ordering::SeqCst);
    interrupt_thread(w.ident.load(Ordering::SeqCst));
}

/// Raises `KeyboardInterrupt` in the Python thread `ident`.
pub(crate) fn interrupt_thread(ident: u64) {
    let ident = ident as c_long;
    Python::attach(|_py| {
        // SAFETY: the interpreter is initialised (a script thread exists) and
        // this thread is attached for the call, as SetAsyncExc requires;
        // `ident` is the Python thread's own id and the exception type is
        // a borrowed static the interpreter owns.
        unsafe {
            pyo3::ffi::PyThreadState_SetAsyncExc(ident, pyo3::ffi::PyExc_KeyboardInterrupt);
        }
    });
}

/// Where Python's standard library is: `OPERANDI_PYTHON_HOME`, else the
/// app bundle's copy, else the Python this build linked against.
fn home() -> Option<String> {
    if let Ok(h) = std::env::var("OPERANDI_PYTHON_HOME") {
        return Some(h);
    }
    if let Some(bundled) = bundled_home() {
        return Some(bundled.to_string_lossy().into_owned());
    }
    option_env!("OPERANDI_PYTHON_BUILD_HOME").map(str::to_owned)
}

pub(crate) fn bundled_home() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    // The Windows ZIP uses CPython's native layout beside Operandi.exe.
    // Linux and macOS keep the runtime in their package's resource tree.
    let bundled = match std::env::consts::OS {
        "windows" => dir.to_path_buf(),
        "linux" => dir.join("../lib/operandi/python"),
        "macos" => dir.join("../Resources/python"),
        _ => dir.join("python"),
    };
    let lib = if cfg!(windows) { "Lib" } else { "lib" };
    if bundled.join(lib).is_dir() {
        return Some(bundled);
    }
    let sibling = dir.join("python");
    sibling.join("lib").is_dir().then_some(sibling)
}

/// Starts CPython isolated from the user's environment (no PYTHONPATH,
/// no user site-packages, no signal handlers) with `home`'s library.
fn initialize() -> Result<(), String> {
    pyo3::append_to_inittab!(_operandi);
    initialize_interpreter(true)
}

/// The interpreter of a kit's own process, with the `operandi` module.
pub(crate) fn initialize_kit_process(outbox: Outbox) -> Result<(), String> {
    let _ = OUTBOX.set(outbox);
    pyo3::append_to_inittab!(_operandi);
    initialize_interpreter(false)
}

/// Called once in either the script thread or a dedicated kit subprocess.
fn initialize_interpreter(site_import: bool) -> Result<(), String> {
    use pyo3::ffi;
    let home = home()
        .map(CString::new)
        .transpose()
        .map_err(|e| e.to_string())?;
    // SAFETY: PyConfig is a plain C struct that PyConfig_InitIsolatedConfig
    // fills in completely before anything reads it; the strings it holds
    // are copied by PyConfig_SetBytesString and freed by PyConfig_Clear,
    // which runs on every path after the init. Nothing else in the process
    // initialises Python (pyo3's auto-initialize is off) and this runs
    // once, on the thread that then owns the interpreter.
    unsafe {
        let mut config = std::mem::MaybeUninit::<ffi::PyConfig>::zeroed().assume_init();
        ffi::PyConfig_InitIsolatedConfig(&mut config);
        config.site_import = i32::from(site_import);
        let status_text = |s: ffi::PyStatus| {
            if s.err_msg.is_null() {
                "Python failed to start".to_owned()
            } else {
                std::ffi::CStr::from_ptr(s.err_msg)
                    .to_string_lossy()
                    .into_owned()
            }
        };
        if let Some(home) = &home {
            let home_field = std::ptr::addr_of_mut!(config.home);
            let s = ffi::PyConfig_SetBytesString(&mut config, home_field, home.as_ptr());
            if ffi::PyStatus_Exception(s) != 0 {
                ffi::PyConfig_Clear(&mut config);
                return Err(status_text(s));
            }
        }
        let s = ffi::Py_InitializeFromConfig(&config);
        ffi::PyConfig_Clear(&mut config);
        if ffi::PyStatus_Exception(s) != 0 {
            return Err(format!(
                "Python failed to start: {} (home {})",
                status_text(s),
                home.as_ref()
                    .map_or("not set".into(), |h| h.to_string_lossy().into_owned())
            ));
        }
        // Let other threads attach (Stop); this thread re-attaches per job.
        ffi::PyEval_SaveThread();
    }
    Ok(())
}

/// The calling thread's id, for [`interrupt_thread`].
pub(crate) fn this_thread() -> u64 {
    // SAFETY: a plain query of the calling thread's id.
    unsafe { pyo3::ffi::PyThread_get_thread_ident() as u64 }
}

fn spawn() -> Result<Worker, String> {
    let (jobs_tx, jobs_rx) = mpsc::channel::<Job>();
    let (ready_tx, ready_rx) = mpsc::channel::<Result<(String, u64), String>>();
    std::thread::Builder::new()
        .name("operandi-python".into())
        .spawn(move || {
            if let Err(e) = initialize() {
                let _ = ready_tx.send(Err(e));
                return;
            }
            let ready = Python::attach(|py| {
                setup(py).map_err(|e| traceback(py, &e))?;
                let ident = this_thread();
                let version = Python::version_str()
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .to_owned();
                Ok((version, ident))
            });
            let ok = ready.is_ok();
            let _ = ready_tx.send(ready);
            if !ok {
                return;
            }
            for job in jobs_rx {
                run_job(job);
            }
        })
        .map_err(|e| format!("Couldn't start the Python thread: {e}"))?;
    let (version, ident) = ready_rx
        .recv()
        .map_err(|_| "The Python thread stopped while starting".to_owned())??;
    Ok(Worker {
        jobs: Mutex::new(jobs_tx),
        ident: AtomicU64::new(ident),
        busy: AtomicBool::new(false),
        stopped: Arc::default(),
        version,
    })
}

/// Installs the `operandi` module and sends print() to the host.
pub(crate) fn setup(py: Python<'_>) -> PyResult<()> {
    crate::whole_mesh::setup(py)?;
    let code = CString::new(OPERANDI_PY).expect("no NUL in operandi.py");
    let module = PyModule::from_code(py, &code, c"operandi.py", c"operandi")?;
    py.import("sys")?
        .getattr("modules")?
        .set_item("operandi", module)?;
    py.run(
        c"import sys, _operandi
class _Out:
    def __init__(self, error):
        self.error = error
    def write(self, s):
        _operandi.write(s, self.error)
        return len(s)
    def flush(self):
        pass
    def isatty(self):
        return False
sys.stdout = _Out(False)
sys.stderr = _Out(True)
",
        None,
        None,
    )?;
    let console = PyDict::new(py);
    console.set_item("__name__", "__console__")?;
    console.set_item("__builtins__", py.import("builtins")?)?;
    console.set_item("operandi", py.import("operandi")?)?;
    CONSOLE.with(|c| *c.borrow_mut() = Some(console.unbind()));
    Ok(())
}

fn run_job(job: Job) {
    let msgs = job.msgs.clone();
    let outcome = run(job);
    if let Ok(w) = worker() {
        w.busy.store(false, Ordering::SeqCst);
    }
    let _ = msgs.send(Msg::Done(outcome));
}

/// Runs a job on this thread to its end; its calls go through `msgs`.
pub(crate) fn run(job: Job) -> Outcome {
    let Job {
        source,
        msgs,
        replies,
        stopped,
    } = job;
    CURRENT.with(|c| *c.borrow_mut() = Some((msgs, Some(replies))));
    let outcome = Python::attach(|py| {
        // A Stop that arrived after the last script ended mustn't hit this
        // one. SAFETY: clears this (attached) thread's own pending
        // exception; a null exception is the documented way to clear.
        unsafe {
            let ident = pyo3::ffi::PyThread_get_thread_ident() as c_long;
            pyo3::ffi::PyThreadState_SetAsyncExc(ident, std::ptr::null_mut());
        }
        // One for this script that came before the line above went with it.
        let ran = if stopped.load(Ordering::SeqCst) {
            Err(pyo3::exceptions::PyKeyboardInterrupt::new_err(()))
        } else {
            execute(py, &source)
        };
        match ran {
            Ok(()) => Outcome {
                ok: true,
                ..Default::default()
            },
            Err(e) => Outcome {
                ok: false,
                error: Some(traceback(py, &e)),
                canceled: is_canceled(py, &e).then_some(crate::Canceled::Undone),
                ..Default::default()
            },
        }
    });
    CURRENT.with(|c| *c.borrow_mut() = None);
    outcome
}

fn execute(py: Python<'_>, source: &Source) -> PyResult<()> {
    let builtins = py.import("builtins")?;
    let globals = if source.console {
        CONSOLE
            .with(|c| c.borrow().as_ref().map(|d| d.clone_ref(py).into_bound(py)))
            .unwrap_or_else(|| PyDict::new(py))
    } else {
        let g = PyDict::new(py);
        g.set_item("__name__", "__main__")?;
        g.set_item("__file__", &source.name)?;
        g.set_item("__builtins__", &builtins)?;
        g
    };
    // A console line that is one statement echoes its value ("single");
    // several statements run as a block.
    let compiled = if source.console {
        builtins
            .call_method1("compile", (&source.code, &source.name, "single"))
            .or_else(|_| builtins.call_method1("compile", (&source.code, &source.name, "exec")))?
    } else {
        builtins.call_method1("compile", (&source.code, &source.name, "exec"))?
    };
    builtins.call_method1("exec", (compiled, globals))?;
    Ok(())
}

/// Whether a script ended itself with `operandi.Cancelled`.
fn is_canceled(py: Python<'_>, e: &PyErr) -> bool {
    py.import("operandi")
        .and_then(|m| m.getattr("Cancelled"))
        .is_ok_and(|kind| e.matches(py, kind).unwrap_or(false))
}

/// The exception as Python prints it.
pub(crate) fn traceback(py: Python<'_>, e: &PyErr) -> String {
    let formatted = py.import("traceback").and_then(|t| {
        t.call_method1("format_exception", (e.clone_ref(py).into_value(py),))?
            .extract::<Vec<String>>()
    });
    match formatted {
        Ok(lines) => lines.concat(),
        Err(_) => e.to_string(),
    }
}

/// Sends `request` to the host and waits (detached, so Stop can attach)
/// for its reply.
pub(crate) fn call_host(py: Python<'_>, request: Request) -> PyResult<Reply> {
    let link = CURRENT.with(|c| {
        let mut c = c.borrow_mut();
        let (msgs, replies) = c.as_mut()?;
        Some((msgs.clone(), replies.take()?))
    });
    let Some((msgs, replies)) = link else {
        return Err(pyo3::exceptions::PyRuntimeError::new_err(
            if OUTBOX.get().is_some() {
                "Only a kit's commands, start, stop, timers and posted work can call Operandi: \
                 hand this over with operandi.post(function)"
            } else {
                "operandi calls work only from the script's own thread"
            },
        ));
    };
    if msgs.send(Msg::Request(request)).is_err() {
        put_back(replies);
        return Err(pyo3::exceptions::PyRuntimeError::new_err(
            "Operandi stopped",
        ));
    }
    let (replies, reply) = py.detach(move || {
        let reply = replies.recv();
        (replies, reply)
    });
    put_back(replies);
    reply.map_err(|_| pyo3::exceptions::PyRuntimeError::new_err("Operandi stopped"))
}

fn put_back(replies: Receiver<Reply>) {
    CURRENT.with(|c| {
        if let Some((_, slot)) = c.borrow_mut().as_mut() {
            *slot = Some(replies);
        }
    });
}

fn text_reply(reply: Reply) -> (bool, Option<String>) {
    match reply {
        Reply::Text(t) => (true, t),
        Reply::Failed(e) => (false, Some(e)),
        Reply::Mesh(..)
        | Reply::Packet(_)
        | Reply::Written(_)
        | Reply::Kit(_)
        | Reply::Answer(_)
        | Reply::Waiting => (true, None),
    }
}

#[pymodule]
fn _operandi(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(call, m)?)?;
    m.add_function(wrap_pyfunction!(write, m)?)?;
    m.add_function(wrap_pyfunction!(mesh_get, m)?)?;
    m.add_function(wrap_pyfunction!(mesh_extra, m)?)?;
    m.add_function(wrap_pyfunction!(anim_get, m)?)?;
    m.add_function(wrap_pyfunction!(anim_set, m)?)?;
    m.add_function(wrap_pyfunction!(export, m)?)?;
    m.add_function(wrap_pyfunction!(file_axes, m)?)?;
    m.add_function(wrap_pyfunction!(file_items, m)?)?;
    m.add_function(wrap_pyfunction!(file_materials, m)?)?;
    m.add_function(wrap_pyfunction!(history, m)?)?;
    m.add_function(wrap_pyfunction!(file_meshes, m)?)?;
    m.add_function(wrap_pyfunction!(material_get, m)?)?;
    m.add_function(wrap_pyfunction!(material_set, m)?)?;
    m.add_function(wrap_pyfunction!(mesh_set, m)?)?;
    m.add_function(wrap_pyfunction!(crate::whole_mesh::packet_read, m)?)?;
    m.add_function(wrap_pyfunction!(crate::whole_mesh::packet_write, m)?)?;
    m.add_function(wrap_pyfunction!(put_items, m)?)?;
    m.add_function(wrap_pyfunction!(kit_answer, m)?)?;
    m.add_function(wrap_pyfunction!(kit_post, m)?)?;
    m.add_function(wrap_pyfunction!(crate::volume_hooks::kit_folders, m)?)?;
    m.add_function(wrap_pyfunction!(crate::volume_hooks::volume_forget, m)?)?;
    m.add_function(wrap_pyfunction!(crate::volume_hooks::volume_write, m)?)?;
    Ok(())
}

/// `call(kind, text)`: run, query, group_begin, group_end, bridge
/// (`text` is the call's name, a space, then its arguments as JSON), and
/// ask (`text` is what to ask as JSON; no answer text means nobody is
/// there to ask), settings (`text` is the kit) and settings_set (`text` is
/// `[kit, key, [value]]` as JSON, `[kit, key, []]` to forget the key); no answer text for these
/// means that there is nowhere to keep them. command_state (`text` is
/// `[kit or null, change]` as JSON), query_begin (its [`crate::QueryStart`]
/// as JSON) and query_end answer nothing.
///
/// Answers `(True, text)`, `(False, refusal)`, or `("kit", json)` when the
/// line is a kit command that answers: operandi.py then calls the kit's
/// function in place. `("answer", json)` is what such a command answered
/// when it ran in another process.
#[pyfunction]
fn call(py: Python<'_>, kind: &str, text: &str) -> PyResult<(Py<PyAny>, Option<String>)> {
    let request = match kind {
        "run" => Request::Run(text.into()),
        "query" => Request::Query(text.into()),
        "group_begin" => Request::GroupBegin(text.into()),
        "group_end" => Request::GroupEnd,
        "bridge" => bridge_request(text)?,
        "query_begin" => Request::QueryBegin(from_json(text)?),
        "query_end" => Request::QueryEnd,
        "command_state" => {
            let (kit, change) = from_json(text)?;
            Request::CommandState(kit, change)
        }
        "settings" => Request::Settings(text.into(), None),
        "settings_set" => {
            let (kit, change) = kept_change(text)?;
            Request::Settings(kit, Some(change))
        }
        "scene_data" => Request::SceneData(text.into(), None),
        "scene_data_set" => {
            let (kit, change) = kept_change(text)?;
            Request::SceneData(kit, Some(change))
        }
        "listen" => {
            let (kit, kinds) = from_json(text)?;
            Request::Listen(kit, kinds)
        }
        "changes" => Request::TakeChanges(text.into()),
        "ask" => Request::Ask(from_json(text)?),
        other => {
            return Err(pyo3::exceptions::PyValueError::new_err(format!(
                "unknown call {other}"
            )));
        }
    };
    let (state, text) = match call_host(py, request)? {
        Reply::Kit(call) => {
            let json = serde_json::json!({
                "kit": call.kit,
                "command": call.command,
                "args": call.args,
                "query": call.query,
            });
            let state = "kit".into_pyobject(py)?.into_any().unbind();
            return Ok((state, Some(json.to_string())));
        }
        Reply::Answer(json) => {
            let state = "answer".into_pyobject(py)?.into_any().unbind();
            return Ok((state, json));
        }
        reply => text_reply(reply),
    };
    let state = state.into_pyobject(py)?.to_owned().into_any().unbind();
    Ok((state, text))
}

fn from_json<T: serde::de::DeserializeOwned>(text: &str) -> PyResult<T> {
    serde_json::from_str(text).map_err(|e| pyo3::exceptions::PyValueError::new_err(e.to_string()))
}

/// What the kit command this job runs answered, as JSON.
#[pyfunction]
fn kit_answer(json: String) {
    CURRENT.with(|c| {
        if let Some((msgs, _)) = c.borrow().as_ref() {
            let _ = msgs.send(Msg::Answer(json));
        }
    });
}

/// A change to a value a kit keeps: `[kit, key, [value]]`. The value may be
/// null, so a key to forget is told by the empty list.
fn kept_change(text: &str) -> PyResult<(String, SettingChange)> {
    let (kit, key, value): (String, String, Vec<serde_json::Value>) = from_json(text)?;
    let change = match value.into_iter().next() {
        Some(value) => SettingChange::Keep(key, value),
        None => SettingChange::Forget(key),
    };
    Ok((kit, change))
}

/// A `bridge` call's text: the name, a space, its arguments as a JSON object.
fn bridge_request(text: &str) -> PyResult<Request> {
    let (name, json) = text.split_once(' ').unwrap_or((text, "{}"));
    match serde_json::from_str(json) {
        Ok(serde_json::Value::Object(args)) => Ok(Request::Bridge(name.into(), args)),
        _ => Err(pyo3::exceptions::PyValueError::new_err(format!(
            "{name}: arguments must be a JSON object"
        ))),
    }
}

/// print() output, sent to the host as it comes.
#[pyfunction]
fn write(text: &str, error: bool) {
    CURRENT.with(|c| {
        if let Some((msgs, _)) = c.borrow().as_ref() {
            let _ = msgs.send(Msg::Print(Printed {
                text: text.into(),
                error,
            }));
        } else if let Some(outbox) = OUTBOX.get() {
            // Operandi may be gone; so will this process be.
            let _ = outbox.print(text, error);
        } else {
            // A kit's own thread, outside any job (kit_jobs.rs).
            crate::kit_jobs::print(text, error);
        }
    });
}

/// Queue a posted callback or a particular timer tick from any thread.
#[pyfunction]
#[pyo3(signature = (kit, label, timer=None))]
fn kit_post(kit: &str, label: &str, timer: Option<(u64, u64)>) {
    if let Some(outbox) = OUTBOX.get() {
        let label = label.to_owned();
        let _ = outbox.post(Post { label, timer });
        return;
    }
    crate::kit_jobs::push(crate::kit_jobs::posted_job(kit, label, timer));
}

type MeshAnswer = (bool, Py<PyAny>, Py<PyAny>, Py<PyAny>);

#[pyfunction]
#[pyo3(signature = (item=None, flat=false, evaluated=false))]
fn mesh_get(
    py: Python<'_>,
    item: Option<u64>,
    flat: bool,
    evaluated: bool,
) -> PyResult<MeshAnswer> {
    let none = || py.None();
    match call_host(py, Request::MeshGet(item, evaluated))? {
        Reply::Mesh(id, data) => {
            let points: Py<PyAny> = if flat {
                let bytes: Vec<u8> = data
                    .points
                    .iter()
                    .flatten()
                    .flat_map(|v| v.to_ne_bytes())
                    .collect();
                pyo3::types::PyBytes::new(py, &bytes).into_any().unbind()
            } else {
                let tuples: Vec<(f64, f64, f64)> =
                    data.points.iter().map(|p| (p[0], p[1], p[2])).collect();
                tuples.into_pyobject(py)?.into_any().unbind()
            };
            let polygons = data.polygons.into_pyobject(py)?.into_any().unbind();
            Ok((
                true,
                id.into_pyobject(py)?.into_any().unbind(),
                points,
                polygons,
            ))
        }
        Reply::Failed(e) => Ok((
            false,
            e.into_pyobject(py)?.into_any().unbind(),
            none(),
            none(),
        )),
        _ => Ok((
            false,
            "No mesh".into_pyobject(py)?.into_any().unbind(),
            none(),
            none(),
        )),
    }
}

/// The mesh's maps and per-polygon data as JSON text, or the refusal.
#[pyfunction]
#[pyo3(signature = (item=None, evaluated=false))]
fn mesh_extra(py: Python<'_>, item: Option<u64>, evaluated: bool) -> PyResult<(bool, String)> {
    Ok(match call_host(py, Request::MeshExtra(item, evaluated))? {
        Reply::Text(Some(json)) => (true, json),
        Reply::Failed(e) => (false, e),
        _ => (false, "No mesh".into()),
    })
}

/// A file's meshes as JSON text (read, not imported), or the refusal.
#[pyfunction]
fn file_meshes(py: Python<'_>, path: String) -> PyResult<(bool, String)> {
    Ok(match call_host(py, Request::FileMeshes(path))? {
        Reply::Text(Some(json)) => (true, json),
        Reply::Failed(e) => (false, e),
        _ => (false, "Couldn't read the file".into()),
    })
}

/// JSON text from the host, or its refusal.
fn json_reply(py: Python<'_>, request: Request, none: &str) -> PyResult<(bool, String)> {
    Ok(match call_host(py, request)? {
        Reply::Text(Some(json)) => (true, json),
        Reply::Text(None) => (true, String::new()),
        Reply::Failed(e) => (false, e),
        _ => (false, none.into()),
    })
}

/// Exports with scene.saveAs's arguments (JSON text); the notes as JSON.
#[pyfunction]
fn export(py: Python<'_>, args: String) -> PyResult<(bool, String)> {
    json_reply(py, Request::Export(args), "Couldn't export")
}

/// One item's animation as JSON text, or the refusal.
#[pyfunction]
fn anim_get(py: Python<'_>, item: u64) -> PyResult<(bool, String)> {
    json_reply(py, Request::AnimGet(item), "No such item")
}

/// Writes an item's animation (JSON text); "" or the refusal.
#[pyfunction]
fn anim_set(py: Python<'_>, item: u64, data: String) -> PyResult<(bool, String)> {
    json_reply(
        py,
        Request::AnimSet(item, data),
        "Couldn't set the animation",
    )
}

/// A file's items and their animation as JSON text, read unimported.
#[pyfunction]
fn file_items(py: Python<'_>, path: String) -> PyResult<(bool, String)> {
    json_reply(py, Request::FileItems(path), "Couldn't read the file")
}

/// Import's turn from a Y-up file to the scene, as JSON columns.
#[pyfunction]
fn file_axes(py: Python<'_>) -> PyResult<(bool, String)> {
    json_reply(py, Request::FileAxes, "No file axes")
}

/// The undo history as JSON text.
#[pyfunction]
fn history(py: Python<'_>) -> PyResult<(bool, String)> {
    json_reply(py, Request::History, "No history")
}

/// A file's materials as JSON text (read, not imported), or the refusal.
#[pyfunction]
fn file_materials(py: Python<'_>, path: String) -> PyResult<(bool, String)> {
    json_reply(py, Request::FileMaterials(path), "Couldn't read the file")
}

/// One material's layers as JSON text, or the refusal.
#[pyfunction]
fn material_get(py: Python<'_>, tag: String) -> PyResult<(bool, String)> {
    json_reply(py, Request::MaterialGet(tag), "No material")
}

/// Writes a material's layers (JSON text); "" or the refusal.
#[pyfunction]
fn material_set(py: Python<'_>, tag: String, data: String) -> PyResult<(bool, String)> {
    json_reply(
        py,
        Request::MaterialSet(tag, data),
        "Couldn't set the material",
    )
}

/// Points from a list of (x, y, z) or a flat buffer of doubles.
pub(crate) fn points_of(py: Python<'_>, points: &Bound<'_, PyAny>) -> PyResult<Vec<[f64; 3]>> {
    if let Ok(buffer) = PyBuffer::<f64>::get(points) {
        let flat = buffer.to_vec(py)?;
        if flat.len() % 3 != 0 {
            return Err(pyo3::exceptions::PyValueError::new_err(
                "a flat point buffer holds x, y, z for each point",
            ));
        }
        return Ok(flat.as_chunks::<3>().0.to_vec());
    }
    let list: Vec<Vec<f64>> = points.extract()?;
    list.into_iter()
        .map(|p| match p.as_slice() {
            [x, y, z] => Ok([*x, *y, *z]),
            _ => Err(pyo3::exceptions::PyValueError::new_err(
                "each point is (x, y, z)",
            )),
        })
        .collect()
}

/// `data`: the per-polygon data as a JSON object (operandi.py encodes it).
#[pyfunction]
#[pyo3(signature = (points, polygons=None, item=None, data=None))]
fn mesh_set(
    py: Python<'_>,
    points: &Bound<'_, PyAny>,
    polygons: Option<&Bound<'_, PyAny>>,
    item: Option<u64>,
    data: Option<&str>,
) -> PyResult<(bool, Option<String>)> {
    let points = points_of(py, points)?;
    let polygons = polygons
        .filter(|p| !p.is_none())
        .map(|p| p.extract::<Vec<Vec<u32>>>())
        .transpose()?;
    let data = match data {
        None => serde_json::Map::new(),
        Some(text) => match serde_json::from_str(text) {
            Ok(serde_json::Value::Object(map)) => map,
            _ => {
                return Err(pyo3::exceptions::PyValueError::new_err(
                    "mesh data is a dict of materials, parts, kinds, uvs ...",
                ));
            }
        },
    };
    let reply = call_host(
        py,
        Request::MeshSet {
            item,
            points,
            polygons,
            data,
        },
    )?;
    Ok(text_reply(reply))
}

#[pyfunction]
#[pyo3(signature = (label, entries, instances=false))]
fn put_items<'py>(
    py: Python<'py>,
    label: String,
    entries: Vec<Bound<'py, pyo3::types::PyDict>>,
    instances: bool,
) -> PyResult<(bool, Option<String>)> {
    let mut puts = entries
        .iter()
        .enumerate()
        .map(|(n, d)| crate::put_entry::item_put_of(py, n, d))
        .collect::<PyResult<Vec<_>>>()?;
    if instances {
        operandi_core::item_put::find_instances(&mut puts);
    }
    if OUTBOX.get().is_some() {
        // Built and checked where it arrives (kit_wire.rs).
        let reply = call_host(py, Request::PutEntries(label, puts))?;
        return Ok(text_reply(reply));
    }
    // Built and checked here, on the script's thread: the app's turn only
    // puts them in the scene.
    let prepared = operandi_core::item_put::PreparedPuts::new(puts)
        .map_err(pyo3::exceptions::PyValueError::new_err)?;
    Ok(text_reply(call_host(
        py,
        Request::PutItems(label, prepared),
    )?))
}

/// Computes a kit's mesh operation (kit_meshop.rs) on the calling thread:
/// the kit's function gets plain data and returns a mesh. It holds the
/// GIL only while it runs; the Python thread is waiting on its host
/// whenever the app evaluates, so this never waits on itself.
pub(crate) fn run_meshop(
    call: &operandi_core::kit_meshop::KitOpCall,
) -> Result<operandi_core::script_mesh::MeshData, String> {
    ensure()?;
    Python::attach(|py| {
        let run = || -> PyResult<operandi_core::script_mesh::MeshData> {
            let module = py
                .import("sys")?
                .getattr("modules")?
                .get_item(&call.kit)
                .map_err(|_| {
                    pyo3::exceptions::PyRuntimeError::new_err(format!(
                        "the kit {} isn't running",
                        call.kit
                    ))
                })?;
            let function = module.getattr(call.function.as_str())?;
            let mesh_dict =
                |m: &operandi_core::script_mesh::MeshData| -> PyResult<Bound<'_, PyDict>> {
                    let d = PyDict::new(py);
                    let points: Vec<(f64, f64, f64)> =
                        m.points.iter().map(|p| (p[0], p[1], p[2])).collect();
                    d.set_item("points", points)?;
                    d.set_item("polygons", m.polygons.clone())?;
                    Ok(d)
                };
            let mesh = mesh_dict(&call.mesh)?;
            mesh.set_item("selection", call.selection.clone())?;
            let links = pyo3::types::PyList::empty(py);
            for (id, name, m) in &call.links {
                let d = mesh_dict(m)?;
                d.set_item("item", *id)?;
                d.set_item("name", name)?;
                links.append(d)?;
            }
            mesh.set_item("links", links)?;
            let values = py
                .import("json")?
                .call_method1("loads", (call.values.to_string(),))?;
            let out = function.call1((mesh, values, call.time))?;
            let points: Vec<Vec<f64>> = out.get_item("points")?.extract()?;
            let polygons: Vec<Vec<u32>> = out.get_item("polygons")?.extract()?;
            let points = points
                .into_iter()
                .map(|p| match p.as_slice() {
                    [x, y, z] => Ok([*x, *y, *z]),
                    _ => Err(pyo3::exceptions::PyValueError::new_err(
                        "each point is (x, y, z)",
                    )),
                })
                .collect::<PyResult<Vec<_>>>()?;
            Ok(operandi_core::script_mesh::MeshData { points, polygons })
        };
        run().map_err(|e| {
            let tb = traceback(py, &e);
            tb.trim_end().lines().last().unwrap_or("failed").to_owned()
        })
    })
}
