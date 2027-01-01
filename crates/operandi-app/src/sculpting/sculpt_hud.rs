//! The Sculpt HUD (BHD-01..19, UIC-336): a small panel at the bottom centre
//! of the active 3D view while a sculpt brush is on. MultiRes on or off,
//! Level Down and Up, a button per level, the brush's Offset Amount and
//! Interpolation Step as sliders, and an × that hides it for every brush.
//!
//! It keeps no state of its own. The buttons run the Sculpt tab's commands
//! (`multires_ui.rs`), and each slider is the brush's own Tool Properties
//! field: its value, limits and the reason it is greyed come from there, so
//! the two can't disagree.
//!
//! The value strip stands on top of it (`value_strip.rs`).
use crate::command_handlers::Commands;
use crate::controls::percent_snap;
use crate::sculpt_ui::SculptFields;
use crate::tool_form::{Bind, ToolFields};
use crate::unavailable::Gate;
use crate::*;
use operandi_core::command_runtime::CommandState;
use operandi_core::multires::{self, LevelChange};

/// Shows or hides the HUD (BHD-10).
pub(crate) const COMMAND: &str = "operandi.sculpt.hud";
/// The × says where it went.
const HIDDEN: &str = "Sculpt HUD hidden. Sculpt HUD in the Sculpt Tools tab brings it back";
/// Why the level buttons are greyed on a mesh without levels (BHD-08).
const NO_LEVELS: &str = "MultiRes is off. Click MultiRes first to give the mesh levels";

/// From the view's bottom edge to the HUD, points: the value strip's.
const BOTTOM_GAP: f32 = 14.;
/// The HUD's corners and the room inside its edge, points.
const RADIUS: f32 = 6.;
const MARGIN: egui::Margin = egui::Margin::symmetric(8, 6);
/// How much of the panel's fill is left, so the model shows through a
/// little and the text stays readable.
const FILL: f32 = 0.8;
/// Every control's height, and a level button's width, points.
const HEIGHT: f32 = 24.;
const LEVEL_WIDTH: f32 = 20.;
/// A slider's width, points.
const SLIDER_WIDTH: f32 = 128.;
/// The track line in a slider: its height and its room to the edges, points.
const BAR_HEIGHT: f32 = 3.;
const BAR_INSET: f32 = 4.;
/// The ×'s text size, points.
const CLOSE_SIZE: f32 = 16.;
/// Between the HUD and the view's sides; a narrow view wraps it.
const SIDE_GAP: f32 = 12.;
/// A view smaller than this has no room for it.
const MIN_VIEW: Vec2 = vec2(200., 160.);
/// The sliders' ends, percent (BHD-09). A higher value typed in Tool
/// Properties keeps its number, on a full track.
const SLIDER_MAX: f64 = 100.;
const OFFSET_MIN: f64 = 0.1;
/// Interpolation Step's own lowest value (`BrushSettings::validate`).
const STEP_MIN: f64 = 1.;

/// Where it is and what it asks.
#[derive(Default)]
pub(crate) struct SculptHud {
    /// The view it was last drawn in, and where.
    drawn: Option<(u32, Rect)>,
    /// The mesh whose sculpted detail the open question is about (BHD-04).
    off: Option<u64>,
    /// Where each control is, by name, for the tests to press.
    #[cfg(test)]
    pub(crate) parts: std::collections::BTreeMap<String, Rect>,
}

impl SculptHud {
    pub(crate) fn asks_off(&self) -> bool {
        self.off.is_some()
    }
    #[cfg(test)]
    fn note(&mut self, name: &str, part: &Response) {
        self.parts.insert(name.into(), part.rect);
    }
    #[cfg(not(test))]
    fn note(&mut self, _name: &str, _part: &Response) {}
}

/// The HUD's sliders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Slider {
    Offset,
    Step,
}

