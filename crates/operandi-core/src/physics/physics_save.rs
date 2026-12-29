//! The thread that writes simulation caches (`<scene>.opsim`) off the
//! window's thread (`Editor::physics_save_cache`, physics_runtime.rs).
//! Packing a cache of millions of points takes a while. What is written
//! is a copy of the caches taken at the save (operandi-physics opsim.rs,
//! `Simulation::block`), so the simulation and the window go on
//! meanwhile.
//!
//! One thread for the whole program, one file after another: scenes open
//! side by side share it. A newer save of the same file replaces one that
//! hasn't begun and stops the one being written, whose temporary file is
//! removed; the cache file stays as it was until the newer save is
//! through. Saves of other files wait their turn. Whoever reads a cache
//! file waits for its saves first (`wait_for`), and the program waits
//! for all of them before it ends (`finish_cache_saves`).

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::Instant;

use operandi_physics as op;

use op::opsim::{SaveProgress, SolverBlock};

/// The window is told of no more than this many ended saves at once;
/// older ones are forgotten when nobody asks.
const ENDED_KEPT: usize = 32;

/// Jobs for one thread, each for one file.
pub(crate) struct SaveQueue<J> {
    inner: Mutex<Inner<J>>,
    /// Told whenever a job ends, and when the thread does.
    moved: Condvar,
}

struct Inner<J> {
    /// Not begun, oldest first; at most one per file.
    waiting: VecDeque<(PathBuf, J)>,
    /// The file in work and the flag that stops its job.
    writing: Option<(PathBuf, Arc<AtomicBool>)>,
    /// A thread is at work, or about to take a job.
    busy: bool,
}

impl<J> Inner<J> {
    /// Whether a job for `path` waits or is in work.
    fn has(&self, path: &Path) -> bool {
        let writing = self.writing.as_ref().is_some_and(|(p, _)| p == path);
        writing || self.waiting.iter().any(|(p, _)| p == path)
    }

    /// Drops the job for `path` that hasn't begun and tells the one in
    /// work to stop.
    fn call_off(&mut self, path: &Path) {
        self.waiting.retain(|(p, _)| p != path);
        if let Some((_, stop)) = self.writing.as_ref().filter(|(p, _)| p == path) {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

impl<J> Default for SaveQueue<J> {
    fn default() -> Self {
        SaveQueue {
            inner: Mutex::new(Inner {
                waiting: VecDeque::new(),
                writing: None,
                busy: false,
            }),
            moved: Condvar::new(),
        }
    }
}

impl<J: Send + 'static> SaveQueue<J> {
    fn inner(&self) -> MutexGuard<'_, Inner<J>> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Hands over `job` for the file `path`, calling off an older job
    /// for the same file. The thread, started now when none is at work,
    /// calls `work` with each job in turn and a flag that says the job
    /// was called off; every caller passes the same `work`. Should no
    /// thread start, the jobs are done here before this returns.
    pub fn hand_over(
        self: &Arc<Self>,
        path: PathBuf,
        job: J,
        work: impl Fn(&Path, J, &AtomicBool) + Send + Sync + 'static,
    ) {
        let mut inner = self.inner();
        inner.call_off(&path);
        inner.waiting.push_back((path, job));
        if inner.busy {
            return;
        }
        inner.busy = true;
        drop(inner);
        let work = Arc::new(work);
        let (this, theirs) = (self.clone(), work.clone());
        let spawned = std::thread::Builder::new()
            .name("physics-cache-save".into())
            .spawn(move || this.run(&*theirs));
        if spawned.is_err() {
            self.run(&*work);
        }
    }

    fn run(&self, work: &dyn Fn(&Path, J, &AtomicBool)) {
        // A `work` that panics must not leave anyone waiting for good.
        let _unwinding = Unwinding(self);
        loop {
            let (path, job, stop) = {
                let mut inner = self.inner();
                inner.writing = None;
                self.moved.notify_all();
                let Some((path, job)) = inner.waiting.pop_front() else {
                    inner.busy = false;
                    return;
                };
                let stop = Arc::new(AtomicBool::new(false));
                inner.writing = Some((path.clone(), stop.clone()));
                (path, job, stop)
            };
            work(&path, job, &stop);
        }
    }

    /// Whether a job for `path` waits or is in work.
    pub fn pending(&self, path: &Path) -> bool {
        let inner = self.inner();
        inner.busy && inner.has(path)
    }

    /// Calls off the jobs for `path` and returns once none is in work.
    pub fn call_off(&self, path: &Path) {
        self.inner().call_off(path);
        self.wait_for(Some(path));
    }

    /// Returns once no job for `path` waits or is in work; without a
    /// path, once none at all does.
    pub fn wait_for(&self, path: Option<&Path>) {
        let mut inner = self.inner();
        while inner.busy && path.is_none_or(|p| inner.has(p)) {
            inner = self.moved.wait(inner).unwrap_or_else(|e| e.into_inner());
        }
    }
}

struct Unwinding<'a, J>(&'a SaveQueue<J>);

impl<J> Drop for Unwinding<'_, J> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let mut inner = self.0.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.writing = None;
            inner.busy = false;
            self.0.moved.notify_all();
        }
    }
}

