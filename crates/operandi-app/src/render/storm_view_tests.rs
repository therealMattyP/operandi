//! Hydra H4 in the app: the Storm shading mode is offered only with the
//! Hydra kit's Storm renderer, turns on and off per view, gives way to a
//! shading style, and shows a stopped helper's reason with a restart. The
//! renderer is a stand-in (a shell script); the real helper's live test is
//! in operandi-cycles (`live_hydra_tests`).
use crate::Operandi;
use crate::render_kit_tests::TABLE;
use crate::tests::{box_app, draw};
use eframe::egui::{self, Vec2};
use operandi_core::kit_render::{self, KitRenderer};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn folder(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("operandi-storm-view-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A Storm entry like the Hydra kit's, its helper `script`.
fn storm(dir: &Path, script: &str) -> KitRenderer {
    let helper = dir.join("helper.sh");
    std::fs::write(&helper, script).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    KitRenderer {
        id: crate::storm_view::RENDERER.into(),
        name: "storm".into(),
        settings: Vec::new(),
        unavailable: None,
        kit_id: "hydra".into(),
        kit_name: "Hydra".into(),
        kit_dir: dir.to_path_buf(),
        label: "Storm (Hydra)".into(),
        outputs: vec!["combined".into()],
        command: None,
        live_command: None,
        ignores: Vec::new(),
        uses: Vec::new(),
        reads_snapshot: true,
        helper: Some(helper),
        timeout: Duration::from_secs(60),
        cancel_grace: Duration::from_secs(2),
        cache_dir: dir.join("cache"),
        env: Vec::new(),
        live: true,
        renderer_displacement: false,
        buttons: Vec::new(),
    }
}

/// Waits for commands and never draws.
const QUIET: &str = "#!/bin/sh\necho 'status: Warming up'\nwhile read line; do :; done\n";

fn app() -> (Operandi, egui::Context) {
    let mut a = box_app();
    a.camera.view = crate::camera::View::Perspective;
    let ctx = egui::Context::default();
    for _ in 0..2 {
        draw(&mut a, &ctx, Vec2::new(800., 600.), vec![]);
    }
    (a, ctx)
}

/// Draws until `done`. Other tests' apps load the (empty) kit folder
/// meanwhile, replacing the process's renderer table: `table` puts this
/// test's back before each frame, as the kit staying on would.
fn frames_until(
    a: &mut Operandi,
    ctx: &egui::Context,
    table: &[KitRenderer],
    what: &str,
    done: impl Fn(&Operandi) -> bool,
) {
    let end = Instant::now() + Duration::from_secs(20);
    while !done(a) {
        kit_render::set_kit_renderers(table.to_vec());
        assert!(
            Instant::now() < end,
            "timed out waiting for {what}: on {}, stopped {:?}",
            a.storm_on(a.active_view),
            a.storm_views.stopped(a.active_view)
        );
        draw(a, ctx, Vec2::new(800., 600.), vec![]);
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Where the text containing `needle` was drawn this frame.
#[cfg(unix)]
fn text_rect(out: &egui::FullOutput, needle: &str) -> Option<egui::Rect> {
    fn find(shape: &egui::Shape, needle: &str) -> Option<egui::Rect> {
        match shape {
            egui::Shape::Text(t) if t.galley.text().contains(needle) => {
                Some(t.galley.rect.translate(t.pos.to_vec2()))
            }
            egui::Shape::Vec(v) => v.iter().find_map(|s| find(s, needle)),
            _ => None,
        }
    }
    out.shapes.iter().find_map(|c| find(&c.shape, needle))
}

/// The maintainer, 2026-12-23: "Starting Storm" sits at the bottom centre
/// of the view, and "Storm stopped" with its Restart button does too.
#[cfg(unix)]
#[test]
fn starting_and_stopped_messages_sit_at_the_bottom_centre() {
    let _turn = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder("message-place");
    let size = Vec2::new(800., 600.);
    let (mut a, ctx) = app();
    let view = a.active_view;
    let starting = vec![storm(&dir, QUIET)];
    kit_render::set_kit_renderers(starting.clone());
    a.execute("operandi.view.hydra on:true");
    frames_until(&mut a, &ctx, &starting, "the helper", |a| {
        a.storm_views.running(view)
    });
    kit_render::set_kit_renderers(starting);
    let out = draw(&mut a, &ctx, size, vec![]);
    let r = a.viewport_rect;
    let shown = text_rect(&out, "Storm: ").expect("the starting message");
    assert!(
        (shown.center().x - r.center().x).abs() < 1.,
        "{shown:?} in {r:?}"
    );
    assert!(shown.bottom() < r.bottom() && shown.bottom() > r.bottom() - 20.);

    let stopping = vec![storm(&dir, "#!/bin/sh\nread line\nkill -SEGV $$\n")];
    kit_render::set_kit_renderers(stopping.clone());
    a.restart_storm(view);
    frames_until(&mut a, &ctx, &stopping, "the crash", |a| {
        a.storm_views.stopped(view).is_some()
    });
    kit_render::set_kit_renderers(stopping);
    let out = draw(&mut a, &ctx, size, vec![]);
    let shown = text_rect(&out, "Storm stopped").expect("the stopped message");
    let button = text_rect(&out, "Restart").expect("its button");
    assert!(shown.left() < r.center().x && button.right() > r.center().x);
    assert!(shown.right() < button.left(), "{shown:?} {button:?}");
    assert!(shown.left() > r.center().x - 100. && button.right() < r.center().x + 100.);
    assert!((shown.center().y - button.center().y).abs() < 3.);
    kit_render::set_kit_renderers(Vec::new());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Where the renderer's plain name was drawn in the lower half of view `r`
/// (the Display button above says it too).
#[cfg(unix)]
fn name_rect(out: &egui::FullOutput, r: egui::Rect) -> Option<egui::Rect> {
    out.shapes.iter().find_map(|c| match &c.shape {
        egui::Shape::Text(t) if t.galley.text() == "Storm" => {
            Some(t.galley.rect.translate(t.pos.to_vec2()))
                .filter(|at| r.contains_rect(*at) && at.top() > r.center().y)
        }
        _ => None,
    })
}

/// A live renderer's name stands beside the plane widget's text, and in the
/// view's own corner when that widget is off.
#[cfg(unix)]
#[test]
fn a_drawing_renderers_name_stays_clear_of_the_plane_widget() {
    let _turn = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder("name-place");
    let size = Vec2::new(800., 600.);
    let (mut a, ctx) = app();
    let view = a.active_view;
    // There before the helper names it: it is opened then.
    std::fs::write(dir.join("frames.bin"), "").unwrap();
    let table = vec![storm(&dir, SHOWN_ON_CUE)];
    kit_render::set_kit_renderers(table.clone());
    a.execute("operandi.view.hydra on:true");
    frames_until(&mut a, &ctx, &table, "the helper", |a| {
        a.storm_views.running(view)
    });
    let pixels = crate::storm_view::live_view_pixels(&ctx, a.viewport_rect);
    let bounds = [glam::DVec3::splat(-0.5), glam::DVec3::splat(0.5)];
    write_box_picture(&dir, 1, 1, &a.camera, pixels, bounds);
    frames_until(&mut a, &ctx, &table, "a picture", |a| {
        a.storm_views.picture_key(view).is_some()
    });
    for (fixed, word) in [(false, "Automatic"), (true, "Fixed")] {
        a.editor.scene.workplane.fixed = fixed;
        kit_render::set_kit_renderers(table.clone());
        let out = draw(&mut a, &ctx, size, vec![]);
        let plane = text_rect(&out, &format!("· {word}")).expect("the plane widget's text");
        let name = name_rect(&out, a.viewport_rect).expect("the renderer's name");
        assert!(name.left() > plane.right(), "{name:?} on {plane:?}");
        assert!((name.bottom() - plane.bottom()).abs() < 1.);
    }
    a.display.settings.drawing.plane_badge = false;
    kit_render::set_kit_renderers(table);
    let out = draw(&mut a, &ctx, size, vec![]);
    let r = a.viewport_rect;
    let name = name_rect(&out, a.viewport_rect).expect("the renderer's name");
    assert!(
        (name.left() - r.left() - 10.).abs() < 1.,
        "{name:?} in {r:?}"
    );
    assert!((r.bottom() - name.bottom() - 10.).abs() < 1.);
    kit_render::set_kit_renderers(Vec::new());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn storm_is_left_out_without_the_hydra_kit() {
    let _turn = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    kit_render::set_kit_renderers(Vec::new());
    let (mut a, _) = app();
    assert!(crate::storm_view::live_renderer(crate::storm_view::RENDERER).is_none());
    a.execute("operandi.view.hydra on:true");
    assert!(!a.storm_on(a.active_view));
    assert!(a.status.contains("Hydra kit"), "{}", a.status);
    // A Storm entry whose helper can't run here is left out too.
    let dir = folder("unrunnable");
    let mut r = storm(&dir, QUIET);
    r.helper = None;
    kit_render::set_kit_renderers(vec![r]);
    assert!(crate::storm_view::live_renderer(crate::storm_view::RENDERER).is_none());
    kit_render::set_kit_renderers(Vec::new());
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn storm_turns_on_per_view_and_a_shading_style_turns_it_off() {
    let _turn = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder("switch");
    let table = vec![storm(&dir, QUIET)];
    let (mut a, ctx) = app();
    kit_render::set_kit_renderers(table.clone());
    let view = a.active_view;
    a.execute("operandi.view.hydra on:true");
    assert!(a.storm_on(view));
    assert_eq!(a.status, "Shading style: Storm");
    // Drawing starts the view's helper.
    frames_until(&mut a, &ctx, &table, "the helper", |a| {
        a.storm_views.running(view)
    });
    assert_eq!(a.storm_views.len(), 1);
    // A bare line toggles; the menu's tick follows.
    a.execute("operandi.view.hydra");
    assert!(!a.storm_on(view));
    a.execute("operandi.view.hydra");
    assert!(a.storm_on(view));
    // Another shading style, chosen any way, takes the view back.
    a.execute("view3d.shadingStyle Shaded");
    draw(&mut a, &ctx, Vec2::new(800., 600.), vec![]);
    assert!(!a.storm_on(view), "a style leaves Storm");
    assert_eq!(a.storm_views.len(), 0);
    kit_render::set_kit_renderers(Vec::new());
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn storm_ends_when_the_hydra_kit_goes() {
    let _turn = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder("kit-off");
    let table = vec![storm(&dir, QUIET)];
    let (mut a, ctx) = app();
    kit_render::set_kit_renderers(table.clone());
    let view = a.active_view;
    a.execute("operandi.view.hydra on:true");
    frames_until(&mut a, &ctx, &table, "the helper", |a| {
        a.storm_views.running(view)
    });
    kit_render::set_kit_renderers(Vec::new());
    draw(&mut a, &ctx, Vec2::new(800., 600.), vec![]);
    assert!(!a.storm_on(view), "the kit turned off ends the mode");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn a_stopped_storm_helper_shows_why_and_restarts() {
    let _turn = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder("crash");
    let table = vec![storm(
        &dir,
        "#!/bin/sh\nread line\necho 'Metal device lost' >&2\nkill -SEGV $$\n",
    )];
    let (mut a, ctx) = app();
    kit_render::set_kit_renderers(table.clone());
    let view = a.active_view;
    a.execute("operandi.view.hydra on:true");
    frames_until(&mut a, &ctx, &table, "the crash", |a| {
        a.storm_views.stopped(view).is_some()
    });
    let why = a.storm_views.stopped(view).unwrap();
    assert!(
        why.contains("crashed") && why.contains("Metal device lost"),
        "{why}"
    );
    // Operandi carries on: the view still draws.
    kit_render::set_kit_renderers(table.clone());
    draw(&mut a, &ctx, Vec2::new(800., 600.), vec![]);
    assert!(
        a.storm_on(view),
        "the view stays in Storm, showing why it stopped"
    );
    // Restart (the view's button) starts the helper again.
    let table = vec![storm(&dir, QUIET)];
    kit_render::set_kit_renderers(table.clone());
    a.restart_storm(view);
    assert!(a.storm_views.stopped(view).is_none());
    frames_until(&mut a, &ctx, &table, "the new helper", |a| {
        a.storm_views.running(view)
    });
    kit_render::set_kit_renderers(Vec::new());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The bundled Hydra kit as the build script lays it out, turned on, when
/// its helper is built (`scripts/build-hydra-helper.sh`).
fn hydra_kit() -> Option<Vec<KitRenderer>> {
    let kits = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../development/hydra/kit");
    // Where the helper builds: Apple silicon Macs, x86_64 Linux and x64
    // Windows.
    let platform = cfg!(any(
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "x86_64")
    ));
    let helper = kits.join(format!(
        "hydra/bin/{}/operandi-hydra{}",
        operandi_core::kit_manifest::this_platform(),
        std::env::consts::EXE_SUFFIX
    ));
    if !(platform && helper.is_file()) {
        eprintln!("skipped: the Hydra helper isn't built (scripts/build-hydra-helper.sh)");
        return None;
    }
    let mut state = operandi_core::kit_folder::KitState::default();
    state.enabled.insert("hydra".into());
    let caches = folder("hydra-caches");
    let report = kit_render::load(&operandi_core::kit_folder::discover(&kits), &state, &caches);
    Some(
        report
            .renderers
            .into_iter()
            .filter(|r| r.id == crate::storm_view::RENDERER)
            .collect(),
    )
}

/// A view in the Storm mode with the real helper on a headless graphics
/// card: Storm's picture fills the box, the selected box's wire is drawn
/// over it, and a camera move brings a new picture. With
/// `OPERANDI_STORM_DIR=<folder>` the views are also saved as PNGs.
#[test]
fn storm_draws_the_view_and_operandi_draws_the_selection_over_it() {
    let _turn = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(table) = hydra_kit() else { return };
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("skipped: no graphics device");
        return;
    };
    let (mut a, ctx) = app();
    a.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    a.camera.yaw += 0.5;
    a.camera.pitch -= 0.35;
    a.run(operandi_core::Command::Mode(operandi_core::Mode::Item));
    let id = a.editor.scene.items[0].id;
    a.editor.scene.select_item(Some(id));
    a.frame(false);
    kit_render::set_kit_renderers(table.clone());
    let view = a.active_view;
    a.execute("operandi.view.hydra on:true");
    assert!(a.storm_on(view), "{}", a.status);
    frames_until(&mut a, &ctx, &table, "Storm's first picture", |a| {
        a.storm_views.picture_key(view).is_some()
    });
    // One more frame draws the picture just taken in.
    kit_render::set_kit_renderers(table.clone());
    draw(&mut a, &ctx, Vec2::new(800., 600.), vec![]);
    let (_, [w, h], storm) = a.viewport_gpu.as_ref().unwrap().read_views().remove(0);
    let save = |name: &str, rgba: &[u8]| {
        if let Some(dir) = std::env::var_os("OPERANDI_STORM_DIR").map(PathBuf::from) {
            std::fs::create_dir_all(&dir).unwrap();
            let file = dir.join(format!("{name}.png"));
            image::RgbaImage::from_raw(w, h, rgba.to_vec())
                .unwrap()
                .save(&file)
                .unwrap();
            eprintln!("saved {}", file.display());
        }
    };
    save("storm-view", &storm);
    let px = |rgba: &[u8], x: u32, y: u32| {
        let i = ((y * w + x) * 4) as usize;
        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
    };
    // The box covers the middle: drawn (opaque) there.
    assert_eq!(px(&storm, w / 2, h / 2)[3], 255, "Storm drew the box");
    // The selected box's outline is drawn in the selection colour.
    let selection = crate::theme::viewport::selection();
    let near_selection = |p: [u8; 4]| {
        (i32::from(p[0]) - i32::from(selection.r())).abs() < 40
            && (i32::from(p[1]) - i32::from(selection.g())).abs() < 40
            && (i32::from(p[2]) - i32::from(selection.b())).abs() < 40
            && p[3] > 200
    };
    let outline = storm
        .chunks(4)
        .filter(|p| near_selection([p[0], p[1], p[2], p[3]]))
        .count();
    assert!(
        outline > 50,
        "the selection's wire draws over Storm ({outline} pixels)"
    );
    // The same view without Storm looks different (Operandi's own shading).
    a.execute("operandi.view.hydra on:false");
    draw(&mut a, &ctx, Vec2::new(800., 600.), vec![]);
    let (_, _, own) = a.viewport_gpu.as_ref().unwrap().read_views().remove(0);
    save("own-view", &own);
    assert_ne!(px(&own, w / 2, h / 2), px(&storm, w / 2, h / 2));
    kit_render::set_kit_renderers(Vec::new());
}

/// #1229: in Polygon mode the selected polygons show over Storm's picture
/// as a see-through fill (gpu/storm_marks.rs), not only as their wire.
/// With `OPERANDI_STORM_DIR=<folder>` the views are saved as PNGs.
#[test]
fn storm_tints_the_selected_polygons() {
    let _turn = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(table) = hydra_kit() else { return };
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("skipped: no graphics device");
        return;
    };
    let (mut a, ctx) = app();
    a.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    a.camera.yaw += 0.5;
    a.camera.pitch -= 0.35;
    a.run(operandi_core::Command::Mode(operandi_core::Mode::Polygon));
    let id = a.editor.scene.items[0].id;
    a.editor.scene.select_item(Some(id));
    a.frame(false);
    kit_render::set_kit_renderers(table.clone());
    let view = a.active_view;
    a.execute("operandi.view.hydra on:true");
    assert!(a.storm_on(view), "{}", a.status);
    frames_until(&mut a, &ctx, &table, "Storm's first picture", |a| {
        a.storm_views.picture_key(view).is_some()
    });
    let frame = |a: &mut Operandi, name: &str| {
        kit_render::set_kit_renderers(table.clone());
        draw(a, &ctx, Vec2::new(800., 600.), vec![]);
        let (_, size, rgba) = a.viewport_gpu.as_ref().unwrap().read_views().remove(0);
        if let Some(dir) = std::env::var_os("OPERANDI_STORM_DIR").map(PathBuf::from) {
            std::fs::create_dir_all(&dir).unwrap();
            let file = dir.join(format!("{name}.png"));
            image::RgbaImage::from_raw(size[0], size[1], rgba.clone())
                .unwrap()
                .save(&file)
                .unwrap();
            eprintln!("saved {}", file.display());
        }
        rgba
    };
    let plain = frame(&mut a, "storm-nothing-selected");
    // Five of the box's six polygons: some face the eye. (All six would
    // draw as a whole selected item, which goes the same way.)
    a.editor.scene.selection.faces = vec![0u32, 1, 2, 3, 4].into();
    a.frame(false);
    let selected = frame(&mut a, "storm-polygons-selected");
    let fill = crate::theme::viewport::selection_fill();
    let toward_fill = |before: &[u8], after: &[u8]| {
        let d = |p: &[u8]| {
            (0..3)
                .map(|c| (i32::from(p[c]) - i32::from(fill.to_array()[c])).abs())
                .sum::<i32>()
        };
        d(after) + 20 < d(before)
    };
    let tinted = plain
        .chunks(4)
        .zip(selected.chunks(4))
        .filter(|(before, after)| toward_fill(before, after))
        .count();
    // The wire alone changes a few thousand pixels at most; the fill
    // covers the faces.
    assert!(
        tinted > 20_000,
        "the selected polygons are tinted over Storm ({tinted} pixels)"
    );
    kit_render::set_kit_renderers(Vec::new());
}

/// #1229: while Storm's picture is behind a moved item, the view draws
/// Operandi's layers from the picture's scene (with the live selection),
/// and from the live scene again once the picture catches up.
#[test]
fn storm_keeps_the_wire_on_its_picture_while_it_catches_up() {
    let _turn = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(table) = hydra_kit() else { return };
    let (mut a, ctx) = app();
    a.run(operandi_core::Command::Mode(operandi_core::Mode::Polygon));
    let id = a.editor.scene.items[0].id;
    a.editor.scene.select_item(Some(id));
    a.editor.scene.selection.faces = vec![0u32].into();
    kit_render::set_kit_renderers(table.clone());
    let view = a.active_view;
    a.execute("operandi.view.hydra on:true");
    assert!(a.storm_on(view), "{}", a.status);
    frames_until(&mut a, &ctx, &table, "Storm's first picture", |a| {
        a.storm_views.picture_key(view).is_some() && a.storm_pose(view).is_none()
    });
    let x = |scene: &operandi_core::Scene| scene.items[0].transform.translation.x;
    let before = x(&a.editor.scene);
    a.editor.scene.item_mut(id).unwrap().transform.translation.x += 0.5;
    // Past the view's next look for changes (`SCENE_CHECK`): this frame
    // queues the moved scene, whose picture can't be back yet.
    std::thread::sleep(Duration::from_millis(40));
    kit_render::set_kit_renderers(table.clone());
    draw(&mut a, &ctx, Vec2::new(800., 600.), vec![]);
    let pose = a
        .storm_pose(view)
        .expect("the picture is behind the moved box");
    assert_eq!(x(&pose), before, "drawn where Storm's picture shows it");
    assert_eq!(pose.selection, a.editor.scene.selection);
    frames_until(&mut a, &ctx, &table, "Storm's picture of the move", |a| {
        a.storm_pose(view).is_none()
    });
    kit_render::set_kit_renderers(Vec::new());
}

/// Orbit frame time in the Storm mode on an imported USD scene, for the
/// H4 report (opt-in; needs the USD and Cycles libraries and the built
/// helper):
/// `OPERANDI_STORM_SCENE=<file.usd[z]> cargo test --release -p operandi-app
/// --features cycles,usd storm_orbit_frame_time -- --ignored --nocapture`
#[cfg(feature = "usd")]
#[test]
#[ignore = "opt-in measurement (OPERANDI_STORM_SCENE)"]
fn storm_orbit_frame_time() {
    use operandi_core::interchange::{self, UsdImportOptions};
    let _turn = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(path) = std::env::var_os("OPERANDI_STORM_SCENE").map(PathBuf::from) else {
        eprintln!("OPERANDI_STORM_SCENE not set");
        return;
    };
    let Some(table) = hydra_kit() else { return };
    let state = crate::performance_tests::headless_gpu().expect("graphics device");
    interchange::set_usd_importer(operandi_usd::import);
    let imported = interchange::import_with(&path, &UsdImportOptions::default()).unwrap();
    let (mut a, ctx) = app();
    // OPERANDI_STORM_SCALE=2: a Retina display's pixels.
    let scale: f32 = std::env::var("OPERANDI_STORM_SCALE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1.);
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("simulation-scale"), scale));
    a.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    a.editor.scene = imported.scene;
    a.editor.scene.select_item(None);
    a.camera.yaw += 0.6;
    a.camera.pitch -= 0.3;
    a.frame(false);
    let size = Vec2::new(1280., 720.);
    let frame = |a: &mut Operandi| {
        kit_render::set_kit_renderers(table.clone());
        draw(a, &ctx, size, vec![]);
    };
    for _ in 0..3 {
        frame(&mut a);
    }
    let triangles: usize = a
        .editor
        .scene
        .items
        .iter()
        .map(|i| i.mesh.faces.len())
        .sum();
    kit_render::set_kit_renderers(table.clone());
    let view = a.active_view;
    a.execute("operandi.view.hydra on:true");
    let started = Instant::now();
    while a.storm_views.picture_key(view).is_none() {
        assert!(
            started.elapsed() < Duration::from_secs(300),
            "no first picture"
        );
        frame(&mut a);
    }
    let first = started.elapsed();
    // Orbit: each step moves the camera, then draws until Storm's picture
    // for it is in (the helper draws only when something changed).
    let steps = 60;
    let mut app_frames = Duration::ZERO;
    let mut app_count = 0u32;
    let started = Instant::now();
    for _ in 0..steps {
        a.camera.yaw += 0.03;
        let before = a.storm_views.picture_key(view);
        loop {
            let t = Instant::now();
            frame(&mut a);
            app_frames += t.elapsed();
            app_count += 1;
            if a.storm_views.picture_key(view) != before {
                break;
            }
        }
    }
    let per_step = started.elapsed() / steps;
    let per_app_frame = app_frames / app_count.max(1);
    eprintln!(
        "storm orbit: {} ({} items, {triangles} polygons) at {}x{} points, scale {scale}: first picture {first:?}, then {per_step:?} per camera step ({:.1} fps), app frame {per_app_frame:?}",
        path.display(),
        a.editor.scene.items.len(),
        size.x,
        size.y,
        1.0 / per_step.as_secs_f64()
    );
    a.execute("operandi.view.hydra on:false");
    kit_render::set_kit_renderers(Vec::new());
}

#[test]
fn render_exports_include_automatic_and_manual_card_memory_unloads() {
    let (mut app, _) = app();
    let manual = app.editor.scene.active().unwrap().id;
    app.execute("Duplicate Item");
    let auto = app.editor.scene.active().unwrap().id;
    assert_ne!(manual, auto, "{}", app.status);
    app.execute(&format!("operandi.item.gpuUnload item:{manual} state:true"));
    app.gpu_memory.stand_ins.insert(auto);
    assert!(
        app.gpu_memory.manual_unloads.contains(&manual),
        "{}",
        app.status
    );
    assert!(app.gpu_memory.unloaded(auto));

    let scene = app
        .editor
        .evaluated(operandi_core::evaluate::Purpose::Final);
    let final_meshes = operandi_cycles::scene_meshes(&scene).unwrap();
    let preview_meshes = operandi_cycles::scene_meshes_at(&scene, false).unwrap();
    let (eye, right, up, forward) = app.camera.basis();
    let hydra = super::storm_view::Job {
        renderer_displacement: false,
        scene: app
            .editor
            .evaluated(operandi_core::evaluate::Purpose::Display {
                base_edit: app.editor.base_edit,
            })
            .into_owned(),
        view: operandi_cycles::View::perspective(eye, right, up, forward, 0.5),
        size: [64, 64],
        number: 1,
        display: std::sync::Arc::new(app.editor.scene.clone()),
    }
    .snapshot()
    .unwrap()
    .0;
    for id in [auto, manual] {
        assert!(
            final_meshes
                .iter()
                .any(|m| m.item_id == id && !m.triangles.is_empty())
        );
        assert!(
            preview_meshes
                .iter()
                .any(|m| m.item_id == id && !m.triangles.is_empty())
        );
        // The duplicate can share its prototype in the Hydra export.
        let prototype = hydra
            .instances
            .iter()
            .find(|group| group.ids.contains(&id))
            .map(|group| &hydra.meshes[group.prototype]);
        let mesh = hydra.meshes.iter().find(|mesh| mesh.id == id).or(prototype);
        assert!(
            mesh.is_some_and(|mesh| mesh.visibility.camera && !mesh.triangles.0.is_empty()),
            "Hydra snapshot is missing renderable geometry for item {id}"
        );
    }
}

/// Another kit's live renderer, as a kit like "Silica" would declare it
/// (`live = true` in its kit.toml), its helper `script`.
fn other_live(dir: &Path, script: &str) -> KitRenderer {
    KitRenderer {
        id: "silica.silica".into(),
        name: "silica".into(),
        kit_id: "silica".into(),
        kit_name: "Silica".into(),
        label: "Silica".into(),
        ..storm(dir, script)
    }
}

#[test]
fn the_display_menu_lists_every_live_kit_renderer_storm_first() {
    let _turn = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder("list");
    let storm_r = storm(&dir, QUIET);
    let silica = other_live(&dir, QUIET);
    // A kit renderer without live sessions is F9 only.
    let still = KitRenderer {
        id: "still.still".into(),
        kit_id: "still".into(),
        label: "Still".into(),
        live: false,
        ..storm(&dir, QUIET)
    };
    // One with no helper for this computer is left out (UIC-117).
    let elsewhere = KitRenderer {
        id: "elsewhere.r".into(),
        kit_id: "elsewhere".into(),
        label: "Aardvark".into(),
        command: None,
        live_command: None,
        ignores: Vec::new(),
        uses: Vec::new(),
        reads_snapshot: true,
        helper: None,
        ..storm(&dir, QUIET)
    };
    // The Hydra kit lists Arnold once the Arnold kit is installed.
    let arnold = KitRenderer {
        id: "hydra.arnold".into(),
        name: "arnold".into(),
        label: "Arnold (Hydra)".into(),
        ..storm(&dir, QUIET)
    };
    kit_render::set_kit_renderers(vec![silica.clone(), still, elsewhere, arnold, storm_r]);
    let ids: Vec<String> = crate::storm_view::live_renderers()
        .into_iter()
        .map(|r| r.id)
        .collect();
    assert_eq!(ids, ["hydra.storm", "hydra.arnold", "silica.silica"]);
    // Without the Hydra kit, the other kit's renderer still shows.
    kit_render::set_kit_renderers(vec![silica]);
    let ids: Vec<String> = crate::storm_view::live_renderers()
        .into_iter()
        .map(|r| r.id)
        .collect();
    assert_eq!(ids, ["silica.silica"]);
    kit_render::set_kit_renderers(Vec::new());
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn another_live_kit_renderer_draws_the_view_in_place_of_storm() {
    let _turn = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder("other");
    let table = vec![storm(&dir, QUIET), other_live(&dir, QUIET)];
    let (mut a, ctx) = app();
    kit_render::set_kit_renderers(table.clone());
    let view = a.active_view;
    a.execute("operandi.view.hydra on:true renderer:silica.silica");
    assert_eq!(a.live_renderer_of(view), Some("silica.silica"));
    assert_eq!(a.status, "Shading style: Silica");
    frames_until(&mut a, &ctx, &table, "Silica's helper", |a| {
        a.storm_views.running(view)
    });
    // Picking Storm swaps the view's renderer; one session per view.
    a.execute("operandi.view.hydra on:true");
    assert_eq!(a.live_renderer_of(view), Some("hydra.storm"));
    assert_eq!(a.storm_views.len(), 1);
    // A bare line with a renderer toggles that renderer.
    a.execute("operandi.view.hydra renderer:silica.silica");
    assert_eq!(a.live_renderer_of(view), Some("silica.silica"));
    a.execute("operandi.view.hydra renderer:silica.silica");
    assert!(!a.storm_on(view));
    // A renderer that isn't here says so and leaves the view alone.
    a.execute("operandi.view.hydra on:true renderer:nowhere.r");
    assert!(!a.storm_on(view));
    assert!(a.status.contains("can't draw a view here"), "{}", a.status);
    // Its kit turned off ends the mode, while Storm's kit stays on.
    a.execute("operandi.view.hydra on:true renderer:silica.silica");
    frames_until(&mut a, &ctx, &table, "Silica's helper", |a| {
        a.storm_views.running(view)
    });
    kit_render::set_kit_renderers(vec![storm(&dir, QUIET)]);
    draw(&mut a, &ctx, Vec2::new(800., 600.), vec![]);
    assert!(!a.storm_on(view), "the kit turned off ends the mode");
    kit_render::set_kit_renderers(Vec::new());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Announces the pictures the test puts in `frames.bin`, in order: picture
/// N once the file `goN` is there.
#[cfg(unix)]
const SHOWN_ON_CUE: &str = "#!/bin/sh
echo \"frames: $PWD/frames.bin\"
for n in 1 2 3; do
  while [ ! -f go$n ]; do sleep 0.01; done
  echo \"frame: 0 $((n * 2))\"
done
while read line; do :; done
";

/// The frames file with picture `n`: the box `lo`..`hi` seen by `camera`,
/// grey, with its distances, as the Hydra helper lays a picture out.
#[cfg(unix)]
fn write_box_picture(
    dir: &Path,
    n: u64,
    view_seq: u64,
    camera: &crate::Camera,
    [w, h]: [u32; 2],
    [lo, hi]: [glam::DVec3; 2],
) {
    use operandi_core::kit_live::{FRAMES_HEADER, FRAMES_MAGIC};
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w as f32, h as f32));
    let (eye, _, _, forward) = camera.basis();
    let (mut rgba, mut depth) = (Vec::new(), Vec::new());
    for y in 0..h {
        for x in 0..w {
            let at = egui::pos2(x as f32 + 0.5, y as f32 + 0.5);
            let (from, along) = camera.ray(at, rect);
            let (a, b) = ((lo - from) / along, (hi - from) / along);
            let (enter, leave) = (a.min(b).max_element(), a.max(b).min_element());
            let hit = enter <= leave && enter > 0.;
            let z = (from + along * enter - eye).dot(forward) as f32;
            rgba.extend(if hit { [128, 128, 128, 255] } else { [0; 4] });
            depth.extend(if hit { z } else { f32::MAX }.to_le_bytes());
        }
    }
    let mut file = vec![0u8; FRAMES_HEADER as usize];
    let mut put = |at: usize, bytes: &[u8]| file[at..at + bytes.len()].copy_from_slice(bytes);
    put(0, FRAMES_MAGIC);
    put(8, &1u32.to_le_bytes());
    put(12, &1u32.to_le_bytes());
    put(16, &(rgba.len() as u64 * 2).to_le_bytes());
    // Slot 0's header.
    put(32, &(n * 2).to_le_bytes());
    put(40, &w.to_le_bytes());
    put(44, &h.to_le_bytes());
    put(48, &view_seq.to_le_bytes());
    put(56, &1u64.to_le_bytes());
    put(64, &FRAMES_HEADER.to_le_bytes());
    put(72, &1u32.to_le_bytes());
    file.extend(rgba);
    file.extend(depth);
    std::fs::write(dir.join("frames.bin"), file).unwrap();
    std::fs::write(dir.join(format!("go{n}")), "").unwrap();
}

/// A rotation the picture hasn't caught up with yet: the view goes on
/// showing the picture with every wire on it (drawn through the camera of
/// the picture), then turns, wire and model together, when the next one
/// comes. Through the view's new camera the wire ran ahead and sank into
/// the picture's depth (maintainer's recording, 2026-12-23).
#[cfg(unix)]
#[test]
fn a_rotation_keeps_the_wire_on_storms_picture() {
    let _turn = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder("rotation");
    // There before the helper names it: it is opened then.
    std::fs::write(dir.join("frames.bin"), "").unwrap();
    let table = vec![storm(&dir, SHOWN_ON_CUE)];
    let (mut a, ctx) = app();
    a.camera.yaw += 0.5;
    a.camera.pitch -= 0.35;
    a.run(operandi_core::Command::Mode(operandi_core::Mode::Item));
    let id = a.editor.scene.items[0].id;
    a.editor.scene.select_item(Some(id));
    a.frame(false);
    let gpu = crate::performance_tests::headless_gpu();
    if gpu.is_none() {
        eprintln!("no graphics device: only the cameras are checked");
    }
    a.viewport_gpu = gpu.map(crate::gpu::ViewportGpu::new);
    let item = &a.editor.scene.items[0];
    let world = a.editor.scene.world_matrix(id).unwrap();
    let corners = item
        .mesh
        .vertices
        .iter()
        .map(|&v| world.transform_point3(v));
    let bounds = corners.fold(
        [glam::DVec3::INFINITY, glam::DVec3::NEG_INFINITY],
        |[lo, hi], p| [lo.min(p), hi.max(p)],
    );
    let view = a.active_view;
    let frame = |a: &mut Operandi| {
        kit_render::set_kit_renderers(table.clone());
        draw(a, &ctx, Vec2::new(800., 600.), vec![]);
        let gpu = a.viewport_gpu.as_ref()?;
        Some(gpu.read_views().remove(0).2)
    };
    kit_render::set_kit_renderers(table.clone());
    a.execute("operandi.view.hydra on:true");
    frame(&mut a);
    let rect = a.viewport_rect;
    let pixels = crate::storm_view::live_view_pixels(&ctx, rect);
    let picture = |a: &mut Operandi, n: u64| {
        write_box_picture(&dir, n, n, &a.camera, pixels, bounds);
        frames_until(a, &ctx, &table, "the picture", |a| {
            a.storm_views.picture_key(view) == Some(n * 2)
        });
    };
    picture(&mut a, 1);
    a.drawing_view = view;
    assert!(a.storm_camera(rect, pixels).is_none(), "caught up");
    let still = frame(&mut a);
    let first = a.camera.clone();

    // The rotation begins; Storm's picture of it isn't in yet.
    a.camera.yaw += 0.15;
    let turned = a.camera.clone();
    let behind = frame(&mut a);
    let shown = a.storm_camera(rect, pixels).expect("a view behind");
    assert_eq!(shown.yaw, first.yaw, "drawn as the picture was");
    assert_eq!(a.camera.yaw, turned.yaw, "the view's own camera stays");
    if let (Some(still), Some(behind)) = (&still, &behind) {
        let moved = still
            .as_chunks::<4>()
            .0
            .iter()
            .zip(behind.as_chunks::<4>().0)
            .filter(|(x, y)| x != y)
            .count();
        eprintln!("pixels changed before the picture turned: {moved}");
        assert_eq!(moved, 0, "the wire left the picture");
    }

    // The picture turns, and the wire with it.
    picture(&mut a, 2);
    assert!(a.storm_camera(rect, pixels).is_none(), "caught up again");
    let turned = frame(&mut a);
    if still.is_some() {
        assert!(still != turned, "the view turned");
    }
    kit_render::set_kit_renderers(Vec::new());
    drop(a);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A view can use a different kit from the Render item. Follow a real
/// click all the way to the helper's snapshot without switching F9.
#[cfg(unix)]
#[test]
fn o_edits_the_live_renderers_settings_and_leaves_the_final_renderer_alone() {
    use crate::tests::{key, pointer};
    use egui::{Event, Key, Modifiers};
    use operandi_core::kit_render::SettingValue;

    let _turn = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder("view-options");
    let mut kit = storm(&dir, "#!/bin/sh\ncat > commands.log\n");
    kit.settings = serde_json::from_str(
        r#"[{"key":"soft","type":"bool","label":"Soft shadows","default":false}]"#,
    )
    .unwrap();
    let table = vec![kit];
    let (mut a, ctx) = app();
    let view = a.active_view;
    let before = a.editor.scene.render.clone();
    kit_render::set_kit_renderers(table.clone());
    assert!(a.set_live_renderer(&table[0].id));
    let frame = |a: &mut Operandi, events| {
        kit_render::set_kit_renderers(table.clone());
        draw(a, &ctx, Vec2::new(1440., 900.), events)
    };
    frame(&mut a, vec![]);
    let over = a.corner.areas[&view].center();
    frame(&mut a, vec![Event::PointerMoved(over), key(Key::O)]);
    frame(&mut a, vec![]);
    crate::ui_inventory::take_rects();
    frame(&mut a, vec![]);
    let rows = &a.corner.properties.rows;
    assert!(rows.contains_key("tab Storm Options"), "{rows:?}");
    assert!(rows.contains_key("tab Lux Options"));
    assert_eq!(
        rows.contains_key("tab Cycles Options"),
        operandi_cycles::available()
    );
    assert!(!a.cycles_options_open());
    assert_eq!(a.editor.scene.render, before);
    let fields = crate::ui_inventory::take_rects();
    let at = fields["Soft Shadows"].center();
    let steps = a.editor.history.undo.len();
    frame(&mut a, vec![Event::PointerMoved(at)]);
    frame(&mut a, vec![pointer(at, true, Modifiers::NONE)]);
    frame(&mut a, vec![pointer(at, false, Modifiers::NONE)]);
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    let edited = &a.editor.scene.render;
    assert_eq!(edited.renderer, before.renderer);
    assert_eq!(
        edited.renderer_settings[&table[0].id]["soft"],
        SettingValue::Bool(true)
    );
    frames_until(&mut a, &ctx, &table, "live setting", |_| {
        helper_saw_soft_shadows(&dir)
    });
    a.run(operandi_core::Command::Undo);
    assert_eq!(a.editor.scene.render, before);
    a.stop_live_renderer();
    frame(&mut a, vec![]);
    assert!(!a.corner.properties.rows.contains_key("tab Storm Options"));
    assert!(a.corner.properties.rows.contains_key("tab Lux Options"));
    kit_render::set_kit_renderers(Vec::new());
}

#[cfg(unix)]
fn helper_saw_soft_shadows(dir: &Path) -> bool {
    use serde_json::Value;
    let commands = std::fs::read_to_string(dir.join("commands.log")).unwrap_or_default();
    commands.lines().any(|line| {
        let Ok(cmd) = serde_json::from_str::<Value>(line) else {
            return false;
        };
        let Some(path) = cmd["snapshot"].as_str() else {
            return false;
        };
        let Ok(data) = std::fs::read(Path::new(path).join("scene.json")) else {
            return false;
        };
        let scene: Value = serde_json::from_slice(&data).unwrap();
        scene["render"]["renderer_settings"]["soft"] == true
    })
}

/// A picture of the first view on cue (`write_box_picture`), after saying
/// what it is doing.
#[cfg(unix)]
const SAYS_WHAT_IT_DOES: &str = "#!/bin/sh
echo \"frames: $PWD/frames.bin\"
echo 'status: 3 of 8 samples'
for n in 1 2 3; do
  while [ ! -f go$n ]; do sleep 0.01; done
  echo \"frame: 0 $((n * 2))\"
done
while read line; do :; done
";

/// Preferences > Display > 3D Information Overlays > Live Renderer Progress:
/// the line passes on what the renderer says, says Finished only of the view
/// as it is now, and isn't there unless it is asked for.
#[cfg(unix)]
#[test]
fn the_progress_line_says_finished_only_of_the_view_as_it_is_now() {
    let _turn = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder("progress");
    std::fs::write(dir.join("frames.bin"), "").unwrap();
    let table = vec![storm(&dir, SAYS_WHAT_IT_DOES)];
    let (mut a, ctx) = app();
    let view = a.active_view;
    let size = Vec2::new(800., 600.);
    kit_render::set_kit_renderers(table.clone());
    a.execute("operandi.view.hydra on:true");
    draw(&mut a, &ctx, size, vec![]);
    let pixels = crate::storm_view::live_view_pixels(&ctx, a.viewport_rect);
    let bounds = [glam::DVec3::splat(-0.5), glam::DVec3::splat(0.5)];
    let line = |a: &Operandi| a.storm_views.progress_line(view);
    let says = |a: &Operandi, what: &str| line(a).is_some_and(|l| l.contains(what));
    assert_eq!(line(&a), None, "the message at the bottom centre says it");

    // The picture `write_box_picture` lays out is a finished one.
    write_box_picture(&dir, 1, 1, &a.camera, pixels, bounds);
    frames_until(&mut a, &ctx, &table, "Finished", |a| {
        says(a, "Storm: Finished · ")
    });
    kit_render::set_kit_renderers(table.clone());
    let out = draw(&mut a, &ctx, size, vec![]);
    assert!(text_rect(&out, "Storm: ").is_none(), "off unless asked for");
    a.defaults_preferences.overlays.live_renderer_progress = true;
    let out = draw(&mut a, &ctx, size, vec![]);
    let shown = text_rect(&out, "Storm: Finished").expect("the line");
    let r = a.viewport_rect;
    assert!(shown.right() <= r.right() && shown.right() > r.right() - 20.);

    // The view turned: the finished picture is of the view before.
    a.camera.yaw += 0.2;
    kit_render::set_kit_renderers(table.clone());
    draw(&mut a, &ctx, size, vec![]);
    frames_until(&mut a, &ctx, &table, "the renderer's words", |a| {
        assert!(!says(a, "Finished"), "{:?}", line(a));
        says(a, "Storm: 3 of 8 samples · ")
    });
    // A late picture of the old view changes nothing.
    write_box_picture(&dir, 2, 1, &a.camera, pixels, bounds);
    frames_until(&mut a, &ctx, &table, "the late picture", |a| {
        a.storm_views.picture_key(view) == Some(4)
    });
    assert!(!says(&a, "Finished"), "{:?}", line(&a));
    // The view's own picture does.
    write_box_picture(&dir, 3, 2, &a.camera, pixels, bounds);
    frames_until(&mut a, &ctx, &table, "Finished", |a| says(a, "Finished"));
    kit_render::set_kit_renderers(Vec::new());
    drop(a);
    let _ = std::fs::remove_dir_all(&dir);
}
