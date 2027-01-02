//! Find's window: the search field, its tabs, the rows and the footer.
use super::results::{Pick, Row, Section};
use super::{Open, Scope};
use crate::icons;
use crate::tree_list::RowIcon;
use crate::*;

pub(crate) const WIDTH: f32 = 420.;
const MARGIN: f32 = 6.;
const ROW: f32 = 24.;
const ROW_ICON: f32 = 20.;
const HEADER: f32 = 20.;
/// The list scrolls past this height (about fifteen rows).
const LIST_HEIGHT: f32 = 380.;
/// Room for the clear button inside the field (UIC-324).
const CLEAR_WIDTH: i8 = 20;
/// The tallest the window gets, to keep it on screen where it opens.
const FULL_HEIGHT: f32 = LIST_HEIGHT + 110.;

/// The keys Find takes before its text field sees them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pressed {
    Close,
    Step(isize),
    Tab {
        back: bool,
    },
    /// Enter; with Shift, `framed`: a command is pointed at, not run.
    Take {
        framed: bool,
    },
}

/// 12345 as "12,345".
pub(super) fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    out
}

#[cfg(test)]
thread_local! {
    /// Where things were drawn last frame, by name, for tests to click.
    pub(super) static RECTS: std::cell::RefCell<Vec<(String, Rect)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}
#[cfg(test)]
fn record(name: &str, rect: Rect) {
    RECTS.with(|r| r.borrow_mut().push((name.to_owned(), rect)));
}
#[cfg(not(test))]
fn record(_: &str, _: Rect) {}

