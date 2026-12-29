//! scene.* File menu commands (UIC-164/165): New, Save, Save As, Export,
//! Close, Close All and Import run these lines, so a script does what the
//! menu does. scene.open with a bare path stays in `execute` (its older
//! phrase "open <path>"); one in braces or quotes opens here.
use crate::*;
use operandi_core::command_args;
use operandi_core::interchange::export_items;
use operandi_core::interchange::{self, ExportFormat};

/// scene.saveAs `format:` values, in `command_registry::EXPORT_FORMATS`
/// order (core's table, shared with the headless runner).
pub(crate) const EXPORT_FORMATS: [ExportFormat; 22] =
    operandi_core::interchange::SCRIPT_EXPORT_FORMATS;

/// The export format a file name's extension names (.stl and .ply mean
/// their binary forms).
fn format_of_path(path: &str) -> Option<ExportFormat> {
    operandi_core::interchange::export_format_of_path(path)
}

/// The scene.saveAs line the Export menu entry runs.
#[cfg(test)] // File > Export's lines are in its form (menu.file.export)
pub(crate) fn export_line(format: ExportFormat) -> String {
    let index = EXPORT_FORMATS
        .iter()
        .position(|f| *f == format)
        .unwrap_or(0);
    let operandi_core::command_registry::ArgType::Choice(names) =
        operandi_core::command_registry::EXPORT_FORMATS
    else {
        unreachable!("EXPORT_FORMATS is a choice")
    };
    format!("scene.saveAs format:{} export:true", names[index])
}

/// scene.open's path when braces or quotes go round all of it (#2780).
/// Anything else is a bare path, which `execute` takes as typed: its
/// spaces, and any braces inside it, belong to the file's name.
fn grouped_path(line: &str, args: &[String]) -> Option<PathBuf> {
    let [value] = args else {
        return None;
    };
    let (_, typed) = line.trim().split_once(char::is_whitespace)?;
    let typed = typed.trim_start();
    let grouped = |s: &str| {
        s.len() > 1
            && ((s.starts_with('{') && s.ends_with('}'))
                || (s.starts_with('"') && s.ends_with('"')))
    };
    // The name in front of the value, in the typed text and in the token.
    let bare = |s: &str| match s.split_once(':') {
        Some((key, path)) if key.eq_ignore_ascii_case("filename") => path.to_owned(),
        _ => s.to_owned(),
    };
    grouped(&bare(typed)).then(|| PathBuf::from(bare(value)))
}

impl Operandi {
    pub(crate) fn file_canonical(&mut self, text: &str) -> bool {
        let Ok(args) = command::tokens(text) else {
            return false;
        };
        let Some(first) = args.first().map(|a| a.to_ascii_lowercase()) else {
            return false;
        };
        if (first == "scene.open" || first == "open") && args.len() == 1 {
            self.request_file(FileAction::Open);
            return true;
        }
        if (first == "scene.open" || first == "open")
            && let Some(path) = grouped_path(text, &args[1..])
        {
            self.request_open_path(path);
            return true;
        }
        if self.mdd_canonical(&first, &args[1..]) {
            return true;
        }
        if self.timeline_audio_canonical(&first, &args[1..]) {
            return true;
        }
        let name = match first.as_str() {
            "operandi.lwfile" => "operandi.lwFile",
            "scene.new" => "scene.new",
            "scene.save" => "scene.save",
            "scene.saveas" => "scene.saveAs",
            "scene.close" => "scene.close",
            "scene.closeall" => "scene.closeAll",
            "scene.importreference" => "scene.importReference",
            _ => return false,
        };
        if let Err(e) = self.file_command(name, &args[1..]) {
            self.status = e;
        }
        true
    }

