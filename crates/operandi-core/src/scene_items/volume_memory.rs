//! Volumes that are still in memory, read instead of their `.vdb` file.
//!
//! Simulated smoke reaches the viewport as `.vdb` files
//! (physics_smoke_output.rs), and reading a frame back (unzipping and
//! parsing the tree) took 0.5 to 2.5 s, which held playback at a few
//! smoke frames a second while drawing could do sixty. The simulation
//! still holds those frames, so whoever writes such a file can register
//! where its voxels live; [`crate::volume_bricks::load`] asks here first
//! and reads the file only when nothing is registered for the path or the
//! source has the frame no more.
//!
//! The voxels from memory must give the same bricks as the file: the
//! tests in volume_bricks.rs compare the two.
use glam::DVec3;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

/// A volume as plain voxel arrays: what a `.vdb` file written by
/// [`crate::vdb_write::write_vdb`] with a background of 0 holds.
#[derive(Clone, Debug, PartialEq)]
pub struct DenseVolume {
    /// Voxels along x, y and z; every grid is x fastest, then y, then z.
    pub dims: [u32; 3],
    /// Voxel (0, 0, 0)'s corner, as `write_vdb`'s `origin`.
    pub origin: DVec3,
    pub voxel_size: f64,
    /// The grids by name, each `dims` voxels long.
    pub grids: Vec<(String, Vec<f32>)>,
    /// Leaves with no voxel further than this from 0 are left out, as
    /// `write_vdb`'s `cutoff`.
    pub cutoff: f32,
}

/// Hands a registered path's voxels, or `None` when it has them no more
/// (the file is read then).
pub type Source = Arc<dyn Fn() -> Option<DenseVolume> + Send + Sync>;

/// The registered paths, and how often each path's voxels changed.
#[derive(Default)]
struct Registry {
    sources: HashMap<PathBuf, Source>,
    /// Bumped whenever a path is served or forgotten, so a reader that
    /// keeps what it read (the app's volume cache) knows to read again.
    generations: HashMap<PathBuf, u64>,
    /// The paths each owner (a kit's id; "" for scripts) served with
    /// [`serve_dense`], oldest first.
    owned: HashMap<String, VecDeque<PathBuf>>,
}

/// Most paths one owner serves with [`serve_dense`] at once (enough for a
/// sequence's read-ahead); serving one more forgets its oldest.
pub const MAX_SERVED_PER_OWNER: usize = 64;

static REGISTRY: LazyLock<Mutex<Registry>> = LazyLock::new(Mutex::default);
static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);

fn registry() -> std::sync::MutexGuard<'static, Registry> {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner())
}

impl Registry {
    fn bump(&mut self, path: &Path) {
        let g = NEXT_GENERATION.fetch_add(1, Ordering::Relaxed);
        self.generations.insert(path.to_path_buf(), g);
    }

    fn remove(&mut self, path: &Path) {
        if self.sources.remove(path).is_some() {
            self.bump(path);
        }
        for paths in self.owned.values_mut() {
            paths.retain(|p| p != path);
        }
    }
}

/// From now on `path` is read from `source`.
pub fn serve(path: PathBuf, source: Source) {
    let mut r = registry();
    r.bump(&path);
    r.sources.insert(path, source);
}

/// From now on `path` is read from `volume`, a copy kept here until
/// [`forget`], [`forget_owner`] or `owner` serves the path again
/// (`operandi.serve_volume` in kit Python). An owner holds at most
/// [`MAX_SERVED_PER_OWNER`] paths; the oldest is forgotten first.
pub fn serve_dense(owner: &str, path: PathBuf, volume: DenseVolume) {
    let volume = Arc::new(volume);
    let mut r = registry();
    r.remove(&path);
    r.bump(&path);
    r.sources
        .insert(path.clone(), Arc::new(move || Some((*volume).clone())));
    let paths = r.owned.entry(owner.to_string()).or_default();
    paths.push_back(path);
    let over = paths.len().saturating_sub(MAX_SERVED_PER_OWNER);
    let dropped: Vec<PathBuf> = paths.drain(..over).collect();
    for p in dropped {
        r.remove(&p);
    }
}

