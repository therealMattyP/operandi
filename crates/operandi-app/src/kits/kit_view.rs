//! Kit views (`[[view]]`, docs/KITS.md): a view-area kind a kit adds, such
//! as the Octane Live Bridge's render view. The content arrow of any view
//! area lists them while their kit is on; the slot saves with the layout
//! (kind `Kit View <kit>.<view>`), so it docks, tabs and tears off like the
//! 3D and UV views. Operandi draws everything (KIT-4): the picture file
//! the kit's outside program writes, with zoom and pan, a line of values
//! from the kit's info file, buttons, and a render region dragged on the
//! picture, which runs the kit's region command.
use crate::*;
use operandi_core::kit_panel::{self, KitView};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;

/// How a kit view slot looks at its picture now (not saved).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ViewState {
    /// Screen pixels per picture pixel; `None` fits the picture.
    pub zoom: Option<f32>,
    /// The picture's centre, from the view's centre, in screen points.
    pub pan: egui::Vec2,
    /// Dragging the primary button draws a render region instead of
    /// panning.
    pub region_mode: bool,
    /// Where a region drag started, in picture fractions.
    pub drag_from: Option<egui::Pos2>,
    /// The region last sent, in picture fractions (for drawing it).
    pub region: Option<egui::Rect>,
    /// The pick button held down: a click on the picture runs its command.
    pub pick: Option<usize>,
    /// A navigation drag on the picture (`navigate`): what it does, the
    /// button that started it, where it started and where it was last.
    pub nav: Option<NavDrag>,
}

/// A navigation drag on a `navigate` view's picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct NavDrag {
    pub kind: crate::input::NavigationKind,
    pub button: egui::PointerButton,
    pub start: egui::Pos2,
    pub last: egui::Pos2,
}

/// One step of a navigation drag for the 3D view to take: the drag from
/// `last` to `pos` (started at `start`); `released` on the button's
/// release.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct NavStep {
    pub drag: NavDrag,
    pub pos: egui::Pos2,
    pub released: bool,
}

impl Default for ViewState {
    fn default() -> Self {
        Self {
            zoom: None,
            pan: egui::Vec2::ZERO,
            region_mode: false,
            drag_from: None,
            region: None,
            pick: None,
            nav: None,
        }
    }
}

thread_local! {
    static STATES: RefCell<HashMap<u32, ViewState>> = RefCell::default();
}

pub(crate) fn state_of(key: u32) -> ViewState {
    STATES.with(|s| s.borrow().get(&key).copied().unwrap_or_default())
}

fn set_state(key: u32, state: ViewState) {
    STATES.with(|s| {
        s.borrow_mut().insert(key, state);
    });
}

/// Smallest and largest zoom, screen pixels per picture pixel.
const ZOOM_RANGE: std::ops::RangeInclusive<f32> = 0.05..=32.0;

/// Where the picture goes in `area` for `state`: its screen rectangle.
pub(crate) fn picture_rect(area: egui::Rect, size: [usize; 2], state: &ViewState) -> egui::Rect {
    let (w, h) = (size[0].max(1) as f32, size[1].max(1) as f32);
    let zoom = state
        .zoom
        .unwrap_or_else(|| (area.width() / w).min(area.height() / h));
    egui::Rect::from_center_size(area.center() + state.pan, egui::vec2(w * zoom, h * zoom))
}

/// The value at a dotted key (`stats.renderTime`) of a JSON document.
pub(crate) fn info_value(doc: &Value, key: &str) -> Option<String> {
    let mut v = doc;
    for part in key.split('.') {
        v = v.get(part)?;
    }
    Some(match v {
        Value::Null => return None,
        Value::String(s) => s.clone(),
        Value::Number(n) => match n.as_f64() {
            Some(f) if f.fract() != 0.0 => format!("{f:.2}"),
            _ => n.to_string(),
        },
        Value::Bool(b) => if *b { "yes" } else { "no" }.into(),
        other => other.to_string(),
    })
}

