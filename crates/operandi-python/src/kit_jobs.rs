//! Kit jobs (kit API 2, docs/KITS.md): Python a kit runs on its own.
//!
//! A kit's Python part keeps running between scripts: a thread of its own
//! that listens to a socket, a timer. Such a thread can't call Operandi
//! (only the running job's thread can). It hands work over with
//! `operandi.post(fn, label)`: the function waits in the Python half and a
//! [`KitJob`] waits here. The app starts the next job when no script is
//! running ([`next`]), as a script of its own, so each one is one undo
//! step named `label` and the person's own steps in between stay theirs.
//! Turning a kit on, its commands and its `stop` are kit jobs too.
//!
//! Text a kit's own threads print (outside a job) is kept in
//! [`take_printed`] for the Script Console.
use crate::Printed;
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};

/// Python a kit wants to run on the app's turn.
#[derive(Clone, Debug, PartialEq)]
pub struct KitJob {
    /// The kit's id.
    pub kit: String,
    /// The undo step's name.
    pub label: String,
    /// The Python to run (one call into the `operandi` module).
    pub code: String,
    /// It tells the kit what changed ([`changes_job`]): it can only read.
    pub changes: bool,
}

/// Most jobs waiting at once: a kit that posts faster than the app runs
/// them loses the oldest, with a note.
pub const MAX_WAITING: usize = 10_000;

static JOBS: Mutex<VecDeque<KitJob>> = Mutex::new(VecDeque::new());

type Jobs = Arc<Mutex<VecDeque<KitJob>>>;

/// Kits whose own threads' posts go to one thread's queue ([`own_posts`];
/// tests only). Weak: a test's queue ends with its thread.
static OWNED_POSTS: Mutex<BTreeMap<String, Weak<Mutex<VecDeque<KitJob>>>>> =
    Mutex::new(BTreeMap::new());

thread_local! {
    /// A queue of this thread's own, once [`own_queue_on_this_thread`]
    /// was called (tests only).
    static OWN: std::cell::RefCell<Option<Jobs>> = const { std::cell::RefCell::new(None) };
}

/// Gives the calling thread a job queue of its own: from now on its
/// [`push`], [`next`], [`waiting`] and [`forget`] use it instead of the
/// app's shared one. For tests, which run side by side in one process:
/// another test drawing a frame takes jobs from the shared queue
/// (`python_next_kit_job`), so a test reading the queue it filled must
/// keep its jobs out of it. The app never calls this.
pub fn own_queue_on_this_thread() {
    own_queue();
}

fn own_queue() -> Jobs {
    OWN.with(|q| Arc::clone(q.borrow_mut().get_or_insert_default()))
}