impl Slider {
    /// Its row in Tool Properties (`sculpt_ui.rs`).
    fn key(self) -> &'static str {
        match self {
            Self::Offset => "sculpt_offset_amount",
            Self::Step => "sculpt_step",
        }
    }
    fn title(self) -> &'static str {
        match self {
            Self::Offset => "Offset",
            Self::Step => "Step",
        }
    }
    fn min(self) -> f64 {
        match self {
            Self::Offset => OFFSET_MIN,
            Self::Step => STEP_MIN,
        }
    }
    /// The percentage `along` the track (0 to 1), to a tenth, on `snap`'s
    /// multiples when given.
    fn value_at(self, along: f32, snap: Option<f64>) -> f64 {
        let along = f64::from(along.clamp(0., 1.));
        let value = self.min() + along * (SLIDER_MAX - self.min());
        let step = snap.unwrap_or(0.1);
        percent_snap::snap(value, step).clamp(self.min(), SLIDER_MAX)
    }
    fn along(self, value: f64) -> f32 {
        ((value - self.min()) / (SLIDER_MAX - self.min())).clamp(0., 1.) as f32
    }
}

/// A slider as it stands now: what its Tool Properties row says.
pub(crate) struct Reading {
    /// Percent; `None` when the brush has no such row.
    pub(crate) value: Option<f64>,
    /// Why it is greyed.
    pub(crate) why: Option<String>,
    tooltip: String,
}

/// What the level buttons show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Levels {
    current: u8,
    top: u8,
}

/// The toolbox button is lit while the HUD is on.
pub(crate) fn hud_answer(r: &mut Commands) {
    r.answer(COMMAND, |a, _| CommandState::lit(a.sculpt.settings.hud))
        .unwrap_or_else(|e| panic!("{e}"));
}

/// The line that turns MultiRes on for `mesh`: two levels at once (BHD-15),
/// or one where a second would have too many polygons.
fn turn_on_line(mesh: &operandi_core::Mesh) -> &'static str {
    let first: usize = mesh.faces.iter().map(|f| f.vertices.len()).sum();
    if first * 4 > multires::MAX_POLYGONS {
        "operandi.multires.subdivide"
    } else {
        "operandi.multires.subdivide levels:2"
    }
}

/// A slider: the track is the button, filled up to the value, with its name
/// and number on it. Returns where along the track it is pressed.
fn track(ui: &mut Ui, slider: Slider, reading: &Reading, along: &mut Option<f32>) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(SLIDER_WIDTH, HEIGHT), Sense::click_and_drag());
    if response.is_pointer_button_down_on()
        && ui.input(|i| i.pointer.primary_down())
        && let Some(p) = response.interact_pointer_pos()
    {
        *along = Some((p.x - rect.left() - BAR_INSET) / (rect.width() - 2. * BAR_INSET));
    }
    let enabled = ui.is_enabled();
    let painter = ui.painter();
    painter.rect_filled(rect, 3., theme::field());
    // The track runs under the words, so neither hides the other.
    let bar = rect.shrink2(vec2(BAR_INSET, 0.));
    let bar = Rect::from_min_max(
        pos2(bar.left(), rect.bottom() - BAR_INSET - BAR_HEIGHT),
        pos2(bar.right(), rect.bottom() - BAR_INSET),
    );
    painter.rect_filled(bar, BAR_HEIGHT / 2., theme::control());
    if let Some(value) = reading.value.filter(|_| enabled) {
        // UIC-01 keeps the accent for what is on, so the fill is neutral.
        let fill = if response.hovered() || response.dragged() {
            theme::text()
        } else {
            theme::weak_text()
        };
        let filled = bar.with_max_x(bar.left() + bar.width() * slider.along(value));
        painter.rect_filled(filled, BAR_HEIGHT / 2., fill);
    }
    painter.rect_stroke(
        rect,
        3.,
        Stroke::new(1_f32, theme::border()),
        StrokeKind::Inside,
    );
    let ink = if enabled {
        theme::text()
    } else {
        theme::disabled_text()
    };
    let font = TextStyle::Body.resolve(ui.style());
    let inside = Rect::from_min_max(rect.min, pos2(rect.right(), bar.top()))
        .shrink2(vec2(BAR_INSET + 2., 0.));
    painter.text(
        inside.left_center(),
        Align2::LEFT_CENTER,
        slider.title(),
        font.clone(),
        ink,
    );
    if let Some(value) = reading.value {
        painter.text(
            inside.right_center(),
            Align2::RIGHT_CENTER,
            format!("{value:.1} %"),
            font,
            ink,
        );
    }
    response
}

