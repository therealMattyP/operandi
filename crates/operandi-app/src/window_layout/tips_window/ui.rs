//! The Tips window's picture, text and bottom row, and the same in the
//! Tips panel, fitted to its width.
use super::lesson_ui::TOP_ROW;
use super::tip::{PICTURE, PictureKey, Tip, key_words, with_keys};
use super::{Did, Open, View};
use crate::floating::OsWindow;
use crate::*;

/// The title and text under the picture.
pub(super) const TEXT_HEIGHT: f32 = 104.;
/// The bottom row.
const ROW_HEIGHT: f32 = 48.;
const SIZE: Vec2 = vec2(PICTURE.x, TOP_ROW + PICTURE.y + TEXT_HEIGHT + ROW_HEIGHT);
/// The window while a lesson is on, and the smallest it can be made.
pub(super) const LESSON_SIZE: Vec2 = vec2(340., 470.);
const LESSON_MIN: Vec2 = vec2(260., 300.);
/// From the 3D view's top left corner to it: under the view's own controls.
pub(super) const LESSON_AT: Vec2 = vec2(12., 44.);
const MARGIN: f32 = 24.;
/// The panel's own, smaller margin.
const PANEL_MARGIN: f32 = 12.;
/// Above the title.
const TEXT_TOP: f32 = 12.;
const TITLE_SIZE: f32 = 18.;
const TEXT_SIZE: f32 = 14.;
const TRY_SIZE: Vec2 = vec2(72., 26.);
const ARROW_SIZE: Vec2 = vec2(36., 26.);
/// "1 of 4", between the arrows.
const COUNTER_WIDTH: f32 = 64.;
/// Both arrows and the counter.
const ARROWS_WIDTH: f32 = COUNTER_WIDTH + 2. * ARROW_SIZE.x;
/// Between what shares a row in the panel.
const GAP: f32 = 8.;
/// The narrowest panel row that holds everything, as in the window.
const ONE_ROW: f32 = 480.;
/// A key's text shrinks with the picture, but stays readable.
const SMALLEST_KEY: f32 = 0.65;
/// The link to the project's page, at the right of the title.
const STAR: &str = "Star Us on GitHub";
const STAR_TIP: &str = "Opens Operandi's page on GitHub in your browser";
const STAR_SIZE: f32 = 12.;
const HIDE_TIP: &str =
    "Big news still shows once after an update. Help > Tips opens this any time.";

/// The window `view` shows in. A lesson has a smaller one of its own, clear
/// of the scene it is about.
pub(super) fn window_id(view: View) -> egui::ViewportId {
    egui::ViewportId::from_hash_of(if view == View::Lesson {
        "operandi-lesson-window"
    } else {
        "operandi-tips-window"
    })
}

