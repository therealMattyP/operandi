//! Preferences > Rendering (spec preferences-2026-11-06, Tier 2): Render
//! Device, final render threads, Block System Sleep While Rendering, and the
//! Preview's Start Paused and max samples. Saved per user in
//! `render-preferences.json` (the Preview's samples stay in its own file).
use crate::prefs_file::PrefsFile;
use crate::unavailable::Gate;
use eframe::egui;
use operandi_core::ocio_config::OcioConfig;
use serde::{Deserialize, Serialize};

pub const THREAD_RANGE: std::ops::RangeInclusive<u32> = 1..=256;

/// Render Device: what Cycles renders on, on this machine (every render:
/// final, Preview and material thumbnails). Not a scene setting, since the
/// same scene opens on machines with different cards.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RenderDevice {
    /// The best graphics card, skipping ones built into the processor
    /// (often slower than the processor); the CPU when there is none.
    #[default]
    Automatic,
    /// Always the processor.
    Cpu,
    /// The best graphics card, built-in ones included.
    GraphicsCard,
}
impl RenderDevice {
    pub const ALL: [RenderDevice; 3] = [
        RenderDevice::Automatic,
        RenderDevice::Cpu,
        RenderDevice::GraphicsCard,
    ];
    pub fn label(self) -> &'static str {
        match self {
            RenderDevice::Automatic => "Automatic",
            RenderDevice::Cpu => "CPU",
            RenderDevice::GraphicsCard => "Graphics Card",
        }
    }
    fn cycles(self) -> operandi_cycles::render_device::DeviceChoice {
        use operandi_cycles::render_device::DeviceChoice;
        match self {
            RenderDevice::Automatic => DeviceChoice::Auto,
            RenderDevice::Cpu => DeviceChoice::Cpu,
            RenderDevice::GraphicsCard => DeviceChoice::Gpu,
        }
    }
}

