//! A change of scale (Interface Scale, or the window moving to a display
//! with another system scale) makes egui forget the sizes it measured for
//! menus, popups and windows (tester report 2026-12-17: at 110% the Kits
//! menu drew "Octan" / "e").
//!
//! egui keeps each area's size from the last time it was shown and lays
//! the next opening out in that width. Measured at the old scale, the
//! width no longer fits the same words at the new one, so menu entries
//! wrapped. Wrapped text then fits the old width, so the area never grew
//! back. Forgetting the sizes makes every area measure itself again once.

use eframe::egui::{Context, Id};

/// Where the last frame's pixels per point are kept in `ctx`'s memory.
fn last_scale_id() -> Id {
    Id::new("operandi-last-pixels-per-point")
}

/// Call once per frame before anything is laid out. When the scale differs
/// from the last frame's, every area measures its size again. egui also
/// forgets where its own windows were (`Memory::reset_areas` keeps no
/// part of an area); the app's panels and floating panels place
/// themselves each frame, so only egui-placed windows go back to their
/// first place.
pub(crate) fn forget_area_sizes_on_scale_change(ctx: &Context) {
    let scale = ctx.pixels_per_point();
    let last = ctx.data_mut(|d| {
        let last = d.get_temp::<f32>(last_scale_id());
        d.insert_temp(last_scale_id(), scale);
        last
    });
    if last.is_some_and(|last| (last - scale).abs() > SCALE_EPSILON) {
        ctx.memory_mut(eframe::egui::Memory::reset_areas);
        ctx.request_repaint();
    }
}

/// Scales closer than this are the same (float noise from the zoom
/// multiplication, far below one Interface Scale step of 5%).
const SCALE_EPSILON: f32 = 1e-4;

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{
        Event, MenuBar, PointerButton, Pos2, RawInput, Rect, Shape, TopBottomPanel, ViewportId,
        pos2, vec2,
    };
    use std::cell::Cell;

    /// A window with a menu bar whose Kits menu holds an Octane submenu
    /// (the tester's screenshot), at the system scale `native`.
    struct Bar {
        ctx: Context,
        native: f32,
        kits: Cell<Rect>,
        octane: Cell<Rect>,
    }

    impl Bar {
        fn new(native: f32, zoom: f32) -> Self {
            let ctx = Context::default();
            ctx.set_zoom_factor(zoom);
            let nothing = Cell::new(Rect::NOTHING);
            Self {
                ctx,
                native,
                kits: nothing.clone(),
                octane: nothing,
            }
        }

        /// One frame with `events`; the texts that wrapped onto two rows.
        fn frame(&self, events: Vec<Event>) -> Vec<String> {
            let mut raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 700.))),
                events,
                ..Default::default()
            };
            raw.viewports
                .entry(ViewportId::ROOT)
                .or_default()
                .native_pixels_per_point = Some(self.native);
            let out = self.ctx.run(raw, |ctx| {
                forget_area_sizes_on_scale_change(ctx);
                TopBottomPanel::top("bar").show(ctx, |ui| {
                    MenuBar::new().ui(ui, |ui| {
                        let kits = ui.menu_button("Kits", |ui| {
                            let octane = ui.menu_button("Octane", |ui| {
                                let _ = ui.button("Quit Octane (Without Window)");
                            });
                            self.octane.set(octane.response.rect);
                        });
                        self.kits.set(kits.response.rect);
                    });
                });
            });
            out.shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.rows.len() > 1 => Some(t.galley.text().to_owned()),
                    _ => None,
                })
                .collect()
        }

        fn click(&self, at: Pos2) {
            for pressed in [true, false] {
                self.frame(vec![
                    Event::PointerMoved(at),
                    Event::PointerButton {
                        pos: at,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ]);
            }
        }

        /// Opens Kits > Octane; what wrapped once it settled.
        fn open(&self) -> Vec<String> {
            self.frame(vec![]);
            self.frame(vec![]);
            self.click(self.kits.get().center());
            let mut wrapped = vec![];
            for _ in 0..6 {
                wrapped = self.frame(vec![Event::PointerMoved(self.octane.get().center())]);
            }
            wrapped
        }
    }

    /// Opens the menus at Interface Scale `from`, closes them, changes it
    /// to `to` and opens them again; what wrapped the second time.
    fn reopen_after_scale_change(native: f32, from: f32, to: f32) -> Vec<String> {
        let bar = Bar::new(native, from);
        assert!(bar.open().is_empty(), "wraps before the change");
        bar.click(pos2(900., 650.));
        bar.ctx.set_zoom_factor(to);
        bar.open()
    }

    /// The tester's report: after an Interface Scale change no menu entry
    /// wraps, in the menu or its submenu, on displays at 100-200%.
    #[test]
    fn menus_measure_again_after_a_scale_change() {
        for native in [1., 1.25, 1.5, 2.] {
            for (from, to) in [(1., 1.1), (1.05, 1.155), (1., 1.25), (1.1, 1.5), (1.5, 1.3)] {
                let wrapped = reopen_after_scale_change(native, from, to);
                assert!(
                    wrapped.is_empty(),
                    "system {native}, {from} -> {to}: {wrapped:?}"
                );
            }
        }
    }
}