#[cfg(test)]
thread_local! {
    /// Where things were drawn last frame, by name, for tests to click.
    pub(super) static RECTS: std::cell::RefCell<Vec<(&'static str, Rect)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}
#[cfg(test)]
pub(super) fn record(name: &'static str, rect: Rect) {
    RECTS.with(|r| r.borrow_mut().push((name, rect)));
}
#[cfg(not(test))]
pub(super) fn record(_: &'static str, _: Rect) {}

impl Operandi {
    /// Draws the window. Returns what was done in it, and its place in the
    /// main window when the system tells.
    pub(super) fn draw_tips(
        &mut self,
        ctx: &Context,
        open: &mut Open,
    ) -> (Option<Did>, Option<Rect>) {
        #[cfg(test)]
        RECTS.with(|r| r.borrow_mut().clear());
        let main = ctx.input(|i| i.viewport().inner_rect);
        // Middle of the main window (UIC-334).
        let id = window_id(self.tips.view);
        let (size, min_size, position) = if self.tips.view == View::Lesson {
            let view = self.viewport_rect.min.to_vec2() + LESSON_AT;
            (LESSON_SIZE, LESSON_MIN, main.map(|r| r.min + view))
        } else {
            (SIZE, SIZE, main.map(|r| r.center() - SIZE / 2.))
        };
        let spec = OsWindow {
            id,
            title: if open.news_only {
                "New in This Update"
            } else {
                "Tips"
            }
            .into(),
            size: size.into(),
            position: position.map(Into::into),
            min_size: min_size.into(),
        };
        if std::mem::take(&mut open.raise) {
            ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Focus);
        }
        let mut did = None;
        let shown = self.os_window(ctx, spec, |app, ctx| {
            // Before the app's own shortcuts see them.
            // In a lesson they are the practice scene's: Esc drops its tool.
            if app.tips.view != View::Lesson {
                did = keys(ctx, app.tips.view == View::Tip);
            }
            let clicked = CentralPanel::default()
                .frame(Frame::new().fill(theme::panel()))
                .show(ctx, |ui| app.tips_page(ui, open));
            did = did.or(clicked.inner);
        });
        if !shown.open {
            did = Some(Did::Close);
        }
        let place = shown
            .position
            .zip(main)
            .map(|(at, main)| Rect::from_min_size(Pos2::from(at) - main.min.to_vec2(), size));
        (did, place)
    }

    /// The Tips panel: the picture as wide as the panel, up to its own
    /// size, and everything else under it. It scrolls when it is short.
    pub(super) fn draw_tips_panel(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        open: &mut Open,
    ) -> Option<Did> {
        #[cfg(test)]
        RECTS.with(|r| r.borrow_mut().clear());
        let tip = &Tip::all()[open.page()];
        let width = area.width() - crate::window_layout::form::layout::scroll_bar_room(ui);
        let width = width.max(1.);
        let scroll = ScrollArea::vertical()
            .id_salt("tips-panel")
            .auto_shrink([false, false]);
        let shown = scroll.show(ui, |ui| {
            let mut chosen = None;
            if self.has_lessons() {
                let (top, _) = ui.allocate_exact_size(vec2(width, TOP_ROW), Sense::hover());
                chosen = self.tips_or_lessons(ui, top.shrink2(vec2(PANEL_MARGIN, 0.)));
            }
            if self.tips.view != View::Tip {
                let inner = width - 2. * PANEL_MARGIN;
                let margin = Margin::symmetric(PANEL_MARGIN as i8, 0);
                let frame = Frame::new().inner_margin(margin);
                let page = frame.show(ui, |ui| self.lessons_page(ui, inner));
                return chosen.or(page.inner);
            }
            let height = PICTURE.y * (width / PICTURE.x).min(1.);
            let (band, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            self.tip_picture(ui, band, open, tip);
            let inner = width - 2. * PANEL_MARGIN;
            let margin = Margin::symmetric(PANEL_MARGIN as i8, 0);
            let text = Frame::new().inner_margin(margin).show(ui, |ui| {
                ui.set_width(inner);
                self.tip_words(ui, tip);
                let star = star(ui);
                star.or(panel_rows(ui, inner, open, tip))
            });
            chosen.or(text.inner)
        });
        shown.inner
    }

    /// The window's page: a tip, the lessons or the one that is on.
    fn tips_page(&mut self, ui: &mut Ui, open: &mut Open) -> Option<Did> {
        let area = ui.max_rect();
        let (top, page) = area.split_top_bottom_at_y(area.top() + TOP_ROW);
        let chosen = if self.has_lessons() && !open.news_only {
            self.tips_or_lessons(ui, top.shrink2(vec2(16., 0.)))
        } else {
            None
        };
        if self.tips.view == View::Tip {
            return chosen.or(self.tip_page(ui, page, open));
        }
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(page));
        let scroll = ScrollArea::vertical()
            .id_salt("lessons-page")
            .auto_shrink([false, false]);
        let inner = scroll.show(&mut ui, |ui| {
            let margin = Margin::symmetric(16, 0);
            let frame = Frame::new().inner_margin(margin);
            let width = page.width() - 32.;
            frame.show(ui, |ui| self.lessons_page(ui, width)).inner
        });
        chosen.or(inner.inner)
    }

    fn tip_page(&self, ui: &mut Ui, area: Rect, open: &mut Open) -> Option<Did> {
        let tip = &Tip::all()[open.page()];
        let row = Rect::from_min_max(pos2(area.left(), area.bottom() - ROW_HEIGHT), area.max);
        let text = Rect::from_min_max(pos2(area.left(), row.top() - TEXT_HEIGHT), row.right_top());
        let picture = Rect::from_min_max(area.min, text.right_top());
        self.tip_picture(ui, picture, open, tip);
        let text = text.shrink2(vec2(MARGIN, 0.));
        self.tip_text(ui, text, tip);
        let star = star_link(ui, text);
        ui.painter().hline(
            row.x_range(),
            row.top(),
            Stroke::new(1_f32, theme::border()),
        );
        bottom_row(ui, row.shrink2(vec2(16., 0.)), open, tip).or(star)
    }

    fn tip_picture(&self, ui: &Ui, area: Rect, open: &mut Open, tip: &Tip) {
        ui.painter()
            .rect_filled(area, 0., theme::workspace::tab_strip());
        let scale = (area.width() / PICTURE.x).min(1.);
        let at = Rect::from_center_size(area.center(), PICTURE * scale);
        let page = open.page();
        if !open.pictures.contains_key(&page)
            && let Ok(png) = eframe::icon_data::from_png_bytes(tip.picture)
        {
            let size = [png.width as usize, png.height as usize];
            let image = ColorImage::from_rgba_unmultiplied(size, &png.rgba);
            let name = format!("tip {}", tip.id);
            let texture = ui
                .ctx()
                .load_texture(name, image, egui::TextureOptions::LINEAR);
            open.pictures.insert(page, texture);
        }
        if let Some(texture) = open.pictures.get(&page) {
            egui::Image::new(texture).paint_at(ui, at);
        }
        for key in &tip.keys {
            let words = key.fixed.clone().or_else(|| self.tip_key(&key.action));
            draw_key(ui, at, key, words.as_deref());
        }
    }

    fn tip_text(&self, ui: &mut Ui, area: Rect, tip: &Tip) {
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(area));
        self.tip_words(&mut ui, tip);
    }

    /// The title and the text.
    fn tip_words(&self, ui: &mut Ui, tip: &Tip) {
        let words = |text: &str| with_keys(text, |action| self.tip_key(action));
        ui.spacing_mut().item_spacing.y = 6.;
        ui.add_space(TEXT_TOP);
        ui.label(
            egui::RichText::new(words(&tip.title))
                .size(TITLE_SIZE)
                .color(theme::text()),
        );
        record("title", ui.min_rect());
        ui.label(
            egui::RichText::new(words(&tip.text))
                .size(TEXT_SIZE)
                .color(theme::text()),
        );
        record("text", ui.min_rect());
    }

    /// The key the user has for `action`, in words.
    pub(super) fn tip_key(&self, action: &str) -> Option<String> {
        self.shortcut_binding(action)
            .map(|binding| key_words(binding, cfg!(target_os = "macos")))
    }
}

/// Takes the window's own keys: Esc, and the arrows where a tip shows.
fn keys(ctx: &Context, tip: bool) -> Option<Did> {
    ctx.input_mut(|i| {
        let mut pressed = |key| i.consume_key(Modifiers::NONE, key);
        if pressed(Key::Escape) {
            Some(Did::Close)
        } else if tip && pressed(Key::ArrowLeft) {
            Some(Did::Step { back: true })
        } else if tip && pressed(Key::ArrowRight) {
            Some(Did::Step { back: false })
        } else {
            None
        }
    })
}

/// A quiet link in the same corner on every tip.
fn star_link(ui: &mut Ui, area: Rect) -> Option<Did> {
    let mut corner = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(Rect::from_min_max(area.min + vec2(0., TEXT_TOP), area.max))
            .layout(egui::Layout::right_to_left(egui::Align::Min)),
    );
    star(&mut corner)
}

