//! One frame of the kits' `[[tool]]` tools and `[[falloff]]` falloffs.
use super::Operandi;
use eframe::egui;
use operandi_core::kit_falloff_weights::Weighed;
use operandi_core::kit_tool_background::Progress;

impl Operandi {
    /// UIC-161: a finished press on an event tool is a line in the History.
    fn log_kit_events(&mut self) {
        let lines = self.editor.take_kit_event_lines();
        if lines.is_empty() {
            return;
        }
        // The values the kit changed are part of that line.
        self.record_tool_values(false);
        for mut record in lines {
            record.time = self.history.now();
            self.history.log.push(record);
        }
    }

    /// Shows a preview the kit finished and starts on the next one, without
    /// waiting for either.
    pub(super) fn kit_tool_frame(&mut self, ctx: &egui::Context) {
        let wake = ctx.clone();
        let previews = &mut self.kit_pythons.adapters.previews;
        match previews.poll(&mut self.editor, move || wake.request_repaint()) {
            Progress::Idle | Progress::Working => {}
            Progress::Shown => ctx.request_repaint(),
            Progress::Failed(problem) => self.status = problem,
        }
        self.log_kit_events();
        self.kit_falloff_frame(ctx);
    }

    /// Shows weights a kit's falloff worked out and asks for the missing
    /// ones, without waiting for either.
    fn kit_falloff_frame(&mut self, ctx: &egui::Context) {
        let wake = ctx.clone();
        let weights = &mut self.kit_pythons.adapters.weights;
        match weights.poll(&mut self.editor, move || wake.request_repaint()) {
            Weighed::Idle | Weighed::Working => {}
            Weighed::Shown => ctx.request_repaint(),
            Weighed::Failed(problem) => self.status = problem,
        }
    }
}
