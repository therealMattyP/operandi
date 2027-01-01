//! A worker kit's jobs: the Python it runs on the app's turn and that may
//! call Operandi (its start and stop, posted work, timers). They wait in the
//! same queue as the jobs of kits in this process and run one at a time like
//! any script, but in the kit's own process.
use crate::Result;
use crate::workers::{Activation, State, Workers};
use operandi_kit_worker::{Jobs, Notice, Worker};
use operandi_python::kit_jobs::{self, KitJob};
use operandi_python::{Script, Source};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long a kit that was turned off may take to run its `stop()`.
const LEAVE_LIMIT: Duration = Duration::from_secs(10);

/// A kit that was turned off, kept until its `stop()` has run. Nothing else
/// of it is on any more.
pub(crate) struct Leaving {
    kit: String,
    name: String,
    /// Dropping it ends the process.
    _worker: Arc<Mutex<Worker>>,
    jobs: Jobs,
    since: Instant,
    stopping: bool,
}

/// What a kit sent outside a job: work for the queue, text for the console.
pub(crate) fn receive(kit: &str, notices: Vec<Notice>) {
    for notice in notices {
        match notice {
            Notice::Post(post) => {
                kit_jobs::push(kit_jobs::posted_job(kit, &post.label, post.timer));
            }
            Notice::Print { text, error } => kit_jobs::print(&text, error),
        }
    }
}

impl Workers {
    /// Take kit `id` out. Its process ends at once, or after its `stop()`.
    pub(crate) fn retire(&mut self, id: &str) -> Option<Activation> {
        let mut activation = self.kits.remove(id)?;
        kit_jobs::forget(id);
        let state = std::mem::replace(&mut activation.state, State::Failed(String::new()));
        if let State::Running(running) = state
            && running.abilities.stop
        {
            self.leaving.push(Leaving {
                kit: id.to_owned(),
                name: activation.name.clone(),
                _worker: running.worker(),
                jobs: running.jobs(),
                since: Instant::now(),
                stopping: false,
            });
            kit_jobs::wake();
        }
        Some(activation)
    }

    /// The jobs of kit `id`'s process, or why it can't run one now.
    pub fn jobs(&self, id: &str) -> Result<Jobs> {
        let Some(kit) = self.kits.get(id) else {
            return Err(format!("Kit {id} is off"));
        };
        let name = &kit.name;
        match &kit.state {
            State::Running(running) => Ok(running.jobs()),
            State::Checking(_) | State::Loading(_) | State::Starting(_) | State::Probing(_) => {
                Err(format!("{name} is still starting"))
            }
            State::NoWorker | State::Failed(_) => {
                Err(format!("{name} stopped: choose Reload in System > Kits…"))
            }
        }
    }

    /// Whether every kit that was turned off has gone.
    pub fn all_left(&self) -> bool {
        self.leaving.is_empty()
    }

    /// Lets go of the kits that have stopped, or take too long.
    pub(crate) fn poll_leaving(&mut self) {
        self.leaving.retain(|kit| {
            let done = kit.stopping && !kit.jobs.running();
            !done && kit.since.elapsed() < LEAVE_LIMIT
        });
    }

    /// Starts the next kit job: a kit that is going first, then the oldest in
    /// the queue. `None` too while another script keeps Python busy.
    pub fn start_next_job(&mut self) -> Option<(KitJob, Result<Script>)> {
        if let Some(kit) = self.leaving.iter_mut().find(|kit| !kit.stopping) {
            kit.stopping = true;
            let job = kit_jobs::stop_job(&kit.kit, &kit.name);
            let started = Script::start_in(&kit.jobs, source(&job));
            return Some((job, started));
        }
        loop {
            let job = kit_jobs::next()?;
            let started = match self.kits.get(&job.kit).map(|kit| &kit.state) {
                None => Script::start(source(&job)),
                Some(State::Running(running)) => Script::start_in(&running.jobs(), source(&job)),
                // Its program stopped after it asked; the Kit Manager says why.
                Some(_) => continue,
            };
            // This process's Python is at something else: the job waits. A
            // live picture's or a frame's, thrown away, would never end.
            if matches!(&started, Err(e) if e == operandi_python::BUSY) {
                kit_jobs::put_back(job);
                return None;
            }
            return Some((job, started));
        }
    }
}

pub fn source(job: &KitJob) -> Source {
    let mut source = Source::kit(job.code.clone(), &job.kit, job.label.clone());
    source.reads_only = job.changes;
    source
}
