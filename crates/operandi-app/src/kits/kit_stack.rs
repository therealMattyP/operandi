//! Stack views (`stack` in a `[[view]]`, docs/KITS.md "Stack views"): a
//! kit's layer stack drawn by Operandi from a JSON file the kit writes,
//! like a compositor's in After Effects. Tabs on top, a row per layer
//! with the kit's columns (switches, names, drop-downs, numbers), rows
//! that fold open, rows dragged to a new place, and with a time range a
//! timeline track per row: the row's bar and its keys, dragged in time.
//! Operandi keeps nothing: every change runs the file's command (one of
//! the kit's own), the kit changes its data and writes the file again.
use crate::controls::numeric_tab;
use crate::unavailable::Gate;
use crate::*;
use operandi_core::kit_panel::KitView;
use serde::Deserialize;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

/// The stack file (format 1).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct Stack {
    /// The kit command every change runs, with `action:` and its values.
    pub command: String,
    pub tabs: Vec<Tab>,
    /// The id of the tab shown.
    pub tab: Option<String>,
    pub columns: Vec<Column>,
    /// Top first, as a stack reads; a row's children follow it with a
    /// greater depth.
    pub rows: Vec<Row>,
    /// Frames shown in the timeline; none leaves the timeline out.
    pub time: Option<Time>,
    /// Shown when there are no rows.
    pub empty: Option<String>,
    /// The right-click menu of the empty space under the rows.
    pub menu: Vec<MenuEntry>,
    /// Dragged values the stack doesn't take, with the reason shown while
    /// one is over it (a comp can't go into a comp).
    pub no_drop: HashMap<String, String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct Tab {
    pub id: String,
    pub label: String,
    /// Its right-click menu (entries as a row's `menu`, run with the
    /// tab's id).
    pub menu: Vec<MenuEntry>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ColumnKind {
    /// A switch (the eye, solo).
    Check,
    /// Text that selects the row on a click, and drags it to a new place.
    #[default]
    Label,
    /// A drop-down of `choices`.
    Choice,
    /// A number dragged or typed, between `min` and `max`.
    Number,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct Column {
    pub key: String,
    pub label: String,
    pub kind: ColumnKind,
    /// Points; 0 takes a default for the kind.
    pub width: f32,
    pub choices: Vec<String>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub suffix: Option<String>,
    pub decimals: Option<usize>,
    /// A choice column with a pick whip, as After Effects' "@": drag it
    /// onto a row to run `action:whip id key to:<row>`.
    pub whip: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct Row {
    pub id: String,
    pub depth: u32,
    /// The values by column key. A missing or null cell stays empty; a
    /// choice cell may hold `{"value", "choices"}` for its own list.
    pub cells: serde_json::Map<String, Value>,
    /// Some when the row has children: whether they show.
    pub open: Option<bool>,
    pub selected: bool,
    /// Drawn faded (a hidden matte layer, a layer that is off).
    pub dim: bool,
    /// A short note after the label column (`track matte of Beauty`).
    pub note: Option<String>,
    /// Its bar in the timeline: first and last frame.
    pub bar: Option<[f64; 2]>,
    /// Frames with keys.
    pub keys: Vec<f64>,
    /// Whether it can be dragged to another place (default yes).
    pub fixed: bool,
    /// Its right-click menu: commands, submenus and settings.
    pub menu: Vec<MenuEntry>,
    /// A property row (After Effects' twirled-open values): instead of
    /// the columns, ◀ ◆ ▶ (previous key, key here, next key), the
    /// stopwatch, the label and the value; `keys` are this value's.
    pub field: Option<Field>,
    /// Shown even while its parent is folded (an animated value).
    pub pinned: bool,
}

/// One entry of a right-click menu: a command (`action`, `value`), a
/// submenu (`items`), a line (`separator`) or a setting (`field`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct MenuEntry {
    pub label: String,
    pub action: String,
    pub value: Option<String>,
    pub items: Vec<MenuEntry>,
    pub separator: bool,
    /// Drawn ticked (a pass that is on).
    pub checked: Option<bool>,
    pub field: Option<Field>,
}

/// A setting in a right-click menu: changing it runs `action:set key
/// value`; its stopwatch, when `animated` is given, runs `action:animate
/// key value:true|false` (keys go on and off, as for any channel).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct Field {
    pub key: String,
    pub label: String,
    pub kind: ColumnKind,
    pub value: Value,
    pub choices: Vec<String>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub suffix: Option<String>,
    pub decimals: Option<usize>,
    pub animated: Option<bool>,
}

/// What a kit view hands over when one of its entries is dragged (a
/// renderer's pass from its pass row): a stack of the same kit takes it
/// as `action:drop value:<value>`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct KitDrag {
    pub kit: String,
    pub value: String,
    pub label: String,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct Time {
    pub start: f64,
    pub end: f64,
}

/// Reads a stack file; None while it is missing or doesn't read.
pub(crate) fn parse(text: &str) -> Option<Stack> {
    serde_json::from_str(text).ok()
}

/// The command lines run, only when the file's command is one of the
/// kit's own (`<kit>.<name>`), so a file can't run anything else.
pub(crate) fn own_command<'a>(view: &KitView, stack: &'a Stack) -> Option<&'a str> {
    let head = stack.command.split_whitespace().next()?;
    let (kit, name) = head.split_once('.')?;
    (kit == view.kit && !name.is_empty()).then_some(stack.command.trim())
}

/// `<command> action:<action> id:{<id>} key:{value} ...`
pub(crate) fn line(command: &str, action: &str, id: &str, values: &[(&str, String)]) -> String {
    let mut out = format!("{command} action:{action} id:{{{id}}}");
    for (k, v) in values {
        out.push_str(&format!(" {k}:{{{v}}}"));
    }
    out
}

/// A number as a command value: whole numbers without a point.
pub(crate) fn num(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v:.4}")
    }
}

/// The rows shown: a closed row hides the rows under it.
pub(crate) fn visible(rows: &[Row]) -> Vec<&Row> {
    let mut out = Vec::new();
    let mut hide_below: Option<u32> = None;
    for r in rows {
        if let Some(d) = hide_below {
            if r.depth > d {
                if !r.pinned {
                    continue;
                }
            } else {
                hide_below = None;
            }
        }
        if r.open == Some(false) {
            hide_below = Some(r.depth);
        }
        out.push(r);
    }
    out
}

/// Frame <-> x within the timeline's track area.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TimeMap {
    pub left: f32,
    pub width: f32,
    pub start: f64,
    pub end: f64,
}

impl TimeMap {
    pub(crate) fn x(&self, frame: f64) -> f32 {
        let span = (self.end - self.start).max(1e-6);
        self.left + ((frame - self.start) / span) as f32 * self.width
    }
    pub(crate) fn frame(&self, x: f32) -> f64 {
        let span = (self.end - self.start).max(1e-6);
        (self.start + f64::from((x - self.left) / self.width.max(1.)) * span).round()
    }

