//! File > Revert (`operandi.scene.revert`): the scene being edited goes back
//! to its file, in its own tab. The MCP bridge's `scene_revert` puts the
//! file back the same way (commands/mcp.rs), without the question.
//!
//! The file is read before anything is let go, so a file that is gone or
//! damaged leaves the scene and its unsaved changes as they were.
use crate::*;

pub(crate) const COMMAND: &str = "operandi.scene.revert";
const NEVER_SAVED: &str = "The scene was never saved, so there is nothing to revert to";

impl Operandi {
    /// Why Revert is greyed. A scene without changes can still revert: its
    /// file may have changed on disk.
    pub(crate) fn revert_unavailable(&self) -> Option<&'static str> {
        self.path.is_none().then_some(NEVER_SAVED)
    }

    /// File > Revert: asks first when there is something to lose, the undo
    /// history included.
    pub(crate) fn request_revert(&mut self) {
        if let Some(why) = self.revert_unavailable() {
            self.refuse(why);
            return;
        }
        if let Some(dialog) = self.open_dialog() {
            self.refuse(&format!("Close the open dialog ({dialog}) before Revert"));
            return;
        }
        if self.image_saves_pending() {
            self.refuse("Finish saving the scene's images before Revert");
            return;
        }
        if self.navigation.is_some() || self.editor.selection_start.is_some() {
            self.refuse("Finish the drag before Revert");
            return;
        }
        let history = &self.editor.history;
        if self.dirty()
            || self.scene_busy()
            || !self.editor.changed_images().is_empty()
            || !history.undo.is_empty()
            || !history.redo.is_empty()
        {
            self.scenes.confirm_revert = true;
        } else {
            self.revert_scene();
        }
    }

    /// The question (UIC-97). OK reverts; Cancel changes nothing. It never
    /// offers to save, which would write over the file to go back to.
    pub(crate) fn revert_confirmation(&mut self, ctx: &Context) {
        if !self.scenes.confirm_revert {
            return;
        }
        let message = format!(
            "Go back to the last saved version of {}? Every change since then is lost, \
             and so is the undo history. This can't be undone.",
            self.scene_label()
        );
        match self.show_confirm(ctx, "Revert", &message, &[]) {
            form::Outcome::Ok => {
                self.scenes.confirm_revert = false;
                self.revert_scene();
            }
            form::Outcome::Cancel => self.scenes.confirm_revert = false,
            _ => {}
        }
    }

    /// Reads the scene's file again and puts it in place of the scene.
    pub(crate) fn revert_scene(&mut self) {
        let Some(path) = self.path.clone() else {
            self.refuse(NEVER_SAVED);
            return;
        };
        match persistence::load_with_changed_materials(&path) {
            Ok((scene, changed_materials)) => {
                self.replace_active_scene(path, scene);
                self.status = format!("Reverted to the saved {}", self.scene_label());
                self.report_changed_materials(&changed_materials);
                self.report_missing_audio();
            }
            Err(e) => {
                self.status = format!("Revert {}: {e}", path.display());
                self.report_file_error(
                    "Revert",
                    format!(
                        "Couldn't read {}. The scene is as it was.\n\n{e}",
                        path.display()
                    ),
                );
            }
        }
    }
}