/// What `kit`'s own threads post goes to the calling thread's own queue
/// from now on, until the thread ends. They have no queue of their own, so
/// it would go to the shared one, where another test's frame can take it
/// and end before it has run: the kit then waits for an answer for ever.
/// For the tests above.
pub fn own_posts(kit: &str) {
    lock(&OWNED_POSTS).insert(kit.to_owned(), Arc::downgrade(&own_queue()));
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Runs `f` on this thread's own queue if it has one, else the shared one.
fn with_jobs<R>(f: impl FnOnce(&mut VecDeque<KitJob>) -> R) -> R {
    match OWN.with(|q| q.borrow().clone()) {
        Some(own) => f(&mut lock(&own)),
        None => f(&mut lock(&JOBS)),
    }
}

/// [`with_jobs`] for a job of `kit` coming in ([`own_posts`]).
fn with_jobs_for<R>(kit: &str, f: impl FnOnce(&mut VecDeque<KitJob>) -> R) -> R {
    if OWN.with(|q| q.borrow().is_none()) {
        let owner = lock(&OWNED_POSTS).get(kit).and_then(Weak::upgrade);
        if let Some(owner) = owner {
            return f(&mut lock(&owner));
        }
    }
    with_jobs(f)
}

static PRINTED: Mutex<Vec<Printed>> = Mutex::new(Vec::new());
type Waker = Box<dyn Fn() + Send + Sync>;
static WAKER: OnceLock<Waker> = OnceLock::new();

/// Lets kits' mesh operations run in this process's Python
/// (operandi_core::kit_meshop). Without the `python` feature they report
/// that Python isn't in this build.
pub fn install_meshop_runner() {
    #[cfg(feature = "python")]
    {
        operandi_core::kit_meshop::set_runner(Box::new(crate::embed::run_meshop));
        operandi_core::kit_meshop::set_full_runner(Box::new(crate::whole_mesh::run_step));
    }
}

/// What to call when a job arrives (the app: request a frame).
pub fn set_waker(waker: impl Fn() + Send + Sync + 'static) {
    let _ = WAKER.set(Box::new(waker));
}

/// Tells the app that something waits for its turn.
pub fn wake() {
    if let Some(w) = WAKER.get() {
        w();
    }
}

/// Queues a job and wakes the app.
pub fn push(job: KitJob) {
    let kit = job.kit.clone();
    with_jobs_for(&kit, |jobs| {
        if jobs.len() >= MAX_WAITING
            && let Some(dropped) = jobs.pop_front()
        {
            note(format!(
                "Kit {}: too many waiting jobs, dropped \"{}\"\n",
                dropped.kit, dropped.label
            ));
        }
        jobs.push_back(job);
    });
    wake();
}

/// Puts a job back that couldn't start yet: the next to go again.
pub fn put_back(job: KitJob) {
    with_jobs(|jobs| jobs.push_front(job));
    wake();
}

/// The next job, oldest first.
pub fn next() -> Option<KitJob> {
    with_jobs(|jobs| jobs.pop_front())
}

/// The next job of `kit`; the others stay in their places.
pub fn next_of(kit: &str) -> Option<KitJob> {
    with_jobs(|jobs| {
        let at = jobs.iter().position(|j| j.kit == kit)?;
        jobs.remove(at)
    })
}

/// Whether a job waits.
pub fn waiting() -> bool {
    waiting_count() > 0
}

pub fn waiting_count() -> usize {
    with_jobs(|jobs| jobs.len())
}

/// Whether `kit` has yet to hear about earlier changes.
pub fn changes_waiting(kit: &str) -> bool {
    with_jobs(|jobs| jobs.iter().any(|j| j.changes && j.kit == kit))
}

/// Drops the waiting jobs of `kit` (it was turned off).
pub fn forget(kit: &str) {
    with_jobs(|jobs| jobs.retain(|j| j.kit != kit));
}

/// Keeps text printed outside a job.
pub fn print(text: &str, error: bool) {
    let mut p = PRINTED.lock().unwrap_or_else(|e| e.into_inner());
    if p.len() < 10_000 {
        p.push(Printed {
            text: text.into(),
            error,
        });
    }
    drop(p);
    wake();
}

fn note(text: String) {
    print(&text, true);
}

/// Text printed outside a job since the last call.
pub fn take_printed() -> Vec<Printed> {
    std::mem::take(&mut *PRINTED.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Python string literal for `text` (JSON's escapes are Python's).
pub fn py_str(text: &str) -> String {
    serde_json::Value::String(text.to_owned()).to_string()
}

/// The job that turns a kit's Python part on: `sys.path` gets
/// `python_dir`, the module named `kit` is imported and its `start(kit)`
/// called.
pub fn start_job(kit: &str, name: &str, kit_dir: &str, python_dir: &str) -> KitJob {
    KitJob {
        kit: kit.into(),
        label: format!("Start {name}"),
        code: format!(
            "import operandi\noperandi._kit_start({}, {}, {}, {})\n",
            py_str(kit),
            py_str(name),
            py_str(kit_dir),
            py_str(python_dir)
        ),
        changes: false,
    }
}

/// [`start_job`] for a kit in its own process, whose entry file is loaded.
pub fn start_own_job(kit: &str, name: &str) -> KitJob {
    KitJob {
        kit: kit.into(),
        label: format!("Start {name}"),
        code: format!(
            "import operandi\noperandi._kit_start_own({})\n",
            py_str(kit)
        ),
        changes: false,
    }
}

/// The job that turns it off: the module's `stop()`, its timers end.
pub fn stop_job(kit: &str, name: &str) -> KitJob {
    KitJob {
        kit: kit.into(),
        label: format!("Stop {name}"),
        code: format!("import operandi\noperandi._kit_stop({})\n", py_str(kit)),
        changes: false,
    }
}

/// The job for the command `<kit>.<command>` with `args` (`name: value`).
pub fn command_job(
    kit: &str,
    command: &str,
    label: &str,
    args: &serde_json::Map<String, serde_json::Value>,
) -> KitJob {
    KitJob {
        kit: kit.into(),
        label: label.into(),
        code: format!(
            "import operandi\noperandi._kit_command({}, {}, {})\n",
            py_str(kit),
            py_str(command),
            py_str(&serde_json::Value::Object(args.clone()).to_string())
        ),
        changes: false,
    }
}

/// The job for a renderer's command on the render job in `folder`
/// (`operandi_core::kits::kit_render_job`). If the command fails, so does
/// the frame.
pub fn render_job(kit: &str, command: &str, label: &str, folder: &str) -> KitJob {
    drawing_job("job", kit, command, label, folder)
}

/// The same for a live session's folder (`kits::kit_live_command`).
pub fn live_job(kit: &str, command: &str, label: &str, folder: &str) -> KitJob {
    drawing_job("session", kit, command, label, folder)
}

fn drawing_job(arg: &str, kit: &str, command: &str, label: &str, folder: &str) -> KitJob {
    KitJob {
        kit: kit.into(),
        label: label.into(),
        code: format!(
            "import operandi\noperandi._kit_render({}, {}, {arg}={})\n",
            py_str(kit),
            py_str(command),
            py_str(folder)
        ),
        changes: false,
    }
}

/// [`command_job`] for a command that answers: what the function returns
/// is the job's answer ([`crate::Outcome::answer`]).
pub fn answering_job(
    kit: &str,
    command: &str,
    label: &str,
    args: &serde_json::Map<String, serde_json::Value>,
) -> KitJob {
    let mut job = command_job(kit, command, label, args);
    job.code = answering(&job.code);
    job
}

/// [`answering_job`] for a command that only answers: a change it tries is
/// refused.
pub fn query_job(
    kit: &str,
    command: &str,
    label: &str,
    args: &serde_json::Map<String, serde_json::Value>,
) -> KitJob {
    let mut job = command_job(kit, command, label, args);
    job.code = job
        .code
        .replacen("._kit_command(", "._kit_command_query(", 1);
    job
}

/// A [`command_job`]'s code, answering. A query's already does.
pub fn answering(code: &str) -> String {
    code.replacen("._kit_command(", "._kit_command_answer(", 1)
}

/// Ordinary posts use the kit's queue. Timer retries own their exact tick.
pub fn posted_job(kit: &str, label: &str, timer: Option<(u64, u64)>) -> KitJob {
    let kit_arg = py_str(kit);
    let call = match timer {
        Some((id, sequence)) => format!("_kit_run_timer({kit_arg}, {id}, {sequence})"),
        None => format!("_kit_run_next({kit_arg})"),
    };
    KitJob {
        kit: kit.into(),
        label: label.into(),
        code: format!("import operandi\noperandi.{call}\n"),
        changes: false,
    }
}

/// The job that hands a kit the changes waiting for it (`operandi.on`).
pub fn changes_job(kit: &str) -> KitJob {
    KitJob {
        kit: kit.into(),
        label: "React to changes".into(),
        code: format!("import operandi\noperandi._kit_changes({})\n", py_str(kit)),
        changes: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The kit's own thread posts while other tests take jobs from the
    /// shared queue.
    #[test]
    fn a_kit_threads_posts_reach_the_test_that_owns_them() {
        let post = || {
            let job = posted_job("own_posts_kit", "Read", None);
            std::thread::spawn(move || push(job)).join().unwrap();
        };
        let others_see_it = || {
            std::thread::spawn(|| next_of("own_posts_kit").is_some())
                .join()
                .unwrap()
        };
        own_posts("own_posts_kit");
        post();
        assert!(!others_see_it());
        assert!(next_of("own_posts_kit").is_some());
        // Owned by a thread that has ended: back to the shared queue.
        std::thread::spawn(|| own_posts("own_posts_kit"))
            .join()
            .unwrap();
        post();
        assert!(others_see_it());
    }

    #[test]
    fn strings_are_python_literals() {
        assert_eq!(py_str("a\"b\\c\n"), r#""a\"b\\c\n""#);
        let job = command_job("toy", "go", "Go", &serde_json::Map::new());
        assert!(
            job.code.contains(r#"_kit_command("toy", "go", "{}")"#),
            "{}",
            job.code
        );
    }
}