    fn ruler_ticks(&self) -> impl Iterator<Item = f64> {
        // Leave room for each frame label even when the range is very long.
        const TICK_SPACING: f32 = 40.;
        const STEPS: [f64; 9] = [1., 5., 10., 25., 50., 100., 250., 500., 1000.];
        let intervals = (self.width / TICK_SPACING).floor().max(1.) as usize;
        let minimum = ((self.end - self.start) / intervals as f64).ceil().max(1.);
        let step = STEPS.into_iter().find(|&s| s >= minimum).unwrap_or(minimum);
        let first = (self.start / step).ceil() * step;
        (0..=intervals)
            .map(move |i| first + i as f64 * step)
            .take_while(move |&f| f <= self.end)
    }
}

/// Which part of a bar a drag holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Grip {
    Start,
    End,
    Both,
}

/// What the pointer is dragging in a stack view.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Drag {
    Row {
        id: String,
    },
    Bar {
        id: String,
        grip: Grip,
        bar: [f64; 2],
        from: f32,
    },
    Key {
        id: String,
        frame: f64,
        from: f32,
    },
    /// A pick whip dragged from a cell (`whip` columns).
    Whip {
        id: String,
        key: String,
        from: egui::Pos2,
    },
}

/// The bar while it is dragged `dx` points with `grip` (frames).
pub(crate) fn dragged_bar(
    map: &TimeMap,
    bar: [f64; 2],
    grip: Grip,
    from: f32,
    to: f32,
) -> [f64; 2] {
    let d = map.frame(to) - map.frame(from);
    match grip {
        Grip::Start => [(bar[0] + d).min(bar[1]), bar[1]],
        Grip::End => [bar[0], (bar[1] + d).max(bar[0])],
        Grip::Both => [bar[0] + d, bar[1] + d],
    }
}

/// The line a finished row drag runs: dropped on `target`, above it when
/// the pointer is in its upper half.
pub(crate) fn move_line(command: &str, id: &str, target: &str, above: bool) -> Option<String> {
    (id != target).then(|| {
        line(
            command,
            "move",
            id,
            &[
                ("to", target.to_owned()),
                ("place", if above { "above" } else { "below" }.to_owned()),
            ],
        )
    })
}

/// The line a dropped entry runs: onto `target` (above it when the pointer
/// is in its upper half), or with no target under the rows (on top).
pub(crate) fn drop_line(command: &str, drag: &KitDrag, target: Option<(&str, bool)>) -> String {
    let mut values = vec![("value", drag.value.clone())];
    if let Some((_, above)) = target {
        values.push(("place", if above { "above" } else { "below" }.to_owned()));
    }
    line(command, "drop", target.map_or("", |(t, _)| t), &values)
}

/// A dragged entry over a stack that doesn't take it: no line, a
/// "not allowed" pointer and the reason.
fn refused(ui: &egui::Ui, why: &str) {
    ui.ctx().set_cursor_icon(egui::CursorIcon::NotAllowed);
    egui::Tooltip::always_open(
        ui.ctx().clone(),
        ui.layer_id(),
        egui::Id::new("kit-stack-refused"),
        egui::PopupAnchor::Pointer,
    )
    .show(|ui| ui.label(why));
}

/// What is dragged, drawn at the pointer above everything (it "sticks"
/// to the mouse until it is dropped).
pub(crate) fn drag_ghost(ctx: &egui::Context, label: &str) {
    let Some(p) = ctx.pointer_latest_pos() else {
        return;
    };
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::new("kit-drag-ghost"),
    ));
    let galley = painter.layout_no_wrap(
        label.to_owned(),
        crate::typography::standard_font(),
        theme::text(),
    );
    let rect = egui::Rect::from_min_size(
        p + egui::vec2(GHOST_OFFSET, GHOST_OFFSET),
        galley.size() + egui::vec2(GHOST_PAD * 2., GHOST_PAD),
    );
    painter.rect(
        rect,
        3.,
        theme::control(),
        egui::Stroke::new(LINE, theme::orange()),
        egui::StrokeKind::Inside,
    );
    painter.galley(
        rect.min + egui::vec2(GHOST_PAD, GHOST_PAD / 2.),
        galley,
        theme::text(),
    );
}

/// The "@" of a `whip` cell: dragging it starts a pick whip.
fn whip_handle(ui: &mut egui::Ui, row: &Row, c: &Column, state: &mut StackState) {
    let r = ui
        .add_sized(
            egui::vec2(WHIP_SIZE, WHIP_SIZE),
            egui::Button::new(egui::RichText::new("@").color(theme::orange())).frame(false),
        )
        .interact(egui::Sense::drag())
        .on_hover_cursor(egui::CursorIcon::Grab)
        .on_hover_text(format!("Drag onto a layer to set its {}", c.label));
    if r.drag_started() {
        state.drag = Some(Drag::Whip {
            id: row.id.clone(),
            key: c.key.clone(),
            from: r.rect.center(),
        });
    }
}

/// A row under a pick whip: framed, and the whip's line on release.
fn whip_target(
    ui: &egui::Ui,
    row: &Row,
    rect: egui::Rect,
    (id, key): (&str, &str),
    cmd: &str,
    state: &mut StackState,
    run: &mut Vec<String>,
) {
    let over = ui
        .ctx()
        .pointer_latest_pos()
        .is_some_and(|p| rect.contains(p));
    if !over || row.id == id || row.depth > 0 {
        return;
    }
    ui.painter().rect_stroke(
        rect,
        2.,
        egui::Stroke::new(DROP_LINE, theme::orange()),
        egui::StrokeKind::Inside,
    );
    if ui.input(|i| i.pointer.any_released()) {
        run.push(line(
            cmd,
            "whip",
            id,
            &[("key", key.to_owned()), ("to", row.id.clone())],
        ));
        state.drag = None;
    }
}

/// The pick whip's line from its "@" to the pointer, over everything.
fn whip_line(ctx: &egui::Context, from: egui::Pos2) {
    let Some(p) = ctx.pointer_latest_pos() else {
        return;
    };
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::new("kit-stack-whip"),
    ));
    let stroke = egui::Stroke::new(WHIP_LINE, theme::orange());
    painter.line_segment([from, p], stroke);
    painter.circle_filled(p, WHIP_DOT, theme::orange());
}

#[derive(Clone, Debug, Default)]
struct StackState {
    drag: Option<Drag>,
}

struct CachedStack {
    modified: SystemTime,
    stack: Option<Arc<Stack>>,
}

thread_local! {
    static FILES: RefCell<HashMap<PathBuf, CachedStack>> = RefCell::default();
}

