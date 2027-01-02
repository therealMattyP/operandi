//! Show Me Where (UIC-333): points at the button that runs a command. It
//! opens the tool bar tab the button is on, unfolds its section, scrolls to
//! it and draws a ring round it, with the rest of the window a little
//! darker. A command with no button on show gets its menu path in words.
//! The next click or key ends it, and does what it always does.
//!
//! The buttons tell it where they are: each calls `place_of` as it draws,
//! so a button inside a menu or a hold button points at that one, and a tool
//! bar in a window of its own gets the ring in that window.
use crate::app_menu::{Action, Entry, Menu, action_line};
use crate::form::command_form::{Form, FormRef};
use crate::toolbox::{Category, ToolSet};
use crate::window_layout::ghost_pointer::{self, ease};
use crate::window_layout::lesson_mark::Mark;
use crate::window_layout::mode_bar_overflow::ModeBarPart;
use crate::*;
use std::collections::VecDeque;

/// Frames a tab gets to draw the button before the next one is tried.
const FRAMES: u8 = 2;
/// Frames the list gets to scroll to it.
const SCROLLS: u8 = 30;
/// How long it stays when nobody clicks or types, and when an AI points:
/// the person has to come over from the chat first.
const STAYS: f64 = 12.;
const STAYS_LONG: f64 = 90.;
/// The ring beats this long, then stands still.
const BEATS: f64 = 1.8;
/// How long a lesson's spot gets to come into view.
const COMES: f64 = 0.8;
const ROOM: f32 = 4.;
const DARKER: u8 = 90;
/// On a menu path in a lesson, the pointer rests on each name this long.
const HOP: f64 = 0.7;
/// Sub-forms nest at most this deep, so a form holding itself stops.
const MAX_DEPTH: usize = 8;
/// The 3D view: not a command, but a lesson's steps happen there.
pub(crate) const VIEW: &str = crate::help_mode::VIEW;

#[derive(Default)]
pub(crate) struct ShowWhere(Option<Looking>);

struct Looking {
    /// What the command's buttons have in common (`identity`).
    wanted: String,
    line: String,
    name: String,
    /// The tabs that hold it, still to be tried.
    tabs: VecDeque<Category>,
    /// The tab or group of tools that has it, in a part that may be hidden
    /// in this mode.
    home: Option<String>,
    moved: bool,
    /// The tab that was open, put back when no tab shows the button.
    before: (ToolSet, Category, bool),
    frames: u8,
    scrolls: u8,
    /// Drawn this frame.
    seen: bool,
    /// When the ring or the words came up.
    since: Option<f64>,
    words: Option<String>,
    /// The folded section being drawn, opened for the search.
    section: Option<String>,
    over: bool,
    stays: f64,
    /// The rest of the window goes darker.
    darker: bool,
    /// The command's key, said beside the ring.
    key: Option<String>,
    /// The spot in the 3D view, and whether it was there at some point.
    mark: Option<Mark>,
    marked: bool,
    /// Asked for by a lesson, whose pointer goes along the menu path.
    lesson: bool,
    path: Vec<String>,
}

/// What makes two command lines the same command.
pub(crate) fn identity(line: &str) -> String {
    match operandi_core::command_registry::find_line(line) {
        Some((entry, rest)) => format!("{} {}", entry.name, rest.trim()).to_lowercase(),
        None => line.trim().to_lowercase(),
    }
}

fn now(ctx: &Context) -> f64 {
    ctx.input(|i| i.time)
}

/// A click or a key ends it.
fn ended(ctx: &Context) -> bool {
    let key = |e: &Event| matches!(e, Event::Key { pressed: true, .. });
    ctx.input(|i| i.pointer.any_pressed() || i.events.iter().any(key))
}

