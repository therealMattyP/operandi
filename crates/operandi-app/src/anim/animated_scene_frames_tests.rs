//! Scrubbing and playing an animated scene shaped like an imported USD
//! shot (heavy-mesh-speed, 2026-11-24): 191 meshes under one moving group
//! locator, and a keyed camera. Only transforms change from frame to
//! frame, so a frame should cost what drawing costs, not a rebuild of
//! every mesh. Synthetic: no imported file is read.
//! `cargo test --release -p operandi-app animated_scene_frames -- --ignored --nocapture`
use crate::perf_drags_tests::{Bench, report};
use crate::*;
use operandi_core::item_list::AddItemKind;

/// A `side` × `side` quad grid in XZ, `size` wide, centred on `at`.
fn grid(side: u32, size: f64, at: DVec3) -> operandi_core::Mesh {
    let row = side + 1;
    let step = size / f64::from(side);
    let mut mesh = operandi_core::Mesh {
        vertices: (0..row * row)
            .map(|i| {
                at + DVec3::new(
                    f64::from(i % row) * step - size / 2.,
                    0.,
                    f64::from(i / row) * step - size / 2.,
                )
            })
            .collect(),
        ..Default::default()
    };
    *mesh.faces = (0..side * side)
        .map(|k| {
            let (x, y) = (k % side, k / side);
            operandi_core::Face {
                vertices: vec![
                    y * row + x,
                    (y + 1) * row + x,
                    (y + 1) * row + x + 1,
                    y * row + x + 1,
                ],
                uv: None,
                material: Default::default(),
                smooth: true,
                part: None,
                material_label: None,
            }
        })
        .collect();
    mesh
}

/// The shot: a group locator keyed to travel and turn over 100 frames,
/// `meshes` meshes of `side`² polygons parented under it, and a keyed
/// camera. Returns the app with the viewport drawn once.
pub(crate) fn shot(meshes: usize, side: u32) -> (Bench, Operandi) {
    let state = crate::performance_tests::headless_gpu().expect("graphics device");
    let ctx = Context::default();
    theme::install(&ctx);
    let b = Bench {
        ctx,
        device: state.device.clone(),
        size: vec2(1440., 900.),
    };
    let mut a = Operandi::empty();
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    a.camera.view = crate::camera::View::Perspective;
    a.add_item(AddItemKind::GroupLocator);
    let ship = a.editor.scene.items.last().unwrap().id;
    for k in 0..meshes {
        a.editor.scene.new_mesh().unwrap();
        let item = a.editor.scene.items.last_mut().unwrap();
        let at = DVec3::new((k % 16) as f64 * 1.2, (k / 16) as f64 * 0.3, 0.);
        item.mesh = grid(side, 1., at).into();
        item.parent = Some(ship);
    }
    for (f, x, r) in [(0, 0., 0.), (50, 6., 20.), (100, 12., 0.)] {
        a.execute(&format!(
            "operandi.key.add channel:{ship}:pos.X frame:{f} value:{x}"
        ));
        a.execute(&format!(
            "operandi.key.add channel:{ship}:rot.Y frame:{f} value:{r}"
        ));
    }
    // Relationship links, as an import makes them: 37 meshes turn with
    // the locator's travel.
    let meshes_ids: Vec<u64> = a
        .editor
        .scene
        .items
        .iter()
        .filter(|i| i.parent == Some(ship))
        .map(|i| i.id)
        .take(37)
        .collect();
    for m in meshes_ids {
        a.execute(&format!(
            "operandi.rig.linkAdd driven:{m}:rot.Z driver:{ship}:pos.X"
        ));
    }
    a.add_item(AddItemKind::Camera);
    let camera = a.editor.scene.items.last().unwrap().id;
    for (f, z) in [(0, 20.), (100, 30.)] {
        a.execute(&format!(
            "operandi.key.add channel:{camera}:pos.Z frame:{f} value:{z}"
        ));
    }
    a.run(Command::Mode(Mode::Item));
    a.editor.scene.select_item(None);
    a.execute("operandi.time.set frame:0");
    a.frame(false);
    for _ in 0..3 {
        b.frame(&mut a, vec![]);
    }
    (b, a)
}

