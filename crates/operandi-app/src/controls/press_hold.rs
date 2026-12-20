//! UIC-25 press-and-hold for pop-up buttons: held long enough, a button
//! opens its list instead of running (the tool bar's pop-up and stacked
//! buttons, the mode bar's Center / Pivot and tag-mode buttons, the top
//! bar's zone toggles).
//!
//! Press-drag pick (Jason, 2026-12-19): the press that opened a list by
//! holding can keep going: slide onto an option and let go to pick it, in
//! one gesture. Letting go anywhere else picks nothing. A press that moves
//! before the list opens is a drag (scrolling the tool list), never a
//! hold, so the two gestures take turns instead of fighting.
use crate::*;

/// UIC-25 press-and-hold: the toolkit's longest click (egui's default
/// `max_click_duration`), as the Materials button holds, so the release
/// that follows is never a click.
const HOLD_SECS: f64 = 0.8;

/// Where the "a hold opened a list and its press is still going" flag
/// lives. Only one press runs at a time, so one flag serves every button.
fn armed_id() -> Id {
    Id::new("uic25-press-drag-pick")
}

/// UIC-25: true once `button` has been pressed and held long enough to
/// open the list; keeps the frames coming until then.
pub(crate) fn hold_opens(ui: &Ui, button: &Response) -> bool {
    hold_reached(ui, button, HOLD_SECS)
}

/// True once `button` has been pressed and held still for `secs`; keeps
/// the frames coming until then. A press that has moved further than a
/// click may (a drag, such as scrolling the tool list under it) never
/// counts as a hold. Reaching the hold arms the press-drag pick.
pub(crate) fn hold_reached(ui: &Ui, button: &Response, secs: f64) -> bool {
    let slop = ui.ctx().options(|o| o.input_options.max_click_dist);
    let (pressed_for, still) = ui.input(|i| {
        (
            i.pointer.press_start_time().map(|t| i.time - t),
            i.pointer
                .total_drag_delta()
                .is_none_or(|moved| moved.length() <= slop),
        )
    });
    let holding = button.is_pointer_button_down_on() && button.contains_pointer() && still;
    let held = holding && pressed_for.is_some_and(|t| t > secs);
    if holding && !held {
        let left = secs - pressed_for.unwrap_or(0.) + 0.01;
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(left.max(0.01)));
    }
    if held {
        ui.ctx().data_mut(|d| d.insert_temp(armed_id(), true));
    }
    held
}

/// True while the press that opened a list by holding is still down (and
/// on the frame it lets go). The tool list doesn't scroll meanwhile, and
/// lists stay open while the pointer slides over to them.
pub(crate) fn armed(ctx: &Context) -> bool {
    let (down, released) = ctx.input(|i| (i.pointer.any_down(), i.pointer.any_released()));
    let armed = ctx
        .data(|d| d.get_temp::<bool>(armed_id()))
        .unwrap_or(false);
    if armed && !down && !released {
        ctx.data_mut(|d| d.remove::<bool>(armed_id()));
        return false;
    }
    armed
}

/// Adds one option row with `add` and returns it, plus whether the
/// armed press let go on it this frame (a pick, as a click on it would
/// be). While the press slides over an available row, the row lights as
/// a hover would (the toolkit gives hover to the pressed widget only).
pub(crate) fn slide_row(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> Response) -> (Response, bool) {
    let under = ui.painter().add(Shape::Noop);
    let row = add(ui);
    let over = row.enabled()
        && armed(ui.ctx())
        && ui
            .input(|i| i.pointer.latest_pos())
            .is_some_and(|p| row.rect.contains(p));
    if over {
        let look = ui.visuals().widgets.hovered;
        ui.painter().set(
            under,
            Shape::rect_filled(row.rect, look.corner_radius, look.weak_bg_fill),
        );
    }
    let picked = over && ui.input(|i| i.pointer.primary_released());
    (row, picked)
}