/// `path` is read from its file again.
pub fn forget(path: &Path) {
    registry().remove(path);
}

/// [`forget`] for a path `owner` served with [`serve_dense`]; false (and
/// nothing forgotten) for any other path.
pub fn forget_owned(owner: &str, path: &Path) -> bool {
    let mut r = registry();
    let owns = r
        .owned
        .get(owner)
        .is_some_and(|p| p.iter().any(|p| p == path));
    if owns {
        r.remove(path);
    }
    owns
}

/// Every path `owner` served is read from its file again (the kit was
/// turned off).
pub fn forget_owner(owner: &str) {
    let mut r = registry();
    for p in r.owned.remove(owner).unwrap_or_default() {
        r.remove(&p);
    }
}

/// The paths `owner` serves, oldest first.
pub fn served_by(owner: &str) -> Vec<PathBuf> {
    registry()
        .owned
        .get(owner)
        .map(|p| p.iter().cloned().collect())
        .unwrap_or_default()
}

/// Every path in `folder` is read from its file again.
pub fn forget_folder(folder: &Path) {
    let paths: Vec<PathBuf> = (registry().sources.keys())
        .filter(|p| p.starts_with(folder))
        .cloned()
        .collect();
    let mut r = registry();
    for p in paths {
        r.remove(&p);
    }
}

/// Where `path`'s voxels come from now: whether something serves them,
/// and a number that changes whenever they are served or forgotten (0
/// for a path never served). A reader that keeps voxels compares the
/// number with the one it read at; a served path needs no look at its
/// file.
pub fn state(path: &Path) -> (bool, u64) {
    let r = registry();
    (
        r.sources.contains_key(path),
        r.generations.get(path).copied().unwrap_or(0),
    )
}

