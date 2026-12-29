//! The kit's side of the pipe, inside its own process.
use crate::protocol::{self, Abilities, Message, Post, ToKit};
use operandi_kit_api::fixture::{Reply, Request, Response, Target};
use std::io::{self, Read, Write};
use std::sync::{Arc, Mutex, PoisonError};

/// Where the kit's threads write to Operandi: the callback loop, the running
/// job and the kit's own threads share it, one whole message at a time.
#[derive(Clone)]
pub struct Outbox(Arc<Mutex<Box<dyn Write + Send>>>);

impl Outbox {
    fn new(output: impl Write + Send + 'static) -> Self {
        Self(Arc::new(Mutex::new(Box::new(output))))
    }

    fn send(&self, message: &Message, packet: &[u8]) -> io::Result<()> {
        let mut output = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        protocol::write(&mut *output, message, packet)
    }

    /// The running job's call into Operandi. Its answer comes to
    /// [`JobSide::answer`].
    pub fn call(&self, request: &[u8]) -> io::Result<()> {
        self.send(&Message::Call, request)
    }

    pub fn print(&self, text: &str, error: bool) -> io::Result<()> {
        self.send(&Message::Print { error }, text.as_bytes())
    }

    pub fn post(&self, post: Post) -> io::Result<()> {
        self.send(&Message::Post(post), &[])
    }

    /// What the running job answers.
    pub fn job_answer(&self, answer: &str) -> io::Result<()> {
        self.send(&Message::JobAnswer, answer.as_bytes())
    }

    /// The running job ended, with the error that ended it. `canceled`: it
    /// wants what it did undone.
    pub fn job_done(&self, error: Option<&str>, canceled: bool) -> io::Result<()> {
        let message = Message::JobDone {
            ok: error.is_none(),
            canceled,
        };
        self.send(&message, error.unwrap_or_default().as_bytes())
    }
}

/// Runs a kit's jobs, away from the callback loop.
pub trait JobSide {
    /// Start a job. Operandi sends the next one after [`Outbox::job_done`].
    fn run(&mut self, job: Vec<u8>);
    /// The answer to the job's last call.
    fn answer(&mut self, answer: Vec<u8>);
    fn cancel(&mut self);
}

pub type Callback = Box<dyn FnMut(Request, Vec<u8>) -> Result<(Reply, Vec<u8>), String>>;

/// What a loaded kit offers.
pub struct Loaded {
    pub callback: Callback,
    pub jobs: Option<Box<dyn JobSide>>,
    pub start: bool,
    pub stop: bool,
}

/// Serve callbacks sequentially. Initialise the runtime before advertising readiness.
pub fn serve<F>(
    input: impl Read,
    output: impl Write + Send + 'static,
    initialize: impl FnOnce() -> Result<F, String>,
) -> io::Result<()>
where
    F: FnMut(Request) -> Result<Reply, String> + 'static,
{
    serve_bulk(input, output, || {
        let mut callback = initialize()?;
        Ok(move |request, bytes: Vec<u8>| {
            if !bytes.is_empty() {
                return Err("This callback does not accept bulk input".into());
            }
            callback(request).map(|reply| (reply, Vec::new()))
        })
    })
}

/// Each callback receives one owned packet and may return another. The packet
/// layout is declared by the callback and validated by its owning adapter.
pub fn serve_bulk<F>(
    input: impl Read,
    output: impl Write + Send + 'static,
    initialize: impl FnOnce() -> Result<F, String>,
) -> io::Result<()>
where
    F: FnMut(Request, Vec<u8>) -> Result<(Reply, Vec<u8>), String> + 'static,
{
    serve_kit(input, output, |_| {
        Ok(Loaded {
            callback: Box::new(initialize()?),
            jobs: None,
            start: false,
            stop: false,
        })
    })
}

/// Serve a kit's callbacks on this thread and pass its jobs on.
pub fn serve_kit(
    mut input: impl Read,
    output: impl Write + Send + 'static,
    initialize: impl FnOnce(&Outbox) -> Result<Loaded, String>,
) -> io::Result<()> {
    let outbox = Outbox::new(output);
    let Loaded {
        mut callback,
        mut jobs,
        start,
        stop,
    } = match initialize(&outbox) {
        Ok(loaded) => loaded,
        Err(reason) => return outbox.send(&Message::Failed(reason), &[]),
    };
    let abilities = Abilities {
        jobs: jobs.is_some(),
        start,
        stop,
    };
    outbox.send(&Message::Ready(abilities), &[])?;
    while let Some((message, packet)) = protocol::read::<ToKit>(&mut input)? {
        match (message, &mut jobs) {
            (ToKit::Callback(request), _) => reply(&outbox, &mut callback, *request, packet)?,
            (ToKit::Job, Some(jobs)) => jobs.run(packet),
            (ToKit::Answer, Some(jobs)) => jobs.answer(packet),
            (ToKit::Cancel, Some(jobs)) => jobs.cancel(),
            (ToKit::Job, None) => outbox.job_done(Some("This kit has no Python to run"), false)?,
            (ToKit::Answer | ToKit::Cancel, None) => {}
        }
    }
    Ok(())
}

fn reply(
    outbox: &Outbox,
    callback: &mut Callback,
    request: Request,
    input: Vec<u8>,
) -> io::Result<()> {
    let stamp = request.stamp;
    let target = request.target.clone();
    match callback(request, input) {
        Ok((body, packet)) if crate::worker::fits(&target, packet.len()) => {
            outbox.send(&Message::Reply(Box::new(Response { stamp, body })), &packet)
        }
        Ok(_) => outbox.send(&Message::Failed("Kit bulk reply is too large".into()), &[]),
        // A tool or step that can't work with these values says so and
        // stays on for the next ones.
        Err(reason) if crate::worker::carries_mesh(&target) => {
            outbox.send(&Message::Refused(reason), &[])
        }
        Err(reason) => outbox.send(&Message::Failed(reason), &[]),
    }
}

/// A built-in callback for Lane A's transport fixture.
pub fn echo(request: Request) -> Result<Reply, String> {
    if !matches!(request.target, Target::Echo) {
        return Err("The echo fixture only accepts echo requests".into());
    }
    Ok(Reply::Echo { value: request })
}
