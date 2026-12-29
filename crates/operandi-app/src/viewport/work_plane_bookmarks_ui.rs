//! Work plane bookmarks in Work Plane Settings (GS-42e/42f): the Assign
//! Bookmark dialog and the Use Bookmark row. Both run the commands in
//! `operandi_core::workplane_bookmarks`.
use crate::form::{self, rows};
use crate::unavailable::Gate;
use crate::*;
use operandi_core::command_record::quote_text;
use operandi_core::workplane_bookmarks::bookmark_names;

/// The dialog's title and, with "…", its button (UIC-03/81).
const ASSIGN: &str = "Assign Bookmark";
/// What the lists show for "no bookmark".
const NONE: &str = "(none)";
/// The Mode row's choices. The reference also lists Set, which is left out
/// until the maintainer decides (GS-42).
const MODES: [&str; 3] = ["Add", "Remove", "Rename"];
const ADD: usize = 0;
const REMOVE: usize = 1;
const RENAME: usize = 2;

/// Bookmark state between frames.
#[derive(Default)]
pub(crate) struct WorkPlaneBookmarks {
    /// Assign Bookmark while it is open.
    pub(crate) dialog: Option<form::Dialog>,
    /// The bookmark used last and the plane it gave: Use Bookmark shows it
    /// while the work plane is still that one.
    used: Option<(String, operandi_core::Workplane)>,
}

/// The dialog's rows. Name starts empty and Mode on Add every time
/// (GS-42e, an exception to UIC-95).
pub(super) fn dialog_rows(names: Vec<String>) -> Vec<form::Row> {
    vec![
        form::Row::text("name", "Name", "")
            .suggestions(names)
            .fresh()
            .tip("The bookmark's name; ▾ lists the existing ones"),
        form::Row::choice("mode", "Mode", &MODES, ADD)
            .fresh()
            .tip("Add names the selected polygons, or the whole mesh with none selected. Remove takes the name off the whole mesh. Rename gives it the New Name"),
        form::Row::text("to", "New Name", "")
            .when(form::When::ChoiceIn("mode", vec![RENAME]))
            .fresh()
            .tip("What Rename calls the bookmark"),
    ]
}

/// The command line the dialog's values stand for, or why OK is greyed.
pub(super) fn assign_line(values: &form::Values) -> std::result::Result<String, String> {
    let name = values.text("name").trim();
    if name.is_empty() {
        return Err("Type a name".into());
    }
    let name = quote_text(name);
    match values.choice("mode") {
        REMOVE => Ok(format!("operandi.workPlane.removeBookmark name:{name}")),
        RENAME => {
            let to = values.text("to").trim();
            if to.is_empty() {
                return Err("Type a new name".into());
            }
            let to = quote_text(to);
            Ok(format!(
                "operandi.workPlane.renameBookmark name:{name} to:{to}"
            ))
        }
        _ => Ok(format!("operandi.workPlane.addBookmark name:{name}")),
    }
}

impl Operandi {
    /// The bookmarks on the selected meshes, or on the last selected one.
    pub(super) fn usable_bookmarks(&self) -> Vec<String> {
        let scene = &self.editor.scene;
        let meshes = scene.shown_active_meshes().into_iter();
        let names: std::collections::BTreeSet<String> = meshes
            .filter_map(|id| scene.item(id))
            .flat_map(|item| bookmark_names(&item.mesh))
            .collect();
        names.into_iter().collect()
    }

    /// Assign Bookmark… and Use Bookmark, between Draw Axes and Grid and
    /// Work Plane Settings (GS-20).
    pub(crate) fn work_plane_bookmark_rows(&mut self, ui: &mut Ui) {
        if rows::button(ui, &format!("{ASSIGN}…"))
            .on_hover_text(
                "Name the selected polygons, to bring the work plane back to them later. The work plane doesn't move.",
            )
            .clicked()
        {
            self.open_assign_bookmark();
        }
        let names = self.usable_bookmarks();
        let plane = &self.editor.scene.workplane;
        let used = self.work_plane_bookmarks.used.as_ref();
        let shown = used
            .filter(|(name, gave)| gave == plane && names.contains(name))
            .map_or(0, |(name, _)| {
                1 + names.iter().position(|n| n == name).unwrap_or(0)
            });
        let mut options = vec![(0, NONE)];
        options.extend(names.iter().enumerate().map(|(i, n)| (i + 1, n.as_str())));
        let mut picked = shown;
        let why = crate::unavailable::unless(
            !names.is_empty(),
            "The selected mesh has no work plane bookmarks",
        );
        ui.gated_ui(why, |ui| {
            rows::choice_d(
                ui,
                "Use Bookmark",
                &mut picked,
                &shown,
                &options,
                "Select a bookmark's polygons and align the work plane to them",
            );
        });
        if picked != shown && picked > 0 {
            let name = names[picked - 1].clone();
            self.use_bookmark(name);
        }
    }

    pub(super) fn use_bookmark(&mut self, name: String) {
        let view_plane = self.units_preferences.view_plane(self.camera.basis().3);
        let line = format!(
            "operandi.workPlane.useBookmark name:{} plane:{view_plane}",
            quote_text(&name)
        );
        let before = self.editor.scene.workplane.clone();
        self.last_failure = None;
        self.execute(&line);
        if self.last_failure.is_some() {
            return;
        }
        let plane = self.editor.scene.workplane.clone();
        if plane != before {
            self.show_workplane();
        }
        self.work_plane_bookmarks.used = Some((name, plane));
    }

    pub(super) fn open_assign_bookmark(&mut self) {
        if self.has_modal() {
            self.status = format!("Close the open dialog before {ASSIGN}");
            return;
        }
        let rows = dialog_rows(self.usable_bookmarks());
        self.work_plane_bookmarks.dialog = Some(self.form_dialog(ASSIGN, rows).focus("name"));
    }

    pub(crate) fn assign_bookmark_dialog(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.work_plane_bookmarks.dialog.take() else {
            return;
        };
        let line = assign_line(&dialog.values);
        dialog.block_ok(line.as_ref().err().cloned());
        match self.show_form(ctx, &mut dialog) {
            form::Outcome::Cancel => self.status = format!("{ASSIGN} canceled"),
            form::Outcome::Ok => {
                // Read again: the last key may have changed a field.
                match assign_line(&dialog.values) {
                    Ok(line) => self.execute(&line),
                    Err(error) => {
                        dialog.error = Some(error);
                        self.work_plane_bookmarks.dialog = Some(dialog);
                    }
                }
            }
            _ => self.work_plane_bookmarks.dialog = Some(dialog),
        }
    }
}