/// The info line: `Label value` pairs read from the kit's info file.
pub(crate) fn info_line(view: &KitView) -> Option<String> {
    let path = operandi_core::kit_manifest::expand_folder(view.decl.info.as_deref()?)?;
    let text = std::fs::read_to_string(path).ok()?;
    let doc: Value = serde_json::from_str(&text).ok()?;
    let parts: Vec<String> = view
        .decl
        .info_keys
        .iter()
        .filter_map(|[label, key]| info_value(&doc, key).map(|v| format!("{label} {v}")))
        .collect();
    (!parts.is_empty()).then(|| parts.join("   "))
}

/// The view's info file as JSON, if it has one that reads.
fn info_doc(view: &KitView) -> Option<Value> {
    let path = operandi_core::kit_manifest::expand_folder(view.decl.info.as_deref()?)?;
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// The command line a click on the picture runs: the info file's `click`,
/// when it is one of the kit's own commands (`<kit>.…`), so an info file
/// can't run anything else.
pub(crate) fn click_line(view: &KitView, doc: Option<&Value>) -> Option<String> {
    let line = doc?.get("click")?.as_str()?.trim();
    let own = line
        .split_whitespace()
        .next()?
        .strip_prefix(view.kit.as_str())?
        .starts_with('.');
    own.then(|| line.to_owned())
}

/// Whether the info file's value at a dotted key is true (true, a number
/// other than 0, a string other than "" and "false").
pub(crate) fn info_true(doc: Option<&Value>, key: &str) -> bool {
    let mut v = match doc {
        Some(d) => d,
        None => return false,
    };
    for part in key.split('.') {
        match v.get(part) {
            Some(x) => v = x,
            None => return false,
        }
    }
    match v {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty() && s != "false",
        Value::Null => false,
        _ => true,
    }
}

/// A choice's entries `(label, value)` and its current value: fixed items
/// with the info file's `current`, or the kit's file.
pub(crate) fn choice_items(
    c: &operandi_core::kit_manifest::ViewChoice,
    info: Option<&Value>,
) -> (Vec<(String, String)>, Option<String>) {
    let text = |v: &Value| match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    if let Some(file) = &c.file {
        let doc: Option<Value> = operandi_core::kit_manifest::expand_folder(file)
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).ok());
        let Some(doc) = doc else {
            return (Vec::new(), None);
        };
        // `{"items": [{"label", "value"}], "current"}`, or a bare list of
        // `[label, value]` pairs (no current).
        let list = doc
            .as_array()
            .or_else(|| doc.get("items").and_then(Value::as_array));
        let items = list
            .map(|a| {
                a.iter()
                    .filter_map(|e| {
                        if let Some([l, v]) = e.as_array().map(Vec::as_slice) {
                            return Some((text(l), text(v)));
                        }
                        let value = e.get("value")?;
                        let label = e.get("label").map_or_else(|| text(value), text);
                        Some((label, text(value)))
                    })
                    .collect()
            })
            .unwrap_or_default();
        return (items, doc.get("current").map(text));
    }
    let current = c
        .current
        .as_deref()
        .and_then(|k| info.and_then(|d| info_value(d, k)));
    (
        c.items
            .iter()
            .map(|[l, v]| (l.clone(), v.clone()))
            .collect(),
        current,
    )
}

/// The line a pick button runs at `f` (fractions of the picture); with
/// Shift or Cmd (Ctrl) held, `with:shift`, `with:command` or
/// `with:shift+command`, as After Effects adds and removes with them.
pub(crate) fn pick_line(command: &str, f: egui::Pos2, mods: egui::Modifiers) -> String {
    let held: Vec<&str> = [(mods.shift, "shift"), (mods.command, "command")]
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
        .collect();
    let mut line = format!("{} x:{:.4} y:{:.4}", command.trim(), f.x, f.y);
    if !held.is_empty() {
        line.push_str(&format!(" with:{}", held.join("+")));
    }
    line
}

