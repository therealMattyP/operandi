//! A Stash step's section in its Properties (node graph plan 4.5, #1407;
//! spec NG-288a, meshop_stash.rs in core): what it holds, and Stash /
//! Update Stash / Clear, each one undo step through `deformer.stash`'s
//! command, as the graph's right-click menu does.
use eframe::egui::Ui;

/// The section; returns the button picked: `Some(false)` Stash or Update
/// Stash, `Some(true)` Clear.
pub(crate) fn section(ui: &mut Ui, stored: Option<usize>) -> Option<bool> {
    use crate::form::rows;
    let mut picked = None;
    rows::section(ui, "Stash", false, |ui| {
        let shown = stored.map_or("Nothing stashed".to_owned(), |n| {
            format!("{n} polygons stored")
        });
        rows::value(ui, "Holds", &shown);
        let label = if stored.is_some() {
            "Update Stash"
        } else {
            "Stash"
        };
        if rows::button(ui, label)
            .on_hover_text("Store the mesh coming into this step now\ndeformer.stash")
            .clicked()
        {
            picked = Some(false);
        }
        if stored.is_some()
            && rows::button(ui, "Clear")
                .on_hover_text(
                    "Forget the stored mesh: pass the live mesh on\ndeformer.stash clear:true",
                )
                .clicked()
        {
            picked = Some(true);
        }
        rows::note(
            ui,
            "While it holds a mesh, this step passes that copy on: change or turn off the \
             steps below without the steps above recomputing. Update Stash takes their \
             new result.",
        );
    });
    picked
}
