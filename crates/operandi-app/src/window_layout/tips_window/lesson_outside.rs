//! Lessons handed over by an AI through the MCP Bridge, and how far the
//! person got (`commands/mcp_help.rs`).
//!
//! Such a lesson is checked as any file from outside is, before one of its
//! commands runs: its size, its words, and that every line is a command that
//! only changes the scene. Then it is rehearsed like the ones that ship. It
//! says that AI wrote it, isn't kept, and never joins the list.
use super::View;
use super::lesson::{Detail, Lesson, Seen, VIEW};
use super::lesson_play::NoStart;
use crate::*;
use operandi_core::command_record::{CommandClass, class};
use operandi_core::command_registry::{Area, Entry};
use serde_json::{Value, json};
use std::sync::Arc;

type Checked<T> = std::result::Result<T, String>;

const MAX_BYTES: usize = 64 * 1024;
const MAX_STEPS: usize = 30;
/// Command lines in the whole lesson.
const MAX_LINES: usize = 200;
const MAX_TITLE: usize = 80;
const MAX_WORDS: usize = 400;

/// Commands that change the scene but reach past it: each sets a command or
/// a macro file to run.
const REACH_OUT: &[&str] = &["macro.runFile", "poly.pcrAssign", "poly.pcrCommand"];

/// Why an outside lesson may not run `entry` with `rest`, if it may not.
fn not_allowed(entry: &Entry, rest: &str) -> Option<&'static str> {
    let scene_work = matches!(
        entry.area,
        Area::Modeling | Area::Selection | Area::Tools | Area::Sculpt | Area::Items | Area::Shading
    );
    if class(entry) != Some(CommandClass::Undoable) || !scene_work {
        return Some("does more than change the scene");
    }
    let file = |name: &str| name.to_lowercase().contains("file");
    let takes_file = entry.args.iter().any(|a| file(a.name))
        || entry
            .json
            .is_some_and(|j| j.args.iter().any(|a| file(a.name)));
    if takes_file || rest.contains(['/', '\\']) {
        return Some("names a file");
    }
    REACH_OUT
        .contains(&entry.name)
        .then_some("sets something else to run")
}

fn check_words(what: &str, text: &str, most: usize) -> Checked<()> {
    if text.trim().is_empty() {
        return Err(format!("{what} is empty"));
    }
    if text.chars().count() > most {
        return Err(format!("{what} is longer than {most} characters"));
    }
    if text.chars().any(char::is_control) {
        return Err(format!("{what} has a line break or a control character"));
    }
    Ok(())
}

impl Operandi {
    /// Reads and checks a lesson from outside. Runs nothing.
    fn read_lesson(&self, lesson: &Value) -> Checked<Lesson> {
        if lesson.to_string().len() > MAX_BYTES {
            return Err(format!("the lesson is over {} KB", MAX_BYTES / 1024));
        }
        let mut lesson: Lesson =
            serde_json::from_value(lesson.clone()).map_err(|e| format!("it doesn't read: {e}"))?;
        lesson.id = "from-ai".into();
        lesson.from_ai = true;
        let steps = lesson.steps.len();
        if steps == 0 || steps > MAX_STEPS {
            return Err(format!("it has {steps} steps: give 1 to {MAX_STEPS}"));
        }
        self.check_lesson_words(&lesson)?;
        self.check_lesson_lines(&lesson)?;
        Ok(lesson)
    }

    fn check_lesson_words(&self, lesson: &Lesson) -> Checked<()> {
        check_words("title", &lesson.title, MAX_TITLE)?;
        check_words("goal", &lesson.goal, MAX_WORDS)?;
        check_words("finished", &lesson.finished, MAX_WORDS)?;
        let mut words = vec![&lesson.title, &lesson.goal, &lesson.finished];
        for (i, step) in lesson.steps.iter().enumerate() {
            let n = i + 1;
            check_words(&format!("step {n}'s text"), &step.text, MAX_WORDS)?;
            let hints = step.hints.iter().map(|hint| &hint.say);
            let why = Some(&step.why).filter(|why| !why.is_empty());
            for text in why.into_iter().chain(&step.short).chain(hints) {
                check_words(&format!("a line of step {n}"), text, MAX_WORDS)?;
                words.push(text);
            }
            words.push(&step.text);
        }
        if lesson.steps.last().is_some_and(|last| last.short.is_none()) {
            return Err("its last step needs a short line".into());
        }
        let unknown = std::cell::RefCell::new(None);
        for text in words {
            super::tip::with_keys(text, |action| {
                if !self.bindings.contains_key(action) {
                    unknown.replace(Some(action.to_owned()));
                }
                None
            });
        }
        unknown.take().map_or(Ok(()), |action: String| {
            Err(format!("{{key:{action}}} names no command with a key"))
        })
    }

