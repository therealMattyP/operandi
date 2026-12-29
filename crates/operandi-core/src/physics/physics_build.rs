//! The thread that builds the solvers' setups off the window's thread
//! (`Editor::physics_sync`, physics_runtime.rs). It works through the
//! newest job handed to it: a job handed over while it is at work
//! replaces one that hasn't begun, so a row of quick changes builds the
//! first and the last. It ends when nothing is left and starts again
//! with the next job.

use std::sync::{Arc, Condvar, Mutex, MutexGuard};

pub(crate) struct BuildThread<T> {
    inner: Mutex<Inner<T>>,
    /// Told whenever the thread ends.
    idle: Condvar,
}

struct Inner<T> {
    /// The job to do next.
    waiting: Option<T>,
    /// A thread is at work, or about to take `waiting`.
    busy: bool,
}

impl<T> Default for BuildThread<T> {
    fn default() -> Self {
        BuildThread {
            inner: Mutex::new(Inner {
                waiting: None,
                busy: false,
            }),
            idle: Condvar::new(),
        }
    }
}

impl<T: Send + 'static> BuildThread<T> {
    fn inner(&self) -> MutexGuard<'_, Inner<T>> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Hands `job` over. The thread, started now when none is at work,
    /// calls `work` with it unless a newer job replaces it first; every
    /// caller passes the same `work` (a thread at work keeps its own).
    /// Gives the job back when no thread could be started.
    pub fn hand_over(self: &Arc<Self>, job: T, work: impl Fn(T) + Send + 'static) -> Result<(), T> {
        let mut inner = self.inner();
        inner.waiting = Some(job);
        if inner.busy {
            return Ok(());
        }
        inner.busy = true;
        drop(inner);
        let this = self.clone();
        let spawned = std::thread::Builder::new()
            .name("physics-setup".into())
            .spawn(move || this.run(work));
        if spawned.is_ok() {
            return Ok(());
        }
        let mut inner = self.inner();
        inner.busy = false;
        self.idle.notify_all();
        inner.waiting.take().map_or(Ok(()), Err)
    }

    fn run(&self, work: impl Fn(T)) {
        // A `work` that panics must not leave the window waiting for good.
        let _unwinding = Unwinding(self);
        loop {
            let job = {
                let mut inner = self.inner();
                let Some(job) = inner.waiting.take() else {
                    inner.busy = false;
                    self.idle.notify_all();
                    return;
                };
                job
            };
            work(job);
        }
    }

    /// Whether a job is waiting or in work.
    pub fn busy(&self) -> bool {
        self.inner().busy
    }

    /// Whether a newer job waits: the one in work may stop short.
    pub fn superseded(&self) -> bool {
        self.inner().waiting.is_some()
    }

    /// Drops the job that hasn't begun, if any.
    pub fn forget(&self) {
        self.inner().waiting = None;
    }

    /// Returns once no job is waiting or in work.
    pub fn wait_idle(&self) {
        let mut inner = self.inner();
        while inner.busy {
            inner = self.idle.wait(inner).unwrap_or_else(|e| e.into_inner());
        }
    }
}

struct Unwinding<'a, T>(&'a BuildThread<T>);

impl<T> Drop for Unwinding<'_, T> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let mut inner = self.0.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.busy = false;
            self.0.idle.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    /// A thread whose work records each job and, for job 1, says that it
    /// began and waits until the test lets it go on.
    struct Recording {
        thread: Arc<BuildThread<u32>>,
        go: mpsc::Sender<()>,
        begun: mpsc::Receiver<()>,
        done: Arc<Mutex<Vec<u32>>>,
        wait: Arc<Mutex<mpsc::Receiver<()>>>,
        began: Arc<Mutex<mpsc::Sender<()>>>,
    }

    impl Recording {
        fn new() -> Self {
            let (go, wait) = mpsc::channel();
            let (began, begun) = mpsc::channel();
            Recording {
                thread: Arc::default(),
                go,
                begun,
                done: Arc::default(),
                wait: Arc::new(Mutex::new(wait)),
                began: Arc::new(Mutex::new(began)),
            }
        }

        fn hand_over(&self, job: u32) {
            let (wait, began, done) = (self.wait.clone(), self.began.clone(), self.done.clone());
            let work = move |job: u32| {
                if job == 1 {
                    began.lock().unwrap().send(()).unwrap();
                    wait.lock().unwrap().recv().unwrap();
                }
                done.lock().unwrap().push(job);
            };
            assert!(self.thread.hand_over(job, work).is_ok());
        }

        fn done(&self) -> Vec<u32> {
            self.done.lock().unwrap().clone()
        }
    }

    #[test]
    fn a_job_handed_over_during_work_replaces_the_one_waiting() {
        let r = Recording::new();
        r.hand_over(1);
        r.begun.recv().unwrap();
        assert!(r.thread.busy());
        assert!(!r.thread.superseded());
        r.hand_over(2);
        r.hand_over(3);
        assert!(r.thread.superseded());
        r.go.send(()).unwrap();
        r.thread.wait_idle();
        assert_eq!(r.done(), [1, 3]);
        assert!(!r.thread.busy());
        // It starts again for the next job.
        r.hand_over(4);
        r.thread.wait_idle();
        assert_eq!(r.done(), [1, 3, 4]);
    }

    #[test]
    fn a_forgotten_job_is_never_done() {
        let r = Recording::new();
        r.hand_over(1);
        r.begun.recv().unwrap();
        r.hand_over(2);
        r.thread.forget();
        r.go.send(()).unwrap();
        r.thread.wait_idle();
        assert_eq!(r.done(), [1]);
    }

    #[test]
    fn a_panic_in_the_work_leaves_nobody_waiting() {
        let thread = Arc::new(BuildThread::<u32>::default());
        let work = |job: u32| assert_ne!(job, 1, "job 1 fails");
        assert!(thread.hand_over(1, work).is_ok());
        thread.wait_idle();
        assert!(!thread.busy());
        let (sent, got) = mpsc::channel();
        let sent = Mutex::new(sent);
        let work = move |job| sent.lock().unwrap().send(job).unwrap();
        assert!(thread.hand_over(2, work).is_ok());
        assert_eq!(got.recv().unwrap(), 2);
        thread.wait_idle();
    }
}
