//! The view menu's Camera sub-menu (#1011): (Current Selection), (Render
//! Camera), then every camera by name, as the Light sub-menu lists lights
//! (UIC-10). Picking one looks through it in Camera view; navigating then
//! moves that camera. Entries act at once, so no "…" (UIC-03); the entry
//! shown is marked (UIC-01) and the camera is named in the header; a long
//! list gets a filter field (UIC-42).
use crate::camera_light_ui;
use crate::unavailable::Gate;
use crate::*;

/// A Camera or Light sub-menu longer than this gets a filter field
/// (UIC-42), as form choice lists do.
const ITEM_FILTER_FROM: usize = 12;
/// The tallest the named list of a Camera or Light sub-menu grows before
/// it scrolls (points).
const ITEM_LIST_HEIGHT: f32 = 320.;

/// Which camera a Camera view looks through, as the view menu picks it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CameraPick {
    /// "(Current Selection)": the selected camera (else the newest one).
    Selection,
    /// "(Render Camera)": the scene's render camera, followed when another
    /// camera becomes the render camera.
    Render,
    /// One camera by id.
    Item(u64),
}

impl Operandi {
    /// Camera view through `pick`. Navigation not yet written to the item
    /// shown before is written to it first, so it never lands on the next
    /// one. Leaves the view as it was, with the reason on the status line,
    /// when there is nothing to look through.
    pub(crate) fn pick_camera_view(&mut self, pick: CameraPick) {
        let scene = &self.editor.scene;
        let missing = match pick {
            CameraPick::Selection => camera_light_ui::selected_camera(scene)
                .is_none()
                .then_some("Select a camera to look through"),
            CameraPick::Render => scene
                .render_camera()
                .is_none()
                .then_some("The scene has no render camera"),
            CameraPick::Item(_) => None,
        };
        if let Some(reason) = missing {
            self.status = reason.into();
            return;
        }
        // From Light view too: entering Camera view drops the light and
        // keeps the view's own placement from before (`keep_own_view`).
        self.flush_camera_view();
        match pick {
            CameraPick::Selection => self.enter_camera_view(),
            CameraPick::Render => {
                self.enter_camera_view();
                self.camera.through_render = true;
            }
            CameraPick::Item(id) => {
                if let Err(error) = self.look_through(id) {
                    self.status = error;
                }
            }
        }
    }

    /// The Camera sub-menu: greyed when the scene has no camera.
    pub(crate) fn camera_view_menu(&mut self, ui: &mut Ui) {
        let cameras: Vec<(u64, String)> = self
            .editor
            .scene
            .items
            .iter()
            .filter(|i| i.camera.is_some())
            .map(|i| (i.id, i.name.clone()))
            .collect();
        let gate = crate::unavailable::unless(!cameras.is_empty(), "The scene has no camera");
        ui.gated_ui(gate, |ui| {
            let menu = ui.menu_button("Camera", |ui| self.camera_view_entries(ui, &cameras));
            self.toolbox_rects
                .insert("View menu: Camera".into(), menu.response.rect);
        });
    }

    /// The Camera sub-menu's entries.
    fn camera_view_entries(&mut self, ui: &mut Ui, cameras: &[(u64, String)]) {
        let through = self.camera.through;
        let render = through && self.camera.through_render;
        let chosen = self.camera.through_item.filter(|_| through && !render);
        let follows = through && !render && chosen.is_none();
        let scene = &self.editor.scene;
        let has_selected = camera_light_ui::selected_camera(scene).is_some();
        let has_render = scene.render_camera().is_some();
        let current = ui.gated(
            crate::unavailable::unless(has_selected, "Select a camera"),
            egui::Button::selectable(follows, "(Current Selection)"),
        );
        self.toolbox_rects
            .insert("Camera view: (Current Selection)".into(), current.rect);
        let render_entry = ui.gated(
            crate::unavailable::unless(has_render, "The scene has no render camera"),
            egui::Button::selectable(render, "(Render Camera)"),
        );
        self.toolbox_rects
            .insert("Camera view: (Render Camera)".into(), render_entry.rect);
        let mut pick = None;
        if current.clicked() {
            pick = Some(CameraPick::Selection);
        }
        if render_entry.clicked() {
            pick = Some(CameraPick::Render);
        }
        let filter_id = ui.id().with("camera-view-filter");
        let named = self.item_view_list(ui, filter_id, "Camera view", cameras, |id| {
            chosen == Some(id)
        });
        pick = pick.or(named.map(CameraPick::Item));
        if let Some(pick) = pick {
            self.pick_camera_view(pick);
            ui.close();
        }
    }

    /// The named entries of a Camera or Light sub-menu, after a filter
    /// field when the list is long; `on` marks the entry shown. Returns the
    /// id of the entry clicked. Each entry's rect is kept as
    /// "`prefix`: `name`" for tests and the toolbox help.
    pub(crate) fn item_view_list(
        &mut self,
        ui: &mut Ui,
        filter_id: egui::Id,
        prefix: &str,
        items: &[(u64, String)],
        on: impl Fn(u64) -> bool,
    ) -> Option<u64> {
        let mut filter: String = ui.data(|d| d.get_temp(filter_id)).unwrap_or_default();
        if items.len() > ITEM_FILTER_FROM {
            let edit = ui.add(
                crate::controls::field_edit::singleline(&mut filter)
                    .hint_text("Filter")
                    .desired_width(f32::INFINITY),
            );
            crate::numeric_tab::register(ui, &edit, Some(&filter));
            if !edit.has_focus() && filter.is_empty() {
                edit.request_focus();
            }
            ui.data_mut(|d| d.insert_temp(filter_id, filter.clone()));
        }
        let needle = filter.to_lowercase();
        let mut clicked = None;
        egui::ScrollArea::vertical()
            .max_height(ITEM_LIST_HEIGHT)
            .show(ui, |ui| {
                for (id, name) in items {
                    if !needle.is_empty() && !name.to_lowercase().contains(&needle) {
                        continue;
                    }
                    let entry = ui.selectable_label(on(*id), name);
                    self.toolbox_rects
                        .insert(format!("{prefix}: {name}"), entry.rect);
                    if entry.clicked() {
                        clicked = Some(*id);
                    }
                }
            });
        if clicked.is_some() {
            ui.data_mut(|d| d.remove::<String>(filter_id));
        }
        clicked
    }
}
