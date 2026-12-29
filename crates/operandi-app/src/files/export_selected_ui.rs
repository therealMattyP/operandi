//! Export Selected Layers… (Items list right-click menu): the dialog, the
//! save panel and the `operandi.item.exportSelected` command. What goes
//! into the file is core's (`interchange::export_selected`, spec
//! export-selected-layers).
//!
//! Built like the OBJ import dialog: title is the command without "…"
//! (UIC-81), every row has a tooltip (UIC-82), values come back as last
//! OK'd (UIC-95), and OK runs the command line (UIC-96, UIC-220). The
//! starting values and the question before replacing files are Operandi's
//! own (the spec leaves them open).
use crate::*;
use operandi_core::command_args;
use operandi_core::interchange::export_selected::{self, SelectedOptions};
use operandi_core::interchange::{ExportFormat, SCRIPT_EXPORT_FORMATS};
use operandi_core::item_delete::NOTHING_SELECTED;
use std::path::Path;

/// The dialog's title (UIC-81).
const TITLE: &str = "Export Selected Layers";
/// A placeholder name, like `operandi.obj.import`.
pub(crate) const COMMAND: &str = "operandi.item.exportSelected";
/// How many existing files the replace question names.
const NAMED_FILES: usize = 5;

/// What the dialog asked for, waiting for a file or folder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Asked {
    pub(crate) format: ExportFormat,
    pub(crate) options: SelectedOptions,
}

/// The open dialog: the settings, or the question before replacing files.
pub(crate) enum ExportSelectedDialog {
    Settings(form::Dialog),
    Replace {
        form: form::Dialog,
        asked: Asked,
        folder: PathBuf,
    },
}

fn rows() -> Vec<form::Row> {
    use form::Row;
    let formats: Vec<&str> = SCRIPT_EXPORT_FORMATS.iter().map(|f| f.label()).collect();
    vec![
        Row::choice("format", "Format", &formats, 0).tip("The file type to write"),
        Row::check("allLayers", "Export All Layers", false).tip(
            "On: every mesh layer in the scene, whatever is selected. \
             Off: the selected items; one selected item brings its children \
             (except in OBJ), several bring only themselves",
        ),
        Row::check("separate", "Individual/Separate Files", false).tip(
            "On: one file per layer, named after it, in a folder you pick. \
             Off: everything in one file",
        ),
        Row::check(
            "justLayers",
            "Just Layers (No Children or Materials)",
            false,
        )
        .tip(
            "On: leaves out the children of a selected layer, the material \
             settings (polygons keep their material names), and the default \
             camera and light. Off: they are written",
        ),
    ]
}

/// The command line for `asked`, to `path` when it is known.
fn line(asked: Asked, path: Option<&Path>) -> String {
    let format = SCRIPT_EXPORT_FORMATS
        .iter()
        .position(|f| *f == asked.format)
        .unwrap_or(0);
    let o = asked.options;
    let mut line = format!(
        "{COMMAND} format:{} allLayers:{} separate:{} justLayers:{}",
        format_names()[format],
        o.all_layers,
        o.separate,
        o.just_layers
    );
    if let Some(path) = path {
        let path = operandi_core::command_record::quote(&path.to_string_lossy());
        line.push_str(&format!(" filename:{path}"));
    }
    line
}

/// `format:` values, in `SCRIPT_EXPORT_FORMATS` order.
fn format_names() -> &'static [&'static str] {
    let operandi_core::command_registry::ArgType::Choice(names) =
        operandi_core::command_registry::EXPORT_FORMATS
    else {
        unreachable!("EXPORT_FORMATS is a choice")
    };
    names
}

fn asked(values: &form::Values) -> Asked {
    Asked {
        format: SCRIPT_EXPORT_FORMATS
            .get(values.choice("format"))
            .copied()
            .unwrap_or(ExportFormat::Obj),
        options: SelectedOptions {
            all_layers: values.bool("allLayers"),
            separate: values.bool("separate"),
            just_layers: values.bool("justLayers"),
        },
    }
}

impl Operandi {
    /// `operandi.item.exportSelected`: bare, the dialog; without a
    /// filename, the save or folder panel; else it writes.
    pub(crate) fn export_selected_canonical(&mut self, args: &[String]) -> bool {
        if !args
            .first()
            .is_some_and(|a| a.eq_ignore_ascii_case(COMMAND))
        {
            return false;
        }
        if let Err(e) = self.run_export_selected(&args[1..]) {
            self.status = e;
        }
        true
    }

