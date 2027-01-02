//! Copy added files into the active project (docs/PROJECT_SYSTEM.md,
//! phase 2): a picture, IES file or imported material's images chosen from
//! outside the project are copied into the project's folder for that kind,
//! and the scene refers to the copy. Every file panel result that a scene
//! will refer to goes through [`Operandi::adopt_file`].
//!
//! Preferences > File I/O > Copy Added Files into the Project turns this
//! off. Without an active project, or for a file already inside it,
//! nothing is copied. The original is never moved, renamed or deleted, and
//! the copy isn't part of undo: undo takes back the scene change only.
use operandi_core::project_paths::{self, Adopted};
use std::path::{Path, PathBuf};

/// Project folder kinds for added files.
pub(crate) const REFERENCES: &str = "references";
pub(crate) const SOURCE_IMAGES: &str = "sourceimages";
/// Project folder kinds file panels start in.
pub(crate) const RENDERS: &str = "renders";
pub(crate) const EXPORTS: &str = "exports";
pub(crate) const MATERIALS: &str = "materials";
pub(crate) const CACHE: &str = "cache";
pub(crate) const SCRIPTS: &str = "scripts";

impl crate::Operandi {
    /// The path the scene should use for `path`, a file being added to it:
    /// a copy in the active project's `kind` folder, or `path` itself
    /// (preference off, no project, already inside the project, missing
    /// file, or a copy that failed, which leaves a status note).
    pub(crate) fn adopt_file(&mut self, kind: &str, path: &Path) -> PathBuf {
        if !self.file_io_preferences.copy_into_project || !path.is_file() {
            return path.to_path_buf();
        }
        let Some(project) = &self.project else {
            return path.to_path_buf();
        };
        if project_paths::relative_to(project.root(), path).is_some() {
            return path.to_path_buf();
        }
        let folder = project
            .folder(kind)
            .unwrap_or_else(|| project.root().join(kind));
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match project_paths::copy_into(&folder, path) {
            Ok(adopted) => {
                if let Adopted::Copied(to) = &adopted {
                    let shown = to.file_name().map(|n| n.to_string_lossy().into_owned());
                    self.copy_notes.push(format!(
                        "Copied {} into the project's {kind} folder",
                        shown.unwrap_or(name)
                    ));
                }
                adopted.path().to_path_buf()
            }
            Err(e) => {
                self.copy_notes.push(format!(
                    "Couldn't copy {name} into the project ({e}); using the original"
                ));
                path.to_path_buf()
            }
        }
    }

    /// [`Self::adopt_file`] for every file an imported material or preset
    /// scene refers to (pictures, node-graph images, IES files). Pictures a
    /// Backdrop or camera Background Image shows go to `references`, the
    /// rest to `sourceimages`, as when they are chosen one by one.
    pub(crate) fn adopt_scene_files(&mut self, scene: &mut operandi_core::Scene) {
        if self.project.is_none() || !self.file_io_preferences.copy_into_project {
            return;
        }
        let referenced: std::collections::BTreeSet<u64> = scene
            .items
            .iter()
            .flat_map(|i| {
                let backdrop = i.backdrop.as_ref().and_then(|b| b.image);
                let camera = i.camera.as_ref().and_then(|c| c.background.image);
                [backdrop, camera]
            })
            .flatten()
            .collect();
        use project_paths::PathRole;
        project_paths::for_each_path_mut(scene, |role, path| {
            let kind = match role {
                PathRole::Image(id) if referenced.contains(&id) => REFERENCES,
                PathRole::Image(_) | PathRole::Input => SOURCE_IMAGES,
                PathRole::Cache | PathRole::Linked | PathRole::Output | PathRole::Directory => {
                    return;
                }
            };
            if !path.is_empty() {
                *path = self
                    .adopt_file(kind, Path::new(path))
                    .to_string_lossy()
                    .into_owned();
            }
        });
    }

