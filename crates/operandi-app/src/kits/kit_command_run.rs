//! Kit commands in the app (kit API 2; docs/KITS.md "Kit commands").
//!
//! When kits are read, the commands of the kits that are on go into this
//! app's run-time registry (`Registry::register_kit`), so every place that
//! looks a line up there knows them: the command line, menus, pies and
//! toolbars (a line no command has shows red, UIC-221), key maps, `help`,
//! `command.list` and scripts. Turning a kit off takes them out again at
//! once. Their lines run through `execute`, as typed lines do, so lines
//! that need the window work here. The same commands go to the editor's
//! own kit command table (`Editor::added_commands`, core's
//! `kit_commands`) for the MCP bridge and headless scripts: per app, so
//! two apps in one process (tests) never see each other's kits.
use crate::*;
use operandi_core::command_runtime::{Call, CommandState, Origin};
use operandi_core::kit_commands::{self, KitCommand};
use operandi_core::kit_folder::{FoundKit, KitState};
use operandi_python::{Script, kit_jobs};
use std::collections::BTreeSet;
use std::sync::Arc;

/// The kit commands this app has registered, and what was left out.
#[derive(Default)]
pub(crate) struct KitsLoaded {
    pub commands: Vec<Arc<KitCommand>>,
    /// The same commands as the editor's table (`Editor::added_commands`);
    /// [`Operandi::share_kit_commands`] hands it to the editor.
    pub table: operandi_core::command_exec::AddedTable,
    /// (kit id, problem) from the last read: a command another kit has.
    pub problems: Vec<(String, String)>,
    /// The dialog for a command's missing arguments (kit_command_dialog.rs).
    pub asking: Option<Box<crate::kits::kit_command_dialog::KitArgsAsk>>,
    /// Kit commands running inside each other now.
    depth: usize,
}

/// Nesting deeper than this is refused (the load's cycle check sees one
/// kit at a time; two kits' commands could still call each other).
const MAX_DEPTH: usize = 32;

impl Operandi {
    /// Puts the commands of the kits that are on in the registry (and
    /// core's table), taking out those of kits now off. Returns problems
    /// for the status line.
    pub(crate) fn load_kit_commands(
        &mut self,
        found: &[FoundKit],
        state: &KitState,
    ) -> Vec<String> {
        let load = kit_commands::load(found, state);
        let mut touched: BTreeSet<String> = found.iter().map(FoundKit::id).collect();
        touched.extend(self.kits.commands.iter().map(|c| c.kit_id.clone()));
        let mut problems = load.problems;
        let mut kept = Vec::new();
        // Building a copy of the registry only when kit commands come or go
        // keeps start-up without kit commands as it was.
        if !load.commands.is_empty() || !self.kits.commands.is_empty() {
            let registry = std::rc::Rc::make_mut(&mut self.commands);
            for id in &touched {
                registry.unregister_kit(id);
            }
            for kit in load.commands {
                let name = kit.entry.name;
                let added = registry
                    .register_kit(&kit.kit_id, kit.entry, Some(run_registered_kit))
                    .and_then(|()| registry.answer(name, kit_state));
                match added {
                    Ok(()) => kept.push(kit),
                    Err(e) => problems.push((kit.kit_id.clone(), e)),
                }
            }
        }
        self.kits.commands = kept.into_iter().map(Arc::new).collect();
        self.kits.table = kit_commands::command_table(self.kits.commands.iter().cloned());
        self.share_kit_commands();
        self.kits.problems = problems.clone();
        problems
            .into_iter()
            .map(|(id, p)| format!("Kit {id}: {p}"))
            .collect()
    }

    /// Gives the editor this app's kit commands (one shared table, so it
    /// costs nothing). Scenes replace the editor (File > New, Open), so
    /// this runs before every line and every MCP request, as
    /// `free_memory` does before every command.
    pub(crate) fn share_kit_commands(&mut self) {
        self.editor.added_commands = self.kits.table.clone();
    }

    /// The registered kit command named `name` (any case).
    pub(crate) fn kit_command_named(&self, name: &str) -> Option<Arc<KitCommand>> {
        self.kits
            .commands
            .iter()
            .find(|c| c.decl.name.eq_ignore_ascii_case(name.trim()))
            .cloned()
    }

    /// Runs `line` when it names a kit command; `false` when it doesn't.
    pub(crate) fn run_kit_line(&mut self, line: &str) -> bool {
        let commands = self.commands.clone();
        let Some((command, rest)) = commands.find_line(line) else {
            return false;
        };
        if !matches!(command.origin, Origin::Kit(_)) {
            return false;
        }
        let Some(kit) = self.kit_command_named(command.entry.name) else {
            return false;
        };
        if let Err(message) = self.run_kit_command(&kit, rest) {
            self.status = message.clone();
            self.last_failure = Some(message);
        }
        true
    }