/// The line the region command runs for `r` (fractions of the picture
/// from its top left), or with no rectangle to clear it.
pub(crate) fn region_line(command: &str, r: Option<egui::Rect>) -> String {
    match r {
        Some(r) => format!(
            "{} x0:{:.4} y0:{:.4} x1:{:.4} y1:{:.4}",
            command.trim(),
            r.min.x.clamp(0., 1.),
            r.min.y.clamp(0., 1.),
            r.max.x.clamp(0., 1.),
            r.max.y.clamp(0., 1.)
        ),
        None => command.trim().to_owned(),
    }
}

impl Operandi {
    /// The view-area slot `key` shows kit view `id` (`Kit View <id>`).
    pub(crate) fn kit_view_pane(&mut self, ui: &mut egui::Ui, key: u32, id: &str) {
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 0., theme::panel());
        if ui.ctx().viewport_id() == egui::ViewportId::ROOT {
            self.view_rects.insert(key, rect);
        }
        let header = crate::viewport_buttons::HEADER_CLEARANCE;
        let body = egui::Rect::from_min_max(rect.min + egui::vec2(0., header), rect.max);
        match kit_panel::kit_view(id) {
            Some(view) => self.kit_view_body(ui, key, &view, body),
            None => {
                ui.painter().text(
                    body.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("{id}\n(its kit is off)"),
                    crate::typography::standard_font(),
                    theme::disabled_text(),
                );
            }
        }
        let y = rect.top() + header - crate::viewport_buttons::HEADER_HEIGHT / 2.;
        self.view_dot(ui, key, rect, rect);
        let arrow = egui::Rect::from_center_size(
            egui::pos2(rect.right() - 4. - crate::viewport_buttons::ARROW / 2., y),
            egui::vec2(crate::viewport_buttons::ARROW, 16.),
        );
        self.content_arrow(ui, key, arrow);
    }

    fn kit_view_body(&mut self, ui: &mut egui::Ui, key: u32, view: &KitView, body: egui::Rect) {
        let id = view.id();
        if self.kit_ui.widgets.has_view(&id) {
            let mut widget_ui = ui.new_child(egui::UiBuilder::new().max_rect(body));
            self.kit_widget_ui(&mut widget_ui, super::kit_widget::Surface::View(key), &id);
            return;
        }
        let mut state = state_of(key);
        let mut run: Vec<String> = Vec::new();
        let image_path = operandi_core::kit_manifest::expand_folder(&view.decl.image);
        let info = info_line(view);
        let info_h = if info.is_some() {
            INFO_HEIGHT.min(body.height().max(0.))
        } else {
            0.
        };
        let mut content = egui::Rect::from_min_max(body.min, body.max - egui::vec2(0., info_h));
        let below = view.decl.settings_below;
        if below {
            // The settings row sits under the picture, above the info line.
            let row = egui::Rect::from_min_max(
                egui::pos2(
                    content.left(),
                    (content.bottom() - TOOL_ROW_HEIGHT).max(content.top()),
                ),
                content.max,
            );
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(row.shrink2(TOOL_INSET))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            child.shrink_clip_rect(row);
            self.kit_view_settings(
                &mut child,
                key,
                view,
                image_path.as_deref(),
                &mut state,
                &mut run,
            );
            content.max.y = row.top();
        }
        let bottom = toolbar_bottom(ui, key, content, |child| {
            self.kit_view_buttons(child, view, &mut state, &mut run);
            if !below {
                self.kit_view_settings(
                    child,
                    key,
                    view,
                    image_path.as_deref(),
                    &mut state,
                    &mut run,
                );
            }
        });
        let area = egui::Rect::from_min_max(egui::pos2(body.left(), bottom), content.max);
        if let Some(text) = &info {
            let status =
                egui::Rect::from_min_max(egui::pos2(body.left(), content.bottom()), body.max);
            ui.painter_at(status).text(
                egui::pos2(body.left() + 8., body.bottom() - info_h / 2.),
                egui::Align2::LEFT_CENTER,
                text,
                crate::typography::standard_font(),
                theme::disabled_text(),
            );
        }
        if area.is_positive() && view.decl.stack.is_some() {
            self.kit_stack(ui, key, view, area, &mut run);
        } else if area.is_positive() {
            // A shared frame when there is one; the picture file otherwise
            // (not even loaded meanwhile).
            let shared = shared_picture(ui, view, area, &state);
            let (texture, problem) = match (&shared, &image_path) {
                (Some(_), _) => (None, None),
                (None, Some(path)) => crate::kit_ui::picture(ui.ctx(), path),
                (None, None) => (
                    None,
                    Some(format!(
                        "{} isn't a folder on this computer",
                        view.decl.image
                    )),
                ),
            };
            let response = ui.interact(
                area,
                egui::Id::new(("kit-view", key)),
                egui::Sense::click_and_drag(),
            );
            let picture = shared.or_else(|| {
                texture.map(|tex| Picture {
                    size: tex.size(),
                    tex,
                    part: WHOLE,
                })
            });
            if let Some(picture) = picture {
                let steps = self.kit_view_navigation(ui, &response, view, &mut state);
                interact_with_picture(ui, response, area, &picture, view, &mut state, &mut run);
                self.kit_view_navigate(&steps, area);
            } else {
                ui.painter_at(area).text(
                    area.center(),
                    egui::Align2::CENTER_CENTER,
                    problem.unwrap_or_else(|| "No picture yet".into()),
                    crate::typography::standard_font(),
                    theme::disabled_text(),
                );
            }
        }
        set_state(key, state);
        for line in run {
            self.execute(&line);
        }
    }

    /// The view's `[[view.button]]`s, in the top row.
    fn kit_view_buttons(
        &mut self,
        child: &mut egui::Ui,
        view: &KitView,
        state: &mut ViewState,
        run: &mut Vec<String>,
    ) {
        let info_doc = info_doc(view);
        for (i, b) in view.decl.buttons.iter().enumerate() {
            let on = b.pick && state.pick == Some(i)
                || b.on
                    .as_deref()
                    .is_some_and(|k| info_true(info_doc.as_ref(), k));
            let own = self.kit_button_state(&b.command).unwrap_or_default();
            let (on, off) = (on || own.on, own.unavailable.as_deref());
            if crate::kit_ui::kit_button(child, b, b.icon.is_some(), on, off).clicked() {
                if b.pick {
                    state.pick = (state.pick != Some(i)).then_some(i);
                    state.region_mode = false;
                } else {
                    run.push(b.command.clone());
                }
            }
        }
    }

    /// The view's settings: its drop-downs, then Fit, 100%, To Render
    /// Window and Region; after the buttons, or under the picture with
    /// `settings_below`.
    fn kit_view_settings(
        &mut self,
        child: &mut egui::Ui,
        key: u32,
        view: &KitView,
        image_path: Option<&std::path::Path>,
        state: &mut ViewState,
        run: &mut Vec<String>,
    ) {
        let info_doc = info_doc(view);
        for (i, c) in view.decl.choices.iter().enumerate() {
            let (items, current) = choice_items(c, info_doc.as_ref());
            if c.tabs {
                for (label, value) in &items {
                    let r = child
                        .selectable_label(Some(value) == current.as_ref(), label)
                        .on_hover_text(format!("{} (drag it into a stack)", c.label));
                    // The entry can be dragged into a stack view of the
                    // same kit (a pass into the compositor).
                    // the same widget senses the drag, so a click still
                    // chooses the entry (Leo, 2026-12-10)
                    let drag = r.interact(egui::Sense::drag());
                    drag.dnd_set_drag_payload(super::kit_stack::KitDrag {
                        kit: view.kit.clone(),
                        value: value.clone(),
                        label: label.clone(),
                    });
                    if drag.clicked() {
                        run.push(format!("{} value:{{{value}}}", c.command.trim()));
                    }
                    if drag.dragged() {
                        super::kit_stack::drag_ghost(child.ctx(), label);
                    }
                }
                child.add_space(child.spacing().item_spacing.x);
                continue;
            }
            let shown = items
                .iter()
                .find(|(_, v)| Some(v) == current.as_ref())
                .map_or_else(|| c.label.clone(), |(l, _)| l.clone());
            ComboBox::from_id_salt(("kit-view-choice", key, i))
                .selected_text(shown)
                .show_ui(child, |ui| {
                    for (label, value) in &items {
                        if ui
                            .selectable_label(Some(value) == current.as_ref(), label)
                            .clicked()
                        {
                            run.push(format!("{} value:{{{value}}}", c.command.trim()));
                        }
                    }
                })
                .response
                .on_hover_text(&c.label);
        }
        if view.decl.stack.is_some() {
            // a stack has no picture to fit, zoom, keep or cut a region of
            return;
        }
        child.add_space(child.spacing().item_spacing.x);
        if child
            .button("Fit")
            .on_hover_text("Fit the picture (F)")
            .clicked()
        {
            state.zoom = None;
            state.pan = egui::Vec2::ZERO;
        }
        if child
            .button("100%")
            .on_hover_text("One picture pixel per screen pixel")
            .clicked()
        {
            state.zoom = Some(1.0 / child.ctx().pixels_per_point());
            state.pan = egui::Vec2::ZERO;
        }
        if let Some(path) = image_path
            && child
                .button("To Render Window")
                .on_hover_text("Keep this frame in the Render window, to save or compare it")
                .clicked()
        {
            self.viewer_load(path);
            self.render.open = true;
            self.render.focus = true;
        }
        if let Some(cmd) = &view.decl.region {
            if child
                .selectable_label(state.region_mode, "Region")
                .on_hover_text("Drag on the picture to render only that part")
                .clicked()
            {
                state.region_mode = !state.region_mode;
                state.pick = None;
            }
            if state.region.is_some() && child.button("Clear Region").clicked() {
                state.region = None;
                run.push(region_line(cmd, None));
            }
        }
    }
}

