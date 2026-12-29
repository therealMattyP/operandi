//! Bounded, nonblocking routing for several views sharing one worker.
use operandi_kit_api::fixture::{Request, Response, Target};
use operandi_kit_api::identity::{RequestStamp, Sequence};
use operandi_kit_worker::{Event, Worker, carries_mesh, pages::PageRead, publish};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

const MAX_CALLBACKS: usize = 32;
pub(crate) const CALLBACK_DEADLINE: Duration = Duration::from_millis(250);

#[derive(Clone, Default)]
pub(crate) struct CallbackHost(Arc<Mutex<Queue>>);

#[derive(Clone)]
pub struct CallbackPort(Weak<Mutex<Queue>>);

struct Call {
    request: Request,
    /// How long it may take, and when that is over.
    patience: Duration,
    expires: Instant,
    canceled: bool,
    bulk: Vec<u8>,
}

type ReplyPacket = (Response, Option<PageRead>);

#[derive(Default)]
struct Queue {
    sequence: u64,
    wire_sequence: u64,
    waiting: VecDeque<Call>,
    in_flight: Option<Call>,
    replies: VecDeque<(RequestStamp, Target, Result<ReplyPacket, String>)>,
}

impl CallbackHost {
    pub(crate) fn port(&self) -> CallbackPort {
        CallbackPort(Arc::downgrade(&self.0))
    }

    pub(crate) fn poll(&self, worker: &mut Worker) -> Result<bool, String> {
        let mut queue = self
            .0
            .lock()
            .map_err(|_| "Kit callback queue is unavailable")?;
        if let Some(call) = queue.in_flight.as_ref() {
            match worker
                .poll(Some(call.request.basis))
                .map_err(|e| e.to_string())?
            {
                Some(Event::Reply(reply)) => queue.finish(Ok((*reply, None))),
                Some(Event::Refused(reason)) => queue.finish(Err(reason)),
                Some(Event::BulkReply(reply, page)) => {
                    let bytes = worker.pages().read(page);
                    worker.pages().release(page);
                    let bytes = bytes.ok_or("Kit worker bulk reply expired")?;
                    queue.finish(Ok((*reply, Some(bytes))));
                }
                Some(_) => return Err("Unexpected kit callback response".into()),
                None => return Ok(true),
            }
        } else {
            worker.poll_idle().map_err(|e| e.to_string())?;
        }
        while let Some(mut call) = queue.waiting.pop_front() {
            let remaining = call.expires.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                if !call.canceled {
                    queue.replies.push_back((
                        call.request.stamp,
                        call.request.target,
                        Err("Kit callback expired before dispatch".into()),
                    ));
                }
                continue;
            }
            // Gesture adapters may allocate several sequences before their
            // next input is queued. Transport order gets its own monotonic stamp.
            queue.wire_sequence = queue
                .wire_sequence
                .checked_add(1)
                .ok_or("Kit transport sequence exhausted")?;
            let mut request = call.request.clone();
            request.stamp.sequence = Sequence(queue.wire_sequence);
            let page = if call.bulk.is_empty() {
                None
            } else {
                let bytes = std::mem::take(&mut call.bulk);
                let target = &call.request.target;
                let Some(page) = publish(worker.pages(), target, bytes.into()) else {
                    queue.replies.push_back((
                        call.request.stamp,
                        call.request.target,
                        Err("Kit evaluation packet exceeds the transfer quota".into()),
                    ));
                    continue;
                };
                Some(page)
            };
            let result = worker.submit_bulk(request, page, remaining);
            if let Some(page) = page {
                worker.pages().release(page);
            }
            result.map_err(|e| e.to_string())?;
            queue.in_flight = Some(call);
            return Ok(true);
        }
        Ok(!queue.replies.is_empty())
    }
}

impl Queue {
    /// The call that was out has its answer, or the kit's reason for none.
    fn finish(&mut self, answer: Result<(Response, Option<PageRead>), String>) {
        let call = self.in_flight.take().expect("polled an in-flight callback");
        if carries_mesh(&call.request.target) {
            // What waited behind it starts its own time now.
            let now = Instant::now();
            for waiting in &mut self.waiting {
                waiting.expires = waiting.expires.max(now + waiting.patience);
            }
        }
        if !call.canceled {
            let stamp = call.request.stamp;
            let answer = answer.map(|(mut reply, bytes)| {
                reply.stamp = stamp;
                (reply, bytes)
            });
            self.replies.push_back((stamp, call.request.target, answer));
        }
    }

    /// Whether a whole mesh is being worked on, which may take seconds.
    fn busy_with_mesh(&self) -> bool {
        self.in_flight
            .as_ref()
            .is_some_and(|call| carries_mesh(&call.request.target))
    }
}