#[test]
#[ignore = "opt-in whole-frame timings; run in release with --nocapture"]
fn animated_scene_frames() {
    let (b, mut a) = shot(191, 64); // 191 × 4,096 = 782k polygons
    let mut still: Vec<f64> = (0..10).map(|_| b.frame(&mut a, vec![])).collect();
    report("shot191/still_frame", &mut still);
    // Scrubbing: a new time each frame.
    let before = a.rebuild_totals();
    // Each scrub step split: setting the time (keys, posing) and the frame
    // that draws it (evaluation, geometry, upload, GPU drawing).
    let mut pose = Vec::new();
    let mut scrub: Vec<f64> = (1..=20)
        .map(|f| {
            let t = std::time::Instant::now();
            a.execute(&format!("operandi.time.set frame:{}", f * 2));
            pose.push(crate::perf_drags_tests::ms(t));
            b.frame(&mut a, vec![])
        })
        .collect();
    report("shot191/scrub_set_time", &mut pose);
    println!(
        "PERF   scrub before={before:?} after={:?}",
        a.rebuild_totals()
    );
    report("shot191/scrub", &mut scrub);
    // Playback, one frame per drawn frame.
    a.execute("operandi.time.settings realTime:false");
    a.execute("operandi.time.set frame:0");
    a.execute("operandi.time.play");
    let mut play: Vec<f64> = (0..20).map(|_| b.frame(&mut a, vec![])).collect();
    report("shot191/playback", &mut play);
    println!("PERF   before stop {:?}", a.rebuild_totals());
    a.execute("operandi.time.play stop:true");
    // After it stops, the moved meshes are rebuilt at their places a few
    // at a time.
    // (The first frame after Stop still counts as moving time.)
    let mut settle = vec![b.frame(&mut a, vec![]), b.frame(&mut a, vec![])];
    while a.resident_cache.deferred() && settle.len() < 200 {
        settle.push(b.frame(&mut a, vec![]));
    }
    crate::perf_drags_tests::one("shot191/settle_frames", settle.len() as f64);
    println!("PERF   settle totals {:?}", a.rebuild_totals());
    println!("PERF   settle times {settle:?}");
    report("shot191/settling", &mut settle);
    // OPERANDI_HEAVY_SETTLE_LOOPS: scrub and settle again and again, for a
    // profiler.
    let loops: usize = std::env::var("OPERANDI_HEAVY_SETTLE_LOOPS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    for k in 0..loops {
        a.execute(&format!("operandi.time.set frame:{}", k % 90 + 3));
        for _ in 0..20 {
            b.frame(&mut a, vec![]);
        }
    }
}

/// Playback and scrubbing move items without rebuilding their GPU
/// geometry; once time stops they settle, and each is then exactly what a
/// full build at its place gives.
#[test]
fn moving_items_reuse_their_geometry_then_settle_at_their_places() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        return;
    };
    drop(state);
    // 12 × 22,500 polygons: more than one frame's settle budget, each
    // under the size from which a mesh is built in its own space and
    // never settles (gpu_scene.rs `OWN_SPACE_POLYGONS`).
    let (b, mut a) = shot(12, 150);
    let builds = a.rebuild_totals().gpu_meshes;
    a.execute("operandi.time.settings realTime:false");
    a.execute("operandi.time.play");
    for _ in 0..5 {
        b.frame(&mut a, vec![]);
    }
    for f in [10, 20, 30] {
        a.execute(&format!("operandi.time.set frame:{f}"));
        b.frame(&mut a, vec![]);
    }
    assert_eq!(
        a.rebuild_totals().gpu_meshes,
        builds,
        "no rebuilds while time moves"
    );
    a.execute("operandi.time.play stop:true");
    let mut frames = 1;
    b.frame(&mut a, vec![]);
    b.frame(&mut a, vec![]);
    while a.resident_cache.deferred() {
        b.frame(&mut a, vec![]);
        frames += 1;
        assert!(frames < 50, "settles");
    }
    assert!(frames > 1, "settled over several frames, not one");
    let shown = a
        .editor
        .shown_display()
        .unwrap_or_else(|| a.editor.scene.clone());
    for item in shown.items.iter().filter(|i| i.is_mesh()) {
        let (cached, _) = a.resident_cache.cached(item.id).expect("drawn");
        let matrix = shown.world_matrix(item.id).unwrap();
        let fresh = crate::gpu_scene::Resident::default()
            .item(item, matrix, None, None, &shown.smoothing)
            .0;
        // Nobody is editing these, so their lists went back once the card
        // held them (gpu_scene.rs `release`): what says where they were
        // built is the placement.
        if cached.released {
            assert_eq!(
                cached.built.to_cols_array(),
                matrix.to_cols_array(),
                "item {} settled at its place",
                item.id
            );
            assert_eq!(
                a.resident_cache.drawn_triangles(item),
                Some((fresh.fill.len() / 3) as u64)
            );
            continue;
        }
        // The view stores a fill nobody is editing each corner once
        // (gpu_scene.rs `indexes_fills`); `fresh` is plain triangles. What
        // they draw is the same.
        assert!(
            cached.drawn_fill() == fresh.drawn_fill(),
            "item {} settled at its place",
            item.id
        );
        // Nobody is editing them either, so the view keeps their wire one
        // record per stroke (gpu_scene.rs `LIGHT_WIRE_POLYGONS`) where
        // `fresh`, built ready to edit, has six corners: the same strokes.
        if cached.strokes.is_empty() {
            assert!(cached.edges == fresh.edges);
        } else {
            let corners = crate::gpu_scene::STROKE_CORNERS;
            assert!(cached.edges.is_empty());
            assert!(
                cached
                    .strokes
                    .iter()
                    .eq(fresh.edges.iter().step_by(corners))
            );
        }
    }
}

