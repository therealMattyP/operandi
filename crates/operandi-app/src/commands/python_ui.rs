//! Python scripting in the app (master plan F15, kits plan K3): the Script
//! Console, Run Script…, the scripts folder and the commands behind them.
//! The interpreter and the `operandi` module live in operandi-python.
//!
//! A script runs on the Python thread; its calls into Operandi are
//! answered here between frames ([`Operandi::python_frame`]), through the
//! same path as a typed line (`execute_reporting`, UIC-160), so the window
//! stays live and Stop works while it runs.
use crate::command_handlers::Commands;
use crate::unavailable::Gate;
use crate::*;
use operandi_core::command_registry::{self as table, Area};
use operandi_python::{Host, Outcome, Printed, Script, Source};
use std::time::Duration;

/// How long a frame spends answering a running script's calls.
const FRAME_BUDGET: Duration = Duration::from_millis(12);
/// Console lines kept (oldest go first).
const LOG_MAX: usize = 2000;
/// Remembered console inputs.
const HISTORY_MAX: usize = 200;

/// One line of console output.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Line {
    /// What was typed (shown after the prompt).
    Input(String),
    Output(String),
    /// stderr, tracebacks and refusals: shown in the error colour.
    Error(String),
    /// Started, finished, stopped.
    Note(String),
}

#[derive(Default)]
pub(crate) struct PythonConsole {
    pub(crate) open: bool,
    pub(crate) input: String,
    pub(crate) log: Vec<Line>,
    /// Earlier inputs, oldest first, for Up/Down.
    history: Vec<String>,
    recall: Option<usize>,
    running: Option<(Script, String)>,
    /// The running script is a kit's job (kit API 2): no console notes,
    /// the status line only on failure.
    pub(crate) kit_job: Option<String>,
    /// What the running script asks the person (script_ask.rs).
    pub(crate) ask: crate::script_ask::ScriptAsk,
    /// The last finished script, for tests and the bridge.
    pub(crate) last: Option<Outcome>,
}

impl PythonConsole {
    pub(crate) fn running(&self) -> bool {
        self.running.is_some()
    }
    /// The running script holds this process's Python thread. A job in a
    /// kit's own process leaves it free.
    pub(crate) fn thread_taken(&self) -> bool {
        let here = |(script, _): &(Script, String)| script.in_this_process();
        self.running.as_ref().is_some_and(here)
    }
    fn push(&mut self, line: Line) {
        self.log.push(line);
        let excess = self.log.len().saturating_sub(LOG_MAX);
        self.log.drain(..excess);
    }
    fn printed(&mut self, printed: Vec<Printed>) {
        for p in printed {
            let text = p.text.trim_end_matches('\n').to_owned();
            if text.is_empty() && !p.text.is_empty() {
                continue;
            }
            self.push(if p.error {
                Line::Error(text)
            } else {
                Line::Output(text)
            });
        }
    }
}

/// The app as a script's host: lines run as typed lines do.
struct AppHost<'a>(&'a mut Operandi);