impl Operandi {
    /// Each frame: the open window and what was picked in it. Returns where
    /// it is, so the views leave its clicks alone.
    pub(crate) fn find_frame(&mut self, ctx: &Context) -> Option<Rect> {
        self.return_found_selection(false);
        if self.has_modal() || self.pie.is_some() {
            self.panel_popovers.find.open = None;
        }
        let mut open = self.panel_popovers.find.open.take()?;
        #[cfg(test)]
        RECTS.with(|r| r.borrow_mut().clear());
        let pressed = self.find_keys(ctx);
        if pressed == Some(Pressed::Close) {
            return None;
        }
        if let Some(Pressed::Tab { back }) = pressed {
            open.scope = open.scope.next(back);
        }
        self.refresh_find(&mut open);
        if let Some(Pressed::Step(by)) = pressed {
            step(&mut open, by);
        }
        let at = *open.at.get_or_insert_with(|| opening_place(ctx));
        let mut picked = None;
        let area = egui::Area::new(Id::new("find-window"))
            .order(egui::Order::Foreground)
            .fixed_pos(at)
            .fade_in(false)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style())
                    .fill(theme::popup_fill())
                    .inner_margin(MARGIN)
                    .show(ui, |ui| {
                        ui.set_width(WIDTH - 2. * MARGIN);
                        picked = self.find_body(ui, &mut open);
                    });
            });
        let rect = area.response.rect;
        record("window", rect);
        if let Some(Pressed::Take { framed }) = pressed {
            // What was typed this same frame decides what Enter takes.
            self.refresh_find(&mut open);
            let marked = open.results.pickable().nth(open.marked);
            picked = marked.map(|r| (r.pick, framed));
        }
        if let Some((pick, framed)) = picked
            && self.find_pick(&mut open, pick, framed)
        {
            return Some(rect);
        }
        let outside = ctx.input(|i| {
            i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !rect.contains(p))
        });
        // Picking may have run something that opened Find anew.
        if !outside {
            self.panel_popovers.find.open.get_or_insert(open);
        }
        Some(rect)
    }

    /// Takes Find's own keys, and its shortcut, which closes it.
    fn find_keys(&self, ctx: &Context) -> Option<Pressed> {
        let chord = self.shortcut_binding(super::ACTION);
        let mut pressed = None;
        ctx.input_mut(|i| {
            i.events.retain(|event| {
                let Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                else {
                    return true;
                };
                let plain = modifiers.is_none();
                let shift = modifiers.shift_only();
                let own = match key {
                    Key::Escape => Pressed::Close,
                    _ if chord.is_some_and(|c| input::matches_chord(c, *key, *modifiers)) => {
                        Pressed::Close
                    }
                    Key::ArrowDown if plain => Pressed::Step(1),
                    Key::ArrowUp if plain => Pressed::Step(-1),
                    Key::Tab if plain || shift => Pressed::Tab { back: shift },
                    Key::Enter if plain || shift => Pressed::Take { framed: shift },
                    _ => return true,
                };
                // Closing wins; otherwise the last key of the frame does.
                if pressed != Some(Pressed::Close) {
                    pressed = Some(own);
                }
                false
            });
        });
        pressed
    }

    fn find_body(&mut self, ui: &mut Ui, open: &mut Open) -> Option<(Pick, bool)> {
        self.find_field(ui, open);
        ui.horizontal(|ui| {
            for scope in Scope::ALL {
                let tab = theme::lit::label(ui, open.scope == scope, scope.label());
                record(scope.label(), tab.rect);
                if tab.clicked() {
                    open.scope = scope;
                }
            }
        });
        // The typed letters and a clicked tab show at once, not a frame late.
        self.refresh_find(open);
        let words = super::search::words(&open.text);
        let mut picked = None;
        egui::ScrollArea::vertical()
            .id_salt("find-rows")
            .max_height(LIST_HEIGHT)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.;
                let mut index = 0;
                for section in &open.results.sections {
                    section_header(ui, section);
                    for row in &section.rows {
                        let at = row.why.is_none().then_some(index);
                        let marked = at == Some(open.marked);
                        let picture = row.picture.as_deref();
                        let picture = picture.and_then(|p| self.workbench_icon(ui.ctx(), p));
                        let extra = extra_button(open, row.pick);
                        let done = find_row(ui, row, picture, marked, &words, extra);
                        if let Some(at) = at {
                            index += 1;
                            // Moving the pointer marks; one lying still
                            // doesn't take the mark from the arrow keys.
                            let moved = ui.input(|i| i.pointer.is_moving());
                            if done.hovered && moved {
                                open.marked = at;
                            }
                        }
                        if marked && open.follow {
                            ui.scroll_to_rect(done.rect, None);
                        }
                        picked = picked.or(done.picked.map(|framed| (row.pick, framed)));
                    }
                }
                open.follow = false;
                if open.results.sections.is_empty() {
                    ui.add_space(6.);
                    let text = format!("Nothing matches “{}”", open.text.trim());
                    ui.label(egui::RichText::new(text).color(theme::weak_text()));
                    ui.add_space(6.);
                }
            });
        ui.separator();
        let text = egui::RichText::new(footer(open)).color(theme::weak_text());
        ui.label(text.size(crate::typography::STANDARD_SIZE - 1.));
        picked
    }

    /// The search field. It keeps the keyboard while Find is open. Not
    /// registered with numeric_tab: Tab switches the tabs here.
    fn find_field(&mut self, ui: &mut Ui, open: &mut Open) {
        let mut margin = egui::Margin::symmetric(6, 4);
        margin.right += CLEAR_WIDTH;
        let field = ui.add(
            crate::controls::field_edit::singleline(&mut open.text)
                .id(Id::new("find-text"))
                .hint_text("Find a command or item")
                .margin(margin)
                .lock_focus(true)
                .desired_width(ui.available_width() - 12. - f32::from(CLEAR_WIDTH)),
        );
        self.text_editors.insert(field.id);
        record("field", field.rect);
        if !open.text.is_empty() {
            let mut rect = field.rect;
            rect.min.x = rect.max.x - f32::from(CLEAR_WIDTH);
            let clear = ui
                .place(rect, Button::new("×").small().frame_when_inactive(false))
                .on_hover_text("Clear Search"); // UIC-324
            record("clear", clear.rect);
            if clear.clicked() {
                open.text.clear();
            }
        }
        if !field.has_focus() {
            field.request_focus();
        }
    }
}

