//! Big-scene measurement (Jason, 2026-11-28, branch big-scene-perf):
//! whole-frame timings on one large file (USD, LXO or .opscene) on a real
//! headless GPU, the same frame and GPU wait as `perf_snapshot_tests.rs`.
//! Measures import, memory, orbit, click-select and one-item move. Each
//! phase has a time budget so a slow scene still finishes.
//!
//! `OPERANDI_PERF_FILE=<file> OPERANDI_PERF_NAME=<label> cargo test
//! --release -p operandi-app --features usd perf_big_scene -- --ignored
//! --nocapture` (one file per run, so peak memory is that file's).
//! `OPERANDI_PERF_PHASE_SECS` (default 20) is each phase's budget;
//! `OPERANDI_PERF_ONLY=orbit` repeats only the orbit, for a profiler;
//! `OPERANDI_PERF_NO_NORMALS=1` imports an OBJ with Import Normals off.
//!
//! Every run starts with a `PERF machine` line (system, card, driver,
//! backend) and prints `PERF <name>/memory` lines: this process's memory
//! now and at its peak (commit on Windows, footprint on macOS, resident
//! on Linux; graphics/process_memory.rs) and the card's use and budget.
use crate::graphics::process_memory;
use crate::*;
use std::time::Instant;

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}

/// What this process holds now in MB: commit on Windows, physical
/// footprint on macOS (compressed memory included), resident on Linux
/// (graphics/process_memory.rs).
fn footprint_mb() -> f64 {
    process_memory::read().now as f64 / process_memory::MB
}

/// Resident memory of this process in MB (working set on Windows).
fn rss_mb() -> f64 {
    process_memory::read().resident as f64 / process_memory::MB
}

/// The machine a result comes from, printed once before every run: the
/// same scene gives different numbers on another card, driver or system.
fn machine_line(info: &egui_wgpu::wgpu::AdapterInfo) -> String {
    let total = crate::free_memory::total_bytes();
    format!(
        "PERF machine os={} cpus={} ram_mb={:.0} memory_figure={} {}",
        std::env::consts::OS,
        std::thread::available_parallelism().map_or(0, std::num::NonZero::get),
        total as f64 / process_memory::MB,
        process_memory::NOW_NAME,
        process_memory::card_description(info)
    )
}

/// This process's memory now and at its peak, and the card's use and
/// budget where the driver says (`card_mb=?` where it doesn't).
fn memory_line(name: &str, at: &str, state: &egui_wgpu::RenderState) -> String {
    let r = process_memory::read();
    let card = crate::gpu_memory::sample(state).map_or_else(
        || "card_used_mb=? card_budget_mb=?".to_string(),
        |s| {
            format!(
                "card_used_mb={:.0} card_budget_mb={:.0}",
                s.used as f64 / process_memory::MB,
                s.budget as f64 / process_memory::MB
            )
        },
    );
    format!(
        "PERF {name}/memory at={at} {}_mb={:.0} peak_mb={:.0} resident_mb={:.0} {card}",
        process_memory::NOW_NAME,
        r.now as f64 / process_memory::MB,
        r.peak as f64 / process_memory::MB,
        r.resident as f64 / process_memory::MB,
    )
}

fn report(name: &str, times: &mut [f64]) {
    if times.is_empty() {
        println!("PERF {name} frames=0");
        return;
    }
    times.sort_by(f64::total_cmp);
    let n = times.len();
    let avg = times.iter().sum::<f64>() / n as f64;
    let p95 = times[((n as f64 * 0.95).ceil() as usize).clamp(1, n) - 1];
    println!(
        "PERF {name} avg_ms={avg:.1} p95_ms={p95:.1} max_ms={:.1} fps={:.1} frames={n}",
        times[n - 1],
        1000. / avg.max(1e-3)
    );
}

struct Bench {
    ctx: Context,
    device: egui_wgpu::wgpu::Device,
    size: Vec2,
    budget: f64,
}

impl Bench {
    fn frame(&self, a: &mut Operandi, events: Vec<Event>) -> f64 {
        let t = Instant::now();
        std::hint::black_box(crate::tests::draw(a, &self.ctx, self.size, events));
        let _ = self
            .device
            .poll(egui_wgpu::wgpu::PollType::wait_indefinitely());
        ms(t)
    }
    /// Up to `frames` frames of `step`, stopping once the phase budget is spent.
    fn run(
        &self,
        a: &mut Operandi,
        frames: usize,
        mut step: impl FnMut(&mut Operandi, usize) -> Vec<Event>,
    ) -> Vec<f64> {
        let t = Instant::now();
        let mut out = Vec::new();
        for k in 0..frames {
            let ev = step(a, k);
            out.push(self.frame(a, ev));
            if t.elapsed().as_secs_f64() > self.budget && out.len() >= 3 {
                break;
            }
        }
        out
    }
}

