//! Big model files (OBJ, STL, PLY, FBX...) import on a worker thread
//! behind the import progress window (kit_import_ui.rs), so the app keeps
//! drawing, shows how far the import is and offers Cancel. A 4.5 GB OBJ
//! took about 17 s to read; before this the window simply stopped for
//! that long. Smaller files still import at once: a window that flashes
//! up for a moment helps nobody.
//!
//! The progress window follows the kit import's (docs/KITS.md, "Progress
//! and Cancel"): the bar, what it's doing, the seconds so far, and Cancel
//! (UIC-85: Esc cancels). Cancel leaves the scene as it was.
//!
//! USD files keep importing at once: their reader is a C++ library this
//! hasn't been checked with off the main thread yet.
use crate::files::import_memory::MemoryGuard;
use crate::files::kit_import_ui::Destination;
use crate::*;
use operandi_core::interchange::{self, IoOptions, Steps};
use std::path::Path;

/// Files at least this big import in the background. An OBJ this size
/// (about 400,000 triangles) reads in well under a second on a laptop,
/// so only files that would hold the window still for a noticeable time
/// show the progress window.
pub(crate) const BACKGROUND_BYTES: u64 = 32 << 20;

/// Whether `path` imports in the background (`start_file_import`).
pub(crate) fn reads_in_background(path: &Path) -> bool {
    interchange::is_importable(path)
        && !interchange::is_usd(path)
        && std::fs::metadata(path).is_ok_and(|m| m.len() >= BACKGROUND_BYTES)
}

impl Operandi {
    /// Imports `path` with the built-in readers on a worker thread behind
    /// the progress window; the result goes `to` the new or the current
    /// scene, as an import done at once would.
    pub(crate) fn start_file_import(&mut self, path: &Path, to: Destination) {
        self.start_file_import_with(path, to, interchange::io_options());
    }