fn star(ui: &mut Ui) -> Option<Did> {
    let link = ui
        .link(
            egui::RichText::new(STAR)
                .size(STAR_SIZE)
                .color(theme::orange()),
        )
        .on_hover_text(STAR_TIP);
    record("star", link.rect);
    link.clicked().then_some(Did::Star)
}

/// Try It at the left, the arrows in the middle, the checkbox at the right.
fn bottom_row(ui: &mut Ui, area: Rect, open: &Open, tip: &Tip) -> Option<Did> {
    let tried = try_button(ui, area, tip, "Opens it beside this window");
    let hints = ["Previous tip (Left Arrow)", "Next tip (Right Arrow)"];
    let stepped = arrows(ui, area.center(), open, hints);
    let hidden = hide_box(ui, area, egui::Layout::right_to_left(Align::Center), open);
    tried.or(stepped).or(hidden)
}

/// The panel's bottom rows: one where it is wide enough, else the checkbox
/// goes under the buttons. The arrow keys stay the scene's.
fn panel_rows(ui: &mut Ui, width: f32, open: &Open, tip: &Tip) -> Option<Did> {
    let mut row = || {
        let size = vec2(width, ROW_HEIGHT - GAP);
        ui.allocate_exact_size(size, Sense::hover()).0
    };
    let first = row();
    let one_row = width >= ONE_ROW;
    // Too narrow for Try It beside the arrows: the arrows move down.
    let buttons = TRY_SIZE.x + GAP + ARROWS_WIDTH;
    let stepping = if tip.try_it.is_some() && width < buttons {
        row()
    } else {
        first
    };
    let center = if one_row {
        stepping.center()
    } else {
        stepping.right_center() - vec2(ARROWS_WIDTH / 2., 0.)
    };
    let (last, layout) = if one_row {
        (first, egui::Layout::right_to_left(Align::Center))
    } else {
        (row(), egui::Layout::left_to_right(Align::Center))
    };
    let tried = try_button(ui, first, tip, "Opens it over the 3D view");
    let stepped = arrows(ui, center, open, ["Previous tip", "Next tip"]);
    tried.or(stepped).or(hide_box(ui, last, layout, open))
}