fn import(a: &mut Operandi, path: &std::path::Path) {
    if operandi_core::interchange::is_usd(path) {
        let values =
            form::Dialog::with_defaults(usd_import_dialog::TITLE, usd_import_dialog::rows()).values;
        a.import_interchange_with(
            path.to_path_buf(),
            &usd_import_dialog::options(&values, None),
        );
    } else if operandi_core::interchange::is_importable(path) {
        // At once, not behind the progress window (background_import.rs):
        // the probe times the import itself.
        a.import_interchange(path.to_path_buf());
    } else {
        a.open(path.to_path_buf());
    }
}

/// OPERANDI_PERF_RESHOW: hide the largest mesh, then show it again, each
/// frame timed, with the build counter (a re-show that still holds its
/// geometry on the card builds nothing).
fn hide_then_show_largest(b: &Bench, a: &mut Operandi, name: &str) {
    let Some(largest) = a
        .editor
        .scene
        .items
        .iter()
        .filter(|i| i.visible)
        .max_by_key(|i| i.mesh.faces.len())
        .map(|i| i.id)
    else {
        return;
    };
    let set = |a: &mut Operandi, visible: bool| {
        for item in &mut a.editor.scene.items {
            if item.id == largest {
                item.visible = visible;
            }
        }
    };
    let builds = a.resident_cache.builds();
    set(a, false);
    let hide = b.frame(a, vec![]);
    let after_hide = b.frame(a, vec![]);
    println!(
        "PERF {name}/reshow hide_ms {hide:.0} next_ms {after_hide:.0} parked={} footprint_mb={:.0}",
        a.resident_cache.any_parked(),
        footprint_mb()
    );
    set(a, true);
    let show = b.frame(a, vec![]);
    let after_show = b.frame(a, vec![]);
    println!(
        "PERF {name}/reshow show_ms {show:.0} next_ms {after_show:.0} builds +{} stand_ins={}",
        a.resident_cache.builds() - builds,
        a.gpu_memory.stand_ins.len()
    );
}

/// Orbit frames split by whether the frame built geometry, with the
/// stand-in count and build counter at the start and end.
fn orbit_split(b: &Bench, a: &mut Operandi, label: &str, frames: usize) {
    let (boxes0, builds0) = (a.gpu_memory.stand_ins.len(), a.resident_cache.builds());
    let t = Instant::now();
    let (mut with, mut without) = (Vec::new(), Vec::new());
    for _ in 0..frames {
        a.camera.yaw += std::f64::consts::TAU / 120.;
        let before = a.resident_cache.builds();
        let ms = b.frame(a, vec![]);
        if a.resident_cache.builds() > before {
            with.push(ms);
        } else {
            without.push(ms);
        }
        if t.elapsed().as_secs_f64() > b.budget && with.len() + without.len() >= 3 {
            break;
        }
    }
    let stats = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        if v.is_empty() {
            return "n=0".to_string();
        }
        let n = v.len();
        format!(
            "n={n} min={:.1} median={:.1} p95={:.1} max={:.1}",
            v[0],
            v[n / 2],
            v[((n as f64 * 0.95).ceil() as usize).clamp(1, n) - 1],
            v[n - 1]
        )
    };
    let mut all: Vec<f64> = with.iter().chain(&without).copied().collect();
    report(label, &mut all);
    println!(
        "PERF {label}/split stand_ins {boxes0}->{} builds {builds0}->{} with_build[{}] without_build[{}]",
        a.gpu_memory.stand_ins.len(),
        a.resident_cache.builds(),
        stats(&mut with),
        stats(&mut without)
    );
}

/// The app's first frames after an import: items build for a time budget
/// a frame and the rest wait as boxes (gpu_memory.rs `Fill`), so each
/// frame's time, the boxes left and the share filled show where the wait
/// before the first picture goes.
fn fill_in_as_the_app_does(b: &Bench, a: &mut Operandi, name: &str) {
    a.gpu_memory.fill.time = Some(crate::gpu_memory::FILL_TIME);
    let t = Instant::now();
    let mut frames = 0;
    loop {
        let builds = a.resident_cache.builds();
        let ms = b.frame(a, vec![]);
        frames += 1;
        println!(
            "PERF {name}/fill frame={frames} ms={ms:.0} at_s={:.1} built={} waiting={} filled={:?}",
            t.elapsed().as_secs_f64(),
            a.resident_cache.builds() - builds,
            a.gpu_memory.fill.waiting,
            a.gpu_memory.fill.filled()
        );
        if a.gpu_memory.fill.waiting == 0 || t.elapsed().as_secs() > 600 {
            break;
        }
    }
    println!(
        "PERF {name}/fill_done seconds={:.1} frames={frames}",
        t.elapsed().as_secs_f64()
    );
    a.gpu_memory.fill.time = None;
}

