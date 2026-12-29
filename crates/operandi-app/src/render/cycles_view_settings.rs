//! Per-user quality settings for the live Cycles viewport.
use crate::commands::command_handlers::{Commands, on_words};
use crate::settings::prefs_file::PrefsFile;
use crate::unavailable::{Gate, unless};
use crate::{Operandi, form};
use eframe::egui::Ui;
use operandi_core::command_args::{bind, boolean, choice};
use operandi_core::command_registry::Entry;
use operandi_core::command_runtime::CommandState;
use operandi_core::subdivision::MAX_LEVEL;
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

pub(crate) const COMMAND: &str = "operandi.view.cyclesSettings";
// Enough room for the options on a tall viewport; short popovers scroll.
pub(crate) const SETTINGS_HEIGHT: f32 = 475.;
const VERSION: u8 = 1;
const SAMPLES: RangeInclusive<u32> = 1..=65_536; // Same range as Preview Settings.
const THRESHOLD: RangeInclusive<f32> = 0.0..=1.0; // Cycles' adaptive threshold.
// CP-46: the live view denoises from this sample on (Cycles' own default 1).
const DENOISE_START: RangeInclusive<u32> = 1..=65_536;
const BOUNCES: RangeInclusive<u32> = 0..=operandi_core::render_settings::MAX_DEPTH; // Same limit as the Render item.
const TEXTURE_SIZES: [(u32, &str); 7] = [
    (0, "Unlimited"),
    (8192, "8192 px"),
    (4096, "4096 px"),
    (2048, "2048 px"),
    (1024, "1024 px"),
    (512, "512 px"),
    (256, "256 px"),
];
const NAVIGATION: [(Navigation, &str); 5] = [
    (Navigation::Auto, "Auto"),
    (Navigation::Half, "1/2"),
    (Navigation::Quarter, "1/4"),
    (Navigation::Eighth, "1/8"),
    (Navigation::Sixteenth, "1/16"),
];
const PRESETS: [(Preset, &str); 3] = [
    (Preset::Fast, "Fast"),
    (Preset::Full, "Full"),
    (Preset::Custom, "Custom"),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Navigation {
    #[default]
    Auto,
    Half,
    Quarter,
    Eighth,
    Sixteenth,
}

impl Navigation {
    pub(super) fn divider(self, adaptive: u32) -> u32 {
        match self {
            Self::Auto => adaptive,
            Self::Half => 2,
            Self::Quarter => 4,
            Self::Eighth => 8,
            Self::Sixteenth => 16,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum Preset {
    Fast,
    #[default]
    Full,
    Custom,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    version: u8,
    preset: Preset,
    pub(crate) quality: Quality,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: VERSION,
            preset: Preset::Full,
            quality: Quality::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Quality {
    pub samples: u32,
    pub threshold: f32,
    pub denoise: bool,
    pub denoise_start_sample: u32,
    pub shadows: bool,
    pub reflections: bool,
    pub refraction: bool,
    // Unset bounce limits follow the scene’s Render item.
    pub total_bounces: Option<u32>,
    pub diffuse_bounces: Option<u32>,
    pub glossy_bounces: Option<u32>,
    pub transmission_bounces: Option<u32>,
    pub caustics: bool,
    pub navigation: Navigation,
    pub subdivision_cap: u8,
    pub texture_cap: u32,
}

impl Default for Quality {
    fn default() -> Self {
        Self {
            samples: super::preview::DEFAULT_SAMPLES,
            threshold: super::preview::DEFAULT_THRESHOLD,
            denoise: true,
            denoise_start_sample: 2,
            shadows: true,
            reflections: true,
            refraction: true,
            total_bounces: None,
            diffuse_bounces: None,
            glossy_bounces: None,
            transmission_bounces: None,
            caustics: false,
            navigation: Navigation::Auto,
            subdivision_cap: MAX_LEVEL,
            texture_cap: 0,
        }
    }
}

impl Quality {
    pub(super) fn fast() -> Self {
        Self {
            // Fast trades indirect light and source detail for a short refinement.
            samples: 16,
            threshold: 0.15,
            shadows: true,
            reflections: false,
            refraction: false,
            total_bounces: Some(2),
            diffuse_bounces: Some(1),
            glossy_bounces: Some(1),
            transmission_bounces: Some(1),
            subdivision_cap: 1,
            texture_cap: 1024,
            ..Self::default()
        }
    }

    pub(super) fn light_paths(self) -> operandi_cycles::LightPaths {
        operandi_cycles::LightPaths {
            shadows: self.shadows,
            diffuse: true,
            glossy: self.reflections,
            transmission: self.refraction,
        }
    }

    pub(super) fn apply(self, settings: &mut operandi_cycles::Settings) {
        let rays = &mut settings.rays;
        rays.max_bounces = self.total_bounces.unwrap_or(rays.max_bounces);
        for (depth, limit) in rays.depths.iter_mut().zip([
            self.diffuse_bounces,
            self.glossy_bounces,
            self.transmission_bounces,
        ]) {
            *depth = limit.unwrap_or(*depth);
        }
        settings.rays.caustics = [self.caustics; 2];
        settings.rays.direct_caustics &= self.caustics;
        if !settings.rays.direct_caustics
            && let Some(lights) = &mut settings.lights
        {
            // A direct-caustics light copy must never become a regular light.
            lights.retain(|light| !light.caustics_only);
        }
        settings.texture_size_limit = self.texture_cap;
        settings.denoise_options = self.denoise_options();
    }

    /// The live view's denoising: quicker than a final render's (Balanced
    /// quality, the Albedo guide, a Fast prefilter), from the Denoise
    /// Start Sample on (CP-46). Final renders keep the Render item's rows.
    fn denoise_options(self) -> operandi_cycles::DenoiseOptions {
        use operandi_core::render_settings::{DenoiseGuides, DenoisePrefilter, DenoiseQuality};
        operandi_cycles::DenoiseOptions {
            quality: DenoiseQuality::Balanced.cycles_code(),
            passes: DenoiseGuides::Albedo.cycles_passes(),
            prefilter: DenoisePrefilter::Fast.cycles_code(),
            start_sample: self.denoise_start_sample,
        }
    }
}

impl Settings {
    pub(crate) fn valid(self) -> bool {
        let q = self.quality;
        self.version == VERSION
            && SAMPLES.contains(&q.samples)
            && THRESHOLD.contains(&q.threshold)
            && DENOISE_START.contains(&q.denoise_start_sample)
            && [
                q.total_bounces,
                q.diffuse_bounces,
                q.glossy_bounces,
                q.transmission_bounces,
            ]
            .iter()
            .flatten()
            .all(|value| BOUNCES.contains(value))
            && q.subdivision_cap <= MAX_LEVEL
            && TEXTURE_SIZES.iter().any(|(size, _)| *size == q.texture_cap)
    }

    fn pick(&mut self, preset: Preset) {
        self.quality = match preset {
            Preset::Fast => Quality::fast(),
            Preset::Full => Quality::default(),
            Preset::Custom => self.quality,
        };
        self.preset = preset;
    }

    fn edit(&mut self, entry: &Entry, args: &[String]) -> operandi_core::Result<bool> {
        let names: Vec<_> = entry.args.iter().map(|arg| arg.name).collect();
        let values = bind(COMMAND, args, &names)?;
        let mut query = false;
        for (name, value) in names.into_iter().zip(values) {
            let Some(value) = value else { continue };
            if name == "query" {
                query = boolean(name, value)?;
                if query && args.len() != 1 {
                    return Err("Use query:true on its own to read Cycles viewport settings".into());
                }
            } else if name == "preset" {
                let i = choice(name, value, &["fast", "full"])?;
                self.pick(PRESETS[i].0);
            } else {
                self.quality.edit(name, value)?;
                self.preset = Preset::Custom;
            }
        }
        Ok(query)
    }
}

fn number<T: std::str::FromStr + PartialOrd + std::fmt::Display>(
    name: &str,
    value: &str,
    range: RangeInclusive<T>,
) -> operandi_core::Result<T> {
    value
        .parse()
        .ok()
        .filter(|n| range.contains(n))
        .ok_or_else(|| {
            format!(
                "{name} must be between {} and {}",
                range.start(),
                range.end()
            )
        })
}

impl Quality {
    fn edit(&mut self, name: &str, value: &str) -> operandi_core::Result<()> {
        match name {
            "samples" => self.samples = number(name, value, SAMPLES)?,
            "noiseThreshold" => self.threshold = number(name, value, THRESHOLD)?,
            "denoise" => self.denoise = boolean(name, value)?,
            "denoiseStartSample" => self.denoise_start_sample = number(name, value, DENOISE_START)?,
            "shadows" => self.shadows = boolean(name, value)?,
            "reflections" => self.reflections = boolean(name, value)?,
            "refraction" => self.refraction = boolean(name, value)?,
            "totalBounces" => self.total_bounces = Some(number(name, value, BOUNCES)?),
            "diffuseBounces" => self.diffuse_bounces = Some(number(name, value, BOUNCES)?),
            "glossyBounces" => self.glossy_bounces = Some(number(name, value, BOUNCES)?),
            "transmissionBounces" => {
                self.transmission_bounces = Some(number(name, value, BOUNCES)?)
            }
            "caustics" => self.caustics = boolean(name, value)?,
            "navigationResolution" => {
                let labels = NAVIGATION.map(|(_, label)| label);
                self.navigation = NAVIGATION[choice(name, value, &labels)?].0;
            }
            "subdivisionCap" => self.subdivision_cap = number(name, value, 0..=MAX_LEVEL)?,
            "textureCap" => {
                let cap = number(name, value, 0..=8192)?;
                if !TEXTURE_SIZES.iter().any(|(n, _)| *n == cap) {
                    return Err("Texture Cap must be 0, 256, 512, 1024, 2048, 4096 or 8192".into());
                }
                self.texture_cap = cap;
            }
            _ => return Err(format!("Unknown Cycles viewport setting {name}")),
        }
        Ok(())
    }
}

pub(super) const UNAVAILABLE: &str = "This build of Operandi doesn't include the Cycles renderer";

pub(super) fn register(registry: &mut Commands) {
    // UIC-160/162/163/165/225: one UI command opens, edits or queries the settings.
    on_words(registry, &[COMMAND], |app, call| {
        let result = app.cycles_settings_command(call.entry, call.rest);
        if let Err(error) = result {
            app.last_failure = Some(error.clone());
            app.status = error;
        }
    });
    registry
        .answer(COMMAND, |app, _| {
            if operandi_cycles::available() {
                CommandState::lit(app.cycles_options_open())
            } else {
                CommandState::unless(Some(UNAVAILABLE))
            }
        })
        .expect("Cycles viewport settings command is registered");
}

impl Operandi {
    fn cycles_settings_command(&mut self, entry: &Entry, rest: &str) -> operandi_core::Result<()> {
        let args = operandi_core::command_line::tokens(rest).map_err(str::to_owned)?;
        if args.is_empty() {
            if !operandi_cycles::available() {
                return Err(UNAVAILABLE.into());
            }
            self.open_cycles_view_settings(self.active_view);
            return Ok(());
        }
        let mut settings = self.render_preferences.cycles_viewport;
        if settings.edit(entry, &args)? {
            self.status = serde_json::to_string(&settings).map_err(|error| error.to_string())?;
            return Ok(());
        }
        if settings != self.render_preferences.cycles_viewport {
            self.render_preferences.cycles_viewport = settings;
            self.render_preferences
                .save(&self.environment.paths().render_preferences())
                .map_err(|error| {
                    format!("Cycles viewport settings changed; could not save them: {error}")
                })?;
        }
        Ok(())
    }

    pub(crate) fn cycles_settings_ui(&mut self, ui: &mut Ui) {
        let contents = ui.scope(|ui| {
            form::rows::scope(ui, "cycles-viewport-settings", |ui| draw_settings(self, ui))
        });
        self.help_region(contents.response.rect.intersect(ui.clip_rect()), COMMAND);
    }
}

fn draw_settings(app: &mut Operandi, ui: &mut Ui) {
    use form::rows;
    // UIC-110/113/119: the quick pick uses the shared property drop-down.
    // Custom reports manual edits. The bible gives no policy for preset names or values.
    let mut settings = app.render_preferences.cycles_viewport;
    let mut preset = settings.preset;
    let presets = if preset == Preset::Custom {
        &PRESETS[..]
    } else {
        &PRESETS[..2]
    };
    rows::choice_d(
        ui,
        "Preset",
        &mut preset,
        &Preset::Full,
        presets,
        "Apply Fast or Full settings",
    );
    if preset != settings.preset && preset != Preset::Custom {
        let choice = if preset == Preset::Fast {
            "fast"
        } else {
            "full"
        };
        app.execute(&format!("{COMMAND} preset:{choice}"));
        ui.ctx().request_repaint_of(eframe::egui::ViewportId::ROOT);
        settings = app.render_preferences.cycles_viewport;
    }
    let before = settings.quality;
    let mut after = before;
    let defaults = Quality::default();
    // UIC-105/107/110/111/113/115/119: shared sections, aligned rows and
    // choice, numeric and checkbox controls with tooltips.
    rows::section(ui, "Sampling", false, |ui| {
        sampling_rows(ui, &mut after, defaults)
    });
    let scene_rays = operandi_cycles::Rays::from_render(&app.editor.scene.render);
    rows::section(ui, "Light Paths", false, |ui| {
        light_rows(ui, &mut after, scene_rays)
    });
    rows::section(ui, "Navigation and Simplify", false, |ui| {
        simplify_rows(ui, &mut after, defaults)
    });
    if before != after {
        app.execute(&quality_command(before, after));
        ui.ctx().request_repaint_of(eframe::egui::ViewportId::ROOT);
    }
}

fn sampling_rows(ui: &mut Ui, q: &mut Quality, d: Quality) {
    use form::{Unit, rows};
    rows::number_d(
        ui,
        "Samples",
        &mut q.samples,
        d.samples,
        Unit::Count,
        SAMPLES,
        "Maximum samples per pixel after navigation stops",
    );
    rows::number_d(
        ui,
        "Noise Threshold",
        &mut q.threshold,
        d.threshold,
        Unit::Scalar,
        THRESHOLD,
        "Higher values stop sampling sooner and can leave more grain. Zero disables adaptive sampling",
    );
    rows::check_d(
        ui,
        "Denoise",
        &mut q.denoise,
        d.denoise,
        "Clean up noise as the view refines",
    );
    // UIC-93/117: the start sample sits under Denoise, greyed while it is off.
    let start_unavailable = unless(q.denoise, "Turn on Denoise to set Denoise Start Sample");
    ui.gated_ui(start_unavailable, |ui| {
        rows::number_d(
            ui,
            "Denoise Start Sample",
            &mut q.denoise_start_sample,
            d.denoise_start_sample,
            Unit::Count,
            DENOISE_START,
            "Sample at which denoising starts. Later shows the raw picture longer but denoises less often",
        );
    });
}

fn light_rows(ui: &mut Ui, q: &mut Quality, scene: operandi_cycles::Rays) {
    use form::rows;
    let d = Quality::default();
    rows::check_d(
        ui,
        "Shadows",
        &mut q.shadows,
        d.shadows,
        "Trace shadows from lights",
    );
    rows::check_d(
        ui,
        "Reflections",
        &mut q.reflections,
        d.reflections,
        "Trace indirect glossy rays",
    );
    rows::check_d(
        ui,
        "Refraction",
        &mut q.refraction,
        d.refraction,
        "Trace transmission rays through glass",
    );
    bounce_row(
        ui,
        "Total Bounces",
        &mut q.total_bounces,
        scene.max_bounces,
        "Maximum combined bounces along a ray path",
    );
    bounce_row(
        ui,
        "Diffuse Bounces",
        &mut q.diffuse_bounces,
        scene.depths[0],
        "Maximum diffuse bounces",
    );
    // UIC-93/117: disabled ray kinds keep their depth rows in place.
    let glossy_unavailable = unless(q.reflections, "Turn on Reflections to set Glossy Bounces");
    ui.gated_ui(glossy_unavailable, |ui| {
        bounce_row(
            ui,
            "Glossy Bounces",
            &mut q.glossy_bounces,
            scene.depths[1],
            "Maximum glossy bounces when Reflections is on",
        );
    });
    let transmission_unavailable = unless(
        q.refraction,
        "Turn on Refraction to set Transmission Bounces",
    );
    ui.gated_ui(transmission_unavailable, |ui| {
        bounce_row(
            ui,
            "Transmission Bounces",
            &mut q.transmission_bounces,
            scene.depths[2],
            "Maximum transmission bounces when Refraction is on",
        );
    });
    rows::check_d(
        ui,
        "Caustics",
        &mut q.caustics,
        d.caustics,
        "Trace focused light from reflective or refractive surfaces",
    );
}

fn bounce_row(ui: &mut Ui, label: &str, limit: &mut Option<u32>, scene: u32, tip: &str) {
    let before = limit.unwrap_or(scene);
    let mut value = before;
    form::rows::number_d(
        ui,
        label,
        &mut value,
        scene,
        form::Unit::Count,
        BOUNCES,
        tip,
    );
    if value != before {
        *limit = Some(value);
    }
}

fn simplify_rows(ui: &mut Ui, q: &mut Quality, d: Quality) {
    use form::{Unit, rows};
    rows::choice_d(
        ui,
        "Navigation Resolution",
        &mut q.navigation,
        &d.navigation,
        &NAVIGATION,
        "Set the fraction of viewport resolution rendered during movement. Auto lets Cycles start each new view coarse and sharpen it",
    );
    rows::number_d(
        ui,
        "Subdivision Cap",
        &mut q.subdivision_cap,
        d.subdivision_cap,
        Unit::Count,
        0..=MAX_LEVEL,
        "Limit mesh subdivision in the Cycles viewport",
    );
    rows::choice_d(
        ui,
        "Texture Size Cap",
        &mut q.texture_cap,
        &d.texture_cap,
        &TEXTURE_SIZES,
        "Limit the largest dimension of textures loaded by the Cycles viewport",
    );
}

fn quality_command(before: Quality, after: Quality) -> String {
    use std::fmt::Write as _;
    let mut line = COMMAND.to_owned();
    macro_rules! changed {
        ($field:ident, $name:literal) => {
            if before.$field != after.$field {
                let _ = write!(line, concat!(" ", $name, ":{}"), after.$field);
            }
        };
    }
    macro_rules! changed_bounces {
        ($field:ident, $name:literal) => {
            if before.$field != after.$field
                && let Some(value) = after.$field
            {
                let _ = write!(line, concat!(" ", $name, ":{}"), value);
            }
        };
    }
    changed!(samples, "samples");
    changed!(threshold, "noiseThreshold");
    changed!(denoise, "denoise");
    changed!(denoise_start_sample, "denoiseStartSample");
    changed!(shadows, "shadows");
    changed!(reflections, "reflections");
    changed!(refraction, "refraction");
    changed_bounces!(total_bounces, "totalBounces");
    changed_bounces!(diffuse_bounces, "diffuseBounces");
    changed_bounces!(glossy_bounces, "glossyBounces");
    changed_bounces!(transmission_bounces, "transmissionBounces");
    changed!(caustics, "caustics");
    if before.navigation != after.navigation
        && let Some((_, label)) = NAVIGATION
            .iter()
            .find(|(mode, _)| *mode == after.navigation)
    {
        let _ = write!(line, " navigationResolution:{label}");
    }
    changed!(subdivision_cap, "subdivisionCap");
    changed!(texture_cap, "textureCap");
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycles_view_settings_presets_replace_fields_and_edits_mark_custom() {
        let mut app = Operandi::empty();
        app.execute("operandi.view.cyclesSettings preset:fast");
        let fast = app.render_preferences.cycles_viewport;
        assert_eq!(fast.preset, Preset::Fast);
        assert_eq!(fast.quality.samples, 16);
        assert_eq!(fast.quality.threshold, 0.15);
        assert!(fast.quality.shadows && fast.quality.denoise);
        assert!(!fast.quality.reflections && !fast.quality.refraction && !fast.quality.caustics);
        assert_eq!(fast.quality.total_bounces, Some(2));
        assert_eq!(fast.quality.diffuse_bounces, Some(1));
        assert_eq!(fast.quality.glossy_bounces, Some(1));
        assert_eq!(fast.quality.transmission_bounces, Some(1));
        assert_eq!(fast.quality.subdivision_cap, 1);
        assert_eq!(fast.quality.texture_cap, 1024);
        assert_eq!(fast.quality.navigation, Navigation::Auto);

        let edited = Quality {
            samples: 30,
            navigation: Navigation::Sixteenth,
            ..fast.quality
        };
        app.execute(&quality_command(fast.quality, edited));
        assert_eq!(app.render_preferences.cycles_viewport.quality, edited);
        assert_eq!(
            app.render_preferences.cycles_viewport.preset,
            Preset::Custom
        );
        app.execute("operandi.view.cyclesSettings samples:16 navigationResolution:auto");
        assert_eq!(app.render_preferences.cycles_viewport.quality, fast.quality);
        assert_eq!(
            app.render_preferences.cycles_viewport.preset,
            Preset::Custom
        );
        app.execute("operandi.view.cyclesSettings preset:full");
        assert_eq!(app.render_preferences.cycles_viewport, Settings::default());
    }

    #[test]
    fn cycles_view_settings_reopen_with_older_and_partial_preferences() {
        use crate::settings::render_preferences::RenderPreferences;
        let mut app = Operandi::empty();
        let file = app.environment.paths().render_preferences();
        std::fs::write(&file, r#"{"version":1,"threads":3}"#).unwrap();
        let old = RenderPreferences::load(&file);
        assert_eq!(old.threads, 3);
        assert_eq!(old.cycles_viewport, Settings::default());

        std::fs::write(&file, r#"{"cycles_viewport":{"quality":{"samples":17}}}"#).unwrap();
        let partial = RenderPreferences::load(&file).cycles_viewport;
        assert_eq!(
            partial.quality,
            Quality {
                samples: 17,
                ..Quality::default()
            }
        );

        app.execute("operandi.view.cyclesSettings preset:fast samples:32 denoise:false textureCap:512 navigationResolution:1/8");
        let saved = app.render_preferences.cycles_viewport;
        assert_eq!(saved.quality.texture_cap, 512);
        assert_eq!(saved.quality.navigation, Navigation::Eighth);
        app.execute("operandi.view.cyclesSettings samples:100 noiseThreshold:NaN");
        assert_eq!(app.render_preferences.cycles_viewport, saved);
        assert_eq!(RenderPreferences::load(&file).cycles_viewport, saved);
        app.execute("operandi.view.cyclesSettings query:on");
        assert_eq!(
            serde_json::from_str::<Settings>(&app.status).unwrap(),
            saved
        );
    }

    #[test]
    fn cycles_view_settings_command_opens_the_options_tab_when_available() {
        let mut app = Operandi::empty();
        app.execute(COMMAND);
        assert_eq!(app.cycles_options_open(), operandi_cycles::available());
    }
}