// Keep the existing single-row footprint and the inset used by kit view controls.
const TOOL_ROW_HEIGHT: f32 = 26.;
const TOOL_INSET: egui::Vec2 = egui::vec2(6., 2.);
// Reserve a single text line for the kit's status below the picture.
const INFO_HEIGHT: f32 = 20.;

fn toolbar_bottom(
    ui: &mut egui::Ui,
    key: u32,
    content: egui::Rect,
    controls: impl FnOnce(&mut egui::Ui),
) -> f32 {
    if !content.is_positive() {
        return content.bottom();
    }
    // Even with many buttons, leave half of a short pane available for the picture.
    let max_height = (content.height() * 0.5)
        .max(TOOL_ROW_HEIGHT)
        .min(content.height());
    let toolbar = egui::Rect::from_min_size(content.min, egui::vec2(content.width(), max_height));
    let room = toolbar.shrink2(TOOL_INSET);
    if !room.is_positive() {
        return toolbar.bottom();
    }
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(room)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.shrink_clip_rect(toolbar);
    egui::ScrollArea::vertical()
        .id_salt(("kit-view-controls", key))
        .min_scrolled_height(0.)
        .max_height(room.height())
        .show(&mut child, |ui| ui.horizontal_wrapped(controls));
    (child.min_rect().bottom() + TOOL_INSET.y)
        .max(content.top() + TOOL_ROW_HEIGHT)
        .min(toolbar.bottom())
}

