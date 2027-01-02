//! The lessons in the Tips window and panel: the Tips and Lessons buttons
//! along the top, the list, and the lesson that is on.
use super::lesson::{Detail, Lesson, Line};
use super::lesson_play::{Did as Play, Playing};
use super::tip::with_keys;
use super::ui::record;
use super::{Did, View};
use crate::controls::unavailable::{Gate, unless};
use crate::*;

/// The Tips and Lessons buttons' row.
pub(super) const TOP_ROW: f32 = 34.;
const GAP: f32 = 8.;
const TITLE_SIZE: f32 = 18.;
pub(super) const TEXT_SIZE: f32 = 14.;
/// The tick, or the step's number.
const MARK: f32 = 18.;
/// A lesson's picture in the list; the file is twice as large.
pub(super) const PICTURE: Vec2 = vec2(96., 64.);
const ROUND: f32 = 4.;
const FROM_AI: &str = "Written by AI just now, not part of Operandi. It can be wrong.";

impl Operandi {
    /// Whether there is anything beside the tips to choose.
    pub(super) fn has_lessons(&self) -> bool {
        self.tips.lessons.on.is_some() || self.tips.lessons.usable().next().is_some()
    }

    /// Tips and Lessons, in `row`.
    pub(super) fn tips_or_lessons(&self, ui: &mut Ui, row: Rect) -> Option<Did> {
        let mut did = None;
        let mut ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(row)
                .layout(egui::Layout::left_to_right(Align::Center)),
        );
        let lessons = if self.tips.lessons.on.is_some() {
            View::Lesson
        } else {
            View::Lessons
        };
        for (name, view) in [("Tips", View::Tip), ("Lessons", lessons)] {
            let on = (self.tips.view == View::Tip) == (view == View::Tip);
            let button = theme::lit::label(&mut ui, on, name);
            record(name, button.rect);
            if button.clicked() {
                did = Some(Did::View(view));
            }
        }
        did
    }

    /// The list, or the lesson that is on, `width` wide.
    pub(super) fn lessons_page(&mut self, ui: &mut Ui, width: f32) -> Option<Did> {
        ui.set_width(width);
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        ui.add_space(4.);
        let did = match self.tips.lessons.on.take() {
            Some(on) if self.tips.view == View::Lesson => {
                let did = self.lesson_page(ui, &on);
                self.tips.lessons.on = Some(on);
                did
            }
            on => {
                self.tips.lessons.on = on;
                self.lesson_list(ui)
            }
        };
        ui.add_space(GAP);
        did.map(Did::Lesson)
    }

    pub(super) fn words(&self, text: &str) -> String {
        with_keys(text, |action| self.tip_key(action))
    }

    fn lesson_list(&mut self, ui: &mut Ui) -> Option<Play> {
        let mut did = None;
        let completed = self.completed_lessons();
        let lessons: Vec<(usize, &Lesson)> = self.tips.lessons.usable().collect();
        let levels = lessons.iter().any(|(_, l)| l.level != lessons[0].1.level);
        let mut level = None;
        for (i, lesson) in lessons {
            if levels && level != Some(lesson.level) {
                level = Some(lesson.level);
                text(ui, lesson.level.label(), SMALL, theme::weak_text());
            }
            card(ui, theme::control(), |ui| {
                ui.horizontal_top(|ui| {
                    self.lesson_picture(ui, i, lesson);
                    ui.vertical(|ui| {
                        ui.horizontal_top(|ui| {
                            if completed.contains(&lesson.id) {
                                let (mark, _) =
                                    ui.allocate_exact_size(Vec2::splat(MARK), Sense::hover());
                                tick(ui, mark);
                            }
                            text(ui, &self.words(&lesson.title), TEXT_SIZE, theme::text());
                        });
                        text(ui, &self.words(&lesson.goal), SMALL, theme::weak_text());
                        let start = ui.button("Start Lesson");
                        record("start", start.rect);
                        if start.clicked() {
                            did = Some(Play::Start(i));
                        }
                    });
                });
            });
        }
        let note = "A lesson opens a practice scene of its own. Yours stays as it is.";
        text(ui, note, SMALL, theme::weak_text());
        did
    }

    /// The lesson's picture, if it has one and there is room beside it.
    fn lesson_picture(&mut self, ui: &mut Ui, place: usize, lesson: &Lesson) {
        let Some(bytes) = lesson.picture else {
            return;
        };
        if ui.available_width() < PICTURE.x * 2.5 {
            return;
        }
        let pictures = &mut self.tips.lessons.pictures;
        if !pictures.contains_key(&place)
            && let Ok(png) = eframe::icon_data::from_png_bytes(bytes)
        {
            let size = [png.width as usize, png.height as usize];
            let image = ColorImage::from_rgba_unmultiplied(size, &png.rgba);
            let name = format!("lesson {}", lesson.id);
            let smooth = egui::TextureOptions::LINEAR;
            pictures.insert(place, ui.ctx().load_texture(name, image, smooth));
        }
        let (area, _) = ui.allocate_exact_size(PICTURE, Sense::hover());
        if let Some(texture) = pictures.get(&place) {
            egui::Image::new(texture)
                .corner_radius(ROUND)
                .paint_at(ui, area);
        }
        record("picture", area);
    }

    fn lesson_page(&mut self, ui: &mut Ui, on: &Playing) -> Option<Play> {
        let lesson = on.lesson();
        let detail = on.detail;
        text(ui, &self.words(&lesson.title), TITLE_SIZE, theme::text());
        if lesson.from_ai {
            text(ui, FROM_AI, SMALL, theme::weak_text());
        }
        let mut did = None;
        if detail == Detail::Goal {
            text(
                ui,
                "Now try it without the steps.",
                TEXT_SIZE,
                theme::text(),
            );
            text(ui, &self.words(&lesson.goal), TEXT_SIZE, theme::text());
        } else {
            ui.horizontal_wrapped(|ui| {
                for choice in Detail::CHOICES {
                    let button = theme::lit::label(ui, detail == choice, choice.label());
                    record(choice.label(), button.rect);
                    if button.clicked() {
                        did = Some(Play::Detail(choice));
                    }
                }
            });
        }
        let here = self.in_lesson(on);
        did = did.or(self.lesson_lines(ui, lesson, detail, on.step(), here));
        let hint = on
            .hint
            .as_deref()
            .filter(|_| here && !on.showing() && !on.finished());
        if let Some(hint) = hint {
            text(ui, &self.words(hint), TEXT_SIZE, theme::error());
        }
        if on.finished() {
            ui.add_space(GAP);
            self.lesson_end(ui, on);
        } else if !on.note.is_empty() {
            text(ui, on.note, TEXT_SIZE, theme::text());
        }
        let next = on.finished().then(|| self.next_lesson(on)).flatten();
        let buttons = ui.horizontal_wrapped(|ui| {
            let mut add = |ui: &mut Ui, name, tip: &str, on: bool, play| {
                let why = unless(
                    on,
                    match play {
                        Play::GoTo(_) => "This is the first step",
                        _ => "What is left is already being shown",
                    },
                );
                let button = ui.gated(why, Button::new(name)).on_hover_text(tip);
                record(name, button.rect);
                if button.clicked() {
                    did = Some(play);
                }
            };
            if !here {
                let tip = "Opens the lesson's practice scene again";
                add(ui, "Back to Practice", tip, true, Play::Return);
            } else if on.finished() {
                if let Some((place, title)) = &next {
                    let tip = format!("Starts \"{}\"", self.words(title));
                    add(ui, "Next Lesson", &tip, true, Play::Start(*place));
                }
                if detail != Detail::Goal {
                    let tip = "Starts it again with only the goal to go by";
                    add(ui, "Try It Without Steps", tip, true, Play::GoalRound);
                }
                let tip = "Starts this lesson from the beginning";
                add(ui, "Do It Again", tip, true, Play::Again);
            } else if on.showing() {
                let more = on.more_to_show();
                let tip = "Goes straight on to showing the next step";
                add(ui, "Next Step", tip, more, Play::ShowNext);
                let tip = "Shows all the steps that are left, then undoes them";
                add(ui, "Show the Rest", tip, more, Play::ShowRest);
                let tip = "Puts the scene back, for you to do the step";
                add(ui, "My Turn", tip, true, Play::MyTurn);
            } else if detail == Detail::Goal {
                let tip = "Shows the steps again, from where you are";
                add(
                    ui,
                    "Show the Steps",
                    tip,
                    true,
                    Play::Detail(Detail::Detailed),
                );
            } else {
                let tip = "Points at where this step happens";
                add(ui, "Show Me Where", tip, true, Play::ShowWhere);
                let tip = "Does this step once for you to see, then undoes it";
                add(ui, "Show Me", tip, true, Play::ShowMe);
                let tip = "Goes back to how the scene was before the step you did last";
                let back = Play::GoTo(on.done.saturating_sub(1));
                add(ui, "Previous Step", tip, on.done > 0, back);
                let tip = "Does this step for you and goes on to the next";
                add(ui, "Skip Step", tip, true, Play::Skip);
            }
            let tip = "Closes the practice scene and goes back to yours";
            let name = if on.finished() {
                "Back to My Scene"
            } else {
                "Stop Lesson"
            };
            add(ui, name, tip, true, Play::Stop);
        });
        self.keep_in_view(ui, on, buttons.response.rect);
        let main = ui.ctx().viewport_id() == egui::ViewportId::ROOT;
        let own = main && on.showing();
        self.tips.lessons.controls = own.then_some(buttons.response.rect);
        let note = if here {
            "This is a practice scene. Yours is untouched."
        } else {
            "The lesson waits in its practice scene."
        };
        text(ui, note, SMALL, theme::weak_text());
        did
    }

    /// Scrolls the page to its buttons when its words have changed, so they
    /// never end up under the edge of a low panel.
    fn keep_in_view(&mut self, ui: &mut Ui, on: &Playing, buttons: Rect) {
        #[cfg(test)]
        {
            self.tips.lessons.page = Some(ui.clip_rect());
        }
        let shows = (on.step(), on.showing(), on.hint.is_some(), on.note);
        let id = Id::new("lesson page shows");
        let before = ui.data_mut(|d| {
            let before = d.get_temp(id);
            d.insert_temp(id, shows);
            before
        });
        if before != Some(shows) {
            ui.scroll_to_rect_animation(buttons, None, egui::style::ScrollAnimation::none());
        }
    }

    /// The steps, with a tick on those done and the one to do now lit. A
    /// click on another goes to it.
    fn lesson_lines(
        &self,
        ui: &mut Ui,
        lesson: &Lesson,
        detail: Detail,
        done: usize,
        here: bool,
    ) -> Option<Play> {
        let mut did = None;
        ui.spacing_mut().item_spacing.y = 2.;
        let mut first = 0;
        for (
            n,
            Line {
                text: words,
                why,
                last,
            },
        ) in lesson.lines(detail).into_iter().enumerate()
        {
            let now = (first..=last).contains(&done);
            let id = ui.id().with(("lesson step", n));
            let other = here && !now;
            let hovered = ui.ctx().read_response(id).is_some_and(|r| r.hovered());
            let fill = if now {
                theme::control()
            } else if other && hovered {
                theme::control().gamma_multiply(0.5)
            } else {
                Color32::TRANSPARENT
            };
            let ink = if done < first {
                theme::weak_text()
            } else {
                theme::text()
            };
            let row = card(ui, fill, |ui| {
                ui.horizontal_top(|ui| {
                    let (mark, _) = ui.allocate_exact_size(Vec2::splat(MARK), Sense::hover());
                    if done > last {
                        tick(ui, mark);
                    } else {
                        let font = FontId::proportional(TEXT_SIZE);
                        let n = (n + 1).to_string();
                        let middle = Align2::CENTER_CENTER;
                        ui.painter().text(mark.center(), middle, n, font, ink);
                    }
                    ui.vertical(|ui| {
                        text(ui, &self.words(words), TEXT_SIZE, ink);
                        if now && !why.is_empty() {
                            text(ui, &self.words(why), SMALL, theme::weak_text());
                        }
                    });
                });
            });
            record(STEP_ROW, row);
            if other {
                let tip = if first < done {
                    "Goes back to this step"
                } else {
                    "Does the steps before this one for you"
                };
                if ui
                    .interact(row, id, Sense::click())
                    .on_hover_text(tip)
                    .clicked()
                {
                    did = Some(Play::GoTo(first));
                }
            }
            first = last + 1;
        }
        ui.spacing_mut().item_spacing.y = GAP;
        did
    }
}

const SMALL: f32 = 13.;
/// What a step's row is called in `RECTS`.
pub(super) const STEP_ROW: &str = "step";

pub(super) fn text(ui: &mut Ui, words: &str, size: f32, ink: Color32) {
    ui.add(egui::Label::new(egui::RichText::new(words).size(size).color(ink)).wrap());
}

/// A rounded box as wide as the page.
fn card(ui: &mut Ui, fill: Color32, inside: impl FnOnce(&mut Ui)) -> Rect {
    let frame = Frame::new()
        .fill(fill)
        .corner_radius(ROUND)
        .inner_margin(Margin::symmetric(8, 6));
    let shown = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 4.;
        inside(ui);
    });
    shown.response.rect
}

fn tick(ui: &Ui, area: Rect) {
    let points = [vec2(-5., 0.), vec2(-1.5, 4.), vec2(5., -4.)].map(|v| area.center() + v);
    let line = Stroke::new(2_f32, theme::orange());
    ui.painter().add(Shape::line(points.into(), line));
}