/// How a save of a cache file in the background ended.
#[derive(Clone, Debug, PartialEq)]
pub struct CacheSaveEnded {
    /// The cache file.
    pub path: PathBuf,
    /// How long the save took.
    pub seconds: f64,
    /// A warning when the file is very large, or why it wasn't written.
    pub result: Result<Option<String>, String>,
}

/// How far the save being written in the background is.
#[derive(Clone, Debug, PartialEq)]
pub struct CacheSaveProgress {
    /// The cache file.
    pub path: PathBuf,
    /// Pieces written and to write: a frame's points, cloth or voxels,
    /// or a checkpoint.
    pub done: usize,
    pub total: usize,
    /// Since it began.
    pub seconds: f64,
}

/// What the window is told of the saves.
#[derive(Default)]
struct Told {
    running: Option<(PathBuf, SaveProgress, Instant)>,
    ended: VecDeque<CacheSaveEnded>,
}

fn queue() -> &'static Arc<SaveQueue<Vec<SolverBlock>>> {
    static QUEUE: OnceLock<Arc<SaveQueue<Vec<SolverBlock>>>> = OnceLock::new();
    QUEUE.get_or_init(Arc::default)
}

fn told() -> MutexGuard<'static, Told> {
    static TOLD: OnceLock<Mutex<Told>> = OnceLock::new();
    let told = TOLD.get_or_init(Mutex::default);
    told.lock().unwrap_or_else(|e| e.into_inner())
}

/// Writes `blocks` (copies of the caches) to the cache file `path`, or
/// removes the file when there are none: nothing is simulated, so a
/// file of an earlier save is out of date. `go_on` hears of every piece
/// and stops the save by answering `false`; the result is then `None`
/// and the file as it was. Otherwise a warning when the file is very
/// large, or why it couldn't be written.
pub(crate) fn write(
    path: &Path,
    blocks: Vec<SolverBlock>,
    go_on: &mut dyn FnMut(SaveProgress) -> bool,
) -> Option<Result<Option<String>, String>> {
    if blocks.is_empty() {
        if path.exists() {
            let _ = std::fs::remove_file(path);
        }
        return Some(Ok(None));
    }
    let report = match op::opsim::write_blocks(path, blocks, go_on) {
        Ok(Some(report)) => report,
        Ok(None) => return None,
        Err(e) => return Some(Err(e.to_string())),
    };
    Some(Ok(report.size_warning.then(|| {
        format!(
            "The simulation cache {} is {} MB",
            path.display(),
            report.bytes / (1 << 20)
        )
    })))
}