    /// A picture dropped from the Finder (or another app) is added like a
    /// chosen one: HDR/EXR (usually an environment) to `sourceimages`,
    /// other pictures (Backdrops) to `references`. Scene and model files,
    /// folders, and Preset Browser drags (library content) aren't copied.
    pub(crate) fn adopt_dropped(&mut self, path: PathBuf) -> PathBuf {
        if self.has_modal() || !crate::backdrop_ui::is_still_image(&path) {
            return path;
        }
        let hdr = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "hdr" | "exr"));
        self.adopt_file(if hdr { SOURCE_IMAGES } else { REFERENCES }, &path)
    }

    /// The active project's `kind` folder for a file panel to start in,
    /// made if it is missing; `None` without a project (callers keep
    /// their own default).
    pub(crate) fn project_folder(&self, kind: &str) -> Option<PathBuf> {
        let project = self.project.as_ref()?;
        let folder = project
            .folder(kind)
            .unwrap_or_else(|| project.root().join(kind));
        std::fs::create_dir_all(&folder).ok()?;
        Some(folder)
    }

    /// Where a file panel for an added file starts: `near` (the last
    /// file's folder) when no project is set or it is already inside the
    /// project, else the project's `kind` folder, so a picked file lands
    /// where Copy into Project would put it anyway.
    pub(crate) fn picker_folder(&self, kind: &str, near: PathBuf) -> PathBuf {
        let Some(project) = &self.project else {
            return near;
        };
        if near.is_dir() && near.starts_with(project.root()) {
            return near;
        }
        self.project_folder(kind).unwrap_or(near)
    }

    /// `request` starting in the project folder a file picked for
    /// `purpose` is copied to (see `chosen`), per [`Self::picker_folder`];
    /// other requests unchanged.
    pub(crate) fn start_in_project(
        &self,
        request: crate::file_chooser::Choose,
        purpose: &crate::file_chooser::Purpose,
    ) -> crate::file_chooser::Choose {
        use crate::file_chooser::{Choose, Purpose};
        let kind = match purpose {
            Purpose::BackdropImage(_) | Purpose::CameraBackground(_) => REFERENCES,
            Purpose::ShaderImage(_)
            | Purpose::GraphPicture(_)
            | Purpose::ClipLoad
            | Purpose::ClipReplace(_)
            | Purpose::ClipSequence
            | Purpose::EnvironmentImage(_)
            | Purpose::LightLayerImage(_)
            | Purpose::Photometry(_) => SOURCE_IMAGES,
            _ => return request,
        };
        match request {
            Choose::Image { folder } => Choose::Image {
                folder: self.picker_folder(kind, folder),
            },
            Choose::EnvironmentImage { folder } => Choose::EnvironmentImage {
                folder: self.picker_folder(kind, folder),
            },
            Choose::Photometry { folder } => Choose::Photometry {
                folder: self.picker_folder(kind, folder),
            },
            other => other,
        }
    }

    /// Where renders are saved without a folder of their own: the active
    /// project's renders folder, else ~/Pictures/Operandi Renders.
    pub(crate) fn renders_folder(&self) -> Result<PathBuf, String> {
        match self.project_folder(RENDERS) {
            Some(folder) => Ok(folder),
            None => crate::render_ui::render_folder(),
        }
    }

    /// Put this frame's copy notes after the status line the action wrote.
    pub(crate) fn flush_copy_notes(&mut self) {
        if self.copy_notes.is_empty() {
            return;
        }
        let notes = std::mem::take(&mut self.copy_notes);
        let copied = notes.iter().filter(|n| n.starts_with("Copied ")).count();
        let mut parts: Vec<String> = notes
            .into_iter()
            .filter(|n| copied <= 1 || !n.starts_with("Copied "))
            .collect();
        if copied > 1 {
            parts.insert(0, format!("Copied {copied} files into the project"));
        }
        let joined = parts.join(" · ");
        self.status = if self.status.is_empty() {
            joined
        } else {
            format!("{} · {joined}", self.status)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> crate::Operandi {
        crate::Operandi::empty()
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "operandi-project-files-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn adopt_copies_outside_files_only_with_a_project_and_the_preference() {
        let base = scratch("adopt");
        let outside = base.join("Downloads/oak.png");
        std::fs::create_dir_all(outside.parent().unwrap()).unwrap();
        std::fs::write(&outside, b"pixels").unwrap();
        let mut a = app();
        // No project: the original.
        assert_eq!(a.adopt_file(SOURCE_IMAGES, &outside), outside);
        let root = base.join("Proj");
        a.project = Some(operandi_core::Project::create(&root, "Proj").unwrap());
        // Preference off: the original.
        a.file_io_preferences.copy_into_project = false;
        assert_eq!(a.adopt_file(SOURCE_IMAGES, &outside), outside);
        a.file_io_preferences.copy_into_project = true;
        let copy = a.adopt_file(SOURCE_IMAGES, &outside);
        assert_eq!(copy, root.join("sourceimages/oak.png"));
        assert_eq!(std::fs::read(&copy).unwrap(), b"pixels");
        assert!(outside.is_file(), "the original stays");
        // Inside the project already: no second copy.
        assert_eq!(a.adopt_file(SOURCE_IMAGES, &copy), copy);
        a.status = "Loaded".into();
        a.flush_copy_notes();
        assert_eq!(
            a.status,
            "Loaded · Copied oak.png into the project's sourceimages folder"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_failed_copy_uses_the_original_and_says_so() {
        let base = scratch("adopt-fail");
        let outside = base.join("oak.png");
        std::fs::write(&outside, b"pixels").unwrap();
        let root = base.join("Proj");
        let mut a = app();
        a.project = Some(operandi_core::Project::create(&root, "Proj").unwrap());
        // A file where the folder should be makes the copy fail.
        std::fs::remove_dir_all(root.join("references")).unwrap();
        std::fs::write(root.join("references"), b"not a folder").unwrap();
        assert_eq!(a.adopt_file(REFERENCES, &outside), outside);
        a.flush_copy_notes();
        assert!(a.status.contains("Couldn't copy oak.png into the project"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn with_a_project_exports_and_renders_start_in_its_folders() {
        use operandi_core::interchange::ExportFormat;
        let base = scratch("folders");
        let mut a = app();
        assert!(a.project_folder(RENDERS).is_none());
        assert!(
            !a.export_dialog_default(ExportFormat::Obj)
                .contains("exports")
        );
        let root = base.join("Proj");
        let project = operandi_core::Project::create(&root, "Proj").unwrap();
        std::fs::remove_dir_all(root.join("renders")).unwrap();
        a.project = Some(project);
        assert_eq!(a.project_folder(RENDERS), Some(root.join("renders")));
        assert!(root.join("renders").is_dir(), "made when missing");
        assert_eq!(
            std::path::PathBuf::from(a.export_dialog_default(ExportFormat::Obj)),
            root.join("exports/Untitled.obj")
        );
        assert_eq!(a.project_folder(MATERIALS), Some(root.join("materials")));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn the_preference_has_a_command_line() {
        let mut a = app();
        assert!(a.file_io_preferences.copy_into_project, "on by default");
        a.execute("pref.value fileIo.copy_into_project false");
        assert!(!a.file_io_preferences.copy_into_project, "{}", a.status);
        a.execute("pref.value fileIo.copy_into_project true");
        assert!(a.file_io_preferences.copy_into_project);
    }

    fn browser_entry(
        path: &Path,
        kind: operandi_core::preset::library::EntryKind,
    ) -> operandi_core::preset::library::Entry {
        operandi_core::preset::library::Entry {
            name: path.file_stem().unwrap().to_string_lossy().into_owned(),
            path: path.to_path_buf(),
            kind,
            modified: None,
            size: 0,
            texture_set: None,
            modo_kind: None,
            online: None,
        }
    }

    fn uses(a: &crate::Operandi, path: &Path) -> bool {
        a.editor
            .scene
            .images
            .iter()
            .any(|i| Path::new(&i.path) == path)
    }

    #[test]
    fn presets_from_the_browser_copy_their_pictures_and_preset_do_does_not() {
        use operandi_core::preset::PresetKind;
        use operandi_core::preset::library::EntryKind;
        let base = scratch("presets");
        let library = base.join("Library");
        let sky = library.join("Skies/sky.png");
        std::fs::create_dir_all(sky.parent().unwrap()).unwrap();
        image::RgbaImage::new(8, 4).save(&sky).unwrap();
        // An environment preset whose picture lives in the library.
        let mut source = app();
        source.run(operandi_core::Command::AddItem(
            operandi_core::item_list::AddItemKind::Environment,
        ));
        assert!(
            source.environment_image_chosen(None, &sky),
            "{}",
            source.status
        );
        let preset = library.join("Presets/Sky.openv");
        std::fs::create_dir_all(preset.parent().unwrap()).unwrap();
        source.run_command_line(&format!(
            "preset.saveAs kind:environment filename:{{{}}}",
            preset.display()
        ));
        assert!(preset.exists(), "{}", source.status);

        let root = base.join("Proj");
        let mut a = app();
        a.project = Some(operandi_core::Project::create(&root, "Proj").unwrap());
        // preset.do (a script line) doesn't copy.
        a.run_command_line(&format!("preset.do preset:{{{}}}", preset.display()));
        assert!(uses(&a, &sky), "{}", a.status);
        assert!(!root.join("sourceimages/sky.png").exists());
        // The Preset Browser does.
        let entry = browser_entry(&preset, EntryKind::Preset(PresetKind::Environment));
        assert!(a.browser_load(&entry, crate::preset_browser::Target::Default));
        let copy = root.join("sourceimages/sky.png");
        assert!(uses(&a, &copy), "{}", a.status);
        assert!(sky.is_file(), "the library file stays");

        // A library HDRI double-clicked: copied too (identical, so reused).
        let mut b = app();
        b.project = a.project.clone();
        b.run(operandi_core::Command::AddItem(
            operandi_core::item_list::AddItemKind::Environment,
        ));
        let entry = browser_entry(&sky, EntryKind::Environment);
        assert!(b.browser_load(&entry, crate::preset_browser::Target::Default));
        assert!(uses(&b, &copy), "{}", b.status);
        assert_eq!(
            std::fs::read_dir(root.join("sourceimages"))
                .unwrap()
                .count(),
            1
        );

        // Preference off: the library path.
        let mut c = app();
        c.project = a.project.clone();
        c.file_io_preferences.copy_into_project = false;
        c.run(operandi_core::Command::AddItem(
            operandi_core::item_list::AddItemKind::Environment,
        ));
        assert!(c.browser_load(&entry, crate::preset_browser::Target::Default));
        assert!(uses(&c, &sky));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn scene_files_pick_references_for_backdrop_pictures() {
        let base = scratch("kinds");
        let outside = base.join("Desktop/ref.png");
        std::fs::create_dir_all(outside.parent().unwrap()).unwrap();
        image::RgbaImage::new(4, 4).save(&outside).unwrap();
        let mut src = app();
        src.create_backdrop();
        let item = src.editor.scene.selection.item.unwrap();
        src.backdrop_image_chosen(item, outside.clone());
        let mut scene = src.editor.scene.clone();
        let root = base.join("Proj");
        let mut a = app();
        a.project = Some(operandi_core::Project::create(&root, "Proj").unwrap());
        a.adopt_scene_files(&mut scene);
        assert_eq!(
            Path::new(&scene.images[0].path),
            root.join("references/ref.png")
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Caches and captures are saved project-relative but never copied:
    /// they are often gigabytes.
    #[test]
    fn adopting_a_scene_leaves_caches_where_they_are() {
        let base = scratch("adopt-cache");
        let vdb = base.join("Elsewhere/smoke.vdb");
        std::fs::create_dir_all(vdb.parent().unwrap()).unwrap();
        std::fs::write(&vdb, b"voxels").unwrap();
        let mut a = app();
        let root = base.join("Project");
        a.project = Some(operandi_core::Project::create(&root, "Project").unwrap());
        a.file_io_preferences.copy_into_project = true;
        let mut scene = a.editor.scene.clone();
        scene.new_mesh().unwrap();
        scene.items.last_mut().unwrap().volume = Some(Box::new(operandi_core::volume::Volume {
            file: vdb.to_string_lossy().into_owned(),
            ..Default::default()
        }));
        a.adopt_scene_files(&mut scene);
        let item = scene.items.last().unwrap();
        assert_eq!(item.volume.as_ref().unwrap().file, vdb.to_string_lossy());
        assert!(!root.join("sourceimages/smoke.vdb").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn preset_adoption_copies_inputs_and_preserves_render_destinations() {
        use operandi_core::shader_tree::{NewLayer, OutputEffect, ShaderTreeEdit};
        use operandi_core::{Command, persistence};
        let base = scratch("preset-output");
        let library = base.join("Library");
        std::fs::create_dir(&library).unwrap();
        let texture = library.join("texture.png");
        let existing = library.join("previous.exr");
        let missing = library.join("next.exr");
        std::fs::write(&texture, b"texture pixels").unwrap();
        std::fs::write(&existing, b"previous render").unwrap();

        let mut a = app();
        let root = base.join("Project");
        a.project = Some(operandi_core::Project::create(&root, "Project").unwrap());
        a.file_io_preferences.copy_into_project = true;
        a.editor
            .scene
            .image_for_path(texture.to_str().unwrap(), 4, 4)
            .unwrap();
        let mut destinations = Vec::new();
        for (effect, path) in [
            (OutputEffect::IlluminationUnshadowed, &existing),
            (OutputEffect::DiffuseShadingUnshadowed, &missing),
        ] {
            a.editor
                .dispatch(Command::ShaderTree(ShaderTreeEdit::Add {
                    layer: NewLayer::RenderOutput(effect),
                    selected: None,
                }))
                .unwrap();
            let id = a.editor.scene.shader_tree.next_id - 1;
            a.editor
                .scene
                .shader_tree
                .outputs
                .entry(id)
                .or_default()
                .filename = path.to_str().unwrap().into();
            destinations.push((id, path));
        }
        let mut preset_scene = a.editor.scene.clone();
        a.adopt_scene_files(&mut preset_scene);
        let path = root.join("scenes/adopted.opscene");
        persistence::save(&path, &preset_scene).unwrap();
        let reopened = persistence::load(&path).unwrap();
        let copied = root.join("sourceimages/texture.png");
        assert_eq!(Path::new(&reopened.images[0].path), copied);
        assert_eq!(std::fs::read(copied).unwrap(), b"texture pixels");
        assert_eq!(
            std::fs::read_dir(root.join("sourceimages"))
                .unwrap()
                .count(),
            1
        );
        for (id, path) in destinations {
            assert_eq!(Path::new(&reopened.shader_tree.outputs[&id].filename), path);
        }
        assert_eq!(std::fs::read(texture).unwrap(), b"texture pixels");
        assert_eq!(std::fs::read(existing).unwrap(), b"previous render");
        assert!(!missing.exists());
        std::fs::remove_dir_all(base).unwrap();
    }
}
