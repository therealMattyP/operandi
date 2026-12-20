//! Drop-down lists (combo boxes) with press-drag pick (UIC-25, Jason
//! 2026-12-19): pressing a drop-down opens its list at once; slide onto an
//! entry and let go to pick it, in one gesture, as native drop-downs and
//! our in-window menu bar do. A plain click still opens the list for a
//! second click, and letting go off the list closes it, picking nothing.
//!
//! `ComboBox` wraps the toolkit's own, with the same builder calls, so
//! every drop-down in the app gets this by using this type instead.
//!
//! How the pick works: the toolkit only clicks a row that was pressed and
//! released on it, and the rows are each drop-down's own code. So the
//! release over the list is replayed on the next frame as a click at the
//! same spot (`take_input`, called from the app's raw-input hook), which
//! picks the row exactly as a click would.
use crate::*;
use egui::{InnerResponse, Popup, WidgetText};

/// The drop-down whose list the current press opened (its popup id).
fn armed_id() -> Id {
    Id::new("dropdown-press-drag-armed")
}

/// Where a release over an open list waits to be replayed as a click.
fn replay_id() -> Id {
    Id::new("dropdown-press-drag-replay")
}

/// A drop-down list: the toolkit's combo box plus press-drag pick.
#[must_use = "call `show_ui` to draw it"]
pub(crate) struct ComboBox {
    inner: egui::ComboBox,
}

impl ComboBox {
    pub(crate) fn from_id_salt(id_salt: impl std::hash::Hash) -> Self {
        Self {
            inner: egui::ComboBox::from_id_salt(id_salt),
        }
    }

    pub(crate) fn from_label(label: impl Into<WidgetText>) -> Self {
        Self {
            inner: egui::ComboBox::from_label(label),
        }
    }

    pub(crate) fn width(self, width: f32) -> Self {
        Self {
            inner: self.inner.width(width),
        }
    }

    pub(crate) fn height(self, height: f32) -> Self {
        Self {
            inner: self.inner.height(height),
        }
    }

    pub(crate) fn selected_text(self, text: impl Into<WidgetText>) -> Self {
        Self {
            inner: self.inner.selected_text(text),
        }
    }

    pub(crate) fn truncate(self) -> Self {
        Self {
            inner: self.inner.truncate(),
        }
    }

    /// Draws the drop-down; `menu_contents` draws its list while open.
    pub(crate) fn show_ui<R>(
        self,
        ui: &mut Ui,
        menu_contents: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<Option<R>> {
        let shown = self.inner.show_ui(ui, menu_contents);
        press_drag(ui, &shown.response);
        shown
    }

    /// A drop-down of `len` entries named by `get`, picking into `selected`.
    pub(crate) fn show_index<Text: Into<WidgetText>>(
        self,
        ui: &mut Ui,
        selected: &mut usize,
        len: usize,
        get: impl Fn(usize) -> Text,
    ) -> Response {
        let shown = self.show_ui(ui, |ui| {
            let mut changed = false;
            for i in 0..len {
                if ui.selectable_label(i == *selected, get(i)).clicked() {
                    *selected = i;
                    changed = true;
                }
            }
            changed
        });
        let mut response = shown.response;
        if shown.inner == Some(true) {
            response.mark_changed();
        }
        response
    }
}

/// The press-drag half of a drop-down whose button is `button`, run after
/// the toolkit drew it this frame.
fn press_drag(ui: &Ui, button: &Response) {
    let ctx = ui.ctx();
    let popup = button.id.with("popup");
    let (pressed, released, at) = ui.input(|i| {
        (
            i.pointer.primary_pressed(),
            i.pointer.primary_released(),
            i.pointer.latest_pos(),
        )
    });
    // A press opens the list at once (the toolkit waits for the release).
    // A press and release in one frame is a plain click, left to the
    // toolkit.
    if pressed && !released && button.is_pointer_button_down_on() && !Popup::is_id_open(ctx, popup)
    {
        Popup::open_id(ctx, popup);
        ctx.data_mut(|d| d.insert_temp(armed_id(), popup));
        ctx.request_repaint();
    }
    if ctx.data(|d| d.get_temp::<Id>(armed_id())) != Some(popup) {
        return;
    }
    if !released {
        if !ui.input(|i| i.pointer.primary_down()) {
            // The press ended without us seeing its release.
            ctx.data_mut(|d| d.remove::<Id>(armed_id()));
        }
        return;
    }
    ctx.data_mut(|d| d.remove::<Id>(armed_id()));
    let Some(at) = at else { return };
    if button.rect.contains(at) {
        // A plain click, or slid off and back: the list stays open for a
        // second click (`take_input` kept the release from toggling it).
        return;
    }
    let over_list = ctx
        .memory(|m| m.area_rect(popup))
        .is_some_and(|list| list.contains(at));
    if over_list {
        ctx.data_mut(|d| d.insert_temp(replay_id(), at));
        ctx.request_repaint();
    } else {
        Popup::close_id(ctx, popup);
    }
}

/// Raw-input hook step. While a press that opened a list is down, its
/// release must not count as a click on the drop-down (the toolkit would
/// toggle the list shut again): a hop away and back, just past click
/// distance, ahead of the release tells it this press was a drag. And a
/// release over an open list is replayed here as a click, so the row
/// under it is picked as a click would pick it.
pub(crate) fn take_input(ctx: &Context, input: &mut egui::RawInput) {
    if ctx.data(|d| d.get_temp::<Id>(armed_id())).is_some() {
        unclick_release(ctx, &mut input.events);
    }
    let Some(at) = ctx.data_mut(|d| d.remove_temp::<Pos2>(replay_id())) else {
        return;
    };
    for pressed in [true, false] {
        input.events.push(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: input.modifiers,
        });
    }
}

/// Puts a hop away and back just before the primary release in `events`,
/// so the toolkit counts that press as moved too far for a click.
fn unclick_release(ctx: &Context, events: &mut Vec<egui::Event>) {
    let release = events.iter().position(|e| {
        matches!(
            e,
            egui::Event::PointerButton {
                button: egui::PointerButton::Primary,
                pressed: false,
                ..
            }
        )
    });
    let Some(index) = release else { return };
    let egui::Event::PointerButton { pos, .. } = events[index] else {
        return;
    };
    let hop = ctx.options(|o| o.input_options.max_click_dist) + 1.;
    events.splice(
        index..index,
        [
            egui::Event::PointerMoved(pos + vec2(hop, 0.)),
            egui::Event::PointerMoved(pos),
        ],
    );
}
