//! The lessons themselves: every `assets/lessons/<name>.json`, in file name
//! order, built into the app (build.rs). `assets/lessons/README.md` says how
//! to write one.
//!
//! A step names commands, never a place on screen or a button's wording, so
//! a lesson survives a button that moves. What a step is done by is read from
//! the scene alone: any route there counts (key, menu, button, script).
use super::lesson_mouse::Mouse;
use crate::window_layout::lesson_mark::Mark;
use crate::*;
use operandi_core::command_registry::{find, find_line};
use serde::Deserialize;
use std::sync::{Arc, OnceLock};

/// The files: name, text, picture.
type File = (&'static str, &'static str, Option<&'static [u8]>);
const FILES: &[File] = include!(concat!(env!("OUT_DIR"), "/lessons.rs"));

/// What `at` says for a place in the 3D view instead of a button.
pub(super) const VIEW: &str = crate::tools::help_mode::VIEW;
/// What `done` says for no open tool, or no falloff.
const NO_TOOL: &str = "none";

/// How much a lesson says now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Detail {
    /// The goal alone: the round after the last step.
    Goal,
    Short,
    Detailed,
}

impl Detail {
    /// What the person can choose while the steps show.
    pub(super) const CHOICES: [Detail; 2] = [Detail::Short, Detail::Detailed];

    pub(super) fn label(self) -> &'static str {
        match self {
            Detail::Goal => "Goal Only",
            Detail::Short => "Short",
            Detail::Detailed => "Detailed",
        }
    }
}

/// Who a lesson is for. It sorts the list, and says how much the lesson
/// tells until the person chooses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Level {
    #[default]
    Beginner,
    Intermediate,
    Advanced,
}

impl Level {
    pub(super) fn label(self) -> &'static str {
        match self {
            Level::Beginner => "Beginner",
            Level::Intermediate => "Intermediate",
            Level::Advanced => "Advanced",
        }
    }

    pub(super) fn detail(self) -> Detail {
        match self {
            Level::Beginner => Detail::Detailed,
            Level::Intermediate | Level::Advanced => Detail::Short,
        }
    }
}