/// A real shot on this machine, measured where it lies (never copied):
/// `OPERANDI_SHOT_FILE=<scene.lxo> cargo test --release -p operandi-app
/// real_shot_frames -- --ignored --nocapture`. Opens it as File > Open
/// does, then times scrubbing and playback. It prints how many items'
/// world placements change between two times: an LXO opened this way came
/// in still on 2026-11-24 (its keys come with File > Import), so check
/// that line before trusting the playback numbers.
#[test]
#[ignore = "opt-in timings on a local scene file (OPERANDI_SHOT_FILE)"]
fn real_shot_frames() {
    let Some(path) = std::env::var_os("OPERANDI_SHOT_FILE").map(std::path::PathBuf::from) else {
        println!("OPERANDI_SHOT_FILE not set");
        return;
    };
    let state = crate::performance_tests::headless_gpu().expect("graphics device");
    let ctx = Context::default();
    theme::install(&ctx);
    let b = Bench {
        ctx,
        device: state.device.clone(),
        size: vec2(1440., 900.),
    };
    let mut a = Operandi::empty();
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    a.camera.view = crate::camera::View::Perspective;
    b.frame(&mut a, vec![]);
    let t = std::time::Instant::now();
    a.open(path);
    for _ in 0..6000 {
        if a.import_job.is_none() && a.import_ready.is_none() {
            break;
        }
        if let Some(ready) = a.import_ready.take() {
            a.commit_import(ready);
        }
        b.frame(&mut a, vec![]);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let s = &a.editor.scene;
    let meshes = s.items.iter().filter(|i| i.is_mesh()).count();
    let polygons: usize = s.items.iter().map(|i| i.mesh.faces.len()).sum();
    println!(
        "PERF shot/opened ms={:.0} items={} meshes={meshes} polygons={polygons} channels_keyed={} rig_pieces={} status={:?}",
        crate::perf_drags_tests::ms(t),
        s.items.len(),
        s.animation.channels.len(),
        s.animation.rig.pieces.len(),
        a.status
    );
    a.run(Command::Mode(Mode::Item));
    a.frame(false);
    let mut still: Vec<f64> = (0..10).map(|_| b.frame(&mut a, vec![])).collect();
    report("shot/still_frame", &mut still);
    let (first, last) = operandi_core::animation::current_range(&a.editor.scene);
    let rate = a.editor.scene.time.rate;
    let f0 = operandi_core::animation::frames(rate, first).round() as i64;
    let f1 = operandi_core::animation::frames(rate, last).round() as i64;
    println!("PERF shot/range frames {f0}..{f1}");
    // Does anything move? Sum of every item's world origin at two times.
    let spread = |a: &mut Operandi, f: i64| {
        a.execute(&format!("operandi.time.set frame:{f}"));
        let s = a
            .editor
            .shown_display()
            .unwrap_or_else(|| a.editor.scene.clone());
        s.items
            .iter()
            .filter_map(|i| s.world_matrix(i.id).ok())
            .map(|m| m.to_cols_array())
            .collect::<Vec<_>>()
    };
    let (p0, p1) = (spread(&mut a, f0), spread(&mut a, (f0 + f1) / 2));
    let moved = p0.iter().zip(&p1).filter(|(x, y)| x != y).count();
    println!("PERF shot/moves items_whose_world_changed={moved}");
    let mut pose = Vec::new();
    let mut scrub: Vec<f64> = (0..20)
        .map(|k| {
            let t = std::time::Instant::now();
            a.execute(&format!(
                "operandi.time.set frame:{}",
                f0 + (f1 - f0) * k / 20
            ));
            pose.push(crate::perf_drags_tests::ms(t));
            b.frame(&mut a, vec![])
        })
        .collect();
    report("shot/scrub_set_time", &mut pose);
    report("shot/scrub", &mut scrub);
    a.execute("operandi.time.settings realTime:false");
    a.execute(&format!("operandi.time.set frame:{f0}"));
    a.execute("operandi.time.play");
    let frames = std::env::var("OPERANDI_PERF_DRAG_FRAMES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(30);
    let mut play: Vec<f64> = (0..frames).map(|_| b.frame(&mut a, vec![])).collect();
    report("shot/playback", &mut play);
    println!("PERF   totals {:?}", a.rebuild_totals());
}
