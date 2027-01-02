//! After a lesson's last step (UIC-334): a small burst round a tick, how many
//! lessons are done, and the next one.
use super::lesson::{Detail, Lesson};
use super::lesson_play::Playing;
use super::lesson_ui::{TEXT_SIZE, text};
use crate::report_bug_dialog::Tips;
use crate::*;

/// How long the burst takes (seconds), its dots and how far they fly.
const BURST: f64 = 0.9;
const DOTS: usize = 12;
const FLIES: f32 = 22.;
/// The tick's disc.
const DISC: f32 = 15.;
const SMALL: f32 = 13.;

impl Operandi {
    /// The names of the lessons done so far.
    pub(super) fn completed_lessons(&mut self) -> Vec<String> {
        use crate::prefs_file::PrefsFile;
        let path = self.environment.paths().tips();
        let completed = &mut self.tips.lessons.completed;
        completed
            .get_or_insert_with(|| Tips::load(&path).lessons_done)
            .clone()
    }

    /// The lesson is done to its end.
    pub(super) fn lesson_completed(&mut self, on: &Playing) {
        let id = &on.lesson().id;
        let mut completed = self.completed_lessons();
        if on.lesson().from_ai || completed.contains(id) {
            return;
        }
        completed.push(id.clone());
        self.tips.lessons.completed = Some(completed.clone());
        self.change_tips(|tips| tips.lessons_done = completed);
    }

    /// The first lesson after this one that isn't done yet, round to the
    /// start: its place and title.
    pub(super) fn next_lesson(&mut self, on: &Playing) -> Option<(usize, &'static str)> {
        let completed = self.completed_lessons();
        let here = Lesson::all().iter().position(|l| l.id == on.lesson().id);
        let mut left: Vec<_> = self.tips.lessons.usable().collect();
        left.retain(|(i, lesson)| Some(*i) != here && !completed.contains(&lesson.id));
        let after = left
            .iter()
            .find(|(i, _)| here.is_some_and(|here| *i > here));
        let next = after.or(left.first())?;
        Some((next.0, next.1.title.as_str()))
    }

    /// What the page says once every step is done.
    pub(super) fn lesson_end(&mut self, ui: &mut Ui, on: &Playing) {
        let completed = self.completed_lessons();
        let lessons = self.tips.lessons.usable();
        let (mut all, mut done) = (0, 0);
        for (_, lesson) in lessons {
            all += 1;
            done += usize::from(completed.contains(&lesson.id));
        }
        ui.horizontal_top(|ui| {
            let size = Vec2::splat(DISC * 2. + 4.);
            let (area, _) = ui.allocate_exact_size(size, Sense::hover());
            let now = ui.input(|i| i.time);
            let since = on.ended.get().unwrap_or(now);
            on.ended.set(Some(since));
            burst(ui, area.center(), ((now - since) / BURST) as f32);
            ui.vertical(|ui| {
                text(
                    ui,
                    &self.words(&on.lesson().finished),
                    TEXT_SIZE,
                    theme::text(),
                );
                if on.detail == Detail::Goal {
                    text(ui, "And without the steps.", TEXT_SIZE, theme::text());
                }
                if all > 1 && !on.lesson().from_ai {
                    let count = format!("{done} of {all} lessons done");
                    text(ui, &count, SMALL, theme::weak_text());
                }
            });
        });
    }
}

/// The tick in its disc, with dots flying off it while `age` is under 1.
fn burst(ui: &Ui, center: Pos2, age: f32) {
    let painter = ui.painter();
    let ink = theme::orange();
    let grown = (age * 3.).clamp(0., 1.);
    painter.circle_filled(center, DISC * grown, ink);
    let points = [vec2(-7., 0.5), vec2(-2., 5.5), vec2(7., -5.)];
    let points = points.map(|v| center + v * grown);
    let line = Stroke::new(3_f32, theme::panel());
    painter.add(Shape::line(points.into(), line));
    if age >= 1. {
        return;
    }
    let far = 1. - (1. - age).powi(3);
    for dot in 0..DOTS {
        let way = Vec2::angled(dot as f32 / DOTS as f32 * std::f32::consts::TAU);
        let reach = if dot % 2 == 0 { FLIES } else { FLIES * 0.65 };
        let at = center + way * (DISC + far * reach);
        painter.circle_filled(at, 2.5, ink.gamma_multiply(1. - age));
    }
    ui.ctx().request_repaint();
}
