//! The Python Mesh Op's engine (operandi-core `meshop_python.rs`): scripts
//! run on a thread of their own, apart from the Script Console's.
//!
//! Why a second thread: a console script waits on the app's main thread
//! for each `operandi.run`, and the app evaluates mesh stacks meanwhile.
//! Were mesh ops queued behind the console script, the two would wait on
//! each other. Python lets two threads take turns (the console script
//! lets go of the interpreter while it waits), so mesh ops get their own.
//!
//! Each run has a time limit; past it the script gets `KeyboardInterrupt`
//! and the op fails with "ran too long". A run stuck inside a C call that
//! ignores it is abandoned (its answer is dropped) and later runs wait for
//! the thread or fail the same way.
use operandi_core::frame_state::{FrameSlot, FrameStore};
use operandi_core::meshop_python::{
    CheckReport, Issue, ScriptEngine, ScriptInput, ScriptMesh, ScriptRun,
};
use pyo3::prelude::*;
use std::ffi::{CString, c_long};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::Duration;

/// The runtime module (sandbox, `Mesh`, checks).
const RUNTIME_PY: &str = include_str!("meshop_runtime.py");

/// How long one run may take, in milliseconds (10 s; tests shorten it).
static TIME_LIMIT_MS: AtomicU64 = AtomicU64::new(10_000);

fn time_limit() -> Duration {
    Duration::from_millis(TIME_LIMIT_MS.load(Ordering::Relaxed))
}

/// Tests: a shorter limit, so a looping script stops quickly.
#[cfg(test)]
pub(crate) fn set_time_limit(limit: Duration) {
    TIME_LIMIT_MS.store(limit.as_millis() as u64, Ordering::Relaxed);
}
/// How long to wait after the interrupt before giving up on a run.
const GRACE: Duration = Duration::from_secs(2);

enum Job {
    Run {
        id: u64,
        code: String,
        input: ScriptInput,
        reply: Sender<ScriptRun>,
    },
    Check {
        id: u64,
        code: String,
        reply: Sender<Result<CheckReport, String>>,
    },
}

struct Thread {
    jobs: Mutex<Sender<Job>>,
    /// The thread's Python id, for the interrupt.
    ident: u64,
    /// The job it is running (0 = none).
    running: Arc<AtomicU64>,
    next: AtomicU64,
}

static THREAD: OnceLock<Result<Thread, String>> = OnceLock::new();

fn thread() -> Result<&'static Thread, String> {
    THREAD.get_or_init(spawn).as_ref().map_err(Clone::clone)
}

fn spawn() -> Result<Thread, String> {
    // The interpreter starts on the script thread (embed.rs).
    crate::embed::ensure()?;
    let (jobs_tx, jobs_rx) = mpsc::channel::<Job>();
    let (ready_tx, ready_rx) = mpsc::channel::<Result<u64, String>>();
    let running = Arc::new(AtomicU64::new(0));
    let mine = running.clone();
    std::thread::Builder::new()
        .name("operandi-python-meshop".into())
        .spawn(move || {
            let module = Python::attach(|py| -> Result<(Py<PyModule>, u64), String> {
                let code = CString::new(RUNTIME_PY).map_err(|e| e.to_string())?;
                let m = PyModule::from_code(py, &code, c"operandi_meshop.py", c"operandi_meshop")
                    .map_err(|e| e.to_string())?;
                // SAFETY: a plain query of the calling thread's id.
                let ident = unsafe { pyo3::ffi::PyThread_get_thread_ident() } as u64;
                Ok((m.unbind(), ident))
            });
            let module = match module {
                Ok((m, ident)) => {
                    let _ = ready_tx.send(Ok(ident));
                    m
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                    return;
                }
            };
            for job in jobs_rx {
                serve(&module, job, &mine);
            }
        })
        .map_err(|e| format!("Couldn't start the mesh op thread: {e}"))?;
    let ident = ready_rx
        .recv()
        .map_err(|_| "The mesh op thread stopped while starting".to_owned())??;
    Ok(Thread {
        jobs: Mutex::new(jobs_tx),
        ident,
        running,
        next: AtomicU64::new(1),
    })
}