impl Host for AppHost<'_> {
    fn run(&mut self, line: &str) -> std::result::Result<Option<String>, String> {
        // A kit command asked with `?` answers from the editor's table.
        self.0.share_kit_commands();
        let name = line.split_whitespace().next().unwrap_or("");
        // A query answers and changes nothing (UIC-163).
        if let Some(answer) = self.0.app_query(line) {
            return Ok(Some(answer));
        }
        if let Some(answer) = self.0.window_query(line) {
            return answer.map(|v| Some(v.to_string()));
        }
        if let Some(answer) = operandi_python::answer_editor(&self.0.editor, line) {
            return answer.map(Some);
        }
        if name.starts_with("operandi.python.") {
            return Err("A script can't start another script".into());
        }
        if let Some(refused) = operandi_python::check_undo_redo(&self.0.editor, line) {
            refused?;
        }
        self.0
            .execute_reporting(operandi_core::Source::Script, line)
            .map(|()| None)
    }
    fn editor(&mut self) -> &mut operandi_core::Editor {
        &mut self.0.editor
    }
    fn kit_call(
        &mut self,
        line: &str,
    ) -> Option<std::result::Result<operandi_python::KitCall, String>> {
        self.0.kit_call(line)
    }
    fn kit_script(&mut self, line: &str) -> Option<std::result::Result<Script, String>> {
        self.0.kit_script(line)
    }
    fn is_kit_query(&mut self, line: &str) -> bool {
        self.0.is_kit_query(line)
    }
    fn kit_command_state(
        &mut self,
        kit: Option<&str>,
        change: operandi_python::CommandChange,
    ) -> std::result::Result<(), String> {
        self.0.set_kit_command_state(kit, change)
    }
    fn query(&mut self, line: &str) -> std::result::Result<String, String> {
        if let Some(answer) = self.0.app_query(line) {
            return Ok(answer);
        }
        match self.0.window_query(line) {
            Some(answer) => answer.map(|v| v.to_string()),
            None => operandi_python::query_editor(&self.0.editor, line),
        }
    }
    /// `operandi.item_get`, `operandi.select`, `operandi.tool_run` ...: the
    /// MCP bridge's own functions, on the app's editor.
    fn bridge(
        &mut self,
        name: &str,
        args: &serde_json::Map<String, serde_json::Value>,
    ) -> std::result::Result<serde_json::Value, String> {
        operandi_mcp::script_host::call(&mut self.0.editor, name, args)
    }
    fn ask(
        &mut self,
        what: &serde_json::Value,
    ) -> std::result::Result<operandi_python::Asked, String> {
        self.0.script_asks(what)
    }
    fn listen(&mut self, kit: &str, kinds: &[String]) -> std::result::Result<(), String> {
        self.0.kit_listens(kit, kinds)
    }
    fn kit_setting_changed(&mut self, kit: &str, key: &str) {
        self.0.kit_pythons.changes.setting_changed(kit, key);
    }
    fn take_changes(&mut self, kit: &str) -> Vec<serde_json::Value> {
        self.0.kit_pythons.changes.take(kit)
    }
    fn kit_settings_folder(&mut self) -> Option<PathBuf> {
        Some(self.0.environment.paths().kit_settings())
    }
    fn asked(&mut self) -> Option<std::result::Result<serde_json::Value, String>> {
        self.0.python.ask.take_answer()
    }
}

const RUN_ARGS: &[table::Arg] = &[
    table::opt("code", table::ArgType::Text, table::Unit::None, None),
    table::opt("file", table::ArgType::Path, table::Unit::None, None),
];
const OPEN_ARGS: &[table::Arg] = &[table::opt(
    "open",
    table::ArgType::Choice(&["toggle", "true", "false"]),
    table::Unit::None,
    None,
)];

/// `key:value` words of a host command's arguments.
pub(crate) fn words(rest: &str) -> std::result::Result<Vec<(String, String)>, String> {
    let words = operandi_core::command_line::tokens(rest).map_err(str::to_owned)?;
    words
        .into_iter()
        .map(|w| match w.split_once(':') {
            Some((k, v)) => Ok((k.to_ascii_lowercase(), v.to_owned())),
            None => Err(format!("Give arguments as name:value ({w})")),
        })
        .collect()
}

