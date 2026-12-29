use crate::jobs::{Jobs, Notice, Routed};
use crate::pages::{PageRange, PageRead, Pages};
use crate::protocol::{self, Abilities, Message, ToKit};
use operandi_kit_api::fixture::{EvaluationKind, Reply, Request, Response, Target};
use operandi_kit_api::identity::{KitGeneration, RequestStamp, Sequence, SnapshotBasis};
use std::fmt;
use std::io;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

static GENERATION: AtomicU64 = AtomicU64::new(1);

#[derive(Debug)]
pub enum WorkerError {
    Io(io::Error),
    Timeout,
    Disconnected,
    Protocol(&'static str),
    Callback(String),
    Busy,
    BulkQuota,
    Stale,
}

impl fmt::Display for WorkerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "{error}"),
            Self::Timeout => f.write_str("Worker timed out"),
            Self::Disconnected => f.write_str("Worker closed its connection"),
            Self::Protocol(error) => f.write_str(error),
            Self::Callback(error) => write!(f, "{error}"),
            Self::BulkQuota => f.write_str("Worker transfer exceeds its bulk quota"),
            Self::Busy => f.write_str("Worker already has an operation in flight"),
            Self::Stale => f.write_str("Request is stale or belongs to another document or worker"),
        }
    }
}

impl std::error::Error for WorkerError {}

#[derive(Debug)]
pub enum Event {
    Ready,
    Reply(Box<Response>),
    BulkReply(Box<Response>, PageRange),
    /// The kit's function said no to the call, and why. The kit runs on.
    Refused(String),
}

struct InFlight {
    request: Request,
    timeout: Duration,
    deadline: Instant,
}

pub(crate) struct Packet {
    pub(crate) message: ToKit,
    pub(crate) payload: Payload,
}

pub(crate) enum Payload {
    Bytes(Vec<u8>),
    Page(PageRead),
    /// Made on the thread that writes it.
    Later(Box<dyn FnOnce() -> Vec<u8> + Send>),
}

type ResponsePacket = (Message, Option<Arc<[u8]>>);
type Incoming = (Instant, Result<Option<ResponsePacket>, io::Error>);

/// Bounds all retained transfers within a single enabled generation.
const RETAINED_BYTES: usize = 2 * protocol::MAX_BULK_BYTES;
/// A callback reply, a failure and the end of the pipe can wait together.
const MAX_INCOMING: usize = 4;
/// A kit that prints or posts faster than the host looks loses the rest.
const MAX_NOTICES: usize = 10_000;

/// One process, one callback in flight and one running job ([`Jobs`]). Poll
/// on the host's event loop; pipe reads, writes and process reaping happen on
/// background threads.
pub struct Worker {
    child: Option<Child>,
    resources: Option<Box<dyn Send>>,
    outgoing: Sender<Packet>,
    incoming: Receiver<Incoming>,
    jobs: Jobs,
    notices: Receiver<Notice>,
    abilities: Abilities,
    generation: KitGeneration,
    last_sequence: Option<Sequence>,
    starting: Option<Instant>,
    pending: Option<InFlight>,
    pages: Pages,
}

impl Worker {
    pub fn spawn(command: &mut Command, startup_timeout: Duration) -> Result<Self, WorkerError> {
        Self::spawn_waking(command, startup_timeout, || {})
    }

    /// [`Self::spawn`], calling `wake` when a notice waits
    /// ([`Self::take_notices`]). It runs on the thread that reads the pipe.
    pub fn spawn_waking(
        command: &mut Command,
        startup_timeout: Duration,
        wake: impl Fn() + Send + 'static,
    ) -> Result<Self, WorkerError> {
        let deadline = deadline(startup_timeout)?;
        let generation = GENERATION
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .map(KitGeneration)
            .map_err(|_| WorkerError::Protocol("Worker generations exhausted"))?;
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(WorkerError::Io)?;
        let mut input = child.stdin.take().expect("piped worker input");
        let output = child.stdout.take().expect("piped worker output");
        let (outgoing, outgoing_rx) = mpsc::channel::<Packet>();
        let (incoming_tx, incoming) = mpsc::sync_channel(MAX_INCOMING);
        let (notices_tx, notices) = mpsc::sync_channel(MAX_NOTICES);
        let jobs = Jobs::new(outgoing.clone());
        let worker = Self {
            child: Some(child),
            resources: None,
            outgoing,
            incoming,
            jobs: jobs.clone(),
            notices,
            abilities: Abilities::default(),
            generation,
            last_sequence: None,
            starting: Some(deadline),
            pending: None,
            pages: Pages::new(generation, RETAINED_BYTES),
        };
        thread::Builder::new()
            .name("kit worker input".into())
            .spawn(move || {
                while let Ok(packet) = outgoing_rx.recv() {
                    let written = match packet.payload {
                        Payload::Bytes(bytes) => {
                            protocol::write(&mut input, &packet.message, &bytes)
                        }
                        Payload::Page(page) => {
                            protocol::write(&mut input, &packet.message, page.as_ref())
                        }
                        Payload::Later(encode) => {
                            protocol::write(&mut input, &packet.message, &encode())
                        }
                    };
                    if written.is_err() {
                        break;
                    }
                }
            })
            .map_err(WorkerError::Io)?;
        thread::Builder::new()
            .name("kit worker output".into())
            .spawn(move || read_worker(output, &incoming_tx, &jobs, &notices_tx, &wake))
            .map_err(WorkerError::Io)?;
        Ok(worker)
    }

