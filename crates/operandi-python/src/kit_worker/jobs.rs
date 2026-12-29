//! A kit's jobs, inside its own process: Python that runs on Operandi's turn
//! and may call it.
use crate::embed::{self, Job};
use crate::kit_wire::{self, JobCode};
use crate::{Msg, Outcome, Reply, Source};
use operandi_kit_worker::{JobSide, Outbox};
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, OnceLock};

/// Two threads: one runs the Python, the other packs what it sends, so a big
/// mesh is packed and written without Python's lock and callbacks go on.
pub(super) struct PythonJobs {
    jobs: Sender<Job>,
    /// Where the running job hears its answers.
    replies: Option<Sender<Reply>>,
    outbox: Outbox,
    thread: Arc<OnceLock<u64>>,
    running: Arc<AtomicBool>,
    stopped: Arc<AtomicBool>,
}

impl PythonJobs {
    pub(super) fn start(outbox: Outbox) -> Result<Self, String> {
        let (jobs, waiting) = mpsc::channel::<Job>();
        let thread = Arc::new(OnceLock::new());
        let running = Arc::new(AtomicBool::new(false));
        let (ident, current) = (thread.clone(), running.clone());
        std::thread::Builder::new()
            .name("operandi-kit-jobs".into())
            .spawn(move || {
                let _ = ident.set(embed::this_thread());
                for job in waiting {
                    let msgs = job.msgs.clone();
                    let outcome = embed::run(job);
                    current.store(false, Ordering::SeqCst);
                    let _ = msgs.send(Msg::Done(outcome));
                }
            })
            .map_err(|e| format!("Couldn't start the kit's job thread: {e}"))?;
        Ok(Self {
            jobs,
            replies: None,
            outbox,
            thread,
            running,
            stopped: Arc::default(),
        })
    }

    fn try_run(&mut self, job: &[u8]) -> Result<(), String> {
        let JobCode { code, name } =
            kit_wire::decode(job).map_err(|e| format!("Unreadable kit job: {e}"))?;
        let (msgs, sent) = mpsc::channel();
        let (replies, answers) = mpsc::channel();
        let outbox = self.outbox.clone();
        std::thread::Builder::new()
            .name("operandi-kit-calls".into())
            .spawn(move || {
                // Operandi closed the pipe: this process is about to end.
                let _ = forward(&sent, &outbox);
            })
            .map_err(|e| format!("Couldn't start the kit's job: {e}"))?;
        self.replies = Some(replies);
        self.running.store(true, Ordering::SeqCst);
        let job = Job {
            source: Source::file_text(code, name),
            msgs,
            replies: answers,
            stopped: self.stopped.clone(),
        };
        self.stopped.store(false, Ordering::SeqCst);
        self.jobs
            .send(job)
            .map_err(|_| "The kit's Python stopped".into())
    }
}

impl JobSide for PythonJobs {
    fn run(&mut self, job: Vec<u8>) {
        if let Err(e) = self.try_run(&job) {
            let _ = self.outbox.job_done(Some(&e), false);
        }
    }

    fn answer(&mut self, answer: Vec<u8>) {
        if let Some(replies) = &self.replies {
            let _ = replies.send(kit_wire::reply(&answer));
        }
    }

    fn cancel(&mut self) {
        // A job that ended by itself is no longer there to stop; `embed::run`
        // clears a Stop that arrives between two.
        if self.running.load(Ordering::SeqCst) {
            self.stopped.store(true, Ordering::SeqCst);
            if let Some(ident) = self.thread.get() {
                embed::interrupt_thread(*ident);
            }
        }
    }
}

fn forward(sent: &Receiver<Msg>, outbox: &Outbox) -> io::Result<()> {
    for msg in sent {
        match msg {
            Msg::Request(request) => {
                outbox.call(&kit_wire::encode(&request).map_err(io::Error::other)?)?;
            }
            Msg::Print(p) => outbox.print(&p.text, p.error)?,
            Msg::Answer(json) => outbox.job_answer(&json)?,
            Msg::Refuse(_) => {}
            Msg::Done(Outcome {
                ok,
                error,
                canceled,
                ..
            }) => {
                let error = error.unwrap_or_else(|| "The job failed".into());
                return outbox.job_done((!ok).then_some(error.as_str()), canceled.is_some());
            }
        }
    }
    Ok(())
}