/// Beside the pointer, moved in where the window would leave the screen.
fn opening_place(ctx: &Context) -> Pos2 {
    let screen = ctx.content_rect();
    let at = ctx
        .input(|i| i.pointer.latest_pos())
        .unwrap_or(screen.center() - vec2(WIDTH, FULL_HEIGHT) / 2.);
    let last = screen.max - vec2(WIDTH, FULL_HEIGHT);
    pos2(
        at.x.min(last.x).max(screen.left()),
        at.y.min(last.y).max(screen.top()),
    )
}

/// Moves the mark, round the ends.
fn step(open: &mut Open, by: isize) {
    let count = open.results.pickable().count() as isize;
    if count > 0 {
        open.marked = (open.marked as isize + by).rem_euclid(count) as usize;
        open.follow = true;
    }
}

/// What Enter does now, and how many items matched.
fn footer(open: &Open) -> String {
    let does = match open.results.pickable().nth(open.marked).map(|r| r.pick) {
        None => "Esc closes",
        Some(Pick::Command(i)) if open.commands[i].window => "Enter runs it",
        Some(Pick::Command(_)) => "Enter runs it, Shift+Enter shows where it is",
        Some(Pick::Convert(..)) => "Enter converts and runs it, Shift+Enter shows where it is",
        Some(Pick::Item(_)) => "Enter selects it, Shift+Enter also frames it",
        Some(Pick::Shader(_) | Pick::Named(_)) => "Enter selects it",
        Some(Pick::More(_)) => "Enter shows them",
    };
    match open.results.items {
        Some((found, all)) => {
            format!("{does} · {} of {} items", grouped(found), grouped(all))
        }
        None => does.into(),
    }
}

/// A row's second button: its name, its tip and its width.
type Extra = Option<(&'static str, &'static str, f32)>;

fn extra_button(open: &Open, pick: Pick) -> Extra {
    match pick {
        Pick::Item(_) => Some(("Frame", "Select it and frame it in the view", 48.)),
        // A panel, layout or file is opened, and has no button to find.
        Pick::Command(i) | Pick::Convert(i, _) => (!open.commands[i].window).then_some((
            "Show Me Where",
            "Point at its button, without running it",
            104.,
        )),
        _ => None,
    }
}

fn section_header(ui: &mut Ui, section: &Section) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER), Sense::hover());
    record(&section.title, rect);
    let font = crate::typography::standard_font();
    let painter = ui.painter();
    let title = painter.text(
        rect.left_center() + vec2(2., 0.),
        Align2::LEFT_CENTER,
        &section.title,
        font.clone(),
        theme::weak_text(),
    );
    painter.text(
        pos2(title.right() + 8., rect.center().y),
        Align2::LEFT_CENTER,
        &section.gives,
        font,
        theme::text(),
    );
}

/// What one row did this frame.
struct Done {
    rect: Rect,
    hovered: bool,
    /// Picked, and whether by its second button or with Shift.
    picked: Option<bool>,
}

