//! Export All Forms / Import Forms (Jason, 2026-12-22): every form the
//! user made or changed (menus, tool bars, toolbox tabs, pies, their rows
//! and button stacks), the Library's groups and the custom icon files the
//! forms wear, in one JSON file for safe keeping, and read back.
//!
//! - `operandi.form.exportAll [filename:]`: without a file name a save
//!   panel opens in the data folder's Saved Forms folder.
//! - `operandi.form.importAll [filename:] [onClash:]`: each form in the
//!   file becomes the user's copy. Where the user already has a different
//!   copy of a form, `ask` (the default) asks first: **Replace** takes the
//!   file's, **Keep Mine** skips those forms. Groups are merged by name.
//!   Shipped forms are never written (UIC-216); an imported copy sits over
//!   one as any edit does, and Revert still drops it.
use super::*;
use std::path::Path;

/// The forms file's version.
const FILE_VERSION: u32 = 1;
/// What a forms file says it is, so another JSON file isn't mistaken for
/// one.
const KIND: &str = "operandi-forms";
/// The file name Export All suggests.
const DEFAULT_NAME: &str = "operandi-forms.json";

/// One Export All Forms file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct FormsFile {
    pub kind: String,
    pub version: u32,
    /// The user's forms, each whole (rows and button stacks inside).
    pub forms: Vec<Form>,
    /// The Library's groups.
    #[serde(default)]
    pub groups: Vec<Group>,
    /// Custom icon files, by name, base64 (as Export Pie carries them); a
    /// control names one as `embedded:<name>`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub icons: BTreeMap<String, String>,
}

/// An Import Forms waiting for the user's answer: these forms differ from
/// the user's own copies.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PendingImport {
    pub path: PathBuf,
    pub clashes: Vec<String>,
}

/// Reads a forms file: its kind and version, every form readable, ids
/// unique.
pub(crate) fn read_forms_file(text: &str) -> std::result::Result<FormsFile, String> {
    // The kind first, so a single saved form or a pie file is named as
    // the wrong kind of file rather than as a parse error.
    let value: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if value.get("kind").and_then(|k| k.as_str()) != Some(KIND) {
        return Err("not a file saved with Export All Forms".into());
    }
    let file: FormsFile = serde_json::from_value(value).map_err(|e| e.to_string())?;
    if file.version != FILE_VERSION {
        return Err(format!(
            "forms file version {} (this build reads {FILE_VERSION})",
            file.version
        ));
    }
    let mut ids = std::collections::BTreeSet::new();
    for f in &file.forms {
        if f.version != cf::FORM_VERSION {
            return Err(format!("{}: form version {}", f.id, f.version));
        }
        if f.id.trim().is_empty() || crate::form::inline_path::is_inline(&f.id) {
            return Err(format!("a form in the file has a bad id \"{}\"", f.id));
        }
        f.check()?;
        if !ids.insert(f.id.clone()) {
            return Err(format!("{} is in the file twice", f.id));
        }
    }
    Ok(file)
}

impl Operandi {
    /// The data folder's Saved Forms folder (Save Form's default too).
    fn saved_forms_folder(&self) -> PathBuf {
        self.environment.paths().data_root().join("Saved Forms")
    }

    /// The forms file for what the user has now.
    pub(crate) fn forms_file(&self) -> FormsFile {
        let mut forms: Vec<Form> = self.forms.user_forms().cloned().collect();
        forms.sort_by(|a, b| a.id.cmp(&b.id));
        let icons = crate::form_icons::embed_icons(&mut forms);
        FormsFile {
            kind: KIND.into(),
            version: FILE_VERSION,
            forms,
            groups: self.form_editor.groups.clone(),
            icons,
        }
    }

    /// `operandi.form.exportAll`.
    pub(super) fn form_run_export_all(
        &mut self,
        name: &str,
        rest: &str,
    ) -> std::result::Result<String, String> {
        let a = bound(name, rest, &["filename"])?;
        if let Some(path) = a[0].clone().filter(|p| !p.trim().is_empty()) {
            return self.export_forms_to(Path::new(path.trim()));
        }
        let folder = self.saved_forms_folder();
        let _ = std::fs::create_dir_all(&folder);
        if self.choose(
            crate::file_chooser::Choose::FormsFile {
                folder: folder.clone(),
                name: Some(DEFAULT_NAME.into()),
            },
            crate::file_chooser::Purpose::ExportForms,
        ) {
            return Ok("Export All Forms: choose where to save".into());
        }
        // No file panel (tests, headless): the Saved Forms folder.
        self.export_forms_to(&folder.join(DEFAULT_NAME))
    }

    fn export_forms_to(&mut self, path: &Path) -> std::result::Result<String, String> {
        let file = self.forms_file();
        if file.forms.is_empty() && file.groups.is_empty() {
            return Err("You haven't changed or made any forms yet; nothing to export".into());
        }
        if let Some(folder) = path.parent()
            && !folder.as_os_str().is_empty()
        {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())? + "\n";
        std::fs::write(path, text).map_err(|e| format!("Couldn't save {}: {e}", path.display()))?;
        Ok(format!(
            "Exported {} form{} to {}",
            file.forms.len(),
            if file.forms.len() == 1 { "" } else { "s" },
            path.display()
        ))
    }

