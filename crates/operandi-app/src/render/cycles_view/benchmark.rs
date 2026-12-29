//! Opt-in timing of the live viewport with original generated scenes, on
//! the CPU and on the graphics card. Run the ignored test with --nocapture
//! and no other rendering jobs. BENCH_DEVICES=cpu or gpu limits the devices.
use super::*;
use crate::render::cycles_view_settings::Quality;
use operandi_core::{Face, Mesh};

const SIZE: [u32; 2] = [960, 540];
const ORBIT_STEP: f64 = 0.025;
const ORBIT_FRAMES: u32 = 16;
// First GPU runs compile Metal kernels, which can take minutes.
const TIMEOUT: Duration = Duration::from_secs(900);

fn wavy_grid(n: u32) -> Mesh {
    let mut mesh = Mesh::default();
    for j in 0..=n {
        for i in 0..=n {
            let x = f64::from(i) / f64::from(n) - 0.5;
            let y = f64::from(j) / f64::from(n) - 0.5;
            mesh.vertices.push(glam::DVec3::new(
                x * 4.,
                0.3 * (x * 9.).sin() * (y * 7.).cos(),
                y * 4.,
            ));
        }
    }
    for j in 0..n {
        for i in 0..n {
            let a = j * (n + 1) + i;
            mesh.faces.push(Face {
                vertices: vec![a, a + 1, a + n + 2, a + n + 1],
                uv: None,
                material: Default::default(),
                smooth: false,
                part: None,
                material_label: None,
            });
        }
    }
    mesh
}