impl Operandi {
    /// The view the HUD is in: the active one, if it is a 3D view with room.
    fn sculpt_hud_view(&self) -> Option<(u32, Rect)> {
        // Every sculpt brush and weight map brush shows it (BHD-17).
        if self.sculpt.brush.is_none()
            || !self.sculpt.settings.hud
            || self.playblasting()
            || self.advanced_widgets_hidden()
        {
            return None;
        }
        let view = self.active_view;
        let model = matches!(self.view_pane_of(view), operandi_layout::Pane::Viewport(_))
            && !self.is_uv_view(view);
        let rect = self.view_rects.get(&view).copied()?;
        (model && rect.width() >= MIN_VIEW.x && rect.height() >= MIN_VIEW.y).then_some((view, rect))
    }

    /// Once a frame, over the views. Returns where it was drawn, so presses
    /// on it stay off the brush (BHD-12).
    pub(crate) fn sculpt_hud_frame(&mut self, ctx: &Context) -> Option<Rect> {
        let Some((view, area)) = self.sculpt_hud_view() else {
            self.sculpt.hud.drawn = None;
            return None;
        };
        // A stroke that runs over it is the brush's.
        let free = self.navigation.is_none();
        let shown = egui::Area::new(Id::new("sculpt-hud"))
            .order(egui::Order::Foreground)
            .interactable(free)
            .constrain_to(area)
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(area.center_bottom() - vec2(0., BOTTOM_GAP))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(theme::popup_fill().gamma_multiply(FILL))
                    .stroke(Stroke::new(1_f32, theme::border()))
                    .corner_radius(RADIUS)
                    .inner_margin(MARGIN)
                    .show(ui, |ui| {
                        let sides = 2. * (SIDE_GAP + MARGIN.leftf());
                        ui.set_max_width(area.width() - sides);
                        ui.horizontal_wrapped(|ui| self.sculpt_hud_row(ui));
                    });
            });
        let rect = shown.response.rect;
        self.sculpt.hud.drawn = Some((view, rect));
        Some(rect)
    }

    /// Where the HUD was last drawn.
    pub(crate) fn sculpt_hud_rect(&self) -> Option<Rect> {
        self.sculpt.hud.drawn.map(|(_, rect)| rect)
    }

    /// The pointer when it rests on the HUD of the view being drawn: the
    /// wheel there still zooms that view, as on the value strip (MH-26).
    pub(crate) fn pointer_on_sculpt_hud(&self, ctx: &Context) -> Option<Pos2> {
        let (view, rect) = self.sculpt.hud.drawn?;
        ctx.pointer_hover_pos()
            .filter(|p| view == self.drawing_view && rect.contains(*p))
    }

    /// The HUD in the view being drawn, when it stands on `area`.
    pub(crate) fn sculpt_hud_over(&self, area: Rect) -> Option<Rect> {
        let (view, rect) = self.sculpt.hud.drawn?;
        (view == self.drawing_view && rect.intersects(area)).then_some(rect)
    }

    /// BHD-02's controls, left to right.
    fn sculpt_hud_row(&mut self, ui: &mut Ui) {
        let levels = self.hud_levels();
        self.hud_multires_button(ui, levels);
        ui.separator();
        self.hud_level_buttons(ui, levels);
        ui.separator();
        for slider in [Slider::Offset, Slider::Step] {
            self.hud_slider(ui, slider);
        }
        let close = Button::new(RichText::new("×").size(CLOSE_SIZE)).frame(false);
        let close = ui
            .add_sized(vec2(LEVEL_WIDTH, HEIGHT), close)
            .on_hover_text(format!(
                "Hide the Sculpt HUD · {COMMAND}\nIt stays hidden for every brush until you turn \
                 it on again with Sculpt HUD in the Sculpt Tools tab"
            ));
        self.sculpt.hud.note("close", &close);
        if close.clicked() {
            self.execute(&format!("{COMMAND} on:false"));
            self.status = HIDDEN.into();
        }
    }

    fn hud_levels(&self) -> Option<Levels> {
        let m = self.editor.scene.active()?.multires.as_deref()?;
        Some(Levels {
            current: m.current,
            top: m.top(),
        })
    }

    /// BHD-03: OFF, or the level and how many there are. A click turns it
    /// on with two levels (BHD-15), or off.
    fn hud_multires_button(&mut self, ui: &mut Ui, levels: Option<Levels>) {
        let (change, label, does) = match levels {
            None => (
                LevelChange::Add,
                "MultiRes OFF".to_owned(),
                "Click to subdivide the mesh into two levels, so you can sculpt big shapes low and \
                 details high",
            ),
            Some(l) => (
                LevelChange::Off,
                format!("MultiRes {}/{}", l.current, l.top),
                "The level you are at and the highest one. Click to turn it off: the mesh goes \
                 back to level 0, and detail sculpted on the other levels is lost",
            ),
        };
        let why = self.editor.multires_unavailable(change, None);
        let button = icons::steady_mode_bar_button(
            ui,
            icons::Icon::ConvertMultires,
            &label,
            &["MultiRes OFF", "MultiRes 6/6"],
        );
        let multires = ui
            .gated(why.as_deref(), theme::lit::button(button, levels.is_some()))
            .on_hover_text(format!("MultiRes\n{does}"));
        self.sculpt.hud.note("multires", &multires);
        if !multires.clicked() {
            return;
        }
        let Some(item) = self.editor.scene.active() else {
            return;
        };
        if levels.is_none() {
            let line = turn_on_line(&item.mesh);
            self.execute(line);
            return;
        }
        // BHD-14: only sculpted detail is worth a question.
        if multires::has_detail(item) {
            self.sculpt.hud.off = Some(item.id);
        } else {
            self.execute("operandi.multires.off");
        }
    }

    /// BHD-06, BHD-07: Level Down, Level Up (past the top it adds a level)
    /// and a button per level, 0 being the base (BHD-16).
    fn hud_level_buttons(&mut self, ui: &mut Ui, levels: Option<Levels>) {
        let why = |a: &Self, change| match levels {
            None => Some(NO_LEVELS.to_owned()),
            Some(_) => a.editor.multires_unavailable(change, None),
        };
        let mut line = None;
        let adds = levels.is_some_and(|l| l.current == l.top);
        let (up, up_line, up_tip) = if adds {
            (
                LevelChange::Add,
                "operandi.multires.subdivide".to_owned(),
                "Level Up · operandi.multires.subdivide\nAdds a level above this one, with four \
                 times the polygons",
            )
        } else {
            (
                LevelChange::Up,
                "operandi.multires.level step:up".to_owned(),
                "Level Up · operandi.multires.level step:up\nSteps to the next higher level",
            )
        };
        let down_line = "operandi.multires.level step:down".to_owned();
        let down_tip = "Level Down · operandi.multires.level step:down\nSteps to the next lower \
                        level. Detail sculpted above rides along";
        for (name, icon, change, run, tip) in [
            (
                "down",
                icons::Icon::LevelDown,
                LevelChange::Down,
                down_line,
                down_tip,
            ),
            ("up", icons::Icon::LevelUp, up, up_line, up_tip),
        ] {
            let why = why(self, change);
            let button = icons::mode_bar_button(ui, icon, "");
            let step = ui.gated(why.as_deref(), button).on_hover_text(tip);
            self.sculpt.hud.note(name, &step);
            if step.clicked() {
                line = Some(run);
            }
        }
        for level in 0..=levels.map_or(0, |l| l.top) {
            let on = levels.is_some_and(|l| l.current == level);
            let why = why(self, LevelChange::To(level));
            let run = format!("operandi.multires.level level:{level}");
            let button = Button::new(level.to_string()).min_size(vec2(LEVEL_WIDTH, HEIGHT));
            let base = if level == 0 { ", the base mesh" } else { "" };
            let number = ui
                .gated(why.as_deref(), theme::lit::button(button, on))
                .on_hover_text(format!("Level {level}{base} · {run}"));
            self.sculpt.hud.note(&level.to_string(), &number);
            if number.clicked() {
                line = Some(run);
            }
        }
        if let Some(line) = line {
            self.execute(&line);
        }
    }

    /// What `slider`'s row in Tool Properties says now (BHD-18).
    pub(crate) fn hud_reading(&self, slider: Slider) -> Reading {
        let none = || Reading {
            value: None,
            why: Some("This brush has no such setting".into()),
            tooltip: String::new(),
        };
        let Some(p) = SculptFields::params(self) else {
            return none();
        };
        let form = SculptFields::form(self, &p);
        let fields = form.fields();
        let Some(field) = fields.iter().find(|f| f.row.key == slider.key()) else {
            return none();
        };
        let Bind::Number { get, .. } = &field.bind else {
            return none();
        };
        Reading {
            value: Some(get(&p)),
            why: field.disabled_tip.clone(),
            tooltip: format!("{}\n{}", field.row.label, field.row.tooltip),
        }
    }

    /// BHD-09: a press on the track jumps there and a drag goes on from it,
    /// live. Ctrl and Shift land on fives and tens, as on any percentage.
    fn hud_slider(&mut self, ui: &mut Ui, slider: Slider) {
        let reading = self.hud_reading(slider);
        let mut along = None;
        let drawn = ui
            .gated(reading.why.as_deref(), |ui: &mut Ui| {
                track(ui, slider, &reading, &mut along)
            })
            .on_hover_text(&reading.tooltip);
        self.sculpt.hud.note(slider.title(), &drawn);
        if let Some(along) = along {
            let snap = ui.input(|i| percent_snap::step(i.modifiers.ctrl, i.modifiers.shift));
            self.set_hud_value(slider, slider.value_at(along, snap));
        }
    }

    /// Sets the brush's own setting, through its Tool Properties row.
    fn set_hud_value(&mut self, slider: Slider, percent: f64) {
        let Some(mut p) = SculptFields::params(self) else {
            return;
        };
        let form = SculptFields::form(self, &p);
        let fields = form.fields();
        let Some(Bind::Number { get, set }) = fields
            .iter()
            .find(|f| f.row.key == slider.key())
            .map(|f| &f.bind)
        else {
            return;
        };
        if get(&p) == percent {
            return;
        }
        let set = set(&mut p, percent).and_then(|()| SculptFields::publish(self, p));
        match set {
            // The panel's boxes show the new number, not a typed draft.
            Ok(()) => self.clear_fields(),
            Err(why) => self.status = why,
        }
    }

    /// BHD-04: turning MultiRes off loses sculpted detail, so it asks
    /// (UIC-97).
    pub(crate) fn multires_off_dialog(&mut self, ctx: &Context) {
        let Some(item) = self.sculpt.hud.off else {
            return;
        };
        let answer = self.show_confirm(
            ctx,
            "Turn Off MultiRes",
            "Turn MultiRes off? The mesh goes back to level 0, and the detail sculpted on the \
             other levels is lost. To keep the shape as it is now, cancel and use Apply \
             Multiresolution in the Sculpt Tools tab.",
            &[],
        );
        if answer == form::Outcome::Open {
            return;
        }
        // Close the question first: commands are refused while one is open.
        self.sculpt.hud.off = None;
        if answer == form::Outcome::Ok {
            self.execute(&format!("operandi.multires.off item:{item}"));
        }
        ctx.request_repaint();
    }
}