    pub fn generation(&self) -> KitGeneration {
        self.generation
    }

    pub fn pages(&mut self) -> &mut Pages {
        &mut self.pages
    }

    /// What the kit can do; known once it is ready.
    pub fn abilities(&self) -> Abilities {
        self.abilities
    }

    /// Starts and follows the kit's jobs, without this worker's poll.
    pub fn jobs(&self) -> Jobs {
        self.jobs.clone()
    }

    /// What the kit sent outside a job since the last call.
    pub fn take_notices(&mut self) -> Vec<Notice> {
        self.notices.try_iter().collect()
    }

    pub fn submit(&mut self, request: Request, timeout: Duration) -> Result<(), WorkerError> {
        self.submit_bulk(request, None, timeout)
    }

    pub fn submit_bulk(
        &mut self,
        request: Request,
        page: Option<PageRange>,
        timeout: Duration,
    ) -> Result<(), WorkerError> {
        if self.child.is_none() {
            return Err(WorkerError::Disconnected);
        }
        if self.starting.is_some() || self.pending.is_some() {
            return Err(WorkerError::Busy);
        }
        let RequestStamp {
            generation,
            sequence,
            document,
        } = request.stamp;
        if generation != self.generation
            || document != request.basis.document
            || self.last_sequence.is_some_and(|last| sequence <= last)
        {
            return Err(WorkerError::Stale);
        }
        let deadline = deadline(timeout)?;
        let page = page
            .map(|range| self.pages.read(range).ok_or(WorkerError::Stale))
            .transpose()?;
        if page
            .as_ref()
            .is_some_and(|page| !fits(&request.target, page.as_ref().len()))
        {
            return Err(WorkerError::BulkQuota);
        }
        self.outgoing
            .send(Packet {
                message: ToKit::Callback(Box::new(request.clone())),
                payload: page.map_or(Payload::Bytes(Vec::new()), Payload::Page),
            })
            .map_err(|_| WorkerError::Disconnected)?;
        self.last_sequence = Some(sequence);
        self.pending = Some(InFlight {
            request,
            timeout,
            deadline,
        });
        Ok(())
    }

    /// Monitor an idle connection without consuming a callback owner's reply.
    pub fn poll_idle(&mut self) -> Result<(), WorkerError> {
        if self.starting.is_none() && self.pending.is_none() {
            self.poll(None)?;
        }
        Ok(())
    }

    /// Only the caller knows which snapshot is still current. Pass a current
    /// basis to accept a reply, or None when its document no longer exists.
    pub fn poll(&mut self, current: Option<SnapshotBasis>) -> Result<Option<Event>, WorkerError> {
        let result = self.poll_inner(current);
        if result.is_err() {
            self.stop();
        }
        result
    }

    fn poll_inner(&mut self, current: Option<SnapshotBasis>) -> Result<Option<Event>, WorkerError> {
        if self.child.is_none() {
            return Err(WorkerError::Disconnected);
        }
        let deadline = self.starting.or(self.pending.as_ref().map(|work| {
            // The kit's own job holds its interpreter: the callback's time
            // counts from the job's end.
            self.jobs
                .busy_until()
                .and_then(|busy| busy.checked_add(work.timeout))
                .map_or(work.deadline, |end| end.max(work.deadline))
        }));
        let (received, message) = match self.incoming.try_recv() {
            Ok(message) => message,
            Err(TryRecvError::Empty) if deadline.is_some_and(|end| Instant::now() >= end) => {
                return Err(WorkerError::Timeout);
            }
            Err(TryRecvError::Empty) => return Ok(None),
            Err(TryRecvError::Disconnected) => return Err(WorkerError::Disconnected),
        };
        if deadline.is_some_and(|end| received >= end) {
            return Err(WorkerError::Timeout);
        }
        let (message, packet) = message
            .map_err(WorkerError::Io)?
            .ok_or(WorkerError::Disconnected)?;
        match message {
            Message::Ready(abilities) if self.starting.take().is_some() => {
                self.abilities = abilities;
                Ok(Some(Event::Ready))
            }
            Message::Reply(reply) => {
                let work = self
                    .pending
                    .take()
                    .ok_or(WorkerError::Protocol("Unsolicited reply"))?;
                validate_reply(&work.request, &reply)?;
                if current != Some(work.request.basis) {
                    return Ok(None);
                }
                let Some(packet) = packet else {
                    return Ok(Some(Event::Reply(reply)));
                };
                if !fits(&work.request.target, packet.len()) {
                    return Err(WorkerError::BulkQuota);
                }
                let page = publish(&mut self.pages, &work.request.target, packet)
                    .ok_or(WorkerError::BulkQuota)?;
                Ok(Some(Event::BulkReply(reply, page)))
            }
            Message::Refused(reason) => {
                let work = self
                    .pending
                    .take()
                    .ok_or(WorkerError::Protocol("Unsolicited reply"))?;
                let current = current == Some(work.request.basis);
                Ok(current.then_some(Event::Refused(reason)))
            }
            Message::Failed(error) => Err(WorkerError::Callback(error)),
            _ => Err(WorkerError::Protocol("Unexpected worker message")),
        }
    }

