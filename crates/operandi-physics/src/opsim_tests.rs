//! The .opsim file: round trips, stale on another setup, damaged files,
//! skipping unknown chunks.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use crate::opsim::{self, MAGIC, VERSION};
use crate::test_scenes::*;
use crate::*;

/// A fresh scratch folder for one test (on one solver: the two runs of a
/// `both_solvers` test go at the same time).
pub(crate) fn scratch(name: &str) -> PathBuf {
    let method = settings(1).method;
    let dir = std::env::temp_dir().join(format!(
        "operandi-physics-{name}-{method:?}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

fn frames(sim: &Simulation) -> Vec<(FrameState, Vec<Contact>, FrameStatus)> {
    let status = sim.cache_status();
    (status.frame_start..status.frame_start + status.frames.len() as i32)
        .filter_map(|f| sim.frame(f))
        .map(|v| (v.state.clone(), v.contacts.to_vec(), v.status))
        .collect()
}

both_solvers! {
    fn frames_and_checkpoints_round_trip_exactly() {
        let dir = scratch("round-trip");
        let path = dir.join("scene.opsim");
        let sim = run(falling_cubes(3, 40), 30);
        let report = sim.save(&path, 7).unwrap();
        assert!(!report.size_warning);
        assert_eq!(report.bytes, std::fs::metadata(&path).unwrap().len());

        let back = Simulation::load(&path, 7, falling_cubes(3, 40)).unwrap();
        assert_eq!(frames(&back), frames(&sim));
        assert_eq!(back.cache.checkpoints, sim.cache.checkpoints);
        assert!(
            frames(&back)
                .iter()
                .any(|(_, contacts, _)| !contacts.is_empty()),
            "contacts are kept"
        );
    }
}

both_solvers! {
    fn a_loaded_cache_carries_on_like_a_straight_run() {
        let dir = scratch("carry-on");
        let path = dir.join("scene.opsim");
        run(falling_cubes(3, 50), 25).save(&path, 1).unwrap();
        let mut back = Simulation::load(&path, 1, falling_cubes(3, 50)).unwrap();
        let p = back
            .advance_to(50, &AtomicBool::new(false), |_| {})
            .unwrap();
        assert_eq!(p.done, 29, "resumed from the checkpoint at frame 21");
        assert_eq!(frames(&back), frames(&run(falling_cubes(3, 50), 50)));
    }
}

both_solvers! {
    fn another_setup_makes_every_loaded_frame_stale() {
        let dir = scratch("stale");
        let path = dir.join("scene.opsim");
        run(falling_cubes(2, 30), 30).save(&path, 1).unwrap();
        let mut changed = falling_cubes(2, 30);
        changed.settings.gravity = [0.0, -1.62, 0.0];
        let back = Simulation::load(&path, 1, changed).unwrap();
        let status = back.cache_status();
        assert_eq!(
            status.at(1),
            FrameStatus::Valid,
            "the start comes from the setup"
        );
        assert!((2..=30).all(|f| status.at(f) == FrameStatus::Stale));
        assert_eq!(back.cache.checkpoints.len(), 1);
    }
}

#[test]
fn several_solvers_share_one_file() {
    let dir = scratch("several");
    let path = dir.join("scene.opsim");
    let a = run(falling_cubes(1, 20), 20);
    // The second solver item uses the other solver.
    let mut avbd = mixed_shapes(20);
    avbd.settings.method = SolverMethod::Avbd;
    let b = run(avbd.clone(), 10);
    opsim::write_all(&path, &[(11, &a), (22, &b)]).unwrap();
    let blocks = opsim::read_all(&path).unwrap();
    assert_eq!(blocks.len(), 2);
    assert_eq!(blocks[0].solver_name, "rapier");
    assert_eq!(blocks[1].solver_name, "avbd");
    assert_eq!(blocks[1].frame_count(), 10);
    let back_b = Simulation::load(&path, 22, avbd.clone()).unwrap();
    assert_eq!(frames(&back_b), frames(&b));
    let other = Simulation::load(&path, 22, mixed_shapes(20)).unwrap();
    let status = other.cache_status();
    assert!(
        (2..=10).all(|f| status.at(f) == FrameStatus::Stale),
        "the same scene on the other solver is another setup"
    );
    let none = Simulation::load(&path, 33, avbd).unwrap();
    assert_eq!(
        none.cache_status().valid_count(),
        1,
        "no block: a fresh simulation"
    );
}

#[test]
fn damaged_files_are_errors_not_panics() {
    let dir = scratch("damaged");
    let path = dir.join("scene.opsim");
    run(falling_cubes(2, 20), 20).save(&path, 1).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    for cut in [0, 5, 12, 40, bytes.len() / 2, bytes.len() - 1] {
        std::fs::write(&path, &bytes[..cut]).unwrap();
        assert!(opsim::read_all(&path).is_err(), "cut at {cut}");
    }
    let mut wrong = bytes.clone();
    wrong[0] = b'X';
    std::fs::write(&path, &wrong).unwrap();
    assert!(
        opsim::read_all(&path)
            .unwrap_err()
            .to_string()
            .contains("magic")
    );
    let mut newer = bytes;
    newer[8..12].copy_from_slice(&(VERSION + 1).to_le_bytes());
    std::fs::write(&path, &newer).unwrap();
    assert!(
        opsim::read_all(&path)
            .unwrap_err()
            .to_string()
            .contains("version")
    );
}

#[test]
fn unknown_chunks_are_skipped() {
    let dir = scratch("unknown");
    let path = dir.join("scene.opsim");
    let sim = run(falling_cubes(1, 10), 10);
    sim.save(&path, 1).unwrap();
    let mut bytes = std::fs::read(&path).unwrap();
    // The chunk count sits after magic, version, block count, key, hash,
    // the name (length + "rapier") and four 32-bit range and rate numbers.
    let at = MAGIC.len() + 4 + 4 + 8 + 8 + 2 + "rapier".len() + 16;
    let count = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    bytes[at..at + 4].copy_from_slice(&(count + 1).to_le_bytes());
    // A later kind of chunk (say particle points), stored uncompressed.
    let payload = b"points of a later stage";
    let mut chunk = b"PNTS\0\0\0\0".to_vec();
    chunk.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    chunk.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    chunk.extend_from_slice(payload);
    bytes.extend_from_slice(&chunk);
    std::fs::write(&path, &bytes).unwrap();
    let back = Simulation::load(&path, 1, falling_cubes(1, 10)).unwrap();
    assert_eq!(frames(&back), frames(&sim));
}

both_solvers! {
    fn resting_bodies_compress_well() {
        let dir = scratch("compress");
        let path = dir.join("scene.opsim");
        let sim = run(falling_cubes(20, 240), 240);
        let report = sim.save(&path, 1).unwrap();
        // 21 bodies x 240 frames x 61 bytes is about 300 kB uncompressed.
        let raw_frames = 21 * 240 * 61;
        let checkpoints: usize = sim.cache.checkpoints.values().map(|c| c.len()).sum();
        assert!(
            (report.bytes as usize) < raw_frames + checkpoints,
            "{} bytes",
            report.bytes
        );
    }
}

/// The file says which path made the frames (Jason's determinism
/// condition): Rapier is the CPU path; a GPU path keeps its device and
/// driver.
#[test]
fn the_file_records_which_path_made_it() {
    let dir = scratch("made-by");
    let path = dir.join("scene.opsim");
    run(falling_cubes(2, 10), 5).save(&path, 1).unwrap();
    let block = opsim::read_all(&path).unwrap().remove(0);
    assert_eq!(block.made_by, solver::ComputePath::Cpu);
    let gpu = solver::ComputePath::Gpu {
        device: "Test GPU".into(),
        driver: "1.2.3".into(),
    };
    let raw = opsim::encode_made_by(&gpu);
    assert_eq!(opsim::decode_made_by(&raw).unwrap(), gpu);
}
