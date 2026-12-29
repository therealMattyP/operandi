//! Auto Fit (AA-30), in the timeline's Actions menu, and which actors' onion
//! skins show in which views (OS-11): preferences for every scene, saved per user in `action-preferences.json`.
use crate::Operandi;
use crate::prefs_file::PrefsFile;
use operandi_core::anim::actors::onion::OnionView;
use serde::{Deserialize, Serialize};

/// What the file holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct ActionPreferences {
    version: u32,
    auto_fit: bool,
    onion_view: OnionView,
}

impl Default for ActionPreferences {
    fn default() -> Self {
        Self {
            version: 1,
            auto_fit: false,
            onion_view: OnionView::default(),
        }
    }
}

impl PrefsFile for ActionPreferences {
    const INVALID: &'static str = "Invalid action preferences";
    fn valid(&self) -> bool {
        self.version == 1
    }
}

impl Operandi {
    /// Reads the preferences at launch and saves them when they change.
    pub(crate) fn keep_action_preferences(&mut self) {
        let path = self.environment.paths().action_preferences();
        let editor = &mut self.editor;
        let Some(saved) = &mut self.action_preferences else {
            let saved = ActionPreferences::load(&path);
            editor.action_auto_fit = saved.auto_fit;
            editor.onion_view = saved.onion_view;
            self.action_preferences = Some(saved);
            return;
        };
        let now = ActionPreferences {
            version: saved.version,
            auto_fit: editor.action_auto_fit,
            onion_view: editor.onion_view,
        };
        if *saved != now {
            *saved = now;
            if let Err(e) = saved.save(&path) {
                self.status = format!("Could not keep the action preferences: {e}");
            }
        }
    }
}
