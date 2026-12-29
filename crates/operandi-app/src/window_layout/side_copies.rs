//! Extra floating copies of the side panels (Toolbox, Items, Properties),
//! opened from Layout ▸ Windows/Palettes while the panel is docked
//! (Jason, 2026-12-12, #1191: picking a panel from that menu opens a new
//! floating instance even if the panel is already docked or in a tab).
//! The docked panel stays where it is. A side panel that is already
//! floating (moved out by its Float entry) is still just toggled
//! (palettes.rs). Copies are not saved with the palettes.
use super::floating::{OsWindow, Panel};
use super::palettes::Content;
use crate::*;

/// What a copy's window draws, shared with the real floating panel.
fn draw_panel(app: &mut Operandi, ui: &mut Ui, panel: Panel) {
    let area = ui.available_rect_before_wrap();
    match panel {
        Panel::Toolbox => app.toolbox_full(ui),
        Panel::Items => app.items_section(ui, area),
        Panel::Properties => app.properties_section(ui, area),
    }
}

impl Operandi {
    /// The side panel palette `hash` is, when the menu should open a copy
    /// of it: its panel is docked (not floating, not in a floating group).
    fn side_copy_panel(&self, hash: &str) -> Option<Panel> {
        match self.palettes.find(hash)?.content {
            Content::Side(panel)
                if !self.is_floating(panel) && self.views.window_of(panel.pane()).is_none() =>
            {
                Some(panel)
            }
            _ => None,
        }
    }

    /// Whether the menu opens a copy for this palette now (or closes one).
    pub(crate) fn side_copy_applies(&self, hash: &str) -> bool {
        self.palettes.copies.contains(hash) || self.side_copy_panel(hash).is_some()
    }

    /// Open or close the copy.
    pub(crate) fn set_side_copy(&mut self, hash: &str, open: bool) {
        let Some(p) = self.palettes.find(hash).cloned() else {
            return;
        };
        if open {
            self.palettes.hidden = false;
            self.palettes.copies.insert(hash.to_owned());
            self.palettes.focus = Some(hash.to_owned());
        } else {
            self.palettes.copies.remove(hash);
        }
        self.status = format!("{} {}", p.name, if open { "opened" } else { "closed" });
    }

    /// Whether the palette's entry is ticked: open as a palette or as a copy.
    pub(crate) fn palette_shown(&self, hash: &str) -> bool {
        self.palette_open(hash) || self.palettes.copies.contains(hash)
    }

    /// Each frame: the copies' windows.
    pub(crate) fn side_copy_windows(&mut self, ctx: &Context) {
        if self.palettes.hidden || self.palettes.copies.is_empty() {
            return;
        }
        let copies: Vec<(Panel, String)> = self
            .palettes
            .copies
            .iter()
            .filter_map(|h| match self.palettes.find(h)?.content {
                Content::Side(panel) => Some((panel, h.clone())),
                _ => None,
            })
            .collect();
        for (panel, hash) in copies {
            // The panel itself floated meanwhile (its Float entry): the
            // copy has nothing left to be a copy of.
            if self.is_floating(panel) {
                self.palettes.copies.remove(&hash);
                continue;
            }
            let place = self.palettes.place(&hash);
            let spec = OsWindow {
                id: egui::ViewportId::from_hash_of(("operandi-panel-copy", panel)),
                title: format!("{} — {}", panel.label(), self.environment.title()),
                size: place.size,
                position: place.position,
                min_size: [200., 160.],
            };
            let shown = self.os_window(ctx, spec, |app, ctx| {
                CentralPanel::default()
                    .frame(
                        Frame::side_top_panel(&ctx.style())
                            .fill(if panel == Panel::Toolbox {
                                theme::chrome::background()
                            } else {
                                ctx.style().visuals.panel_fill
                            })
                            .inner_margin(4.),
                    )
                    .show(ctx, |ui| {
                        ui.push_id(("side-copy", panel), |ui| {
                            ui.label(panel.label());
                            draw_panel(app, ui, panel);
                        });
                    });
            });
            let mut place = place;
            if let Some(size) = shown.size.filter(|s| s.iter().all(|v| *v >= 100.)) {
                place.size = size;
            }
            if let Some(at) = shown.position {
                place.position = Some(at);
            }
            self.palettes.places.insert(hash.clone(), place);
            if !shown.open {
                self.palettes.copies.remove(&hash);
            }
        }
    }
}
