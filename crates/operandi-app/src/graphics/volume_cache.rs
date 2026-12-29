//! VDB Volume voxels read in the background (volume.rs, volume_bricks.rs):
//! one entry per file and read settings, shared by every item and view
//! that shows it. Reading a big cache takes a second or more, so it runs
//! on its own thread and the viewport draws the volume's box until the
//! bricks are ready; an error is kept so it is shown once, not retried
//! every frame. Each deformed item's field (volume_deform_cache.rs) is
//! kept here too, so one poll collects both.
//!
//! Sequences (volume_sequence.rs) are one entry per frame. The frames
//! after the shown one are read ahead, up to Cache Frames are kept, and a
//! frame not read yet shows the nearest one that is, as VDBKit does
//! (`vdb_render.hpp`, `requestFrame` / `residentNearest`). Fire is
//! coloured by the hot range of every frame read so far, so it doesn't
//! flicker as each frame's own range changes.
use operandi_core::volume::{Volume, VolumeSource};
use operandi_core::volume_bricks::{Bricks, LoadOptions};
use operandi_core::volume_sequence::SequenceName;

/// Frames share a heat range only when read with the same settings.
fn heat_key(source: &VolumeSource) -> Option<VolumeSource> {
    let key = SequenceName::split(&source.file)?.key();
    Some(VolumeSource {
        file: key,
        ..source.clone()
    })
}

/// Widens the heat range of the sequence `source` belongs to.
fn widen_hot(hot: &mut BTreeMap<VolumeSource, [f32; 2]>, source: &VolumeSource, bricks: &Bricks) {
    let Some(key) = heat_key(source) else {
        return;
    };
    let [lo, hi] = bricks.temperature_range;
    // A cold frame carries the renderer's fallback range, not measured heat.
    if [lo, hi] == [0.0, 1.0] {
        return;
    }
    if !(lo.is_finite() && hi.is_finite()) {
        return;
    }
    hot.entry(key)
        .and_modify(|r| *r = [r[0].min(lo), r[1].max(hi)])
        .or_insert([lo, hi]);
}
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant, SystemTime};

/// Volumes kept read but unused before the oldest is let go (more while
/// sequences play: their Cache Frames).
const KEEP_UNUSED: usize = 4;
/// Sequence frames read ahead of the shown one.
const READ_AHEAD: i64 = 2;

/// Which read frame holds the screen while `now` loads, lower first: the
/// nearest frame before it, then the nearest after it (a frame read ahead
/// only when nothing earlier is read).
fn held_rank(now: Option<i64>, file: &str) -> (bool, i64) {
    let number = SequenceName::split(file).map(|n| n.number);
    match (now, number) {
        (Some(now), Some(n)) => (n > now, (n - now).abs()),
        _ => (true, i64::MAX),
    }
}

/// Where one source is.
#[derive(Clone, Debug)]
pub enum VolumeState {
    Loading,
    Ready(Arc<Bricks>),
    Failed(String),
}

struct Entry {
    state: VolumeState,
    pending: Option<mpsc::Receiver<Result<Bricks, String>>>,
    /// The frame it was last asked for (for letting unused ones go).
    used: u64,
    /// The file as it was when this read started, so a kit or tool that
    /// rewrites the same path shows its new voxels.
    stamp: FileStamp,
    /// When `stamp` was last compared with the disk.
    checked: Instant,
}

/// How often a shown file is compared with the disk (one `stat` each).
const CHECK_EVERY: Duration = Duration::from_millis(250);

/// What tells a rewritten file from the one read: its size and
/// modification time, and for a path whose voxels are served from memory
/// (volume_memory.rs, `operandi.serve_volume`) its serving generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileStamp {
    len: Option<u64>,
    modified: Option<SystemTime>,
    served: bool,
    generation: u64,
}

