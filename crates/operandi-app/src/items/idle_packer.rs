//! The idle packer (huge-scene plan, workstream E, step E3e).
//!
//! An editable mesh nobody is editing is stored packed (`PackedMesh`: flat
//! lists, a fraction of the memory) once the scene has been quiet for a
//! while. One mesh at a time is packed on a worker thread
//! (`MeshSlot::pack_job`); the packed form reaches the scene and its undo
//! steps without touching them, and the frame end's
//! `Editor::shed_open_copies` then frees the open form everywhere. An edit
//! made meanwhile is never packed: it has new content, and the job packs
//! the content it was given.
//!
//! Left alone: the active item's mesh (the one tools edit) and every mesh
//! while a tool is live. A mesh that is read again after packing opens
//! again (counted, `mesh_slot::read_opens`); one that keeps being opened
//! is kept open from then on (`REOPENS_BEFORE_GIVING_UP`,
//! `MeshSlot::keep_open`), so it isn't opened and shed every frame.
//!
//! On unless `OPERANDI_IDLE_PACK=0`. The huge-scene test measures it
//! (`idle_pack`, docs/HUGE_SCENE_TEST.md): on scene b it packs 1,999 of
//! 2,003 parts and the app's footprint falls about 1 GB, with orbit, save
//! and journal times unchanged (Mac, 2026-12-13).
use operandi_core::Editor;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// How long the scene must be unchanged before a mesh is packed: long
/// enough that a pause between two edits doesn't pack the mesh just to
/// open it again (design decision D5, "quiet ~2 s").
pub(crate) const PACK_QUIET: Duration = Duration::from_secs(2);
/// A packed mesh opened again this many times stays open: something reads
/// it every so often (D5, "back off on re-open").
const REOPENS_BEFORE_GIVING_UP: u32 = 2;
/// Polygons packed by one worker job: small meshes go together, so a
/// scene of thousands of parts isn't packed one part per frame (scene b's
/// 2,000 parts took 3.5 minutes so on the Mac); a big mesh goes alone.
const PACK_BATCH_POLYGONS: usize = 250_000;

#[derive(Default)]
pub(crate) struct IdlePacker {
    /// When the item list last changed, and its stamp then.
    quiet_since: Option<(Instant, u64)>,
    /// The job running on a worker: the contents' stamps, and where it
    /// says, for each, whether it packed it.
    running: Option<(Vec<u64>, mpsc::Receiver<Vec<bool>>)>,
    /// Contents packed here, by stamp, with how often each was found open
    /// again since.
    packed: HashMap<u64, u32>,
    /// Contents never to pack again: they kept being opened, or can't be
    /// packed.
    skip: HashSet<u64>,
    /// The last look found nothing left to pack.
    done: bool,
}

/// Whether the idle packer runs: unless `OPERANDI_IDLE_PACK=0`.
pub(crate) fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("OPERANDI_IDLE_PACK").map_or(true, |v| v != "0"))
}

impl IdlePacker {
    /// Called once a frame, before the frame end sheds open copies. Starts
    /// at most one job; says when to look again (a repaint), if it should.
    /// `busy`: the view is still filling in its picture; like a live tool,
    /// it restarts the quiet wait (packing then slowed scene b's first
    /// picture on the Mac).
    pub(crate) fn frame(
        &mut self,
        editor: &mut Editor,
        now: Instant,
        busy: bool,
    ) -> Option<Duration> {
        self.open_active(editor);
        self.note_reopened(editor);
        if let Some(done) = self.finished() {
            // The next frame's shed frees the open form.
            return Some(if done { Duration::ZERO } else { PACK_QUIET });
        }
        if self.running.is_some() {
            return Some(PACK_QUIET);
        }
        self.done = false;
        let stamp = editor.scene.items.stamp();
        let live = editor.session.live.is_some() || busy;
        match self.quiet_since {
            Some((_, seen)) if seen == stamp && !live => {}
            _ => {
                self.quiet_since = Some((now, stamp));
                return Some(PACK_QUIET);
            }
        }
        let (since, _) = self.quiet_since.expect("set above");
        let waited = now.saturating_duration_since(since);
        if waited < PACK_QUIET {
            return Some(PACK_QUIET - waited);
        }
        let started = self.start_next(editor);
        self.done = !started;
        started.then_some(PACK_QUIET)
    }