impl Operandi {
    /// A `navigate` view: a drag the 3D view's navigation preset claims
    /// (Alt+drag orbits in the Modo preset) becomes steps for the 3D view;
    /// the picture's own pan, region and pick leave it alone.
    fn kit_view_navigation(
        &self,
        ui: &egui::Ui,
        response: &egui::Response,
        view: &KitView,
        state: &mut ViewState,
    ) -> Vec<NavStep> {
        let mut steps = Vec::new();
        if !view.decl.navigate {
            state.nav = None;
            return steps;
        }
        let mods = ui.input(|i| i.modifiers);
        for button in [
            egui::PointerButton::Primary,
            egui::PointerButton::Middle,
            egui::PointerButton::Secondary,
        ] {
            if state.nav.is_none()
                && response.drag_started_by(button)
                && let Some(kind) = self.input_preferences.navigation.navigation(button, mods)
                && let Some(p) = response.interact_pointer_pos()
            {
                // where the press was, not where the drag was noticed
                let start = ui.input(|i| i.pointer.press_origin()).unwrap_or(p);
                state.nav = Some(NavDrag {
                    kind,
                    button,
                    start,
                    last: start,
                });
            }
        }
        let Some(mut drag) = state.nav else {
            return steps;
        };
        let pos = response
            .interact_pointer_pos()
            .or_else(|| ui.input(|i| i.pointer.latest_pos()))
            .unwrap_or(drag.last);
        let released = !ui.input(|i| i.pointer.button_down(drag.button));
        if pos != drag.last || released {
            steps.push(NavStep {
                drag,
                pos,
                released,
            });
        }
        drag.last = pos;
        state.nav = (!released).then_some(drag);
        steps
    }

