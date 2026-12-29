//! API 4 viewport tool handoff. Workers supply replies asynchronously and
//! the document adapter owns their edit plans (UIC-161, UIC-224–227).
#![allow(dead_code)] // The runtime entry point joins lanes B and C.

pub(crate) mod draw;
mod pick;
#[cfg(test)]
mod tests;

use crate::Pos2;
use draw::KitDraw;
use operandi_core::{
    Selection,
    kit_tool::{FaceFilter, ToolDescription},
};
use operandi_kit_api::{
    fixture::{ChannelEdit, Reply, Request, Response, Target},
    identity::{
        HandleId, KitGeneration, RequestStamp, Sequence, SnapshotBasis, ToolSession, ViewInstance,
    },
    interaction::{Button, Input, Modifiers, Pick},
};
pub(crate) use pick::{ViewSample, source_of};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

/// The brief's final-release deadline includes time queued behind a motion.
const RELEASE_DEADLINE: Duration = Duration::from_millis(250);
const PREVIEW_FRAMES: u64 = 2;
/// One waiting batch of ordered inputs. Motion replaces the last motion.
const MAX_WAITING: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ToolScope {
    pub generation: KitGeneration,
    pub basis: SnapshotBasis,
}

pub(crate) struct ToolInput {
    pub request: Request,
    /// Resolved by the host at press time. A reply's claimed pick carries
    /// no authority to edit a source element.
    pub pick: Option<Pick>,
    release_by: Option<Instant>,
}

/// Pass the proposal and its trusted input to the document adapter together.
#[derive(Debug, PartialEq)]
pub(crate) struct ProposedEdit {
    pub request: Request,
    pub pick: Option<Pick>,
    pub edit: ChannelEdit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ToolError {
    Unavailable,
    Stale,
    InvalidInput,
    QueueFull,
    Expired,
    InvalidReply,
}

pub(crate) struct KitTool {
    scope: ToolScope,
    session: ToolSession,
    view: ViewInstance,
    description: ToolDescription,
    sequence: Option<Sequence>,
    capture: Option<(Button, Option<HandleId>)>,
    queue: VecDeque<ToolInput>,
    in_flight: Option<ToolInput>,
    draw: KitDraw,
    waiting_since: Option<u64>,
    ended: bool,
}

impl KitTool {
    /// The host acquires the exclusive modeling task before opening this.
    pub(crate) fn open(
        scope: ToolScope,
        session: ToolSession,
        view: ViewInstance,
        description: ToolDescription,
        selection: &Selection,
    ) -> Result<Self, ToolError> {
        if !description.accepts(selection) {
            return Err(ToolError::Unavailable);
        }
        Ok(Self {
            scope,
            session,
            view,
            description,
            sequence: None,
            capture: None,
            queue: VecDeque::new(),
            in_flight: None,
            draw: KitDraw::default(),
            waiting_since: None,
            ended: false,
        })
    }

    /// UIC-77. The viewport has already given navigation priority and
    /// supplies pointer input using the camera and rect from this event.
    pub(crate) fn press(
        &mut self,
        clock: InputClock,
        sample: &ViewSample<'_>,
        point: Pos2,
        button: Button,
        modifiers: Modifiers,
    ) -> Result<(), ToolError> {
        self.check(clock.scope, clock.now)?;
        if sample.basis != self.scope.basis
            || sample.view != self.view
            || clock.view != self.view
            || self.capture.is_some()
            || !sample.rect.contains(point)
        {
            return Err(ToolError::InvalidInput);
        }
        let handle = self
            .overlay(clock.scope, clock.now, clock.frame)?
            .handle_at(sample.camera, sample.rect, point, |p, depth| {
                sample.visible(p, depth)
            });
        let pick = if handle.is_none() {
            Some(sample.pick(
                point,
                FaceFilter {
                    selectable_only: true,
                    ..FaceFilter::default()
                },
            ))
        } else {
            None
        };
        let local = sample.local(point);
        self.enqueue(
            clock,
            Input::Press {
                point: local,
                button,
            },
            modifiers,
            handle,
            pick,
        )?;
        self.capture = Some((button, handle));
        Ok(())
    }

    pub(crate) fn input(
        &mut self,
        clock: InputClock,
        input: Input,
        modifiers: Modifiers,
    ) -> Result<(), ToolError> {
        self.check(clock.scope, clock.now)?;
        if clock.view != self.view {
            return Err(ToolError::InvalidInput);
        }
        let handle = match &input {
            Input::Motion { .. } => self.capture.ok_or(ToolError::InvalidInput)?.1,
            Input::Release { button, .. }
                if self.capture.is_some_and(|capture| capture.0 == *button) =>
            {
                self.capture.and_then(|capture| capture.1)
            }
            Input::Property { .. } => None,
            Input::FocusLost | Input::CaptureLost | Input::Cancel => {
                self.cancel();
                return Ok(());
            }
            _ => return Err(ToolError::InvalidInput),
        };
        let released = matches!(input, Input::Release { .. });
        if let Input::Motion { point } | Input::Release { point, .. } = &input
            && !point.iter().all(|coordinate| coordinate.is_finite())
        {
            return Err(ToolError::InvalidInput);
        }
        self.enqueue(clock, input, modifiers, handle, None)?;
        if released {
            self.capture = None;
        }
        Ok(())
    }