    fn file_command(&mut self, name: &str, args: &[String]) -> std::result::Result<(), String> {
        match name {
            "operandi.lwFile" => self.lw_file_command(args)?,
            "scene.new" => {
                command_args::bind(name, args, &[])?;
                self.request_file(FileAction::New);
            }
            "scene.save" => {
                command_args::bind(name, args, &[])?;
                self.save_current();
            }
            "scene.close" => {
                command_args::bind(name, args, &[])?;
                self.request_file(FileAction::CloseScene);
            }
            "scene.closeAll" => {
                command_args::bind(name, args, &[])?;
                self.request_close_all();
            }
            // PG-07 (registry ruling 2026-11-12): into the current scene.
            "scene.importReference" => {
                let bound = command_args::bind(
                    name,
                    args,
                    &[
                        "filename",
                        "meshes",
                        "shaders",
                        "lights",
                        "environments",
                        "cameras",
                        "options",
                    ],
                )?;
                let flag = |i: usize, key: &str| match bound[i] {
                    Some(v) => command_args::boolean(key, v),
                    None => Ok(true),
                };
                let kinds = crate::import_into::ImportKinds {
                    meshes: flag(1, "meshes")?,
                    shaders: flag(2, "shaders")?,
                    lights: flag(3, "lights")?,
                    environments: flag(4, "environments")?,
                    cameras: flag(5, "cameras")?,
                };
                // A kit importer's option values as JSON
                // (options:{"subd":true}); scripts stay synchronous.
                // Braces quote a value on a command line, so
                // options:{"subd":true} arrives without them.
                let options = match bound[6] {
                    Some(text) => {
                        let text = text.trim();
                        let json = if text.starts_with('{') {
                            text.to_owned()
                        } else {
                            format!("{{{text}}}")
                        };
                        Some(
                            serde_json::from_str::<operandi_core::kit_import::OptionValues>(&json)
                                .map_err(|e| format!("options must be a JSON object: {e}"))?,
                        )
                    }
                    None => None,
                };
                match bound[0] {
                    Some(path) => {
                        self.import_into_current_with(
                            &PathBuf::from(path),
                            kinds,
                            None,
                            options.as_ref(),
                        );
                    }
                    None => self.request_file(FileAction::Import),
                }
            }
            "scene.saveAs" => self.save_as_command(name, args)?,
            _ => unreachable!("file_canonical names only scene.* commands"),
        }
        Ok(())
    }

    /// `scene.saveAs`: save, or export when a format is named or implied.
    /// `items:` and `local:` export only the chosen items
    /// (interchange/export_items.rs); `selected:true` the selected items with
    /// what is under and above them (interchange/export_selected.rs).
    fn save_as_command(&mut self, name: &str, args: &[String]) -> std::result::Result<(), String> {
        let bound = command_args::bind(
            name,
            args,
            &[
                "filename", "format", "export", "items", "local", "selected", "smooth",
            ],
        )?;
        let smooth = match bound[6] {
            Some(v) => Some(command_args::boolean("smooth", v)?),
            None => None,
        };
        let selected = match bound[5] {
            Some(v) => command_args::boolean("selected", v)?,
            None => false,
        };
        let export = match bound[2] {
            Some(v) => command_args::boolean("export", v)?,
            None => false,
        };
        let format = match bound[1] {
            Some(v) => {
                let operandi_core::command_registry::ArgType::Choice(names) =
                    operandi_core::command_registry::EXPORT_FORMATS
                else {
                    unreachable!("EXPORT_FORMATS is a choice")
                };
                Some(EXPORT_FORMATS[command_args::choice("format", v, names)?])
            }
            None => None,
        };
        // A foreign format (named, or said by the file name's
        // extension) exports: the scene keeps its own name and
        // dirty state. Both given and disagreeing is an error.
        let from_path = bound[0].and_then(format_of_path);
        let format = match (format, from_path) {
            (Some(named), Some(said)) if named.extension() != said.extension() => {
                return Err(format!(
                    "scene.saveAs: format:{} doesn't match the file name's .{}",
                    bound[1].unwrap_or_default(),
                    said.extension()
                ));
            }
            (Some(named), _) => Some(named),
            (None, said) => said,
        };
        let chosen_items = bound[3].is_some() || bound[4].is_some();
        if chosen_items && selected {
            return Err("scene.saveAs: give items: or selected:true, not both".into());
        }
        if selected && (format.is_none() || bound[0].is_none()) {
            return Err(
                "scene.saveAs: selected:true exports, and needs a filename with a format".into(),
            );
        }
        if chosen_items && (format.is_none() || bound[0].is_none()) {
            return Err(
                "scene.saveAs: items: and local: need a filename and an export format".into(),
            );
        }
        if smooth.is_some() && (format.is_none() || bound[0].is_none()) {
            return Err("scene.saveAs: smooth: needs a filename and an export format".into());
        }
        // For this export only; the preference stays.
        let before = interchange::io_options();
        if smooth.is_some() {
            interchange::set_io_options(interchange::IoOptions {
                smooth_shape: smooth,
                ..before.clone()
            });
        }
        let done = self.save_or_export(export, format, &bound, selected);
        interchange::set_io_options(before);
        done
    }

