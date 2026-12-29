//! The simulation in the timeline's button row: Simulate and Clear Cache
//! while the scene has a Dynamics Solver, and Cancel with how far it is
//! and how long it still takes while one runs. The same operations as the
//! Dynamics Solver's tab (physics_ui.rs), reachable with anything
//! selected. Its place and labels are provisional (PHYS-Q35).
use crate::physics_ui::{CANCEL_TIP, RunningJob, running_job};
use crate::unavailable::Gate;
use crate::*;

/// What the row keeps free at its right end: Time Settings.
const SETTINGS_ROOM: f32 = 36.0;

/// Whether `text` still fits in the row before Time Settings, as a button
/// or a label. With the extended buttons on, a small window's row is full:
/// what doesn't fit is left out instead of covering the others, first the
/// progress, then Clear Cache (both are on the solver's tab too).
fn fits(ui: &Ui, text: &str) -> bool {
    let galley = egui::WidgetText::from(text).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Button,
    );
    let button = galley.size().x + 2.0 * ui.spacing().button_padding.x;
    button + ui.spacing().item_spacing.x + SETTINGS_ROOM <= ui.available_width()
}

impl Operandi {
    /// The simulation's buttons, after everything else in the row.
    pub(crate) fn timeline_simulation(&mut self, ui: &mut Ui) {
        let none = self.editor.scene.dynamics_solvers().next().is_none();
        // The separator's room with it.
        if none || !fits(ui, "Simulate  ") {
            return;
        }
        ui.separator();
        if let Some(job) = running_job(ui.ctx()) {
            self.timeline_cancel(ui, &job);
            return;
        }
        let why = (!cfg!(feature = "physics")).then_some("This build of Operandi has no physics");
        ui.gated_ui(why, |ui| {
            self.tb(
                ui,
                "Simulate",
                "Simulate every solver over its frame range; the frames already done are kept",
                "",
                "operandi.physics.simulate",
            );
            self.timeline_clear_cache(ui, "Forget every simulated frame");
        });
    }

    /// Cancel, Clear Cache and the progress, which is Cancel's tooltip too.
    fn timeline_cancel(&mut self, ui: &mut Ui, job: &RunningJob) {
        let (progress, pace) = job.progress();
        let stopping = job.stopping();
        let long = pace.text(progress);
        let cancel = ui
            .gated(
                stopping.then_some("Already stopping"),
                egui::Button::new("Cancel").min_size(vec2(22., 20.)),
            )
            .on_hover_text(format!("{long}\n{CANCEL_TIP}\noperandi.physics.cancel"));
        if cancel.clicked() {
            self.cancel_simulation(job);
        }
        self.timeline_clear_cache(ui, "Stop the simulation and forget every simulated frame");
        let text = match stopping {
            true => "Stopping…".to_string(),
            false => format!("Simulating {}", pace.short_text(progress)),
        };
        if fits(ui, &text) {
            ui.label(text).on_hover_text(long);
        }
    }

    fn timeline_clear_cache(&mut self, ui: &mut Ui, tip: &str) {
        if fits(ui, "Clear Cache") {
            self.tb(ui, "Clear Cache", tip, "", "operandi.physics.clearCache");
        }
    }
}