    /// The 3D view takes the steps of a `navigate` view's drag, as if it
    /// had been dragged itself (Camera view writes the camera item back
    /// once the drag ends, as there).
    fn kit_view_navigate(&mut self, steps: &[NavStep], area: egui::Rect) {
        for step in steps {
            let d = step.drag;
            if step.pos != d.last {
                self.navigate_gesture(d.kind, d.start, d.last, step.pos, area);
            }
            if step.released {
                self.navigation_release(d.kind, d.start, step.pos, area);
            }
        }
    }
}

/// The whole picture, in fractions of it.
const WHOLE: egui::Rect = egui::Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(1., 1.));

/// What the view draws: a texture holding `part` (fractions, from the top
/// left) of a picture of `size` pixels. A picture file's texture holds all
/// of it; a shared frame's only the part on screen, at screen resolution.
pub(crate) struct Picture {
    pub tex: egui::TextureHandle,
    pub size: [usize; 2],
    pub part: egui::Rect,
}

/// The view's shared frame (`shared`), when it has one to show: sampled
/// to the part of it the view shows, at the screen's pixels.
fn shared_picture(
    ui: &egui::Ui,
    view: &KitView,
    area: egui::Rect,
    state: &ViewState,
) -> Option<Picture> {
    let path = operandi_core::kit_manifest::expand_folder(view.decl.shared.as_deref()?)?;
    if let Some(key) = &view.decl.shared_on
        && !info_true(info_doc(view).as_ref(), key)
    {
        return None;
    }
    let ppp = ui.ctx().pixels_per_point();
    let max_side = ui.ctx().input(|i| i.max_texture_side);
    let (tex, size, part) = crate::kits::kit_shared_frame::picture(ui.ctx(), &path, |size| {
        let pic = picture_rect(area, size, state);
        let seen = pic.intersect(area);
        if !seen.is_positive() || !pic.is_positive() {
            return (WHOLE, [1, 1]);
        }
        let part = egui::Rect::from_min_max(
            egui::pos2(
                (seen.left() - pic.left()) / pic.width(),
                (seen.top() - pic.top()) / pic.height(),
            ),
            egui::pos2(
                (seen.right() - pic.left()) / pic.width(),
                (seen.bottom() - pic.top()) / pic.height(),
            ),
        );
        let out =
            crate::kits::kit_shared_frame::sample_size(size, part, seen.size() * ppp, max_side);
        (part, out)
    })?;
    Some(Picture { tex, size, part })
}

