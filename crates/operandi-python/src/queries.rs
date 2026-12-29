//! Kit commands that only answer (`effect = "query"`, UIC-225). While one
//! runs, whatever its script asks for that would change the scene is taken
//! back at once and refused, so a query never adds an undo step.
//!
//! Each request is checked by itself, on the app's turn: the person can work
//! on between two of them, and their steps must stay.
use crate::{Host, Reply, Request, Script};
use operandi_core::Editor;
use serde::{Deserialize, Serialize};

/// A query begins.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct QueryStart {
    /// `<kit>.<command>`, for the refusal.
    pub command: String,
    /// The script is nothing but this query (typed, or from a menu).
    pub whole: bool,
}

/// The queries a script is in now, outermost first.
#[derive(Default)]
pub(crate) struct Queries {
    open: Vec<String>,
    whole: bool,
}

impl Queries {
    pub(crate) fn begin(&mut self, start: QueryStart) {
        self.whole |= start.whole;
        self.open.push(start.command);
    }

    pub(crate) fn end(&mut self) {
        self.open.pop();
    }

    /// The script adds no undo step of its own: the steps made meanwhile
    /// are the person's.
    pub(crate) fn whole(&self) -> bool {
        self.whole
    }

    /// What a command that a query runs elsewhere starts with: it may
    /// change no more than the query.
    pub(crate) fn for_inner(&self) -> Self {
        Self {
            open: self.open.last().cloned().into_iter().collect(),
            whole: !self.open.is_empty(),
        }
    }
}

/// Whether a request can change the scene. The rest only read, so they cost
/// no copy of the editor. Any line counts: it may be a kit's own command.
fn may_edit(request: &Request) -> bool {
    matches!(request, Request::Run(_)) || request.edits()
}

/// Where the undo history stands. Undo and Redo move it too.
fn place(e: &Editor) -> (u64, usize, usize) {
    let history = &e.history;
    (e.history_mark(), history.undo.len(), history.redo.len())
}

impl Script {
    /// The answer to a script's request; `None` when it comes later.
    pub(crate) fn answer_request(
        &mut self,
        host: &mut dyn Host,
        request: Request,
    ) -> Option<Reply> {
        let query = self.queries.open.last().filter(|_| may_edit(&request));
        let Some(command) = query.cloned() else {
            return self.pass_on(host, request);
        };
        let before = host.editor().clone();
        let reply = self.pass_on(host, request);
        if place(host.editor()) == place(&before) {
            return reply;
        }
        *host.editor() = before;
        Some(Reply::Failed(format!(
            "{command} is a query, so it can't change the scene"
        )))
    }

    fn pass_on(&mut self, host: &mut dyn Host, request: Request) -> Option<Reply> {
        match request {
            Request::Run(line) => self.run_line(host, &line),
            Request::Query(line) if host.is_kit_query(&line) => self.run_line(host, &line),
            other => Some(self.serve(host, other)),
        }
    }
}