/// `path`'s voxels from its source, if it has one that still has them.
/// The source runs outside the registry's lock, so a slow one holds no
/// other path's read.
pub fn voxels(path: &Path) -> Option<DenseVolume> {
    let source = registry().sources.get(path).cloned()?;
    source()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vdb_write::{DenseGrid, write_vdb};
    use crate::volume_bricks::{LoadOptions, load};

    /// Smoke-like grids on a box that isn't a whole number of leaves, with
    /// empty leaves, values just under and over the cutoff, and a NaN.
    fn volume() -> DenseVolume {
        let dims = [21u32, 13, 30];
        let n = dims.iter().map(|&d| d as usize).product::<usize>();
        let wave = |i: usize, k: f32| {
            let (x, y, z) = (i % 21, (i / 21) % 13, i / (21 * 13));
            if z > 20 || x < 3 {
                return 0.0;
            }
            ((x as f32 * k).sin() * (y as f32 * 0.7).cos() + (z as f32 * 0.3).sin()).max(0.0)
        };
        let mut density: Vec<f32> = (0..n).map(|i| wave(i, 0.5)).collect();
        density[n - 1] = 5e-5;
        density[n - 2] = 2e-4;
        density[7] = f32::NAN;
        let temperature: Vec<f32> = (0..n).map(|i| 300.0 * wave(i, 0.9)).collect();
        let flame: Vec<f32> = (0..n).map(|i| wave(i, 1.3) * 0.2).collect();
        DenseVolume {
            dims,
            origin: DVec3::new(-1.25, 0.5, 3.0),
            voxel_size: 0.07,
            grids: vec![
                ("density".into(), density),
                ("temperature".into(), temperature),
                ("flame".into(), flame),
                ("fuel".into(), vec![0.0; n]),
            ],
            cutoff: 1e-4,
        }
    }

    fn write(volume: &DenseVolume, path: &Path) {
        let grids: Vec<DenseGrid> = (volume.grids.iter())
            .map(|(name, values)| DenseGrid {
                name,
                dims: volume.dims,
                values,
                background: 0.0,
            })
            .collect();
        let at = (volume.origin, volume.voxel_size, volume.cutoff);
        write_vdb(path, at.0, at.1, &grids, at.2).unwrap();
    }

    #[test]
    fn voxels_from_memory_give_the_bricks_their_file_gives() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("smoke.0001.vdb");
        let held = dir.path().join("held").join("smoke.0001.vdb");
        let v = volume();
        write(&v, &file);
        serve(held.clone(), Arc::new(move || Some(v.clone())));
        let options = [
            LoadOptions::default(),
            LoadOptions {
                temperature_grid: "flame".into(),
                cutoff: 0.3,
                ..LoadOptions::default()
            },
            LoadOptions {
                density_grid: "Temperature".into(),
                ..LoadOptions::default()
            },
            // Small enough that every 2nd voxel is read.
            LoadOptions {
                max_bytes: 20 * 512 * 4,
                ..LoadOptions::default()
            },
        ];
        for o in &options {
            assert_eq!(load(&held, o), load(&file, o), "{o:?}");
        }
        let wrong = LoadOptions {
            density_grid: "smoke".into(),
            ..LoadOptions::default()
        };
        assert_eq!(load(&held, &wrong), load(&file, &wrong));
        assert!(load(&held, &wrong).is_err());
        forget_folder(&dir.path().join("held"));
        assert!(load(&held, &LoadOptions::default()).is_err(), "no file");
    }

    #[test]
    fn a_source_that_has_the_voxels_no_more_reads_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("smoke.0002.vdb");
        write(&volume(), &file);
        serve(file.clone(), Arc::new(|| None));
        let o = LoadOptions::default();
        assert!(load(&file, &o).is_ok());
    }

    /// A kit's served volume gives the bricks its written file gives,
    /// serving again or forgetting changes the generation, and turning
    /// the kit off forgets every path it served.
    #[test]
    fn a_kit_s_served_voxels_match_its_file_and_go_with_the_kit() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("kit.vdb");
        let served = dir.path().join("served.vdb");
        let v = volume();
        write(&v, &file);
        assert_eq!(state(&served), (false, 0));
        serve_dense("served_toy", served.clone(), v.clone());
        let (on, first) = state(&served);
        assert!(on && first > 0);
        for o in [
            LoadOptions::default(),
            LoadOptions {
                max_bytes: 20 * 512 * 4,
                ..LoadOptions::default()
            },
        ] {
            assert_eq!(load(&served, &o), load(&file, &o), "{o:?}");
        }
        serve_dense("served_toy", served.clone(), v.clone());
        assert!(
            state(&served).1 > first,
            "serving again bumps the generation"
        );
        assert!(!forget_owned("someone_else", &served));
        assert!(state(&served).0);
        let other = dir.path().join("other.vdb");
        serve_dense("served_toy", other.clone(), v);
        assert_eq!(served_by("served_toy"), vec![served.clone(), other.clone()]);
        forget_owner("served_toy");
        assert!(served_by("served_toy").is_empty());
        assert!(!state(&served).0 && !state(&other).0);
        assert!(load(&served, &LoadOptions::default()).is_err(), "no file");
    }

    #[test]
    fn an_owner_serves_at_most_64_paths_and_forgets_the_oldest() {
        let dir = tempfile::tempdir().unwrap();
        let tiny = DenseVolume {
            dims: [1, 1, 1],
            origin: DVec3::ZERO,
            voxel_size: 1.0,
            grids: vec![("density".into(), vec![1.0])],
            cutoff: 0.0,
        };
        let path = |i: usize| dir.path().join(format!("v.{i:04}.vdb"));
        for i in 0..MAX_SERVED_PER_OWNER + 3 {
            serve_dense("cap_toy", path(i), tiny.clone());
        }
        let held = served_by("cap_toy");
        assert_eq!(held.len(), MAX_SERVED_PER_OWNER);
        assert_eq!(held[0], path(3));
        assert!(!state(&path(2)).0 && state(&path(3)).0);
        // Serving a held path again makes it the newest.
        serve_dense("cap_toy", path(3), tiny.clone());
        assert_eq!(served_by("cap_toy").last(), Some(&path(3)));
        forget_owner("cap_toy");
    }
}