/// Pan, zoom, pick and draw the region within the picture area.
fn interact_with_picture(
    ui: &egui::Ui,
    response: egui::Response,
    area: egui::Rect,
    picture: &Picture,
    view: &KitView,
    state: &mut ViewState,
    run: &mut Vec<String>,
) {
    let size = picture.size;
    // A navigation drag (`navigate`) moves the 3D view, not the picture.
    let navigating = state.nav.is_some();
    // Zoom about the pointer with the wheel; pan with the middle
    // button, or the primary one outside Region mode.
    if response.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            let before = picture_rect(area, size, state);
            let old = before.width() / size[0].max(1) as f32;
            let new = (old * (scroll / 200.).exp()).clamp(*ZOOM_RANGE.start(), *ZOOM_RANGE.end());
            if let Some(p) = response.hover_pos() {
                // The picture point under the pointer stays there.
                let from_centre = p - before.center();
                state.pan += from_centre - from_centre * (new / old);
            }
            state.zoom = Some(new);
        }
        if ui.input(|i| i.key_pressed(egui::Key::F)) {
            state.zoom = None;
            state.pan = egui::Vec2::ZERO;
        }
    }
    if response.double_clicked() {
        state.zoom = None;
        state.pan = egui::Vec2::ZERO;
    }
    let pic = picture_rect(area, size, state);
    let to_fraction = |p: egui::Pos2| {
        egui::pos2(
            (p.x - pic.left()) / pic.width().max(1.),
            (p.y - pic.top()) / pic.height().max(1.),
        )
    };
    let region_drag = state.region_mode && view.decl.region.is_some();
    // A pick button held down: a click on the picture runs it there; Esc
    // lets it go.
    if state.pick.is_some() && response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            state.pick = None;
        }
    }
    if let Some(b) = state.pick.and_then(|i| view.decl.buttons.get(i))
        && response.clicked()
        && let Some(p) = response.interact_pointer_pos()
    {
        let f = to_fraction(p);
        if (0.0..=1.0).contains(&f.x) && (0.0..=1.0).contains(&f.y) {
            run.push(pick_line(&b.command, f, ui.input(|i| i.modifiers)));
        }
    } else if state.pick.is_none()
        && !region_drag
        && let Some(line) = click_line(view, info_doc(view).as_ref())
    {
        // The picture is a button (`click` in the info file).
        let on_picture = response
            .hover_pos()
            .is_some_and(|p| picture_rect(area, size, state).contains(p));
        if on_picture {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if response.clicked() && on_picture {
            run.push(line);
        }
    }
    if !navigating
        && (response.dragged_by(egui::PointerButton::Middle)
            || (!region_drag && response.dragged_by(egui::PointerButton::Primary)))
    {
        state.pan += response.drag_delta();
    }
    if region_drag && !navigating {
        if response.drag_started_by(egui::PointerButton::Primary) {
            state.drag_from = response.interact_pointer_pos().map(to_fraction);
        }
        if response.drag_stopped()
            && let (Some(a), Some(p)) = (state.drag_from.take(), response.interact_pointer_pos())
        {
            let r = egui::Rect::from_two_pos(a, to_fraction(p));
            if r.width() > 0.005 && r.height() > 0.005 {
                state.region = Some(r);
                if let Some(cmd) = &view.decl.region {
                    run.push(region_line(cmd, Some(r)));
                }
            }
        }
    }
    let painter = ui.painter_at(area);
    let to_screen = |f: egui::Pos2| {
        egui::pos2(
            pic.left() + f.x * pic.width(),
            pic.top() + f.y * pic.height(),
        )
    };
    painter.image(
        picture.tex.id(),
        egui::Rect::from_min_max(to_screen(picture.part.min), to_screen(picture.part.max)),
        WHOLE,
        egui::Color32::WHITE,
    );
    let outline = |r: egui::Rect| {
        painter.rect_stroke(
            egui::Rect::from_min_max(to_screen(r.min), to_screen(r.max)),
            0.,
            egui::Stroke::new(1.5_f32, theme::orange()),
            egui::StrokeKind::Middle,
        );
    };
    if let (Some(a), Some(p)) = (state.drag_from, response.interact_pointer_pos()) {
        outline(egui::Rect::from_two_pos(a, to_fraction(p)));
    } else if let Some(r) = state.region {
        outline(r);
    }
}
