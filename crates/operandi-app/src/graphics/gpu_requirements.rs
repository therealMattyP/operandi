//! What the viewport's shaders need from the graphics driver, checked once
//! at startup so a driver that falls short gets a plain message instead of
//! a crash.
//!
//! A tester ran Operandi on software OpenGL (Mesa llvmpipe in a VM,
//! 2026-12-12) and it crashed at launch: wgpu refused the resident fill
//! pipeline because its vertex shader hands 43 values to the pixel shader
//! and the device allowed 31. Virtual machines and software drivers are
//! not supported, but they should be told so, not crash.

use egui_wgpu::wgpu;

/// Values the fill vertex shader passes to its pixel shader (the
/// `FillOut` struct in gpu.rs `WORLD_SHADER`, shared by the subdivision
/// patch shader). `fill_out_needs_what_the_check_asks_for` counts them in
/// the shader text, so a new field there fails that test until this
/// number follows.
pub const FILL_INTER_STAGE_COMPONENTS: u32 = 43;

/// What `limits` (the device's granted limits) is missing for the
/// viewport, one plain line each; empty when the driver is enough.
pub fn shortfalls(limits: &wgpu::Limits) -> Vec<String> {
    let mut missing = Vec::new();
    if limits.max_inter_stage_shader_components < FILL_INTER_STAGE_COMPONENTS {
        missing.push(format!(
            "Shader inter-stage components: needs {FILL_INTER_STAGE_COMPONENTS}, driver allows {}",
            limits.max_inter_stage_shader_components
        ));
    }
    missing
}

/// The window shown instead of the app when the driver falls short.
pub struct UnsupportedGraphics {
    /// Backend and adapter name, as the crash reports give them.
    pub gpu: String,
    /// `shortfalls`' lines.
    pub missing: Vec<String>,
}

impl UnsupportedGraphics {
    /// Logs why the app stops here (console and log), then returns the
    /// message window.
    pub fn new(gpu: String, missing: Vec<String>) -> Self {
        let text = format!(
            "This graphics driver isn't supported ({gpu}): {}",
            missing.join("; ")
        );
        crate::log_ring::log_line!("{text}");
        Self { gpu, missing }
    }
}

impl eframe::App for UnsupportedGraphics {
    fn update(&mut self, ctx: &eframe::egui::Context, _frame: &mut eframe::Frame) {
        eframe::egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Operandi can't run on this graphics driver");
            ui.add_space(8.0);
            ui.label(
                "Operandi needs a real graphics card with an up-to-date driver. \
                 Software drivers and virtual machines are not supported.",
            );
            ui.add_space(8.0);
            ui.label(format!("Graphics: {}", self.gpu));
            for line in &self.missing {
                ui.label(line);
            }
            ui.add_space(12.0);
            if ui.button("Quit").clicked() {
                ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Components of one WGSL type as wgpu counts them.
    fn components(ty: &str) -> u32 {
        let ty = ty.trim().trim_end_matches(',');
        match ty {
            "f32" | "u32" | "i32" => 1,
            _ if ty.starts_with("vec2") => 2,
            _ if ty.starts_with("vec3") => 3,
            _ if ty.starts_with("vec4") => 4,
            _ => panic!("unknown inter-stage type {ty}"),
        }
    }

    #[test]
    fn fill_out_needs_what_the_check_asks_for() {
        let shader = crate::graphics::gpu::WORLD_SHADER;
        let start = shader
            .find("struct FillOut {")
            .expect("FillOut in WORLD_SHADER");
        let body = &shader[start..start + shader[start..].find("};").unwrap()];
        let total: u32 = body
            .lines()
            .filter(|l| l.trim_start().starts_with("@location("))
            .map(|l| components(l.rsplit(':').next().unwrap()))
            .sum();
        assert_eq!(total, FILL_INTER_STAGE_COMPONENTS);
    }

    #[test]
    fn the_crash_report_driver_falls_short_and_real_cards_pass() {
        // The tester's llvmpipe device (WebGL2-level limits).
        let gl = wgpu::Limits::downlevel_webgl2_defaults();
        assert_eq!(shortfalls(&gl).len(), 1);
        // Any desktop card (wgpu's ordinary defaults allow 60).
        assert!(shortfalls(&wgpu::Limits::default()).is_empty());
    }
}
