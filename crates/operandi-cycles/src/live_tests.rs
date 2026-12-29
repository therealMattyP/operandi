//! The live viewport session (`LiveSession`, oc_live_*): one running Cycles
//! session that each update restarts, whose pictures converge to what a
//! final render of the same settings gives.
use super::live::{LiveFeed, LivePicture, LiveSession};
use super::*;
use operandi_core::mesh::Mesh;
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(120);

fn boxes() -> PreparedMeshes {
    let mut scene = Scene::default();
    for x in [-0.8, 0.8] {
        scene.new_mesh().unwrap();
        let item = scene.items.last_mut().unwrap();
        item.mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap().into();
        item.transform.translation = DVec3::new(x, 0.0, 0.0);
    }
    PreparedMeshes::new(scene_meshes(&scene).unwrap()).unwrap()
}

fn settings(eye: DVec3) -> Settings {
    let forward = (-eye).normalize();
    let right = forward.cross(DVec3::Y).normalize();
    let up = right.cross(forward);
    let mut s = Settings::studio(160, 120, View::perspective(eye, right, up, forward, 0.9));
    s.samples = 8;
    s.gpu = false;
    s.denoise = false;
    s.threads = 2;
    s
}

/// The newest picture of `generation` once that generation is done.
fn converged(feed: &LiveFeed, generation: u64) -> LivePicture {
    let start = Instant::now();
    let mut last = None;
    loop {
        if let Some(p) = feed.take_picture() {
            last = Some(p);
        }
        let progress = feed.progress();
        assert_eq!(progress.error, None);
        if progress.generation == generation && progress.done {
            // The last picture can land just after "done": take it too.
            std::thread::sleep(Duration::from_millis(50));
            if let Some(p) = feed.take_picture() {
                last = Some(p);
            }
            let picture = last.expect("a picture before done");
            assert_eq!(picture.generation, generation);
            return picture;
        }
        assert!(start.elapsed() < WAIT, "live render didn't converge");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn mean_difference(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f32>() / a.len() as f32
}

#[test]
fn live_session_converges_to_the_final_render_and_restarts_in_place() {
    let meshes = boxes();
    let front = settings(DVec3::new(0.0, 1.5, 4.0));
    let mut live = LiveSession::new();
    let feed = live.feed();
    let report = live.update(&meshes, &front, false).unwrap();
    assert_eq!(report.generation, 1);
    let first = converged(&feed, 1);
    assert_eq!(
        (first.width, first.height),
        (160, 120),
        "full size at the end"
    );
    let final_render = Session::new()
        .render_prepared(&meshes, &front, &RenderControl::default())
        .unwrap();
    // Same samples and seed as a final render, up to how the display pass
    // stores it (half floats).
    let off = mean_difference(&first.rgba, &final_render.rgba);
    assert!(off < 0.01, "live picture differs from the render by {off}");

    // A new camera restarts sampling in the same session.
    let id = live.native_id();
    let side = settings(DVec3::new(3.0, 1.0, 3.0));
    live.update(&meshes, &side, false).unwrap();
    let moved = converged(&feed, 2);
    assert_eq!(live.native_id(), id, "kept the running session");
    let side_render = Session::new()
        .render_prepared(&meshes, &side, &RenderControl::default())
        .unwrap();
    let to_side = mean_difference(&moved.rgba, &side_render.rgba);
    let to_front = mean_difference(&moved.rgba, &first.rgba);
    let renders = mean_difference(&side_render.rgba, &final_render.rgba);
    assert!(
        to_side < 1e-3 && to_front > 5e-3,
        "the view changed: to side {to_side}, to front {to_front}, renders {renders}"
    );
}

/// While the camera moves Cycles starts each update coarse (its start
/// resolution); a fixed navigation size starts at the size asked for.
#[test]
fn live_session_starts_coarse_unless_the_size_is_fixed() {
    let meshes = boxes();
    let mut s = settings(DVec3::new(0.0, 1.5, 4.0));
    s.width = 640;
    s.height = 480;
    s.samples = 4;
    let mut live = LiveSession::new();
    let feed = live.feed();
    live.update(&meshes, &s, false).unwrap();
    let first = first_picture(&feed, 1);
    assert!(
        first.width < 640,
        "Cycles' start resolution: {}",
        first.width
    );
    converged(&feed, 1);

    live.update(&meshes, &s, true).unwrap();
    let fixed = first_picture(&feed, 2);
    assert_eq!((fixed.width, fixed.height), (640, 480));
}

/// Denoising follows each update's settings (the view's Denoise switch).
#[test]
fn live_session_denoise_follows_the_settings() {
    let meshes = boxes();
    let mut s = settings(DVec3::new(0.0, 1.5, 4.0));
    s.samples = 2;
    let mut live = LiveSession::new();
    let feed = live.feed();
    assert!(!live.update(&meshes, &s, false).unwrap().denoised);
    let noisy = converged(&feed, 1);
    s.denoise = true;
    s.denoise_options.start_sample = 1;
    assert!(live.update(&meshes, &s, false).unwrap().denoised);
    let clean = converged(&feed, 2);
    assert!(
        mean_difference(&noisy.rgba, &clean.rgba) > 1e-3,
        "denoising changed the picture"
    );
    s.denoise = false;
    assert!(!live.update(&meshes, &s, false).unwrap().denoised);
    let again = converged(&feed, 3);
    assert!(
        mean_difference(&noisy.rgba, &again.rgba) < 1e-4,
        "off again"
    );
}

fn first_picture(feed: &LiveFeed, generation: u64) -> LivePicture {
    let start = Instant::now();
    loop {
        if let Some(p) = feed.take_picture()
            && p.generation == generation
        {
            return p;
        }
        assert!(start.elapsed() < WAIT, "no live picture");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn live_settings_carry_the_denoise_start_sample() {
    let mut s = settings(DVec3::new(0.0, 1.5, 4.0));
    assert_eq!(s.denoise_options.start_sample, 0, "Cycles' default");
    s.denoise_options.start_sample = 4;
    assert_eq!(s.clone().denoise_options.start_sample, 4);
}