/// Instancing statistics for fix 2b: meshes shared between items, by the
/// address of the open mesh they show (instances and copies sharing a mesh
/// share one allocation; content stamps differ per item, so they can't
/// tell).
fn instancing_stats(a: &Operandi, name: &str) {
    use std::collections::HashMap;
    let scene = &a.editor.scene;
    // stamp -> (items using it, polygons, smooth)
    let mut groups: HashMap<u64, (usize, usize, bool)> = HashMap::new();
    let (mut mesh_items, mut item_polygons, mut mirrored) = (0usize, 0usize, 0usize);
    for i in &scene.items {
        let polygons = i.mesh.faces.len();
        if polygons == 0 {
            continue;
        }
        mesh_items += 1;
        item_polygons += polygons;
        if scene.world_matrix(i.id).is_ok_and(|m| m.determinant() < 0.) {
            mirrored += 1;
        }
        let smooth = !i.mesh.attributes.representations.is_empty() || i.subdivision.is_some();
        let key = std::ptr::from_ref::<operandi_core::Mesh>(&*i.mesh) as usize as u64;
        let g = groups.entry(key).or_insert((0, polygons, false));
        g.0 += 1;
        g.2 |= smooth;
    }
    let unique_polygons: usize = groups.values().map(|g| g.1).sum();
    let smooth_unique = groups.values().filter(|g| g.2).count();
    let smooth_items: usize = groups.values().filter(|g| g.2).map(|g| g.0).sum();
    let mut largest: Vec<(usize, usize)> = groups.values().map(|g| (g.0, g.1)).collect();
    largest.sort_unstable_by(|x, y| y.cmp(x));
    largest.truncate(10);
    println!(
        "PERF {name}/instancing mesh_items={mesh_items} unique_meshes={} polygons_over_items={item_polygons} polygons_over_unique={unique_polygons} mirrored_items={mirrored} smooth_unique_meshes={smooth_unique} items_using_smooth={smooth_items}",
        groups.len()
    );
    println!("PERF {name}/instancing largest_groups (instances, polygons)={largest:?}");
    // Meshes and their polygons by size: what builds on one thread
    // (under `PARALLEL_BUILD`) and what on every core.
    let mut buckets = [(0usize, 0usize); 6];
    for i in &a.editor.scene.items {
        let n = i.mesh.faces.len();
        let b = [1_000, 16_384, 100_000, 1_000_000, 4_000_000]
            .iter()
            .position(|&limit| n < limit)
            .unwrap_or(5);
        buckets[b].0 += 1;
        buckets[b].1 += n;
    }
    println!(
        "PERF {name}/sizes (meshes, polygons) <1k {:?} <16k {:?} <100k {:?} <1M {:?} <4M {:?} 4M+ {:?}",
        buckets[0], buckets[1], buckets[2], buckets[3], buckets[4], buckets[5]
    );
}

/// OPERANDI_PERF_WIRES: what the wire over the fills costs a turning view
/// of this scene, and how much of it the card is sent. Three full turns:
/// as the scene is shown, with Fade Wireframe on Small Polygons off, and
/// with no wire; each with the wire strokes sent a frame (all, those of
/// meshes whose wire the view cut down first, and of those the
/// never-fading ones sent alone) and the draw calls. A
/// user's 47M-triangle scene of over a thousand meshes turned at 13
/// frames a second with its wire on and the fade ticked (2026-12-23).
fn wire_cost(b: &Bench, a: &mut Operandi, name: &str) {
    use crate::graphics::draw_calls;
    let turn = |a: &mut Operandi, what: &str| {
        // The switch's own frame is not the turn's.
        b.frame(a, vec![]);
        let (sent, calls) = (draw_calls::wire_sent(), draw_calls::total());
        let mut frames = Vec::new();
        for _ in 0..120 {
            a.camera.yaw += std::f64::consts::TAU / 120.;
            frames.push(b.frame(a, vec![]));
        }
        frames.sort_by(f64::total_cmp);
        let n = frames.len() as u64;
        let now = draw_calls::wire_sent();
        println!(
            "PERF {name}/wire_{what} median_ms={:.1} p95_ms={:.1} max_ms={:.1} strokes_sent={} of_cut_wires={} never_fading_alone={} draws={}",
            frames[frames.len() / 2],
            frames[frames.len() * 95 / 100],
            frames[frames.len() - 1],
            (now[0] - sent[0]) / n,
            (now[1] - sent[1]) / n,
            (now[2] - sent[2]) / n,
            (draw_calls::total() - calls) / n,
        );
    };
    turn(a, "as_shown");
    let fade = a.viewport_preferences.fade_small_wire;
    a.viewport_preferences.fade_small_wire = false;
    turn(a, "no_fade");
    a.viewport_preferences.fade_small_wire = fade;
    let shown = a.display.settings;
    a.display.settings.active.overlay = crate::view_display::Overlay::None;
    a.display.settings.inactive.overlay = crate::view_display::Overlay::None;
    // Item mode's wire is this switch, whatever the overlay (VS-6).
    a.display.settings.drawing.item_mode_wireframe = false;
    turn(a, "no_wire");
    a.display.settings = shown;
    // OPERANDI_PERF_ZOOM=<factor>: the scene as shown again from that many
    // times nearer (below 1: further), where the fade leaves less or more.
    if let Some(zoom) = std::env::var("OPERANDI_PERF_ZOOM")
        .ok()
        .and_then(|z| z.parse::<f64>().ok())
    {
        let distance = a.camera.distance;
        a.camera.distance = distance / zoom;
        turn(a, &format!("as_shown_zoomed_{zoom}"));
        a.camera.distance = distance;
    }
    b.frame(a, vec![]);
}