    /// Contents packed here, and contents given up on or unpackable (the
    /// huge-scene test prints them).
    #[cfg(test)]
    pub(crate) fn counts(&self) -> (usize, usize) {
        (self.packed.len(), self.skip.len())
    }

    /// Whether the last look found every mesh it may pack packed (the
    /// huge-scene test waits for this).
    #[cfg(test)]
    pub(crate) fn has_nothing_left(&self) -> bool {
        self.done && self.running.is_none()
    }

    /// The running job's answer, once it has one: whether it packed any.
    fn finished(&mut self) -> Option<bool> {
        let (_, done) = self.running.as_ref()?;
        let packed = match done.try_recv() {
            Ok(packed) => packed,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => Vec::new(),
        };
        let (stamps, _) = self.running.take().expect("looked at above");
        for (k, stamp) in stamps.into_iter().enumerate() {
            if packed.get(k).copied().unwrap_or(false) {
                self.packed.insert(stamp, 0);
            } else {
                self.skip.insert(stamp);
            }
        }
        Some(packed.contains(&true))
    }

    /// Opens the active item's mesh for good when the packer had packed it:
    /// the active mesh is the one about to be edited, and is never packed.
    /// Left packed, the first edit opened it once for the tool, once more
    /// for each copy of the item the view and the packer held, all in that
    /// one frame (scene b on WinDev: first edit's longest frame 48 ->
    /// 68 ms). Opened here, right after the command that made it active
    /// (and at each frame end), later copies share the one open form. It
    /// may be packed again once another item is active.
    pub(crate) fn open_active(&mut self, editor: &mut Editor) {
        let Some(active) = editor.scene.selection.item else {
            return;
        };
        // Found by reading first, as in `note_reopened`.
        let found = editor.scene.items.iter().position(|item| {
            item.id == active
                && !item.is_static_mesh()
                && item.mesh.has_packed()
                && self.packed.contains_key(&item.mesh.stamp())
        });
        if let Some(k) = found {
            self.packed.remove(&editor.scene.items[k].mesh.stamp());
            editor.scene.items[k].mesh.keep_open();
        }
    }

    /// Counts the contents packed here that something has opened again
    /// (they have a spare open copy before the frame end sheds it); one
    /// opened too often is kept open from then on.
    fn note_reopened(&mut self, editor: &mut Editor) {
        // Found by reading first: borrowing the list mutably gives it a new
        // stamp (stamped_items.rs), which only a mesh given up on needs.
        let mut give_up = Vec::new();
        for (k, item) in editor.scene.items.iter().enumerate() {
            let stamp = item.mesh.stamp();
            if item.mesh.has_spare_open()
                && let Some(count) = self.packed.get_mut(&stamp)
            {
                *count += 1;
                if *count >= REOPENS_BEFORE_GIVING_UP {
                    self.skip.insert(stamp);
                    give_up.push(k);
                }
            }
        }
        for k in give_up {
            editor.scene.items[k].mesh.keep_open();
        }
    }

