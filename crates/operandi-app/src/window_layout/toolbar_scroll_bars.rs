//! Preferences > Defaults > UI > Tool Bar Scroll Bars (Jason, 2026-12-19;
//! `pref.value ui.toolbar_scroll_bars`). Off by default: the tool list
//! has no scroll bar (UIC-102 note, 2026-11-28) and scrolls with the
//! wheel, a drag or a flick (toolbox_flick.rs), with arrows at the ends.
//! On, the tool lists (the docked bar's and Collapsed's pop-out) also
//! show a thin scroll bar at their right edge that can be dragged. The
//! wheel, drag, flick and arrows keep working either way.
//!
//! The bar gets room of its own, kept whether or not the list overflows,
//! so it never covers a button (UIC-102: content never overlaps; GitHub
//! #31) and nothing shifts when it appears. Compact and the pop-out grow
//! by that room rather than squeeze their icon cell.
use eframe::egui::{
    self, Rect, Ui,
    scroll_area::{ScrollBarVisibility, ScrollSource},
};
use std::cell::Cell;

// One UI thread per app (and per test), like Slider Min/Max Labels.
thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
}

/// Mirrors `UiPreferences::toolbar_scroll_bars` (set by `apply`).
pub(crate) fn set_on(on: bool) {
    ON.with(|c| c.set(on));
}

/// Whether the preference is on.
pub(crate) fn on() -> bool {
    ON.with(Cell::get)
}

/// The bar's look: always showing while the list overflows (the
/// toolkit's own floating bar hides until the pointer is over the list,
/// which is what the people who want a bar don't want), thin (UIC-102),
/// and not widening under the pointer, since its room is fixed.
pub(crate) fn style() -> egui::style::ScrollStyle {
    use egui::style::ScrollStyle;
    ScrollStyle {
        floating: true,
        floating_allocated_width: 0.,
        floating_width: BAR_WIDTH,
        bar_width: BAR_WIDTH,
        dormant_background_opacity: 1.,
        dormant_handle_opacity: 1.,
        active_background_opacity: 1.,
        active_handle_opacity: 1.,
        interact_background_opacity: 1.,
        interact_handle_opacity: 1.,
        ..ScrollStyle::solid()
    }
}

/// The bar's width, points: the toolkit's solid bar, as Item Properties
/// shows.
const BAR_WIDTH: f32 = 6.;

/// The width the scroll bar takes at a tool list's right edge, its gaps
/// included: none with the preference off.
pub(crate) fn room() -> f32 {
    if !on() {
        return 0.;
    }
    let scroll = style();
    scroll.bar_inner_margin + scroll.bar_width + scroll.bar_outer_margin
}

/// A tool list's rect without the bar's strip: where the tools, their
/// drag and their scroll arrows go.
pub(crate) fn tools_rect(list: Rect) -> Rect {
    let mut tools = list;
    tools.max.x = (tools.max.x - room()).max(tools.min.x);
    tools
}

/// Sets a tool list's scroll area up for the preference, and `ui` (the
/// list's own child) for the bar's look. `sources` is what scrolls the
/// list without a bar (the docked list does its own drag, so only the
/// wheel); with the preference on the bar can be dragged too.
pub(crate) fn configure(
    ui: &mut Ui,
    area: egui::ScrollArea,
    sources: ScrollSource,
) -> egui::ScrollArea {
    if on() {
        ui.spacing_mut().scroll = style();
        area.scroll_bar_visibility(ScrollBarVisibility::VisibleWhenNeeded)
            .scroll_source(sources | ScrollSource::SCROLL_BAR)
    } else {
        area.scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
            .scroll_source(sources)
    }
}

/// Inside the scroll area: keep the tools clear of the bar.
pub(crate) fn leave_room(ui: &mut Ui) {
    let room = room();
    if room > 0. {
        ui.set_max_width((ui.available_width() - room).max(0.));
    }
}
