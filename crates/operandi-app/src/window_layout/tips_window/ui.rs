//! The Tips window's picture, text and bottom row.
use super::tip::{PICTURE, PictureKey, Tip, key_words, with_keys};
use super::{Did, Open};
use crate::floating::OsWindow;
use crate::*;

/// The title and text under the picture.
pub(super) const TEXT_HEIGHT: f32 = 104.;
/// The bottom row.
const ROW_HEIGHT: f32 = 48.;
const SIZE: Vec2 = vec2(PICTURE.x, PICTURE.y + TEXT_HEIGHT + ROW_HEIGHT);
const MARGIN: f32 = 24.;
/// Above the title.
const TEXT_TOP: f32 = 12.;
const TITLE_SIZE: f32 = 18.;
const TEXT_SIZE: f32 = 14.;
const TRY_SIZE: Vec2 = vec2(72., 26.);
const ARROW_SIZE: Vec2 = vec2(36., 26.);
/// "1 of 4", between the arrows.
const COUNTER_WIDTH: f32 = 64.;
/// The link to the project's page, at the right of the title.
const STAR: &str = "Star Us on GitHub";
const STAR_TIP: &str = "Opens Operandi's page on GitHub in your browser";
const STAR_SIZE: f32 = 12.;
const HIDE_TIP: &str =
    "Big news still shows once after an update. Help > Tips opens this any time.";

pub(super) fn window_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("operandi-tips-window")
}

#[cfg(test)]
thread_local! {
    /// Where things were drawn last frame, by name, for tests to click.
    pub(super) static RECTS: std::cell::RefCell<Vec<(&'static str, Rect)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}
#[cfg(test)]
fn record(name: &'static str, rect: Rect) {
    RECTS.with(|r| r.borrow_mut().push((name, rect)));
}
#[cfg(not(test))]
fn record(_: &'static str, _: Rect) {}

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
        let position = main.map(|r| (r.center() - SIZE / 2.).into());
        let spec = OsWindow {
            id: window_id(),
            title: if open.news_only {
                "New in This Update"
            } else {
                "Tips"
            }
            .into(),
            size: SIZE.into(),
            position,
            min_size: SIZE.into(),
        };
        if std::mem::take(&mut open.raise) {
            ctx.send_viewport_cmd_to(window_id(), egui::ViewportCommand::Focus);
        }
        let mut did = None;
        let shown = self.os_window(ctx, spec, |app, ctx| {
            // Before the app's own shortcuts see them.
            did = keys(ctx);
            let clicked = CentralPanel::default()
                .frame(Frame::new().fill(theme::panel()))
                .show(ctx, |ui| app.tip_page(ui, open));
            did = did.or(clicked.inner);
        });
        if !shown.open {
            did = Some(Did::Close);
        }
        let place = shown
            .position
            .zip(main)
            .map(|(at, main)| Rect::from_min_size(Pos2::from(at) - main.min.to_vec2(), SIZE));
        (did, place)
    }

    fn tip_page(&self, ui: &mut Ui, open: &mut Open) -> Option<Did> {
        let tip = &Tip::all()[open.page()];
        let area = ui.max_rect();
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
        let at = Rect::from_center_size(area.center(), PICTURE);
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
            let words = self.tip_key(&key.action);
            draw_key(ui, at.min, key, words.as_deref());
        }
    }

    fn tip_text(&self, ui: &mut Ui, area: Rect, tip: &Tip) {
        let words = |text: &str| with_keys(text, |action| self.tip_key(action));
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(area));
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

/// Takes the window's own keys: the arrows and Esc.
fn keys(ctx: &Context) -> Option<Did> {
    ctx.input_mut(|i| {
        let mut pressed = |key| i.consume_key(Modifiers::NONE, key);
        if pressed(Key::Escape) {
            Some(Did::Close)
        } else if pressed(Key::ArrowLeft) {
            Some(Did::Step { back: true })
        } else if pressed(Key::ArrowRight) {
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
    let link = corner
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
    let mut did = None;
    if let Some(what) = tip.try_it {
        let rect = Rect::from_center_size(
            pos2(area.left() + TRY_SIZE.x / 2., area.center().y),
            TRY_SIZE,
        );
        let button = ui
            .put(rect, egui::Button::new("Try It"))
            .on_hover_text("Opens it beside this window");
        record("try", rect);
        if button.clicked() {
            did = Some(Did::Try(what));
        }
    }
    let count = open.pages.len();
    if count > 1 {
        let away = (COUNTER_WIDTH + ARROW_SIZE.x) / 2.;
        for (name, back, tip) in [
            ("back", true, "Previous tip (Left Arrow)"),
            ("forward", false, "Next tip (Right Arrow)"),
        ] {
            let side = if back { -away } else { away };
            let rect = Rect::from_center_size(area.center() + vec2(side, 0.), ARROW_SIZE);
            let button = ui.put(rect, egui::Button::new("")).on_hover_text(tip);
            draw_arrow(ui, rect.center(), back);
            record(name, rect);
            if button.clicked() {
                did = Some(Did::Step { back });
            }
        }
        ui.painter().text(
            area.center(),
            Align2::CENTER_CENTER,
            format!("{} of {count}", open.at + 1),
            crate::typography::standard_font(),
            theme::text(),
        );
    }
    let mut hide = open.hide;
    let mut right = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(area)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    let checkbox = right
        .checkbox(&mut hide, "Don't show this again")
        .on_hover_text(HIDE_TIP);
    record("hide", checkbox.rect);
    if checkbox.changed() {
        did = Some(Did::Hide(hide));
    }
    did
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
fn draw_key(ui: &Ui, picture: Pos2, key: &PictureKey, words: Option<&str>) {
    const GAP: f32 = 8.;
    const PAD: Vec2 = vec2(16., 5.);
    /// A key is at least this wide.
    const NARROWEST: f32 = 34.;
    const RADIUS: f32 = 5.;
    /// How far a key that is up stands out.
    const RISE: f32 = 2.;
    let painter = ui.painter();
    let layout = |text: &str| {
        painter.layout_no_wrap(
            text.to_owned(),
            FontId::proportional(TEXT_SIZE),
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
            (text.size().x + 2. * PAD.x).max(NARROWEST)
        } else {
            text.size().x
        }
    };
    let total = parts.iter().map(width).sum::<f32>() + GAP * (parts.len() - 1) as f32;
    let middle = picture + Vec2::from(key.at);
    let mut x = middle.x - total / 2.;
    for part in &parts {
        let wide = width(part);
        let (text, cap) = part;
        let rect = Rect::from_center_size(
            pos2(x + wide / 2., middle.y),
            vec2(wide, text.size().y + 2. * PAD.y),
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
        x += wide + GAP;
    }
}