    /// Starts packing the next meshes that should be packed, up to
    /// `PACK_BATCH_POLYGONS` (at least one); false when there are none.
    fn start_next(&mut self, editor: &Editor) -> bool {
        let active = editor.scene.selection.item;
        // A mesh several items show (instances, Replicas' sources) stays
        // open: the instanced drawing and edits through any of its items
        // kept opening and rebuilding it (scene c on the Mac: first edit
        // 3 -> 21 s).
        let mut shown_by: HashMap<u64, usize> = HashMap::new();
        for item in editor.scene.items.iter() {
            *shown_by.entry(item.mesh.stamp()).or_default() += 1;
        }
        let shared = |item: &operandi_core::Item| {
            item.instance_of.is_some() || shown_by.get(&item.mesh.stamp()).is_some_and(|&n| n > 1)
        };
        let mut polygons = 0;
        let mut stamps = Vec::new();
        let mut jobs = Vec::new();
        for item in editor.scene.items.iter() {
            let stamp = item.mesh.stamp();
            if Some(item.id) == active
                || self.skip.contains(&stamp)
                || item.is_static_mesh()
                || shared(item)
                || stamps.contains(&stamp)
            {
                continue;
            }
            let Some(job) = item.mesh.pack_job() else {
                continue;
            };
            let count = item.mesh.polygon_count();
            if !jobs.is_empty() && polygons + count > PACK_BATCH_POLYGONS {
                break;
            }
            polygons += count;
            stamps.push(stamp);
            jobs.push(job);
        }
        if jobs.is_empty() {
            return false;
        }
        let (tell, done) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tell.send(jobs.into_iter().map(|job| job.run()).collect());
        });
        self.running = Some((stamps, done));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use operandi_core::Command;

    /// An editor with a 2,048-polygon sphere (not active) and a box (the
    /// active item). Returns the sphere's id.
    fn scene() -> (Editor, u64) {
        let mut e = Editor::default();
        e.dispatch(Command::NewMesh).unwrap();
        let sphere = operandi_core::radial::globe_geometry(
            glam::DVec3::ZERO,
            operandi_core::radial::RadialParameters {
                radius: glam::DVec3::ONE,
                sides: 64,
                segments: 32,
            },
        )
        .unwrap();
        let id = e.scene.active().unwrap().id;
        e.scene.active_mut().unwrap().mesh = sphere.into();
        e.dispatch(Command::NewMesh).unwrap();
        (e, id)
    }

    /// Frames from `start`, one each 100 ms, until the packer has nothing
    /// more to do or `frames` have passed; sheds like the app's frame end.
    fn run(packer: &mut IdlePacker, e: &mut Editor, start: Instant, frames: u32) {
        for f in 0..frames {
            let now = start + Duration::from_millis(100 * u64::from(f));
            let again = packer.frame(e, now, false);
            e.shed_open_copies();
            if again.is_none() {
                return;
            }
            // Let a worker finish between frames.
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_quiet_scene_packs_meshes_nobody_is_editing() {
        let (mut e, id) = scene();
        let active = e.scene.active().unwrap().id;
        let mut packer = IdlePacker::default();
        let start = Instant::now();
        // Not before the scene has been quiet for `PACK_QUIET`.
        run(&mut packer, &mut e, start, 15);
        assert!(!e.scene.item(id).unwrap().mesh.has_packed());
        run(&mut packer, &mut e, start + PACK_QUIET, 200);
        let mesh = &e.scene.item(id).unwrap().mesh;
        assert!(mesh.is_packed(), "packed and its open form shed");
        assert!(packer.has_nothing_left());
        assert!(!e.scene.item(active).unwrap().mesh.has_packed());
        // It still saves, and undo and redo still step past it.
        let packed = e.scene.clone();
        operandi_core::persistence::encode(&e.scene).unwrap();
        e.dispatch(Command::Undo).unwrap();
        e.dispatch(Command::Redo).unwrap();
        assert!(e.scene == packed);
    }

    #[test]
    fn a_packed_mesh_opens_for_good_when_it_becomes_active() {
        let (mut e, id) = scene();
        let other = e.scene.active().unwrap().id;
        let mut packer = IdlePacker::default();
        let start = Instant::now();
        run(&mut packer, &mut e, start, 1);
        run(&mut packer, &mut e, start + PACK_QUIET, 200);
        assert!(e.scene.item(id).unwrap().mesh.is_packed());
        let before = e.scene.item(id).unwrap().mesh.clone();
        // Picking the item makes it the one about to be edited.
        e.scene.selection.item = Some(id);
        let later = start + PACK_QUIET * 3;
        packer.frame(&mut e, later, false);
        e.shed_open_copies();
        let mesh = &e.scene.item(id).unwrap().mesh;
        assert!(
            !mesh.has_packed(),
            "open, with no packed form to shed back to"
        );
        assert!(*mesh == before, "the same mesh");
        // It stays open while active, however long the scene is quiet,
        run(&mut packer, &mut e, later + PACK_QUIET, 200);
        assert!(!e.scene.item(id).unwrap().mesh.has_packed());
        // and packs again once another item is active.
        e.scene.selection.item = Some(other);
        let last = later + PACK_QUIET * 3;
        run(&mut packer, &mut e, last, 1);
        run(&mut packer, &mut e, last + PACK_QUIET, 200);
        assert!(e.scene.item(id).unwrap().mesh.is_packed());
    }

    #[test]
    fn a_mesh_several_items_show_stays_open() {
        let (mut e, id) = scene();
        let mesh = e.scene.item(id).unwrap().mesh.clone();
        e.dispatch(Command::NewMesh).unwrap();
        e.scene.active_mut().unwrap().mesh = mesh;
        e.dispatch(Command::NewMesh).unwrap();
        let mut packer = IdlePacker::default();
        let start = Instant::now();
        run(&mut packer, &mut e, start, 15);
        run(&mut packer, &mut e, start + PACK_QUIET, 50);
        assert!(!e.scene.item(id).unwrap().mesh.has_packed());
        assert!(packer.has_nothing_left());
    }

    #[test]
    fn a_filling_view_restarts_the_wait() {
        let (mut e, id) = scene();
        let mut packer = IdlePacker::default();
        let start = Instant::now();
        packer.frame(&mut e, start, false);
        packer.frame(&mut e, start + Duration::from_secs(1), true);
        packer.frame(&mut e, start + PACK_QUIET, false);
        assert!(packer.running.is_none());
        assert!(!e.scene.item(id).unwrap().mesh.has_packed());
    }

    #[test]
    fn a_change_or_a_live_tool_restarts_the_wait() {
        let (mut e, id) = scene();
        let mut packer = IdlePacker::default();
        let start = Instant::now();
        run(&mut packer, &mut e, start, 15);
        e.dispatch(Command::NewMesh).unwrap();
        // 2.5 s after the first frame, but only 1 s after the change.
        run(
            &mut packer,
            &mut e,
            start + Duration::from_millis(1_500),
            10,
        );
        assert!(!e.scene.item(id).unwrap().mesh.has_packed());
    }

    #[test]
    fn a_mesh_that_keeps_being_read_stays_open() {
        let (mut e, id) = scene();
        let mut packer = IdlePacker::default();
        let start = Instant::now() + PACK_QUIET;
        run(&mut packer, &mut e, Instant::now(), 1);
        run(&mut packer, &mut e, start, 200);
        assert!(e.scene.item(id).unwrap().mesh.is_packed());
        for f in 0..REOPENS_BEFORE_GIVING_UP {
            // Something reads it through `Deref` each frame.
            let _ = e.scene.item(id).unwrap().mesh.faces.len();
            let now = start + Duration::from_secs(30 + u64::from(f));
            packer.frame(&mut e, now, false);
            e.shed_open_copies();
        }
        let mesh = &e.scene.item(id).unwrap().mesh;
        assert!(!mesh.is_packed() && !mesh.has_packed(), "kept open");
        let later = start + Duration::from_secs(60);
        run(&mut packer, &mut e, later, 1);
        run(&mut packer, &mut e, later + PACK_QUIET, 50);
        assert!(!e.scene.item(id).unwrap().mesh.has_packed(), "not again");
    }
}

#[cfg(test)]
mod pick_tests {
    use super::*;

    /// The picking surface keeps the items it was built from: once a
    /// mesh is packed and shed, the surface lets go of its open form too
    /// (Mac huge-scene run, scene b: it held 1,936 of 2,003).
    #[test]
    fn the_picking_surface_lets_go_of_a_packed_mesh() {
        let mut a = crate::Operandi::empty();
        a.initialize_new_document();
        a.run(operandi_core::Command::NewMesh);
        let sphere = operandi_core::radial::globe_geometry(
            glam::DVec3::ZERO,
            operandi_core::radial::RadialParameters {
                radius: glam::DVec3::ONE,
                sides: 64,
                segments: 32,
            },
        )
        .unwrap();
        a.editor.scene.active_mut().unwrap().mesh = sphere.into();
        let id = a.editor.scene.active().unwrap().id;
        a.run(operandi_core::Command::NewMesh);
        a.pick_surface();
        // The rollover's last look keeps its items too.
        assert!(a.surface_cache.settled(&a.editor.scene));
        let open = a.editor.scene.item(id).unwrap().mesh.shared().downgrade();
        let mut packer = IdlePacker::default();
        let start = Instant::now();
        for f in 0..50u64 {
            let now = start + PACK_QUIET + Duration::from_millis(100 * f);
            packer.frame(&mut a.editor, now, false);
            if a.editor.shed_open_copies() > 0 {
                a.surface_cache.shed_open_copies(&a.editor.scene);
            }
            a.pick_surface();
            std::thread::sleep(Duration::from_millis(5));
            if a.editor.scene.item(id).unwrap().mesh.is_packed() && !open.is_alive() {
                break;
            }
        }
        assert!(a.editor.scene.item(id).unwrap().mesh.is_packed());
        assert!(!open.is_alive(), "nothing keeps the open form");
        // The cache now shares the scene's handle: comparing stays cheap.
        let builds = a.surface_cache.builds();
        a.pick_surface();
        assert_eq!(a.surface_cache.builds(), builds);
    }
}