impl Operandi {
    /// Points at the button that runs `line`; `name` is what to call it.
    pub(crate) fn show_where(&mut self, line: &str, name: &str) {
        let wanted = identity(line);
        let sets = std::iter::once(self.layouts.tool_set).chain(ToolSet::ALL.iter().copied());
        let mut tabs = VecDeque::new();
        for tab in sets.flat_map(|set| self.set_tabs(set)) {
            if !tabs.contains(&tab) && self.form_runs(&self.tab_form(tab), &wanted) {
                tabs.push_back(tab);
            }
        }
        let home = match tabs.front() {
            Some(&tab) => Some(self.tab_name(tab)),
            None => self.group_with(&wanted),
        };
        self.show_where.0 = Some(Looking {
            wanted,
            line: line.to_owned(),
            name: name.trim_end_matches(['.', '…']).to_owned(),
            home,
            moved: false,
            tabs,
            before: (self.layouts.tool_set, self.category, self.layouts.uv_tab),
            frames: 0,
            scrolls: 0,
            seen: false,
            since: None,
            words: None,
            section: None,
            over: false,
            stays: STAYS,
            darker: true,
            key: self
                .shortcut_binding(line)
                .map(|key| input::display_chord(key)),
            mark: None,
            marked: false,
            lesson: false,
            path: Vec::new(),
        });
    }

    /// As `show_where`, for a lesson's step: it stays until the next press or
    /// key. While the step is being `shown`, the window keeps its light.
    pub(crate) fn show_where_in_lesson(&mut self, line: &str, mark: Option<Mark>, shown: bool) {
        self.show_where(line, line);
        if let Some(on) = &mut self.show_where.0 {
            on.mark = mark;
            on.stays = f64::INFINITY;
            on.lesson = true;
            on.darker = !shown;
        }
    }

    /// As `show_where`, for someone who isn't looking at the window yet.
    pub(crate) fn show_where_for_long(&mut self, line: &str, mark: Option<Mark>) {
        self.show_where(line, line);
        if let Some(on) = &mut self.show_where.0 {
            on.mark = mark;
            on.stays = STAYS_LONG;
        }
    }

    /// Where the button turned out to be, once it is pointed at or the words
    /// are up.
    pub(crate) fn found_where(&self) -> Option<serde_json::Value> {
        let on = self.show_where.0.as_ref().filter(|on| on.since.is_some())?;
        let tab = self.category;
        let in_tab = on.words.is_none() && self.form_runs(&self.tab_form(tab), &on.wanted);
        Some(serde_json::json!({
            "command": on.line,
            "ringed": on.words.is_none(),
            "marked": on.mark.as_ref().map(|_| on.marked),
            "tool_bar_tab": in_tab.then(|| self.tab_name(tab)),
            "said": on.words,
        }))
    }

    /// What it points at now, or says: for tests.
    #[cfg(test)]
    pub(crate) fn pointing(&self) -> Option<std::result::Result<(), String>> {
        let on = self.show_where.0.as_ref().filter(|on| on.since.is_some())?;
        Some(on.words.clone().map_or(Ok(()), Err))
    }

    #[cfg(test)]
    pub(crate) fn sections_of(&self, form: &str) -> Vec<String> {
        let items =
            crate::form::command_form::plan(&self.forms, form, self.form_level(), &|_| true);
        let key = |item| match item {
            crate::form::command_form::Item::Section { key, .. } => Some(key),
            _ => None,
        };
        items.into_iter().filter_map(key).collect()
    }

    pub(crate) fn show_where_on(&self) -> bool {
        self.show_where.0.is_some()
    }

    pub(crate) fn end_show_where(&mut self) {
        self.show_where.0 = None;
    }

    fn tab_name(&self, tab: Category) -> String {
        let users = self.user_tab_label(tab);
        users.unwrap_or_else(|| tab.label().to_owned())
    }

    /// The name of the tool bar form that has it, whose tab depends on the
    /// mode (the Main tab's Items tools).
    fn group_with(&self, wanted: &str) -> Option<String> {
        let ids = self.forms.ids().into_iter();
        let mut forms = ids.filter(|id| id.starts_with("toolbox."));
        let id = forms.find(|id| self.form_runs(id, wanted))?;
        let label = self.forms.get(id)?.label.clone();
        (!label.is_empty() && !label.contains('{')).then_some(label)
    }

    fn form_runs(&self, id: &str, wanted: &str) -> bool {
        let form = self.forms.get(id);
        form.is_some_and(|form| self.has_button(form, wanted, 0))
    }

