//! The cache's memory budget (cache.rs): frames past it keep their
//! points in the spill file and read back the same, stepping resumes
//! from them, and a frame simulated again gives its place back.
//! Checkpoints go there first, and big ones are written less often.

use std::sync::atomic::AtomicBool;

use crate::opsim_tests::scratch;
use crate::test_scenes::*;
use crate::*;

const SYSTEM: u64 = 100;
pub(crate) const FRAMES: i32 = 30;
/// Under one frame of this scene, so every frame but the last read
/// leaves memory.
const TIGHT: u64 = 1;

/// A ground and a burst of 2000 particles falling on it: each frame's
/// points are well past the size that stays in memory regardless.
pub(crate) fn burst() -> SimSetup {
    let (ground_body, ground_collider) = ground();
    let mut emitter = EmitterDesc::new(EmitterId(200), Pose::at([0.0, 2.0, 0.0]), 2, FRAMES);
    emitter.rate = 0.0;
    emitter.burst = 2000;
    emitter.lifetime = 0.0;
    emitter.spread = 1.0;
    let mut system = ParticleSystemDesc::new(ParticleSystemId(SYSTEM));
    system.emitters.push(emitter);
    SimSetup {
        settings: settings(FRAMES),
        bodies: vec![ground_body],
        colliders: vec![ground_collider],
        kinematic_tracks: Vec::new(),
        constraint_tracks: Vec::new(),
        constraints: Vec::new(),
        flips: Vec::new(),
        forces: Vec::new(),
        goals: Vec::new(),
        hook_key: None,
        shape_hook_key: None,
        particles: vec![system],
        cloths: Vec::new(),
        mpms: Vec::new(),
        smokes: Vec::new(),
        whitewaters: Vec::new(),
        worlds: Vec::new(),
        rules: Vec::new(),
    }
}

