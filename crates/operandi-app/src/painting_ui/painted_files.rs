//! Unsaved paint in renders (#2638). The renderers read images from files,
//! so an image painted since its last save is handed to them as a temporary
//! picture file. Only the copy of the scene a renderer gets names it: the
//! document, its Images list and Save Image never see it.
use operandi_core::backdrop::SceneImage;
use operandi_core::paint::pixels::{self, PaintImage};
use operandi_core::{Editor, Scene, Shared};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// The newest pictures of one image that keep their files: a render that is
/// still loading may read the one before the last stroke.
const KEPT_PICTURES: usize = 8;

/// A picture on disk. Holding the pixels keeps their address theirs, so
/// the same buffer (after an undo, say) finds its file again.
struct Written {
    image: u64,
    pixels: Arc<PaintImage>,
    path: PathBuf,
}

/// The temporary picture files of this window's unsaved paint, oldest
/// first. They go when it closes.
#[derive(Default)]
pub(crate) struct PaintedFiles {
    folder: Option<PathBuf>,
    written: Vec<Written>,
    /// Pictures written so far: each gets a file name of its own, since
    /// Cycles keeps what it read under a name.
    count: u64,
}

impl PaintedFiles {
    /// Names a file holding its paint for every image of `scene` (a copy
    /// about to be rendered) that `editor` has unsaved paint for. An image
    /// whose file can't be written keeps its name; the error is returned.
    pub(crate) fn name_in(&mut self, editor: &Editor, scene: &mut Scene) -> Result<(), String> {
        let mut result = Ok(());
        for id in editor.changed_images() {
            let Some(image) = scene.images.iter_mut().find(|i| i.id == id) else {
                continue;
            };
            let Some(pixels) = editor.scene.paint.buffers.get(&id) else {
                continue;
            };
            match self.file_of(id, pixels) {
                Ok(path) => image.path = path.to_string_lossy().into_owned(),
                Err(e) => result = Err(format!("Unsaved paint isn't in the render: {e}")),
            }
        }
        result
    }

    /// A copy of `scene` for a live view, with unsaved paint readable from
    /// files. A failure goes to the log: the view draws on without it.
    pub(crate) fn view_scene(&mut self, editor: &Editor, scene: &Scene) -> Scene {
        let mut copy = scene.clone();
        if let Err(e) = self.name_in(editor, &mut copy) {
            crate::log_ring::log_line!("Live view: {e}");
        }
        copy
    }

    /// Names the files in `editor`'s own scene and returns its Images list
    /// as it was. Put it back before anything else sees the scene.
    fn swap_in(&mut self, editor: &mut Editor) -> (Shared<Vec<SceneImage>>, Result<(), String>) {
        let own = editor.scene.images.clone();
        let mut copy = editor.scene.clone();
        let result = self.name_in(editor, &mut copy);
        editor.scene.images = copy.images;
        (own, result)
    }

    /// The file holding `pixels`, written the first time they're asked for.
    fn file_of(&mut self, image: u64, pixels: &Arc<PaintImage>) -> Result<PathBuf, String> {
        if let Some(w) = self
            .written
            .iter()
            .find(|w| Arc::ptr_eq(&w.pixels, pixels) && w.path.exists())
        {
            return Ok(w.path.clone());
        }
        let folder = self.folder()?;
        self.count += 1;
        // The type Save Image gives a new image of this depth: what shows
        // now is what shows once it's saved.
        let extension = pixels::FileType::default_for(pixels.depth).extension();
        let path = folder.join(format!("{}.{extension}", self.count));
        pixels::io::save(pixels, &path)?;
        self.written.push(Written {
            image,
            pixels: pixels.clone(),
            path: path.clone(),
        });
        self.drop_oldest(image);
        Ok(path)
    }

    fn drop_oldest(&mut self, image: u64) {
        let kept = self.written.iter().filter(|w| w.image == image).count();
        if kept > KEPT_PICTURES
            && let Some(oldest) = self.written.iter().position(|w| w.image == image)
        {
            // Best effort: the whole folder goes on closing anyway.
            let _ = std::fs::remove_file(self.written.remove(oldest).path);
        }
    }

    /// This window's own folder in the system's temporary one.
    fn folder(&mut self) -> Result<PathBuf, String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let folder = self.folder.get_or_insert_with(|| {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            std::env::temp_dir().join(format!("operandi-paint-{}-{n}", std::process::id()))
        });
        std::fs::create_dir_all(&*folder)
            .map_err(|e| format!("Cannot make {}: {e}", folder.display()))?;
        Ok(folder.clone())
    }
}

impl Drop for PaintedFiles {
    fn drop(&mut self) {
        if let Some(folder) = &self.folder {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}

impl crate::Operandi {
    /// Runs `work`, which sets up a render from the editor's scene, with
    /// unsaved paint readable from files.
    pub(crate) fn with_painted_files<T>(&mut self, work: impl FnOnce(&mut Self) -> T) -> T {
        let (own, written) = self.painting.files.swap_in(&mut self.editor);
        let result = work(self);
        self.editor.scene.images = own;
        self.report_painted_files(written);
        result
    }

    /// A copy of the scene about to be rendered, with unsaved paint
    /// readable from files.
    pub(crate) fn name_painted_files(&mut self, scene: &mut Scene) {
        let written = self.painting.files.name_in(&self.editor, scene);
        self.report_painted_files(written);
    }

    fn report_painted_files(&mut self, written: Result<(), String>) {
        if let Err(e) = written {
            self.status = e;
        }
    }

    /// A brush stroke is going on: its pixels change every frame, so
    /// renders wait for its end.
    pub(crate) fn paint_stroke_running(&self) -> bool {
        self.painting.brush.live.is_some()
    }
}