    fn has_button(&self, form: &Form, wanted: &str, depth: usize) -> bool {
        depth < MAX_DEPTH
            && form.controls.iter().any(|control| {
                let own = control.command.as_deref();
                own.is_some_and(|line| identity(line) == wanted)
                    || match &control.form {
                        Some(FormRef::Inline(inner)) => self.has_button(inner, wanted, depth + 1),
                        Some(FormRef::Id(id)) => {
                            let inner = self.forms.get(id);
                            inner.is_some_and(|f| self.has_button(f, wanted, depth + 1))
                        }
                        None => false,
                    }
            })
    }

    /// Before the frame draws: ends it, or goes on to the next tab.
    pub(crate) fn show_where_frame(&mut self, ctx: &Context) {
        let Some(mut on) = self.show_where.0.take() else {
            return;
        };
        let old = on.since.is_some_and(|since| now(ctx) - since > on.stays);
        if on.over || old || ended(ctx) {
            return;
        }
        if on.since.is_none() {
            ctx.request_repaint();
            on.frames = if on.seen { 0 } else { on.frames + 1 };
            if on.frames > FRAMES {
                on.frames = 0;
                self.next_place(ctx, &mut on);
            }
        } else {
            let left = on.stays + 0.1 - (now(ctx) - on.since.unwrap_or_default());
            if left.is_finite() {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(left.max(0.)));
            }
        }
        on.seen = false;
        if let Some(words) = &on.words {
            let since = on.since.unwrap_or_default();
            if !on.lesson || !show_path(ctx, self.viewport_rect, &on.path, since) {
                show_words(ctx, self.viewport_rect, words);
            }
        } else if on.line == VIEW && self.viewport_rect.is_positive() {
            on.seen = true;
            on.since.get_or_insert_with(|| now(ctx));
            self.show_view(ctx, &mut on);
        }
        self.show_where.0 = Some(on);
    }

    /// Rings the 3D view, or the spot in it. A spot that is gone once the
    /// step was done leaves nothing behind.
    fn show_view(&self, ctx: &Context, on: &mut Looking) {
        let (r, since) = (self.viewport_rect, on.since.unwrap_or_default());
        let spot = on.mark.as_ref().and_then(|mark| self.mark_spot(mark, r));
        let Some(spot) = spot else {
            // In a lesson the camera may be on its way to it.
            let comes = on.lesson && on.mark.is_some() && now(ctx) - since < COMES;
            if !on.marked && !comes {
                ring(ctx, r.shrink(ROOM + 2.), since, on);
            }
            return;
        };
        on.marked = true;
        let painter = painter(ctx);
        if on.darker {
            darken(&painter, ctx.content_rect(), r);
        }
        let color = ctx.style().visuals.selection.bg_fill;
        spot.draw(&painter.with_clip_rect(r), beat(ctx, since), color);
    }

    fn next_place(&mut self, ctx: &Context, on: &mut Looking) {
        if let Some(tab) = on.tabs.pop_front() {
            on.moved = true;
            self.layouts.left_collapsed = false;
            self.show_toolbox_tab(tab);
            return;
        }
        if on.moved {
            (self.layouts.tool_set, self.category, self.layouts.uv_tab) = on.before;
        }
        let menus = self.menu_model(ctx);
        let words = match menus.iter().find_map(|menu| menu_path(menu, &on.wanted)) {
            Some(path) => {
                on.path = path.split(" > ").map(str::to_owned).collect();
                format!("{} is in the menus: {path}", on.name)
            }
            None => match (&on.home, self.shortcut_binding(&on.line)) {
                (Some(home), _) => format!(
                    "{} is with the {home} tools, but not in the mode you are in now",
                    on.name
                ),
                (None, Some(key)) => format!(
                    "{} has no button here. Its key is {}",
                    on.name,
                    input::display_chord(key)
                ),
                (None, None) => format!("{} has no button here. Run it from Find", on.name),
            },
        };
        self.status = words.clone();
        on.words = Some(words);
        on.since = Some(now(ctx));
    }

    /// While a lesson looks for its command or goes along its menu path:
    /// how long that still takes, or a moment to look again.
    pub(crate) fn menu_tour_left(&self, ctx: &Context) -> Option<f64> {
        let on = self.show_where.0.as_ref().filter(|on| on.lesson)?;
        let Some(since) = on.since else {
            return Some(0.05);
        };
        let left = since + on.path.len() as f64 * HOP - now(ctx);
        (!on.path.is_empty() && left > 0.).then_some(left)
    }

    /// Whether a button is being looked for, so closed sections draw open.
    pub(crate) fn looks_for_button(&self) -> bool {
        self.show_where
            .0
            .as_ref()
            .is_some_and(|on| on.since.is_none())
    }

    /// The folded section whose buttons draw next, or none.
    pub(crate) fn where_section(&mut self, key: Option<&str>) {
        if let Some(on) = &mut self.show_where.0 {
            on.section = key.map(str::to_owned);
        }
    }

    /// The mode bar's `part` drew at `rect`: its menu holds commands that
    /// have no button of their own.
    pub(crate) fn place_of_part(&mut self, ui: &Ui, part: ModeBarPart, rect: Rect) {
        let Some(on) = &self.show_where.0 else {
            return;
        };
        let holds = match part {
            ModeBarPart::Falloff => {
                on.wanted.starts_with("falloff ") || on.wanted.starts_with("reset falloff")
            }
            _ => false,
        };
        if holds {
            let line = on.line.clone();
            self.place_of(ui, [line.as_str()], rect);
        }
    }

    /// A button, or what opens to it, drew at `rect` and runs `lines`.
    pub(crate) fn place_of<'l>(
        &mut self,
        ui: &Ui,
        lines: impl IntoIterator<Item = &'l str>,
        rect: Rect,
    ) {
        let Some(on) = &mut self.show_where.0 else {
            return;
        };
        if on.seen || on.words.is_some() || on.line == VIEW {
            return;
        }
        if !lines.into_iter().any(|line| identity(line) == on.wanted) {
            return;
        }
        on.seen = true;
        // In a window of its own, whose clicks the main one doesn't see.
        on.over |= ended(ui.ctx()) && on.since.is_some();
        if let Some(key) = on.section.take() {
            self.create_folded.remove(&key);
        }
        let shown = ui.clip_rect().intersect(rect);
        if shown.height() < rect.height() * 0.8 && on.scrolls < SCROLLS {
            on.scrolls += 1;
            ui.scroll_to_rect(rect, Some(Align::Center));
            ui.ctx().request_repaint();
            return;
        }
        let since = *on.since.get_or_insert_with(|| now(ui.ctx()));
        ring(ui.ctx(), rect, since, on);
    }
}