/// One lesson.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Lesson {
    /// The file's name.
    #[serde(skip)]
    pub id: String,
    /// Handed over by an AI, not one that ships (`lesson_outside.rs`).
    #[serde(skip)]
    pub from_ai: bool,
    /// What it ends with, as a picture for the list.
    #[serde(skip)]
    pub picture: Option<&'static [u8]>,
    #[serde(default)]
    pub level: Level,
    /// `{key:Action}` in any text is that action's key, as in a tip.
    pub title: String,
    /// The command it teaches.
    pub about: String,
    /// The commands that make the practice scene, in an empty mesh.
    pub scene: Vec<String>,
    pub goal: String,
    /// What it says at the end.
    pub finished: String,
    pub steps: Vec<Step>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Step {
    pub text: String,
    #[serde(default)]
    pub why: String,
    /// The Short level's line for this step and the ones before it back to
    /// the last with a line of its own.
    #[serde(default)]
    pub short: Option<String>,
    /// What to point at: a command, or [`VIEW`].
    pub at: String,
    /// The spot in the 3D view, when `at` is [`VIEW`]: one polygon, edge,
    /// point, item or handle.
    #[serde(default)]
    pub mark: Option<Mark>,
    /// What the hand does there, for Show Me: a drag, or a click with a key
    /// held.
    #[serde(default)]
    pub mouse: Option<Mouse>,
    /// The commands that carry the step out: Show Me, Skip Step and the
    /// check all run these.
    pub show: Vec<String>,
    pub done: Done,
    /// What to say when something is off while this is the step to do. The
    /// first whose `if` holds is shown.
    #[serde(default)]
    pub hints: Vec<Hint>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Hint {
    /// What is so when it goes wrong.
    #[serde(rename = "if")]
    when: Done,
    pub say: String,
}

impl Step {
    pub(super) fn hint(&self, seen: &Seen) -> Option<&str> {
        let fits = |hint: &&Hint| hint.when.missing(seen).is_none();
        self.hints.iter().find(fits).map(|hint| hint.say.as_str())
    }
}

/// What is true once a step is done: everything given must hold.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Done {
    /// The selection mode, as its button says it.
    mode: Option<String>,
    /// The open tool, or [`NO_TOOL`].
    tool: Option<String>,
    /// How many points, edges or polygons are selected.
    selected: Option<usize>,
    /// More than this many are selected.
    selected_over: Option<usize>,
    /// The mesh has more polygons than this.
    polygons_over: Option<usize>,
    /// Where every selected polygon faces.
    facing: Option<Facing>,
    /// The middle of the selected polygons is higher than this, in meters.
    height_over: Option<f64>,
    height_under: Option<f64>,
    /// The selected polygons cover less than this, in square meters.
    area_under: Option<f64>,
    /// The falloff that is on, as its button says it, or [`NO_TOOL`].
    falloff: Option<String>,
    /// Steps the active mesh's Mesh Stack has, by name, among others.
    mesh_stack: Option<Vec<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Facing {
    Up,
    Down,
    /// Neither: a wall.
    Side,
}

/// What [`Done`] looks at.
#[derive(Debug)]
pub(super) struct Seen {
    mode: Mode,
    /// The open tool's command.
    tool: Option<&'static str>,
    selected: usize,
    polygons: usize,
    /// The least any selected polygon's direction points up, and the most.
    upward: [f64; 2],
    height: f64,
    area: f64,
    falloff: &'static str,
    mesh_stack: Vec<String>,
}

/// How straight up a polygon must face to count as facing up.
const UPRIGHT: f64 = 0.99;

impl Seen {
    pub(super) fn of(app: &Operandi) -> Seen {
        let scene = &app.editor.scene;
        let mut seen = Seen {
            mode: scene.selection.mode,
            tool: app.open_tool_command(),
            selected: scene.selection.component_count(),
            polygons: 0,
            upward: [f64::INFINITY, f64::NEG_INFINITY],
            height: 0.,
            area: 0.,
            falloff: match app.editor.spatial_falloff {
                None => NO_TOOL,
                on => crate::deformers::falloff_panel::falloff_word(on),
            },
            mesh_stack: Vec::new(),
        };
        let Some(item) = scene.active() else {
            return seen;
        };
        let steps = item.mesh_stack.iter().flat_map(|stack| &stack.ops);
        seen.mesh_stack = steps.map(|op| op.kind.label()).collect();
        let mesh = &item.mesh;
        seen.polygons = mesh.faces.len();
        let faces = &scene.selection.faces;
        for &face in faces.iter().filter(|f| (**f as usize) < mesh.faces.len()) {
            let face = face as usize;
            let up = mesh.normal(face).y;
            seen.upward = [seen.upward[0].min(up), seen.upward[1].max(up)];
            seen.height += mesh.center(face).y / faces.len() as f64;
            seen.area += area(mesh, face);
        }
        seen
    }
}

/// A polygon's area, as a fan from its first point.
fn area(mesh: &operandi_core::Mesh, face: usize) -> f64 {
    let at = |i: u32| mesh.vertices[i as usize];
    let [first, rest @ ..] = mesh.faces[face].vertices.as_slice() else {
        return 0.;
    };
    let arm = |v: &u32| at(*v) - at(*first);
    let twice = rest.windows(2).map(|w| arm(&w[0]).cross(arm(&w[1])));
    twice.sum::<DVec3>().length() / 2.
}

impl Done {
    /// The first thing that isn't so yet, in words.
    pub(super) fn missing(&self, seen: &Seen) -> Option<String> {
        let faces_it = |want| {
            let [least, most] = seen.upward;
            least <= most
                && match want {
                    Facing::Up => least >= UPRIGHT,
                    Facing::Down => most <= -UPRIGHT,
                    Facing::Side => least > -UPRIGHT && most < UPRIGHT,
                }
        };
        let tool = seen.tool.unwrap_or(NO_TOOL);
        let wrong = |so: bool, what: String| (!so).then_some(what);
        let checks = [
            self.mode.as_ref().and_then(|want| {
                let mode = crate::report_bug_dialog::mode_name(seen.mode);
                wrong(mode == want, format!("the mode is {mode}, not {want}"))
            }),
            self.tool.as_ref().and_then(|want| {
                let named = find(want).map_or(want.as_str(), |entry| entry.name);
                wrong(
                    tool == named,
                    format!("the open tool is {tool}, not {want}"),
                )
            }),
            self.selected.and_then(|want| {
                let n = seen.selected;
                wrong(n == want, format!("{n} selected, not {want}"))
            }),
            self.selected_over.and_then(|most| {
                let n = seen.selected;
                wrong(n > most, format!("{n} selected, not more than {most}"))
            }),
            self.polygons_over.and_then(|most| {
                let n = seen.polygons;
                wrong(n > most, format!("{n} polygons, not more than {most}"))
            }),
            self.facing
                .and_then(|want| wrong(faces_it(want), format!("nothing selected faces {want:?}"))),
            self.height_over.and_then(|least| {
                let h = seen.height;
                wrong(
                    h > least,
                    format!("the selection is {h:.3} m high, not over {least}"),
                )
            }),
            self.height_under.and_then(|most| {
                let h = seen.height;
                wrong(
                    h < most,
                    format!("the selection is {h:.3} m high, not under {most}"),
                )
            }),
            self.area_under.and_then(|most| {
                let a = seen.area;
                wrong(
                    a < most,
                    format!("the selection covers {a:.3} m², not under {most}"),
                )
            }),
            self.falloff.as_ref().and_then(|want| {
                let on = seen.falloff;
                wrong(on == want, format!("the falloff is {on}, not {want}"))
            }),
            self.mesh_stack.as_ref().and_then(|want| {
                let has = &seen.mesh_stack;
                let lacks = want.iter().find(|step| !has.contains(step))?;
                Some(format!("the Mesh Stack has {has:?}, no {lacks}"))
            }),
        ];
        checks.into_iter().flatten().next()
    }
}

/// A line of the Short level: what it says and its last step.
pub(super) struct Line<'a> {
    pub text: &'a str,
    pub why: &'a str,
    pub last: usize,
}

