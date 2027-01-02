//! 3D view header: corner button drags, Maximise/Restore, quads and which view the pointer is over.
use super::*;

impl Operandi {
    /// Pan, Rotate or Zoom: press on the icon and drag (any mouse button,
    /// modifiers ignored, VB-Q3). The view changes live through the same
    /// code as the in-view gesture, so Rotate and Zoom match its rate; Pan
    /// moves the view with the drag at `PAN_BUTTON_RATE` (the scene slides
    /// the other way) unless Reverse Pan Widget Direction is on. The pointer
    /// stays hidden and held in place (locked on macOS, put back after
    /// every move elsewhere), so the drag never runs out of screen.
    /// Never an undo step.
    pub(super) fn corner_drag(
        &mut self,
        ui: &mut Ui,
        view: u32,
        button: Corner,
        kind: input::NavigationKind,
        rect: Rect,
        response: &Response,
    ) {
        if self.view_passive {
            return;
        }
        if response.drag_started() {
            self.corner.drag = Some(HeaderDrag {
                view,
                button,
                before: self.camera.clone(),
                // The pointer goes back where it was pressed, not the
                // icon's centre, so the release doesn't jump it either.
                home: ui
                    .input(|i| i.pointer.press_origin())
                    .unwrap_or(rect.center()),
                moved: false,
                raw: false,
                locked: false,
            });
        }
        let ours = |d: &HeaderDrag| d.view == view && d.button == button;
        if !self.corner.drag.as_ref().is_some_and(ours) {
            return;
        }
        // Esc: the view goes back to how it was at the press, and the drag
        // ends (egui drops the drag on Esc too).
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            if let Some(drag) = self.corner.drag.take() {
                // The lock keeps where the drag got to, so the views
                // locked to this one follow it back (LV-33).
                let lock = self.camera.lock;
                self.camera = drag.before.clone();
                self.camera.lock = lock;
                self.status = "View change cancelled".into();
                end_corner_drag(ui, &drag);
            }
            return;
        }
        if response.dragged() {
            let r = self
                .view_rects
                .get(&view)
                .copied()
                .unwrap_or(self.viewport_rect);
            let home = self.corner.drag.as_ref().map_or(rect.center(), |d| d.home);
            let tablet = self.input_preferences.options.tablet_navigation();
            let lock = !tablet && self.corner.lock_pointer.unwrap_or(LOCK_POINTER);
            // The pointer's latest place this frame.
            let latest = ui.input(|i| {
                i.events.iter().rev().find_map(|e| match e {
                    Event::PointerMoved(p) => Some(*p),
                    _ => None,
                })
            });
            let raw = raw_motion(ui);
            let first = response.drag_started();
            if !first
                && !tablet
                && raw.is_some()
                && let Some(drag) = self.corner.drag.as_mut()
            {
                drag.raw = true;
            }
            let use_raw =
                !first && !tablet && self.corner.drag.as_ref().is_some_and(|d| d.raw || d.locked);
            // VBF-1: a pointer put back on the icon after each move lands
            // late, so the next place read can be measured from before it
            // (part of a move counts twice or not at all, and wobble turns
            // into drift on the other axis). On macOS the mouse's own
            // movement after a put-back carries the put-back too, so the
            // view shook back to the start (VBF-2). So on macOS the pointer
            // is locked in place for the drag (no put-backs) and the drag
            // reads the mouse's own movement; elsewhere the pointer is put
            // back and the mouse's own movement, which doesn't see it there,
            // is read once the platform sends it. The first frame measures
            // from the press (no jump by the press's distance from the
            // icon's centre).
            let moved = if use_raw {
                raw.unwrap_or(Vec2::ZERO)
            } else {
                latest.map_or(Vec2::ZERO, |p| p - home)
            };
            if lock
                && let Some(drag) = self.corner.drag.as_mut()
                && !drag.locked
            {
                drag.locked = true;
                ui.ctx()
                    .send_viewport_cmd(ViewportCommand::CursorGrab(egui::CursorGrab::Locked));
            }
            if moved != Vec2::ZERO {
                let delta = if kind == input::NavigationKind::Pan {
                    // navigate's Pan is the in-view grab (the scene follows
                    // the pointer); the button moves the view instead.
                    let grab = self.input_preferences.options.reverse_pan_widget;
                    moved
                        * if grab {
                            PAN_BUTTON_RATE
                        } else {
                            -PAN_BUTTON_RATE
                        }
                } else {
                    moved
                };
                if let Some(drag) = self.corner.drag.as_mut() {
                    drag.moved = true;
                }
                self.navigate(kind, delta, r);
                // Input Device Mouse: the pointer goes back to the button
                // so the drag never meets the screen edge (a locked pointer
                // needs no put-back). A tablet's pen can't be moved, so its
                // drag stops at the edge instead.
                if tablet {
                    if let (Some(drag), Some(p)) = (self.corner.drag.as_mut(), latest) {
                        drag.home = p;
                    }
                } else if !lock && latest.is_some_and(|p| p != home) {
                    ui.ctx()
                        .send_viewport_cmd(ViewportCommand::CursorPosition(home));
                }
            }
            // The pointer hides while dragging (a tablet keeps it).
            if !tablet {
                ui.ctx().set_cursor_icon(CursorIcon::None);
            }
        } else if let Some(drag) = self.corner.drag.take() {
            // Released: the pointer comes back where it was pressed.
            end_corner_drag(ui, &drag);
        }
    }

    /// " (0)": the Maximise shortcut as the tooltip shows it.
    pub(super) fn maximize_shortcut_hint(&self) -> String {
        hint(&self.bindings, &[MAXIMIZE, MAXIMIZE_ALT])
    }

    /// Note each view's group before the views draw.
    pub(crate) fn corner_groups(&mut self) {
        self.corner.groups = self
            .views
            .viewports()
            .into_iter()
            .map(|v| (v, (self.views.in_group(v), self.views.is_maximized(v))))
            .collect();
    }

    /// After Maximise or Restore changes a view's size, keep its world
    /// scale (v1.1): the same units per point as before, so geometry stays
    /// the same size and the view just shows more or less around it. The
    /// projection scales with the view's height times its lens over its
    /// distance, so the distance takes the change: in perspective that
    /// keeps the size at the orbit centre and leaves the field of view
    /// alone. (Scaling the lens instead widened a Perspective view's field
    /// of view each time it was maximised, to about 95° from half the
    /// height, and the layout saved the wide lens.) Camera and Light view
    /// keep their item's placement. A locked flat view keeps its scale
    /// through any resize (LV-30).
    pub(crate) fn keep_world_scale(&mut self, r: Rect) {
        let before = self.corner.rescale.remove(&self.drawing_view);
        self.keep_locked_scale(r.height(), before);
    }

    /// View > Tear Off View: the dot menu's Detach (the view into its own
    /// window, at its size, near where it was).
    pub(crate) fn tear_off_view(&mut self, view: u32) {
        self.dot_menu_action(panel_dot::Dot::View(view), panel_dot::MenuAction::Detach);
    }

    /// Maximise or restore `view` once the views have drawn.
    pub(crate) fn request_toggle_maximized(&mut self, view: u32) {
        self.corner.requests.push(Request::ToggleMaximize(view));
    }

    /// Run what the corner buttons asked for while the views drew.
    pub(crate) fn corner_requests(&mut self) {
        for request in std::mem::take(&mut self.corner.requests) {
            match request {
                Request::ToggleMaximize(view) => self.toggle_maximized(view),
            }
        }
    }

    /// Maximise `view` in its group, or restore the group; a view alone in
    /// its layout becomes a quad instead. The view becomes the active one.
    /// Never an undo step: it is layout, not scene.
    pub(crate) fn toggle_maximized(&mut self, view: u32) {
        if !self.views.in_group(view) {
            self.make_quad(view);
            return;
        }
        match self.views.toggle_maximized(view) {
            Ok(maximized) => {
                self.activate_view(view);
                if let Some(rect) = self.view_rects.get(&view) {
                    self.corner.rescale.insert(view, rect.height());
                }
                self.status = if maximized {
                    "Viewport maximised".into()
                } else {
                    "Viewport layout restored".into()
                };
            }
            Err(error) => self.status = error,
        }
    }

    /// A view alone in its layout becomes a 2 x 2 quad: Top, Perspective /
    /// Front, Right. The view keeps everything and takes the slot that
    /// matches its type (Perspective's for Perspective, free ortho, Camera
    /// and the other axis views); the other three are new default views.
    pub(crate) fn make_quad(&mut self, view: u32) {
        self.activate_view(view);
        let slot = if self.camera.looks_through() {
            1
        } else {
            match self.camera.view {
                View::Top => 0,
                View::Front => 2,
                View::Right => 3,
                _ => 1,
            }
        };
        match self.views.make_quad(view, slot) {
            Ok(ids) => {
                let types = [View::Top, View::Perspective, View::Front, View::Right];
                for (index, (&id, kind)) in ids.iter().zip(types).enumerate() {
                    if index == slot {
                        continue;
                    }
                    self.cameras.insert(
                        id,
                        Camera {
                            view: kind,
                            ..Default::default()
                        },
                    );
                    self.displays.insert(id, self.new_view_display_in(kind));
                }
                // The view gets smaller; keep its world scale.
                if let Some(rect) = self.view_rects.get(&view) {
                    self.corner.rescale.insert(view, rect.height());
                }
                self.status = "Viewport layout: quad".into();
            }
            Err(error) => self.status = error,
        }
    }

    /// The pointer in main-window coordinates. The main window's own
    /// pointer when it has the keyboard; otherwise (a floating panel, a
    /// torn-off view or the Preview has it, and the main window hears no
    /// pointer moves) the system's mouse position.
    pub(crate) fn main_window_pointer(&self, ctx: &Context) -> Option<Pos2> {
        let root_focused = ctx.viewport_id() == egui::ViewportId::ROOT
            && ctx.input(|i| i.viewport().focused != Some(false));
        if root_focused && let Some(p) = ctx.pointer_hover_pos() {
            return Some(p);
        }
        let screen = crate::os_mouse::mouse_location()?;
        let (inner, native, ppp) = self.corner.root_window?;
        Some(screen_to_window(screen, inner, native, ppp))
    }

    /// Explorer can leave even the focused window with a stale pointer
    /// during a file drag. Use the live cursor and the current window scale.
    pub(crate) fn os_file_pointer(&self, ctx: &Context) -> Option<Pos2> {
        if cfg!(target_os = "windows") {
            let (inner, native) = ctx.input(|i| {
                (
                    i.viewport().inner_rect,
                    i.viewport().native_pixels_per_point,
                )
            });
            if let Some(inner) = inner
                && let Some(screen) = crate::os_mouse::mouse_location()
            {
                return Some(screen_to_window(
                    screen,
                    inner.min,
                    native.unwrap_or(1.),
                    ctx.pixels_per_point(),
                ));
            }
        }
        if ctx.viewport_id() == egui::ViewportId::ROOT {
            self.main_window_pointer(ctx)
        } else {
            ctx.pointer_hover_pos()
        }
    }

    /// Keep the main window's place for `main_window_pointer` (call with
    /// the main window's context).
    pub(crate) fn note_root_window(&mut self, ctx: &Context) {
        // Read pixels per point outside `input`: calling the context from
        // inside its own lock deadlocks the first frame.
        let ppp = ctx.pixels_per_point();
        self.corner.root_window = ctx.input(|i| {
            let inner = i.viewport().inner_rect?;
            Some((
                inner.min,
                i.viewport().native_pixels_per_point.unwrap_or(1.),
                ppp,
            ))
        });
    }

    /// The main-window view under the pointer, else the active view.
    pub(crate) fn view_under_pointer(&self, ctx: &Context) -> u32 {
        self.main_window_pointer(ctx)
            .and_then(|p| {
                self.corner
                    .areas
                    .iter()
                    .find(|(_, area)| area.contains(p))
                    .map(|(&view, _)| view)
            })
            .unwrap_or(self.active_view)
    }

    /// Whether the pointer is over any main-window view (the gate for
    /// the corner buttons' shortcuts).
    pub(crate) fn pointer_over_a_view(&self, ctx: &Context) -> bool {
        self.main_window_pointer(ctx)
            .is_some_and(|p| self.corner.areas.values().any(|a| a.contains(p)))
    }
}
