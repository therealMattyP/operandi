//! Window > Diagnostics: what this copy of Operandi runs on, and its recent
//! log (the lines a console window used to show on Windows; see
//! files/windows_console.rs).
//!
//! A floating window (UIC-183) opened from the Window menu (UIC-184); it
//! acts at once, so its menu entry has no "…" (UIC-03). Nothing in it
//! changes the scene.
use crate::*;

/// Log lines shown: everything `log_ring` keeps.
const SHOWN_LOG_LINES: usize = log_ring::CAPACITY;
/// Starting size of the window, in points: wide enough for a GPU adapter
/// line, tall enough for about twenty log lines.
const WINDOW_SIZE: [f32; 2] = [640., 480.];

impl Operandi {
    /// Draws the Diagnostics window while it's open.
    pub(crate) fn diagnostics_window(&mut self, ctx: &Context) {
        if !self.show_diagnostics {
            return;
        }
        let (still_open, _) = self.palette_window(
            ctx,
            "diagnostics",
            "Diagnostics",
            WINDOW_SIZE,
            None,
            |app, ui| {
                let about = about_lines(app, ctx);
                let log = log_ring::tail(SHOWN_LOG_LINES);
                diagnostics_body(ui, &about, &log);
            },
        );
        self.show_diagnostics = still_open;
    }
}

/// The facts at the top of the window, one per line.
fn about_lines(app: &Operandi, ctx: &Context) -> Vec<String> {
    let environment = bug_report::Environment::current(&app.gpu);
    let font = crate::typography::report(ctx);
    vec![
        format!("Operandi {} ({})", environment.version, environment.commit),
        format!("OS: {}", environment.os),
        format!("GPU: {}", environment.gpu),
        files::windows_console::state().describe().to_owned(),
        format!(
            "UI font: {} {} · size {} · source {} · face {:?}",
            font.family, font.face, font.standard_size, font.source, font.face_index
        ),
        format!(
            "Fallback: {}",
            font.fallback
                .as_deref()
                .unwrap_or("none (missing glyphs use egui defaults)")
        ),
        format!(
            "Scale: {} pixels/point · native {:?}",
            ctx.pixels_per_point(),
            ctx.input(|i| i.viewport().native_pixels_per_point)
        ),
        format!("Viewport drawable: {:?}", app.last_drawable),
        format!(
            "Executable: {}",
            std::env::current_exe()
                .map(|p| p.display().to_string())
                .unwrap_or_default()
        ),
    ]
}

/// Everything in the window as plain text, for Copy All.
fn diagnostics_text(about: &[String], log: &[String]) -> String {
    let mut text = about.join("\n");
    text.push_str("\n\nLog:\n");
    text.push_str(&log.join("\n"));
    text.push('\n');
    text
}

fn diagnostics_body(ui: &mut Ui, about: &[String], log: &[String]) {
    for line in about {
        ui.label(line);
    }
    ui.add_space(6.);
    ui.horizontal(|ui| {
        ui.strong("Log");
        ui.label(format!("· last {} lines", log.len()));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // UIC-04: every button has a tooltip.
            if ui
                .button("Copy All")
                .on_hover_text(
                    "Copy everything in this window, to paste into a bug report or message",
                )
                .clicked()
            {
                ui.ctx().copy_text(diagnostics_text(about, log));
            }
        });
    });
    ui.separator();
    egui::ScrollArea::both()
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show(ui, |ui| {
            if log.is_empty() {
                ui.weak("Nothing logged yet.");
            }
            for line in log {
                // Selectable, so part of the log can be copied too.
                ui.add(
                    egui::Label::new(egui::RichText::new(line).monospace())
                        .selectable(true)
                        .wrap_mode(egui::TextWrapMode::Extend),
                );
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_all_holds_the_facts_then_the_log() {
        let about = vec!["Operandi 1.0 (abc)".to_owned(), "GPU: Test".to_owned()];
        let log = vec!["12:00:00 GPU picked: Test".to_owned()];
        assert_eq!(
            diagnostics_text(&about, &log),
            "Operandi 1.0 (abc)\nGPU: Test\n\nLog:\n12:00:00 GPU picked: Test\n"
        );
    }
}