/// OPERANDI_PERF_SURFACE: where a turning view's time goes with no wire over
/// the fills. A user's 47M-triangle scene of 1,856 meshes turned at
/// 35 ms a frame with no wire, where another program took 19 ms
/// (2026-12-24). Full turns, each changing one thing from the first:
/// no wire; no smoothing (one sample a pixel); half the view each way;
/// the flat unlit style; no outline of the selection and no grid; and no
/// meshes at all (what the rest of the window costs). Each with the time
/// the frame took to hand to the card (`cpu_ms`) beside the whole.
fn fill_cost(b: &Bench, a: &mut Operandi, name: &str) {
    use crate::graphics::draw_calls;
    let turn = |b: &Bench, a: &mut Operandi, what: &str| {
        b.frame(a, vec![]);
        b.frame(a, vec![]);
        let calls = draw_calls::total();
        let (mut whole, mut cpu) = (Vec::new(), Vec::new());
        for _ in 0..120 {
            a.camera.yaw += std::f64::consts::TAU / 120.;
            let t = Instant::now();
            std::hint::black_box(crate::tests::draw(a, &b.ctx, b.size, vec![]));
            cpu.push(ms(t));
            let _ = b
                .device
                .poll(egui_wgpu::wgpu::PollType::wait_indefinitely());
            whole.push(ms(t));
        }
        whole.sort_by(f64::total_cmp);
        cpu.sort_by(f64::total_cmp);
        println!(
            "PERF {name}/fill_{what} median_ms={:.1} p95_ms={:.1} cpu_ms={:.1} draws={} view={}x{}",
            whole[60],
            whole[114],
            cpu[60],
            (draw_calls::total() - calls) / 120,
            b.size.x,
            b.size.y,
        );
    };
    let shown = a.display.settings;
    a.display.settings.active.overlay = crate::view_display::Overlay::None;
    a.display.settings.inactive.overlay = crate::view_display::Overlay::None;
    a.display.settings.drawing.item_mode_wireframe = false;
    let no_wire = a.display.settings;
    println!(
        "PERF {name}/fill_styles active={:?} inactive={:?}",
        no_wire.active.style, no_wire.inactive.style
    );
    turn(b, a, "no_wire");
    if let Some(gpu) = a.viewport_gpu.as_mut() {
        let samples = gpu.set_system_samples(1);
        turn(b, a, &format!("one_sample_was_{samples}"));
        if let Some(gpu) = a.viewport_gpu.as_mut() {
            gpu.set_system_samples(samples);
        }
    }
    let half = Bench {
        ctx: b.ctx.clone(),
        device: b.device.clone(),
        size: b.size * 0.5,
        budget: b.budget,
    };
    turn(&half, a, "half_view");
    a.display.settings.active.style = crate::view_display::Style::Solid;
    a.display.settings.inactive.style = crate::view_display::Style::Solid;
    turn(b, a, "flat_style");
    a.display.settings = no_wire;
    a.display.settings.drawing.selected_outline = false;
    a.display.settings.drawing.grid = false;
    turn(b, a, "no_outline_no_grid");
    a.display.settings = no_wire;
    a.display.settings.drawing.meshes = false;
    turn(b, a, "no_meshes");
    a.display.settings = shown;
    b.frame(a, vec![]);
}

