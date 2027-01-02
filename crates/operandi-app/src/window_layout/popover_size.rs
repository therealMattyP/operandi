//! Resizing the Dynamic Toolbox (Jason, 2026-12-24): a form popover's
//! bottom-right corner drags to resize it, as Mini Properties' does
//! (UIC-66). Each toolbox keeps its own size, here and across restarts,
//! in `popover-sizes.json`, and so does each Add browser (AB-10,
//! add_browser.rs). The other panel popovers keep their fixed sizes
//! (panel_popover.rs).
use crate::panel_popover::PopPanel;
use crate::prefs_file::PrefsFile;
use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The corner that drags.
const CORNER: f32 = 14.;
/// The smallest a form popover gets: a narrow column of icon buttons, with
/// room for its title strip and a few rows. The rest scrolls.
pub(crate) const MIN_SIZE: Vec2 = vec2(100., 140.);
/// A saved side longer than this is a damaged file, not a screen.
const MAX_SIDE: u32 = 20_000;

/// The sizes the user dragged, in points, by the popover's panel id.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct PopoverSizes(BTreeMap<String, [u32; 2]>);

impl PrefsFile for PopoverSizes {
    const INVALID: &'static str = "a popover size is out of range";
    fn valid(&self) -> bool {
        self.0.values().flatten().all(|side| *side <= MAX_SIDE)
    }
}

/// The corner drag in progress.
#[derive(Clone, Debug)]
pub(crate) struct Resizing {
    panel: PopPanel,
    /// Its size when the drag began; Esc goes back to it.
    from: Vec2,
}

/// `size` as the file keeps it.
fn whole_points(size: Vec2) -> [u32; 2] {
    let side = |s: f32| s.round().max(0.) as u32;
    [side(size.x), side(size.y)]
}

/// The corner of a popover drawn over `outer` that drags to resize it.
pub(crate) fn corner_grip(ui: &Ui, outer: Rect, id: Id) -> Response {
    let corner = Rect::from_min_max(outer.max - Vec2::splat(CORNER), outer.max);
    let grip = ui
        .interact(corner, id, Sense::drag())
        .on_hover_text("Drag to resize");
    if grip.hovered() || grip.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeNwSe);
    }
    let stroke = Stroke::new(1_f32, theme::weak_text());
    for k in 1..=3 {
        let d = 3. * k as f32;
        ui.painter().line_segment(
            [corner.max - vec2(d + 2., 2.), corner.max - vec2(2., d + 2.)],
            stroke,
        );
    }
    grip
}

/// An Add browser's name in the saved sizes: its title, so Add Item is one
/// size from the Items list and from its key.
fn add_browser_key(title: &str) -> String {
    format!("add-browser:{title}")
}

impl Operandi {
    /// The size the user dragged the Add browser titled `title` to, if
    /// they did.
    pub(crate) fn add_browser_size(&mut self, title: &str) -> Option<Vec2> {
        let [w, h] = *self.popover_sizes().0.get(&add_browser_key(title))?;
        Some(vec2(w as f32, h as f32))
    }

    /// Keeps that Add browser's size, also across restarts.
    pub(crate) fn keep_add_browser_size(&mut self, title: &str, size: Vec2) {
        self.popover_sizes()
            .0
            .insert(add_browser_key(title), whole_points(size));
        self.save_popover_sizes();
    }

    /// The dragged sizes, read from their file the first time.
    fn popover_sizes(&mut self) -> &mut PopoverSizes {
        let environment = &self.environment;
        self.panel_popovers
            .sizes
            .get_or_insert_with(|| PopoverSizes::load(&environment.paths().popover_sizes()))
    }

    /// The size `panel`'s popover draws at on `screen`: the one dragged
    /// for it, or its usual one.
    pub(crate) fn popover_size(&mut self, panel: &PopPanel, screen: Rect) -> Vec2 {
        let dragged = match panel {
            PopPanel::Form(_) => self.popover_sizes().0.get(&panel.id()).copied(),
            _ => None,
        };
        dragged
            .map_or(panel.size(), |[w, h]| {
                vec2(w as f32, h as f32).max(MIN_SIZE)
            })
            .min(screen.size() - vec2(16., 16.))
    }

    fn set_popover_size(&mut self, panel: &PopPanel, size: Vec2) {
        self.popover_sizes()
            .0
            .insert(panel.id(), whole_points(size));
    }

    /// The corner of `panel`'s popover, drawn over `outer`. Its top-left
    /// stays put while the corner drags, so it stops at the screen's edge.
    /// Esc during the drag puts the old size back (UIC-182).
    pub(crate) fn popover_corner(&mut self, ui: &Ui, outer: Rect, panel: &PopPanel) {
        let grip = corner_grip(ui, outer, Id::new(("popover-corner", panel.id())));
        if grip.drag_started() {
            self.panel_popovers.resizing = Some(Resizing {
                panel: panel.clone(),
                from: outer.size(),
            });
        }
        let Some(from) = self
            .panel_popovers
            .resizing
            .as_ref()
            .filter(|r| &r.panel == panel)
            .map(|r| r.from)
        else {
            return;
        };
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.panel_popovers.resizing = None;
            self.set_popover_size(panel, from);
            return;
        }
        if let Some(delta) = grip.total_drag_delta() {
            let room = ui.ctx().content_rect().max - outer.min;
            self.set_popover_size(panel, (from + delta).min(room).max(MIN_SIZE));
            ui.ctx().request_repaint();
        }
        if grip.drag_stopped() {
            self.panel_popovers.resizing = None;
            self.save_popover_sizes();
        }
    }

    fn save_popover_sizes(&mut self) {
        let path = self.environment.paths().popover_sizes();
        if let Err(error) = self.popover_sizes().save(&path) {
            self.status = format!("Resized; could not save the size: {error}");
        }
    }
}
