//! Preferences > Rendering > Renderer Libraries: the folder of each
//! library a renderer kit needs the user to install separately (Arnold's
//! for the Arnold kit; `[[hydra.library]]`, core `kit_hydra`). Saved per
//! user in `kit-library-preferences.json`; an empty entry means "find it
//! in the usual places". `operandi.kit.libraryFolder` sets one, so the
//! window, scripts and the bridge share one path (UIC-164).
use crate::prefs_file::PrefsFile;
use crate::unavailable::Gate;
use eframe::egui;
use operandi_core::kits::kit_hydra::{self, LibraryCheck};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The command behind the section's buttons.
pub(crate) const COMMAND: &str = "operandi.kit.libraryFolder";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct KitLibraryPreferences {
    version: u8,
    /// Chosen folders by the library's `pref` key; absent: automatic.
    pub folders: BTreeMap<String, PathBuf>,
}
impl Default for KitLibraryPreferences {
    fn default() -> Self {
        Self {
            version: 1,
            folders: BTreeMap::new(),
        }
    }
}
impl PrefsFile for KitLibraryPreferences {
    const INVALID: &'static str = "Invalid renderer library preference";
    fn valid(&self) -> bool {
        self.version == 1
    }
}

/// What the row shows as the folder.
fn folder_text(check: &LibraryCheck) -> String {
    match &check.folder {
        Some(f) => f.display().to_string(),
        None => "(not found)".into(),
    }
}

/// The note under a library's rows: its version, or what's wrong.
fn check_note(check: &LibraryCheck) -> String {
    let name = &check.decl.name;
    if let Some(problem) = &check.problem {
        return format!(
            "{problem} The {} kit's renderers are left out until then.",
            check.kit_name
        );
    }
    let found = match &check.version {
        Some(v) => format!("{name} {v}"),
        None => format!("{name} (version unknown)"),
    };
    let how = if check.automatic {
        "found automatically"
    } else {
        "chosen"
    };
    match &check.warning {
        Some(w) => format!("{found}, {how}. {w}"),
        None => {
            format!("{found}, {how}; the {} kit uses it.", check.kit_name)
        }
    }
}

impl crate::Operandi {
    /// Preferences > Rendering > Renderer Libraries (UIC-116: a field's
    /// buttons on the rows under it; UIC-03: "..." on buttons that ask).
    pub(crate) fn kit_library_preferences_ui(&mut self, ui: &mut egui::Ui) {
        use crate::form::rows;
        let checks = kit_hydra::library_checks();
        let gettable = self.gettable_kits();
        let get = &self.kit_manager.get;
        let (busy, progress, last) = (
            get.busy() || self.kit_manager.updates.busy(),
            get.progress.clone(),
            get.last.clone(),
        );
        let mut run = None;
        rows::section(ui, "Renderer Libraries", false, |ui| {
            if checks.is_empty() {
                rows::note(
                    ui,
                    "Renderer kits that need software you install yourself (the Arnold kit \
                     needs Arnold) show its folder here once they're on.",
                );
            }
            for c in &checks {
                let label = format!("{} Folder", c.decl.name);
                rows::status(!c.automatic);
                rows::value(ui, &label, &folder_text(c)).on_hover_text(format!(
                    "Where {} is installed: the folder with {}",
                    c.decl.name,
                    c.decl.file_here().unwrap_or("its library")
                ));
                let pref = &c.decl.pref;
                // UIC-116: repeated labels sit under their own fields, so
                // their widget identities must distinguish each library.
                let key = format!("kit-library:{}:{pref}", c.kit_id);
                if rows::button_with_key(ui, &format!("{key}:choose"), "Choose...")
                    .on_hover_text(format!("Pick the folder {} is installed in", c.decl.name))
                    .clicked()
                {
                    run = Some(format!("{COMMAND} pref:{pref}"));
                }
                ui.gated_ui(
                    crate::unavailable::unless(!c.automatic, "Already found automatically"),
                    |ui| {
                        if rows::button_with_key(ui, &format!("{key}:automatic"), "Automatic")
                            .on_hover_text("Find it in the usual install places again")
                            .clicked()
                        {
                            run = Some(format!("{COMMAND} pref:{pref} auto:true"));
                        }
                    },
                );
                rows::note(ui, &check_note(c));
            }
            if let Some(line) =
                get_kit_rows(ui, &gettable, busy, progress.as_deref(), last.as_deref())
            {
                run = Some(line);
            }
        });
        if let Some(line) = run {
            self.execute(&line);
        }
        self.kit_updates_ui(ui);
    }