/// The stack file, read again when it changed.
fn load(path: &Path) -> Option<Arc<Stack>> {
    let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
    FILES.with(|f| {
        let mut f = f.borrow_mut();
        if let Some(cached) = f.get(path)
            && cached.modified == modified
        {
            return cached.stack.clone();
        }
        let stack = std::fs::read_to_string(path)
            .ok()
            .and_then(|t| parse(&t))
            .map(Arc::new);
        f.insert(
            path.to_owned(),
            CachedStack {
                modified,
                stack: stack.clone(),
            },
        );
        stack
    })
}

const ROW_HEIGHT: f32 = 22.;
const INDENT: f32 = 14.;
const TRACK_MIN: f32 = 160.;
const BAR_GRIP: f32 = 5.;
/// The ruler's frame numbers: a size under the standard text.
const SMALL_TEXT: f32 = 10.;
/// The time line and ruler ticks.
const LINE: f32 = 1.;
/// Where a dragged row would land.
/// The dragged entry's label: its distance from the pointer and its margin.
const GHOST_OFFSET: f32 = 12.;
const GHOST_PAD: f32 = 6.;
const DROP_LINE: f32 = 2.;
/// A setting's label and control in a right-click menu.
const FIELD_LABEL: f32 = 120.;
const FIELD_WIDTH: f32 = 80.;
/// The part of the name cell a name keeps when a note follows it.
const NAME_SHARE: f32 = 0.6;
/// The pick whip's "@", line and end dot (points).
const WHIP_SIZE: f32 = 16.;
const WHIP_LINE: f32 = 2.;
const WHIP_DOT: f32 = 4.;
/// Seconds between the kit's previews of a number being dragged.
const PREVIEW_EVERY: f64 = 0.1;

fn column_width(c: &Column) -> f32 {
    if c.width > 0. {
        return c.width;
    }
    match c.kind {
        ColumnKind::Check => 22.,
        ColumnKind::Label => 160.,
        ColumnKind::Choice => 110.,
        ColumnKind::Number => 64.,
    }
}

fn cell_text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(Value::Object(o)) => o
            .get("value")
            .map(|v| cell_text(Some(v)))
            .unwrap_or_default(),
        Some(other) => other.to_string(),
    }
}

impl Operandi {
    /// Draws the stack of `view` in `area`; changes go to `run`.
    pub(crate) fn kit_stack(
        &mut self,
        ui: &mut egui::Ui,
        key: u32,
        view: &KitView,
        area: egui::Rect,
        run: &mut Vec<String>,
    ) {
        ui.ctx().request_repaint_after(super::kit_ui::IMAGE_CHECK);
        let path = view
            .decl
            .stack
            .as_deref()
            .and_then(operandi_core::kit_manifest::expand_folder);
        let stack = path.as_deref().and_then(load);
        let Some(stack) = stack else {
            ui.painter_at(area).text(
                area.center(),
                egui::Align2::CENTER_CENTER,
                "No stack yet",
                crate::typography::standard_font(),
                theme::disabled_text(),
            );
            return;
        };
        // The timeline follows Operandi's own time, which can change
        // between writes to the stack file.
        let rate = self.editor.scene.time.rate;
        let now = animation::frames(rate, self.editor.scene.time.current);
        let command = own_command(view, &stack);
        let mut actions = Vec::new();
        let state_id = ui.id().with(("kit-stack", key, view.id()));
        let mut state = ui
            .ctx()
            .data_mut(|data| data.get_temp(state_id))
            .unwrap_or_default();
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(area.shrink2(egui::vec2(6., 2.)))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.shrink_clip_rect(area);
        let cmd = command.unwrap_or("");
        stack_tabs(&mut child, &stack, cmd, &mut actions);
        let table_w: f32 = stack.columns.iter().map(column_width).sum::<f32>() + INDENT * 2.;
        let map = stack
            .time
            .filter(|t| t.start <= t.end && (t.end - t.start).is_finite())
            .map(|t| TimeMap {
                left: child.max_rect().left() + table_w + 8.,
                width: (child.max_rect().width() - table_w - 12.).max(TRACK_MIN),
                start: t.start,
                end: t.end,
            });
        let mut scrub = None;
        stack_header(&mut child, &stack, map, &mut scrub);
        if let Some((frame, done)) = scrub {
            // Preview the time while dragging, then record the time command
            // on release, as in the main Timeline (TK-05).
            let _ = self
                .editor
                .set_current_time(animation::at_frames(rate, frame), false);
            if done {
                run.push(format!("operandi.time.set frame:{}", num(frame)));
            }
        }
        let rows_top = child.cursor().top();
        egui::ScrollArea::vertical()
            .id_salt(("kit-stack", key))
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                if stack.rows.is_empty() {
                    ui.label(stack.empty.as_deref().unwrap_or("Nothing here yet"));
                }
                for row in visible(&stack.rows) {
                    stack_row(
                        ui,
                        &view.kit,
                        &stack,
                        row,
                        map.map(|m| (m, now)),
                        cmd,
                        &mut state,
                        &mut actions,
                    );
                }
                stack_space(ui, &view.kit, &stack, cmd, &mut actions);
            });
        if let Some(m) = map {
            let x = m.x(now);
            let bottom = child.max_rect().bottom();
            child.painter().line_segment(
                [egui::pos2(x, rows_top - ROW_HEIGHT), egui::pos2(x, bottom)],
                egui::Stroke::new(LINE, theme::orange()),
            );
        }
        if let Some(Drag::Whip { from, .. }) = &state.drag {
            whip_line(ui.ctx(), *from);
        }
        if ui.input(|i| i.pointer.any_released()) {
            // a drop over no row, or a drag that ended: nothing is held
            state.drag = None;
        }
        if let Some(command) = command {
            if !stack.rows.is_empty()
                && ui.rect_contains_pointer(area)
                && !ui.ctx().wants_keyboard_input()
                && ui.input_mut(|i| {
                    i.modifiers.is_none() && i.consume_key(egui::Modifiers::NONE, egui::Key::U)
                })
            {
                actions.push(line(command, "reveal", "", &[]));
            }
            run.extend(actions);
        }
        ui.ctx().data_mut(|data| data.insert_temp(state_id, state));
    }
}

/// The tabs (a click runs `action:tab`), and on the right the stack menu's submenus as drop-down
/// buttons (Add Layer, ...), so they are found without a right-click.
fn stack_tabs(ui: &mut egui::Ui, stack: &Stack, cmd: &str, run: &mut Vec<String>) {
    if stack.tabs.is_empty() && stack.menu.is_empty() {
        return;
    }
    ui.horizontal(|ui| {
        for t in &stack.tabs {
            let on = stack.tab.as_deref() == Some(t.id.as_str());
            let r = ui.selectable_label(on, &t.label);
            if r.clicked() && !on {
                run.push(line(cmd, "tab", &t.id, &[]));
            }
            if !t.menu.is_empty() {
                right_click_menu(&r, &t.menu, &t.id, cmd, run);
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            for e in stack.menu.iter().rev().filter(|e| !e.items.is_empty()) {
                egui::containers::menu::MenuButton::new(format!("{} ▾", e.label))
                    .config(menu_config())
                    .ui(ui, |ui| menu_entries(ui, &e.items, "", cmd, run));
            }
        });
    });
    ui.separator();
}

