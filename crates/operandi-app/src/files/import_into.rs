//! `scene.importReference` (PG-07, registry ruling 2026-11-12): a scene or
//! model file's items join the current scene, selected, one undo step. The
//! format is picked by the file's extension: Operandi scenes, Modo scenes
//! (the LXO reader) and the interchange formats. The kind filters
//! (`meshes`, `shaders`, `lights`, `environments`, `cameras`, all on by
//! default) leave out what's switched off. Opening a file in its own scene
//! tab is `scene.open`'s job.
use crate::*;
use std::path::Path;

/// What `scene.importReference` brings in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ImportKinds {
    pub meshes: bool,
    pub shaders: bool,
    pub lights: bool,
    pub environments: bool,
    pub cameras: bool,
}

impl Default for ImportKinds {
    fn default() -> Self {
        Self {
            meshes: true,
            shaders: true,
            lights: true,
            environments: true,
            cameras: true,
        }
    }
}

/// Leave out of `scene` the kinds `kinds` switches off. An item whose
/// parent goes moves up to that parent's parent.
pub(crate) fn filter_import(scene: &mut Scene, kinds: ImportKinds) {
    let keep = |i: &operandi_core::Item| {
        if i.is_texture_item() {
            return true;
        }
        if i.light.is_some() {
            kinds.lights
        } else if i.environment.is_some() {
            kinds.environments
        } else if i.camera.is_some() {
            kinds.cameras
        } else if i.is_mesh() {
            kinds.meshes
        } else {
            true
        }
    };
    let gone: std::collections::HashMap<u64, Option<u64>> = scene
        .items
        .iter()
        .filter(|i| !keep(i))
        .map(|i| (i.id, i.parent))
        .collect();
    scene.items.retain(|i| !gone.contains_key(&i.id));
    for item in &mut scene.items {
        while let Some(p) = item.parent
            && let Some(&up) = gone.get(&p)
        {
            item.parent = up;
        }
    }
    if !kinds.shaders {
        scene.shader_tree = Default::default();
        scene.materials.clear();
    }
}

/// Read a scene or model file into a scene of its own (nothing is
/// published), with notes on what didn't come across. The format is picked
/// by the extension (PG-07); thumbnails use it too (PG-05).
pub(crate) fn read_scene_file(path: &Path) -> std::result::Result<(Scene, Vec<String>), String> {
    read_scene_file_with(path, None)
}

/// [`read_scene_file`]; `kit_options` are the option values for a file
/// type a kit adds (`scene.importReference options:{...}`), checked
/// against its `[[importer.option]]` tables. Other types refuse them.
pub(crate) fn read_scene_file_with(
    path: &Path,
    kit_options: Option<&operandi_core::kit_import::OptionValues>,
) -> std::result::Result<(Scene, Vec<String>), String> {
    // A reader that panics on a damaged file is an error here too.
    operandi_core::interchange::guarded(|| read_by_extension(path, kit_options))
}

fn read_by_extension(
    path: &Path,
    kit_options: Option<&operandi_core::kit_import::OptionValues>,
) -> std::result::Result<(Scene, Vec<String>), String> {
    if let Some(options) = kit_options {
        let Some(importer) = crate::kit_import_ui::kit_importer_for_path(path) else {
            return Err("options only apply to file types a kit imports".into());
        };
        let watch = operandi_core::kit_progress::ImportWatch::new();
        let imported = operandi_core::kit_import::run_watched(&importer, path, options, &watch)?;
        return Ok((imported.scene, imported.notes));
    }
    {
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if ext == "lxo" {
            let mut go = |_: &str| true;
            let mut control = operandi_core::lxo::Control::new(&mut go);
            control.picture_size = picture_size;
            let candidate =
                operandi_core::lxo::load(path, &mut control).map_err(|e| e.to_string())?;
            let notes = if candidate.report.rejected_groups.is_empty() {
                candidate.report.layers_left_out().into_iter().collect()
            } else {
                vec![candidate.report.summary()]
            };
            return Ok((candidate.scene, notes));
        }
        if operandi_core::interchange::is_importable(path) {
            let imported = operandi_core::interchange::import(path)?;
            return Ok((imported.scene, imported.notes));
        }
        if ext == "opscene" {
            return persistence::load_with_changed_materials(path)
                .map(|(s, changed)| (s, changed_materials_message(&changed).into_iter().collect()))
                .map_err(|e| e.to_string());
        }
        Err(format!(
            "{} isn't a scene or model file Operandi reads",
            crate::preset_browser::folder_name(path)
        ))
    }
}

