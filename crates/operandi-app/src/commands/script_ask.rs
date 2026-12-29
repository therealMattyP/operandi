//! What a running script asks the person (kit platform design, step 2):
//! `operandi.message`, `ask`, `ask_values`, `pick_file`, `status` and
//! `progress`.
//!
//! The script waits on its own thread while the question is up, and the
//! window stays live. Every dialog is the shared form component (UIC-98):
//! a script gives words and values, never a layout. operandi.py has
//! checked what arrives here and answers for itself where there is no
//! window.
use crate::file_chooser::{AllChosen, Choose, Purpose};
use crate::*;
use operandi_python::Asked;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// How long a job runs before its progress shows.
const PROGRESS_AFTER: Duration = Duration::from_millis(500);
/// How long a script gets to answer Cancel before it can be stopped.
const STOP_AFTER: Duration = Duration::from_secs(2);

type Answer = std::result::Result<Value, String>;

/// The running script's question.
#[derive(Default)]
pub(crate) struct ScriptAsk {
    /// Who asks: a kit command's label or a script's name, for dialogs
    /// without a title of their own.
    pub(crate) asker: String,
    state: State,
    /// Its open progress bars, the one inside the others last.
    bars: Vec<Bar>,
    /// When Cancel was pressed.
    canceled: Option<Instant>,
    /// The progress window was drawn in the last frame.
    bar_shown: bool,
    /// The script's own commands run now: they don't count its progress
    /// window as an open dialog.
    pub(crate) running: bool,
}

/// One `operandi.progress`.
struct Bar {
    id: u64,
    title: String,
    /// Done and total; without a total the bar only moves.
    fraction: Option<f32>,
    text: String,
    since: Instant,
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    /// Not shown yet: another dialog may still be open.
    Asked(Value),
    Dialog(Box<Open>),
    /// The file panel is up; `true` when it takes several files.
    File(AllChosen, bool),
    Answered(Answer),
}

/// A question's dialog.
struct Open {
    what: Value,
    form: form::Dialog,
    /// Where `ask_values` keeps the values last accepted (UIC-95).
    memory: Option<String>,
}

impl ScriptAsk {
    /// Its dialog is open (an open file panel is `Operandi::choosing`).
    pub(crate) fn on_screen(&self) -> bool {
        matches!(self.state, State::Dialog(_))
    }
    /// Its progress window is up.
    pub(crate) fn progress_on_screen(&self) -> bool {
        self.bar_shown && !self.running
    }
    /// The script's turn to run is over; `dialog` says that a command of
    /// its opened one, which takes the progress window's place.
    pub(crate) fn ran(&mut self, dialog: bool) {
        self.running = false;
        self.bar_shown &= !dialog;
    }
    /// Opens, moves or closes a bar; whether Cancel was pressed.
    fn report(&mut self, what: &Value) -> bool {
        let id = what["id"].as_u64().unwrap_or(0);
        let canceled = self.canceled.is_some();
        if what["close"] == true {
            self.bars.retain(|b| b.id != id);
            if self.bars.is_empty() {
                self.bar_shown = false;
                self.canceled = None;
            }
            return canceled;
        }
        let at = match self.bars.iter().position(|b| b.id == id) {
            Some(at) => at,
            None => {
                self.bars.push(Bar {
                    id,
                    title: text(what, "title").to_owned(),
                    fraction: None,
                    text: String::new(),
                    since: Instant::now(),
                });
                self.bars.len() - 1
            }
        };
        let done = what["done"].as_f64().unwrap_or(0.);
        let bar = &mut self.bars[at];
        bar.fraction = what["total"]
            .as_f64()
            .filter(|total| *total > 0.)
            .map(|total| (done / total).clamp(0., 1.) as f32);
        bar.text = text(what, "text").to_owned();
        canceled
    }
    /// It needs another frame: to be shown, or for the script to get the
    /// answer.
    pub(crate) fn needs_frame(&self) -> bool {
        matches!(self.state, State::Asked(_) | State::Answered(_))
    }
    /// The answer for the script, once.
    pub(crate) fn take_answer(&mut self) -> Option<Answer> {
        match std::mem::take(&mut self.state) {
            State::Answered(answer) => Some(answer),
            State::Idle => Some(Err("The question was closed".into())),
            open => {
                self.state = open;
                None
            }
        }
    }
    /// Stop: whatever is asked counts as canceled.
    pub(crate) fn give_up(&mut self) {
        if !matches!(self.state, State::Idle) {
            self.state = State::Answered(Ok(Value::Null));
        }
    }
}

fn text<'a>(what: &'a Value, key: &str) -> &'a str {
    what[key].as_str().unwrap_or("")
}

