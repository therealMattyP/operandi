//! Smoke frames out to `.vdb` files (physics stage 9): the runtime writes
//! each frame it shows into a folder per domain and simulation, so the
//! domain's VDB Volume reads it like any cache (`physics_smoke::with_smoke`),
//! and Export VDB writes every simulated frame for other programs.
use std::path::{Path, PathBuf};
use std::time::Duration;

use glam::DVec3;
use operandi_physics as op;

use crate::Result;
use crate::vdb_write::{DenseGrid, TiledGrid, VdbGrid, write_vdb, write_vdb_grids};
use crate::volume_memory::DenseVolume;

/// Voxels below this count as empty in the written files.
const CUTOFF: f32 = 1.0e-4;

/// Writes `frame` to `path`, its voxels placed relative to `item_origin`
/// (the domain item's world position), so the file sits in the item's
/// own space.
pub(crate) fn write_frame(frame: &op::SmokeFrame, item_origin: DVec3, path: &Path) -> Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)
            .map_err(|e| format!("Can't make {}: {e}", folder.display()))?;
    }
    if frame.is_tiled() {
        return write_tiles(frame, item_origin, path);
    }
    let dims = frame.active_dims();
    let vs = f64::from(frame.voxel_size);
    let near = active_corner(frame);
    let grids = [
        DenseGrid {
            name: "density",
            dims,
            values: &frame.density,
            background: 0.0,
        },
        DenseGrid {
            name: "temperature",
            dims,
            values: &frame.temperature,
            background: 0.0,
        },
        DenseGrid {
            name: "flame",
            dims,
            values: &frame.flame,
            background: 0.0,
        },
        DenseGrid {
            name: "fuel",
            dims,
            values: &frame.fuel,
            background: 0.0,
        },
    ];
    write_vdb(path, near - item_origin, vs, &grids, CUTOFF)
}

/// [`write_frame`] for a frame kept in tiles (physics plan section 12):
/// each tile is one of the file's leaves, placed from the domain's corner.
fn write_tiles(frame: &op::SmokeFrame, item_origin: DVec3, path: &Path) -> Result<()> {
    let grids = [
        ("density", &frame.density),
        ("temperature", &frame.temperature),
        ("flame", &frame.flame),
        ("fuel", &frame.fuel),
    ]
    .map(|(name, values)| {
        VdbGrid::Tiled(TiledGrid {
            name,
            tiles: &frame.tiles,
            values,
            background: 0.0,
        })
    });
    let corner = DVec3::from_array(frame.origin.map(f64::from));
    let vs = f64::from(frame.voxel_size);
    write_vdb_grids(path, corner - item_origin, vs, &grids, CUTOFF)
}

/// The near corner of `frame`'s active box, world space.
fn active_corner(frame: &op::SmokeFrame) -> DVec3 {
    let min = frame.active_min.map(f64::from);
    DVec3::from_array(frame.origin.map(f64::from))
        + DVec3::from_array(min) * f64::from(frame.voxel_size)
}

/// What [`write_frame`] writes, as voxels in memory: the viewport reads a
/// simulated frame from the cache with it (volume_memory.rs) instead of
/// reading its file back. `None` for a frame kept in tiles, too wide for
/// one dense block: the viewport reads its file then.
pub(crate) fn dense(frame: &op::SmokeFrame, item_origin: DVec3) -> Option<DenseVolume> {
    if frame.is_tiled() {
        return None;
    }
    let grids = [
        ("density", &frame.density),
        ("temperature", &frame.temperature),
        ("flame", &frame.flame),
        ("fuel", &frame.fuel),
    ];
    Some(DenseVolume {
        dims: frame.active_dims(),
        origin: active_corner(frame) - item_origin,
        voxel_size: f64::from(frame.voxel_size),
        grids: grids.map(|(n, v)| (n.to_string(), v.clone())).into(),
        cutoff: CUTOFF,
    })
}

/// The file of `frame` in `folder`: `<stem>.0042.vdb`.
pub(crate) fn frame_file(folder: &Path, stem: &str, frame: i32) -> PathBuf {
    folder.join(format!("{stem}.{frame:04}.vdb"))
}

