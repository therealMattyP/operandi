//! A Simulate job (`SimulateJob::run`): it steps the earliest frame not
//! simulated yet, one frame a turn, so a setup changed under it starts
//! again at its first stale frame, and its progress counts the frames
//! simulated now. The frame is stepped with the caches free: they read,
//! and Clear Cache or a stop at once ends the run, while it is on its way
//! (#1739).
#![cfg(feature = "physics")]
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use glam::{DVec3, dvec3};
use operandi_core::physics_runtime::{FrameStatus, JobEnd};
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn add_box(e: &mut Editor, name: &str, at: DVec3, size: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    item.mesh = cube_geometry(DVec3::ZERO, size).unwrap().into();
    item.transform.translation = at;
    item.id
}

/// A box above a ground collider, frames 0 to 30: the editor and the box.
fn drop_scene() -> (Editor, u64) {
    let mut e = Editor::default();
    let ground = add_box(&mut e, "Ground", dvec3(0., -0.5, 0.), dvec3(20., 1., 20.));
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{ground}"),
    );
    let body = add_box(&mut e, "Box", dvec3(0., 3., 0.), DVec3::ONE);
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{body}"));
    ok(&mut e, "operandi.physics.solver.set attr:end value:30");
    (e, body)
}

/// Every frame's status in the first solver's cache, from its start on.
fn statuses(e: &Editor) -> Vec<FrameStatus> {
    let bars = e.physics_cache_bars();
    bars.into_iter().next().expect("a cache bar").frames
}

#[test]
fn progress_counts_the_frames_simulated_now() {
    let (mut e, _) = drop_scene();
    ok(&mut e, "operandi.physics.simulate frame:10");
    let job = e.physics_job(None).unwrap();
    assert_eq!(job.total(), 30);
    let before = job.progress();
    assert_eq!((before.done, before.total), (10, 30), "before it runs");
    let mut seen = Vec::new();
    job.run(&AtomicBool::new(false), |p| seen.push((p.done, p.total)))
        .unwrap();
    let expected: Vec<(u32, u32)> = (11..=30).map(|done| (done, 30)).collect();
    assert_eq!(seen, expected, "the ten frames done before count");
}

/// The window can read the cache between any two frames only when each
/// turn steps one: after an edit at frame 10 the run goes on at frame 1.
#[test]
fn a_setup_changed_under_a_run_starts_again_frame_by_frame() {
    let (mut e, body) = drop_scene();
    let job = e.physics_job(None).unwrap();
    let mut seen = Vec::new();
    let mut edited = false;
    job.run(&AtomicBool::new(false), |p| {
        seen.push(p.done);
        if p.done == 10 && !edited {
            edited = true;
            ok(
                &mut e,
                &format!("operandi.physics.set item:{body} attr:density value:500"),
            );
            e.physics_sync();
            assert_eq!(statuses(&e)[10], FrameStatus::Stale);
        }
    })
    .unwrap();
    let expected: Vec<u32> = (1..=10).chain(1..=30).collect();
    assert_eq!(seen, expected);
    assert!(statuses(&e).iter().all(|&s| s == FrameStatus::Valid));
}

#[test]
fn a_cancelled_run_keeps_the_frames_it_finished() {
    let (mut e, _) = drop_scene();
    let job = e.physics_job(None).unwrap();
    let cancel = AtomicBool::new(false);
    job.run(&cancel, |p| cancel.store(p.done == 5, Ordering::Relaxed))
        .unwrap();
    let frames = statuses(&e);
    assert!(frames[..=5].iter().all(|&s| s == FrameStatus::Valid));
    assert!(frames[6..].iter().all(|&s| s == FrameStatus::Missing));
    // The next run carries on from there.
    let job = e.physics_job(None).unwrap();
    let mut first = None;
    job.run(&AtomicBool::new(false), |p| {
        first.get_or_insert(p.done);
    })
    .unwrap();
    assert_eq!(first, Some(6));
}

