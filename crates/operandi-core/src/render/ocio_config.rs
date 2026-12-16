//! The OCIO config (RP-01, spec render-prefs-2026-12-16): which colour
//! config a scene uses. Preferences > Rendering > Default OCIO Config is
//! the one NEW scenes get; each scene keeps its own (`RenderSettings::
//! ocio_config`), saved with it.
//!
//! The choices are Jason's (RP-Q4, 2026-12-16): Standard (the plain sRGB
//! picture, what every scene used before), the ACES CG and ACES Studio
//! configs built into the OpenColorIO library (no files shipped), or any
//! config file. `$OCIO`, when set, wins over all of them.
//!
//! What a config changes today: the default display and view of every
//! Advanced view set to OCIO. It never changes the render's working space
//! or the numbers typed into materials (RP-Q5, measured 12-16: rendering
//! stays linear Rec.709; a config only adds colour spaces pictures can be
//! tagged with, which come later).
use serde::{Deserialize, Serialize};

/// The ACES CG config built into OpenColorIO, pinned so a saved scene
/// looks the same after the library gains a newer one.
pub const ACES_CG_URI: &str = "ocio://cg-config-v4.0.0_aces-v2.0_ocio-v2.5";
/// The ACES Studio config built into OpenColorIO (pinned likewise).
pub const ACES_STUDIO_URI: &str = "ocio://studio-config-v4.0.0_aces-v2.0_ocio-v2.5";

/// A scene's OCIO config. Saved (and typed in scripts) as a word:
/// `standard`, `aces-cg`, `aces-studio`, or a config file's path.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum OcioConfig {
    /// No config: the picture as drawn, plain sRGB.
    #[default]
    Standard,
    /// OpenColorIO's built-in ACES CG config.
    AcesCg,
    /// OpenColorIO's built-in ACES Studio config.
    AcesStudio,
    /// A config file (`.ocio`, `.ocioz`) or an `ocio://` built-in.
    Custom(String),
}

impl OcioConfig {
    /// The fixed choices, in the dropdown's order (Custom comes last, as
    /// "Custom File...").
    pub const BUILT_IN: [Self; 3] = [Self::Standard, Self::AcesCg, Self::AcesStudio];

    pub fn label(&self) -> String {
        match self {
            Self::Standard => "Standard (sRGB)".into(),
            Self::AcesCg => "ACES CG".into(),
            Self::AcesStudio => "ACES Studio".into(),
            Self::Custom(path) => {
                let name = std::path::Path::new(path)
                    .file_name()
                    .map_or(path.as_str(), |n| n.to_str().unwrap_or(path));
                format!("Custom: {name}")
            }
        }
    }

    /// The word saved and typed for it.
    pub fn word(&self) -> &str {
        match self {
            Self::Standard => "standard",
            Self::AcesCg => "aces-cg",
            Self::AcesStudio => "aces-studio",
            Self::Custom(path) => path,
        }
    }

    /// A word (any case for the built-in ones) back to a config; anything
    /// else is a custom config's path. Empty text is Standard.
    pub fn from_word(word: &str) -> Self {
        let w = word.trim();
        Self::BUILT_IN
            .into_iter()
            .find(|c| c.word().eq_ignore_ascii_case(w))
            .unwrap_or_else(|| {
                if w.is_empty() {
                    Self::Standard
                } else {
                    Self::Custom(w.to_owned())
                }
            })
    }

    pub fn is_standard(&self) -> bool {
        *self == Self::Standard
    }

    /// What OpenColorIO loads: a file path or an `ocio://` URI. `None` for
    /// Standard, which needs no config.
    pub fn source(&self) -> Option<&str> {
        match self {
            Self::Standard => None,
            Self::AcesCg => Some(ACES_CG_URI),
            Self::AcesStudio => Some(ACES_STUDIO_URI),
            Self::Custom(path) => Some(path),
        }
    }
}

impl From<String> for OcioConfig {
    fn from(word: String) -> Self {
        Self::from_word(&word)
    }
}

impl From<OcioConfig> for String {
    fn from(config: OcioConfig) -> Self {
        config.word().to_owned()
    }
}

/// `$OCIO` when it names a config: it wins over every scene and the
/// preference (RP-01 "`$OCIO` keeps winning when set").
pub fn environment() -> Option<String> {
    std::env::var("OCIO")
        .ok()
        .filter(|path| !path.trim().is_empty())
}

/// The config `scene_config` draws with once `$OCIO` (`env`) is taken
/// into account: what OpenColorIO loads, `None` for the plain picture.
pub fn effective_source(scene_config: &OcioConfig, env: Option<&str>) -> Option<String> {
    env.map(str::to_owned)
        .or_else(|| scene_config.source().map(str::to_owned))
}

