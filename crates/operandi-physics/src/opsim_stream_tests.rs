//! The .opsim file a frame at a time (opsim.rs writes, opsim_read.rs
//! reads): the bytes stay what builds before wrote and read, a save
//! brings no frame back into memory and can be stopped, a load keeps to
//! the cache's budget, and a block is a copy the simulation can leave
//! behind.

use std::io::Read;
use std::ops::RangeInclusive;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use crate::cache::BROUGHT_BACK;
use crate::cache_tests::{FRAMES, burst};
use crate::opsim::{self, MAGIC, SaveProgress};
use crate::opsim_tests::scratch;
use crate::*;

/// Under one frame, so every frame but the last read leaves memory.
const TIGHT: u64 = 1;
const KEY: u64 = 5;

/// The burst of particles in a box of smoke: every frame has two kinds.
fn burst_in_smoke() -> SimSetup {
    let mut setup = burst();
    setup.smokes = smoke_tests::busy().smokes;
    setup
}

fn run(setup: SimSetup, budget: u64, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.set_cache_budget(budget);
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

fn states(sim: &Simulation, frames: RangeInclusive<i32>) -> Vec<FrameState> {
    frames
        .map(|f| sim.frame(f).expect("simulated").state.clone())
        .collect()
}

/// A chunk as the builds before read it: where its payload lies, and
/// its raw bytes.
struct Chunk {
    tag: [u8; 4],
    at: usize,
    stored: usize,
    raw: Vec<u8>,
}

/// Every block's chunks, read the way the builds before the frame by
/// frame writer did: the whole file in memory, each chunk unpacked in
/// one go and checked against its header's length.
fn chunks_as_before(path: &Path) -> Vec<Vec<Chunk>> {
    let bytes = std::fs::read(path).unwrap();
    let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let u64_at = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
    let mut at = MAGIC.len() + 4;
    let blocks = u32_at(at);
    at += 4;
    let mut all = Vec::new();
    for _ in 0..blocks {
        // Key, hash, the name with its length, range and rate.
        at += 16;
        at += 2 + u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap()) as usize + 16;
        let count = u32_at(at);
        at += 4;
        let mut chunks = Vec::new();
        for _ in 0..count {
            let tag: [u8; 4] = bytes[at..at + 4].try_into().unwrap();
            let codec = bytes[at + 4];
            let stored = u64_at(at + 8) as usize;
            let raw_len = u64_at(at + 16);
            at += 24;
            let payload = &bytes[at..at + stored];
            let raw = match codec {
                0 => payload.to_vec(),
                1 => {
                    let mut raw = Vec::new();
                    zstd::stream::read::Decoder::new(payload)
                        .unwrap()
                        .take(raw_len)
                        .read_to_end(&mut raw)
                        .unwrap();
                    raw
                }
                other => panic!("codec {other}"),
            };
            assert_eq!(raw.len() as u64, raw_len, "the header's raw length");
            chunks.push(Chunk {
                tag,
                at,
                stored,
                raw,
            });
            at += stored;
        }
        all.push(chunks);
    }
    assert_eq!(at, bytes.len(), "nothing after the last chunk");
    all
}

/// A kind's chunk as the writer before made it: the format byte, then
/// all the frames that have the kind in one postcard list.
fn kind_as_before<T: serde::Serialize>(format: u8, frames: &[(i32, Vec<T>)]) -> Vec<u8> {
    let mut raw = vec![format];
    raw.extend(postcard::to_stdvec(frames).unwrap());
    raw
}