fn run(budget: u64, to: i32) -> Simulation {
    let mut sim = Simulation::new(burst()).unwrap();
    sim.set_cache_budget(budget);
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

/// Every frame's whole state.
fn states(sim: &Simulation) -> Vec<FrameState> {
    (1..=FRAMES)
        .map(|f| sim.frame(f).expect("simulated").state.clone())
        .collect()
}

#[test]
fn frames_past_the_budget_leave_memory_and_read_back_the_same() {
    let roomy = run(DEFAULT_CACHE_BUDGET, FRAMES);
    assert_eq!(roomy.cache_memory().on_disk, 0, "no spill file needed");
    let one_frame = roomy.cache_memory().in_memory / (FRAMES as u64 - 1);
    assert!(one_frame > 100_000, "2000 particles: {one_frame} bytes");

    let mut tight = run(TIGHT, FRAMES);
    let memory = tight.cache_memory();
    assert!(memory.in_memory <= 3 * one_frame, "{memory:?}");
    assert!(memory.on_disk > 20 * one_frame / 2, "{memory:?}");
    assert_eq!(tight.cache_problem(), None);
    // Reading brings frames in; trimming takes them out again.
    assert_eq!(states(&tight), states(&roomy));
    assert!(tight.cache_memory().in_memory > 20 * one_frame);
    tight.trim_cache();
    assert!(tight.cache_memory().in_memory <= 3 * one_frame);
    assert_eq!(states(&tight), states(&roomy), "and they read back again");
}

#[test]
fn bodies_and_status_are_read_without_the_points() {
    let tight = run(TIGHT, FRAMES);
    let before = tight.cache_memory().in_memory;
    for frame in 1..=FRAMES {
        let view = tight.frame_bodies(frame).expect("simulated");
        assert_eq!(view.state.frame, frame);
        assert_eq!(view.state.bodies.len(), 1, "the ground");
        assert_eq!(tight.frame_status(frame), FrameStatus::Valid);
    }
    assert_eq!(tight.frame_status(FRAMES + 1), FrameStatus::Missing);
    assert_eq!(tight.cache_memory().in_memory, before);
    assert_eq!(tight.body_track(GROUND_ID).0.len(), FRAMES as usize);
    assert_eq!(tight.cache_memory().in_memory, before);
}

/// A longer range leaves frames 1 to 15 valid; stepping goes on from the
/// checkpoint at frame 11, whose particles come back from the spill file.
#[test]
fn stepping_resumes_from_a_frame_in_the_spill_file() {
    let longer = |sim: &mut Simulation| {
        let mut setup = sim.setup().clone();
        setup.settings.frame_end = FRAMES + 2;
        sim.update_setup(setup, 16).unwrap();
        sim.advance_to(FRAMES, &AtomicBool::new(false), |_| {})
            .unwrap();
    };
    let mut roomy = run(DEFAULT_CACHE_BUDGET, FRAMES);
    let mut tight = run(TIGHT, FRAMES);
    let straight = states(&roomy);
    longer(&mut roomy);
    longer(&mut tight);
    assert_eq!(tight.frame_status(FRAMES), FrameStatus::Valid);
    assert_eq!(states(&tight), states(&roomy));
    assert_eq!(
        states(&tight),
        straight,
        "the same frames as without a stop"
    );
}

#[test]
fn a_frame_simulated_again_gives_its_place_back() {
    let mut tight = run(TIGHT, FRAMES);
    let first = tight.cache_memory().on_disk;
    for gravity in [-5.0, -3.0, -1.0] {
        let mut setup = tight.setup().clone();
        setup.settings.gravity = [0.0, gravity, 0.0];
        tight.update_setup(setup, 1).unwrap();
        tight
            .advance_to(FRAMES, &AtomicBool::new(false), |_| {})
            .unwrap();
    }
    let after = tight.cache_memory().on_disk;
    assert!(after <= first + first / 10, "{first} bytes, then {after}");
}

#[test]
fn a_cache_file_holds_the_frames_from_the_spill_file_too() {
    let tight = run(TIGHT, FRAMES);
    let folder = scratch("cache-budget");
    let path = folder.join("scene.opsim");
    tight.save(&path, 5).unwrap();
    let back = Simulation::load(&path, 5, burst()).unwrap();
    assert_eq!(states(&back), states(&tight));
    let _ = std::fs::remove_dir_all(folder);
}

/// A copy of a cache reads the same pieces of the same file.
#[test]
fn a_copied_cache_shares_the_spill_file() {
    let tight = run(TIGHT, FRAMES);
    let copy = tight.cache.clone();
    let from_copy = copy.frames[&20].solved().state.clone();
    drop(copy);
    assert_eq!(tight.frame(20).unwrap().state, &from_copy);
}

/// A wavy ground of `2 * side * side` triangles under two cubes: its
/// checkpoints are well past the size that stays in memory regardless.
fn cubes_on_a_mesh(side: u32, frame_end: i32) -> SimSetup {
    let mut setup = falling_cubes(2, frame_end);
    let at = |i: u32| i as f32 / side as f32 * 20.0 - 10.0;
    let points = (0..=side)
        .flat_map(|z| (0..=side).map(move |x| (x, z)))
        .map(|(x, z)| [at(x), 0.05 * ((x + z) % 2) as f32, at(z)])
        .collect();
    let row = side + 1;
    let triangles = (0..side)
        .flat_map(|z| (0..side).map(move |x| z * row + x))
        .flat_map(|a| [[a, a + row, a + 1], [a + 1, a + row, a + row + 1]])
        .collect();
    setup.colliders[0].shape = ColliderShape::TriMesh { points, triangles };
    setup.bodies[0].start_pose = Pose::IDENTITY;
    setup
}

/// Frames 26 on are dropped, so stepping goes on from the checkpoint at
/// frame 21, which is in the spill file.
#[test]
fn checkpoints_past_the_budget_leave_memory_and_resume_the_same() {
    let run = |budget: u64| {
        let mut sim = Simulation::new(cubes_on_a_mesh(30, 40)).unwrap();
        sim.set_cache_budget(budget);
        sim.advance_to(40, &AtomicBool::new(false), |_| {}).unwrap();
        sim
    };
    let roomy = run(DEFAULT_CACHE_BUDGET);
    let held = roomy.cache_memory();
    assert_eq!(roomy.cache.checkpoints.len(), 4, "frames 1, 11, 21 and 31");
    assert!(held.checkpoints > 4 * 100_000, "1800 triangles: {held:?}");
    assert_eq!(held.on_disk, 0);

    let spilled = run(TIGHT);
    let memory = spilled.cache_memory();
    assert_eq!(memory.checkpoints, 0, "{memory:?}");
    assert!(memory.on_disk >= held.checkpoints, "{memory:?}");
    assert_eq!(spilled.cache.checkpoints, roomy.cache.checkpoints);

    // A solver that is nowhere yet, with that cache less its last frames.
    let mut tight = Simulation::new(cubes_on_a_mesh(30, 40)).unwrap();
    tight.cache = spilled.cache.clone();
    tight.cache.frames.retain(|&f, _| f <= 25);
    let p = tight
        .advance_to(40, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(p.done, 19, "stepped again from the checkpoint at frame 21");
    for frame in 1..=40 {
        let (again, straight) = (tight.frame(frame), roomy.frame(frame));
        assert_eq!(again.unwrap().state, straight.unwrap().state);
    }
    assert_eq!(tight.cache_problem(), None);
}

/// A checkpoint in the spill file goes into a cache file like one in
/// memory.
#[test]
fn a_cache_file_holds_the_checkpoints_from_the_spill_file_too() {
    let mut tight = Simulation::new(cubes_on_a_mesh(30, 25)).unwrap();
    tight.set_cache_budget(TIGHT);
    tight
        .advance_to(25, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(tight.cache_memory().checkpoints, 0);
    let folder = scratch("cache-budget-checkpoints");
    let path = folder.join("scene.opsim");
    tight.save(&path, 5).unwrap();
    let back = Simulation::load(&path, 5, cubes_on_a_mesh(30, 25)).unwrap();
    assert_eq!(back.cache.checkpoints, tight.cache.checkpoints);
    let _ = std::fs::remove_dir_all(folder);
}

/// A cache with one checkpoint of `snapshot` bytes at frame 1 and frame
/// `frame` holding `points` particles.
fn cache_with(snapshot: usize, frame: i32, points: usize) -> crate::cache::SimCache {
    let mut cache = crate::cache::SimCache::default();
    cache.store_checkpoint(1, vec![0u8; snapshot]);
    let particles = ParticleFrame {
        positions: vec![[0.0; 3]; points],
        ..ParticleFrame::default()
    };
    let state = FrameState {
        frame,
        bodies: Vec::new(),
        broken: Vec::new(),
        flips: Vec::new(),
        particles: vec![particles],
        cloths: Vec::new(),
        mpms: Vec::new(),
        smokes: Vec::new(),
        whitewaters: Vec::new(),
        worlds: Vec::new(),
        shapes: Vec::new(),
        body_values: Default::default(),
        constraint_values: Default::default(),
    };
    let contacts = Vec::new();
    cache.store_frame(crate::solver::SolvedFrame { state, contacts });
    cache
}

/// With a checkpoint every 10 frames: a snapshot that fits the room is
/// written every time, one over twice the room next to frames without
/// points only every third time, and next to frames with a quarter of
/// the room in points every time again.
#[test]
fn a_big_checkpoint_is_written_less_often() {
    use crate::cache::CHECKPOINT_ROOM as ROOM;
    for frame in [11, 21, 31] {
        assert!(cache_with(ROOM / 8, frame, 0).checkpoint_due(frame, 10));
        assert!(cache_with(ROOM, frame, 0).checkpoint_due(frame, 10));
        let due = cache_with(2 * ROOM + 1, frame, 0).checkpoint_due(frame, 10);
        assert_eq!(due, frame == 31, "frame {frame}");
        let points = ROOM / 4 / std::mem::size_of::<Vec3>();
        assert!(cache_with(2 * ROOM + 1, frame, points).checkpoint_due(frame, 10));
    }
    assert!(crate::cache::SimCache::default().checkpoint_due(11, 10));
}

/// A snapshot of three times the room in a run of 60 frames without
/// points: the start and one more, not one every 10 frames.
#[test]
fn a_run_with_big_checkpoints_keeps_fewer() {
    let big = || vec![0u8; 3 * crate::cache::CHECKPOINT_ROOM];
    let mut sim = Simulation::new(falling_cubes(2, 60)).unwrap();
    sim.cache.store_checkpoint(1, big());
    let mut frames = Vec::new();
    for frame in 2..=60 {
        sim.advance_to(frame, &AtomicBool::new(false), |_| {})
            .unwrap();
        if let Some(checkpoint) = sim.cache.checkpoints.get_mut(&frame) {
            // As big as the one before it, like a real one.
            *checkpoint = big().into();
            frames.push(frame);
        }
    }
    assert_eq!(frames, [31], "every third place");
}