fn no() -> AtomicBool {
    AtomicBool::new(false)
}

/// Clear Cache under a run ends it: it used to start the whole range
/// again, so a simulation couldn't be reset before its last frame.
#[test]
fn clear_cache_ends_a_run() {
    let (mut e, _) = drop_scene();
    let job = e.physics_job(None).unwrap();
    let mut seen = Vec::new();
    let end = job.run_until(&no(), &no(), |p| {
        seen.push(p.done);
        if p.done == 5 {
            ok(&mut e, "operandi.physics.clearCache");
        }
    });
    assert_eq!(end, Ok(JobEnd::Ended));
    assert_eq!(seen, [1, 2, 3, 4, 5]);
    let frames = statuses(&e);
    assert_eq!(frames[0], FrameStatus::Valid);
    assert!(frames[1..].iter().all(|&s| s == FrameStatus::Missing));
    // A run made after it simulates as ever.
    let job = e.physics_job(None).unwrap();
    assert_eq!(job.run_until(&no(), &no(), |_| {}), Ok(JobEnd::Finished));
    assert!(statuses(&e).iter().all(|&s| s == FrameStatus::Valid));
}

/// Another scene ends a run of the one before: its solver items can
/// have the same ids.
#[test]
fn another_scene_ends_a_run() {
    let (e, _) = drop_scene();
    let mut e = e;
    let job = e.physics_job(None).unwrap();
    let runtime = e.physics.clone();
    let mut turns = 0;
    let end = job.run_until(&no(), &no(), |p| {
        turns += 1;
        if p.done == 3 {
            runtime.reset();
        }
    });
    assert_eq!(end, Ok(JobEnd::Ended));
    assert_eq!(turns, 3);
}

#[test]
fn a_run_says_how_it_ended() {
    let (mut e, _) = drop_scene();
    let job = e.physics_job(None).unwrap();
    let cancel = no();
    let end = job.run_until(&cancel, &no(), |p| {
        cancel.store(p.done == 5, Ordering::Relaxed);
    });
    assert_eq!(end, Ok(JobEnd::Stopped));
    let abort = no();
    let end = job.run_until(&no(), &abort, |p| {
        abort.store(p.done == 9, Ordering::Relaxed);
    });
    assert_eq!(end, Ok(JobEnd::Stopped));
    let frames = statuses(&e);
    assert!(frames[..=9].iter().all(|&s| s == FrameStatus::Valid));
    assert!(frames[10..].iter().all(|&s| s == FrameStatus::Missing));
    assert_eq!(job.run_until(&no(), &no(), |_| {}), Ok(JobEnd::Finished));
}

/// A block of sand over frames 0 to `SAND_END`: each frame takes the
/// worker many substeps, so the window gets to look while one is on its
/// way. The editor and the block.
fn sand_scene() -> (Editor, u64) {
    let mut e = Editor::default();
    let block = add_box(&mut e, "Sand", dvec3(0., 0.6, 0.), DVec3::splat(0.4));
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{block}"),
    );
    ok(
        &mut e,
        &format!(
            "operandi.physics.continuum.set item:{block} attr:domain value:[-0.6,0,-0.6,0.6,1.4,0.6]"
        ),
    );
    ok(
        &mut e,
        &format!("operandi.physics.solver.set attr:end value:{SAND_END}"),
    );
    e.physics_sync();
    (e, block)
}

const SAND_END: i64 = 12;

/// The simulated points of `item` at `frame`, as the scene shows them.
fn points_at(e: &Editor, item: u64, frame: i64) -> Vec<DVec3> {
    let points = e.physics_points_at(frame).expect("the caches are free");
    let shown = points.get(item).expect("simulated points");
    shown.data.positions.clone()
}