/// "Geometry > Polygon > Bevel", if `menu` holds the command.
fn menu_path(menu: &Menu, wanted: &str) -> Option<String> {
    let found = menu.entries.iter().find_map(|entry| match entry {
        Entry::Item(item) => {
            let Action::Line(index) = item.action else {
                return None;
            };
            let line = action_line(index)?;
            (identity(&line) == wanted).then(|| item.title.clone())
        }
        Entry::Submenu(menu) => menu_path(menu, wanted),
        Entry::Separator => None,
    })?;
    Some(format!("{} > {found}", menu.title))
}

pub(crate) fn painter(ctx: &Context) -> egui::Painter {
    ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        Id::new("show-me-where"),
    ))
}

/// Darkens `all` but for `hole`.
fn darken(painter: &egui::Painter, all: Rect, hole: Rect) {
    let darker = Color32::from_black_alpha(DARKER);
    for side in [
        Rect::from_min_max(all.min, pos2(all.right(), hole.top())),
        Rect::from_min_max(pos2(all.left(), hole.bottom()), all.max),
        Rect::from_min_max(
            pos2(all.left(), hole.top()),
            pos2(hole.left(), hole.bottom()),
        ),
        Rect::from_min_max(
            pos2(hole.right(), hole.top()),
            pos2(all.right(), hole.bottom()),
        ),
    ] {
        if side.is_positive() {
            painter.rect_filled(side, 0., darker);
        }
    }
}

/// How far out the ring is: it beats at first.
fn beat(ctx: &Context, since: f64) -> f32 {
    let age = now(ctx) - since;
    if age < BEATS {
        ctx.request_repaint();
        let beat = (age / BEATS * 3. * std::f64::consts::PI).sin().abs();
        (beat * 6. * (1. - age / BEATS)) as f32
    } else {
        0.
    }
}