/// The column titles, and over the tracks a ruler that sets the time.
fn stack_header(
    ui: &mut egui::Ui,
    stack: &Stack,
    map: Option<TimeMap>,
    scrub: &mut Option<(f64, bool)>,
) {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), ROW_HEIGHT),
        egui::Sense::hover(),
    );
    let painter = ui.painter_at(rect);
    let mut x = rect.left() + INDENT * 2.;
    for c in &stack.columns {
        painter.text(
            egui::pos2(x + 2., rect.center().y),
            egui::Align2::LEFT_CENTER,
            &c.label,
            crate::typography::standard_font(),
            theme::weak_text(),
        );
        x += column_width(c);
    }
    let Some(m) = map else { return };
    let ruler = egui::Rect::from_x_y_ranges(m.left..=m.left + m.width, rect.y_range());
    let response = ui.interact(
        ruler,
        ui.id().with("kit-stack-ruler"),
        egui::Sense::click_and_drag(),
    );
    painter.rect_filled(ruler, 2., theme::field());
    for f in m.ruler_ticks() {
        let fx = m.x(f);
        painter.line_segment(
            [
                egui::pos2(fx, ruler.bottom() - 5.),
                egui::pos2(fx, ruler.bottom()),
            ],
            egui::Stroke::new(LINE, theme::weak_text()),
        );
        painter.text(
            egui::pos2(fx + 2., ruler.center().y - 2.),
            egui::Align2::LEFT_CENTER,
            num(f),
            egui::FontId::proportional(SMALL_TEXT),
            theme::weak_text(),
        );
    }
    if let Some(p) = response.interact_pointer_pos()
        && (response.clicked() || response.dragged() || response.drag_stopped())
    {
        let frame = m.frame(p.x).clamp(m.start, m.end);
        *scrub = Some((frame, response.clicked() || response.drag_stopped()));
    }
}

/// One row: its cells, then its track.
#[allow(clippy::too_many_arguments)]
fn stack_row(
    ui: &mut egui::Ui,
    kit: &str,
    stack: &Stack,
    row: &Row,
    timeline: Option<(TimeMap, f64)>,
    cmd: &str,
    state: &mut StackState,
    run: &mut Vec<String>,
) {
    let map = timeline.map(|(map, _)| map);
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), ROW_HEIGHT),
        egui::Sense::click_and_drag(),
    );
    if row.selected {
        ui.painter().rect_filled(rect, 0., theme::hover());
    }
    let mut x = rect.left() + INDENT * row.depth as f32;
    if let Some(open) = row.open {
        let arrow =
            egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(INDENT, ROW_HEIGHT));
        let r = ui.interact(
            arrow,
            ui.id().with(("kit-stack-open", &row.id)),
            egui::Sense::click(),
        );
        ui.painter().text(
            arrow.center(),
            egui::Align2::CENTER_CENTER,
            if open { "▾" } else { "▸" },
            crate::typography::standard_font(),
            theme::text(),
        );
        if r.clicked() {
            run.push(line(
                cmd,
                "open",
                &row.id,
                &[("value", (!open).to_string())],
            ));
        }
    }
    x = rect.left() + INDENT * 2. + INDENT * row.depth as f32;
    if let Some(f) = &row.field {
        let now = timeline.map(|(_, now)| now);
        property_row(ui, row, f, rect, x, now, cmd, run);
        if let Some(m) = map {
            stack_track(ui, row, rect, m, cmd, state, run);
        }
        return;
    }
    for c in &stack.columns {
        let w = column_width(c)
            - if c.kind == ColumnKind::Label {
                INDENT * row.depth as f32
            } else {
                0.
            };
        let cell =
            egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(w.max(8.), ROW_HEIGHT));
        stack_cell(ui, row, c, cell, cmd, state, run);
        x += w;
    }
    row_select_and_move(ui, row, rect, &response, cmd, state, run);
    row_drop(ui, kit, &stack.no_drop, row, rect, &response, cmd, run);
    if !row.menu.is_empty() {
        // Right-click selects the row once, as in other lists (UIC-30).
        if response.secondary_clicked() && !row.selected {
            run.push(line(cmd, "select", &row.id, &[]));
        }
        right_click_menu(&response, &row.menu, &row.id, cmd, run);
    }
    if let Some(m) = map {
        stack_track(ui, row, rect, m, cmd, state, run);
    }
}

/// The key before or after `now` (frames), if there is one.
pub(crate) fn key_beside(keys: &[f64], now: f64, after: bool) -> Option<f64> {
    const SAME: f64 = 1e-6;
    let near = keys.iter().copied().filter(|&k| {
        if after {
            k > now + SAME
        } else {
            k < now - SAME
        }
    });
    if after {
        near.reduce(f64::min)
    } else {
        near.reduce(f64::max)
    }
}

/// A property row: ◀ ◆ ▶, then the value's stopwatch, label and control
/// (as in a right-click menu). ◆ runs `action:keyhere key`.
#[allow(clippy::too_many_arguments)]
fn property_row(
    ui: &mut egui::Ui,
    row: &Row,
    f: &Field,
    rect: egui::Rect,
    left: f32,
    now: Option<f64>,
    cmd: &str,
    run: &mut Vec<String>,
) {
    let area = egui::Rect::from_min_max(egui::pos2(left, rect.top()), rect.right_bottom());
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(area)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 2.;
    if f.animated.is_some()
        && let Some(now) = now
    {
        let here = row.keys.iter().any(|k| (k - now).abs() < 1e-6);
        let nav = |ui: &mut egui::Ui, text: &str, hint: &str, why: Option<&str>| {
            // UIC-117: unavailable key navigation stays in place and says why.
            ui.gated(why, egui::Button::new(text).frame(false).small())
                .on_hover_text(hint)
                .clicked()
        };
        let before = key_beside(&row.keys, now, false);
        if nav(
            &mut child,
            "◀",
            "Previous key",
            before.is_none().then_some("No earlier key"),
        ) && let Some(k) = before
        {
            run.push(format!("operandi.time.set frame:{}", num(k)));
        }
        let diamond = egui::RichText::new("◆").color(if here {
            theme::orange()
        } else {
            theme::weak_text()
        });
        if child
            .add(egui::Button::new(diamond).frame(false).small())
            .on_hover_text(if here {
                "Remove the key here"
            } else {
                "Key the value here"
            })
            .clicked()
        {
            run.push(line(cmd, "keyhere", &row.id, &[("key", f.key.clone())]));
        }
        let after = key_beside(&row.keys, now, true);
        if nav(
            &mut child,
            "▶",
            "Next key",
            after.is_none().then_some("No later key"),
        ) && let Some(k) = after
        {
            run.push(format!("operandi.time.set frame:{}", num(k)));
        }
    }
    menu_field(&mut child, f, &row.id, cmd, run);
}

