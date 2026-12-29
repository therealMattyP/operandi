//! The worker of a live view's kit renderer: a snapshot of each scene the
//! view hands it, and the pictures some materials need baked while the view
//! draws on without them.
use super::snapshot_bake::Unbaked;
use operandi_core::render_snapshot::Snapshot;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::thread::JoinHandle;
use std::time::Duration;

/// How long no new scene must come before pictures are baked for the last
/// one, and how often a bake is looked at.
const PAUSE: Duration = Duration::from_millis(300);

/// What a job's snapshot is, and what it still needs baked.
pub type Built = operandi_core::Result<(Snapshot, Option<Unbaked>)>;

/// A bake on its own thread.
struct Baker {
    thread: JoinHandle<()>,
    stop: Arc<AtomicBool>,
}

impl Baker {
    fn start(unbaked: Unbaked) -> Option<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("live-bake".into())
            .spawn(move || unbaked.bake(&stopped))
            .ok()?;
        Some(Self { thread, stop })
    }
}

/// The last job, when pictures are missing from its snapshot.
struct Waiting<J> {
    job: J,
    /// What to bake for it; `None` once that has started.
    unbaked: Option<Unbaked>,
}

/// Runs until the queue closes. `build` makes a job's snapshot, `send` gets
/// it with how many queued jobs it stands for: older ones that waited are
/// skipped, and a job sent again with its baked pictures stands for none.
/// `baking` is on while such a second snapshot is to come.
pub fn run<J>(
    jobs: Receiver<J>,
    baking: &AtomicBool,
    build: impl Fn(&J) -> Built,
    mut send: impl FnMut(&J, u64, operandi_core::Result<Snapshot>),
) {
    let mut waiting: Option<Waiting<J>> = None;
    let mut baker: Option<Baker> = None;
    loop {
        let next = match waiting {
            None => jobs.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(_) => jobs.recv_timeout(PAUSE),
        };
        match next {
            Ok(mut job) => {
                let mut taken = 1;
                while let Ok(newer) = jobs.try_recv() {
                    job = newer;
                    taken += 1;
                }
                if let Some(b) = &baker {
                    b.stop.store(true, Ordering::Relaxed);
                }
                let (snapshot, unbaked) = apart(build(&job));
                // Before the job counts as done, which it isn't quite.
                baking.store(unbaked.is_some(), Ordering::Relaxed);
                send(&job, taken, snapshot);
                waiting = unbaked.map(|u| Waiting {
                    job,
                    unbaked: Some(u),
                });
            }
            Err(RecvTimeoutError::Timeout) => {
                if baker.as_ref().is_some_and(|b| !b.thread.is_finished()) {
                    continue;
                }
                if let Some(b) = baker.take() {
                    // A bake that failed leaves its pictures out.
                    let _ = b.thread.join();
                }
                match waiting.take() {
                    Some(Waiting {
                        job,
                        unbaked: Some(u),
                    }) => {
                        baker = Baker::start(u);
                        waiting = Some(Waiting { job, unbaked: None });
                    }
                    // Whatever is missing now couldn't be baked.
                    Some(Waiting { job, unbaked: None }) => send(&job, 0, apart(build(&job)).0),
                    None => {}
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
        baking.store(waiting.is_some(), Ordering::Relaxed);
    }
    if let Some(b) = baker {
        b.stop.store(true, Ordering::Relaxed);
    }
}

fn apart(built: Built) -> (operandi_core::Result<Snapshot>, Option<Unbaked>) {
    match built {
        Ok((snapshot, unbaked)) => (Ok(snapshot), unbaked),
        Err(e) => (Err(e), None),
    }
}
