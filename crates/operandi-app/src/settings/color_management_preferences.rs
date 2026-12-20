//! Preferences > Rendering > Color Management (RP-01, spec
//! render-prefs-2026-12-16): Default OCIO Config, the config new scenes
//! get (`operandi_core::ocio_config`). The scene's own config draws the
//! Advanced views set to OCIO; `$OCIO`, when set, wins over both.
//! Affect System Color Dialog (RP-06): sRGB or raw values for the
//! system colour dialog (`controls/os_color.rs`).
use crate::unavailable::Gate;
use eframe::egui;
use operandi_core::ocio_config::{self, OcioConfig};

/// One entry of the Default OCIO Config list.
#[derive(Clone, PartialEq)]
enum Pick {
    Config(OcioConfig),
    /// "Custom File...": opens the file panel.
    CustomFile,
}

/// `$OCIO`, read once: it doesn't change while the app runs.
fn environment() -> Option<&'static str> {
    static ENV: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    ENV.get_or_init(ocio_config::environment).as_deref()
}

impl crate::Operandi {
    /// The Color Management section of Preferences > Rendering.
    pub(crate) fn color_management_preferences(&mut self, ui: &mut egui::Ui) {
        use crate::form::rows;
        let now = self.render_preferences.default_ocio_config.clone();
        let mut options: Vec<(Pick, String)> = OcioConfig::BUILT_IN
            .into_iter()
            .map(|c| {
                let label = c.label();
                (Pick::Config(c), label)
            })
            .collect();
        if let OcioConfig::Custom(_) = &now {
            options.push((Pick::Config(now.clone()), now.label()));
        }
        options.push((Pick::CustomFile, "Custom File...".into()));
        let labelled: Vec<(Pick, &str)> = options
            .iter()
            .map(|(p, l)| (p.clone(), l.as_str()))
            .collect();
        let mut pick = Pick::Config(now.clone());
        let default = Pick::Config(OcioConfig::Standard);
        rows::section(ui, "Color Management", false, |ui| {
            // UIC-92: greyed in place, with its reason, while $OCIO wins.
            let reason = environment().map(|path| format!("$OCIO is set ({path}); it wins"));
            ui.gated_ui(
                crate::unavailable::unless(reason.is_none(), reason.as_deref().unwrap_or("")),
                |ui| {
                    // UIC-88 / UIC-113: a choice row with its status circle.
                    rows::choice_d(
                        ui,
                        "Default OCIO Config",
                        &mut pick,
                        &default,
                        &labelled,
                        "The colour config new scenes get. It sets the display and view of \
                         Advanced views set to OCIO. Standard: the plain sRGB picture. ACES CG \
                         and ACES Studio are built in. Each scene keeps the config it was made \
                         with.",
                    );
                },
            );
            // RP-06: on by default; a plain boolean pref (UIC-88 checkbox
            // row with its status circle).
            rows::check_d(
                ui,
                "Affect System Color Dialog",
                &mut self.render_preferences.affect_system_color_dialog,
                true,
                "On: the system colour dialog shows display (sRGB) values, as colour \
                 fields do. Off: it shows the raw linear numbers.",
            );
        });
        match pick {
            Pick::CustomFile => self.choose_default_ocio_config(),
            Pick::Config(c) if c != now => self.set_default_ocio_config(c),
            Pick::Config(_) => {}
        }
    }

    /// Custom File...: the file panel, starting where the current custom
    /// config is.
    fn choose_default_ocio_config(&mut self) {
        let folder = match &self.render_preferences.default_ocio_config {
            OcioConfig::Custom(path) => std::path::Path::new(path)
                .parent()
                .map(std::path::Path::to_path_buf)
                .filter(|p| p.is_dir()),
            _ => None,
        }
        .or_else(crate::backdrop_ui::dirs_home)
        .unwrap_or_default();
        if !self.choose(
            crate::file_chooser::Choose::OcioConfig { folder },
            crate::file_chooser::Purpose::DefaultOcioConfig,
        ) {
            self.status = "File panel unavailable".into();
        }
    }

    /// A config file picked from Custom File...
    pub(crate) fn default_ocio_config_chosen(&mut self, path: &std::path::Path) {
        self.set_default_ocio_config(OcioConfig::Custom(path.display().to_string()));
    }

    /// Saves the preference and hands it to new scenes.
    fn set_default_ocio_config(&mut self, config: OcioConfig) {
        self.render_preferences.default_ocio_config = config;
        if let Err(error) = crate::prefs_file::PrefsFile::save(
            &self.render_preferences,
            &self.environment.paths().render_preferences(),
        ) {
            self.status = format!("Preference changed; could not save it: {error}");
        }
        self.apply_user_defaults();
    }

    /// Once per frame: the config Advanced views set to OCIO draw with,
    /// `$OCIO` first, else the scene's.
    pub(crate) fn hand_viewport_ocio_config(&self) {
        crate::gpu::view_colour::set_config(ocio_config::effective_source(
            &self.editor.scene.render.ocio_config,
            environment(),
        ));
    }
}