    fn check_lesson_lines(&self, lesson: &Lesson) -> Checked<()> {
        let runs = || {
            let steps = lesson.steps.iter().flat_map(|step| &step.show);
            lesson.scene.iter().chain(steps)
        };
        if runs().count() > MAX_LINES {
            return Err(format!("it has over {MAX_LINES} command lines"));
        }
        for (i, step) in lesson.steps.iter().enumerate() {
            if step.show.is_empty() {
                return Err(format!("step {} has nothing in show", i + 1));
            }
        }
        for line in runs() {
            if self.names_kit_python(line) {
                return Err(format!(
                    "\"{line}\" runs a kit's own Python, which a lesson can't play yet. It can \
                     still be what a step points at"
                ));
            }
            let Some((command, rest)) = self.commands.find_line(line) else {
                return Err(format!("\"{line}\" isn't a command"));
            };
            if let Some(why) = not_allowed(&command.entry, rest) {
                return Err(format!("\"{line}\" {why}, so a lesson may not run it"));
            }
        }
        let places = lesson.steps.iter().map(|step| &step.at);
        for line in places.chain([&lesson.about]).filter(|line| *line != VIEW) {
            if !self.names_command(line) {
                return Err(format!("\"{line}\" isn't a command"));
            }
        }
        Ok(())
    }

    /// Whether `line` names a command of Operandi's or of a kit that is on.
    pub(crate) fn names_command(&self, line: &str) -> bool {
        self.commands.find_line(line).is_some() || self.names_kit_python(line)
    }

    /// Checks a lesson from outside, and starts it in the Tips window or
    /// panel. The reason it can't is for the one who wrote it.
    pub(crate) fn play_lesson_from_ai(&mut self, lesson: &Value) -> Checked<()> {
        self.lesson_free()?;
        let lesson = self.read_lesson(lesson)?;
        self.play_now(Arc::new(lesson))
    }

    /// Starts the lesson that ships on the command `about`.
    pub(crate) fn play_lesson_about(&mut self, about: &str) -> Checked<()> {
        self.lesson_free()?;
        let place = self.lesson_about(about).ok_or_else(|| {
            let lessons = self.tips.lessons.usable();
            let have: Vec<_> = lessons.map(|(_, l)| l.about.as_str()).collect();
            format!(
                "there is no lesson on {about} (there are on: {}); hand one over as lesson",
                have.join(", ")
            )
        })?;
        self.play_now(Lesson::all()[place].clone())
    }

    /// A lesson someone is in the middle of is theirs.
    fn lesson_free(&self) -> Checked<()> {
        match &self.tips.lessons.on {
            Some(on) if !on.finished() => Err(format!(
                "the person is in the lesson \"{}\", at step {} of {}; let them finish, or stop \
                 it with their say",
                on.lesson().title,
                on.done + 1,
                on.lesson().steps.len()
            )),
            _ => Ok(()),
        }
    }

    fn play_now(&mut self, lesson: Arc<Lesson>) -> Checked<()> {
        let view = self.tips.view;
        match self.start_this(lesson) {
            Ok(()) => {
                self.show_tips();
                Ok(())
            }
            Err(why) => {
                self.tips.view = match view {
                    View::Lesson => View::Lessons,
                    view => view,
                };
                Err(match why {
                    NoStart::Busy => "Operandi is busy; try again".into(),
                    NoStart::Unfit(why) => format!("its rehearsal failed: {why}"),
                })
            }
        }
    }

    /// What lesson is on, how far the person got and what is off.
    pub(crate) fn lesson_progress(&self) -> Value {
        let lessons = &self.tips.lessons;
        let Some(on) = &lessons.on else {
            let last = lessons.last.as_ref().map(|last| {
                json!({
                    "title": last.title,
                    "steps_done": last.done,
                    "steps": last.steps,
                    "finished": last.done == last.steps,
                })
            });
            return json!({"playing": false, "last": last});
        };
        let lesson = on.lesson();
        let here = self.in_lesson(on);
        let now = lesson.steps.get(on.done).filter(|_| !on.showing() && here);
        // As the person reads it, with their own keys.
        let step = lesson.steps.get(on.done).map(|step| {
            json!({
                "number": on.done + 1,
                "text": self.words(&step.text),
                "why": self.words(&step.why),
                "at": step.at,
                "mark": step.mark,
            })
        });
        json!({
            "playing": true,
            "title": lesson.title,
            "about": lesson.about,
            "written_by_ai": lesson.from_ai,
            "in_practice_scene": here,
            "showing": on.showing(),
            "goal_only": on.detail == Detail::Goal,
            "step": step,
            "steps_done": on.done,
            "steps": lesson.steps.iter().map(|step| self.words(&step.text)).collect::<Vec<_>>(),
            "finished": on.finished(),
            "not_so_yet": now.and_then(|step| step.done.missing(&Seen::of(self))),
            "hint": on.hint.as_deref().map(|hint| self.words(hint)),
        })
    }

    /// Stops the lesson that is on: its practice scene closes.
    pub(crate) fn stop_lesson_from_ai(&mut self) -> Checked<()> {
        if self.tips.lessons.on.is_none() {
            return Err("no lesson is on".into());
        }
        self.end_show_where();
        self.stop_lesson();
        Ok(())
    }
}
