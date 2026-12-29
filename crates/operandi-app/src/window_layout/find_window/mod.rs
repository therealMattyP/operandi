//! Find (Cmd+F, Ctrl+F on Windows and Linux; the maintainer, 2026-12-25):
//! one search at the pointer for commands, scene items and everything in the
//! Shader Tree.
//!
//! - The sections always come in the same order: Commands (what fits the
//!   selection mode), Convert To (the other component modes' commands, run
//!   on the converted selection), Scene, Sets, Parts and Maps, Shader Tree,
//!   the panels, layouts and files, and last the commands that need another
//!   mode, greyed with the reason.
//! - It opens at the pointer (UIC-181) and stays until something is picked,
//!   Esc, the key again or a click outside. Force Roll-Off (UIC-62) leaves
//!   it alone: the pointer drifting off must not lose what was typed (the
//!   maintainer, 2026-12-25).
//! - Picking an item or a Shader Tree row does what a click on it in its
//!   list does, and shows it there: closed groups open, and the panel comes
//!   to the front of its tabs.
//!
//! `catalog.rs` lists the commands and `lists.rs` what kits add, the falloffs
//! and the panels, layouts and files; `search.rs` ranks and finds,
//! `results.rs` makes the sections, `run.rs` carries out a pick and
//! `ui.rs` draws.
mod catalog;
mod lists;
mod results;
mod run;
mod search;
#[cfg(test)]
mod tests;
mod ui;

use crate::command_handlers::{Commands, on};
use crate::*;
use catalog::CommandRow;
use results::Results;
use search::SceneIndex;
pub(crate) use ui::WIDTH;

/// The command and its Input Map action.
pub(crate) const ACTION: &str = "Find";

/// The tabs under the search field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Scope {
    #[default]
    All,
    Commands,
    Scene,
    ShaderTree,
}

impl Scope {
    const ALL: [Scope; 4] = [Scope::All, Scope::Commands, Scope::Scene, Scope::ShaderTree];

    fn label(self) -> &'static str {
        match self {
            Scope::All => "All",
            Scope::Commands => "Commands",
            Scope::Scene => "Scene",
            Scope::ShaderTree => "Shader Tree",
        }
    }

    /// The tab `step` places on, round the end.
    fn next(self, back: bool) -> Scope {
        let at = Self::ALL.iter().position(|s| *s == self).unwrap_or(0);
        Self::ALL[(at + if back { Self::ALL.len() - 1 } else { 1 }) % Self::ALL.len()]
    }
}

/// Find's state between frames.
#[derive(Default)]
pub(crate) struct Find {
    open: Option<Box<Open>>,
    /// The commands picked in Find, newest first (their lines).
    recent: Vec<String>,
    /// A command's borrowed selection, until its dialog or tool is done.
    borrowed: Option<operandi_core::borrowed_selection::BorrowedSelection>,
}

/// The open window.
struct Open {
    /// Its top left corner; placed by the pointer when it first draws.
    at: Option<Pos2>,
    text: String,
    scope: Scope,
    /// The highlighted row, counted over the rows that can be picked.
    marked: usize,
    /// Bring the highlighted row into view on the next frame.
    follow: bool,
    commands: Vec<CommandRow>,
    index: SceneIndex,
    results: Results,
    /// What `results` were made from.
    made_from: Option<results::Basis>,
}

impl Operandi {
    /// Opens Find at the pointer, or closes it.
    pub(crate) fn toggle_find(&mut self) {
        if self.panel_popovers.find.open.take().is_some() {
            return;
        }
        // UIC-181: one unpinned popover at a time.
        if self
            .panel_popovers
            .active
            .as_ref()
            .is_some_and(|p| !p.pinned)
        {
            self.panel_popovers.active = None;
        }
        self.panel_popovers.find.open = Some(Box::new(Open {
            at: None,
            text: String::new(),
            scope: Scope::All,
            marked: 0,
            follow: false,
            commands: self.find_commands(),
            index: SceneIndex::default(),
            results: Results::default(),
            made_from: None,
        }));
    }

    pub(crate) fn find_is_open(&self) -> bool {
        self.panel_popovers.find.open.is_some()
    }

    /// Opens Find at `at` instead of the pointer, or moves it there.
    pub(crate) fn show_find_at(&mut self, at: Pos2) {
        if self.panel_popovers.find.open.is_none() {
            self.toggle_find();
        }
        if let Some(open) = &mut self.panel_popovers.find.open {
            open.at = Some(at);
        }
    }
}

pub(crate) fn register(r: &mut Commands) {
    on(r, &["find"], |a, _| a.toggle_find());
}
