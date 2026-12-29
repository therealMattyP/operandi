//! 3D view header: the Transparency button, its list, and the view toggles.
use super::*;

impl Operandi {
    /// The Transparency pop-up button (HT-1; XR-1's three buttons in one,
    /// Jason's call). Its glyph is the active meshes' mode, lit when that
    /// isn't Normal (UIC-01/23), with a corner triangle for its list
    /// (UIC-25). A quick click toggles Normal and the view's last mode;
    /// holding it about 400 ms or a right-click opens the list; Alt works
    /// on the inactive meshes (UIC-27). Every change runs
    /// `view3d.TransparencyOverride` (UIC-160/165). Greyed with its reason
    /// in the Wireframe style (XR-03); the list still opens, greyed.
    pub(super) fn transparency_button(
        &mut self,
        ui: &mut Ui,
        view: u32,
        rect: Rect,
        hits: &mut Vec<Rect>,
    ) {
        let id = ui.id().with("corner-transparency");
        let alt = ui.input(|i| i.modifiers.alt);
        let now = ui.input(|i| i.time);
        let settings = &self.display.settings;
        let mode = settings.active.transparency.mode;
        let why_active = transparency_unavailable(settings, false);
        let lit = why_active.is_none() && mode != TransparencyMode::Normal;
        let response = ui.interact(rect, id, Sense::click());
        paint_button(
            ui,
            rect,
            Glyph::Transparency(mode),
            &response,
            lit,
            why_active.is_none(),
        );
        // UIC-25: a pop-up button's corner triangle.
        paint_list_corner(
            ui,
            rect,
            if why_active.is_none() {
                theme::viewport::header_text()
            } else {
                theme::disabled_text()
            },
        );
        let last = self.last_transparency(view, false);
        let mut tip = format!(
            "Transparency: {}. Click: Normal \u{2194} {}. Hold or right-click: choose. Alt: inactive meshes.{}",
            mode.label(),
            last.label(),
            hint(
                &self.bindings,
                &TRANSPARENCY_ACTIONS
                    .iter()
                    .copied()
                    .chain([TOGGLE_TRANSPARENCY, TOGGLE_XRAY])
                    .collect::<Vec<_>>()
            ),
        );
        if let Some(why) = why_active {
            tip.push_str(&format!("\n{why}"));
        }
        let open_here = self
            .corner
            .transparency_list
            .as_ref()
            .is_some_and(|l| l.view == view);
        // A press on the button: a hold opens the list; a press while it
        // is open closes it.
        if response.is_pointer_button_down_on() {
            match self.corner.transparency_press {
                Some(p) if p.view == view => {
                    if !p.handled && now - p.start >= TRANSPARENCY_HOLD {
                        self.open_transparency_list(view, true);
                        if let Some(p) = &mut self.corner.transparency_press {
                            p.handled = true;
                        }
                    }
                }
                _ => {
                    if open_here {
                        self.corner.transparency_list = None;
                    }
                    self.corner.transparency_press = Some(ListPress {
                        view,
                        start: now,
                        handled: open_here,
                    });
                }
            }
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(50));
        }
        let press = self.corner.transparency_press.filter(|p| p.view == view);
        let response = response.on_hover_text(tip);
        if response.secondary_clicked() {
            self.open_transparency_list(view, false);
        } else if response.clicked() && !press.is_some_and(|p| p.handled) {
            self.quick_transparency(view, alt);
        }
        // Hold, slide, release: letting go over an entry picks it.
        if ui.input(|i| i.pointer.primary_released())
            && press.is_some_and(|p| p.handled)
            && let Some(list) = self
                .corner
                .transparency_list
                .as_ref()
                .filter(|l| l.view == view && l.by_hold)
            && let Some(at) = ui.input(|i| i.pointer.latest_pos())
            && let Some(&(picked, _)) = list.entries.iter().find(|(_, r)| r.contains(at))
        {
            self.pick_transparency(view, picked, alt);
        }
        // Kept until the button is let go, wherever the pointer slid.
        if !ui.input(|i| i.pointer.any_down()) && press.is_some() {
            self.corner.transparency_press = None;
        }
        self.transparency_list_ui(ui, view, rect, alt, hits);
    }

    fn open_transparency_list(&mut self, view: u32, by_hold: bool) {
        self.corner.transparency_list = Some(TransparencyList {
            view,
            by_hold,
            entries: Vec::new(),
            rect: None,
        });
    }

    /// This view's last non-Normal mode for the active (or inactive)
    /// meshes; X-Ray until one is used.
    fn last_transparency(&self, view: u32, inactive: bool) -> TransparencyMode {
        self.corner
            .last_transparency
            .get(&view)
            .map_or(TransparencyMode::XRay, |l| l[usize::from(inactive)])
    }

    fn remember_transparency(&mut self, view: u32, mode: TransparencyMode, inactive: bool) {
        if mode != TransparencyMode::Normal {
            self.corner
                .last_transparency
                .entry(view)
                .or_insert([TransparencyMode::XRay; 2])[usize::from(inactive)] = mode;
        }
    }

    /// A quick click (HT-1): from Ghost or X-Ray to Normal, from Normal to
    /// the view's last mode.
    fn quick_transparency(&mut self, view: u32, inactive: bool) {
        if let Some(why) = transparency_unavailable(&self.display.settings, inactive) {
            self.status = why.into();
            return;
        }
        let group = if inactive {
            &self.display.settings.inactive
        } else {
            &self.display.settings.active
        };
        let current = group.transparency.mode;
        let next = if current == TransparencyMode::Normal {
            self.last_transparency(view, inactive)
        } else {
            self.remember_transparency(view, current, inactive);
            TransparencyMode::Normal
        };
        self.set_transparency(next, inactive);
    }

    /// An entry picked in the list: sets that mode and closes it.
    fn pick_transparency(&mut self, view: u32, mode: TransparencyMode, inactive: bool) {
        self.corner.transparency_list = None;
        if let Some(why) = transparency_unavailable(&self.display.settings, inactive) {
            self.status = why.into();
            return;
        }
        self.remember_transparency(view, mode, inactive);
        self.set_transparency(mode, inactive);
    }

    /// The Transparency list under its button (HT-1): Normal, Ghost and
    /// X-Ray with their glyphs, the active meshes' mode marked (UIC-01) and
    /// the inactive meshes' with a quieter outline. Alt while picking sets
    /// the inactive meshes. A press elsewhere or Esc closes it unchanged.
    fn transparency_list_ui(
        &mut self,
        ui: &mut Ui,
        view: u32,
        button: Rect,
        alt: bool,
        hits: &mut Vec<Rect>,
    ) {
        let Some(list) = self
            .corner
            .transparency_list
            .clone()
            .filter(|l| l.view == view)
        else {
            return;
        };
        let ctx = ui.ctx().clone();
        let escape = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        if escape || pressed_away(&ctx, button, list.rect) {
            self.corner.transparency_list = None;
            return;
        }
        let settings = &self.display.settings;
        let active = settings.active.transparency.mode;
        let inactive = settings.inactive.transparency.mode;
        let why = transparency_unavailable(settings, alt);
        let mut entries = Vec::new();
        let mut picked = None;
        let area = egui::Area::new(Id::new(("transparency-list", view)))
            .order(egui::Order::Foreground)
            .fixed_pos(button.left_bottom() + vec2(-1., 4.))
            .show(&ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.;
                    for mode in TransparencyMode::ALL {
                        let (r, response) = ui.allocate_exact_size(LIST_ENTRY, Sense::click());
                        entries.push((mode, r));
                        let enabled = why.is_none();
                        let hovered = enabled && response.hovered();
                        let painter = ui.painter();
                        if hovered {
                            painter.rect_filled(r, 2., theme::hover());
                        }
                        let colour = if enabled {
                            theme::text()
                        } else {
                            theme::disabled_text()
                        };
                        // The marks' column: the active meshes' mode
                        // gets a check in the accent colour, the inactive
                        // meshes' a quieter ring.
                        let mark = pos2(r.left() + 8., r.center().y);
                        if mode == active {
                            let on = if enabled {
                                theme::viewport::header_on()
                            } else {
                                theme::disabled_text()
                            };
                            paint_tick(painter, mark, on);
                        } else if mode == inactive {
                            painter.circle_stroke(mark, 3., Stroke::new(1_f32, theme::weak_text()));
                        }
                        paint_glyph(
                            painter,
                            pos2(r.left() + 24., r.center().y),
                            Glyph::Transparency(mode),
                            colour,
                        );
                        painter.text(
                            pos2(r.left() + 36., r.center().y),
                            Align2::LEFT_CENTER,
                            mode.label(),
                            egui::FontId::proportional(12.),
                            colour,
                        );
                        let mut tip = format!("{}: {}", mode.label(), transparency_tip(mode));
                        match (mode == active, mode == inactive) {
                            (true, true) => tip.push_str("\nNow: active and inactive meshes"),
                            (true, false) => tip.push_str("\nNow: active meshes"),
                            (false, true) => tip.push_str("\nNow: inactive meshes"),
                            (false, false) => {}
                        }
                        if let Some(why) = why {
                            tip = why.to_owned();
                        }
                        let response = response.on_hover_text(tip);
                        if response.clicked() && enabled {
                            picked = Some(mode);
                        }
                    }
                });
            });
        hits.push(area.response.rect);
        if let Some(l) = &mut self.corner.transparency_list {
            l.entries = entries;
            l.rect = Some(area.response.rect);
        }
        if let Some(mode) = picked {
            self.pick_transparency(view, mode, alt);
        }
    }

    /// A view toggle (HT-3): lit from its command's `?` answer (UIC-223,
    /// UIC-134); a click runs `<command> true|false` (UIC-165), the same
    /// setting as the Viewport Properties row.
    pub(super) fn toggle_button(&mut self, ui: &mut Ui, toggle: ViewToggle, rect: Rect) {
        let id = ui.id().with(("corner-toggle", toggle));
        let command = toggle.command();
        let on = self.line_state(command).is_some_and(|s| s.on);
        let response = ui.interact(rect, id, Sense::click());
        paint_button(ui, rect, toggle.glyph(), &response, on, true);
        let keys = hint(&self.bindings, &[toggle.label(), command]);
        let tip = format!("{}{keys}", toggle.tip());
        if response.on_hover_text(tip).clicked() {
            self.execute(&format!("{command} {}", !on));
        }
    }

    /// Set this view's active (or inactive) meshes' Transparency Mode
    /// through its command.
    pub(crate) fn set_transparency(&mut self, mode: TransparencyMode, inactive: bool) {
        let line = if inactive {
            format!("view3d.TransparencyOverride {} bgmesh:1", mode.label())
        } else {
            format!("view3d.TransparencyOverride {}", mode.label())
        };
        self.execute(&line);
        self.status = format!(
            "{} meshes: {}",
            if inactive { "Inactive" } else { "Active" },
            mode.label()
        );
    }

    /// `operandi.view3d.toggleTransparency`: the button's click, on the
    /// active meshes.
    pub(crate) fn toggle_transparency(&mut self) {
        self.quick_transparency(self.active_view, false);
    }

    /// `operandi.view3d.toggleXRay` (XR-04): this view's active meshes
    /// between Normal and X-Ray. From Ghost it goes to X-Ray.
    pub(crate) fn toggle_xray(&mut self) {
        if let Some(why) = transparency_unavailable(&self.display.settings, false) {
            self.status = why.into();
            return;
        }
        let next = if self.display.settings.active.transparency.mode == TransparencyMode::XRay {
            TransparencyMode::Normal
        } else {
            TransparencyMode::XRay
        };
        self.set_transparency(next, false);
    }
}