/// A picture's size in pixels, for the LXO reader.
pub(crate) fn picture_size(path: &Path) -> Option<(u32, u32)> {
    image::image_dimensions(path).ok()
}

/// How many materials the note names before it only counts the rest, so the
/// dialog fits the window.
const MOST_NAMES: usize = 12;

/// What to tell the user when a scene file's materials `names` may look
/// different than when it was saved; `None` when there are none.
fn changed_materials_message(names: &[String]) -> Option<String> {
    if names.is_empty() {
        return None;
    }
    let mut list = names[..names.len().min(MOST_NAMES)].join("\n");
    if names.len() > MOST_NAMES {
        list += &format!("\nand {} more", names.len() - MOST_NAMES);
    }
    Some(format!(
        "These materials may render differently than when this scene was saved:\n\n{list}\n\n\
         Renders now follow the Shader Tree, as the viewport does. Your file changes only \
         when you save."
    ))
}

impl Operandi {
    /// Tells the user which materials of the scene just opened may look
    /// different than when it was saved (UIC-125's notice dialog).
    pub(crate) fn report_changed_materials(&mut self, names: &[String]) {
        if let Some(message) = changed_materials_message(names)
            && !self.told_in_status(&message)
        {
            self.show_file_notice("Open", message);
        }
    }

    /// PG-07: add `path`'s items to the current scene as one undo step,
    /// shown but not selected (Jason, 2026-12-04; PG-07 had them
    /// selected). Returns whether anything was added.
    /// `rest_at` (PG-06's Shift-drop) puts the bottom middle of what
    /// arrives on that world point.
    pub(crate) fn import_into_current(
        &mut self,
        path: &Path,
        kinds: ImportKinds,
        rest_at: Option<glam::DVec3>,
    ) -> bool {
        self.import_into_current_with(path, kinds, rest_at, None)
    }

    /// [`Self::import_into_current`] with a kit importer's option values.
    pub(crate) fn import_into_current_with(
        &mut self,
        path: &Path,
        kinds: ImportKinds,
        rest_at: Option<glam::DVec3>,
        kit_options: Option<&operandi_core::kit_import::OptionValues>,
    ) -> bool {
        if self.refuse_empty_file("Import", path) {
            return false;
        }
        let name = crate::preset_browser::folder_name(path);
        let (scene, notes) = match read_scene_file_with(path, kit_options) {
            Ok(r) => r,
            Err(e) => {
                self.status = format!("Import {name}: {e}");
                return false;
            }
        };
        self.add_imported_scene(&name, scene, notes, kinds, rest_at)
    }