fn serve(module: &Py<PyModule>, job: Job, running: &AtomicU64) {
    Python::attach(|py| {
        let id = match &job {
            Job::Run { id, .. } | Job::Check { id, .. } => *id,
        };
        running.store(id, Ordering::SeqCst);
        // An interrupt meant for an earlier run mustn't hit this one.
        // SAFETY: clears this attached thread's own pending async
        // exception; a null exception is the documented way to clear.
        unsafe {
            let ident = pyo3::ffi::PyThread_get_thread_ident() as c_long;
            pyo3::ffi::PyThreadState_SetAsyncExc(ident, std::ptr::null_mut());
        }
        let m = module.bind(py);
        match job {
            Job::Run {
                code, input, reply, ..
            } => {
                let _ = reply.send(run_in(m, &code, &input));
            }
            Job::Check { code, reply, .. } => {
                let _ = reply.send(check_in(m, &code));
            }
        }
        running.store(0, Ordering::SeqCst);
    });
}

type Answer = (
    bool,
    Option<Vec<(f64, f64, f64)>>,
    Option<Vec<Vec<u32>>>,
    Option<Vec<String>>,
    Option<String>,
    String,
    Option<String>,
    Option<Py<PyAny>>,
    usize,
);

/// About how much memory the kept `state` snapshots of every op may take
/// together; past it the least recently used go (frame_state.rs).
pub(crate) const STATE_BUDGET: usize = 256 * 1024 * 1024;

/// Every op's `state` after each frame, as the script left it (live
/// Python objects: nothing is converted between frames). Only the mesh op
/// thread touches it, with the interpreter held.
static STATES: LazyLock<Mutex<FrameStore<Py<PyAny>>>> =
    LazyLock::new(|| Mutex::new(FrameStore::new(STATE_BUDGET)));

/// (snapshots, estimated bytes) kept now, for tests.
#[cfg(test)]
pub(crate) fn state_stats() -> (usize, usize) {
    STATES.lock().unwrap_or_else(|e| e.into_inner()).stats()
}

fn run_in(m: &Bound<'_, PyModule>, code: &str, input: &ScriptInput) -> ScriptRun {
    let failed = |e: String| ScriptRun {
        result: Err(e),
        printed: String::new(),
    };
    let points: Vec<(f64, f64, f64)> = input.points.iter().map(|p| (p[0], p[1], p[2])).collect();
    let channels = serde_json::Value::Object(input.channels.clone()).to_string();
    let py = m.py();
    let slot = FrameSlot::from_json(&input.extra["state"]);
    let start: Option<Py<PyAny>> = slot.as_ref().and_then(|slot| {
        let mut states = STATES.lock().unwrap_or_else(|e| e.into_inner());
        states.start(slot).map(|s| s.clone_ref(py))
    });
    let answer = m
        .call_method1(
            "run",
            (
                code,
                points,
                input.polygons.clone(),
                input.materials.clone(),
                channels,
                input.time,
                input.extra.to_string(),
                start,
            ),
        )
        .and_then(|r| r.extract::<Answer>());
    match answer {
        Ok((
            true,
            Some(points),
            Some(polygons),
            Some(materials),
            extra,
            printed,
            _,
            kept,
            bytes,
        )) => {
            if let (Some(slot), Some(kept)) = (slot, kept) {
                STATES
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .keep(&slot, kept, bytes);
            }
            ScriptRun {
                result: Ok(ScriptMesh {
                    points: points.into_iter().map(|(x, y, z)| [x, y, z]).collect(),
                    polygons,
                    materials,
                    extra: extra
                        .and_then(|e| serde_json::from_str(&e).ok())
                        .unwrap_or_default(),
                }),
                printed,
            }
        }
        Ok((_, _, _, _, _, printed, error, _, _)) => ScriptRun {
            result: Err(error.unwrap_or_else(|| "the script failed".into())),
            printed,
        },
        Err(e) => failed(format!("the mesh op runtime failed: {e}")),
    }
}