/// Denoiser (CP-42, Jason 2026-12-20): per computer, like Render Device.
/// Automatic is OptiX when this computer has an OptiX card, otherwise Open
/// Image Denoise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Denoiser {
    #[default]
    Automatic,
    OpenImageDenoise,
    Optix,
}
impl Denoiser {
    pub const ALL: [Denoiser; 3] = [
        Denoiser::Automatic,
        Denoiser::OpenImageDenoise,
        Denoiser::Optix,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Denoiser::Automatic => "Automatic",
            Denoiser::OpenImageDenoise => "Open Image Denoise",
            Denoiser::Optix => "OptiX",
        }
    }
    fn cycles(self) -> operandi_cycles::render_device::DenoiserChoice {
        use operandi_cycles::render_device::DenoiserChoice;
        match self {
            Denoiser::Automatic => DenoiserChoice::Automatic,
            Denoiser::OpenImageDenoise => DenoiserChoice::OpenImageDenoise,
            Denoiser::Optix => DenoiserChoice::Optix,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RenderPreferences {
    version: u8,
    /// Render Device. Default Automatic (what every render did before,
    /// except that it now skips built-in cards and picks the best card).
    pub render_device: RenderDevice,
    /// Use Every Graphics Card: every matching card shares each picture.
    /// Default on; files saved before it load as on.
    pub every_graphics_card: bool,
    /// Denoiser (CP-42). Default Automatic.
    pub denoiser: Denoiser,
    /// Denoise on Graphics Card (CP-43): off denoises on the CPU. Default
    /// on (what renders did so far: the render's card when it can).
    pub denoise_on_gpu: bool,
    /// Automatic Render Threads: every core. Provisional: on.
    pub automatic_threads: bool,
    /// Render Threads when not automatic. Provisional: 4.
    pub threads: u32,
    /// Keep the Mac awake while a final render runs. Provisional: on.
    pub block_sleep: bool,
    /// The Preview opens paused (as it has so far). Provisional: on.
    pub preview_start_paused: bool,
    pub(crate) cycles_viewport: crate::render::cycles_view_settings::Settings,
    /// Color Management > Default OCIO Config (RP-01): the config NEW
    /// scenes get. Default Standard (the plain sRGB picture, as before).
    pub default_ocio_config: OcioConfig,
    /// Color Management > Affect System Color Dialog (RP-06): the system
    /// colour dialog shows sRGB values (on, the default) or the raw linear
    /// numbers (off).
    pub affect_system_color_dialog: bool,
    /// Set Effect from Image Name (MIT-19/20, #1743): an image layer whose
    /// name holds a map word takes that map's Effect. Default on.
    pub image_name_effects: bool,
}
impl Default for RenderPreferences {
    fn default() -> Self {
        Self {
            version: 1,
            render_device: RenderDevice::Automatic,
            every_graphics_card: true,
            denoiser: Denoiser::Automatic,
            denoise_on_gpu: true,
            automatic_threads: true,
            threads: 4,
            block_sleep: true,
            preview_start_paused: true,
            cycles_viewport: Default::default(),
            default_ocio_config: OcioConfig::Standard,
            affect_system_color_dialog: true,
            image_name_effects: true,
        }
    }
}
impl RenderPreferences {
    /// Cycles' thread count for a final render: 0 means every core.
    pub fn render_threads(&self) -> u32 {
        if self.automatic_threads {
            0
        } else {
            self.threads
        }
    }
}
impl crate::prefs_file::PrefsFile for RenderPreferences {
    const INVALID: &'static str = "Invalid render preference";
    fn valid(&self) -> bool {
        self.version == 1 && THREAD_RANGE.contains(&self.threads) && self.cycles_viewport.valid()
    }
}

/// Final Rendering's Denoiser and Denoise on Graphics Card (CP-42, CP-43).
/// OptiX is offered only on a computer that has it, or when already picked
/// (a render falls back to Open Image Denoise then).
fn denoise_rows(ui: &mut egui::Ui, p: &mut RenderPreferences, d: &RenderPreferences) {
    use crate::form::rows;
    let has_optix = operandi_cycles::has_optix();
    let options: Vec<_> = Denoiser::ALL
        .iter()
        .filter(|&&k| k != Denoiser::Optix || has_optix || p.denoiser == Denoiser::Optix)
        .map(|&k| (k, k.label()))
        .collect();
    rows::choice_d(
        ui,
        "Denoiser",
        &mut p.denoiser,
        &d.denoiser,
        &options,
        "What cleans up a render's noise when Denoising is on. Automatic: OptiX on \
         a computer with an NVIDIA RTX card, otherwise Open Image Denoise. OptiX \
         is offered only where it runs",
    );
    // UIC-92: greyed in place while the CPU renders.
    ui.gated_ui(
        crate::unavailable::unless(
            p.render_device != RenderDevice::Cpu,
            "Set Render Device to Automatic or Graphics Card first",
        ),
        |ui| {
            rows::check_d(
                ui,
                "Denoise on Graphics Card",
                &mut p.denoise_on_gpu,
                d.denoise_on_gpu,
                "Denoise on the render's graphics card, which is much faster. Off \
                 denoises on the processor, which saves graphics memory on big scenes",
            );
        },
    );
}

/// Block System Sleep While Rendering: a `caffeinate` child that holds an
/// idle-sleep assertion for as long as it runs (macOS only).
#[derive(Default)]
pub struct Awake {
    child: Option<std::process::Child>,
}
impl Awake {
    /// Hold the assertion while `wanted`, let it go otherwise.
    pub fn hold(&mut self, wanted: bool) {
        if wanted == self.child.is_some() {
            return;
        }
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
            return;
        }
        if cfg!(target_os = "macos") {
            // -i: no idle sleep; -w: also ends if Operandi exits.
            self.child = std::process::Command::new("/usr/bin/caffeinate")
                .args(["-i", "-w", &std::process::id().to_string()])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .ok();
        }
    }
}
impl Drop for Awake {
    fn drop(&mut self) {
        self.hold(false);
    }
}

impl crate::Operandi {
    /// Preferences > Rendering > Render Window (IV-12, IV-13, IV-14).
    fn render_window_preferences(&mut self, ui: &mut egui::Ui) {
        use crate::image_viewer::{MAX_SLOTS_RANGE, ViewTransform};
        let before = self.render.prefs.clone();
        let default_folder = self.environment.paths().recent_frames();
        let mut browse = false;
        let mut reset_folder = false;
        use crate::form::{Unit, rows};
        let d = crate::image_viewer::ViewerPreferences::default();
        let views: Vec<_> = ViewTransform::ALL.iter().map(|&t| (t, t.label())).collect();
        let p = &mut self.render.prefs;
        rows::section(ui, "Render Window", false, |ui| {
            let folder = p.folder(&default_folder).display().to_string();
            rows::status(p.recent_frames_folder.is_some());
            rows::value(ui, "Recent Frames Folder", &folder)
                .on_hover_text("Where the render history keeps its full-precision files");
            // UIC-116: the field's buttons on the rows under it; UIC-03:
            // it asks for a folder, so "...".
            browse = rows::button(ui, "Choose...")
                .on_hover_text("Pick the Recent Frames folder")
                .clicked();
            ui.gated_ui(
                crate::unavailable::unless(p.recent_frames_folder.is_some(), "No folder is set"),
                |ui| {
                    reset_folder = rows::button(ui, "Default")
                        .on_hover_text(default_folder.display().to_string())
                        .clicked();
                },
            );
            rows::number_d(
                ui,
                "Max Render Slots",
                &mut p.max_render_slots,
                d.max_render_slots,
                Unit::Count,
                MAX_SLOTS_RANGE,
                "Renders the history keeps; the oldest unlocked one goes first. Loaded images don't count.",
            );
            rows::check_d(
                ui,
                "Also Save Every Render to Pictures",
                &mut p.save_to_pictures,
                d.save_to_pictures,
                "Off: renders stay in the history; save one with Save Image... On: each render is also saved to the project's renders folder, or ~/Pictures/Operandi Renders without a project.",
            );
            rows::choice_d(
                ui,
                "Default View Colourspace",
                &mut p.default_view,
                &d.default_view,
                &views,
                "The Render window's display transform when it opens",
            );
        });
        if browse
            && !self.choose(
                crate::file_chooser::Choose::Folder {
                    folder: self.render.prefs.folder(&default_folder),
                    title: "Recent Frames Folder",
                },
                crate::file_chooser::Purpose::RecentFramesFolder,
            )
        {
            self.status = "Folder panel unavailable".into();
        }
        if reset_folder {
            self.set_recent_frames_folder(None);
        }
        let slots_changed = self.render.prefs.max_render_slots != before.max_render_slots;
        if self.render.prefs != before {
            self.save_viewer_preferences();
        }
        if slots_changed {
            // A lower cap takes effect at once.
            for gone in self.render.history.trim(self.render.prefs.max_render_slots) {
                self.render.viewer.forget(gone.id);
            }
            let _ = self.render.history.save_index();
        }
    }

    pub(crate) fn save_viewer_preferences(&mut self) {
        if let Err(error) = self
            .render
            .prefs
            .save(&self.environment.paths().image_viewer_preferences())
        {
            self.status = format!("Preference changed; could not save it: {error}");
        }
    }

    /// Recent Frames Folder: the history moves to the new folder's (the
    /// old folder's files stay where they are).
    pub(crate) fn set_recent_frames_folder(&mut self, folder: Option<std::path::PathBuf>) {
        if self.render.busy() {
            self.status = "Wait for the render to finish before moving the history".into();
            return;
        }
        self.render.prefs.recent_frames_folder = folder;
        self.save_viewer_preferences();
        self.load_render_history();
        self.render.picture = None;
        self.render.outputs.clear();
        self.render.meta.clear();
        self.render.shown = None;
        self.render.texture_stale = true;
    }

    /// Once per frame: apply the Rendering preferences that act outside
    /// the page (sleep blocking, the Render Device, the OCIO config).
    pub(crate) fn apply_render_preferences(&mut self) {
        self.keep_awake_while_rendering();
        self.hand_cycles_render_device();
        self.hand_viewport_ocio_config();
        crate::os_color::set_affect_dialog(self.render_preferences.affect_system_color_dialog);
    }

    /// Keep the Mac awake while a final render runs.
    fn keep_awake_while_rendering(&mut self) {
        let wanted = self.render_preferences.block_sleep && self.render.busy();
        self.awake.hold(wanted);
    }

    /// Tell Cycles the Render Device. One cheap store each frame, so a
    /// change from the page, a reset or a script reaches the next render
    /// whichever way it came.
    fn hand_cycles_render_device(&self) {
        operandi_cycles::render_device::set_device_choice(
            self.render_preferences.render_device.cycles(),
        );
        operandi_cycles::render_device::set_combine_cards(
            self.render_preferences.every_graphics_card,
        );
        operandi_cycles::render_device::set_denoiser(
            self.render_preferences.denoiser.cycles(),
            self.render_preferences.denoise_on_gpu,
        );
    }

    /// Preferences > Rendering.
    pub(crate) fn rendering_page(&mut self, ui: &mut egui::Ui) {
        self.color_management_preferences(ui);
        let before = self.render_preferences.clone();
        let samples_before = self.preview.saved.samples;
        let p = &mut self.render_preferences;
        use crate::form::{Unit, rows};
        let d = RenderPreferences::default();
        let samples = &mut self.preview.saved.samples;
        let samples_default = crate::preview::Saved::default().samples;
        let devices: Vec<_> = RenderDevice::ALL.iter().map(|&d| (d, d.label())).collect();
        rows::section(ui, "Final Rendering", false, |ui| {
            // UIC-88 / UIC-113: a choice row with its status circle.
            rows::choice_d(
                ui,
                "Render Device",
                &mut p.render_device,
                &d.render_device,
                &devices,
                "What Cycles renders on, Preview included. Automatic: the best graphics card, \
                 skipping ones built into the processor. CPU: always the processor. \
                 Graphics Card: the best card, built-in ones included. With no card Cycles \
                 can render on, it uses the CPU and the render window says why.",
            );
            // UIC-92: greyed in place, with its reason, while the CPU renders.
            ui.gated_ui(
                crate::unavailable::unless(
                    p.render_device != RenderDevice::Cpu,
                    "Set Render Device to Automatic or Graphics Card first",
                ),
                |ui| {
                    rows::check_d(
                        ui,
                        "Use Every Graphics Card",
                        &mut p.every_graphics_card,
                        d.every_graphics_card,
                        "Split each render between every graphics card of the same kind \
                         as the best one, instead of the best card alone",
                    );
                },
            );
            denoise_rows(ui, p, &d);
            rows::check_d(
                ui,
                "Automatic Render Threads",
                &mut p.automatic_threads,
                d.automatic_threads,
                "Use every core for final renders",
            );
            ui.gated_ui(
                crate::unavailable::unless(
                    !p.automatic_threads,
                    "Turn off Automatic Render Threads first",
                ),
                |ui| {
                    rows::number_d(
                        ui,
                        "Render Threads",
                        &mut p.threads,
                        d.threads,
                        Unit::Count,
                        THREAD_RANGE,
                        "How many cores final renders use",
                    );
                },
            );
            rows::check_d(
                ui,
                "Block System Sleep While Rendering",
                &mut p.block_sleep,
                d.block_sleep,
                "The Mac stays awake while a final render runs",
            );
        });
        rows::section(ui, "Preview", false, |ui| {
            rows::check_d(
                ui,
                "Start Paused",
                &mut p.preview_start_paused,
                d.preview_start_paused,
                "The Preview opens paused; Play starts it",
            );
            rows::number_d(
                ui,
                "Max Samples",
                samples,
                samples_default,
                Unit::Count,
                1..=65_536,
                "Samples per pixel the Preview refines to (also in Preview Settings)",
            );
        });
        rows::section(ui, "Textures", false, |ui| {
            rows::check_d(
                ui,
                "Set Effect from Image Name",
                &mut p.image_name_effects,
                d.image_name_effects,
                "An image layer named with a map word (brick_normal, wall_rgh, \
                 floor_diffuse…) takes that map's Effect, and data maps read the \
                 image as plain numbers",
            );
        });
        self.render_window_preferences(ui);
        self.kit_library_preferences_ui(ui);
        crate::form::rows::note(
            ui,
            "Network rendering, the geometry cache and the other renderers' panels are \
             left out; baking comes later.",
        );
        if self.preview.saved.samples != samples_before {
            self.save_preview_settings();
        }
        if self.render_preferences.image_name_effects != before.image_name_effects {
            self.apply_user_defaults();
        }
        if self.render_preferences != before
            && let Err(error) = self
                .render_preferences
                .save(&self.environment.paths().render_preferences())
        {
            self.status = format!("Preference changed; could not save it: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renderer_library_choose_buttons_open_their_own_folder_panels() {
        use crate::file_chooser::{HeldAnswer, Purpose};
        use operandi_core::kit_folder::{self, KitState};

        let _turn = crate::render_kit_tests::TABLE
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut a = crate::Operandi::empty();
        let paths = a.environment.paths();
        let kit = paths.kits().join("choose_test");
        std::fs::create_dir_all(kit.join("plugins")).unwrap();
        std::fs::write(
            kit.join("kit.toml"),
            r#"
[kit]
id = "choose_test"
name = "Choose Test"
version = "1.0.0"
api_version = 3
licence = "MIT"

[hydra]
plugins = "plugins"

[[hydra.library]]
name = "Install"
pref = "choose_install"
file = { macos = "bin/install.lib", linux = "bin/install.lib", windows = "bin/install.lib" }

[[hydra.library]]
name = "Lib"
pref = "choose_lib"
file = { macos = "lib/render.lib", linux = "lib/render.lib", windows = "lib/render.lib" }
"#,
        )
        .unwrap();
        let mut state = KitState::default();
        state.set_on(&kit_folder::discover(&paths.kits())[0], true);
        state.write(&paths.kit_state()).unwrap();
        a.reload_kits();

        let answer: HeldAnswer = Default::default();
        a.held_panel = Some(answer.clone());
        let ctx = egui::Context::default();
        let frame = |a: &mut crate::Operandi, events| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800., 1000.),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        crate::form::rows::scope(ui, "Rendering", |ui| {
                            a.render_window_preferences(ui);
                            a.kit_library_preferences_ui(ui);
                        });
                    });
                },
            )
        };
        let _ = frame(&mut a, vec![]);
        for (button, purpose) in [
            (2, Purpose::KitLibraryFolder(1)),
            (1, Purpose::KitLibraryFolder(0)),
            (0, Purpose::RecentFramesFolder),
        ] {
            let output = frame(&mut a, vec![]);
            let buttons: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == "Choose..." => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(buttons.len(), 3);
            let at = buttons[button];
            let _ = frame(&mut a, vec![egui::Event::PointerMoved(at)]);
            for pressed in [true, false] {
                let _ = frame(
                    &mut a,
                    vec![egui::Event::PointerButton {
                        pos: at,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    }],
                );
            }
            assert_eq!(a.choosing.as_ref().map(|p| &p.purpose), Some(&purpose));
            if let Purpose::KitLibraryFolder(index) = purpose {
                let pref = ["choose_install", "choose_lib"][index];
                let folder = a.environment.paths().data_root().join(pref);
                std::fs::create_dir_all(&folder).unwrap();
                *answer.borrow_mut() = Some(Some(folder.clone()));
                a.poll_choice(&ctx);
                assert_eq!(
                    crate::kits::kit_library_preferences::load_folders(a.environment.paths())
                        .get(pref),
                    Some(&folder)
                );
                assert!(a.render.prefs.recent_frames_folder.is_none());
            } else {
                *answer.borrow_mut() = Some(None);
                a.poll_choice(&ctx);
            }
        }
        operandi_core::kits::kit_hydra::set_library_folders(Default::default());
        operandi_core::kits::kit_hydra::helper_env(&[], &KitState::default());
    }

    #[test]
    fn threads_and_roundtrip() {
        let d = RenderPreferences::default();
        assert_eq!(d.render_threads(), 0, "every core");
        let p = RenderPreferences {
            automatic_threads: false,
            threads: 6,
            ..d
        };
        assert_eq!(p.render_threads(), 6);
        let path =
            std::env::temp_dir().join(format!("operandi-render-prefs-{}.json", std::process::id()));
        p.save(&path).unwrap();
        assert_eq!(RenderPreferences::load(&path), p);
        assert!(RenderPreferences { threads: 0, ..p }.save(&path).is_err());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn render_device_saves_and_old_files_load_as_automatic() {
        let p = RenderPreferences {
            render_device: RenderDevice::Cpu,
            ..RenderPreferences::default()
        };
        let path = std::env::temp_dir().join(format!(
            "operandi-render-device-{}.json",
            std::process::id()
        ));
        p.save(&path).unwrap();
        assert_eq!(
            RenderPreferences::load(&path).render_device,
            RenderDevice::Cpu
        );
        // A file saved before Render Device existed.
        std::fs::write(
            &path,
            r#"{"version":1,"automatic_threads":true,"threads":4,"block_sleep":true,"preview_start_paused":true}"#,
        )
        .unwrap();
        assert!(
            RenderPreferences::load(&path).every_graphics_card,
            "files from before Use Every Graphics Card load with it on"
        );
        assert_eq!(
            RenderPreferences::load(&path).render_device,
            RenderDevice::Automatic
        );
        let _ = std::fs::remove_file(path);
    }

    /// RP-01: Default OCIO Config saves, old files read Standard, and new
    /// scenes take it.
    #[test]
    fn default_ocio_config_saves_and_reaches_new_scenes() {
        let p = RenderPreferences {
            default_ocio_config: OcioConfig::Custom("/configs/show.ocio".into()),
            ..RenderPreferences::default()
        };
        let path =
            std::env::temp_dir().join(format!("operandi-render-ocio-{}.json", std::process::id()));
        p.save(&path).unwrap();
        assert_eq!(RenderPreferences::load(&path), p);
        std::fs::write(&path, r#"{"version":1}"#).unwrap();
        assert_eq!(
            RenderPreferences::load(&path).default_ocio_config,
            OcioConfig::Standard
        );
        let _ = std::fs::remove_file(path);

        let mut a = crate::Operandi::empty();
        a.render_preferences.default_ocio_config = OcioConfig::AcesCg;
        a.apply_user_defaults();
        a.editor.scene.use_new_scene_render_settings();
        assert_eq!(a.editor.scene.render.ocio_config, OcioConfig::AcesCg);
        a.render_preferences.default_ocio_config = OcioConfig::Standard;
        a.apply_user_defaults();
    }

    #[test]
    fn render_device_reaches_cycles() {
        use operandi_cycles::render_device::DeviceChoice;
        assert_eq!(RenderDevice::Automatic.cycles(), DeviceChoice::Auto);
        assert_eq!(RenderDevice::Cpu.cycles(), DeviceChoice::Cpu);
        assert_eq!(RenderDevice::GraphicsCard.cycles(), DeviceChoice::Gpu);
    }

    #[test]
    fn preview_opens_running_when_start_paused_is_off() {
        let mut a = crate::Operandi::empty();
        a.open_preview();
        assert!(!a.preview.autostart, "opens paused as before");
        a.preview.open = false;
        a.render_preferences.preview_start_paused = false;
        a.open_preview();
        assert!(a.preview.autostart);
    }
}