#[test]
fn a_build_before_reads_the_file_and_finds_the_same_bytes() {
    let sim = run(burst_in_smoke(), TIGHT, 12);
    let folder = scratch("stream-before");
    let path = folder.join("scene.opsim");
    sim.save(&path, KEY).unwrap();
    let chunks = chunks_as_before(&path).remove(0);
    // The layer hashes come last; a build before skips them.
    let tags: Vec<&[u8; 4]> = (chunks.iter().map(|c| &c.tag))
        .filter(|&t| t != b"LAYR")
        .collect();
    assert_eq!(tags[..4], [b"MADE", b"FRMS", b"PRTC", b"SMOK"]);
    assert!(tags[4..].iter().all(|&t| t == b"CHKP") && tags.len() > 4);
    let raw = |tag: &[u8; 4]| &chunks.iter().find(|c| &c.tag == tag).unwrap().raw;

    let all = states(&sim, 1..=12);
    let particles: Vec<(i32, Vec<ParticleFrame>)> = (all.iter())
        .filter(|s| !s.particles.is_empty())
        .map(|s| (s.frame, s.particles.clone()))
        .collect();
    let smokes: Vec<(i32, Vec<SmokeFrame>)> = (all.iter())
        .filter(|s| !s.smokes.is_empty())
        .map(|s| (s.frame, s.smokes.clone()))
        .collect();
    assert!(particles.len() >= 11 && smokes.len() >= 11);
    // Not `assert_eq`: a failure would print megabytes.
    let format = crate::opsim::PARTICLES_FORMAT;
    assert!(
        raw(b"PRTC") == &kind_as_before(format, &particles),
        "particles"
    );
    let format = crate::opsim::SMOKES_FORMAT;
    assert!(raw(b"SMOK") == &kind_as_before(format, &smokes), "smoke");
    let read: Vec<(i32, Vec<SmokeFrame>)> = postcard::from_bytes(&raw(b"SMOK")[1..]).unwrap();
    assert!(read == smokes, "and the reader before gets the frames");
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn two_kinds_from_the_spill_file_come_back_the_same() {
    let sim = run(burst_in_smoke(), TIGHT, 12);
    let folder = scratch("stream-two-kinds");
    let path = folder.join("scene.opsim");
    assert!(sim.cache_memory().on_disk > 0);
    let before = BROUGHT_BACK.get();
    sim.save(&path, KEY).unwrap();
    assert_eq!(
        BROUGHT_BACK.get(),
        before,
        "the save held one frame at a time"
    );
    let back = Simulation::load_within(&path, KEY, burst_in_smoke(), TIGHT).unwrap();
    assert_eq!(states(&back, 1..=12), states(&sim, 1..=12));
    assert_eq!(back.cache.checkpoints, sim.cache.checkpoints);
    let _ = std::fs::remove_dir_all(folder);
}

/// The save writes from a copy of the cache. Neither the cache nor the
/// copy takes a frame's points back into memory for it: each is read,
/// written and let go of.
#[test]
fn a_save_brings_no_frame_back_into_memory() {
    let sim = run(burst(), TIGHT, FRAMES);
    let folder = scratch("stream-save-memory");
    let path = folder.join("scene.opsim");
    let memory = sim.cache_memory();
    let before = BROUGHT_BACK.get();
    sim.save(&path, KEY).unwrap();
    assert_eq!(BROUGHT_BACK.get(), before);
    assert_eq!(sim.cache_memory(), memory);
    // Reading a frame does bring it back: the count works.
    sim.frame(3).unwrap();
    assert_eq!(BROUGHT_BACK.get(), before + 1);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_load_keeps_to_its_budget() {
    let roomy = run(burst(), DEFAULT_CACHE_BUDGET, FRAMES);
    let one_frame = roomy.cache_memory().in_memory / (FRAMES as u64 - 1);
    let folder = scratch("stream-load-budget");
    let path = folder.join("scene.opsim");
    roomy.save(&path, KEY).unwrap();
    assert_eq!(roomy.cache_memory().on_disk, 0, "a save spills nothing");

    let back = Simulation::load_within(&path, KEY, burst(), TIGHT).unwrap();
    let memory = back.cache_memory();
    assert!(memory.in_memory <= 3 * one_frame, "{memory:?}");
    assert!(memory.on_disk > 20 * one_frame / 2, "{memory:?}");
    assert_eq!(back.cache_status().valid_count(), FRAMES as usize);
    assert_eq!(states(&back, 1..=FRAMES), states(&roomy, 1..=FRAMES));
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_stopped_save_leaves_the_file_as_it_was() {
    let folder = scratch("stream-stop");
    let path = folder.join("scene.opsim");
    run(burst(), TIGHT, 5).save(&path, KEY).unwrap();
    let older = std::fs::read(&path).unwrap();

    let sim = run(burst(), TIGHT, FRAMES);
    let mut heard = Vec::new();
    let stopped = opsim::write_blocks(&path, vec![sim.block(KEY)], &mut |progress| {
        heard.push(progress);
        progress.done < 3
    });
    assert_eq!(stopped.unwrap(), None);
    assert_eq!(heard.len(), 3);
    assert!(std::fs::read(&path).unwrap() == older);
    assert!(!path.with_extension("opsim.tmp").exists());

    // Left alone it tells of every piece and replaces the file.
    let mut last = SaveProgress::default();
    let report = opsim::write_blocks(&path, vec![sim.block(KEY)], &mut |progress| {
        last = progress;
        true
    });
    let report = report.unwrap().expect("nothing stopped it");
    let with_particles = (states(&sim, 1..=FRAMES).iter())
        .filter(|s| !s.particles.is_empty())
        .count();
    assert_eq!(last.total, with_particles + sim.cache.checkpoints.len());
    assert_eq!(last.done, last.total);
    assert_eq!(report.bytes, std::fs::metadata(&path).unwrap().len());
    assert!(!path.with_extension("opsim.tmp").exists());
    let back = Simulation::load(&path, KEY, burst()).unwrap();
    assert_eq!(states(&back, 1..=FRAMES), states(&sim, 1..=FRAMES));
    let _ = std::fs::remove_dir_all(folder);
}

/// The block is taken, then every frame is simulated again with another
/// gravity: the file written from the block afterwards holds the frames
/// of before, also those that were in the spill file.
#[test]
fn a_block_keeps_the_frames_it_was_taken_with() {
    let mut sim = run(burst(), TIGHT, 20);
    let then = states(&sim, 1..=20);
    let block = sim.block(KEY);

    let mut changed = sim.setup().clone();
    changed.settings.gravity = [0.0, -3.0, 0.0];
    sim.update_setup(changed, 1).unwrap();
    sim.advance_to(FRAMES, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_ne!(states(&sim, 20..=20)[0], then[19], "simulated again");

    let folder = scratch("stream-block");
    let path = folder.join("scene.opsim");
    let written = opsim::write_blocks(&path, vec![block], &mut |_| true);
    assert!(written.unwrap().is_some());
    let back = Simulation::load(&path, KEY, burst()).unwrap();
    assert_eq!(back.cache_status().valid_count(), 20);
    assert_eq!(states(&back, 1..=20), then);
    let _ = std::fs::remove_dir_all(folder);
}

/// One solver's block is read without unpacking the others: damage in
/// one leaves the other readable.
#[test]
fn a_damaged_block_leaves_the_other_solver_its_frames() {
    let folder = scratch("stream-other-block");
    let path = folder.join("scene.opsim");
    let a = run(burst(), TIGHT, 10);
    let b = run(burst(), TIGHT, 8);
    opsim::write_all(&path, &[(11, &a), (22, &b)]).unwrap();
    let blocks = chunks_as_before(&path);
    let particles = blocks[0].iter().find(|c| &c.tag == b"PRTC").unwrap();
    let mut bytes = std::fs::read(&path).unwrap();
    let middle = particles.at + particles.stored / 2;
    bytes[middle..middle + 64].fill(0xff);
    std::fs::write(&path, &bytes).unwrap();

    assert!(Simulation::load(&path, 11, burst()).is_err());
    assert!(opsim::read_all(&path).is_err());
    let back = Simulation::load(&path, 22, burst()).unwrap();
    assert_eq!(states(&back, 1..=8), states(&b, 1..=8));
    let _ = std::fs::remove_dir_all(folder);
}