fn try_button(ui: &mut Ui, area: Rect, tip: &Tip, beside: &str) -> Option<Did> {
    let what = tip.try_it?;
    let rect = Rect::from_center_size(
        pos2(area.left() + TRY_SIZE.x / 2., area.center().y),
        TRY_SIZE,
    );
    let button = ui
        .put(rect, egui::Button::new("Try It"))
        .on_hover_text(match what.width() {
            Some(_) => beside,
            None => "Shows it in the main window",
        });
    record("try", rect);
    button.clicked().then_some(Did::Try(what))
}

/// The arrows with "1 of 4" between them, around `center`.
fn arrows(ui: &mut Ui, center: Pos2, open: &Open, hints: [&str; 2]) -> Option<Did> {
    let mut did = None;
    let count = open.pages.len();
    if count > 1 {
        let away = (COUNTER_WIDTH + ARROW_SIZE.x) / 2.;
        for (name, back, tip) in [("back", true, hints[0]), ("forward", false, hints[1])] {
            let side = if back { -away } else { away };
            let rect = Rect::from_center_size(center + vec2(side, 0.), ARROW_SIZE);
            let button = ui.put(rect, egui::Button::new("")).on_hover_text(tip);
            draw_arrow(ui, rect.center(), back);
            record(name, rect);
            if button.clicked() {
                did = Some(Did::Step { back });
            }
        }
        ui.painter().text(
            center,
            Align2::CENTER_CENTER,
            format!("{} of {count}", open.at + 1),
            crate::typography::standard_font(),
            theme::text(),
        );
    }
    did
}

fn hide_box(ui: &mut Ui, area: Rect, layout: egui::Layout, open: &Open) -> Option<Did> {
    let mut hide = open.hide;
    let mut row = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(layout));
    let checkbox = row
        .checkbox(&mut hide, "Don't show this again")
        .on_hover_text(HIDE_TIP);
    record("hide", checkbox.rect);
    checkbox.changed().then_some(Did::Hide(hide))
}

fn draw_arrow(ui: &Ui, center: Pos2, back: bool) {
    let x = if back { 3. } else { -3. };
    let points = [vec2(x, -5.), vec2(-x, 0.), vec2(x, 5.)].map(|v| center + v);
    ui.painter().add(Shape::line(
        points.into(),
        Stroke::new(2_f32, theme::text()),
    ));
}

/// "Tap [Space]", or "[Option] + [Shift] + [Space]", around the key's place.
fn draw_key(ui: &Ui, picture: Rect, key: &PictureKey, words: Option<&str>) {
    let scale = picture.width() / PICTURE.x;
    let size = scale.max(SMALLEST_KEY);
    let gap = GAP * size;
    let pad = vec2(16., 5.) * size;
    /// A key is at least this wide.
    const NARROWEST: f32 = 34.;
    const RADIUS: f32 = 5.;
    /// How far a key that is up stands out.
    const RISE: f32 = 2.;
    let painter = ui.painter();
    let layout = |text: &str| {
        painter.layout_no_wrap(
            text.to_owned(),
            FontId::proportional(TEXT_SIZE * size),
            theme::text(),
        )
    };
    let words = words.unwrap_or("No Key Set");
    let mut parts = Vec::new();
    if !key.before.is_empty() {
        parts.push((layout(&key.before), false));
    }
    for (i, cap) in words.split('+').enumerate() {
        if i > 0 {
            parts.push((layout("+"), false));
        }
        parts.push((layout(cap), true));
    }
    let width = |(text, cap): &(std::sync::Arc<Galley>, bool)| {
        if *cap {
            (text.size().x + 2. * pad.x).max(NARROWEST * size)
        } else {
            text.size().x
        }
    };
    let total = parts.iter().map(width).sum::<f32>() + gap * (parts.len() - 1) as f32;
    let middle = picture.min + Vec2::from(key.at) * scale;
    let mut x = middle.x - total / 2.;
    for part in &parts {
        let wide = width(part);
        let (text, cap) = part;
        let rect = Rect::from_center_size(
            pos2(x + wide / 2., middle.y),
            vec2(wide, text.size().y + 2. * pad.y),
        );
        if *cap {
            let edge = Stroke::new(1_f32, theme::border());
            let fill = if key.down {
                theme::pressed()
            } else {
                painter.rect_filled(rect.translate(vec2(0., RISE)), RADIUS, theme::border());
                theme::control()
            };
            painter.rect(rect, RADIUS, fill, edge, egui::StrokeKind::Inside);
        }
        painter.galley(
            rect.center() - text.size() / 2.,
            text.clone(),
            theme::text(),
        );
        x += wide + gap;
    }
}