fn check_in(m: &Bound<'_, PyModule>, code: &str) -> Result<CheckReport, String> {
    type Checked = (Vec<(String, u32, String)>, Vec<String>);
    let (issues, used) = m
        .call_method1("check", (code,))
        .and_then(|r| r.extract::<Checked>())
        .map_err(|e| format!("the mesh op runtime failed: {e}"))?;
    Ok(CheckReport {
        issues: issues
            .into_iter()
            .map(|(severity, line, message)| Issue {
                severity,
                line: (line > 0).then_some(line),
                message,
            })
            .collect(),
        channels_used: used,
    })
}

/// Sends `job` (made with its id) and waits for its answer within the
/// time limit, interrupting it past that.
fn ask<T>(make: impl FnOnce(u64, Sender<T>) -> Job) -> Result<T, String> {
    let t = thread()?;
    let id = t.next.fetch_add(1, Ordering::SeqCst);
    let (tx, rx): (Sender<T>, Receiver<T>) = mpsc::channel();
    t.jobs
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .send(make(id, tx))
        .map_err(|_| "The mesh op thread stopped".to_owned())?;
    // The clock starts when the thread takes the job up: a run queued
    // behind another gets its own full time.
    let sent = std::time::Instant::now();
    let mut began = None;
    loop {
        match rx.recv_timeout(Duration::from_millis(20)) {
            Ok(answer) => return Ok(answer),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err("The mesh op thread stopped".into());
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if t.running.load(Ordering::SeqCst) != id {
            // Still queued: wait for the thread, but not for ever.
            if began.is_none() && sent.elapsed() > time_limit() * 3 {
                return Err("an earlier mesh op script is still running and won't stop".into());
            }
            continue;
        }
        let began = *began.get_or_insert_with(std::time::Instant::now);
        if began.elapsed() < time_limit() {
            continue;
        }
        interrupt(t, id);
        return match rx.recv_timeout(GRACE) {
            Ok(answer) => Ok(answer),
            Err(_) => Err(format!(
                "the script ran longer than {:.0} s and couldn't be stopped",
                time_limit().as_secs_f64()
            )),
        };
    }
}

/// Raises `KeyboardInterrupt` in job `id` if it is still the one running.
fn interrupt(t: &Thread, id: u64) {
    Python::attach(|_py| {
        // Checked with the interpreter held: the thread can't move on to
        // another job in between (and a job start clears a stale one).
        if t.running.load(Ordering::SeqCst) != id {
            return;
        }
        // SAFETY: the interpreter is running and this thread is attached,
        // as SetAsyncExc requires; `ident` is the mesh op thread's own id
        // and the exception type is a static the interpreter owns.
        unsafe {
            pyo3::ffi::PyThreadState_SetAsyncExc(
                t.ident as c_long,
                pyo3::ffi::PyExc_KeyboardInterrupt,
            );
        }
    });
}

/// The engine core's Python Mesh Ops run on.
pub struct Engine;

impl ScriptEngine for Engine {
    fn run(&self, code: &str, input: &ScriptInput) -> ScriptRun {
        let asked = ask(|id, reply| Job::Run {
            id,
            code: code.to_owned(),
            input: input.clone(),
            reply,
        });
        asked.unwrap_or_else(|e| ScriptRun {
            result: Err(e),
            printed: String::new(),
        })
    }
    fn check(&self, code: &str) -> Result<CheckReport, String> {
        ask(|id, reply| Job::Check {
            id,
            code: code.to_owned(),
            reply,
        })?
    }
}