/// `write` on the save thread: returns at once. How it goes is read
/// with `cache_save_progress` and `take_cache_saves_ended`.
pub(crate) fn write_in_background(path: PathBuf, blocks: Vec<SolverBlock>) {
    queue().hand_over(path, blocks, |path, blocks, stop| {
        let began = Instant::now();
        told().running = Some((path.to_owned(), SaveProgress::default(), began));
        let result = write(path, blocks, &mut |progress| {
            if let Some(running) = &mut told().running {
                running.1 = progress;
            }
            !stop.load(Ordering::Relaxed)
        });
        let mut told = told();
        told.running = None;
        // A save that was called off says nothing: a newer one follows.
        let Some(result) = result else {
            return;
        };
        if told.ended.len() == ENDED_KEPT {
            told.ended.pop_front();
        }
        told.ended.push_back(CacheSaveEnded {
            path: path.to_owned(),
            seconds: began.elapsed().as_secs_f64(),
            result,
        });
    });
}

/// Whether a save of the cache file `path` waits or is being written.
pub(crate) fn pending(path: &Path) -> bool {
    queue().pending(path)
}

/// Returns once no save of the cache file `path` waits or is being
/// written: before the file is read.
pub(crate) fn wait_for(path: &Path) {
    queue().wait_for(Some(path));
}

/// Calls off the saves of the cache file `path` and returns once none
/// is being written: before the file is written in place.
pub(crate) fn call_off(path: &Path) {
    queue().call_off(path);
}

/// The save a background thread is writing now, if any.
pub fn cache_save_progress() -> Option<CacheSaveProgress> {
    let told = told();
    let (path, progress, began) = told.running.as_ref()?;
    Some(CacheSaveProgress {
        path: path.clone(),
        done: progress.done,
        total: progress.total,
        seconds: began.elapsed().as_secs_f64(),
    })
}

/// The saves that ended since this was last asked, oldest first.
pub fn take_cache_saves_ended() -> Vec<CacheSaveEnded> {
    told().ended.drain(..).collect()
}