    /// `scene.saveAs` with its arguments checked: the export or save, or
    /// the panel that asks for the file.
    fn save_or_export(
        &mut self,
        export: bool,
        format: Option<ExportFormat>,
        bound: &[Option<&str>],
        selected: bool,
    ) -> std::result::Result<(), String> {
        match (export, format, bound[0]) {
            (true, None, _) => {
                return Err("scene.saveAs: export:true needs a format:".into());
            }
            (_, Some(format), Some(path)) if selected => {
                self.export_selected_to(PathBuf::from(path), format);
            }
            (_, Some(format), Some(path)) => {
                let chosen = match bound[3] {
                    Some(text) => Some(export_items::parse_ids(text)?),
                    None => None,
                };
                let local = match bound[4] {
                    Some(v) => command_args::boolean("local", v)?,
                    None => false,
                };
                if local && chosen.is_none() {
                    return Err("scene.saveAs: local:true needs items:".into());
                }
                let pick = match chosen {
                    Some(ids) => crate::files::interchange_ui::ExportPick::Items { ids, local },
                    None => crate::files::interchange_ui::ExportPick::All,
                };
                self.export_chosen_to(PathBuf::from(path), format, pick);
            }
            (_, Some(format), None) => self.request_file(FileAction::Export(format)),
            (false, None, Some(path)) => {
                self.save(PathBuf::from(path));
            }
            (false, None, None) => self.request_file(FileAction::SaveAs),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("operandi-file-commands-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn scene_new_and_close_all_do_what_the_menu_did() {
        let mut a = Operandi::empty();
        a.execute("scene.new");
        assert_eq!(a.scenes.tabs.len(), 2);
        assert_eq!(a.scenes.active, 1);
        a.execute("scene.closeAll");
        assert!(a.scenes.confirm_close_all);
    }

    #[test]
    fn scene_save_as_with_a_filename_saves_and_scene_save_reuses_it() {
        let mut a = Operandi::empty();
        let path = temp("saved.opscene");
        let _ = std::fs::remove_file(&path);
        a.execute(&format!("scene.saveAs filename:{{{}}}", path.display()));
        assert!(path.exists(), "{}", a.status);
        assert_eq!(a.path.as_deref(), Some(path.as_path()));
        std::fs::remove_file(&path).unwrap();
        a.execute("scene.save");
        assert!(path.exists(), "scene.save writes the scene's own file");
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn scene_save_as_export_writes_the_interchange_file() {
        let mut a = Operandi::empty();
        a.initialize_new_document();
        a.editor.scene.items[0].mesh =
            operandi_core::Mesh::box_mesh(glam::DVec3::ZERO, glam::DVec3::ONE, 1)
                .unwrap()
                .into();
        let path = temp("cube.obj");
        let _ = std::fs::remove_file(&path);
        a.execute(&format!(
            "scene.saveAs filename:{{{}}} format:obj export:true",
            path.display()
        ));
        let text = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("{}", a.status));
        assert!(text.lines().any(|l| l.starts_with("v ")));
        assert_eq!(a.path, None, "exporting doesn't rename the scene");
        std::fs::remove_file(&path).unwrap();
    }

    /// Registry (2026-11-11): the extension names the format, no
    /// export:true needed, and the scene keeps its own name.
    #[cfg(feature = "usd")]
    #[test]
    fn scene_save_as_a_usd_file_name_exports_usd() {
        let mut a = Operandi::empty();
        a.initialize_new_document();
        a.editor.scene.items[0].mesh =
            operandi_core::Mesh::box_mesh(glam::DVec3::ZERO, glam::DVec3::ONE, 1)
                .unwrap()
                .into();
        let path = temp("cube.usda");
        let _ = std::fs::remove_file(&path);
        a.execute(&format!("scene.saveAs filename:{{{}}}", path.display()));
        let text = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("{}", a.status));
        assert!(text.starts_with("#usda 1.0"), "{text}");
        assert!(text.contains("def Mesh"), "{text}");
        assert_eq!(a.path, None, "exporting doesn't rename the scene");
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn scene_save_as_refuses_bad_format_lines() {
        let mut a = Operandi::empty();
        a.execute("scene.saveAs export:true");
        assert!(a.status.contains("needs a format"), "{}", a.status);
        a.execute("scene.saveAs filename:{/tmp/x.ply} format:abc");
        assert!(a.status.contains("doesn't match"), "{}", a.status);
        a.execute("scene.saveAs format:dwg");
        assert!(a.status.contains("valid choices are obj"), "{}", a.status);
        assert!(a.status.contains("abc"), "{}", a.status);
        a.execute("scene.new extra");
        assert!(a.file_dialog.is_none());
        assert_eq!(a.scenes.tabs.len(), 1, "a bad line runs nothing");
    }

    #[test]
    fn scene_save_as_a_foreign_file_name_exports_without_renaming() {
        let mut a = Operandi::empty();
        a.initialize_new_document();
        a.editor.scene.items[0].mesh =
            operandi_core::Mesh::box_mesh(glam::DVec3::ZERO, glam::DVec3::ONE, 1)
                .unwrap()
                .into();
        for (name, format) in [
            ("cube.ply", ""),
            ("cube-ascii.ply", " format:plyAscii"),
            ("cube.abc", ""),
            ("cube2.abc", " format:abc"),
        ] {
            let path = temp(name);
            let _ = std::fs::remove_file(&path);
            a.execute(&format!(
                "scene.saveAs filename:{{{}}}{format}",
                path.display()
            ));
            assert!(path.exists(), "{name}: {}", a.status);
            let back = operandi_core::interchange::import(&path).unwrap();
            assert_eq!(back.scene.items[0].mesh.faces.len(), 6, "{name}");
            std::fs::remove_file(&path).unwrap();
        }
        assert_eq!(a.path, None, "exporting doesn't rename the scene");
    }

    #[test]
    fn every_export_format_has_a_line() {
        for format in ExportFormat::ALL {
            let line = export_line(format);
            let (entry, _) = operandi_core::command_registry::find_line(&line).unwrap();
            assert_eq!(entry.name, "scene.saveAs");
            assert!(EXPORT_FORMATS.contains(&format));
        }
    }

    /// #2780: braces and quotes around the path aren't part of it, as in
    /// scene.saveAs, and an unquoted path keeps its spaces.
    #[test]
    fn scene_open_takes_a_path_in_braces_or_quotes() {
        let dir = temp("open quoted 2780");
        std::fs::create_dir_all(&dir).unwrap();
        // The last name has its own braces, which belong to the file.
        for name in ["plain.opscene", "two  words.opscene", "a {b}.opscene"] {
            let path = dir.join(name);
            assert!(crate::tests::box_app().save(path.clone()), "{name}");
            let shown = path.display();
            for line in [
                format!("scene.open {shown}"),
                format!("scene.open filename:{shown}"),
                format!("scene.open {{{shown}}}"),
                format!("scene.open filename:{{{shown}}}"),
                format!("scene.open \"{shown}\""),
                format!("scene.open filename:\"{shown}\""),
                format!("Open FILENAME:{{{shown}}}"),
            ] {
                let mut a = Operandi::empty();
                a.execute(&line);
                assert!(a.file_error.is_none(), "{line}: {:?}", a.file_error);
                assert_eq!(a.path.as_deref(), Some(path.as_path()), "{line}");
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