    /// `operandi.kit.libraryFolder pref:<key> [path:<folder>] [auto:true]`:
    /// sets a renderer library's folder; with neither, asks for it.
    pub(crate) fn kit_library_folder_command(&mut self, rest: &str) {
        match self.kit_library_folder_result(rest) {
            Ok(m) => self.status = m,
            Err(m) => {
                self.status = m.clone();
                self.last_failure = Some(m);
            }
        }
    }

    fn kit_library_folder_result(&mut self, rest: &str) -> Result<String, String> {
        let tokens = crate::command::tokens(rest)?;
        let b = operandi_core::command_args::bind(COMMAND, &tokens, &["pref", "path", "auto"])?;
        let pref = b[0].ok_or(format!(
            "{COMMAND} needs pref:<key> (such as arnold_folder)"
        ))?;
        let checks = kit_hydra::library_checks();
        let index = checks
            .iter()
            .position(|c| c.decl.pref == pref)
            .ok_or(format!(
                "No kit that's on uses the library preference {pref}"
            ))?;
        let auto = b[2].is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1");
        match (b[1], auto) {
            (Some(_), true) => Err("Give path: or auto:true, not both".into()),
            (Some(path), false) => self.set_kit_library_folder(pref, Some(PathBuf::from(path))),
            (None, true) => self.set_kit_library_folder(pref, None),
            (None, false) => {
                let c = &checks[index];
                let folder = c
                    .folder
                    .clone()
                    .or_else(kit_hydra::home_folder)
                    .unwrap_or_default();
                let chooser = crate::file_chooser::Choose::Folder {
                    folder,
                    title: "Renderer Library Folder",
                };
                if self.choose(
                    chooser,
                    crate::file_chooser::Purpose::KitLibraryFolder(index),
                ) {
                    Ok(format!("Choose the folder {} is installed in", c.decl.name))
                } else {
                    Err(format!(
                        "No folder panel is available; use {COMMAND} pref:{pref} path:<folder>"
                    ))
                }
            }
        }
    }

    /// The folder panel's answer for library `index` of the checks.
    pub(crate) fn kit_library_folder_chosen(&mut self, index: usize, path: PathBuf) {
        let Some(pref) = kit_hydra::library_checks()
            .get(index)
            .map(|c| c.decl.pref.clone())
        else {
            return;
        };
        match self.set_kit_library_folder(&pref, Some(path)) {
            Ok(m) | Err(m) => self.status = m,
        }
    }

    /// Save `pref`'s folder (`None`: automatic) and load the kits again so
    /// the Hydra kit's helper gets the library.
    pub(crate) fn set_kit_library_folder(
        &mut self,
        pref: &str,
        folder: Option<PathBuf>,
    ) -> Result<String, String> {
        let path = self.environment.paths().kit_library_preferences();
        let mut prefs = KitLibraryPreferences::load(&path);
        match &folder {
            Some(f) => prefs.folders.insert(pref.to_owned(), f.clone()),
            None => prefs.folders.remove(pref),
        };
        prefs
            .save(&path)
            .map_err(|e| format!("Couldn't save the folder: {e}"))?;
        let problems = self.reload_kits();
        let check = kit_hydra::library_checks()
            .into_iter()
            .find(|c| c.decl.pref == pref);
        let mut message = match check {
            Some(c) => check_note(&c),
            None => "Folder saved".into(),
        };
        if !problems.is_empty() {
            message.push_str(&format!(" ({})", problems.join("; ")));
        }
        Ok(message)
    }
}