impl FileStamp {
    /// The path's stamp now. A served path isn't looked at on disk (no
    /// `stat`): serving it again changes its generation.
    fn of(path: &Path) -> Self {
        let (served, generation) = operandi_core::volume_memory::state(path);
        let meta = if served {
            None
        } else {
            std::fs::metadata(path).ok()
        };
        FileStamp {
            len: meta.as_ref().map(|m| m.len()),
            modified: meta.and_then(|m| m.modified().ok()),
            served,
            generation,
        }
    }
}

/// Starts reading `source` on its own thread.
fn start_read(source: &VolumeSource) -> Result<mpsc::Receiver<Result<Bricks, String>>, String> {
    let (tx, rx) = mpsc::channel();
    let path = std::path::PathBuf::from(source.file.trim());
    let options = LoadOptions::of(source);
    std::thread::Builder::new()
        .name("Operandi VDB read".into())
        .spawn(move || {
            let _ = tx.send(operandi_core::volume_bricks::load(&path, &options));
        })
        .map(|_| rx)
        .map_err(|e| format!("Can't start reading: {e}"))
}

#[derive(Default)]
pub struct VolumeCache {
    entries: BTreeMap<VolumeSource, Entry>,
    frame: u64,
    /// Deformed items' fields (volume_stack.rs in the core).
    pub deforms: crate::volume_deform_cache::VolumeDeforms,
    /// Each sequence's frames on disk, by its picked file (scanned once;
    /// Reload File scans again). `None`: the file has no run on disk.
    ranges: BTreeMap<String, Option<(i64, i64)>>,
    /// Each sequence's heat range for the frames read with these settings.
    hot: BTreeMap<VolumeSource, [f32; 2]>,
    /// Extra unused entries kept for playing sequences (their Cache
    /// Frames), set each frame by `keep_for`.
    extra_keep: usize,
}