impl Lesson {
    pub(super) fn all() -> &'static [Arc<Lesson>] {
        static LESSONS: OnceLock<Vec<Arc<Lesson>>> = OnceLock::new();
        LESSONS.get_or_init(|| {
            let read = FILES.iter().filter_map(|(id, text, picture)| {
                // Every shipped file reads: `every_lesson_file_reads`.
                let mut lesson: Lesson = serde_json::from_str(text).ok()?;
                lesson.id = (*id).to_owned();
                lesson.picture = *picture;
                Some(Arc::new(lesson))
            });
            let mut lessons: Vec<Arc<Lesson>> = read.collect();
            lessons.sort_by_key(|lesson| lesson.level);
            lessons
        })
    }

    /// How many files there are, readable or not.
    #[cfg(test)]
    pub(super) fn files() -> usize {
        FILES.len()
    }

    /// How many steps are done: one more than the last that holds, so doing
    /// them another way round, or undoing, never leaves the lesson behind.
    pub(super) fn steps_done(&self, seen: &Seen) -> usize {
        let held = |step: &Step| step.done.missing(seen).is_none();
        self.steps.iter().rposition(held).map_or(0, |i| i + 1)
    }

    /// The steps as `detail` words them.
    pub(super) fn lines(&self, detail: Detail) -> Vec<Line<'_>> {
        let steps = self.steps.iter().enumerate();
        match detail {
            Detail::Goal => Vec::new(),
            Detail::Detailed => steps
                .map(|(last, step)| Line {
                    text: &step.text,
                    why: &step.why,
                    last,
                })
                .collect(),
            Detail::Short => steps
                .filter_map(|(last, step)| {
                    let text = step.short.as_deref()?;
                    Some(Line {
                        text,
                        why: "",
                        last,
                    })
                })
                .collect(),
        }
    }

    /// The first command it names that this version doesn't have.
    pub(super) fn unknown_command(&self) -> Option<&str> {
        let steps = self.steps.iter();
        let mut named = [&self.about]
            .into_iter()
            .chain(&self.scene)
            .chain(steps.flat_map(|s| s.show.iter().chain((s.at != VIEW).then_some(&s.at))));
        named
            .find(|line| find_line(line).is_none())
            .map(String::as_str)
    }
}

impl Operandi {
    /// The command of the tool that is open.
    fn open_tool_command(&self) -> Option<&'static str> {
        self.editor.session.active_task()?;
        find(self.tool_properties_title()).map(|entry| entry.name)
    }
}
