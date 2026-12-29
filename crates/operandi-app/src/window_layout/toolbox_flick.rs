//! Drag and flick scrolling for the tool list (Jason, 2026-11-28 and
//! 2026-12-15). The list has no scroll bar (UIC-102 note): the wheel, or
//! dragging the tools up and down, scrolls it. A drag moves the list 1:1
//! with the pointer. Letting go while still moving fast ("a flick") keeps
//! the list coasting the same way, slowing down smoothly, so the end of a
//! long tab is one gesture away. It stops at either end, and a press, the
//! wheel or a scroll arrow stops it at once; that press doesn't run a
//! tool. A slow drag stops where it lets go, as before.
//!
//! The toolkit's own drag scrolling also coasts, but its coast can't be
//! tuned, keeps running (and repainting) after it hits an end, and a press
//! doesn't catch it; so the tool list turns the toolkit's drag off and
//! does the drag here.
use crate::*;

/// Release speed (points per second) a drag needs to coast. Below it the
/// list stops where the pointer let go, so a careful drag still lands
/// exactly. Tuned by hand: a deliberate drag lets go well under this.
const FLICK_MIN_SPEED: f32 = 300.;
/// The coast's time constant (seconds): its speed falls to about a third
/// every this long, and it travels release speed x this in all. Half a
/// second is the familiar feel of touch-screen lists.
const COAST_SECONDS: f32 = 0.5;
/// The fastest a coast starts (points per second), so one wild flick
/// doesn't fly through a very long list in a blink.
const MAX_FLICK_SPEED: f32 = 8000.;
/// Below this speed (points per second) the coast is over.
const STOP_SPEED: f32 = 15.;

/// A coast in progress: where and when it started and how fast. The
/// position is worked out from the time since the release, so a slow or
/// skipped frame doesn't change how far it goes.
#[derive(Clone, Copy, Debug)]
struct Coast {
    from: f32,
    at: f64,
    speed: f32,
}

/// What the list remembers between frames.
#[derive(Clone, Copy, Debug, Default)]
struct FlickState {
    /// The list's offset and how far it can scroll, as last drawn.
    offset: f32,
    end: f32,
    coast: Option<Coast>,
}

/// Where the scroll offset is `t` seconds into a coast (exponential slow
/// down), and the speed left then.
fn coast_at(coast: Coast, t: f32) -> (f32, f32) {
    let fade = (-t / COAST_SECONDS).exp();
    let travelled = coast.speed * COAST_SECONDS * (1. - fade);
    (coast.from + travelled, coast.speed * fade)
}

/// The speed a release starts coasting with, if any. `pointer_speed` is
/// the pointer's vertical speed on screen (down is positive); the list's
/// offset runs the other way.
fn flick_speed(pointer_speed: f32) -> Option<f32> {
    (pointer_speed.abs() >= FLICK_MIN_SPEED)
        .then(|| (-pointer_speed).clamp(-MAX_FLICK_SPEED, MAX_FLICK_SPEED))
}

/// Call before drawing the list's scroll area, with the list's rect and
/// the area's id. Returns the offset the area must show this frame, if
/// the drag or a coast moved it (None leaves the wheel to the area).
/// `jump` is a scroll arrow's offset, which ends any coast.
pub(crate) fn before(ui: &Ui, list: Rect, id: Id, jump: Option<f32>) -> Option<f32> {
    let key = id.with("flick");
    let mut state: FlickState = ui.data(|d| d.get_temp(key)).unwrap_or_default();
    // Registered before the tools, so a press on a tool button still
    // clicks it; only a drag past the click slop lands here.
    let drag = ui.interact(list, id.with("drag"), Sense::drag());
    let (now, wheel, pressed, pointer_speed, delta) = ui.input(|i| {
        (
            i.time,
            i.smooth_scroll_delta.y != 0.,
            i.pointer.any_pressed(),
            i.pointer.velocity().y,
            i.pointer.delta().y,
        )
    });
    // A press that opened a pop-up button's list by holding is sliding to
    // an option (press-drag pick, UIC-25): the list stays put, no coast.
    let picking = crate::controls::press_hold::armed(ui.ctx());
    let mut moved = None;
    if let Some(to) = jump {
        state.coast = None;
        moved = Some(to);
    } else if picking {
        state.coast = None;
    } else if drag.dragged() {
        state.coast = None;
        moved = Some(state.offset - delta);
    } else if drag.drag_stopped() {
        state.coast = flick_speed(pointer_speed).map(|speed| Coast {
            from: state.offset,
            at: now,
            speed,
        });
    } else if state.coast.is_some() && ((pressed && drag.hovered()) || (wheel && drag.hovered())) {
        // Catch: a press or the wheel over the list stops the coast where
        // it is, so the tool under the pointer stays under it.
        state.coast = None;
    }
    if let Some(coast) = state.coast {
        let (at, speed) = coast_at(coast, (now - coast.at) as f32);
        let clamped = at.clamp(0., state.end);
        // Over at an end or once it has slowed right down.
        if clamped != at || speed.abs() < STOP_SPEED {
            state.coast = None;
        } else {
            ui.ctx().request_repaint();
        }
        moved = Some(clamped);
    }
    ui.data_mut(|d| d.insert_temp(key, state));
    moved.map(|to| to.clamp(0., state.end.max(0.)))
}

/// Call after drawing the list's scroll area: remembers where it ended up
/// (the wheel may have moved it) and how far it can scroll.
///
/// While the list coasts it also lays a click catcher over the tools, so a
/// press that stops a coast doesn't also run whatever tool happened to be
/// passing under the pointer (the toolkit picks a click's target at the
/// press, from the frame before, so the catcher has to be there already).
pub(crate) fn after<R>(ui: &Ui, id: Id, scrolled: &egui::scroll_area::ScrollAreaOutput<R>) {
    let key = id.with("flick");
    let end = (scrolled.content_size.y - scrolled.inner_rect.height()).max(0.);
    let coasting = ui.data_mut(|d| {
        let state: &mut FlickState = d.get_temp_mut_or_default(key);
        state.offset = scrolled.state.offset.y;
        state.end = end;
        state.coast.is_some()
    });
    if coasting {
        ui.interact(scrolled.inner_rect, id.with("catch"), Sense::click());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_release_does_not_coast_and_a_fast_one_does() {
        assert_eq!(flick_speed(FLICK_MIN_SPEED - 1.), None);
        assert_eq!(flick_speed(-1000.), Some(1000.), "drag up scrolls down");
        assert_eq!(flick_speed(1.0e6), Some(-MAX_FLICK_SPEED));
    }

    #[test]
    fn a_coast_slows_down_and_travels_speed_times_its_time_constant() {
        let coast = Coast {
            from: 100.,
            at: 0.,
            speed: 1000.,
        };
        let (early, fast) = coast_at(coast, 0.1);
        let (late, slow) = coast_at(coast, 1.0);
        assert!(early > 100. && late > early);
        assert!(slow < fast);
        let (all, _) = coast_at(coast, 60.);
        assert!((all - (100. + 1000. * COAST_SECONDS)).abs() < 0.01);
    }
}