impl VolumeCache {
    /// Start a new frame: collect what finished reading. True when
    /// something did (the views redraw).
    pub fn poll(&mut self) -> bool {
        self.frame += 1;
        let mut changed = self.deforms.poll();
        for (source, entry) in self.entries.iter_mut() {
            if let Some(rx) = &entry.pending {
                match rx.try_recv() {
                    Ok(result) => {
                        entry.state = match result {
                            Ok(b) => VolumeState::Ready(Arc::new(b)),
                            Err(e) => VolumeState::Failed(e),
                        };
                        if let VolumeState::Ready(b) = &entry.state {
                            widen_hot(&mut self.hot, source, b);
                        }
                        entry.pending = None;
                        changed = true;
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                    Err(mpsc::TryRecvError::Disconnected) => {
                        entry.state = VolumeState::Failed("Reading the file stopped".into());
                        entry.pending = None;
                        changed = true;
                    }
                }
            }
        }
        // Let the oldest unused volumes go (their memory is the point).
        let mut unused: Vec<(u64, VolumeSource)> = self
            .entries
            .iter()
            .filter(|(_, e)| e.used + 1 < self.frame && e.pending.is_none())
            .map(|(k, e)| (e.used, k.clone()))
            .collect();
        let keep = KEEP_UNUSED + self.extra_keep;
        if unused.len() > keep {
            unused.sort();
            for (_, key) in &unused[..unused.len() - keep] {
                self.entries.remove(key);
            }
        }
        changed
    }

    /// Whether a file is still being read (the app keeps repainting).
    pub fn loading(&self) -> bool {
        self.entries.values().any(|e| e.pending.is_some()) || self.deforms.running()
    }

    /// `source`'s state, starting to read it the first time it is asked,
    /// and again when its file changed on disk (looked at no more often
    /// than [`CHECK_EVERY`]) or its served voxels did (at once). While a
    /// changed file is read the old voxels stay on screen.
    pub fn get(&mut self, source: &VolumeSource) -> Option<VolumeState> {
        if source.file.trim().is_empty() {
            return None;
        }
        let frame = self.frame;
        let path = Path::new(source.file.trim());
        let entry = self.entries.entry(source.clone()).or_insert_with(|| {
            let stamp = FileStamp::of(path);
            let (state, pending) = match start_read(source) {
                Ok(rx) => (VolumeState::Loading, Some(rx)),
                Err(e) => (VolumeState::Failed(e), None),
            };
            Entry {
                state,
                pending,
                used: frame,
                stamp,
                checked: Instant::now(),
            }
        });
        entry.used = frame;
        if entry.pending.is_none() {
            // Served voxels change by generation, a lookup with no stat.
            let (served, generation) = operandi_core::volume_memory::state(path);
            let changed_served =
                (served, generation) != (entry.stamp.served, entry.stamp.generation);
            if changed_served || (!served && entry.checked.elapsed() >= CHECK_EVERY) {
                entry.checked = Instant::now();
                let now = FileStamp::of(path);
                if now != entry.stamp {
                    entry.stamp = now;
                    match start_read(source) {
                        Ok(rx) => entry.pending = Some(rx),
                        Err(e) => entry.state = VolumeState::Failed(e),
                    }
                }
            }
        }
        Some(entry.state.clone())
    }

    /// `source`'s state, without starting to read it.
    pub fn peek(&self, source: &VolumeSource) -> Option<&VolumeState> {
        self.entries.get(source).map(|e| &e.state)
    }

    /// Read `volume`'s file again (it changed on disk): every frame of a
    /// sequence, and its range on disk.
    pub fn reload(&mut self, volume: &Volume) {
        let source = volume.source_key();
        self.entries.remove(&source);
        if let Some(name) = SequenceName::split(&volume.file) {
            let key = name.key();
            self.entries
                .retain(|s, _| SequenceName::split(&s.file).is_none_or(|n| n.key() != key));
            self.hot.retain(|source, _| source.file != key);
        }
        self.ranges.remove(volume.file.trim());
    }

    /// The frames of `volume`'s sequence on disk, scanned the first time.
    pub fn sequence_range(&mut self, volume: &Volume) -> Option<(i64, i64)> {
        if !volume.plays_sequence() {
            return None;
        }
        let file = volume.file.trim().to_owned();
        *self
            .ranges
            .entry(file)
            .or_insert_with(|| SequenceName::split(&volume.file).and_then(|n| n.scan()))
    }

    /// The range, if it was scanned already.
    fn known_range(&self, volume: &Volume) -> Option<(i64, i64)> {
        if !volume.plays_sequence() {
            return None;
        }
        self.ranges.get(volume.file.trim()).copied().flatten()
    }

    /// Which source shows `volume` at scene frame `frame`.
    pub fn source_at(&mut self, volume: &Volume, frame: i64) -> VolumeSource {
        let range = self.sequence_range(volume);
        volume.source_key_at(frame, range)
    }

    /// What shows `volume` at scene frame `frame`: its frame's voxels,
    /// else (a sequence frame still being read) the nearest frame that is
    /// read. Starts reading the frame and, for a sequence, the next ones.
    pub fn shown(&mut self, volume: &Volume, frame: i64) -> Option<VolumeState> {
        let range = self.sequence_range(volume);
        let state = self.get(&volume.source_key_at(frame, range));
        if !volume.plays_sequence() {
            return state;
        }
        for ahead in 1..=READ_AHEAD {
            self.get(&volume.source_key_at(frame + ahead, range));
        }
        match state {
            Some(VolumeState::Ready(_)) | None => state,
            other => self
                .nearest_ready(volume, frame, range)
                .map(VolumeState::Ready)
                .or(other),
        }
    }

    /// A simulation publishes the exact file for the current frame. The
    /// next frames already written beside it are read ahead, as for a
    /// sequence, so playing a cached simulation doesn't wait for each
    /// frame to be read (#1078). While the frame loads, the read frame of
    /// this domain and setup nearest before it stays on screen (never one
    /// read ahead), without applying an imported sequence's frame offset.
    pub fn shown_simulated(&mut self, volume: &Volume) -> Option<VolumeState> {
        let source = volume.source_key();
        let state = self.get(&source);
        let name = SequenceName::split(&source.file);
        if let Some(name) = &name {
            for ahead in 1..=READ_AHEAD {
                let file = name.frame_path(name.number + ahead);
                // Frames are renamed into place once written whole, so a
                // file there can be read; one not written yet is skipped.
                if Path::new(&file).exists() {
                    self.get(&VolumeSource {
                        file,
                        ..source.clone()
                    });
                }
            }
        }
        if !matches!(state, Some(VolumeState::Loading)) {
            return state;
        }
        let folder = Path::new(&source.file).parent()?;
        let now = name.as_ref().map(|n| n.number);
        let ready = self
            .entries
            .iter_mut()
            .filter(|(key, entry)| {
                matches!(entry.state, VolumeState::Ready(_))
                    && Path::new(&key.file).parent() == Some(folder)
                    && key.density_grid == source.density_grid
                    && key.temperature_grid == source.temperature_grid
                    && key.cutoff_bits == source.cutoff_bits
                    && key.max_memory == source.max_memory
            })
            .min_by_key(|(key, _)| held_rank(now, &key.file));
        if let Some((_, entry)) = ready {
            entry.used = self.frame;
            return Some(entry.state.clone());
        }
        state
    }

    /// What [`shown_simulated`](Self::shown_simulated) shows for the
    /// simulated frame `file` of `volume`, without starting any read: the
    /// frame when read, else the read frame of the same domain and setup
    /// that holds the screen meanwhile (outlines).
    pub fn peek_simulated(&self, volume: &Volume, file: &str) -> Option<Arc<Bricks>> {
        let source = VolumeSource {
            file: file.to_string(),
            ..volume.source_key()
        };
        if let Some(VolumeState::Ready(b)) = self.peek(&source) {
            return Some(b.clone());
        }
        let folder = Path::new(file).parent()?;
        let now = SequenceName::split(file).map(|n| n.number);
        self.entries
            .iter()
            .filter_map(|(key, entry)| match &entry.state {
                VolumeState::Ready(b)
                    if Path::new(&key.file).parent() == Some(folder)
                        && key.density_grid == source.density_grid
                        && key.temperature_grid == source.temperature_grid
                        && key.cutoff_bits == source.cutoff_bits
                        && key.max_memory == source.max_memory =>
                {
                    Some((key, b))
                }
                _ => None,
            })
            .min_by_key(|(key, _)| held_rank(now, &key.file))
            .map(|(_, b)| b.clone())
    }

    /// `shown` without starting any read (outlines, the HUD).
    pub fn peek_shown(&self, volume: &Volume, frame: i64) -> Option<VolumeState> {
        let range = self.known_range(volume);
        let state = self.peek(&volume.source_key_at(frame, range)).cloned();
        if !volume.plays_sequence() || matches!(state, Some(VolumeState::Ready(_))) {
            return state;
        }
        self.nearest_ready(volume, frame, range)
            .map(VolumeState::Ready)
            .or(state)
    }

    /// The read frame of `volume`'s sequence nearest to `frame`.
    fn nearest_ready(
        &self,
        volume: &Volume,
        frame: i64,
        range: Option<(i64, i64)>,
    ) -> Option<Arc<Bricks>> {
        let reach = i64::from(volume.cache_frames.max(1)) + READ_AHEAD;
        (1..=reach).find_map(|d| {
            [frame - d, frame + d].into_iter().find_map(|f| {
                match self.peek(&volume.source_key_at(f, range)) {
                    Some(VolumeState::Ready(b)) => Some(b.clone()),
                    _ => None,
                }
            })
        })
    }

    /// The hot range fire is coloured by: a numbered file's range over
    /// every frame of its sequence read so far, else `None` (the frame's
    /// own). Numbered covers a simulated domain too, which shows one
    /// written `smoke.NNNN.vdb` at a time: a range of its own per frame
    /// made the fire's colour jump between frames (#977).
    pub fn hot_range(&self, volume: &Volume) -> Option<[f32; 2]> {
        self.hot.get(&heat_key(&volume.source_key())?).copied()
    }

    /// Keep `frames` more unused entries this frame (the Cache Frames of
    /// the sequences in the scene).
    pub fn keep_for(&mut self, frames: usize) {
        self.extra_keep = frames;
    }

    /// Read `source` now, on this thread (tests and scripts).
    #[cfg(test)]
    pub fn get_blocking(&mut self, source: &VolumeSource) -> Option<VolumeState> {
        self.get(source)?;
        if let Some(entry) = self.entries.get_mut(source)
            && let Some(rx) = entry.pending.take()
        {
            entry.state = match rx.recv() {
                Ok(Ok(b)) => VolumeState::Ready(Arc::new(b)),
                Ok(Err(e)) => VolumeState::Failed(e),
                Err(_) => VolumeState::Failed("Reading the file stopped".into()),
            };
        }
        self.entries.get(source).map(|e| e.state.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> std::path::PathBuf {
        std::path::PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/volumes/sphere.vdb"
        ))
    }

    fn wait(cache: &mut VolumeCache) {
        for _ in 0..2000 {
            cache.poll();
            if !cache.loading() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the volume never finished reading");
    }

    /// A three-frame cache on disk (frames 1-3); its first frame's path.
    fn sequence(tag: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("operandi-vdb-seq-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for n in 1..=3 {
            std::fs::copy(fixture(), dir.join(format!("smoke.{n:04}.vdb"))).unwrap();
        }
        dir.join("smoke.0001.vdb")
    }

    #[test]
    fn a_sequence_reads_its_frame_and_the_next_ones_and_holds_its_ends() {
        let first = sequence("ends");
        let volume = Volume {
            file: first.to_string_lossy().into_owned(),
            sequence: true,
            ..Volume::default()
        };
        let mut cache = VolumeCache::default();
        assert_eq!(cache.sequence_range(&volume), Some((1, 3)));
        cache.shown(&volume, 1);
        wait(&mut cache);
        // Frame 1 and the two after it were read.
        for f in 1..=3 {
            assert!(
                matches!(cache.peek_shown(&volume, f), Some(VolumeState::Ready(_))),
                "frame {f}"
            );
        }
        // Past the end holds the last frame.
        assert!(
            cache
                .source_at(&volume, 50)
                .file
                .ends_with("smoke.0003.vdb")
        );
        // Fire is coloured by the range over every frame read.
        assert!(cache.hot_range(&volume).is_some());
        // Reload forgets every frame and the range on disk.
        cache.reload(&volume);
        assert!(cache.peek_shown(&volume, 2).is_none());
        let _ = std::fs::remove_dir_all(first.parent().unwrap());
    }

    /// A simulated domain shows one written file at a time: the next
    /// frames on disk are read ahead, so playing the cache finds each
    /// frame read (#1078), and a frame still loading holds the nearest
    /// earlier one.
    #[test]
    fn a_simulated_domain_reads_ahead_and_holds_the_frame_before() {
        let first = sequence("simulated-ahead");
        let dir = first.parent().unwrap().to_owned();
        let at = |n: u32| dir.join(format!("smoke.{n:04}.vdb"));
        let mut volume = Volume {
            file: first.to_string_lossy().into_owned(),
            sequence: false,
            ..Volume::default()
        };
        let mut cache = VolumeCache::default();
        cache.shown_simulated(&volume);
        wait(&mut cache);
        // Frames 2 and 3 were read with frame 1, so they show at once.
        volume.file = at(2).to_string_lossy().into_owned();
        assert!(matches!(
            cache.shown_simulated(&volume),
            Some(VolumeState::Ready(_))
        ));
        // Frame 4 is written now and is still loading when shown: frame 3,
        // the nearest before it, holds the screen.
        for n in 4..=5 {
            std::fs::copy(fixture(), at(n)).unwrap();
        }
        let three = match cache.peek(&volume_source(&volume, &at(3))) {
            Some(VolumeState::Ready(b)) => b.clone(),
            other => panic!("frame 3 was read ahead: {other:?}"),
        };
        volume.file = at(4).to_string_lossy().into_owned();
        match cache.shown_simulated(&volume) {
            Some(VolumeState::Ready(b)) => assert!(Arc::ptr_eq(&b, &three)),
            other => panic!("frame 3 should hold: {other:?}"),
        }
        // A file not written yet is not read (it would fail and stick).
        assert!(cache.peek(&volume_source(&volume, &at(6))).is_none());
        wait(&mut cache);
        let _ = std::fs::remove_dir_all(dir);
    }

    fn volume_source(volume: &Volume, file: &std::path::Path) -> VolumeSource {
        VolumeSource {
            file: file.to_string_lossy().into_owned(),
            ..volume.source_key()
        }
    }

    #[test]
    fn a_frame_read_ahead_holds_only_when_nothing_earlier_is_read() {
        let rank = |n: i64| held_rank(Some(5), &format!("/tmp/smoke.{n:04}.vdb"));
        assert!(rank(4) < rank(3));
        assert!(rank(3) < rank(6), "an earlier frame beats one read ahead");
        assert!(rank(6) < rank(7));
    }

    #[test]
    fn individually_shown_smoke_frames_share_the_fire_heat_range() {
        let first = sequence("simulated");
        let mut volume = Volume {
            file: first.to_string_lossy().into_owned(),
            sequence: false,
            ..Volume::default()
        };
        let mut cache = VolumeCache::default();
        cache.shown(&volume, 1);
        wait(&mut cache);
        let range = cache
            .hot_range(&volume)
            .expect("first frame has a heat range");

        volume.file = first
            .with_file_name("smoke.0002.vdb")
            .to_string_lossy()
            .into_owned();
        // A simulated volume points at just the current file. Its fire
        // colours should still use the previous frames' heat range.
        assert_eq!(cache.hot_range(&volume), Some(range));
        cache.shown(&volume, 2);
        wait(&mut cache);
        assert_eq!(cache.hot_range(&volume), Some(range));
        volume.temperature_grid = "flame".into();
        assert_eq!(
            cache.hot_range(&volume),
            None,
            "a different grid has its own range"
        );
        let _ = std::fs::remove_dir_all(first.parent().unwrap());
    }

    #[test]
    fn a_frame_being_read_shows_the_nearest_read_one() {
        let first = sequence("nearest");
        let volume = Volume {
            file: first.to_string_lossy().into_owned(),
            sequence: true,
            frame_offset: -10,
            ..Volume::default()
        };
        let mut cache = VolumeCache::default();
        // Scene frame 11 is cache frame 1.
        cache.shown(&volume, 11);
        wait(&mut cache);
        cache.reload(&volume);
        // Read only frame 1 again, then ask for frame 3: it isn't read
        // yet, and frame 1 stands in.
        let range = cache.sequence_range(&volume);
        cache.get(&volume.source_key_at(11, range));
        wait(&mut cache);
        let shown = cache.shown(&volume, 13);
        assert!(matches!(shown, Some(VolumeState::Ready(_))), "{shown:?}");
        wait(&mut cache);
        // A plain file never looks for neighbours.
        let plain = Volume {
            sequence: false,
            ..volume.clone()
        };
        assert_eq!(cache.sequence_range(&plain), None);
        assert_eq!(plain.source_key_at(13, None), plain.source_key());
        let _ = std::fs::remove_dir_all(first.parent().unwrap());
    }

    /// A cube of `n` voxels, 0.1 m each, all density 1, at the origin.
    fn write_cube(path: &Path, n: u32) {
        use operandi_core::volume_write::{GridValues, VolumeData};
        let v = VolumeData {
            dims: [n; 3],
            origin: glam::DVec3::ZERO,
            voxel_size: 0.1,
            grids: vec![(
                "density".into(),
                GridValues::Float(vec![1.0; (n * n * n) as usize]),
            )],
            cutoff: 1e-3,
        };
        v.write(path).unwrap();
    }

    fn ready(state: Option<VolumeState>) -> Arc<Bricks> {
        match state {
            Some(VolumeState::Ready(b)) => b,
            other => panic!("not read: {other:?}"),
        }
    }

    /// A kit that rewrites the file a VDB Volume shows (operandi.write_vdb)
    /// sees its new voxels and box; an unchanged file isn't read again.
    #[test]
    fn a_rewritten_file_is_read_again_and_an_unchanged_one_is_not() {
        let dir = std::env::temp_dir().join(format!("operandi-vdb-rewrite-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("cloud.vdb");
        write_cube(&path, 8);
        let volume = Volume {
            file: path.to_string_lossy().into_owned(),
            ..Volume::default()
        };
        let mut cache = VolumeCache::default();
        let source = volume.source_key();
        let first = ready(cache.get_blocking(&source));
        // Unchanged: no read starts, now or after the check interval.
        cache.get(&source);
        std::thread::sleep(CHECK_EVERY + Duration::from_millis(20));
        cache.get(&source);
        assert!(!cache.loading(), "an unchanged file was read again");
        assert!(Arc::ptr_eq(&first, &ready(cache.get(&source))));
        // Rewritten bigger: read again, the old voxels showing meanwhile.
        write_cube(&path, 16);
        std::thread::sleep(CHECK_EVERY + Duration::from_millis(20));
        let meanwhile = ready(cache.get(&source));
        assert!(
            Arc::ptr_eq(&first, &meanwhile),
            "the old voxels hold the screen"
        );
        assert!(cache.loading(), "the changed file is being read");
        wait(&mut cache);
        let second = ready(cache.get(&source));
        assert!(!Arc::ptr_eq(&first, &second));
        let size = |b: &Bricks| b.file_bounds[1] - b.file_bounds[0];
        assert!(
            (size(&first).x - 0.8).abs() < 1e-6,
            "{:?}",
            first.file_bounds
        );
        assert!(
            (size(&second).x - 1.6).abs() < 1e-6,
            "{:?}",
            second.file_bounds
        );
        // The item's outline follows the new box.
        let outline = crate::volume_ui::volume_box(&cache, 1, &volume, 0).unwrap();
        assert!(
            ((outline[1] - outline[0]).x - 1.6).abs() < 1e-6,
            "{outline:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A kit serving a path again (operandi.serve_volume) shows the new
    /// voxels at once, without waiting for the file check; the bricks
    /// equal those its written file gives.
    #[test]
    fn serving_a_shown_path_again_shows_its_new_voxels_at_once() {
        use operandi_core::volume_write::{GridValues, VolumeData};
        let dir = std::env::temp_dir().join(format!("operandi-vdb-served-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("served.vdb");
        let cube = |n: u32| VolumeData {
            dims: [n; 3],
            origin: glam::DVec3::ZERO,
            voxel_size: 0.1,
            grids: vec![(
                "density".into(),
                GridValues::Float(vec![1.0; (n * n * n) as usize]),
            )],
            cutoff: 1e-3,
        };
        cube(8).serve("cache_toy", path.clone()).unwrap();
        let volume = Volume {
            file: path.to_string_lossy().into_owned(),
            ..Volume::default()
        };
        let source = volume.source_key();
        let mut cache = VolumeCache::default();
        let first = ready(cache.get_blocking(&source));
        cube(16).serve("cache_toy", path.clone()).unwrap();
        cache.get(&source);
        assert!(cache.loading(), "read again at once");
        wait(&mut cache);
        let second = ready(cache.get(&source));
        assert!(!Arc::ptr_eq(&first, &second));
        assert!(((second.file_bounds[1] - second.file_bounds[0]).x - 1.6).abs() < 1e-6);
        // The same voxels written to a file give the same bricks.
        let file = dir.join("written.vdb");
        cube(16).write(&file).unwrap();
        let from_file =
            operandi_core::volume_bricks::load(&file, &LoadOptions::of(&source)).unwrap();
        assert_eq!(*second, from_file);
        // Turning the kit off forgets the path: read from its (missing) file.
        operandi_core::volume_memory::forget_owner("cache_toy");
        cache.get(&source);
        wait(&mut cache);
        assert!(matches!(cache.get(&source), Some(VolumeState::Failed(_))));
        let _ = std::fs::remove_dir_all(dir);
    }
}