    /// The second half of an import: `scene`'s items join the current
    /// scene, not selected, one undo step (also the end of a kit import that
    /// ran in the background, kit_import_ui.rs).
    pub(crate) fn add_imported_scene(
        &mut self,
        name: &str,
        mut scene: Scene,
        notes: Vec<String>,
        kinds: ImportKinds,
        rest_at: Option<glam::DVec3>,
    ) -> bool {
        filter_import(&mut scene, kinds);
        if let Some(point) = rest_at {
            operandi_core::preset::placement::rest_on(&mut scene, point);
        }
        if scene.items.iter().all(|i| i.is_texture_item()) {
            self.status = format!("Import {name}: nothing to import");
            return false;
        }
        if !self.confirm_fields() {
            return false;
        }
        // Its textures are copied into the active project (project_files.rs).
        self.adopt_scene_files(&mut scene);
        let ok = self.run_ok(Command::ImportScene {
            scene: Box::new(scene),
        });
        if ok {
            self.status = std::iter::once(format!("Imported {name} into this scene"))
                .chain(notes)
                .collect::<Vec<_>>()
                .join(" · ");
        }
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("operandi-import-into-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    /// With a project set, an imported file's textures are copied into the
    /// project's sourceimages folder, like a picture chosen by hand; the
    /// originals stay where they were.
    #[test]
    fn imported_textures_are_copied_into_the_project() {
        // Its own folder: other tests here share and clear `temp`'s.
        let base =
            std::env::temp_dir().join(format!("operandi-import-textures-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let texture = base.join("Downloads/wood.png");
        std::fs::create_dir_all(texture.parent().unwrap()).unwrap();
        std::fs::write(&texture, b"wood pixels").unwrap();
        let mut other = crate::tests::box_app().editor.scene;
        other
            .image_for_path(texture.to_str().unwrap(), 4, 4)
            .unwrap();
        let file = base.join("Downloads/crate.opscene");
        persistence::save(&file, &other).unwrap();

        let mut a = crate::tests::box_app();
        let root = base.join("Project");
        a.project = Some(operandi_core::Project::create(&root, "Project").unwrap());
        a.file_io_preferences.copy_into_project = true;
        assert!(a.import_into_current(&file, ImportKinds::default(), None));
        let copy = root.join("sourceimages/wood.png");
        assert!(
            a.editor
                .scene
                .images
                .iter()
                .any(|i| std::path::Path::new(&i.path) == copy),
            "the scene uses the copy"
        );
        assert_eq!(std::fs::read(&copy).unwrap(), b"wood pixels");
        assert!(texture.is_file(), "the original stays");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A damaged file whose reader panics (glTF corner numbers stored as
    /// fractions) says so and changes nothing, by File > Import and Open.
    #[test]
    fn a_damaged_file_is_a_message_and_changes_nothing() {
        // Its own folder: `temp`'s is cleared by the other tests here while
        // this one imports the file twice.
        let base =
            std::env::temp_dir().join(format!("operandi-import-damaged-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let file = base.join("damaged.gltf");
        std::fs::write(
            &file,
            r#"{"asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}],
            "nodes": [{"mesh": 0}],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]}],
            "buffers": [{"byteLength": 36, "uri": "data:application/octet-stream;base64,AAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAgD8AAAAA"}],
            "bufferViews": [{"buffer": 0, "byteLength": 36}],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3",
                 "min": [0, 0, 0], "max": [1, 1, 0]},
                {"bufferView": 0, "componentType": 5126, "count": 3, "type": "SCALAR"}]}"#,
        )
        .unwrap();
        let mut a = crate::tests::box_app();
        let before = a.editor.scene.clone();
        let undo = a.editor.history.undo.len();
        assert!(!a.import_into_current(&file, ImportKinds::default(), None));
        assert!(a.status.contains("probably damaged"), "{}", a.status);
        a.import_interchange(file);
        let told = a.import_message.as_deref().unwrap_or_default();
        assert!(told.contains("probably damaged"), "{told}");
        assert!(a.editor.scene == before);
        assert_eq!(a.editor.history.undo.len(), undo);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// PG-07: a scene's items join the current scene in one undo step,
    /// the selection left as it was; the kind filters leave things out.
    #[test]
    fn pg_07_a_scene_imports_into_the_current_one_in_one_step() {
        let mut a = crate::tests::box_app();
        let other = a.editor.scene.clone();
        let file = temp("other.opscene");
        persistence::save(&file, &other).unwrap();
        let before = a.editor.scene.clone();
        let count = before.items.len();
        let undo = a.editor.history.undo.len();
        a.execute(&format!(
            "scene.importReference filename:\"{}\"",
            file.display()
        ));
        assert_eq!(a.editor.history.undo.len(), undo + 1, "{}", a.status);
        assert_eq!(a.editor.scene.items.len(), count + other.items.len());
        assert!(
            a.status.starts_with("Imported other.opscene"),
            "{}",
            a.status
        );
        assert_eq!(a.editor.scene.selection, before.selection);
        assert_eq!(a.editor.history.undo.last().unwrap().label, "Import");
        a.run(Command::Undo);
        assert_eq!(a.editor.scene.items.len(), count);
        // Only meshes.
        a.execute(&format!(
            "scene.importReference filename:\"{}\" lights:false cameras:false environments:false",
            file.display()
        ));
        let meshes = other
            .items
            .iter()
            .filter(|i| i.is_mesh() && !i.is_texture_item())
            .count();
        let added: Vec<_> = a.editor.scene.items[count..].iter().collect();
        assert_eq!(added.len(), meshes);
        assert!(
            added
                .iter()
                .all(|i| i.light.is_none() && i.camera.is_none())
        );
        // A model file goes through the same command; a bad value refuses.
        let obj = temp("tri.obj");
        std::fs::write(&obj, "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
        let n = a.editor.scene.items.len();
        a.execute(&format!(
            "scene.importReference filename:\"{}\"",
            obj.display()
        ));
        assert_eq!(a.editor.scene.items.len(), n + 1, "{}", a.status);
        a.execute(&format!(
            "scene.importReference filename:\"{}\" meshes:maybe",
            obj.display()
        ));
        assert_eq!(a.editor.scene.items.len(), n + 1);
        std::fs::remove_dir_all(file.parent().unwrap()).ok();
    }
}
