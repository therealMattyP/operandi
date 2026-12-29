//! The Log section of a Python Mesh Op's Properties: what its runs
//! printed and how they failed this session (operandi-core
//! `meshop_python_log.rs`), oldest first, with Go to Line on an error and
//! Clear Log. The log is session state, not the document's: clearing it
//! is no undo step (UIC-225's UI class).
use crate::form::rows;
use eframe::egui;
use operandi_core::meshop_python_log::{LogKind, ScriptLog};

/// Draws the section; returns whether Clear Log was pressed.
pub(crate) fn section(
    ui: &mut egui::Ui,
    item: u64,
    op: u64,
    log: Option<&ScriptLog>,
    code: &str,
) -> bool {
    let mut clear = false;
    rows::section(ui, "Log", false, |ui| {
        let Some(log) = log.filter(|l| !l.is_empty()) else {
            rows::note(
                ui,
                "Nothing logged yet: what the script prints and the errors it stops \
                 with show here, run by run.",
            );
            return;
        };
        egui::ScrollArea::vertical()
            .id_salt(("python-meshop-log", item, op))
            .max_height(180.0)
            .stick_to_bottom(true)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for entry in log.entries() {
                    let mut head = format!("Run {}", entry.run);
                    if entry.repeats > 0 {
                        head.push_str(&format!(" (and the next {})", entry.repeats));
                    }
                    head.push_str(match entry.kind {
                        LogKind::Printed => " printed",
                        LogKind::Error => " stopped",
                    });
                    if let Some(line) = entry.line {
                        head.push_str(&format!(" at line {line}"));
                    }
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(head).small().weak());
                        if let Some(line) = entry.line
                            && ui
                                .small_button("Go to Line")
                                .on_hover_text("Put the cursor on that line of the script")
                                .clicked()
                        {
                            crate::controls::code_editor::go_to_line(
                                ui.ctx(),
                                crate::items::python_meshop_ui::editor_id(item, op),
                                code,
                                line,
                            );
                        }
                    });
                    let mut text = egui::RichText::new(&entry.text).monospace();
                    if entry.kind == LogKind::Error {
                        text = text.color(crate::theme::error());
                    }
                    ui.add(egui::Label::new(text).wrap().selectable(true));
                    ui.add_space(2.0);
                }
            });
        clear = rows::button(ui, "Clear Log")
            .on_hover_text("Empty this operation's log (it keeps counting runs)")
            .clicked();
    });
    clear
}