impl crate::Operandi {
    /// Every renderer library back to Automatic (Reset Panel on the
    /// Rendering page); the kits load again when any was chosen.
    pub(crate) fn reset_kit_library_folders(&mut self) -> std::io::Result<()> {
        let path = self.environment.paths().kit_library_preferences();
        let had_choices = !KitLibraryPreferences::load(&path).folders.is_empty();
        self.kit_manager.updates.reset()?;
        KitLibraryPreferences::default().save(&path)?;
        if had_choices {
            self.reload_kits();
        }
        Ok(())
    }
}

/// A kit Operandi can get, and whether it's here already.
struct Gettable {
    kit: &'static operandi_core::kits::kit_get::GettableKit,
    /// Installed: `Some(on)`.
    installed: Option<bool>,
}

impl crate::Operandi {
    /// The kits Get … Kit… offers, with whether each is installed and on.
    fn gettable_kits(&self) -> Vec<Gettable> {
        let paths = self.environment.paths();
        let mut state = operandi_core::kit_folder::KitState::read(&paths.kit_state());
        state.checked = self.kit_pythons.workers.checked();
        let found = operandi_core::kit_folder::discover(&paths.kits());
        operandi_core::kits::kit_get::GETTABLE
            .iter()
            .map(|kit| Gettable {
                kit,
                installed: found
                    .iter()
                    .find(|f| f.id() == kit.id)
                    .map(|f| state.is_on(f)),
            })
            .collect()
    }
}

/// Get … Kit… for each kit not installed yet (UIC-03: it ends in "…",
/// since it shows the Install Kit dialog; UIC-04: the tooltip says what
/// it downloads and that the renderer comes from its maker; UIC-117: it
/// greys out, with the reason, while a download runs). The command line
/// to run, if one was clicked.
fn get_kit_rows(
    ui: &mut egui::Ui,
    kits: &[Gettable],
    busy: bool,
    progress: Option<&str>,
    last: Option<&str>,
) -> Option<String> {
    use crate::form::rows;
    let mut run = None;
    for g in kits {
        let label = g.kit.label;
        match g.installed {
            Some(true) => continue,
            Some(false) => {
                rows::note(
                    ui,
                    &format!("The {label} kit is installed but off: turn it on in System > Kits…."),
                );
                continue;
            }
            None => {}
        }
        ui.gated_ui(crate::unavailable::unless(!busy, "A kit is downloading"), |ui| {
            let tip = format!(
                "Downloads the {label} kit for this computer from github.com/{} and installs it. \
                 It gets only the kit; you also need {}.",
                g.kit.repo, g.kit.needs
            );
            if rows::button(ui, &format!("Get {label} Kit…")).on_hover_text(tip).clicked() {
                run = Some(format!("{} id:{}", crate::kits::kit_get_ui::COMMAND, g.kit.id));
            }
        });
    }
    if let Some(text) = progress.or(last) {
        rows::note(ui, text);
    }
    run
}

/// The saved folders, for `kit_hydra` before kits load.
pub(crate) fn load_folders(paths: &crate::app_environment::AppPaths) -> BTreeMap<String, PathBuf> {
    KitLibraryPreferences::load(&paths.kit_library_preferences()).folders
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_round_trip() {
        let path = std::env::temp_dir().join(format!(
            "operandi-kit-library-prefs-{}.json",
            std::process::id()
        ));
        let mut p = KitLibraryPreferences::default();
        p.folders
            .insert("arnold_folder".into(), PathBuf::from("/opt/arnold"));
        p.save(&path).unwrap();
        assert_eq!(KitLibraryPreferences::load(&path), p);
        let _ = std::fs::remove_file(path);
    }
}