fn texts(what: &Value, key: &str) -> Vec<String> {
    what[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect()
}

/// The button Escape presses: the one named Cancel, else the last.
fn escape_button(buttons: &[String]) -> usize {
    buttons
        .iter()
        .position(|b| b.eq_ignore_ascii_case("cancel"))
        .filter(|i| *i > 0)
        .unwrap_or(buttons.len().saturating_sub(1))
}

/// The buttons under the first and the Escape one, by index.
fn other_buttons(buttons: &[String]) -> Vec<usize> {
    let escape = escape_button(buttons);
    (1..buttons.len()).filter(|i| *i != escape).collect()
}

fn question(title: &str, what: &Value) -> form::Dialog {
    let buttons = texts(what, "buttons");
    let first = buttons.first().map_or("OK", String::as_str);
    if buttons.len() < 2 {
        return form::Dialog::notice(title, text(what, "text")).ok_label(first);
    }
    let others: Vec<&str> = other_buttons(&buttons)
        .into_iter()
        .map(|i| buttons[i].as_str())
        .collect();
    form::Dialog::confirm(title, text(what, "text"))
        .ok_label(first)
        .cancel_label(&buttons[escape_button(&buttons)])
        .extras(&others)
}

/// The dialog row for one field of `ask_values`.
fn field_row(f: &Value) -> form::Row {
    use form::{Row, Unit};
    let (key, label, default) = (text(f, "key"), text(f, "label"), &f["default"]);
    let number = |unit| {
        Row::number(key, label, unit, default.as_f64().unwrap_or(0.)).range(
            f["min"].as_f64().unwrap_or(f64::NEG_INFINITY),
            f["max"].as_f64().unwrap_or(f64::INFINITY),
        )
    };
    let row = match text(f, "kind") {
        "distance" => number(Unit::Distance),
        "angle" => number(Unit::Angle),
        "percent" => number(Unit::Percent),
        "count" => number(Unit::Count),
        "choice" => {
            let names = texts(f, "choices");
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            Row::choice(key, label, &names, default.as_u64().unwrap_or(0) as usize)
        }
        "check" => Row::check(key, label, default.as_bool().unwrap_or(false)),
        "text" => Row::text(key, label, default.as_str().unwrap_or("")),
        "color" => {
            let part = |i: usize| default[i].as_f64().unwrap_or(0.);
            Row::colour(key, label, [part(0), part(1), part(2)])
        }
        _ => number(Unit::Scalar),
    };
    row.tip(text(f, "tooltip"))
}

/// The dialog's values as the script gets them.
fn answers(fields: &Value, values: &form::Values) -> Value {
    let mut out = serde_json::Map::new();
    for f in fields.as_array().into_iter().flatten() {
        let key = text(f, "key");
        let value = match values.get(key) {
            Some(form::Value::Number(n)) if f["kind"] == "count" => json!(n.round() as i64),
            Some(form::Value::Number(n)) => json!(n),
            Some(form::Value::Bool(b)) => json!(b),
            Some(form::Value::Choice(i)) => json!(i),
            Some(form::Value::Text(t)) => json!(t),
            Some(form::Value::Colour(c)) => json!(c),
            Some(form::Value::None) | None => f["default"].clone(),
        };
        out.insert(key.to_owned(), value);
    }
    Value::Object(out)
}

impl Operandi {
    /// A script asks or tells the person `what`.
    pub(crate) fn script_asks(&mut self, what: &Value) -> std::result::Result<Asked, String> {
        match text(what, "kind") {
            "status" => {
                self.status = text(what, "text").to_owned();
                Ok(Asked::Answer(Value::Null))
            }
            "progress" => Ok(Asked::Answer(json!(self.python.ask.report(what)))),
            "message" | "ask" | "values" | "file" => {
                self.python.ask.state = State::Asked(what.clone());
                Ok(Asked::Waiting)
            }
            other => Err(format!("There is no question of kind {other}")),
        }
    }

    /// Once a frame: opens the script's question when no other dialog is
    /// open, and answers it when its dialog closes.
    pub(crate) fn script_ask_dialog(&mut self, ctx: &Context) {
        let mut open = match std::mem::take(&mut self.python.ask.state) {
            State::Asked(what) if self.has_modal() => {
                self.python.ask.state = State::Asked(what);
                return;
            }
            State::Asked(what) if what["kind"] == "file" => {
                self.script_file_panel(&what);
                ctx.request_repaint();
                return;
            }
            State::Asked(what) => Box::new(self.script_dialog(what)),
            State::Dialog(open) => open,
            other => {
                self.python.ask.state = other;
                return;
            }
        };
        let outcome = self.show_form(ctx, &mut open.form);
        let buttons = texts(&open.what, "buttons");
        let asks = open.what["kind"] == "ask";
        let answer = match outcome {
            form::Outcome::Open => {
                self.python.ask.state = State::Dialog(open);
                return;
            }
            form::Outcome::Ok if asks => json!(0),
            form::Outcome::Extra(i) => json!(other_buttons(&buttons).get(i)),
            form::Outcome::Cancel | form::Outcome::No if asks => json!(escape_button(&buttons)),
            form::Outcome::Ok if open.what["kind"] == "values" => {
                if let Some(name) = &open.memory {
                    self.remember_form_as(name, &open.form);
                }
                answers(&open.what["fields"], &open.form.values)
            }
            _ => Value::Null,
        };
        self.python.ask.state = State::Answered(Ok(answer));
        ctx.request_repaint();
    }

    /// Once a frame: the script's progress, once it has run a while and
    /// while nothing else is asked.
    pub(crate) fn script_progress_window(&mut self, ctx: &Context) {
        let ask = &mut self.python.ask;
        ask.bar_shown = false;
        let idle = matches!(ask.state, State::Idle);
        let due = ask.bars.first().map(|b| b.since.elapsed());
        if !idle || due.is_none_or(|d| d < PROGRESS_AFTER) || self.has_modal() {
            return;
        }
        self.modal_owned_input = true;
        self.editor_owned_input = true;
        let ask = &mut self.python.ask;
        ask.bar_shown = true;
        let Some(bar) = ask.bars.last() else {
            return;
        };
        let waited = ask.canceled.map(|at| at.elapsed());
        let window = crate::dialog_place::Progress {
            title: &bar.title,
            fraction: bar.fraction,
            stage: match waited {
                Some(_) => "Canceling…",
                None if bar.text.is_empty() => "Working…",
                None => &bar.text,
            },
            note: &format!("{} s", bar.since.elapsed().as_secs()),
            button: if waited.is_some_and(|w| w >= STOP_AFTER) {
                "Stop Now"
            } else {
                "Cancel"
            },
            escape: waited.is_none(),
            no_cancel: waited
                .filter(|w| *w < STOP_AFTER)
                .map(|_| "The script is already stopping"),
        };
        if !crate::dialog_place::progress(ctx, Id::new("Script progress"), &window) {
            return;
        }
        if waited.is_none() {
            ask.canceled = Some(Instant::now());
        } else {
            self.python_cancel();
        }
    }

    fn script_dialog(&self, what: Value) -> Open {
        let title = match (what["title"].as_str(), text(&what, "level")) {
            (Some(title), _) => title.to_owned(),
            (None, "warning") => "Warning".into(),
            (None, "error") => "Error".into(),
            _ => self.python.ask.asker.clone(),
        };
        let mut memory = None;
        let form = match text(&what, "kind") {
            "values" => {
                let fields = what["fields"].as_array();
                let rows: Vec<_> = fields.into_iter().flatten().map(field_row).collect();
                // Kept apart from the commands' own dialogs: a kit's go with
                // the kit when it is removed.
                let name = match &self.python.kit_job {
                    Some(kit) => format!("{}ask:{title}", crate::kit_import_ui::memory_prefix(kit)),
                    None => format!("script:{title}"),
                };
                let values = self.dialog_memory.values(&name, &rows);
                memory = Some(name);
                form::Dialog::new(&title, rows, values)
            }
            "ask" => question(&title, &what),
            _ => form::Dialog::notice(&title, text(&what, "text")),
        };
        Open { what, form, memory }
    }

    /// Shows the file panel `operandi.pick_file` asks for.
    fn script_file_panel(&mut self, what: &Value) {
        let (folder, name) = crate::file_chooser::panel_start(text(what, "start"));
        let mode = text(what, "mode");
        let title = what["title"].as_str().map_or_else(
            || {
                match mode {
                    "save" => "Save As",
                    "folder" => "Choose Folder",
                    _ => "Choose File",
                }
                .to_owned()
            },
            str::to_owned,
        );
        let extensions = texts(what, "filters");
        let several = what["multiple"] == true;
        let all = AllChosen::default();
        let request = if several {
            Choose::ScriptFiles {
                folder,
                title,
                extensions,
                all: all.clone(),
            }
        } else {
            Choose::KitFile {
                folder,
                name,
                title,
                extensions,
                save: mode == "save",
                pick_folder: mode == "folder",
            }
        };
        self.python.ask.state = State::File(all.clone(), several);
        if !self.choose(request, Purpose::ScriptFile(all)) {
            self.python.ask.state = State::Answered(Err("No file panel is available".into()));
        }
    }

    /// The file panel closed: with a path, or `None` for Cancel. An answer
    /// to a question that is gone (the script was stopped) is dropped.
    pub(crate) fn script_file_chosen(&mut self, question: &AllChosen, path: Option<PathBuf>) {
        let several = match &self.python.ask.state {
            State::File(asked, several) if std::rc::Rc::ptr_eq(asked, question) => *several,
            _ => return,
        };
        let shown = |p: &PathBuf| json!(p.to_string_lossy());
        let answer = match path {
            None => Value::Null,
            Some(path) if several => {
                let all = question.borrow();
                match all.is_empty() {
                    true => json!([shown(&path)]),
                    false => all.iter().map(shown).collect(),
                }
            }
            Some(path) => shown(&path),
        };
        self.python.ask.state = State::Answered(Ok(answer));
    }
}