    /// A kit command's lines, in order, through `execute`: one undo step
    /// named after the command, its lines recorded as sub-commands
    /// (UIC-227). A line that fails stops the rest and the
    /// whole command is undone; its message is the command's error. A
    /// query (`?`) runs its one line, whose answer is the status.
    fn run_kit_command(&mut self, kit: &Arc<KitCommand>, rest: &str) -> Result<()> {
        let words = command::tokens(rest)?;
        let given = kit.bind_words(&words)?;
        if self.kits.depth == 0 && self.ask_kit_args(kit, &given)? {
            return Ok(());
        }
        if kit.decl.callback.is_some() {
            return self.queue_kit_callback(kit, &given);
        }
        let lines = kit.lines(&given)?;
        if !kit.asks(&given) {
            self.allow_kit_command(kit)?;
        }
        if self.kits.depth >= MAX_DEPTH {
            return Err(format!("{}: kit commands nested too deep", kit.decl.name));
        }
        self.kits.depth += 1;
        let ran = self.run_kit_lines(kit, &given, &lines);
        self.kits.depth -= 1;
        ran
    }

    /// A command a function in the kit's own process runs: it waits for its
    /// turn like the kit's other work, so the window stays live.
    fn queue_kit_callback(&mut self, kit: &KitCommand, given: &[Option<String>]) -> Result<()> {
        self.kit_pythons.workers.jobs(&kit.kit_id)?;
        self.allow_kit_command(kit)?;
        kit_jobs::push(operandi_kit_host::callback_job(kit, given)?);
        self.status = format!("{}…", kit.decl.label());
        Ok(())
    }

    /// The same for a script, which waits for the command to end and gets
    /// what its function returned. `None` when `line` names no such command.
    pub(crate) fn kit_script(&mut self, line: &str) -> Option<Result<Script>> {
        self.share_kit_commands();
        let calls = self.kit_pythons.workers.calls();
        calls.line(&self.editor, line)
    }

    fn run_kit_lines(
        &mut self,
        kit: &KitCommand,
        given: &[Option<String>],
        lines: &[String],
    ) -> Result<()> {
        if kit.asks(given) {
            return self.execute_reporting(operandi_core::Source::Script, &lines[0]);
        }
        let before = self.editor.clone();
        let mark = self.editor.history_mark();
        for line in lines {
            if let Err(message) = self.execute_reporting(operandi_core::Source::Script, line) {
                self.editor = before;
                return Err(message);
            }
        }
        if kit.decl.undo && self.editor.steps_since(mark) > 0 {
            operandi_core::command_exec::fold_steps(&mut self.editor, mark, &kit.decl.name);
        }
        Ok(())
    }

    /// `help`'s text for a command: the registry's, and the kit it came
    /// from (UIC-160).
    pub(crate) fn describe_command(
        &self,
        command: &operandi_core::command_runtime::Registered<Operandi>,
    ) -> String {
        let mut text = command.entry.describe();
        if let Origin::Kit(id) = &command.origin {
            match self.kit_command_named(command.entry.name) {
                Some(kit) => {
                    text.push_str(&format!(" From kit {}.", kit.kit_name));
                    if let Some(labels) = kit.labels() {
                        text.push_str(&format!(" {labels}"));
                    }
                }
                None => text.push_str(&format!(" From kit {id}.")),
            }
        }
        text
    }

    /// `command.list`'s name for an entry: a kit's command is marked with
    /// the kit's name.
    pub(crate) fn listed_name(&self, entry: &operandi_core::command_registry::Entry) -> String {
        match self.kit_command_named(entry.name) {
            Some(kit) => format!("{} (kit {})", entry.name, kit.kit_name),
            None => entry.name.to_owned(),
        }
    }
}

/// A kit command's button (UIC-223): a callback command greys, and says why,
/// while its kit's program isn't running; the rest is kit_command_state.rs.
fn kit_state(app: &Operandi, call: &Call<'_>) -> CommandState {
    let Some(kit) = app.kit_command_named(call.entry.name) else {
        return CommandState::default();
    };
    let mut state = app.kit_command_shown(&kit.kit_id, &kit.decl.name, &kit.decl.needs);
    if kit.decl.callback.is_some()
        && let Err(why) = app.kit_pythons.workers.jobs(&kit.kit_id)
    {
        state.unavailable = Some(why);
    }
    state
}

/// The registry's handler for every kit command. `execute` reaches kit
/// lines through [`Operandi::run_kit_line`] first; this covers callers
/// that go straight to the registry's host handler.
fn run_registered_kit(app: &mut Operandi, call: &Call<'_>) {
    app.run_kit_line(call.line);
}