/// The `item.channel scene:true` name of the scene's OCIO config.
pub const CHANNEL: &str = "ocioConfig";

/// `item.channel scene:true name:ocioConfig value:?`: the scene's config
/// word. `None` for any other channel or target.
pub(crate) fn channel_get(
    scene: &crate::Scene,
    target: crate::channels::Target,
    name: &str,
) -> Option<crate::Result<String>> {
    (target == crate::channels::Target::Scene && name.eq_ignore_ascii_case(CHANNEL))
        .then(|| Ok(scene.render.ocio_config.word().to_owned()))
}

/// `item.channel scene:true name:ocioConfig value:<word or path>`: one
/// "Render Settings" undo step. Refuses the config the scene already has.
pub(crate) fn channel_command(
    scene: &crate::Scene,
    target: crate::channels::Target,
    name: &str,
    value: &str,
) -> Option<crate::Result<crate::Command>> {
    if target != crate::channels::Target::Scene || !name.eq_ignore_ascii_case(CHANNEL) {
        return None;
    }
    let config = OcioConfig::from_word(value);
    Some(if config == scene.render.ocio_config {
        Err(format!("The scene already uses {}", config.label()))
    } else {
        let mut render = scene.render.clone();
        render.ocio_config = config;
        Ok(crate::Command::SetRenderSettings(render))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::channels::{Target, get, set};
    use crate::{Command, Editor};

    #[test]
    fn new_scenes_take_the_preference_and_saves_keep_the_scene_s_own() {
        let factory = crate::user_defaults::current();
        let standard = crate::persistence::encode(&crate::Scene::default()).unwrap();
        crate::user_defaults::set_current(crate::user_defaults::UserDefaults {
            ocio_config: OcioConfig::AcesCg,
            ..factory.clone()
        });
        let mut e = Editor::default();
        e.scene.use_new_scene_render_settings();
        crate::user_defaults::set_current(factory);
        assert_eq!(e.scene.render.ocio_config, OcioConfig::AcesCg);
        let bytes = crate::persistence::encode(&e.scene).unwrap();
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(json["version"], 138);
        assert_eq!(
            crate::persistence::decode(&bytes)
                .unwrap()
                .render
                .ocio_config,
            OcioConfig::AcesCg
        );
        // A Standard scene writes no field and keeps its older number.
        let plain: serde_json::Value = serde_json::from_slice(&standard).unwrap();
        assert!(plain["version"].as_u64().unwrap() < 138);
        assert!(!String::from_utf8_lossy(&standard).contains("ocio_config"));
    }

    #[test]
    fn item_channel_sets_reads_and_undoes_the_scene_s_config() {
        let mut e = Editor::default();
        let before = e.scene.clone();
        assert_eq!(get(&e.scene, Target::Scene, CHANNEL).unwrap(), "standard");
        set(&mut e, Target::Scene, CHANNEL, "aces-studio").unwrap();
        assert_eq!(
            get(&e.scene, Target::Scene, CHANNEL).unwrap(),
            "aces-studio"
        );
        assert!(
            set(&mut e, Target::Scene, CHANNEL, "ACES-STUDIO").is_err(),
            "no-op"
        );
        set(&mut e, Target::Scene, CHANNEL, "/configs/show.ocio").unwrap();
        assert_eq!(
            e.scene.render.ocio_config,
            OcioConfig::Custom("/configs/show.ocio".into())
        );
        e.dispatch(Command::Undo).unwrap();
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(e.scene, before);
    }

    #[test]
    fn words_round_trip_and_unknown_words_are_custom_paths() {
        for c in OcioConfig::BUILT_IN {
            assert_eq!(OcioConfig::from_word(c.word()), c);
        }
        assert_eq!(OcioConfig::from_word("ACES-CG"), OcioConfig::AcesCg);
        assert_eq!(OcioConfig::from_word(""), OcioConfig::Standard);
        let custom = OcioConfig::from_word("/configs/studio.ocio");
        assert_eq!(custom, OcioConfig::Custom("/configs/studio.ocio".into()));
        assert_eq!(custom.label(), "Custom: studio.ocio");
        let json = serde_json::to_string(&OcioConfig::AcesStudio).unwrap();
        assert_eq!(json, "\"aces-studio\"");
        assert_eq!(
            serde_json::from_str::<OcioConfig>("\"standard\"").unwrap(),
            OcioConfig::Standard
        );
    }

    #[test]
    fn ocio_wins_and_standard_needs_no_config() {
        assert_eq!(effective_source(&OcioConfig::Standard, None), None);
        assert_eq!(
            effective_source(&OcioConfig::AcesCg, None).as_deref(),
            Some(ACES_CG_URI)
        );
        assert_eq!(
            effective_source(&OcioConfig::AcesCg, Some("/env.ocio")).as_deref(),
            Some("/env.ocio")
        );
    }
}