#[test]
#[ignore = "opt-in big-scene measurement (OPERANDI_PERF_FILE)"]
fn perf_big_scene() {
    let Some(path) = std::env::var_os("OPERANDI_PERF_FILE").map(PathBuf::from) else {
        println!("OPERANDI_PERF_FILE not set");
        return;
    };
    let name = std::env::var("OPERANDI_PERF_NAME").unwrap_or_else(|_| "scene".into());
    let only = std::env::var("OPERANDI_PERF_ONLY").unwrap_or_default();
    // OPERANDI_PERF_FULL_FILL: fills hand their pixels everything, as
    // before the lean outputs (gpu.rs `fill_entry`), for a before.
    crate::gpu::FULL_FILL_TRIAL.set(std::env::var_os("OPERANDI_PERF_FULL_FILL").is_some());
    // OPERANDI_PERF_FULL_CORNERS: plain meshes keep full corners, as a
    // mesh with UVs has them, to time the full fill on any scene.
    crate::graphics::fill_slim::set_full_only(
        std::env::var_os("OPERANDI_PERF_FULL_CORNERS").is_some(),
    );
    let state = crate::performance_tests::headless_gpu().expect("graphics device");
    let ctx = Context::default();
    theme::install(&ctx);
    ctx.data_mut(|d| d.insert_temp(Id::new("simulation-scale"), 2f32));
    let b = Bench {
        ctx,
        device: state.device.clone(),
        size: vec2(1440., 900.),
        budget: std::env::var("OPERANDI_PERF_PHASE_SECS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(20.),
    };
    println!("{}", machine_line(&state.adapter.get_info()));
    let card = state.clone();
    let mut a = Operandi::empty();
    // The memory watch as the app runs it: tests have no waits, and
    // without them a mesh boxed on a passing reading comes back and goes
    // again at once, which the app doesn't do.
    a.gpu_memory.with_the_apps_waits();
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    a.camera.view = crate::camera::View::Perspective;
    b.frame(&mut a, vec![]);
    println!("PERF {name}/rss_before_mb {:.0}", rss_mb());
    // OPERANDI_PERF_STATIC: an OBJ imports as Static Mesh items, kept
    // packed (static_mesh.rs, HS-11).
    if std::env::var_os("OPERANDI_PERF_STATIC").is_some() {
        operandi_core::interchange::set_io_options(operandi_core::interchange::IoOptions {
            obj_static_mesh: true,
            ..operandi_core::interchange::io_options()
        });
    }
    // OPERANDI_PERF_NO_NORMALS: an OBJ's `vn` normals are skipped (Import
    // Normals off).
    if std::env::var_os("OPERANDI_PERF_NO_NORMALS").is_some() {
        operandi_core::interchange::set_io_options(operandi_core::interchange::IoOptions {
            obj_import_normals: false,
            ..operandi_core::interchange::io_options()
        });
    }

    let t = Instant::now();
    import(&mut a, &path);
    let opened = ms(t);
    println!("PERF {name}/import_ms {opened:.0} status={:?}", a.status);
    if let Some(m) = &a.import_message {
        println!(
            "PERF {name}/import_message {:?}",
            m.chars().take(600).collect::<String>()
        );
    }
    println!("PERF {name}/rss_after_import_mb {:.0}", rss_mb());
    println!("{}", memory_line(&name, "import", &card));
    // OPERANDI_PERF_NO_SUBD: every polygon drawn plain (no subdivision).
    if std::env::var_os("OPERANDI_PERF_NO_SUBD").is_some() {
        let mut cleared = 0;
        for item in &mut a.editor.scene.items {
            if !item.mesh.attributes.representations.is_empty() {
                item.mesh.attributes.representations.clear();
                cleared += 1;
            }
            item.subdivision = None;
        }
        println!("PERF {name}/no_subd cleared_meshes={cleared}");
    }
    // OPERANDI_PERF_STATS_ONLY: the instancing statistics, then stop.
    if std::env::var_os("OPERANDI_PERF_STATS_ONLY").is_some() {
        instancing_stats(&a, &name);
        return;
    }
    if std::env::var_os("OPERANDI_PERF_PLAN_ONLY").is_some() {
        a.watch_gpu_memory();
        let planned: u64 = a
            .item_triangles()
            .iter()
            .filter(|(id, _, _)| !a.gpu_memory.stand_ins.contains(id))
            .map(|&(_, t, _)| t)
            .sum();
        println!(
            "PERF {name}/plan stand_ins={} last={:?} triangles_kept={planned} free={}",
            a.gpu_memory.stand_ins.len(),
            a.gpu_memory.last,
            crate::free_memory::free_bytes()
        );
        return;
    }
    // OPERANDI_PERF_SELECT_ALL=polygon (or item): every mesh selected, in
    // that selection mode, as after a load that selects what it brought
    // in. Use with OPERANDI_PERF_SKIP_COMMAND, which keeps the mode.
    if let Ok(mode) = std::env::var("OPERANDI_PERF_SELECT_ALL") {
        let meshes: Vec<u64> = a
            .editor
            .scene
            .items
            .iter()
            .filter(|i| i.is_mesh())
            .map(|i| i.id)
            .collect();
        let scene = &mut a.editor.scene;
        scene.select_item(meshes.first().copied());
        scene.selection.also = meshes.iter().skip(1).copied().collect();
        scene.selection.mode = if mode == "polygon" {
            Mode::Polygon
        } else {
            Mode::Item
        };
        println!(
            "PERF {name}/select_all {} meshes, {mode} mode",
            meshes.len()
        );
    }
    // OPERANDI_PERF_PICK_LARGEST=polygon (or all): the largest mesh alone
    // selected in Polygons mode, as when a user goes to edit the biggest
    // part; `all` selects every polygon of it too.
    if let Ok(what) = std::env::var("OPERANDI_PERF_PICK_LARGEST") {
        let largest = a
            .editor
            .scene
            .items
            .iter()
            .max_by_key(|i| i.mesh.faces.len())
            .map(|i| (i.id, i.mesh.faces.len()));
        if let Some((id, polygons)) = largest {
            let scene = &mut a.editor.scene;
            scene.select_item(Some(id));
            scene.selection.mode = Mode::Polygon;
            if what == "all" {
                scene.selection.faces = (0..polygons as u32).collect();
            }
            println!(
                "PERF {name}/pick_largest polygons={polygons} selected={}",
                scene.selection.faces.len()
            );
        }
    }
    // OPERANDI_PERF_HIDE: every mesh hidden but the smallest, as when a
    // user hides all but one part to look at it.
    if std::env::var_os("OPERANDI_PERF_HIDE").is_some() {
        let smallest = a
            .editor
            .scene
            .items
            .iter()
            .filter(|i| !i.mesh.faces.is_empty())
            .min_by_key(|i| i.mesh.faces.len())
            .map(|i| i.id);
        for item in &mut a.editor.scene.items {
            item.visible = Some(item.id) == smallest || item.mesh.faces.is_empty();
        }
        println!("PERF {name}/hide all but {smallest:?}");
    }
    // OPERANDI_PERF_FILL: fill in over frames as the app does (a time
    // budget a frame, the rest as boxes), each frame's time printed.
    if std::env::var_os("OPERANDI_PERF_FILL").is_some() {
        fill_in_as_the_app_does(&b, &mut a, &name);
    }
    let first = b.frame(&mut a, vec![]);
    println!("PERF {name}/first_frame_ms {first:.0}");
    let second = b.frame(&mut a, vec![]);
    println!("PERF {name}/second_frame_ms {second:.0}");
    println!("PERF {name}/rss_after_first_frame_mb {:.0}", rss_mb());
    println!("{}", memory_line(&name, "first_frame", &card));
    println!("PERF {name}/memory_readout {}", a.memory_readout().line());
    let items = &a.editor.scene.items;
    println!(
        "PERF {name}/after_first_frame footprint_mb={:.0} static_items={} packed={}",
        footprint_mb(),
        items.iter().filter(|i| i.is_static_mesh()).count(),
        items.iter().filter(|i| i.mesh.is_packed()).count(),
    );
    println!(
        "PERF {name}/memory_watch stand_ins={} last={:?}",
        a.gpu_memory.stand_ins.len(),
        a.gpu_memory.last
    );
    // Where the card's memory went, by list (items boxed again since
    // count too: this is what was sent, not what is held).
    if let Some(gpu) = &a.viewport_gpu {
        for (list, bytes) in gpu.sent_lists() {
            println!("PERF {name}/sent {list} bytes={bytes}");
        }
    }
    let kinds = ["indexed", "left plain", "never tried"];
    for (kind, [fills, corners, distinct]) in
        kinds.iter().zip(crate::graphics::fill_index::tally::read())
    {
        println!("PERF {name}/fills {kind} fills={fills} corners={corners} distinct={distinct}");
    }
    let (polygons, points) = a.editor.scene.items.iter().fold((0, 0), |(f, p), i| {
        (f + i.mesh.faces.len(), p + i.mesh.points().len())
    });
    println!("PERF {name}/scene polygons={polygons} points={points}");
    for (list, used, reserved) in a.resident_cache.cache_bytes() {
        println!("PERF {name}/cache {list} used={used} reserved={reserved}");
    }
    // What the memory watch measures per triangle held on the card (the
    // prior it starts from is PRIOR_PER_TRIANGLE).
    let held: u64 = a
        .item_triangles()
        .iter()
        .filter(|&&(id, _, built)| built && !a.gpu_memory.stand_ins.contains(&id))
        .map(|&(_, t, _)| t)
        .sum();
    println!(
        "PERF {name}/after_first_frame builds={} held_triangles={held} stand_ins={}",
        a.resident_cache.builds(),
        a.gpu_memory.stand_ins.len()
    );
    if let Some(s) = a.gpu_memory.last {
        println!(
            "PERF {name}/per_held_triangle bytes={:.0} used={} held_triangles={held} budget={}",
            s.used as f64 / held.max(1) as f64,
            s.used,
            s.budget
        );
    }
    instancing_stats(&a, &name);

    let scene = &a.editor.scene;
    let by_id: std::collections::HashMap<u64, usize> = scene
        .items
        .iter()
        .map(|i| (i.id, i.mesh.faces.len()))
        .collect();
    let (mut meshes, mut instances, mut own, mut drawn) = (0usize, 0usize, 0usize, 0usize);
    for i in &scene.items {
        let f = i.mesh.faces.len();
        own += f;
        if let Some(src) = i.instance_of {
            instances += 1;
            drawn += by_id.get(&src).copied().unwrap_or(0);
        } else if f > 0 {
            meshes += 1;
            drawn += f;
        }
    }
    println!(
        "PERF {name}/info items={} meshes={meshes} instances={instances} polygons_stored={own} polygons_drawn={drawn}",
        scene.items.len()
    );

    let smooth_items = a
        .editor
        .scene
        .items
        .iter()
        .filter(|i| !i.mesh.attributes.representations.is_empty())
        .count();
    let drawn: u64 = a.item_triangles().iter().map(|&(_, t, _)| t).sum();
    println!(
        "PERF {name}/drawn smooth_items={smooth_items} triangles_drawn={drawn} subd_cpu_full_builds={}",
        a.subdivision_cache.full_builds()
    );
    // OPERANDI_PERF_PICK: the picking surface a pointer hover builds, on a
    // settled scene (a few frames first), its time and memory.
    if std::env::var_os("OPERANDI_PERF_PICK").is_some() {
        for _ in 0..3 {
            b.frame(&mut a, vec![]);
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
        let before = footprint_mb();
        let builds = a.surface_cache.builds();
        let t = Instant::now();
        let surface = a.pick_surface();
        let took = ms(t);
        std::thread::sleep(std::time::Duration::from_secs(2));
        let after = footprint_mb();
        println!(
            "PERF {name}/pick_surface_build_ms {took:.0} builds {builds}->{} footprint_mb {before:.0}->{after:.0} delta_mb={:.0}",
            a.surface_cache.builds(),
            after - before
        );
        let c = a.viewport_rect.center();
        let t = Instant::now();
        let hover = b.frame(&mut a, vec![Event::PointerMoved(c)]);
        println!(
            "PERF {name}/hover_after_surface_ms {hover:.0} (total {:.0}) builds={} footprint_mb={:.0}",
            ms(t),
            a.surface_cache.builds(),
            footprint_mb()
        );
        drop(surface);
        return;
    }
    // The first command after an import builds edit identities for every
    // mesh (a cost of its own, timed here); OPERANDI_PERF_SKIP_COMMAND
    // leaves it out to see the viewport alone (an import is in Item mode).
    if std::env::var_os("OPERANDI_PERF_SKIP_COMMAND").is_none() {
        let t = Instant::now();
        a.run(Command::Mode(Mode::Item));
        println!("PERF {name}/first_command_ms {:.0}", ms(t));
        println!("PERF {name}/rss_after_first_command_mb {:.0}", rss_mb());
    }
    a.frame(false);
    b.frame(&mut a, vec![]);
    let orbit_frames = if only == "orbit" { 100_000 } else { 120 };
    orbit_split(&b, &mut a, &format!("{name}/orbit_item_mode"), orbit_frames);
    // OPERANDI_PERF_ZOOM=<factor>: orbit again zoomed in that many times
    // (a close look at part of the model).
    if let Some(zoom) = std::env::var("OPERANDI_PERF_ZOOM")
        .ok()
        .and_then(|z| z.parse::<f64>().ok())
    {
        let distance = a.camera.distance;
        a.camera.distance = distance / zoom;
        orbit_split(&b, &mut a, &format!("{name}/orbit_zoomed_{zoom}"), 120);
        a.camera.distance = distance;
    }
    if std::env::var_os("OPERANDI_PERF_WIRES").is_some() {
        wire_cost(&b, &mut a, &name);
    }
    if std::env::var_os("OPERANDI_PERF_SURFACE").is_some() {
        fill_cost(&b, &mut a, &name);
    }
    println!("PERF {name}/rss_after_orbit_mb {:.0}", rss_mb());
    println!("{}", memory_line(&name, "orbit", &card));
    // OPERANDI_PERF_SETTLE: let the memory watch give stand-ins back until
    // their count holds still (5 s, at most 3 minutes), then orbit again.
    if std::env::var_os("OPERANDI_PERF_SETTLE").is_some() {
        let t = Instant::now();
        let start = a.gpu_memory.stand_ins.len();
        let mut last = (start, Instant::now());
        let mut frames = 0;
        while t.elapsed().as_secs() < 180 && last.1.elapsed().as_secs() < 5 {
            b.frame(&mut a, vec![]);
            frames += 1;
            let n = a.gpu_memory.stand_ins.len();
            if n != last.0 {
                last = (n, Instant::now());
            }
        }
        println!(
            "PERF {name}/settle seconds={:.1} frames={frames} stand_ins {start}->{} came_back={} builds={} footprint_mb={:.0}",
            t.elapsed().as_secs_f64(),
            a.gpu_memory.stand_ins.len(),
            start as i64 - a.gpu_memory.stand_ins.len() as i64,
            a.resident_cache.builds(),
            footprint_mb()
        );
        orbit_split(&b, &mut a, &format!("{name}/orbit_after_settle"), 120);
    }
    if std::env::var_os("OPERANDI_PERF_RESHOW").is_some() {
        hide_then_show_largest(&b, &mut a, &name);
    }
    if only == "orbit" {
        return;
    }

    // Click the middle of the view: press, release, then the frame that
    // shows the highlight.
    let c = a.viewport_rect.center();
    let hover = b.frame(&mut a, vec![Event::PointerMoved(c)]);
    println!("PERF {name}/first_hover_ms {hover:.0}");
    // The first hover builds the picking surface: its memory shows here.
    println!("PERF {name}/rss_after_first_hover_mb {:.0}", rss_mb());
    let t = Instant::now();
    b.frame(
        &mut a,
        vec![crate::tests::pointer(c, true, Modifiers::NONE)],
    );
    b.frame(
        &mut a,
        vec![crate::tests::pointer(c, false, Modifiers::NONE)],
    );
    b.frame(&mut a, vec![]);
    println!(
        "PERF {name}/click_select_ms {:.0} selected={:?}",
        ms(t),
        a.editor.scene.selection.item
    );
    let t = Instant::now();
    b.frame(
        &mut a,
        vec![crate::tests::pointer(
            c + vec2(30., 20.),
            true,
            Modifiers::NONE,
        )],
    );
    b.frame(
        &mut a,
        vec![crate::tests::pointer(
            c + vec2(30., 20.),
            false,
            Modifiers::NONE,
        )],
    );
    b.frame(&mut a, vec![]);
    println!("PERF {name}/second_click_select_ms {:.0}", ms(t));

    // Make sure one mesh item is selected, then Move it.
    if a.editor.scene.selection.item.is_none() {
        let id = a
            .editor
            .scene
            .items
            .iter()
            .find(|i| !i.mesh.faces.is_empty())
            .map(|i| i.id);
        let t = Instant::now();
        a.editor.scene.select_item(id);
        b.frame(&mut a, vec![]);
        println!("PERF {name}/select_one_ms {:.0}", ms(t));
    }
    let t = Instant::now();
    a.activate(Tool::Move);
    b.frame(&mut a, vec![]);
    println!("PERF {name}/activate_move_ms {:.0}", ms(t));
    let r = a.viewport_rect;
    let start = (0..120)
        .flat_map(|y| (0..180).map(move |x| (x, y)))
        .map(|(x, y)| r.left_top() + vec2(x as f32 * 8. + 10., y as f32 * 8. + 10.))
        .find(|&p| a.handle_hit(p, r).is_some())
        .unwrap_or(r.center() + vec2(-r.width() * 0.4, r.height() * 0.4));
    let t = Instant::now();
    b.frame(
        &mut a,
        vec![
            Event::PointerMoved(start),
            crate::tests::pointer(start, true, Modifiers::NONE),
        ],
    );
    println!("PERF {name}/drag_press_ms {:.0}", ms(t));
    let mut end = start;
    let mut times = b.run(&mut a, 60, |_, k| {
        let s = (k % 40) as f32;
        end = start + vec2(s * 0.7, s * -0.5);
        vec![Event::PointerMoved(end)]
    });
    report(&format!("{name}/drag_1_item"), &mut times);
    let t = Instant::now();
    b.frame(
        &mut a,
        vec![crate::tests::pointer(end, false, Modifiers::NONE)],
    );
    println!("PERF {name}/drag_release_ms {:.0}", ms(t));
    let t = Instant::now();
    a.run(Command::Undo);
    b.frame(&mut a, vec![]);
    println!("PERF {name}/undo_ms {:.0}", ms(t));
    a.run(Command::Drop);
    b.frame(&mut a, vec![]);

    // Polygon mode switch, the cost earlier snapshots found largest.
    let t = Instant::now();
    a.run(Command::Mode(Mode::Polygon));
    b.frame(&mut a, vec![]);
    println!("PERF {name}/mode_switch_polygon_ms {:.0}", ms(t));
    let t = Instant::now();
    a.run(Command::Mode(Mode::Item));
    b.frame(&mut a, vec![]);
    println!("PERF {name}/mode_switch_item_ms {:.0}", ms(t));
    println!("PERF {name}/rss_end_mb {:.0}", rss_mb());
    println!("{}", memory_line(&name, "end", &card));
}