/// What the folder of each run's shown frames starts with; the process
/// id follows.
const RUNTIME_PREFIX: &str = "operandi-smoke-";
/// The shown frames of a run that ended without removing them (a crash)
/// are removed once nothing was written there for this long: no run
/// shows smoke that old without writing a frame.
const LEFT_BEHIND: Duration = Duration::from_secs(2 * 24 * 60 * 60);

/// This run's folder in `root`.
fn own_folder(root: &Path) -> PathBuf {
    root.join(format!("{RUNTIME_PREFIX}{}", std::process::id()))
}

/// The folder the runtime writes a domain's frames to while showing them:
/// one per process, simulation setup and domain, under the system's
/// temporary folder. The first one asked for also clears out what
/// crashed runs left there.
pub(crate) fn runtime_folder(setup_hash: u64, domain: u64) -> PathBuf {
    static SWEPT: std::sync::Once = std::sync::Once::new();
    let root = std::env::temp_dir();
    SWEPT.call_once(|| remove_left_behind(&root, LEFT_BEHIND));
    own_folder(&root).join(format!("{setup_hash:016x}-{domain}"))
}

/// Removes every frame this run wrote for showing: the app calls it as
/// it quits, since nothing reads them afterwards.
pub fn remove_shown_smoke() {
    let _ = std::fs::remove_dir_all(own_folder(&std::env::temp_dir()));
}

/// Removes the folders of shown frames in `root` that other runs left
/// behind and didn't write to for `older_than`.
fn remove_left_behind(root: &Path, older_than: Duration) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let own = std::process::id().to_string();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(run) = name.to_str().and_then(|n| n.strip_prefix(RUNTIME_PREFIX)) else {
            continue;
        };
        // Only what a run of ours made: a real folder named by a number.
        let named = !run.is_empty() && run.bytes().all(|b| b.is_ascii_digit());
        let folder = entry.file_type().is_ok_and(|t| t.is_dir());
        if !named || !folder || run == own {
            continue;
        }
        let path = entry.path();
        if last_write(&path).is_some_and(|age| age >= older_than) {
            let _ = std::fs::remove_dir_all(path);
        }
    }
}

/// How long ago `folder` or a folder in it was last written to. A frame
/// written only marks the folder of its own simulation and domain.
fn last_write(folder: &Path) -> Option<Duration> {
    let age = |path: &Path| path.metadata().ok()?.modified().ok()?.elapsed().ok();
    let inside = std::fs::read_dir(folder).ok()?;
    let ages = inside.flatten().filter_map(|e| age(&e.path()));
    ages.chain(age(folder)).min()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of the test's own with one run's shown frame in it.
    fn left_by(test: &str, run: &str) -> (PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!(
            "operandi-smoke-sweep-{test}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let folder = root.join(run);
        let frames = folder.join("00000000000000aa-7");
        std::fs::create_dir_all(&frames).unwrap();
        std::fs::write(frame_file(&frames, "smoke", 3), b"vdb").unwrap();
        (root, folder)
    }

    #[test]
    fn frames_a_crashed_run_left_are_removed_once_old() {
        let (root, folder) = left_by("old", "operandi-smoke-4000000000");
        remove_left_behind(&root, Duration::from_secs(3600));
        assert!(
            folder.exists(),
            "written a moment ago: that run may be alive"
        );
        remove_left_behind(&root, Duration::ZERO);
        assert!(!folder.exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_sweep_leaves_this_run_and_other_folders_alone() {
        let own = format!("{RUNTIME_PREFIX}{}", std::process::id());
        let (root, mine) = left_by("own", &own);
        let other = root.join("operandi-smoke-notes");
        std::fs::create_dir_all(&other).unwrap();
        let file = root.join("operandi-smoke-12");
        std::fs::write(&file, b"not a folder").unwrap();
        remove_left_behind(&root, Duration::ZERO);
        assert!(mine.exists() && other.exists() && file.exists());
        let _ = std::fs::remove_dir_all(root);
    }
}