    /// [`Self::start_file_import`] with File I/O options `io` (the OBJ
    /// import dialog's, obj_import_dialog.rs).
    pub(crate) fn start_file_import_with(&mut self, path: &Path, to: Destination, io: IoOptions) {
        let worker_path = path.to_path_buf();
        self.start_import_job(path, to, move |watch| {
            // The options are per thread and a new thread starts from the
            // defaults: hand it the preferences (units, up axis, groups)
            // this import was asked with.
            interchange::set_io_options(io);
            // Stops with a message, instead of the app being closed by
            // the system, when the file needs more memory than is left.
            let guard = MemoryGuard::new(watch);
            let result =
                interchange::import_watched(&worker_path, &Default::default(), Steps::new(&guard));
            guard.explain(result)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::import_into::ImportKinds;
    use operandi_core::user_defaults::{self, UserDefaults};

    /// A file in a folder of its own for this test run.
    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("operandi-background-import-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    /// An OBJ of `n` by `n` quads.
    fn grid_obj(n: usize) -> String {
        let mut text = String::new();
        for z in 0..=n {
            for x in 0..=n {
                text.push_str(&format!("v {x} 0 {z}\n"));
            }
        }
        let at = |x: usize, z: usize| z * (n + 1) + x + 1;
        for z in 0..n {
            for x in 0..n {
                text.push_str(&format!(
                    "f {} {} {} {}\n",
                    at(x, z),
                    at(x, z + 1),
                    at(x + 1, z + 1),
                    at(x + 1, z)
                ));
            }
        }
        text
    }

    /// Runs the frames' polling until the import job is done.
    fn finish(a: &mut Operandi) {
        let ctx = egui::Context::default();
        let started = std::time::Instant::now();
        while a.kit_import_job.is_some() {
            assert!(
                started.elapsed().as_secs() < 60,
                "the import never finished"
            );
            let _ = ctx.run(Default::default(), |ctx| a.kit_import_dialogs(ctx));
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn only_big_model_files_import_in_the_background() {
        let small = temp("small.obj");
        std::fs::write(&small, grid_obj(2)).unwrap();
        assert!(!reads_in_background(&small));
        let big = temp("big.obj");
        let file = std::fs::File::create(&big).unwrap();
        file.set_len(BACKGROUND_BYTES).unwrap();
        assert!(reads_in_background(&big));
        // Not a model file, or a USD file: never.
        let scene = temp("big.opscene");
        std::fs::File::create(&scene)
            .unwrap()
            .set_len(BACKGROUND_BYTES)
            .unwrap();
        assert!(!reads_in_background(&scene));
        let usd = temp("big.usda");
        std::fs::File::create(&usd)
            .unwrap()
            .set_len(BACKGROUND_BYTES)
            .unwrap();
        assert!(!reads_in_background(&usd));
    }

    /// File > Open of a big file: the result replaces the document as an
    /// unsaved scene, as importing it at once does, and the progress
    /// reached the end.
    #[test]
    fn a_background_import_opens_as_an_unsaved_scene() {
        let path = temp("grid.obj");
        std::fs::write(&path, grid_obj(20)).unwrap();
        let mut a = Operandi::empty();
        a.initialize_new_document();
        a.start_file_import(&path, Destination::NewScene);
        let watch = a.kit_import_job.as_ref().unwrap().watch.clone();
        finish(&mut a);
        assert!(a.status.starts_with("Imported grid.obj"), "{}", a.status);
        let mesh = a.editor.scene.items.iter().find(|i| i.is_mesh()).unwrap();
        assert_eq!(mesh.mesh.faces.len(), 400);
        assert!(a.path.is_none() && a.dirty());
        assert!(watch.progress().fraction.is_some_and(|f| f > 0.8));
    }

    /// File > Import of a big file joins the current scene in one undo
    /// step.
    #[test]
    fn a_background_import_into_the_scene_is_one_undo_step() {
        let path = temp("into.obj");
        std::fs::write(&path, grid_obj(4)).unwrap();
        let mut a = crate::tests::box_app();
        let count = a.editor.scene.items.len();
        let undo = a.editor.history.undo.len();
        a.start_file_import(
            &path,
            Destination::Current {
                kinds: ImportKinds::default(),
                rest_at: None,
            },
        );
        finish(&mut a);
        assert_eq!(a.editor.scene.items.len(), count + 1, "{}", a.status);
        assert_eq!(a.editor.history.undo.len(), undo + 1);
    }

    /// A big file follows Preferences > Defaults as a small one does: they
    /// are per thread, and the worker starts from the factory ones.
    #[test]
    fn a_background_import_follows_the_users_defaults() {
        let path = temp("defaults.obj");
        std::fs::write(&path, grid_obj(2)).unwrap();
        user_defaults::set_current(UserDefaults {
            subdivision_level: 4,
            catmull_clark_level: 3,
            auto_uv_map: true,
            auto_item_masks: true,
            ..Default::default()
        });
        let direct = interchange::import(&path).unwrap().scene;
        let mut a = Operandi::empty();
        a.initialize_new_document();
        a.start_file_import(&path, Destination::NewScene);
        finish(&mut a);
        user_defaults::set_current(UserDefaults::default());

        let mesh = |s: &operandi_core::Scene| {
            let item = s.items.iter().find(|i| i.is_mesh()).unwrap();
            let maps: Vec<String> = item.mesh.uv_maps.keys().cloned().collect();
            (item.subdivision.clone(), maps)
        };
        let layers = |s: &operandi_core::Scene| -> Vec<String> {
            s.shader_tree.nodes.iter().map(|n| n.name.clone()).collect()
        };
        assert_eq!(mesh(&a.editor.scene), mesh(&direct), "{}", a.status);
        assert_eq!(layers(&a.editor.scene), layers(&direct));
    }

    /// Cancel leaves the document as it was.
    #[test]
    fn a_canceled_background_import_changes_nothing() {
        let path = temp("canceled.obj");
        std::fs::write(&path, grid_obj(20)).unwrap();
        let mut a = crate::tests::box_app();
        let before = a.editor.scene.clone();
        a.start_file_import(&path, Destination::NewScene);
        a.kit_import_job.as_ref().unwrap().watch.cancel();
        finish(&mut a);
        assert!(a.editor.scene == before);
        assert!(a.status.contains("canceled"), "{}", a.status);
    }
}