fn ring(ctx: &Context, rect: Rect, since: f64, on: &Looking) {
    let (painter, all) = (painter(ctx), ctx.content_rect());
    let hole = rect.expand(ROOM);
    if on.darker {
        darken(&painter, all, hole);
    }
    let out = beat(ctx, since);
    let color = ctx.style().visuals.selection.bg_fill;
    let stroke = Stroke::new(2.5_f32, color);
    painter.rect_stroke(hole.expand(out), 4., stroke, StrokeKind::Outside);
    if let Some(key) = &on.key {
        show_key(&painter, hole, all, key);
    }
}

/// The command's key, under the ring, or over it at the window's bottom.
fn show_key(painter: &egui::Painter, ring: Rect, all: Rect, key: &str) {
    let size = ghost_pointer::label_size(painter, key);
    let gap = ROOM * 2.;
    let top = if ring.bottom() + gap + size.y < all.bottom() {
        ring.bottom() + gap
    } else {
        ring.top() - gap - size.y
    };
    let left = (ring.center().x - size.x / 2.).clamp(
        all.left() + ROOM,
        (all.right() - size.x - ROOM).max(all.left() + ROOM),
    );
    ghost_pointer::label(painter, pos2(left, top), key, true, 1.);
}

/// The menu path as a row of names, with the pointer going along them once.
/// False when there is none, or no room for it.
fn show_path(ctx: &Context, view: Rect, path: &[String], since: f64) -> bool {
    let painter = painter(ctx);
    let gap = 16.;
    let sizes: Vec<Vec2> = path
        .iter()
        .map(|name| ghost_pointer::label_size(&painter, name))
        .collect();
    let width = sizes.iter().map(|size| size.x + gap).sum::<f32>() - gap;
    if path.is_empty() || width > view.width() - gap * 2. {
        return false;
    }
    let age = now(ctx) - since;
    let mut left = view.center().x - width / 2.;
    let top = view.top() + 72.;
    let mut stops = Vec::new();
    for (i, (name, size)) in path.iter().zip(&sizes).enumerate() {
        let lit = age >= (i as f64 + 0.5) * HOP;
        ghost_pointer::label(&painter, pos2(left, top), name, lit, 1.);
        stops.push(pos2(left + size.x / 2., top + size.y * 0.6));
        left += size.x + gap;
        if i + 1 < path.len() {
            let (x, y) = (left - gap / 2., top + size.y / 2.);
            let stroke = Stroke::new(1.5_f32, theme::text());
            painter.line_segment([pos2(x - 2., y - 4.), pos2(x + 2., y)], stroke);
            painter.line_segment([pos2(x + 2., y), pos2(x - 2., y + 4.)], stroke);
        }
    }
    let over = path.len() as f64 * HOP;
    if age < over {
        let hop = (age / HOP) as usize;
        let to = stops[hop];
        let from = if hop == 0 {
            to + vec2(-60., 90.)
        } else {
            stops[hop - 1]
        };
        // It gets there in the first half, clicks, and rests.
        let at = from.lerp(to, ease((age / HOP - hop as f64) * 2.));
        ghost_pointer::draw(&painter, at, age >= (hop as f64 + 0.5) * HOP, 1.);
        ctx.request_repaint();
    }
    true
}

fn show_words(ctx: &Context, view: Rect, words: &str) {
    let painter = painter(ctx);
    let view = if view.is_positive() {
        view
    } else {
        ctx.content_rect()
    };
    let wrap = (view.width() - 48.).clamp(80., 420.);
    let font = FontId::proportional(14.);
    let text = painter.layout(words.to_owned(), font, theme::text(), wrap);
    let size = text.size() + vec2(24., 16.);
    let at = Rect::from_center_size(pos2(view.center().x, view.top() + 72.), size);
    painter.rect_filled(at, 4., theme::popup_fill());
    let color = ctx.style().visuals.selection.bg_fill;
    painter.rect_stroke(at, 4., Stroke::new(1.5_f32, color), StrokeKind::Outside);
    painter.galley(at.min + vec2(12., 8.), text, theme::text());
}