fn wait_for_frame(
    app: &mut Operandi,
    ctx: &egui::Context,
    mut ready: impl FnMut(&CyclesView) -> bool,
) -> Duration {
    let start = Instant::now();
    loop {
        app.cycles_frame(ctx, app.active_view, SIZE);
        let cycles = app.storm_views.cycles.as_ref().unwrap();
        assert_eq!(cycles.error, None);
        if ready(cycles) {
            return start.elapsed();
        }
        assert!(start.elapsed() < TIMEOUT, "render timed out");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn converged(cycles: &CyclesView) -> bool {
    !cycles.motion
        && cycles.finished
        && cycles
            .picture
            .as_ref()
            .is_some_and(|picture| [picture.width, picture.height] == SIZE)
}

/// The shown picture is of the current camera pose (any size: a slow
/// navigation picture can outlast the settle delay, after which the view
/// asks for the whole view instead).
fn this_pose(cycles: &CyclesView) -> bool {
    let wanted = cycles.wanted.as_ref().map(|(w, _)| &w.preview.view);
    cycles
        .picture_job()
        .is_some_and(|job| Some(&job.wanted.preview.view) == wanted)
}

fn set_navigation(app: &mut Operandi, navigation: Navigation) {
    app.render_preferences.cycles_viewport.quality.navigation = navigation;
}

/// One fixed-size navigation pose: the first picture of the new pose.
fn navigation_frame(app: &mut Operandi, ctx: &egui::Context, divider: u32) -> Duration {
    set_navigation(
        app,
        match divider {
            2 => Navigation::Half,
            4 => Navigation::Quarter,
            8 => Navigation::Eighth,
            16 => Navigation::Sixteenth,
            _ => unreachable!(),
        },
    );
    app.camera.yaw += ORBIT_STEP;
    wait_for_frame(app, ctx, this_pose)
}

/// One Auto orbit pose: wait for the first picture of this pose (Cycles'
/// start resolution).
fn auto_frame(app: &mut Operandi, ctx: &egui::Context) -> Duration {
    let key = |app: &Operandi| {
        let cycles = app.storm_views.cycles.as_ref().unwrap();
        cycles.picture.as_ref().map(|picture| picture.key)
    };
    let before = key(app);
    app.camera.yaw += ORBIT_STEP;
    wait_for_frame(app, ctx, |cycles| {
        this_pose(cycles)
            && cycles
                .picture
                .as_ref()
                .is_some_and(|picture| Some(picture.key) != before)
    })
}

/// After the orbit stops: first new picture shown once the view settled
/// (and its pixel size), first full-size picture, final converged picture.
/// Timed from the last pose, like the measurements before live mode.
fn settle(app: &mut Operandi, ctx: &egui::Context) -> (Duration, u32, Duration, Duration) {
    let start = Instant::now();
    let orbit_key = app
        .storm_views
        .cycles
        .as_ref()
        .unwrap()
        .picture
        .as_ref()
        .map(|picture| picture.key);
    let mut first = None;
    let mut full = None;
    wait_for_frame(app, ctx, |cycles| {
        if let Some(picture) = cycles
            .picture
            .as_ref()
            .filter(|picture| !cycles.motion && Some(picture.key) != orbit_key)
        {
            first.get_or_insert((start.elapsed(), picture.pixel_size));
            if full.is_none() && [picture.width, picture.height] == SIZE {
                full = Some(start.elapsed());
            }
        }
        converged(cycles) && first.is_some()
    });
    let done = start.elapsed();
    let (first, size) = first.unwrap_or((done, 0));
    (first, size, full.unwrap_or(done), done)
}

/// Display frames a steady orbit lasts, and the time between them (60 Hz):
/// a hand on the mouse turns the camera every frame, whether or not a
/// picture of the last pose arrived.
const STEADY_FRAMES: u32 = 120;
const DISPLAY_FRAME: Duration = Duration::from_micros(16_667);

/// New pictures shown per second while the camera turns every display
/// frame, as in the app (the per-pose timings above wait for each pose).
fn steady_orbit(app: &mut Operandi, ctx: &egui::Context) -> f64 {
    let key = |app: &Operandi| {
        let cycles = app.storm_views.cycles.as_ref().unwrap();
        cycles.picture.as_ref().map(|picture| picture.key)
    };
    let mut last = key(app);
    let mut pictures = 0u32;
    let start = Instant::now();
    for frame in 0..STEADY_FRAMES {
        app.camera.yaw += ORBIT_STEP / 4.;
        let next = start + DISPLAY_FRAME * (frame + 1);
        while Instant::now() < next {
            app.cycles_frame(ctx, app.active_view, SIZE);
            let now = key(app);
            if now != last {
                pictures += 1;
                last = now;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    f64::from(pictures) / start.elapsed().as_secs_f64()
}

fn devices() -> Vec<(&'static str, operandi_cycles::render_device::DeviceChoice)> {
    use operandi_cycles::render_device::DeviceChoice;
    let wanted = std::env::var("BENCH_DEVICES").unwrap_or_else(|_| "cpu,gpu".into());
    [("CPU", DeviceChoice::Cpu), ("GPU", DeviceChoice::Gpu)]
        .into_iter()
        .filter(|(name, _)| wanted.to_lowercase().contains(&name.to_lowercase()))
        .collect()
}

#[test]
#[ignore = "opt-in timings with ~200k and ~5M generated triangles"]
fn cycles_view_navigation_timings() {
    use operandi_cycles::render_device::set_device_choice;
    let ctx = egui::Context::default();
    println!(
        "CYCLES_METALRT={}",
        std::env::var("CYCLES_METALRT").unwrap_or_else(|_| "(unset)".into())
    );
    let scenes = [
        (316, "default", Quality::default()),
        (1581, "default", Quality::default()),
        (316, "fast", Quality::fast()),
    ];
    for (device_name, device) in devices() {
        for &(n, quality_name, quality) in &scenes {
            let mut app = super::tests::app();
            app.editor.scene.active_mut().unwrap().mesh = wavy_grid(n).into();
            app.editor.scene.add_environment().unwrap();
            app.camera.pitch = 0.55;
            app.camera.distance = 5.;
            app.render_preferences.cycles_viewport.quality = quality;
            // BENCH_DENOISE=0 times the view without denoising.
            if std::env::var("BENCH_DENOISE").is_ok_and(|v| v == "0") {
                app.render_preferences.cycles_viewport.quality.denoise = false;
            }
            // BENCH_START=n times another Denoise Start Sample.
            if let Some(start) = std::env::var("BENCH_START")
                .ok()
                .and_then(|v| v.parse().ok())
            {
                app.render_preferences
                    .cycles_viewport
                    .quality
                    .denoise_start_sample = start;
            }
            set_device_choice(device);
            let mut view = CyclesView::new(app.active_view);
            // BENCH_CPU_BLOCKS=1 times our Auto block sizes on the processor.
            view.blocks_on_cpu = std::env::var("BENCH_CPU_BLOCKS").is_ok_and(|v| v == "1");
            app.storm_views.cycles = Some(view);
            let label = format!("[{device_name}] {} tris, {quality_name}", 2 * n * n);
            let warm = wait_for_frame(&mut app, &ctx, converged);
            println!("{label}: initial (export + load + converge) {warm:?}");

            for divider in [2, 4, 8, 16] {
                let first = navigation_frame(&mut app, &ctx, divider);
                let start = Instant::now();
                for _ in 0..ORBIT_FRAMES {
                    navigation_frame(&mut app, &ctx, divider);
                }
                let fps = f64::from(ORBIT_FRAMES) / start.elapsed().as_secs_f64();
                let cycles = app.storm_views.cycles.as_ref().unwrap();
                let shown = cycles.picture.as_ref().map_or(0, |p| p.pixel_size);
                println!(
                    "{label}: 1/{divider}: first {first:?}, orbit {fps:.1} FPS (last picture 1/{shown})"
                );
            }
            wait_for_frame(&mut app, &ctx, converged);

            for (name, navigation) in [("1/8", Navigation::Eighth), ("Auto", Navigation::Auto)] {
                set_navigation(&mut app, navigation);
                let rate = steady_orbit(&mut app, &ctx);
                println!("{label}: steady 60 Hz orbit {name}: {rate:.1} new pictures/s");
                wait_for_frame(&mut app, &ctx, converged);
            }
            set_navigation(&mut app, Navigation::Auto);
            auto_frame(&mut app, &ctx);
            let start = Instant::now();
            for _ in 0..ORBIT_FRAMES {
                auto_frame(&mut app, &ctx);
            }
            let fps = f64::from(ORBIT_FRAMES) / start.elapsed().as_secs_f64();
            let cycles = app.storm_views.cycles.as_ref().unwrap();
            let divider = cycles.picture.as_ref().map_or(0, |p| p.pixel_size);
            let (first, size, full, done) = settle(&mut app, &ctx);
            println!(
                "{label}: Auto orbit {fps:.1} FPS at 1/{divider}; after stop: first picture \
                 {first:?} (1/{size}), full-size {full:?}, converged {done:?}"
            );
        }
    }
}