impl CallbackPort {
    /// Whether the call `stamp` has had its time. One that waits for a
    /// whole mesh to finish hasn't started.
    pub(crate) fn expired(&self, stamp: RequestStamp) -> Result<bool, String> {
        self.with_queue(|queue| {
            let waiting = queue.waiting.iter().find(|c| c.request.stamp == stamp);
            if waiting.is_some() && queue.busy_with_mesh() {
                return Ok(false);
            }
            if queue.replies.iter().any(|(there, _, _)| *there == stamp) {
                return Ok(false);
            }
            let call = waiting.or_else(|| {
                let flying = queue.in_flight.as_ref();
                flying.filter(|c| c.request.stamp == stamp)
            });
            Ok(call.is_none_or(|call| Instant::now() >= call.expires))
        })
    }

    pub(crate) fn host(&self) -> Result<CallbackHost, String> {
        self.0
            .upgrade()
            .map(CallbackHost)
            .ok_or_else(|| "Kit worker is off".into())
    }

    pub fn is_active(&self) -> bool {
        self.0.strong_count() > 0
    }

    fn with_queue<T>(&self, f: impl FnOnce(&mut Queue) -> Result<T, String>) -> Result<T, String> {
        let queue = self.0.upgrade().ok_or("Kit worker is off")?;
        let mut queue = queue
            .lock()
            .map_err(|_| "Kit callback queue is unavailable")?;
        f(&mut queue)
    }

    pub fn sequence(&self) -> Result<Sequence, String> {
        self.with_queue(|queue| {
            queue.sequence = queue
                .sequence
                .checked_add(1)
                .ok_or("Kit callback sequence exhausted")?;
            Ok(Sequence(queue.sequence))
        })
    }

    pub fn send(&self, request: Request) -> Result<(), String> {
        self.enqueue(request, Vec::new(), CALLBACK_DEADLINE, true)
    }

    pub fn notify(&self, request: Request) {
        let _ = self.enqueue(request, Vec::new(), CALLBACK_DEADLINE, false);
    }

    pub(crate) fn send_bulk(
        &self,
        request: Request,
        data: Vec<u8>,
        patience: Duration,
    ) -> Result<(), String> {
        self.enqueue(request, data, patience, true)
    }

    fn enqueue(
        &self,
        request: Request,
        bulk: Vec<u8>,
        patience: Duration,
        expects_reply: bool,
    ) -> Result<(), String> {
        self.with_queue(|queue| {
            if queue.waiting.len() + queue.replies.len() + usize::from(queue.in_flight.is_some())
                >= MAX_CALLBACKS
            {
                return Err("Kit callback queue is full".into());
            }
            let queued_bytes = queue
                .waiting
                .iter()
                .filter(|call| !carries_mesh(&call.request.target))
                .map(|call| call.bulk.len())
                .sum::<usize>();
            if !carries_mesh(&request.target)
                && bulk.len() > operandi_kit_worker::MAX_PACKET_BYTES.saturating_sub(queued_bytes)
            {
                return Err("Kit callback bulk queue is full".into());
            }
            queue.waiting.push_back(Call {
                request,
                patience,
                expires: Instant::now() + patience,
                bulk,
                canceled: !expects_reply,
            });
            Ok(())
        })
    }

    pub fn reply(&self, stamp: RequestStamp) -> Result<Option<Response>, String> {
        match self.reply_packet(stamp)? {
            None => Ok(None),
            Some((reply, None)) => Ok(Some(reply)),
            Some((_, Some(_))) => Err("A kit UI callback returned an unexpected packet".into()),
        }
    }

    pub(crate) fn reply_packet(&self, stamp: RequestStamp) -> Result<Option<ReplyPacket>, String> {
        self.with_queue(|queue| {
            let result = queue
                .replies
                .iter()
                .position(|(candidate, _, _)| *candidate == stamp)
                .and_then(|index| queue.replies.remove(index));
            result.map(|(_, _, response)| response).transpose()
        })
    }

    pub(crate) fn cancel_stamp(&self, stamp: RequestStamp) {
        let _ = self.with_queue(|queue| {
            queue.waiting.retain(|call| call.request.stamp != stamp);
            queue
                .replies
                .retain(|(candidate, _, _)| *candidate != stamp);
            if let Some(call) = queue.in_flight.as_mut()
                && call.request.stamp == stamp
            {
                call.canceled = true;
            }
            Ok(())
        });
    }

    pub fn cancel(&self, target: &Target) {
        let _ = self.with_queue(|queue| {
            queue.waiting.retain(|call| &call.request.target != target);
            queue.replies.retain(|(_, pending, _)| pending != target);
            if let Some(call) = queue.in_flight.as_mut()
                && &call.request.target == target
            {
                call.canceled = true;
            }
            Ok(())
        });
    }
}
