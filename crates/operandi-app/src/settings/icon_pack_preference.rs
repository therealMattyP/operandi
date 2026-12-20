//! The chosen icon pack (controls/icon_packs.rs): saved in
//! `icon-pack.json`, used again at launch, and picked on Preferences >
//! Defaults > UI (Icon Pack and its folder buttons).
use crate::icon_packs::{current, list, select, valid_name, write_template};
use crate::prefs_file::PrefsFile;
use serde::{Deserialize, Serialize};

/// The saved choice (`icon-pack.json`): a pack name, or none (built-in).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct IconPackPreference {
    version: u8,
    pub pack: Option<String>,
}

impl IconPackPreference {
    pub fn new(pack: Option<String>) -> Self {
        Self { version: 1, pack }
    }
}

impl crate::prefs_file::PrefsFile for IconPackPreference {
    const INVALID: &'static str = "Invalid icon pack preference";
    fn valid(&self) -> bool {
        // version 0 is a file with no version field (the default).
        self.version <= 1 && self.pack.as_deref().is_none_or(valid_name)
    }
}

/// The name "New Pack from Built-in Icons" starts from.
const TEMPLATE_NAME: &str = "My Icons";

impl crate::Operandi {
    /// At launch: use the saved pack, or built-in when it is gone.
    pub(crate) fn load_icon_pack(&mut self) {
        let paths = self.environment.paths();
        let saved = IconPackPreference::load(&paths.icon_pack_preference());
        if let Err(error) = select(&paths.icon_packs(), saved.pack.as_deref()) {
            crate::log_ring::log_line!("{error}");
            self.status = error;
        }
    }

    /// Use `pack` (`None`: built-in), save the choice, report a failure.
    pub(crate) fn choose_icon_pack(&mut self, pack: Option<String>) {
        let paths = self.environment.paths();
        let chosen = select(&paths.icon_packs(), pack.as_deref());
        let saved = IconPackPreference::new(current()).save(&paths.icon_pack_preference());
        self.status = match (chosen, saved) {
            (Err(error), _) => error,
            (Ok(()), Err(error)) => format!("Icon pack changed; could not save it: {error}"),
            (Ok(()), Ok(())) => return,
        };
    }

    /// Preferences > Defaults > UI: the Icon Pack dropdown (UIC-113) and
    /// its folder actions, one full-width button row each (UIC-116).
    pub(crate) fn icon_pack_rows(&mut self, ui: &mut eframe::egui::Ui) {
        use crate::{form::rows, option_row};
        let folder = self.environment.paths().icon_packs();
        let mut names = list(&folder);
        let now = current();
        if let Some(now) = &now
            && !names.contains(now)
        {
            names.push(now.clone());
        }
        let options: Vec<(Option<String>, &str)> = std::iter::once((None, "Built-in"))
            .chain(names.iter().map(|n| (Some(n.clone()), n.as_str())))
            .collect();
        let mut choice = now.clone();
        rows::choice_d(
            ui,
            "Icon Pack",
            &mut choice,
            &None,
            &options,
            "Draw icons from your own pictures. A pack is a folder of SVG or PNG \
             files named like the built-in icons; icons it doesn't have stay built-in",
        );
        if option_row::button(ui, "Open Icon Packs Folder")
            .on_hover_text("Open Icon Packs Folder\nShow the folder your icon packs live in")
            .clicked()
        {
            let opened = std::fs::create_dir_all(&folder)
                .and_then(|()| crate::system_open::open(folder.as_os_str()));
            if let Err(error) = opened {
                self.status = format!("Could not open the icon packs folder: {error}");
            }
        }
        if option_row::button(ui, "New Pack from Built-in Icons")
            .on_hover_text(
                "New Pack from Built-in Icons\nCopy every built-in icon into a new pack \
                 to edit, and use it",
            )
            .clicked()
        {
            match write_template(&folder, TEMPLATE_NAME) {
                Ok(name) => choice = Some(name),
                Err(error) => self.status = format!("Could not make the icon pack: {error}"),
            }
        }
        let reload = now.is_some()
            && option_row::button(ui, "Reload Icon Pack")
                .on_hover_text(
                    "Reload Icon Pack\nRead the pack's pictures again after editing them",
                )
                .clicked();
        if choice != now || reload {
            self.choose_icon_pack(choice);
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choice_saves_and_rejects_paths() {
        let root =
            std::env::temp_dir().join(format!("operandi-icon-pack-pref-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("icon-pack.json");
        let pref = IconPackPreference::new(Some("Mine".into()));
        pref.save(&path).unwrap();
        assert_eq!(IconPackPreference::load(&path), pref);
        assert!(
            IconPackPreference::new(Some("a/b".into()))
                .save(&path)
                .is_err()
        );
        assert_eq!(IconPackPreference::default().pack, None);
        let _ = std::fs::remove_dir_all(root);
    }

    /// The app saves the choice, uses it again at launch, and Reset Panel
    /// on Defaults > UI goes back to built-in.
    #[test]
    fn the_app_keeps_the_choice_and_reset_goes_built_in() {
        let mut a = crate::Operandi::empty();
        let (packs, pref) = {
            let paths = a.environment.paths();
            (paths.icon_packs(), paths.icon_pack_preference())
        };
        let name = write_template(&packs, "Test Pack").unwrap();
        a.choose_icon_pack(Some(name.clone()));
        assert_eq!(current().as_deref(), Some(name.as_str()));
        let saved = IconPackPreference::load(&pref);
        assert_eq!(saved.pack.as_deref(), Some(name.as_str()));
        select(&packs, None).unwrap();
        a.load_icon_pack();
        assert_eq!(current().as_deref(), Some(name.as_str()), "relaunch");
        a.reset_page(crate::preferences::Page::Ui);
        assert_eq!(current(), None);
        let saved = IconPackPreference::load(&pref);
        assert_eq!(saved.pack, None);
        // A pack deleted between sessions: built-in, and the status says so.
        a.choose_icon_pack(Some(name.clone()));
        std::fs::remove_dir_all(packs.join(&name)).unwrap();
        a.load_icon_pack();
        assert_eq!(current(), None);
        assert!(a.status.contains("built-in"), "{}", a.status);
    }
}