    /// Hold the private runtime environment until the worker has exited.
    pub fn keep_alive(&mut self, resource: impl Send + 'static) {
        self.resources = Some(Box::new(resource));
    }

    pub fn stop(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };
        let _ = child.kill();
        // Keep the event loop free of the wait after termination.
        let resources = self.resources.take();
        thread::spawn(move || {
            let _ = child.wait();
            drop(resources);
        });
        self.pending = None;
        self.starting = None;
        self.pages.revoke();
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Whether a callback may send or answer with this many bytes. A whole mesh
/// may be as big as it is; there is never more than one on its way.
pub(crate) fn fits(target: &Target, bytes: usize) -> bool {
    bytes <= protocol::MAX_BULK_BYTES || carries_mesh(target)
}

/// Whether the packets of a request to `target` are whole meshes.
pub fn carries_mesh(target: &Target) -> bool {
    matches!(
        target,
        Target::Evaluate {
            kind: EvaluationKind::Mesh
                | EvaluationKind::ToolEvent
                | EvaluationKind::Falloff
                | EvaluationKind::Selection,
            ..
        }
    )
}

/// Puts a packet for or from `target` in the pool.
pub fn publish(pages: &mut Pages, target: &Target, packet: Arc<[u8]>) -> Option<PageRange> {
    if carries_mesh(target) {
        pages.publish_unmetered(packet)
    } else {
        pages.publish_owned(packet)
    }
}

fn deadline(timeout: Duration) -> Result<Instant, WorkerError> {
    Instant::now()
        .checked_add(timeout)
        .ok_or(WorkerError::Protocol("Invalid worker deadline"))
}

fn validate_reply(request: &Request, reply: &Response) -> Result<(), WorkerError> {
    if reply.stamp != request.stamp {
        return Err(WorkerError::Protocol("Reply stamp does not match request"));
    }
    let correct = match (&request.target, &reply.body) {
        (Target::Evaluate { kind, .. }, Reply::Evaluated { basis, .. }) => {
            *kind != EvaluationKind::ItemDraw
                && *basis == request.basis
                && matches!(
                    request.input,
                    operandi_kit_api::interaction::Input::Evaluate { .. }
                )
        }
        (
            Target::Evaluate {
                kind: EvaluationKind::ItemDraw,
                ..
            },
            Reply::Drawn { basis, .. },
        ) => {
            *basis == request.basis
                && matches!(
                    request.input,
                    operandi_kit_api::interaction::Input::Evaluate { .. }
                )
        }
        (Target::Echo, Reply::Echo { value }) => value == request,
        (Target::Observe, Reply::Observed) => matches!(
            request.input,
            operandi_kit_api::interaction::Input::Events { .. }
        ),
        (Target::Tool { .. }, Reply::Tool { edit, .. })
        | (Target::Widget { .. }, Reply::Widget { edit, .. }) => {
            edit.as_ref().is_none_or(|edit| edit.basis == request.basis)
        }
        _ => false,
    };
    if !correct {
        return Err(WorkerError::Protocol(
            "Reply does not match callback or snapshot",
        ));
    }
    Ok(())
}

/// Reads the pipe to its end: the job's messages go to the job, notices wait
/// for the host, and the rest is for [`Worker::poll`].
fn read_worker(
    mut output: impl io::Read,
    incoming: &SyncSender<Incoming>,
    jobs: &Jobs,
    notices: &SyncSender<Notice>,
    wake: &dyn Fn(),
) {
    loop {
        let result = match protocol::read::<Message>(&mut output) {
            Ok(Some((message, packet))) => match jobs.route(message, packet) {
                Routed::Done => continue,
                Routed::Notice(notice) => {
                    let _ = notices.try_send(notice);
                    wake();
                    continue;
                }
                Routed::Callback(message, packet) => {
                    // `Worker::poll` knows what was asked, so it checks the size.
                    let packet = (!packet.is_empty()).then(|| Arc::from(packet));
                    Ok(Some((message, packet)))
                }
            },
            Ok(None) => Ok(None),
            Err(error) => Err(error),
        };
        let closed = !matches!(result, Ok(Some(_)));
        if incoming.send((Instant::now(), result)).is_err() || closed {
            break;
        }
    }
    jobs.close();
}