    fn run_export_selected(&mut self, args: &[String]) -> std::result::Result<(), String> {
        if args.is_empty() {
            if !self.has_modal() {
                self.export_selected = Some(ExportSelectedDialog::Settings(
                    self.form_dialog(TITLE, rows()),
                ));
            }
            return Ok(());
        }
        let bound = command_args::bind(
            COMMAND,
            args,
            &["filename", "format", "allLayers", "separate", "justLayers"],
        )?;
        let flag = |i: usize, key: &str| match bound[i] {
            Some(v) => command_args::boolean(key, v),
            None => Ok(false),
        };
        let options = SelectedOptions {
            all_layers: flag(2, "allLayers")?,
            separate: flag(3, "separate")?,
            just_layers: flag(4, "justLayers")?,
        };
        let said = bound[0]
            .filter(|_| !options.separate)
            .and_then(operandi_core::interchange::export_format_of_path);
        let format = match (bound[1], said) {
            (Some(name), said) => {
                let named =
                    SCRIPT_EXPORT_FORMATS[command_args::choice("format", name, format_names())?];
                if said.is_some_and(|s| s.extension() != named.extension()) {
                    return Err(format!(
                        "{COMMAND}: format:{name} doesn't match the file name"
                    ));
                }
                named
            }
            (None, Some(said)) => said,
            (None, None) => return Err(format!("{COMMAND} needs a format:")),
        };
        let asked = Asked { format, options };
        match bound[0] {
            Some(path) => self.export_layers_to(asked, Path::new(path)),
            None => self.ask_export_selected_place(asked),
        }
        Ok(())
    }

    /// The save panel, or the folder panel for separate files.
    fn ask_export_selected_place(&mut self, asked: Asked) {
        if self.has_modal() {
            return;
        }
        // Said before a panel opens, not after a name was picked.
        if !asked.options.all_layers && self.editor.scene.selected_items().is_empty() {
            self.status = NOTHING_SELECTED.into();
            return;
        }
        let (folder, name) = file_chooser::split(&self.export_dialog_default(asked.format));
        let request = if asked.options.separate {
            file_chooser::Choose::Folder {
                folder,
                title: TITLE,
            }
        } else {
            file_chooser::Choose::Export {
                folder,
                name,
                format: asked.format,
            }
        };
        if !self.choose(request, file_chooser::Purpose::ExportSelected(asked)) {
            self.status = format!("{COMMAND} needs a filename: here");
        }
    }

    /// The panel's answer. A save panel has asked about replacing its file;
    /// a folder panel can't know the names, so that is asked here.
    pub(crate) fn export_selected_chosen(&mut self, asked: Asked, path: PathBuf) {
        let scene = &self.editor.scene;
        let existing: Vec<String> = export_selected::files(
            scene,
            &scene.selected_items(),
            &path,
            asked.format,
            asked.options,
        )
        .unwrap_or_default()
        .into_iter()
        .filter(|f| asked.options.separate && f.path.exists())
        .filter_map(|f| Some(f.path.file_name()?.to_string_lossy().into_owned()))
        .collect();
        if existing.is_empty() {
            self.execute(&line(asked, Some(&path)));
            return;
        }
        let mut names = existing[..existing.len().min(NAMED_FILES)].join(", ");
        if existing.len() > NAMED_FILES {
            names.push_str(&format!(" and {} more", existing.len() - NAMED_FILES));
        }
        let message = format!("Replace {} existing file(s)? {names}", existing.len());
        self.export_selected = Some(ExportSelectedDialog::Replace {
            form: form::Dialog::confirm(TITLE, &message),
            asked,
            folder: path,
        });
    }

    fn export_layers_to(&mut self, asked: Asked, path: &Path) {
        operandi_core::interchange::set_file_info(self.defaults_preferences.file_info());
        let scene = self
            .editor
            .evaluated(operandi_core::evaluate::Purpose::Final);
        let selected = self.editor.scene.selected_items();
        let result =
            export_selected::export_layers(&scene, &selected, path, asked.format, asked.options);
        self.status = match result {
            Ok(report) => {
                let file = path.file_name().unwrap_or(path.as_os_str());
                let place = if asked.options.separate {
                    format!("{} file(s) in {}", report.files, file.to_string_lossy())
                } else {
                    file.to_string_lossy().into_owned()
                };
                let mut status = format!(
                    "Exported {} item(s), {} polygon(s) to {place}",
                    report.items, report.polygons
                );
                for note in &report.notes {
                    status.push_str(&format!(" · {note}"));
                }
                status
            }
            Err(e) => format!("{TITLE}: {e}"),
        };
    }