/// Returns once every cache save handed to the background is written.
/// The program calls it before it ends: a save cut short leaves the
/// cache file of before, which no longer fits the saved scene.
pub fn finish_cache_saves() {
    queue().wait_for(None);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    type Done = Arc<Mutex<Vec<(PathBuf, u32, bool)>>>;

    /// A queue whose work, for every job, says that it began, waits to
    /// be let go on and then records the job and whether it was called
    /// off meanwhile.
    struct Recording {
        queue: Arc<SaveQueue<u32>>,
        go: mpsc::Sender<()>,
        begun: mpsc::Receiver<u32>,
        done: Done,
        wait: Arc<Mutex<mpsc::Receiver<()>>>,
        began: Arc<Mutex<mpsc::Sender<u32>>>,
    }

    impl Recording {
        fn new() -> Self {
            let (go, wait) = mpsc::channel();
            let (began, begun) = mpsc::channel();
            Recording {
                queue: Arc::default(),
                go,
                begun,
                done: Arc::default(),
                wait: Arc::new(Mutex::new(wait)),
                began: Arc::new(Mutex::new(began)),
            }
        }

        fn hand_over(&self, path: &str, job: u32) {
            let (done, wait, began) = (self.done.clone(), self.wait.clone(), self.began.clone());
            self.queue
                .hand_over(path.into(), job, move |path, job, stop| {
                    began.lock().unwrap().send(job).unwrap();
                    wait.lock().unwrap().recv().unwrap();
                    let stopped = stop.load(Ordering::Relaxed);
                    done.lock().unwrap().push((path.to_owned(), job, stopped));
                });
        }

        fn done(&self) -> Vec<(PathBuf, u32, bool)> {
            self.done.lock().unwrap().clone()
        }
    }

    #[test]
    fn a_newer_save_of_the_same_file_calls_off_the_older_ones() {
        let r = Recording::new();
        r.hand_over("a", 1);
        assert_eq!(r.begun.recv().unwrap(), 1);
        // 2 never begins: 3 replaces it. 1 is told to stop.
        r.hand_over("a", 2);
        r.hand_over("a", 3);
        assert!(r.queue.pending(Path::new("a")));
        r.go.send(()).unwrap();
        assert_eq!(r.begun.recv().unwrap(), 3);
        r.go.send(()).unwrap();
        r.queue.wait_for(None);
        assert_eq!(
            r.done(),
            [("a".into(), 1, true), ("a".into(), 3, false)],
            "1 was called off, 2 never ran"
        );
        assert!(!r.queue.pending(Path::new("a")));
    }

    #[test]
    fn saves_of_other_files_each_get_their_turn() {
        let r = Recording::new();
        r.hand_over("a", 1);
        assert_eq!(r.begun.recv().unwrap(), 1);
        r.hand_over("b", 2);
        r.hand_over("c", 3);
        for job in [2, 3] {
            r.go.send(()).unwrap();
            assert_eq!(r.begun.recv().unwrap(), job);
        }
        r.go.send(()).unwrap();
        r.queue.wait_for(None);
        let done = r.done();
        assert_eq!(done.len(), 3);
        assert!(done.iter().all(|(_, _, stopped)| !stopped), "{done:?}");
    }

    #[test]
    fn waiting_for_a_file_ends_with_its_save_not_with_the_others() {
        let r = Recording::new();
        r.hand_over("a", 1);
        assert_eq!(r.begun.recv().unwrap(), 1);
        r.hand_over("b", 2);
        // Nothing is pending for a file nobody saves.
        r.queue.wait_for(Some(Path::new("c")));
        let (queue, waited) = (r.queue.clone(), Arc::new(AtomicBool::new(false)));
        let flag = waited.clone();
        let waiter = std::thread::spawn(move || {
            queue.wait_for(Some(Path::new("a")));
            flag.store(true, Ordering::Relaxed);
        });
        std::thread::sleep(std::time::Duration::from_millis(30));
        assert!(!waited.load(Ordering::Relaxed), "a is still being written");
        r.go.send(()).unwrap();
        waiter.join().unwrap();
        // b has begun or is about to, and is still pending.
        assert!(r.queue.pending(Path::new("b")));
        assert_eq!(r.begun.recv().unwrap(), 2);
        r.go.send(()).unwrap();
        r.queue.wait_for(None);
    }

    #[test]
    fn calling_a_file_off_stops_its_save_and_waits_for_it() {
        let r = Recording::new();
        r.hand_over("a", 1);
        assert_eq!(r.begun.recv().unwrap(), 1);
        r.hand_over("a", 2);
        let queue = r.queue.clone();
        let caller = std::thread::spawn(move || queue.call_off(Path::new("a")));
        // Once the call-off has dropped 2 it waits for 1, which is let
        // go on here.
        while !r.queue.inner().waiting.is_empty() {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        r.go.send(()).unwrap();
        caller.join().unwrap();
        r.queue.wait_for(None);
        assert_eq!(r.done(), [("a".into(), 1, true)], "2 never ran");
    }

    #[test]
    fn a_save_that_panics_leaves_nobody_waiting() {
        let queue: Arc<SaveQueue<u32>> = Arc::default();
        queue.hand_over("a".into(), 1, |_, _, _| panic!("the save broke"));
        queue.wait_for(None);
        assert!(!queue.pending(Path::new("a")));
        // The next save starts a thread of its own.
        let (said, heard) = mpsc::channel();
        let said = Mutex::new(said);
        queue.hand_over("a".into(), 2, move |_, job, _| {
            said.lock().unwrap().send(job).unwrap();
        });
        assert_eq!(heard.recv().unwrap(), 2);
        queue.wait_for(None);
    }
}
