//! The host's side of a kit's jobs: work the kit does on Operandi's turn,
//! which may call Operandi. One job runs at a time in one worker.
use crate::protocol::{Message, Post, ToKit};
use crate::worker::{Packet, Payload};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

/// What a running job sends, in order. Called on the thread that reads the
/// worker's pipe, so the receiver passes it on.
#[derive(Debug, PartialEq)]
pub enum JobEvent {
    /// A call into Operandi: answer it with [`JobPort::answer`].
    Call(Vec<u8>),
    Print {
        text: String,
        error: bool,
    },
    /// What the job answers.
    Answer(String),
    /// It ended, with the error that ended it. The last event.
    Done {
        error: Option<String>,
        /// It wants what it did undone (`operandi.Cancelled`).
        canceled: bool,
    },
}

type Sink = Box<dyn FnMut(JobEvent) + Send>;

/// What a kit sends outside any job.
#[derive(Debug, PartialEq)]
pub enum Notice {
    /// Its own thread asks for a turn.
    Post(Post),
    Print {
        text: String,
        error: bool,
    },
}

/// The refusal while another job of the same kit runs.
pub const JOB_BUSY: &str = "The kit is still busy with something else";
const CLOSED: &str = "The kit's program stopped";

#[derive(Default)]
struct State {
    running: bool,
    /// When the last job ended.
    ended: Option<Instant>,
    closed: bool,
}

/// Starts jobs in one worker. Clones share it.
#[derive(Clone)]
pub struct Jobs {
    state: Arc<Mutex<State>>,
    /// Apart from the state: the sink unpacks big meshes, and the window
    /// mustn't wait for that to ask whether a job runs.
    sink: Arc<Mutex<Option<Sink>>>,
    outgoing: Sender<Packet>,
}

/// The running job, for its answers and Stop.
pub struct JobPort(Sender<Packet>);

impl Jobs {
    pub(crate) fn new(outgoing: Sender<Packet>) -> Self {
        Self {
            state: Arc::default(),
            sink: Arc::default(),
            outgoing,
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn sink(&self) -> MutexGuard<'_, Option<Sink>> {
        self.sink.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn start(
        &self,
        job: Vec<u8>,
        sink: impl FnMut(JobEvent) + Send + 'static,
    ) -> Result<JobPort, String> {
        let mut state = self.state();
        if state.closed {
            return Err(CLOSED.into());
        }
        if state.running {
            return Err(JOB_BUSY.into());
        }
        let packet = Packet {
            message: ToKit::Job,
            payload: Payload::Bytes(job),
        };
        *self.sink() = Some(Box::new(sink));
        if self.outgoing.send(packet).is_err() {
            *self.sink() = None;
            return Err(CLOSED.into());
        }
        state.running = true;
        Ok(JobPort(self.outgoing.clone()))
    }

    pub fn running(&self) -> bool {
        self.state().running
    }

    /// Whether a job runs now, or when the last one ended. While a job runs a
    /// callback can wait for the kit's interpreter through no fault of its own.
    pub(crate) fn busy_until(&self) -> Option<Instant> {
        let state = self.state();
        if state.running {
            return Some(Instant::now());
        }
        state.ended
    }

    /// Passes a message on to the job; gives back what isn't the job's.
    pub(crate) fn route(&self, message: Message, packet: Vec<u8>) -> Routed {
        let text = |packet: Vec<u8>| String::from_utf8_lossy(&packet).into_owned();
        let event = match message {
            Message::Call => JobEvent::Call(packet),
            Message::JobAnswer => JobEvent::Answer(text(packet)),
            Message::JobDone { ok, canceled } => {
                self.finish((!ok).then(|| text(packet)), canceled);
                return Routed::Done;
            }
            Message::Print { error } => {
                let text = text(packet);
                if !self.running() {
                    return Routed::Notice(Notice::Print { text, error });
                }
                JobEvent::Print { text, error }
            }
            Message::Post(post) => return Routed::Notice(Notice::Post(post)),
            other => return Routed::Callback(other, packet),
        };
        if let Some(sink) = self.sink().as_mut() {
            sink(event);
        }
        Routed::Done
    }

    fn finish(&self, error: Option<String>, canceled: bool) {
        let sink = self.sink().take();
        // Free for the next job before the host hears of the end.
        let mut state = self.state();
        state.running = false;
        state.ended = Some(Instant::now());
        drop(state);
        if let Some(mut sink) = sink {
            sink(JobEvent::Done { error, canceled });
        }
    }

    /// The pipe closed: a running job ends here.
    pub(crate) fn close(&self) {
        self.state().closed = true;
        self.finish(Some(CLOSED.into()), false);
    }
}

pub(crate) enum Routed {
    Done,
    Notice(Notice),
    Callback(Message, Vec<u8>),
}

impl JobPort {
    /// Answers the job's last call. `encode` runs on the thread that writes to
    /// the pipe: a big mesh costs the window nothing.
    pub fn answer(&self, encode: impl FnOnce() -> Vec<u8> + Send + 'static) {
        // A worker that stopped has told the job so.
        let _ = self.0.send(Packet {
            message: ToKit::Answer,
            payload: Payload::Later(Box::new(encode)),
        });
    }

    pub fn cancel(&self) {
        let _ = self.0.send(Packet {
            message: ToKit::Cancel,
            payload: Payload::Bytes(Vec::new()),
        });
    }
}