    /// `operandi.form.importAll`.
    pub(super) fn form_run_import_all(
        &mut self,
        name: &str,
        rest: &str,
    ) -> std::result::Result<String, String> {
        let a = bound(name, rest, &["filename", "onClash"])?;
        let Some(path) = a[0].clone().filter(|p| !p.trim().is_empty()) else {
            let folder = self.saved_forms_folder();
            let _ = std::fs::create_dir_all(&folder);
            if self.choose(
                crate::file_chooser::Choose::FormsFile { folder, name: None },
                crate::file_chooser::Purpose::ImportForms,
            ) {
                return Ok("Import Forms: choose a forms file".into());
            }
            return Err("Give filename: (a file written by Export All Forms)".into());
        };
        let on_clash = a[1].as_deref().unwrap_or("ask").to_ascii_lowercase();
        self.import_forms_from(Path::new(path.trim()), &on_clash)
    }

    /// Reads a forms file and makes its forms the user's copies.
    /// `on_clash`: ask, replace or keep (the user's own copies).
    fn import_forms_from(
        &mut self,
        path: &Path,
        on_clash: &str,
    ) -> std::result::Result<String, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("Couldn't read {}: {e}", path.display()))?;
        let file = read_forms_file(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut forms = file.forms.clone();
        // A clash: the user has their own copy, and it isn't the file's.
        let clashes: Vec<String> = forms
            .iter()
            .filter(|f| self.forms.is_changed(&f.id) && self.forms.get(&f.id) != Some(*f))
            .map(|f| f.id.clone())
            .collect();
        let keep = match on_clash {
            "ask" if !clashes.is_empty() => {
                let n = clashes.len();
                self.form_editor.import = Some(PendingImport {
                    path: path.to_path_buf(),
                    clashes,
                });
                return Ok(format!(
                    "Import Forms: {n} of your forms differ from the file's; replace them or keep yours?"
                ));
            }
            "ask" | "replace" => Vec::new(),
            "keep" => clashes,
            other => return Err(format!("onClash: {other} isn't ask, replace or keep")),
        };
        forms.retain(|f| !keep.contains(&f.id));
        // The file's icons go into this user's icons folder (UIC-314).
        crate::form_icons::unpack_icons(self, &mut forms, &file.icons)?;
        let mut added = 0;
        for f in forms {
            self.forms.save(f)?;
            added += 1;
        }
        self.merge_form_groups(&file.groups)?;
        let kept = if keep.is_empty() {
            String::new()
        } else {
            format!("; kept {} of yours", keep.len())
        };
        Ok(format!(
            "Imported {added} form{} from {}{kept}",
            if added == 1 { "" } else { "s" },
            path.display()
        ))
    }

    /// The file's groups added to the user's: a group of the same name
    /// gains the file's forms, a new one is added.
    fn merge_form_groups(&mut self, groups: &[Group]) -> std::result::Result<(), String> {
        if groups.is_empty() {
            return Ok(());
        }
        for g in groups {
            match self
                .form_editor
                .groups
                .iter_mut()
                .find(|m| m.name == g.name)
            {
                Some(mine) => {
                    for f in &g.forms {
                        if !mine.forms.contains(f) {
                            mine.forms.push(f.clone());
                        }
                    }
                }
                None => self.form_editor.groups.push(g.clone()),
            }
        }
        self.save_form_groups()
    }

    /// A save or open panel for Export All / Import Forms answered.
    pub(crate) fn forms_file_chosen(&mut self, export: bool, path: PathBuf) {
        let verb = if export { "exportAll" } else { "importAll" };
        self.execute(&format!(
            "operandi.form.{verb} filename:{}",
            word(&path.to_string_lossy())
        ));
    }

    /// Import Forms' question (UIC-97's confirmation frame): Replace takes
    /// the file's forms, Keep Mine skips the ones that differ, Cancel
    /// imports nothing. Each button runs the line with its answer.
    pub(crate) fn forms_import_dialog(&mut self, ctx: &Context) {
        let Some(pending) = self.form_editor.import.clone() else {
            return;
        };
        let mut answer: Option<&str> = None;
        let mut cancel = false;
        crate::dialog_place::modal(ctx, Id::new("Import Forms")).show(ctx, |ui| {
            ui.set_width(400.);
            ui.heading("Import Forms");
            ui.label(format!(
                "You have your own, different copies of: {}.",
                pending.clashes.join(", ")
            ));
            ui.label("Replace uses the file's; Keep Mine leaves yours and imports the rest.");
            ui.add_space(6.);
            ui.horizontal(|ui| {
                if ui.button("Replace").clicked() {
                    answer = Some("replace");
                }
                if ui.button("Keep Mine").clicked() {
                    answer = Some("keep");
                }
                if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    cancel = true;
                }
            });
        });
        if cancel {
            self.form_editor.import = None;
            self.status = "Import Forms cancelled".into();
        } else if let Some(answer) = answer {
            self.form_editor.import = None;
            self.execute(&format!(
                "operandi.form.importAll {} onClash:{answer}",
                word(&pending.path.to_string_lossy())
            ));
        }
    }
}
