//! The Channels panel's flat value text (spec v1.1 CHL-220..225): values
//! are plain left-aligned text on the row, with no box, spinner or slider.
//! A click on a selected row's value opens a text field (the reference's
//! click-pause-click, v1 CHL-51); Enter or leaving commits, Esc puts the
//! old value back (UIC-51). A click on an unselected row's value selects
//! the row first.
//!
//! - A locked channel keeps its value's colour; only its name greys
//!   (CHL-224) and the value can't be opened.
//! - A link-driven value is drawn in dark blue (CHL-225).
//! - Computed values (matrices) show their kind greyed (CHL-222).
use crate::anim::channel_row::kind;
use crate::*;
use operandi_core::animation::{self, ChannelKey};
use operandi_core::numeric::{Quantity, parse_quantity};

/// CHL-225: a link-driven value's text colour.
pub(crate) const DRIVEN_BLUE: Color32 = Color32::from_rgb(70, 110, 230);
/// Most decimals a plain number shows.
const DECIMALS: usize = 3;

/// What a click on a flat value did this frame.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Flat {
    /// Nothing.
    None,
    /// The row wasn't selected: select it.
    Select,
    /// The typed text, committed.
    Commit(String),
    /// Jason 2026-12-11 (approved departure from CHL-58): a press and
    /// drag on a number scrubs it. `dx` is this frame's sideways move in
    /// points, with Shift (x10) and Option/Ctrl (x0.1) already applied.
    /// `cancel`: Esc was pressed during the drag.
    Drag {
        dx: f64,
        started: bool,
        stopped: bool,
        cancel: bool,
    },
}

/// Points dragged per scrub step.
const WHOLE_POINTS_PER_STEP: f64 = 5.;
/// Shown-unit change per point dragged for each kind of number.
const DISTANCE_STEP: f64 = 0.01;
const ANGLE_STEP: f64 = 0.5;
const PERCENT_STEP: f64 = 0.5;
const SCALAR_STEP: f64 = 0.01;
/// Shift drags ten times coarser, Option/Ctrl ten times finer.
const COARSE: f64 = 10.;
const FINE: f64 = 0.1;

/// The stored-unit change per point dragged on `key`'s value, and whether
/// the value is a whole number (rounded while dragging).
pub(crate) fn drag_step(scene: &operandi_core::Scene, key: &ChannelKey) -> (f64, bool) {
    let k = kind(scene, key);
    let shown = match k.suffix {
        " m" => return (DISTANCE_STEP, false),
        _ if k.whole => 1. / WHOLE_POINTS_PER_STEP,
        "°" => ANGLE_STEP,
        " %" => PERCENT_STEP,
        _ => SCALAR_STEP,
    };
    (shown / k.scale, k.whole)
}

/// A number as the panel shows it, in the channel's shown units.
pub(crate) fn number_text(scene: &operandi_core::Scene, key: &ChannelKey) -> Option<String> {
    let v = animation::read(scene, key)?;
    let k = kind(scene, key);
    Some(match k.suffix {
        " m" => operandi_core::units::format_distance(v),
        _ if k.whole => format!("{}{}", (v * k.scale).round(), k.suffix),
        _ => format!("{}{}", trimmed(v * k.scale), k.suffix),
    })
}

/// `v` with at most [`DECIMALS`] decimals and no trailing zeros.
fn trimmed(v: f64) -> String {
    let s = format!("{v:.DECIMALS$}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// Typed text back to the stored value (radians, fractions, metres);
/// units and arithmetic read as in every number field (UIC-52).
pub(crate) fn parse_number(
    scene: &operandi_core::Scene,
    key: &ChannelKey,
    text: &str,
) -> Option<f64> {
    let k = kind(scene, key);
    let quantity = match k.suffix {
        " m" => Quantity::Distance,
        "°" => Quantity::Angle,
        " %" => Quantity::Percent,
        _ => Quantity::Scalar,
    };
    let shown = parse_quantity(text.trim(), quantity).ok()?;
    let v = if matches!(quantity, Quantity::Distance) {
        shown
    } else {
        shown / k.scale
    };
    v.is_finite().then_some(v)
}

impl Operandi {
    /// Draws `shown` flat in the cell `ui` covers; `editable` is `None`
    /// when the value can be opened, else why not. `selected`: the row is
    /// selected, so a click opens the field.
    pub(crate) fn flat_value(
        &mut self,
        ui: &mut Ui,
        id: Id,
        shown: &str,
        colour: Color32,
        editable: Option<&str>,
        (selected, draggable): (bool, bool),
    ) -> Flat {
        let rect = ui.max_rect();
        let open = id.with("open");
        if ui.data(|d| d.get_temp::<bool>(open)).unwrap_or(false) {
            return self.flat_field(ui, id, shown);
        }
        crate::tree_list::value_text(
            ui,
            id.with("text"),
            rect,
            shown,
            crate::typography::standard_font(),
            colour,
        );
        let sense = if draggable && editable.is_none() {
            Sense::click_and_drag()
        } else {
            Sense::click()
        };
        let hit = ui.interact(rect, id.with("hit"), sense);
        if hit.dragged() || hit.drag_started() || hit.drag_stopped() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
            let m = ui.input(|i| i.modifiers);
            let rate = if m.shift {
                COARSE
            } else if m.alt || m.ctrl {
                FINE
            } else {
                1.
            };
            return Flat::Drag {
                dx: f64::from(hit.drag_delta().x) * rate,
                started: hit.drag_started(),
                stopped: hit.drag_stopped(),
                cancel: ui.input(|i| i.key_pressed(Key::Escape)),
            };
        }
        let hit = match editable {
            Some(why) if selected => hit.on_hover_text(why),
            _ => hit,
        };
        if !hit.clicked() {
            return Flat::None;
        }
        if !selected {
            return Flat::Select;
        }
        if editable.is_none() {
            ui.data_mut(|d| {
                d.insert_temp(open, true);
                d.insert_temp(id, shown.to_string());
            });
            ui.memory_mut(|m| m.request_focus(id.with("field")));
        }
        Flat::None
    }

    /// The open text field of a flat value.
    fn flat_field(&mut self, ui: &mut Ui, id: Id, shown: &str) -> Flat {
        let mut text: String = ui.data_mut(|d| d.get_temp(id).unwrap_or_else(|| shown.to_string()));
        let r = ui.add(
            crate::controls::field_edit::singleline(&mut text)
                .id(id.with("field"))
                .desired_width(f32::INFINITY),
        );
        self.text_editors.insert(r.id);
        crate::numeric_tab::register(ui, &r, Some(&text));
        if r.changed() {
            ui.data_mut(|d| d.insert_temp(id, text.clone()));
        }
        if !r.lost_focus() {
            return Flat::None;
        }
        ui.data_mut(|d| {
            d.remove::<String>(id);
            d.remove::<bool>(id.with("open"));
        });
        if crate::numeric_tab::accepted(&r) && text != shown {
            Flat::Commit(text)
        } else {
            Flat::None
        }
    }
}
