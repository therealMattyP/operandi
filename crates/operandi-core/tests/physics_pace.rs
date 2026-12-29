//! A Simulate's pace (`JobPace`): the time a frame takes, smoothed, the
//! time left from it, and the progress row's text.
use std::time::{Duration, Instant};

use operandi_core::physics_runtime::{JobPace, JobProgress};

fn at(done: u32, total: u32) -> JobProgress {
    JobProgress { done, total }
}

/// A pace fed one progress every `step`, frame by frame from `first`.
fn steady(first: u32, frames: u32, total: u32, step: Duration) -> JobPace {
    let start = Instant::now();
    let mut pace = JobPace::starting(first, start);
    for n in 1..=frames {
        pace.record(at(first + n, total), start + step * n);
    }
    pace
}

#[test]
fn the_frames_done_before_the_job_do_not_count() {
    // 100 of 250 frames were simulated before; 10 more take 0.5 s each.
    let pace = steady(100, 10, 250, Duration::from_millis(500));
    let each = pace.seconds_per_frame().unwrap();
    assert!((each - 0.5).abs() < 1e-9, "{each}");
    let left = pace.seconds_left(at(110, 250)).unwrap();
    assert!((left - 70.0).abs() < 1e-6, "{left}");
    assert_eq!(
        pace.text(at(110, 250)),
        "110 of 250 frames, 0.5 s a frame, about 70 s left"
    );
}

#[test]
fn nothing_is_claimed_before_a_frame_is_done() {
    let pace = JobPace::starting(0, Instant::now());
    assert_eq!(pace.seconds_per_frame(), None);
    assert_eq!(pace.seconds_left(at(0, 250)), None);
    assert_eq!(pace.text(at(0, 250)), "0 of 250 frames");
    assert_eq!(JobPace::default().text(at(3, 9)), "3 of 9 frames");
}

/// Frames that turn heavy move the pace within a few frames, one slow
/// frame alone doesn't double it.
#[test]
fn the_pace_follows_the_last_frames() {
    let start = Instant::now();
    let mut pace = steady(0, 20, 500, Duration::from_millis(100));
    let fast_end = start + Duration::from_millis(2000);
    pace.record(at(21, 500), fast_end + Duration::from_secs(1));
    let after_one = pace.seconds_per_frame().unwrap();
    assert!(after_one > 0.1 && after_one < 0.2 * 2.0, "{after_one}");
    let mut now = fast_end + Duration::from_secs(1);
    for done in 22..=40 {
        now += Duration::from_secs(1);
        pace.record(at(done, 500), now);
    }
    let settled = pace.seconds_per_frame().unwrap();
    assert!((settled - 1.0).abs() < 0.01, "{settled}");
}

/// A setup changed under the run takes `done` back: counting goes on from
/// there, and the frames stepped again are timed like any others.
#[test]
fn progress_that_goes_back_keeps_the_pace() {
    let start = Instant::now();
    let mut pace = steady(0, 10, 100, Duration::from_millis(200));
    let now = start + Duration::from_millis(2000);
    pace.record(at(3, 100), now + Duration::from_millis(200));
    let each = pace.seconds_per_frame().unwrap();
    assert!(
        (each - 0.2).abs() < 1e-9,
        "unchanged by the step back: {each}"
    );
    pace.record(at(4, 100), now + Duration::from_millis(400));
    let each = pace.seconds_per_frame().unwrap();
    assert!((each - 0.2).abs() < 1e-9, "{each}");
    // Two solvers finishing a frame each in one turn are two frames.
    pace.record(at(6, 100), now + Duration::from_millis(800));
    assert!((pace.seconds_per_frame().unwrap() - 0.2).abs() < 1e-9);
}

#[test]
fn times_are_no_more_exact_than_an_estimate() {
    let text = |each_ms: u64, done: u32, total: u32| {
        steady(0, done, total, Duration::from_millis(each_ms)).text(at(done, total))
    };
    assert_eq!(
        text(35, 10, 20),
        "10 of 20 frames, 35 ms a frame, about 1 s left"
    );
    assert_eq!(
        text(400, 10, 60),
        "10 of 60 frames, 0.4 s a frame, about 20 s left"
    );
    assert_eq!(
        text(400, 10, 250),
        "10 of 250 frames, 0.4 s a frame, about 2 min left"
    );
    assert_eq!(
        text(12_000, 2, 100),
        "2 of 100 frames, 12 s a frame, about 20 min left"
    );
    assert_eq!(
        text(30_000, 2, 502),
        "2 of 502 frames, 30 s a frame, about 4 h 10 min left"
    );
    assert_eq!(text(400, 60, 60), "60 of 60 frames", "nothing is left");
}
