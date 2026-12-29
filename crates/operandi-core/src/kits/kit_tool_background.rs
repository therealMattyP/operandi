//! Works out a kit tool's previews away from the window's thread.
//!
//! One evaluation runs at a time. When it is done its result is shown, and
//! if the values moved on meanwhile, the newest ones go next: a slow kit
//! lags behind a drag, but the window never waits for it and the last
//! values always win. An event tool gets its events the same way, one after
//! the other (`editor/kit_event_tool.rs`).
use super::kit_tool_events::{EventCall, Heard};
use super::kit_tools::{Binding, Call, KitTool, Made};
use crate::{Command, Editor, Parameters, Result, Tool};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// The evaluation the kit works on now.
#[derive(Default)]
pub struct Background {
    running: Option<Running>,
    /// The kit whose results are kept for the live tool.
    using: Option<Arc<Binding>>,
}

struct Running {
    tool: KitTool,
    binding: Arc<Binding>,
    results: Receiver<Done>,
}

enum Work {
    /// The meshes of a preview, and the values it is for.
    Meshes(Vec<Call>, Box<Parameters>),
    /// The event with this number.
    Event(u64, Box<EventCall>),
}

enum Done {
    Meshes(Vec<(Call, Result<Made>)>, Box<Parameters>),
    Event(u64, Result<Heard>),
}

impl Work {
    fn run(self, kit: &Binding) -> Done {
        match self {
            Self::Meshes(calls, params) => {
                let made = calls.into_iter().map(|call| {
                    let made = kit.evaluate(&call);
                    (call, made)
                });
                Done::Meshes(made.collect(), params)
            }
            Self::Event(id, call) => Done::Event(id, kit.hear(&call)),
        }
    }
}

/// What [`Background::poll`] did.
#[derive(Clone, Debug, PartialEq)]
pub enum Progress {
    /// No kit owes a result.
    Idle,
    /// The kit is at work; `wake` is called when it is done.
    Working,
    /// The scene shows a new result.
    Shown,
    /// The kit couldn't make a mesh for these values.
    Failed(String),
}

impl Background {
    pub fn new() -> Self {
        Self::default()
    }

    /// Shows a result that arrived and starts on what `editor` waits for.
    /// Call it once a frame; it never waits. `wake` runs on another thread.
    pub fn poll(&mut self, editor: &mut Editor, wake: impl FnOnce() + Send + 'static) -> Progress {
        let shown = self.show(editor);
        self.start(editor, wake);
        self.tidy(editor);
        match shown {
            Some(Ok(())) => Progress::Shown,
            Some(Err(e)) => Progress::Failed(e),
            None if self.running.is_some() => Progress::Working,
            None => Progress::Idle,
        }
    }

    fn show(&mut self, editor: &mut Editor) -> Option<Result<()>> {
        let done = match self.running.as_ref()?.results.try_recv() {
            Ok(done) => done,
            Err(TryRecvError::Empty) => return None,
            // The thread panicked. The values are tried again by a drag.
            Err(TryRecvError::Disconnected) => {
                self.running = None;
                return Some(Err("The kit's tool stopped working".into()));
            }
        };
        let ran = self.running.take()?;
        let live = editor.session.live.as_ref()?;
        if live.tool != Tool::Kit(ran.tool) {
            return None;
        }
        match done {
            Done::Meshes(..) if live.kit_waiting.is_empty() => None,
            Done::Meshes(results, params) => {
                Some(editor.show_kit_result(&ran.binding, results, *params))
            }
            Done::Event(id, heard) => match editor.kit_event_answered(id, heard) {
                Ok(true) => Some(Ok(())),
                // Undo or Apply waited for it already.
                Ok(false) => None,
                Err(e) => Some(Err(e)),
            },
        }
    }

    /// Once the tool is gone nothing needs its meshes, which may be big.
    fn tidy(&mut self, editor: &Editor) {
        let now = match editor.session.live.as_ref().map(|live| live.tool) {
            Some(Tool::Kit(tool)) => tool.binding().ok(),
            _ => None,
        };
        let same = match (&self.using, &now) {
            (Some(before), Some(now)) => Arc::ptr_eq(before, now),
            (None, None) => true,
            _ => false,
        };
        if same || self.running.is_some() {
            return;
        }
        if let Some(before) = std::mem::replace(&mut self.using, now) {
            before.forget();
        }
    }

    fn start(&mut self, editor: &mut Editor, wake: impl FnOnce() + Send + 'static) {
        if self.running.is_some() {
            return;
        }
        let Some(live) = editor.session.live.as_ref() else {
            return;
        };
        let Tool::Kit(tool) = live.tool else { return };
        let Ok(binding) = tool.binding() else { return };
        let work = if live.kit_waiting.is_empty() {
            match editor.send_kit_event() {
                Some((id, call)) => Work::Event(id, Box::new(call)),
                None => return,
            }
        } else {
            Work::Meshes(live.kit_waiting.clone(), Box::new(live.params.clone()))
        };
        let (send, results) = channel();
        let worker = binding.clone();
        std::thread::spawn(move || {
            // Nobody listens any more once the window is gone.
            let _ = send.send(work.run(&worker));
            wake();
        });
        self.running = Some(Running {
            tool,
            binding,
            results,
        });
    }
}

impl Editor {
    /// Shows the result for `made_for`, then goes back to the values the
    /// tool has now. Part of the edit that asked for it, so not a step of
    /// its own in the tool's undo.
    fn show_kit_result(
        &mut self,
        binding: &Binding,
        results: Vec<(Call, Result<Made>)>,
        made_for: Parameters,
    ) -> Result<()> {
        let live = self.session.live.as_ref().ok_or("No active tool")?;
        let newest = live.params.clone();
        for (call, made) in results {
            binding.remember(call, made);
        }
        let tweaks = std::mem::take(&mut self.session.tweaks);
        let shown = self.dispatch(Command::Preview(made_for.clone()));
        let after = if newest == made_for {
            Ok(())
        } else {
            self.dispatch(Command::Preview(newest.clone()))
        };
        self.session.tweaks = tweaks;
        if let Some(live) = self.session.live.as_mut() {
            live.params = newest;
            if shown.is_err() || after.is_err() {
                // Nothing more to wait for with values the kit refused.
                live.kit_waiting
                    .retain(|call| binding.remembered(call).is_none());
            }
        }
        shown.and(after)
    }
}
