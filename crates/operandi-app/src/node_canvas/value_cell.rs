//! One value cell of an expanded node (NG-95): a field as wide as the
//! node's middle column with its value centred in it, drawn and edited at
//! the canvas's zoom. A number drags or opens for typing on a click (Enter
//! keeps, Esc puts it back), a switch is a checkbox, a choice drops its
//! list. A value the node can't edit is its text alone, greyed.
//!
//! The cell knows nothing of channels: the level hands it what to show
//! and turns the [`CellEdit`] into its own command.
use super::canvas::BoxFrame;
use crate::*;

/// Below this zoom a value is plain text and doesn't edit (the material
/// board's limit).
const MIN_ZOOM: f32 = 0.6;
/// A field's height in its row, its corners and its text, in page units.
const HEIGHT: f32 = 16.;
const CORNER: f32 = 3.;
const TEXT: f32 = 11.;
/// A field's text keeps this far from its sides.
const PAD: f32 = 3.;
/// A switch's box, in page units.
const SWITCH: f32 = 12.;
/// Shift drags ten times coarser, Option or Ctrl ten times finer, as in
/// the Channels list.
const COARSE: f64 = 10.;
const FINE: f64 = 0.1;

/// What a cell shows and how it edits.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum CellKind {
    Number,
    Text,
    Switch(bool),
    /// The choices and the current one.
    Choice(Vec<String>, usize),
    /// A file, by its whole path (empty for none): a click asks for
    /// another.
    File(String),
}

/// One cell on a box: its row's middle and its span across the box, in
/// page units from the box's top-left corner.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ValueCell {
    pub y: f32,
    pub span: [f32; 2],
    pub text: String,
    pub kind: CellKind,
    /// Why it can't be edited: its text shows greyed, this is its tooltip.
    pub locked: Option<String>,
}

/// What the user did to a cell this frame.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum CellEdit {
    /// A sideways drag: `dx` points this frame, Shift and Option applied.
    Drag {
        dx: f64,
        /// While Ctrl is held: the move with no modifier applied, which a
        /// percentage takes instead, to snap (PF-12).
        snap: Option<f64>,
        started: bool,
        stopped: bool,
        cancel: bool,
    },
    Typed(String),
    Switched(bool),
    Picked(usize),
    /// Ask for a file.
    Browse,
}

impl ValueCell {
    /// The cell's field on screen.
    pub(crate) fn rect(&self, f: &BoxFrame) -> Rect {
        let zoom = f.transform.zoom;
        let at = |x: f32, y: f32| f.rect.min + vec2(x, y) * zoom;
        Rect::from_min_max(
            at(self.span[0], self.y - HEIGHT / 2.),
            at(self.span[1], self.y + HEIGHT / 2.),
        )
    }

