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
//! same spot (by an egui input plugin), which picks the row exactly as a
//! click would, in the window that opened it.
//!
//! In a form that is itself a popup (New Map…, Edit Values), see `FormList`:
//! the toolkit keeps one popup open per window, so a list opening there
//! would close its own form.
use crate::*;
use egui::containers::menu::{MenuState, find_menu_root, is_in_menu};
use egui::{InnerResponse, Popup, WidgetText};

/// A press on a drop-down's button.
struct Armed {
    /// The popup the press opened.
    popup: Id,
    /// The hop needed to unclick its release.
    hop: f32,
    /// The release went by. The drop-down lets go of the press as it draws
    /// that frame; one that wasn't drawn never does, so the next frame does.
    released: bool,
}

/// Each native viewport has its own pointer coordinates and input frames.
#[derive(Default)]
struct WindowDrag {
    armed: Option<Armed>,
    /// Where a release over this window's list waits to be replayed.
    replay: Option<Pos2>,
}

#[derive(Default)]
struct DropdownInput {
    windows: std::collections::HashMap<ViewportId, WindowDrag>,
}

impl egui::Plugin for DropdownInput {
    fn debug_name(&self) -> &'static str {
        "dropdown-press-drag"
    }

    // #2252: eframe's app raw-input hook only runs for the main window
    // and deferred viewports. This hook also runs for immediate viewports
    // (Render, Preview, floating panels), before egui processes their input.
    fn input_hook(&mut self, input: &mut RawInput) {
        self.windows
            .retain(|id, _| input.viewports.contains_key(id));
        let Some(drag) = self.windows.get_mut(&input.viewport_id) else {
            return;
        };
        // The armed press spoils its own release and no other. A drop-down
        // that went away while pressed (its panel or form closed) would
        // otherwise spoil every click in the window from then on.
        let over = |a: &Armed| a.released || input.events.iter().any(is_primary_press);
        if drag.armed.as_ref().is_some_and(over) {
            drag.armed = None;
        }
        if let Some(armed) = &mut drag.armed {
            armed.released = unclick_release(&mut input.events, armed.hop);
        }
        if let Some(at) = drag.replay.take() {
            for pressed in [true, false] {
                input.events.push(Event::PointerButton {
                    pos: at,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: input.modifiers,
                });
            }
        }
    }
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

    pub(crate) fn close_behavior(self, behavior: egui::PopupCloseBehavior) -> Self {
        Self {
            inner: self.inner.close_behavior(behavior),
        }
    }

    /// Draws the drop-down; `menu_contents` draws its list while open.
    pub(crate) fn show_ui<R>(
        self,
        ui: &mut Ui,
        menu_contents: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<Option<R>> {
        let form = FormList::begin(ui);
        let shown = self.inner.show_ui(ui, |ui| {
            if form.is_some() {
                // A press on the form raises it, over its own list.
                ui.ctx().move_to_top(ui.layer_id());
            }
            menu_contents(ui)
        });
        press_drag(ui, &shown.response);
        if let Some(form) = form {
            form.end(ui.ctx(), list_id(&shown.response));
        }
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

/// The id of the list of the drop-down whose button is `button`.
fn list_id(button: &Response) -> Id {
    button.id.with("popup")
}

/// Tells the form (a popup) that `child`, drawn this frame, is its open
/// submenu, so a click in it isn't a click outside the form.
fn count_as_submenu(ctx: &Context, form: Id, child: Id) {
    MenuState::mark_shown(ctx, child);
    MenuState::from_id(ctx, form, |menu| menu.open_item = Some(child));
}

/// Keeps the form around `ui` open, if it is a popup, while clicks land in
/// `child`: another popover that one of the form's fields opened and drew
/// this frame (the colour picker).
pub(crate) fn keep_form_open(ui: &Ui, child: Id) {
    if is_in_menu(ui) {
        count_as_submenu(ui.ctx(), find_menu_root(ui).id, child);
    }
}

/// A drop-down in a form that is itself a popup (a menu that stays open
/// while you fill it in). The toolkit remembers one open popup per window:
/// its slot belongs to the form, and a list that took it closed the form
/// before the list was ever seen. So the form's open list is remembered
/// here, has the slot only while a drop-down draws, and the form gets the
/// slot back.
struct FormList {
    /// The popup holding the slot: the form, or the menu the form's submenu
    /// hangs from, and where it opened.
    root: (Id, Option<Pos2>),
    /// The form's own popup.
    form: Id,
}

impl FormList {
    /// Where the open list of `form` is remembered.
    fn key(form: Id) -> Id {
        form.with("form-drop-down-list")
    }

    /// Marks a list, which never counts as a form's root.
    fn list_mark(list: Id) -> Id {
        list.with("is-drop-down-list")
    }

    /// Gives the slot to the form's open list, if `ui` is in such a form.
    fn begin(ui: &Ui) -> Option<Self> {
        if !is_in_menu(ui) {
            return None;
        }
        let ctx = ui.ctx();
        let layers = ctx.memory(|m| m.areas().visible_layer_ids());
        let open = layers.into_iter().find(|l| Popup::is_id_open(ctx, l.id))?;
        let root = (open.id, Popup::position_of_id(ctx, open.id));
        if ctx.data(|d| d.get_temp::<bool>(Self::list_mark(root.0)).is_some()) {
            return None;
        }
        let form = find_menu_root(ui).id;
        if let Some(list) = ctx.data(|d| d.get_temp::<Id>(Self::key(form))) {
            // A form that went away with its list open comes back without.
            if MenuState::from_id(ctx, form, |menu| menu.open_item) == Some(list) {
                Popup::open_id(ctx, list);
            } else {
                ctx.data_mut(|d| d.remove::<Id>(Self::key(form)));
            }
        }
        Some(Self { root, form })
    }

    /// Remembers whether the drop-down that just drew left its `list` open,
    /// and gives the slot back.
    fn end(self, ctx: &Context, list: Id) {
        let key = Self::key(self.form);
        if Popup::is_id_open(ctx, list) {
            ctx.data_mut(|d| {
                d.insert_temp(key, list);
                d.insert_temp(Self::list_mark(list), true);
            });
            count_as_submenu(ctx, self.form, list);
        } else if ctx.data(|d| d.get_temp::<Id>(key)) == Some(list) {
            ctx.data_mut(|d| d.remove::<Id>(key));
        }
        let (root, at) = self.root;
        // Its replacement opens a popup only by drawing it.
        #[expect(deprecated)]
        ctx.memory_mut(|m| m.open_popup_at(root, at));
    }
}

/// The press-drag half of a drop-down whose button is `button`, run after
/// the toolkit drew it this frame.
fn press_drag(ui: &Ui, button: &Response) {
    let ctx = ui.ctx();
    let popup = list_id(button);
    let viewport = ctx.viewport_id();
    let plugin = ctx.plugin_or_default::<DropdownInput>();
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
        let hop = ctx.options(|o| o.input_options.max_click_dist) + 1.;
        plugin.lock().windows.entry(viewport).or_default().armed = Some(Armed {
            popup,
            hop,
            released: false,
        });
        ctx.request_repaint();
    }
    let armed = |d: &WindowDrag| d.armed.as_ref().is_some_and(|a| a.popup == popup);
    if !plugin.lock().windows.get(&viewport).is_some_and(armed) {
        return;
    }
    if !released {
        if !ui.input(|i| i.pointer.primary_down()) {
            // The press ended without us seeing its release.
            plugin.lock().windows.entry(viewport).or_default().armed = None;
        }
        return;
    }
    plugin.lock().windows.entry(viewport).or_default().armed = None;
    let Some(at) = at else { return };
    if button.rect.contains(at) {
        // A plain click, or slid off and back: the list stays open for a
        // second click (the input hook kept the release from toggling it).
        return;
    }
    let over_list = ctx
        .memory(|m| m.area_rect(popup))
        .is_some_and(|list| list.contains(at));
    if over_list {
        plugin.lock().windows.entry(viewport).or_default().replay = Some(at);
        ctx.request_repaint();
    } else {
        Popup::close_id(ctx, popup);
    }
}

/// Puts a hop away and back just before the primary release in `events`,
/// so the toolkit counts that press as moved too far for a click. Whether
/// there was one.
fn unclick_release(events: &mut Vec<egui::Event>, hop: f32) -> bool {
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
    let Some(index) = release else { return false };
    let egui::Event::PointerButton { pos, .. } = events[index] else {
        return false;
    };
    events.splice(
        index..index,
        [
            egui::Event::PointerMoved(pos + vec2(hop, 0.)),
            egui::Event::PointerMoved(pos),
        ],
    );
    true
}

fn is_primary_press(event: &egui::Event) -> bool {
    matches!(
        event,
        egui::Event::PointerButton {
            button: egui::PointerButton::Primary,
            pressed: true,
            ..
        }
    )
}