/// A click on a row selects it; a drag drops it on another row.
#[allow(clippy::too_many_arguments)]
fn row_select_and_move(
    ui: &egui::Ui,
    row: &Row,
    rect: egui::Rect,
    response: &egui::Response,
    cmd: &str,
    state: &mut StackState,
    run: &mut Vec<String>,
) {
    if response.clicked() && !row.selected {
        run.push(line(cmd, "select", &row.id, &[]));
    }
    if response.drag_started() && !row.fixed {
        state.drag = Some(Drag::Row { id: row.id.clone() });
    }
    if let Some(Drag::Whip { id, key, .. }) = state.drag.clone() {
        whip_target(ui, row, rect, (&id, &key), cmd, state, run);
        return;
    }
    let Some(Drag::Row { id }) = state.drag.clone() else {
        return;
    };
    let Some(p) = ui.ctx().pointer_latest_pos() else {
        return;
    };
    if rect.contains(p) && id != row.id {
        let above = p.y < rect.center().y;
        let y = if above { rect.top() } else { rect.bottom() };
        ui.painter().line_segment(
            [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
            egui::Stroke::new(DROP_LINE, theme::orange()),
        );
        if ui.input(|i| i.pointer.any_released()) {
            run.extend(move_line(cmd, &id, &row.id, above));
            state.drag = None;
        }
    }
}

/// A pass (or other entry) dragged from the kit's view onto a row.
#[allow(clippy::too_many_arguments)]
fn row_drop(
    ui: &egui::Ui,
    kit: &str,
    no_drop: &HashMap<String, String>,
    row: &Row,
    rect: egui::Rect,
    response: &egui::Response,
    cmd: &str,
    run: &mut Vec<String>,
) {
    let Some(drag) = response.dnd_hover_payload::<KitDrag>() else {
        return;
    };
    if drag.kit != kit || row.depth > 0 {
        return;
    }
    if let Some(why) = no_drop.get(&drag.value) {
        refused(ui, why);
        return;
    }
    let above = ui
        .ctx()
        .pointer_latest_pos()
        .is_some_and(|p| p.y < rect.center().y);
    let y = if above { rect.top() } else { rect.bottom() };
    ui.painter().line_segment(
        [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
        egui::Stroke::new(DROP_LINE, theme::orange()),
    );
    if let Some(drag) = response.dnd_release_payload::<KitDrag>() {
        run.push(drop_line(cmd, &drag, Some((&row.id, above))));
    }
}

/// The space under the rows: a drop there puts the entry on top, and its
/// right-click menu is the stack's.
fn stack_space(ui: &mut egui::Ui, kit: &str, stack: &Stack, cmd: &str, run: &mut Vec<String>) {
    let size = egui::vec2(
        ui.available_width(),
        ui.available_height().max(ROW_HEIGHT * 2.),
    );
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    if let Some(drag) = response.dnd_hover_payload::<KitDrag>()
        && drag.kit == kit
    {
        if let Some(why) = stack.no_drop.get(&drag.value) {
            refused(ui, why);
            return;
        }
        ui.painter().rect_stroke(
            rect.shrink(2.),
            3.,
            egui::Stroke::new(LINE, theme::orange()),
            egui::StrokeKind::Inside,
        );
        if let Some(drag) = response.dnd_release_payload::<KitDrag>() {
            run.push(drop_line(cmd, &drag, None));
        }
    }
    if !stack.menu.is_empty() {
        right_click_menu(&response, &stack.menu, "", cmd, run);
    }
}

/// The stack's menus stay open on a click inside, so that a `field` can be
/// edited there (#2858). A chosen command closes its menu itself.
fn menu_config() -> egui::containers::menu::MenuConfig {
    egui::containers::menu::MenuConfig::new()
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
}

/// The right-click menu of `response`, for row `id`.
fn right_click_menu(
    response: &egui::Response,
    entries: &[MenuEntry],
    id: &str,
    cmd: &str,
    run: &mut Vec<String>,
) {
    let config = menu_config();
    // Submenus close as the menu they find in this tag does.
    let tag = egui::containers::menu::MenuConfig::MENU_CONFIG_TAG;
    egui::Popup::context_menu(response)
        .close_behavior(config.close_behavior)
        .info(egui::UiStackInfo::new(egui::UiKind::Menu).with_tag_value(tag, config))
        .show(|ui| menu_entries(ui, entries, id, cmd, run));
}

/// A right-click menu's entries for row `id`.
fn menu_entries(
    ui: &mut egui::Ui,
    entries: &[MenuEntry],
    id: &str,
    cmd: &str,
    run: &mut Vec<String>,
) {
    for e in entries {
        if e.separator {
            ui.separator();
        } else if let Some(f) = &e.field {
            menu_field(ui, f, id, cmd, run);
        } else if !e.items.is_empty() {
            ui.menu_button(&e.label, |ui| menu_entries(ui, &e.items, id, cmd, run));
        } else {
            let text = match e.checked {
                Some(true) => format!("✓ {}", e.label),
                Some(false) => format!("    {}", e.label),
                None => e.label.clone(),
            };
            if ui.button(text).clicked() {
                let values: Vec<(&str, String)> =
                    e.value.iter().map(|v| ("value", v.clone())).collect();
                run.push(line(cmd, &e.action, id, &values));
                ui.close();
            }
        }
    }
}

/// A number being dragged: (its value, when the kit last showed it).
/// The stack file keeps the old value until the drag ends.
fn dragged_value(ui: &egui::Ui, draft: egui::Id) -> Option<f64> {
    ui.ctx()
        .data(|d| d.get_temp::<(f64, f64)>(draft))
        .map(|(v, _)| v)
}

/// A number field's edit, as After Effects scrubs one: while dragged it
/// holds its own value and the kit shows it every [`PREVIEW_EVERY`]
/// seconds (`action:preview`, not an undo step); on release, or a typed
/// value, `action:set` keeps it.
fn number_edit(
    ui: &egui::Ui,
    r: &egui::Response,
    draft: egui::Id,
    v: f64,
    (cmd, id, key): (&str, &str, &str),
    run: &mut Vec<String>,
) {
    let send = |action: &str, run: &mut Vec<String>| {
        run.push(line(
            cmd,
            action,
            id,
            &[("key", key.to_owned()), ("value", num(v))],
        ));
    };
    if r.drag_stopped() || (r.changed() && !r.dragged()) {
        ui.ctx().data_mut(|d| d.remove::<(f64, f64)>(draft));
        send("set", run);
    } else if r.dragged() {
        let now = ui.input(|i| i.time);
        let shown = ui.ctx().data(|d| d.get_temp::<(f64, f64)>(draft));
        let due = r.changed() && shown.is_none_or(|(_, at)| now - at >= PREVIEW_EVERY);
        let at = if due {
            now
        } else {
            shown.map_or(now, |(_, at)| at)
        };
        ui.ctx().data_mut(|d| d.insert_temp(draft, (v, at)));
        if due {
            send("preview", run);
        }
    }
}

/// A setting in a right-click menu: its stopwatch, label and control.
fn menu_field(ui: &mut egui::Ui, f: &Field, id: &str, cmd: &str, run: &mut Vec<String>) {
    ui.horizontal(|ui| {
        if let Some(animated) = f.animated {
            let watch = egui::RichText::new("⏱").color(if animated {
                theme::orange()
            } else {
                theme::weak_text()
            });
            if ui
                .add(egui::Button::new(watch).frame(false))
                .on_hover_text(if animated {
                    "Animated: click to remove its keys"
                } else {
                    "Click to animate (a key at the current time)"
                })
                .clicked()
            {
                run.push(line(
                    cmd,
                    "animate",
                    id,
                    &[("key", f.key.clone()), ("value", (!animated).to_string())],
                ));
            }
        }
        ui.add_sized(
            egui::vec2(FIELD_LABEL, ROW_HEIGHT),
            egui::Label::new(&f.label).truncate(),
        );
        let set = |run: &mut Vec<String>, v: String| {
            run.push(line(
                cmd,
                "set",
                id,
                &[("key", f.key.clone()), ("value", v)],
            ));
        };
        match f.kind {
            ColumnKind::Check => {
                let mut on = f.value.as_bool().unwrap_or(false);
                if ui.checkbox(&mut on, "").changed() {
                    set(run, on.to_string());
                }
            }
            ColumnKind::Choice => {
                let current = cell_text(Some(&f.value));
                ComboBox::from_id_salt(("kit-stack-menu-choice", id, &f.key))
                    .selected_text(&current)
                    .show_ui(ui, |ui| {
                        for c in &f.choices {
                            if ui.selectable_label(*c == current, c).clicked() && *c != current {
                                set(run, c.clone());
                            }
                        }
                    });
            }
            ColumnKind::Number => {
                let draft = ui.id().with(("kit-stack-field", id, &f.key));
                let mut v = dragged_value(ui, draft).unwrap_or(f.value.as_f64().unwrap_or(0.));
                let mut drag =
                    numeric_tab::DragValue::new(&mut v).max_decimals(f.decimals.unwrap_or(3));
                if let (Some(lo), Some(hi)) = (f.min, f.max) {
                    drag = drag.range(lo..=hi);
                }
                if let Some(s) = &f.suffix {
                    drag = drag.suffix(s.clone());
                }
                let r = ui.add_sized(egui::vec2(FIELD_WIDTH, ROW_HEIGHT - 2.), drag);
                number_edit(ui, &r, draft, v, (cmd, id, &f.key), run);
            }
            ColumnKind::Label => {
                let base = cell_text(Some(&f.value));
                let field_id = ui.make_persistent_id(("kit-stack-menu-text", id, &f.key));
                let mut text = ui
                    .ctx()
                    .data(|data| data.get_temp(field_id))
                    .unwrap_or_else(|| base.clone());
                let r = ui.add_sized(
                    egui::vec2(FIELD_WIDTH * 2., ROW_HEIGHT - 2.),
                    crate::controls::field_edit::singleline(&mut text).id(field_id),
                );
                // UIC-51: Tab accepts the draft and moves to the next field.
                numeric_tab::register(ui, &r, Some(&text));
                if r.lost_focus() {
                    ui.ctx().data_mut(|data| data.remove::<String>(field_id));
                    if numeric_tab::accepted(&r) && text != base {
                        set(run, text);
                    }
                } else if r.changed() {
                    ui.ctx().data_mut(|data| data.insert_temp(field_id, text));
                }
            }
        }
    });
}

/// One cell; a change runs `action:set id key value`.
fn stack_cell(
    ui: &mut egui::Ui,
    row: &Row,
    c: &Column,
    cell: egui::Rect,
    cmd: &str,
    state: &mut StackState,
    run: &mut Vec<String>,
) {
    let value = row.cells.get(&c.key);
    if value.is_none_or(Value::is_null) {
        return;
    }
    let set = |run: &mut Vec<String>, v: String| {
        run.push(line(
            cmd,
            "set",
            &row.id,
            &[("key", c.key.clone()), ("value", v)],
        ))
    };
    let text_color = if row.dim {
        theme::disabled_text()
    } else {
        theme::text()
    };
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(cell.shrink2(egui::vec2(1., 1.)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    match c.kind {
        ColumnKind::Check => {
            let mut on = value.and_then(Value::as_bool).unwrap_or(false);
            if child
                .checkbox(&mut on, "")
                .on_hover_text(&c.label)
                .changed()
            {
                set(run, on.to_string());
            }
        }
        ColumnKind::Label => {
            let mut text = egui::RichText::new(cell_text(value)).color(text_color);
            if row.selected {
                text = text.strong();
            }
            // the note shares the cell and never runs into the next column;
            // in full, it is the name's tooltip
            child.shrink_clip_rect(cell);
            let name = child
                .scope(|ui| {
                    if row.note.is_some() {
                        ui.set_max_width(cell.width() * NAME_SHARE);
                    }
                    ui.add(egui::Label::new(text).truncate().selectable(false))
                })
                .inner;
            if let Some(note) = &row.note {
                name.on_hover_text(note);
                child.add(
                    egui::Label::new(egui::RichText::new(note).small().color(theme::weak_text()))
                        .truncate()
                        .selectable(false),
                );
            }
        }
        ColumnKind::Choice => {
            let own: Vec<String> = value
                .and_then(|v| v.get("choices"))
                .and_then(Value::as_array)
                .map(|a| a.iter().map(|x| cell_text(Some(x))).collect())
                .unwrap_or_default();
            let choices = if own.is_empty() { &c.choices } else { &own };
            let current = cell_text(value);
            let mut width = cell.width() - 8.;
            if c.whip {
                whip_handle(&mut child, row, c, state);
                width -= WHIP_SIZE + 2.;
            }
            ComboBox::from_id_salt(("kit-stack-choice", &row.id, &c.key))
                .width(width)
                .selected_text(egui::RichText::new(&current).color(text_color))
                .show_ui(&mut child, |ui| {
                    for choice in choices {
                        if ui.selectable_label(*choice == current, choice).clicked()
                            && *choice != current
                        {
                            set(run, choice.clone());
                        }
                    }
                });
        }
        ColumnKind::Number => {
            let draft = child.id().with(("kit-stack-number", &row.id, &c.key));
            let base = value.and_then(Value::as_f64).unwrap_or(0.);
            let mut v = dragged_value(&child, draft).unwrap_or(base);
            let mut drag =
                numeric_tab::DragValue::new(&mut v).max_decimals(c.decimals.unwrap_or(1));
            if let (Some(lo), Some(hi)) = (c.min, c.max) {
                drag = drag.range(lo..=hi);
            }
            if let Some(s) = &c.suffix {
                drag = drag.suffix(s.clone());
            }
            let r = child.add_sized(cell.size() - egui::vec2(2., 2.), drag);
            number_edit(&child, &r, draft, v, (cmd, &row.id, &c.key), run);
        }
    }
}

/// The row's bar and keys in the timeline; dragging the bar's ends or
/// middle runs `action:range`, dragging a key `action:key`.
fn stack_track(
    ui: &mut egui::Ui,
    row: &Row,
    rect: egui::Rect,
    m: TimeMap,
    cmd: &str,
    state: &mut StackState,
    run: &mut Vec<String>,
) {
    let track = egui::Rect::from_x_y_ranges(m.left..=m.left + m.width, rect.y_range());
    let painter = ui.painter_at(track);
    let pointer = ui.ctx().pointer_latest_pos().unwrap_or_default();
    if let Some(bar) = row.bar {
        let shown = match &state.drag {
            Some(Drag::Bar {
                id,
                grip,
                bar: b,
                from,
            }) if *id == row.id => dragged_bar(&m, *b, *grip, *from, pointer.x),
            _ => bar,
        };
        let r = egui::Rect::from_x_y_ranges(
            m.x(shown[0])..=m.x(shown[1] + 1.),
            rect.shrink(4.).y_range(),
        );
        let fill = if row.dim {
            theme::control()
        } else {
            theme::cyan().gamma_multiply(0.45)
        };
        painter.rect_filled(r, 3., fill);
        let response = ui.interact(
            r,
            ui.id().with(("kit-stack-bar", &row.id)),
            egui::Sense::drag(),
        );
        if response.drag_started() {
            let p = response.interact_pointer_pos().unwrap_or(pointer);
            let grip = if (p.x - r.left()).abs() < BAR_GRIP {
                Grip::Start
            } else if (p.x - r.right()).abs() < BAR_GRIP {
                Grip::End
            } else {
                Grip::Both
            };
            state.drag = Some(Drag::Bar {
                id: row.id.clone(),
                grip,
                bar,
                from: p.x,
            });
        }
        if response.drag_stopped() {
            run.push(line(
                cmd,
                "range",
                &row.id,
                &[("start", num(shown[0])), ("end", num(shown[1]))],
            ));
            state.drag = None;
        }
    }
    for &k in &row.keys {
        let shown = match &state.drag {
            Some(Drag::Key { id, frame, from }) if *id == row.id && *frame == k => {
                k + m.frame(pointer.x) - m.frame(*from)
            }
            _ => k,
        };
        let c = egui::pos2(m.x(shown), rect.center().y);
        let d = 5.;
        painter.add(egui::Shape::convex_polygon(
            vec![
                c + egui::vec2(0., -d),
                c + egui::vec2(d, 0.),
                c + egui::vec2(0., d),
                c + egui::vec2(-d, 0.),
            ],
            theme::text(),
            egui::Stroke::NONE,
        ));
        let hit = egui::Rect::from_center_size(c, egui::vec2(2. * d + 2., 2. * d + 2.));
        let response = ui.interact(
            hit,
            ui.id().with(("kit-stack-key", &row.id, k.to_bits())),
            egui::Sense::drag(),
        );
        if response.drag_started() {
            state.drag = Some(Drag::Key {
                id: row.id.clone(),
                frame: k,
                from: pointer.x,
            });
        }
        if response.drag_stopped() {
            if shown != k {
                run.push(line(
                    cmd,
                    "key",
                    &row.id,
                    &[("from", num(k)), ("to", num(shown))],
                ));
            }
            state.drag = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> KitView {
        KitView {
            kit: "octane_bridge".into(),
            kit_name: "Octane".into(),
            decl: serde_json::from_str(
                r#"{"id": "compositor", "label": "Compositor", "stack": "x"}"#,
            )
            .expect("a view"),
        }
    }

    const FILE: &str = r#"{
        "command": "octane_bridge.compStack",
        "tabs": [{"id": "c1", "label": "Grade"}], "tab": "c1",
        "columns": [{"key": "on", "kind": "check"}, {"key": "name", "label": "Layer"},
                    {"key": "mode", "kind": "choice", "choices": ["Normal", "Add"]}],
        "rows": [
            {"id": "c1l2", "cells": {"on": true, "name": "Bloom", "mode": "Add"}, "open": false,
             "bar": [0, 48], "keys": [12]},
            {"id": "c1l2e1", "depth": 1, "cells": {"name": "fx Blur"}},
            {"id": "c1l1", "cells": {"name": "Beauty"}, "open": true},
            {"id": "c1l1m1", "depth": 1, "cells": {"name": "mask Ellipse"}}
        ],
        "time": {"start": 0, "end": 100, "now": 24}
    }"#;

    #[test]
    fn a_stack_file_reads_and_folded_rows_hide_their_children() {
        let stack = parse(FILE).expect("reads");
        assert_eq!(stack.columns[1].kind, ColumnKind::Label);
        assert_eq!(stack.columns[2].kind, ColumnKind::Choice);
        let shown: Vec<&str> = visible(&stack.rows).iter().map(|r| r.id.as_str()).collect();
        assert_eq!(shown, ["c1l2", "c1l1", "c1l1m1"]);
        assert_eq!(stack.time.map(|t| (t.start, t.end)), Some((0., 100.)));
        assert!(parse("not json").is_none());
    }

    #[test]
    fn only_the_kits_own_command_runs() {
        let mut stack = parse(FILE).expect("reads");
        assert_eq!(
            own_command(&view(), &stack),
            Some("octane_bridge.compStack")
        );
        stack.command = "file.close".into();
        assert_eq!(own_command(&view(), &stack), None);
        stack.command = "octane_bridgeX.compStack".into();
        assert_eq!(own_command(&view(), &stack), None);
    }

    #[test]
    fn an_unowned_stack_does_not_discard_view_toolbar_commands() {
        let mut app = Operandi::empty();
        let file_name = format!("operandi-stack-view-{}.json", std::process::id());
        let path = std::env::temp_dir().join(&file_name);
        std::fs::write(&path, FILE.replace("octane_bridge.compStack", "file.close")).unwrap();
        let mut view = view();
        view.decl.stack = Some(format!("{{temp}}/{file_name}"));
        let mut lines = vec!["octane_bridge.toolbar".to_owned()];
        let ctx = egui::Context::default();
        let mut drew = false;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let area = ui.available_rect_before_wrap();
                app.kit_stack(ui, 1, &view, area, &mut lines);
                drew = true;
            });
        });
        std::fs::remove_file(path).unwrap();
        assert!(drew);
        assert_eq!(lines, ["octane_bridge.toolbar"]);
    }

    #[test]
    fn reveal_runs_for_the_hovered_stack_without_text_focus() {
        let mut app = Operandi::empty();
        let name = format!("operandi-stack-reveal-{}.json", std::process::id());
        let path = std::env::temp_dir().join(&name);
        std::fs::write(&path, FILE).unwrap();
        let mut view = view();
        view.decl.stack = Some(format!("{{temp}}/{name}"));
        for (pointer, focus, reveal) in
            [(30., false, true), (600., false, false), (30., true, false)]
        {
            let ctx = egui::Context::default();
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(500., 350.),
                )),
                events: vec![
                    egui::Event::PointerMoved(egui::pos2(pointer, 40.)),
                    egui::Event::Key {
                        key: egui::Key::U,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            };
            let mut commands = Vec::new();
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    if focus {
                        let id = ui.id().with("focused");
                        let mut text = String::new();
                        ui.ctx().memory_mut(|m| m.request_focus(id));
                        let response =
                            ui.add(crate::controls::field_edit::singleline(&mut text).id(id));
                        numeric_tab::register(ui, &response, Some(&text));
                    }
                    app.kit_stack(ui, 1, &view, ui.available_rect_before_wrap(), &mut commands);
                });
            });
            assert_eq!(
                commands == [line("octane_bridge.compStack", "reveal", "", &[])],
                reveal,
                "{commands:?}"
            );
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn lines_carry_the_row_and_its_values() {
        assert_eq!(
            line(
                "k.c",
                "set",
                "c1l2",
                &[("key", "mode".into()), ("value", "Linear Light".into())]
            ),
            "k.c action:set id:{c1l2} key:{mode} value:{Linear Light}"
        );
        assert_eq!(num(12.0), "12");
        assert_eq!(num(0.5), "0.5000");
        assert_eq!(
            move_line("k.c", "c1l1", "c1l2", true).as_deref(),
            Some("k.c action:move id:{c1l1} to:{c1l2} place:{above}")
        );
        assert_eq!(move_line("k.c", "c1l1", "c1l1", true), None);
    }

    #[test]
    fn menus_and_drops_read_and_run_the_kits_lines() {
        let row: Row = serde_json::from_str(
            r#"{"id": "c1l2", "menu": [
                {"label": "Add Effect", "items": [{"label": "Bloom", "action": "effect", "value": "bloom"}]},
                {"separator": true},
                {"field": {"key": "opacity", "label": "Opacity", "kind": "number", "value": 50, "animated": false}}
            ]}"#,
        )
        .expect("a row");
        assert_eq!(row.menu[0].items[0].value.as_deref(), Some("bloom"));
        assert!(row.menu[1].separator);
        let f = row.menu[2].field.as_ref().expect("a field");
        assert_eq!((f.kind, f.animated), (ColumnKind::Number, Some(false)));
        let drag = KitDrag {
            kit: "k".into(),
            value: "Light ID 2".into(),
            label: "Light ID 2".into(),
        };
        assert_eq!(
            drop_line("k.c", &drag, Some(("c1l2", false))),
            "k.c action:drop id:{c1l2} value:{Light ID 2} place:{below}"
        );
        assert_eq!(
            drop_line("k.c", &drag, None),
            "k.c action:drop id:{} value:{Light ID 2}"
        );
    }

    #[test]
    fn ruler_tick_count_depends_on_width_even_over_large_ranges() {
        let map = TimeMap {
            left: 0.,
            width: 200.,
            start: 0.,
            end: 1e12,
        };
        assert_eq!(
            map.ruler_ticks().collect::<Vec<_>>(),
            [0., 2e11, 4e11, 6e11, 8e11, 1e12]
        );
    }

    #[test]
    fn a_whip_column_reads_and_its_drop_names_the_row() {
        let stack = parse(
            r#"{"command": "kit.x", "columns": [
                {"key": "matte", "label": "Track Matte", "kind": "choice", "whip": true}],
                "rows": [{"id": "l1"}, {"id": "l2"}]}"#,
        )
        .expect("reads");
        assert!(stack.columns[0].whip);
        let tabs = parse(
            r#"{"command": "kit.x", "tabs": [{"id": "c1", "label": "Comp 1",
                "menu": [{"label": "Delete Comp", "action": "deletecomp"}]}]}"#,
        )
        .expect("reads");
        assert_eq!(tabs.tabs[0].menu[0].action, "deletecomp");
        assert_eq!(
            line(
                "kit.x",
                "whip",
                "l1",
                &[("key", "matte".into()), ("to", "l2".into())]
            ),
            "kit.x action:whip id:{l1} key:{matte} to:{l2}"
        );
    }

    #[test]
    fn property_rows_stay_when_pinned_and_find_their_keys() {
        let stack = parse(
            r#"{"command": "kit.x", "rows": [
                {"id": "l1", "depth": 0, "open": false},
                {"id": "l1|opacity", "depth": 1, "pinned": true, "keys": [0, 24],
                 "field": {"key": "opacity", "label": "Opacity", "kind": "number",
                           "value": 50, "animated": true}},
                {"id": "l1|amount", "depth": 1,
                 "field": {"key": "amount", "label": "Amount", "kind": "number", "value": 1}},
                {"id": "l2", "depth": 0}]}"#,
        )
        .expect("reads");
        let ids: Vec<&str> = visible(&stack.rows).iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["l1", "l1|opacity", "l2"]);
        let keys = &stack.rows[1].keys;
        assert_eq!(key_beside(keys, 10., false), Some(0.));
        assert_eq!(key_beside(keys, 10., true), Some(24.));
        assert_eq!(key_beside(keys, 24., true), None);
        assert_eq!(key_beside(keys, 0., false), None);
    }

    #[test]
    fn bars_drag_by_whole_frames() {
        let map = TimeMap {
            left: 100.,
            width: 200.,
            start: 0.,
            end: 100.,
        };
        assert_eq!(map.x(50.), 200.);
        assert_eq!(map.frame(200.), 50.);
        assert_eq!(
            dragged_bar(&map, [10., 40.], Grip::Both, 120., 130.),
            [15., 45.]
        );
        assert_eq!(
            dragged_bar(&map, [10., 40.], Grip::Start, 120., 200.),
            [40., 40.]
        );
        assert_eq!(
            dragged_bar(&map, [10., 40.], Grip::End, 120., 100.),
            [10., 30.]
        );
    }
}