    fn enqueue(
        &mut self,
        clock: InputClock,
        input: Input,
        modifiers: Modifiers,
        handle: Option<HandleId>,
        pick: Option<Pick>,
    ) -> Result<(), ToolError> {
        if self.sequence.is_some_and(|prior| prior >= clock.sequence) {
            return Err(ToolError::Stale);
        }
        let release_by =
            matches!(input, Input::Release { .. }).then(|| clock.now + RELEASE_DEADLINE);
        if matches!(input, Input::Motion { .. })
            && self
                .queue
                .back()
                .is_some_and(|tail| matches!(tail.request.input, Input::Motion { .. }))
        {
            self.queue.pop_back();
        }
        if self.queue.len() == MAX_WAITING {
            self.cancel();
            return Err(ToolError::QueueFull);
        }
        self.sequence = Some(clock.sequence);
        self.waiting_since.get_or_insert(clock.frame);
        self.queue.push_back(ToolInput {
            request: Request {
                stamp: RequestStamp {
                    generation: self.scope.generation,
                    document: self.scope.basis.document,
                    sequence: clock.sequence,
                },
                basis: self.scope.basis,
                target: Target::Tool {
                    session: self.session,
                    view: self.view,
                    handle,
                },
                modifiers,
                input,
            },
            pick,
            release_by,
        });
        Ok(())
    }

    /// The caller submits this once and polls for its reply without waiting in the view.
    pub(crate) fn next(&mut self) -> Option<&ToolInput> {
        if self.in_flight.is_some() {
            return None;
        }
        self.in_flight = self.queue.pop_front();
        self.in_flight.as_ref()
    }

    /// Validate the request scope and publish the overlay atomically.
    /// The optional edit still requires lane C's authorization and staging.
    pub(crate) fn receive(
        &mut self,
        current: ToolScope,
        now: Instant,
        frame: u64,
        response: Response,
    ) -> Result<Option<ProposedEdit>, ToolError> {
        self.check(current, now)?;
        let wanted = self.in_flight.as_ref().ok_or(ToolError::Stale)?;
        if response.stamp != wanted.request.stamp {
            return Err(ToolError::Stale);
        }
        let Reply::Tool { draw, edit, .. } = response.body else {
            self.cancel();
            return Err(ToolError::InvalidReply);
        };
        if edit
            .as_ref()
            .is_some_and(|edit| edit.basis != self.scope.basis)
        {
            self.cancel();
            return Err(ToolError::InvalidReply);
        }
        let Ok(list) = KitDraw::validate(draw, &self.description.handles) else {
            self.cancel();
            return Err(ToolError::InvalidReply);
        };
        let sent = self.in_flight.take();
        self.waiting_since = (!self.queue.is_empty()).then_some(frame);
        self.draw = list;
        Ok(edit.zip(sent).map(|(edit, input)| ProposedEdit {
            request: input.request,
            pick: input.pick,
            edit,
        }))
    }

    pub(crate) fn overlay(
        &mut self,
        current: ToolScope,
        now: Instant,
        frame: u64,
    ) -> Result<&KitDraw, ToolError> {
        self.check(current, now)?;
        if self
            .waiting_since
            .is_some_and(|since| frame.saturating_sub(since) >= PREVIEW_FRAMES)
        {
            self.draw = KitDraw::default();
        }
        Ok(&self.draw)
    }

    pub(crate) fn cancel(&mut self) {
        self.ended = true;
        self.capture = None;
        self.in_flight = None;
        self.queue.clear();
        self.draw = KitDraw::default();
        self.waiting_since = None;
    }

    fn check(&mut self, current: ToolScope, now: Instant) -> Result<(), ToolError> {
        if self.ended || current != self.scope {
            self.cancel();
            return Err(ToolError::Stale);
        }
        let expired = self
            .in_flight
            .iter()
            .chain(&self.queue)
            .any(|request| request.release_by.is_some_and(|deadline| now >= deadline));
        if expired {
            self.cancel();
            return Err(ToolError::Expired);
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub(crate) struct InputClock {
    pub scope: ToolScope,
    pub sequence: Sequence,
    pub view: ViewInstance,
    pub now: Instant,
    pub frame: u64,
}