/// The app's script commands (UIC-160: every action is a command).
pub(crate) fn register(r: &mut Commands) {
    crate::project_query::register(r);
    crate::view_camera::register(r);
    crate::window_query::register(r);
    r.add_host_command(
        table::script(
            "operandi.python.console",
            Area::Debug,
            "Shows or hides the Script Console.",
        )
        .args(OPEN_ARGS)
        .operandi()
        .ui(),
        |a, c| {
            a.python.open = match c.rest.trim() {
                "open:true" => true,
                "open:false" => false,
                _ => !a.python.open,
            };
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    r.add_host_command(
        table::script(
            "operandi.python.run",
            Area::Debug,
            "Runs Python: code:{...} or file:<path.py>. The script is one undo step (UIC-227); its output goes to the Script Console.",
        )
        .args(RUN_ARGS)
        .operandi()
        .side_effect()
        .example("operandi.python.run code:{print(1 + 1)}"),
        |a, c| {
            let source = match words(c.rest).and_then(|w| source_of(&w)) {
                Ok(s) => s,
                Err(e) => {
                    a.refuse(&e);
                    return;
                }
            };
            a.python_start(source);
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    r.add_host_command(
        table::script(
            "operandi.python.runScript",
            Area::Debug,
            "Run Script…: chooses a .py file (starting in the project's scripts folder, else the Scripts folder) and runs it.",
        )
        .operandi()
        .ui(),
        |a, _| {
            let folder = a.scripts_folder();
            let _ = std::fs::create_dir_all(&folder);
            if !a.choose(
                crate::file_chooser::Choose::Script { folder },
                crate::file_chooser::Purpose::RunScript,
            ) {
                a.refuse("No file panel is available; use operandi.python.run file:<path>");
            }
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    r.add_host_command(
        table::script(
            "operandi.python.stop",
            Area::Debug,
            "Stops the running script (KeyboardInterrupt); Ctrl+C in the Script Console does the same.",
        )
        .operandi()
        .ui(),
        |a, _| {
            if !a.python_stop() {
                a.status = "No script is running".into();
            }
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
}

/// The name a script's dialogs carry when they have no title: its file's
/// name, or Script for the console and typed code.
fn asker(source: &Source) -> String {
    let name = std::path::Path::new(&source.name).file_name();
    match name {
        Some(name) if !source.console && !source.name.starts_with('<') => {
            name.to_string_lossy().into_owned()
        }
        _ => "Script".into(),
    }
}

fn source_of(words: &[(String, String)]) -> std::result::Result<Source, String> {
    let get = |k: &str| {
        words
            .iter()
            .find(|(key, _)| key == k)
            .map(|(_, v)| v.as_str())
    };
    for (k, _) in words {
        if !matches!(k.as_str(), "code" | "file") {
            return Err(format!("operandi.python.run takes code or file, not {k}"));
        }
    }
    match (get("code"), get("file")) {
        (Some(code), None) => Ok(Source::file_text(code, "<command>")),
        (None, Some(file)) => {
            let code =
                std::fs::read_to_string(file).map_err(|e| format!("Couldn't read {file}: {e}"))?;
            Ok(Source::file_text(code, file))
        }
        _ => Err("Give code:{...} or file:<path.py>".into()),
    }
}

impl Operandi {
    /// A refusal: the status line and the line's record both say it.
    pub(crate) fn refuse(&mut self, message: &str) {
        self.status = message.into();
        self.last_failure = Some(message.into());
    }

    /// The Scripts folder in the user's Operandi data folder.
    /// The active project's scripts folder, else Scripts in app data.
    pub(crate) fn scripts_folder(&self) -> PathBuf {
        self.project_folder(crate::project_files::SCRIPTS)
            .unwrap_or_else(|| self.environment.paths().data_root().join("Scripts"))
    }

    /// Runs the file the Run Script… panel chose.
    pub(crate) fn python_run_file(&mut self, path: &std::path::Path) {
        let line = format!("operandi.python.run file:{{{}}}", path.display());
        self.execute_from(operandi_core::Source::Menu, &line);
    }

    /// Starts `source` (one script at a time); the console shows it.
    pub(crate) fn python_start(&mut self, source: Source) {
        if self.python.running() {
            self.refuse(operandi_python::BUSY);
            return;
        }
        let label = if source.console {
            source.code.clone()
        } else {
            source.name.clone()
        };
        let asker = asker(&source);
        match Script::start(source) {
            Ok(script) => {
                self.python.ask.asker = asker;
                if !label.contains('\n')
                    && self.python.log.last() != Some(&Line::Input(label.clone()))
                {
                    self.python.push(Line::Note(format!("Running {label}")));
                }
                self.python.running = Some((script, label));
                self.status = "Script running".into();
            }
            Err(e) => {
                self.python.push(Line::Error(e.clone()));
                self.refuse(&e);
            }
        }
    }

    /// Stop / Ctrl+C: `false` when nothing runs.
    pub(crate) fn python_stop(&mut self) -> bool {
        match &self.python.running {
            Some((script, _)) => {
                script.stop();
                // A script that waits for an answer can't stop until it
                // has one.
                self.python.ask.give_up();
                self.python.push(Line::Note("Stopping…".into()));
                true
            }
            None => false,
        }
    }

    /// Stops a script that didn't end after Cancel, and undoes what it did.
    pub(crate) fn python_cancel(&mut self) {
        if let Some((script, _)) = &mut self.python.running {
            script.cancel();
        }
    }

    /// Once a frame: answer the running script's calls (up to
    /// [`FRAME_BUDGET`]), show what it printed, and the console window.
    pub(crate) fn python_frame(&mut self, ctx: &Context) {
        static WAKER: std::sync::Once = std::sync::Once::new();
        WAKER.call_once(|| {
            let ctx = ctx.clone();
            operandi_python::kit_jobs::set_waker(move || ctx.request_repaint());
        });
        let kit_printed = operandi_python::kit_jobs::take_printed();
        self.python.printed(kit_printed);
        if self.python.running.is_none() {
            // A drag is one change, told when it ends, unless a kit's job
            // is about to add changes of its own.
            let settled = !ctx.input(|i| i.pointer.any_down());
            if settled || operandi_python::kit_jobs::waiting() {
                self.kits_look(None, settled);
            }
            self.python_next_kit_job();
        }
        if let Some((mut script, label)) = self.python.running.take() {
            self.python.ask.running = true;
            let outcome = script.pump(&mut AppHost(self), FRAME_BUDGET);
            let dialog = self.has_modal();
            self.python.ask.ran(dialog);
            let printed = script.take_output();
            self.python.printed(printed);
            match outcome {
                Some(outcome) => self.python_finished(outcome, &label),
                None => {
                    // While the person decides, the window draws only when
                    // something happens, as with any open dialog.
                    let busy = !script.waiting() || self.python.ask.needs_frame();
                    self.python.running = Some((script, label));
                    if busy {
                        ctx.request_repaint();
                    }
                }
            }
        }
        self.python_console_window(ctx);
    }

    /// Starts the next waiting kit job (kit_jobs.rs) as a script of its
    /// own: its undo step carries the kit's label.
    fn python_next_kit_job(&mut self) {
        let Some((job, started)) = self.kit_pythons.workers.start_next_job() else {
            return;
        };
        match started {
            Ok(script) => {
                self.python.ask.asker = job.label.clone();
                self.python.running = Some((script, job.label));
                self.python.kit_job = Some(job.kit);
            }
            Err(e) => {
                let line = format!("Kit {}: {e}", job.kit);
                self.python.push(Line::Error(line.clone()));
                self.status = line;
            }
        }
    }

    fn python_finished(&mut self, outcome: Outcome, label: &str) {
        self.python.ask = Default::default();
        let by = self.python.kit_job.clone();
        self.kits_look(by.as_deref(), true);
        if let Some(canceled) = outcome.canceled {
            self.python_canceled(label, canceled);
            self.python.kit_job = None;
            self.python.last = Some(outcome);
            return;
        }
        if let Some(kit) = self.python.kit_job.take() {
            if outcome.ok && label.starts_with("Start ") {
                self.kit_started(&kit);
            }
            if let Some(tb) = &outcome.error {
                self.python
                    .push(Line::Error(format!("Kit {kit} ({label}):")));
                for line in tb.trim_end().lines() {
                    self.python.push(Line::Error(line.to_owned()));
                }
                let last = tb.trim_end().lines().last().unwrap_or("failed");
                self.status = format!("Kit {kit}: {last}");
            } else if let Some(answer) = &outcome.answer {
                // A typed kit command that answers shows its answer where a
                // query does.
                self.status = format!("{label}: {answer}");
            }
            self.python.last = Some(outcome);
            return;
        }
        match &outcome.error {
            Some(tb) => {
                for line in tb.trim_end().lines() {
                    self.python.push(Line::Error(line.to_owned()));
                }
                let last = tb.trim_end().lines().last().unwrap_or("Script failed");
                self.status = format!("Script failed: {last}");
            }
            None => {
                if !label.contains('\n') && label.starts_with('<') {
                    self.python.push(Line::Note("Done".into()));
                }
                self.status = "Script finished".into();
            }
        }
        self.python.last = Some(outcome);
    }

    /// A script or kit job ended by Cancel: no traceback, it did as asked.
    fn python_canceled(&mut self, label: &str, canceled: operandi_python::Canceled) {
        let what = if label.starts_with('<') || label.contains('\n') {
            "Script"
        } else {
            label
        };
        self.status = match canceled {
            operandi_python::Canceled::Undone => format!("{what} canceled; nothing changed"),
            operandi_python::Canceled::SomeRemain => {
                format!("{what} canceled; it did more than Undo keeps, so some changes remain")
            }
        };
        self.python.push(Line::Note(self.status.clone()));
    }

    /// Runs a console input line (Enter).
    fn python_console_submit(&mut self) {
        let code = std::mem::take(&mut self.python.input);
        if code.trim().is_empty() {
            return;
        }
        self.python.push(Line::Input(code.clone()));
        if self.python.history.last() != Some(&code) {
            self.python.history.push(code.clone());
            let excess = self.python.history.len().saturating_sub(HISTORY_MAX);
            self.python.history.drain(..excess);
        }
        self.python.recall = None;
        self.python_start(Source::console(code));
    }

    /// The Script Console: a floating window (UIC-183) with the output
    /// on top, the input line below with Run and Stop. Up/Down recall
    /// earlier inputs; errors show in the error colour.
    fn python_console_window(&mut self, ctx: &Context) {
        if !self.python.open {
            return;
        }
        const PLACE: &str = "scriptConsole";
        let place = self.palettes.places.get(PLACE).copied();
        let size = place.map_or([640., 320.], |p| p.size);
        let spec = crate::floating::OsWindow {
            id: egui::ViewportId::from_hash_of("operandi-script-console"),
            title: "Script Console".into(),
            size,
            position: place.and_then(|p| p.position),
            min_size: [360., 160.],
        };
        let shown = self.os_window(ctx, spec, |app, ctx| {
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::side_top_panel(&ctx.style())
                        .fill(ctx.style().visuals.panel_fill)
                        .inner_margin(6.),
                )
                .show(ctx, |ui| app.python_console_ui(ui));
        });
        let mut place = place.unwrap_or(crate::palettes::Place {
            size,
            position: None,
        });
        if let Some(s) = shown.size
            && s.iter().all(|v| *v >= 100.)
        {
            place.size = s;
        }
        if let Some(at) = shown.position {
            place.position = Some(at);
        }
        self.palettes.places.insert(PLACE.into(), place);
        if !shown.open {
            self.python.open = false;
        }
    }

    pub(crate) fn python_console_ui(&mut self, ui: &mut Ui) {
        let error = ui.visuals().error_fg_color;
        let weak = ui.visuals().weak_text_color();
        let row = ui.text_style_height(&egui::TextStyle::Monospace) + 8.;
        let output_height = (ui.available_height() - row - 8.).max(40.);
        egui::ScrollArea::vertical()
            .max_height(output_height)
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show(ui, |ui| {
                // A first look: lines to try (UIC-04's usage hint, in place).
                if self.python.log.is_empty() {
                    ui.label(egui::RichText::new("Try these (operandi is imported):").color(weak));
                    for line in operandi_python::TRY_THESE {
                        ui.add(
                            egui::Label::new(egui::RichText::new(*line).monospace().color(weak))
                                .selectable(true),
                        );
                    }
                }
                for line in &self.python.log {
                    let (text, colour) = match line {
                        Line::Input(t) => (format!(">>> {t}"), None),
                        Line::Output(t) => (t.clone(), None),
                        Line::Error(t) => (t.clone(), Some(error)),
                        Line::Note(t) => (t.clone(), Some(weak)),
                    };
                    let mut rich = egui::RichText::new(text).monospace();
                    if let Some(c) = colour {
                        rich = rich.color(c);
                    }
                    ui.add(egui::Label::new(rich).selectable(true));
                }
            });
        ui.separator();
        let running = self.python.running();
        ui.horizontal(|ui| {
            let run_width = 120.;
            let field = ui.add(
                crate::controls::field_edit::singleline(&mut self.python.input)
                    .font(egui::TextStyle::Monospace)
                    .hint_text("Python, e.g. operandi.run(\"operandi.time.set frame:12\")")
                    .desired_width((ui.available_width() - run_width).max(80.)),
            );
            crate::numeric_tab::register(ui, &field, Some(&self.python.input));
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if field.has_focus() {
                let (up, down, stop) = ui.input(|i| {
                    (
                        i.key_pressed(egui::Key::ArrowUp),
                        i.key_pressed(egui::Key::ArrowDown),
                        i.modifiers.ctrl && i.key_pressed(egui::Key::C) && running,
                    )
                });
                if up || down {
                    self.python_recall(up);
                }
                if stop {
                    self.execute("operandi.python.stop");
                }
            }
            // UIC-04: tooltips name the action and its key.
            if ui
                .gated(
                    running.then_some("A script is running; Stop it first"),
                    egui::Button::new("Run"),
                )
                .on_hover_text("Run the line (Enter)")
                .clicked()
                || (enter && !running)
            {
                self.python_console_submit();
                field.request_focus();
            }
            if ui
                .gated(
                    (!running).then_some("No script is running"),
                    egui::Button::new("Stop"),
                )
                .on_hover_text("Stop the running script (Ctrl+C)\noperandi.python.stop")
                .clicked()
            {
                self.execute("operandi.python.stop");
            }
            if ui
                .button("Clear")
                .on_hover_text("Clear the output")
                .clicked()
            {
                self.python.log.clear();
            }
        });
    }

    fn python_recall(&mut self, back: bool) {
        let h = &self.python.history;
        if h.is_empty() {
            return;
        }
        let at = match (self.python.recall, back) {
            (None, true) => Some(h.len() - 1),
            (None, false) => None,
            (Some(i), true) => Some(i.saturating_sub(1)),
            (Some(i), false) if i + 1 < h.len() => Some(i + 1),
            (Some(_), false) => None,
        };
        self.python.recall = at;
        self.python.input = at.map(|i| h[i].clone()).unwrap_or_default();
    }
}