    /// One frame of the open dialog.
    pub(crate) fn export_selected_dialog(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.export_selected.take() else {
            return;
        };
        let form = match &mut dialog {
            ExportSelectedDialog::Settings(form) | ExportSelectedDialog::Replace { form, .. } => {
                form
            }
        };
        match (self.show_form(ctx, form), dialog) {
            (form::Outcome::Cancel, _) => self.status = "Export canceled".into(),
            (form::Outcome::Ok, ExportSelectedDialog::Settings(form)) => {
                self.remember_form(&form);
                self.execute(&line(asked(&form.values), None));
                ctx.request_repaint();
            }
            (form::Outcome::Ok, ExportSelectedDialog::Replace { asked, folder, .. }) => {
                self.execute(&line(asked, Some(&folder)));
                ctx.request_repaint();
            }
            (_, dialog) => self.export_selected = Some(dialog),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "operandi-export-selected-ui-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Two boxes, Left (selected) and Right.
    fn app() -> Operandi {
        let mut a = Operandi::empty();
        a.initialize_new_document();
        a.run(Command::NewMesh);
        let meshes = a.editor.scene.items.iter_mut().filter(|i| i.is_mesh());
        for (item, name) in meshes.zip(["Left", "Right"]) {
            item.name = name.into();
            item.mesh = operandi_core::Mesh::box_mesh(glam::DVec3::ZERO, glam::DVec3::ONE, 1)
                .unwrap()
                .into();
        }
        let left = a.editor.scene.items.iter().find(|i| i.name == "Left");
        let left = left.map(|i| i.id);
        a.editor.scene.select_item(left);
        a
    }

    #[test]
    fn the_dialogs_line_reads_back_as_the_same_choice() {
        let mut form = form::Dialog::with_defaults(TITLE, rows());
        form.values.set("separate", form::Value::Bool(true));
        let asked = asked(&form.values);
        assert_eq!(asked.format, ExportFormat::Obj);
        let line = line(asked, Some(Path::new("/tmp/a folder")));
        assert!(line.contains("separate:true justLayers:false"), "{line}");
        assert!(operandi_core::command_registry::find_line(&line).is_some());
    }

    #[test]
    fn the_bare_command_opens_the_dialog_and_changes_nothing() {
        let mut a = app();
        let before = a.editor.scene.clone();
        a.execute(COMMAND);
        assert!(matches!(
            a.export_selected,
            Some(ExportSelectedDialog::Settings(_))
        ));
        assert_eq!(a.open_dialog(), Some("Export Selected Layers"));
        assert_eq!(a.editor.scene, before);
    }

    #[test]
    fn a_filename_writes_only_the_selection() {
        let mut a = app();
        let path = scratch("one").join("left.obj");
        a.execute(&format!("{COMMAND} filename:{{{}}}", path.display()));
        assert!(
            a.status.starts_with("Exported 1 item(s), 6"),
            "{}",
            a.status
        );
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("o Left") && !text.contains("o Right"));
        assert_eq!(a.path, None, "exporting doesn't rename the scene");
    }

    #[test]
    fn nothing_selected_says_so_before_any_panel() {
        let mut a = app();
        a.chooser = Some(|_| panic!("no panel"));
        a.editor.scene.select_item(None);
        a.execute(&format!("{COMMAND} format:obj"));
        assert_eq!(a.status, NOTHING_SELECTED);
    }

    #[test]
    fn separate_files_ask_before_replacing() {
        static FOLDER: Mutex<Option<PathBuf>> = Mutex::new(None);
        let dir = scratch("separate");
        *FOLDER.lock().unwrap() = Some(dir.clone());
        let mut a = app();
        a.chooser = Some(|request| {
            assert!(matches!(request, file_chooser::Choose::Folder { .. }));
            FOLDER.lock().unwrap().clone()
        });
        let line = format!("{COMMAND} format:stl separate:true allLayers:true");
        a.execute(&line);
        assert!(a.status.contains("2 file(s)"), "{}", a.status);
        assert!(dir.join("Left.stl").exists() && dir.join("Right.stl").exists());
        a.execute(&line);
        assert!(matches!(
            a.export_selected,
            Some(ExportSelectedDialog::Replace { .. })
        ));
    }
}