    /// Draws the cell on its box and answers what the user did to it.
    pub(crate) fn show(&self, ui: &mut Ui, f: &BoxFrame, id: Id) -> Option<CellEdit> {
        let zoom = f.transform.zoom;
        let rect = self.rect(f);
        let font = FontId::proportional(TEXT * zoom);
        let live = zoom >= MIN_ZOOM && f.panel.contains_rect(rect);
        if let Some(why) = &self.locked {
            self.write(f, rect, &font, theme::weak_text());
            if live {
                let hit = ui.interact(rect, id, Sense::hover());
                hit.on_hover_text(match &self.kind {
                    CellKind::File(path) if !path.is_empty() => format!("{path}\n{why}"),
                    _ => why.clone(),
                });
            }
            return None;
        }
        let ink = theme::field_ink();
        if !live {
            self.write(f, rect, &font, theme::text());
            return None;
        }
        if let CellKind::Switch(on) = self.kind {
            return self.switch(ui, f, (rect, id), on);
        }
        let open = id.with("open");
        if ui.data(|d| d.get_temp::<String>(open)).is_some() {
            return self.field(ui, rect, id, font);
        }
        let sense = match self.kind {
            CellKind::Number => Sense::click_and_drag(),
            _ => Sense::click(),
        };
        let hit = ui.interact(rect, id, sense);
        let look = ui.style().interact(&hit);
        f.painter
            .rect_filled(rect, CORNER * zoom, ui.visuals().extreme_bg_color);
        if hit.hovered() {
            f.painter
                .rect_stroke(rect, CORNER * zoom, look.bg_stroke, StrokeKind::Inside);
        }
        self.write(f, rect, &font, ink);
        if let CellKind::Choice(names, now) = &self.kind {
            return pick(&hit, names, *now);
        }
        if let CellKind::File(path) = &self.kind {
            let clicked = hit.clicked();
            hit.on_hover_text(match path.as_str() {
                "" => "Click to choose a picture".to_owned(),
                path => format!("{path}\nClick to choose another picture"),
            });
            return clicked.then_some(CellEdit::Browse);
        }
        // Esc ends egui's drag with the button still down: that stop has to
        // reach the level too, which puts the old value back.
        if hit.dragged_by(PointerButton::Primary) || hit.drag_stopped() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
            return Some(drag(ui, &hit));
        }
        if hit.clicked() {
            ui.data_mut(|d| d.insert_temp(open, self.text.clone()));
            ui.memory_mut(|m| m.request_focus(id.with("field")));
        }
        None
    }

    /// The value's text, centred and kept inside the field.
    fn write(&self, f: &BoxFrame, rect: Rect, font: &FontId, colour: Color32) {
        let inside = rect.shrink2(vec2(PAD * f.transform.zoom, 0.));
        let clip = inside.intersect(f.painter.clip_rect());
        if let CellKind::File(_) = self.kind {
            // A name too long keeps its start, which tells pictures apart.
            let mut job =
                egui::text::LayoutJob::simple_singleline(self.text.clone(), font.clone(), colour);
            job.wrap = egui::text::TextWrapping::truncate_at_width(inside.width());
            let galley = f.painter.layout_job(job);
            let at = Align2::CENTER_CENTER
                .anchor_size(rect.center(), galley.size())
                .min;
            f.painter.with_clip_rect(clip).galley(at, galley, colour);
            return;
        }
        f.painter.with_clip_rect(clip).text(
            rect.center(),
            Align2::CENTER_CENTER,
            &self.text,
            font.clone(),
            colour,
        );
    }

    fn switch(
        &self,
        ui: &mut Ui,
        f: &BoxFrame,
        (rect, id): (Rect, Id),
        on: bool,
    ) -> Option<CellEdit> {
        let zoom = f.transform.zoom;
        let hit = ui.interact(rect, id, Sense::click());
        let square = Rect::from_center_size(rect.center(), Vec2::splat(SWITCH * zoom));
        let look = ui.style().interact(&hit);
        f.painter.rect(
            square,
            CORNER * zoom,
            ui.visuals().extreme_bg_color,
            look.bg_stroke,
            StrokeKind::Inside,
        );
        if on {
            let at = |x: f32, y: f32| square.min + vec2(x, y) * square.width();
            f.painter.line(
                vec![at(0.22, 0.52), at(0.43, 0.74), at(0.8, 0.27)],
                Stroke::new(1.5 * zoom, theme::field_ink()),
            );
        }
        hit.clicked().then_some(CellEdit::Switched(!on))
    }

    /// The open field: Enter or leaving keeps the text, Esc drops it.
    fn field(&self, ui: &mut Ui, rect: Rect, id: Id, font: FontId) -> Option<CellEdit> {
        let open = id.with("open");
        let mut text: String = ui.data(|d| d.get_temp(open)).unwrap_or_default();
        let r = ui.put(
            rect,
            crate::controls::field_edit::singleline(&mut text)
                .id(id.with("field"))
                .font(font)
                .margin(Margin::ZERO)
                .horizontal_align(Align::Center)
                .vertical_align(Align::Center),
        );
        crate::numeric_tab::register(ui, &r, Some(&text));
        if !r.lost_focus() {
            ui.data_mut(|d| d.insert_temp(open, text));
            return None;
        }
        ui.data_mut(|d| d.remove::<String>(open));
        (crate::numeric_tab::accepted(&r) && text != self.text).then_some(CellEdit::Typed(text))
    }
}

/// This frame's part of a drag on a number.
fn drag(ui: &Ui, hit: &Response) -> CellEdit {
    let m = ui.input(|i| i.modifiers);
    let rate = if m.shift {
        COARSE
    } else if m.alt || m.ctrl {
        FINE
    } else {
        1.
    };
    CellEdit::Drag {
        dx: f64::from(hit.drag_delta().x) * rate,
        snap: m.ctrl.then(|| f64::from(hit.drag_delta().x)),
        started: hit.drag_started(),
        stopped: hit.drag_stopped(),
        cancel: ui.input(|i| i.key_pressed(Key::Escape)),
    }
}

/// The choice picked in the list under the cell.
fn pick(hit: &Response, names: &[String], now: usize) -> Option<CellEdit> {
    let list = egui::Popup::menu(hit).show(|ui| {
        let mut picked = None;
        for (i, name) in names.iter().enumerate() {
            if ui.selectable_label(i == now, name).clicked() {
                picked = Some(CellEdit::Picked(i));
                ui.close();
            }
        }
        picked
    });
    list.and_then(|r| r.inner)
}