fn find_row(
    ui: &mut Ui,
    row: &Row,
    picture: Option<TextureId>,
    marked: bool,
    words: &[String],
    extra: Extra,
) -> Done {
    let live = row.why.is_none();
    let sense = if live { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), sense);
    record(&format!("{}|{}", row.name, row.kind), rect);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, live, row.name.as_str())
    });
    let response = crate::unavailable::explain(response, row.why.as_deref());
    if !ui.is_rect_visible(rect) {
        return Done {
            rect,
            hovered: false,
            picked: None,
        };
    }
    let ink = match (live, marked) {
        (false, _) => theme::disabled_text(),
        (true, true) => ui.visuals().selection.stroke.color,
        (true, false) => theme::text(),
    };
    if marked {
        let fill = ui.visuals().selection.bg_fill;
        ui.painter().rect_filled(rect, 2., fill);
    } else if live {
        ui.painter().rect_filled(rect, 2., theme::control());
    }
    let icon = Rect::from_center_size(
        pos2(rect.left() + 4. + ROW_ICON / 2., rect.center().y),
        Vec2::splat(ROW_ICON),
    );
    match picture {
        Some(picture) => {
            let uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
            let tint = if live {
                Color32::WHITE
            } else {
                Color32::WHITE.gamma_multiply(0.4)
            };
            ui.painter().image(picture, icon, uv, tint);
        }
        None => paint_icon(ui, icon, &row.icon, live),
    }

    let mut framed = false;
    let mut right = rect.right() - 6.;
    // A greyed row can't be marked, but where its button is still helps.
    let pointed = !live && response.contains_pointer();
    if let Some((name, tip, width)) = extra.filter(|_| marked || pointed) {
        let size = vec2(width, ROW - 4.);
        let button = Rect::from_min_size(pos2(right - size.x, rect.top() + 2.), size);
        let frame = ui
            .place(button, Button::new(name).small())
            .on_hover_text(tip);
        record(name, button);
        framed = frame.clicked();
        right = button.left() - 6.;
    }
    let weak = if marked { ink } else { theme::weak_text() };
    let weak = if live { weak } else { ink };
    let font = crate::typography::standard_font();
    let note = row.why.as_deref().unwrap_or(&row.note);
    let left = icon.right() + 6.;
    if !note.is_empty() {
        // A long reason leaves the name at least half the row.
        let room = (right - left) * 0.62;
        let note = crate::button_variants::fit_label(ui, note, &font, room);
        let drawn = ui.painter().text(
            pos2(right, rect.center().y),
            Align2::RIGHT_CENTER,
            note,
            font.clone(),
            weak,
        );
        right = drawn.left() - 8.;
    }
    let name = crate::button_variants::fit_label(ui, &row.name, &font, right - left);
    let cut = name != row.name;
    let words = match row.pick {
        Pick::More(_) => &[],
        _ => words,
    };
    let galley = ui.painter().layout_job(name_job(&name, words, &font, ink));
    let width = galley.size().x;
    let top = rect.center().y - galley.size().y / 2.;
    ui.painter().galley(pos2(left, top), galley, ink);
    let after = left + width + 8.;
    if live && !row.kind.is_empty() && after < right {
        let kind = crate::button_variants::fit_label(ui, &row.kind, &font, right - after);
        let at = pos2(after, rect.center().y);
        ui.painter().text(at, Align2::LEFT_CENTER, kind, font, weak);
    }
    let clicked = response.clicked();
    let shift = ui.input(|i| i.modifiers.shift);
    let hovered = response.hovered();
    if cut {
        response.on_hover_text(&row.name);
    }
    Done {
        rect,
        hovered,
        picked: (clicked || framed).then_some(framed || shift),
    }
}

/// The name with its matched letters underlined.
fn name_job(name: &str, words: &[String], font: &FontId, ink: Color32) -> egui::text::LayoutJob {
    let plain = egui::TextFormat::simple(font.clone(), ink);
    let hit = egui::TextFormat {
        underline: Stroke::new(1.0f32, ink),
        ..plain.clone()
    };
    let mut job = egui::text::LayoutJob::default();
    let mut from = 0;
    for r in super::search::matched(name, words) {
        job.append(&name[from..r.start], 0., plain.clone());
        job.append(&name[r.clone()], 0., hit.clone());
        from = r.end;
    }
    job.append(&name[from..], 0., plain);
    job
}

fn paint_icon(ui: &Ui, rect: Rect, icon: &RowIcon, live: bool) {
    match icon {
        RowIcon::Icon(icon) if live => icons::paint(ui, rect, *icon),
        RowIcon::Icon(icon) => icons::paint_faded(ui, rect, *icon),
        RowIcon::Operation(icon) => icons::paint_role(ui, rect, *icon, true),
        RowIcon::Locator(glyph) => {
            crate::camera_light_ui::paint_glyph(ui, rect, *glyph, theme::workspace::field_text());
        }
        RowIcon::Letter(_) | RowIcon::None => {}
    }
}