/// What is simulated reads while the worker steps the rest. The worker
/// used to hold the caches for each whole frame, so play and scrubbing
/// over simulated frames moved at the simulation's pace.
#[test]
fn simulated_frames_read_while_a_frame_is_stepped() {
    let (e, _) = sand_scene();
    let mut e = e;
    let job = e.physics_job(None).unwrap();
    let done = Arc::new(AtomicBool::new(false));
    let worker_done = done.clone();
    let worker = std::thread::spawn(move || {
        let end = job.run_until(&no(), &no(), |_| {});
        worker_done.store(true, Ordering::SeqCst);
        end
    });
    while !e.physics_ready_at(1) && !done.load(Ordering::SeqCst) {
        std::thread::yield_now();
    }
    let (mut free, mut busy) = (0u32, 0u32);
    while !done.load(Ordering::SeqCst) {
        match e.physics_ready_at(1) {
            true => free += 1,
            false => busy += 1,
        }
        std::thread::sleep(std::time::Duration::from_micros(200));
    }
    assert_eq!(worker.join().unwrap(), Ok(JobEnd::Finished));
    assert!(
        free > 4 * busy,
        "frame 1 read {free} times and was held {busy} times while the rest was stepped"
    );
}

/// A run told to stop at once gives up the frame on its way. The frames
/// before it are kept, and the run that goes on ends where one that was
/// never stopped does.
#[test]
fn a_frame_given_up_is_simulated_again_the_same() {
    let (whole, whole_block) = sand_scene();
    let mut whole = whole;
    let job = whole.physics_job(None).unwrap();
    assert_eq!(job.run_until(&no(), &no(), |_| {}), Ok(JobEnd::Finished));
    let (mut e, block) = sand_scene();
    let job = e.physics_job(None).unwrap();
    let abort = Arc::new(AtomicBool::new(false));
    let worker_abort = abort.clone();
    let worker = std::thread::spawn(move || job.run_until(&no(), &worker_abort, |_| {}));
    while !e.physics_ready_at(3) && !worker.is_finished() {
        std::thread::yield_now();
    }
    // Frame 3 is there: the worker is in a frame after it now.
    abort.store(true, Ordering::Relaxed);
    assert_eq!(worker.join().unwrap(), Ok(JobEnd::Stopped));
    let frames = statuses(&e);
    assert!(frames[..=3].iter().all(|&s| s == FrameStatus::Valid));
    assert_eq!(frames[SAND_END as usize], FrameStatus::Missing);
    let job = e.physics_job(None).unwrap();
    assert_eq!(job.run_until(&no(), &no(), |_| {}), Ok(JobEnd::Finished));
    let (given_up, straight) = (
        points_at(&e, block, SAND_END),
        points_at(&whole, whole_block, SAND_END),
    );
    assert!(!straight.is_empty());
    assert!(given_up == straight, "the sand ended elsewhere");
}

/// One Simulate at a time: a second is refused while the first runs,
/// and live play leaves the stepping to the one that runs. Both asked
/// from between two of the first one's frames.
#[test]
fn a_second_run_is_refused_while_the_first_runs() {
    let (mut e, _) = sand_scene();
    let first = e.physics_job(None).unwrap();
    let second = e.physics_job(None).unwrap();
    let mut refused = None;
    let mut play_stepped = None;
    let end = first.run_until(&no(), &no(), |p| {
        refused.get_or_insert_with(|| second.run_until(&no(), &no(), |_| {}));
        play_stepped.get_or_insert_with(|| {
            assert!(e.physics.simulating() && p.done < p.total);
            ok(&mut e, &format!("operandi.time.set frame:{SAND_END}"));
            e.physics_show_current(true);
            e.physics_ready_at(SAND_END)
        });
    });
    assert_eq!(end, Ok(JobEnd::Finished));
    let refused = refused.expect("a frame was stepped");
    assert!(refused.is_err_and(|e| e.contains("running already")));
    assert_eq!(play_stepped, Some(false), "play stepped beside the run");
    // The run is over: the next one isn't refused.
    assert!(!e.physics.simulating());
    assert_eq!(second.run_until(&no(), &no(), |_| {}), Ok(JobEnd::Finished));
}
