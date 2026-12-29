//! The Render Passes panel and pass batch renders (render_passes_ui.rs),
//! through a stand-in for Cycles.
use crate::Operandi;
use crate::tests::{box_app, draw};
use eframe::egui::{self, Vec2};
use operandi_cycles::{Image, RenderControl, RenderMesh, Settings};
use std::path::PathBuf;
use std::time::Duration;

/// Stands in for Cycles: every pixel holds the mean x of the meshes'
/// points, so a test can tell which pass was active when it rendered.
fn fake(
    meshes: &[RenderMesh],
    s: &Settings,
    _base: Option<Vec<f32>>,
    _control: &RenderControl,
) -> operandi_core::Result<Image> {
    let points: Vec<f32> = meshes
        .iter()
        .flat_map(|m| m.world_positions().into_iter().map(|p| p[0]))
        .collect();
    let x = points.iter().sum::<f32>() / points.len().max(1) as f32;
    let n = s.width as usize * s.height as usize;
    Ok(Image {
        width: s.width,
        height: s.height,
        rgba: [x, 0.0, 0.0, 1.0].repeat(n),
        device: "Test".into(),
        used_gpu: false,
        denoised: false,
        samples: s.samples,
        light_groups: Vec::new(),
        passes: Vec::new(),
        values: Vec::new(),
        cryptomatte_manifests: Vec::new(),
    })
}

fn app(name: &str) -> (Operandi, egui::Context, PathBuf) {
    let folder =
        std::env::temp_dir().join(format!("operandi-passes-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let mut a = box_app();
    a.camera.view = crate::camera::View::Perspective;
    a.render.set_renderer(fake, folder.join("cache"));
    let ctx = egui::Context::default();
    for _ in 0..2 {
        draw(&mut a, &ctx, Vec2::new(1000., 700.), vec![]);
    }
    (a, ctx, folder)
}

/// The box and a group "Looks" moving it: Left (x = -3), Right (x = 3)
/// and Off (Render unticked).
fn with_passes(a: &mut Operandi) -> u64 {
    let id = a.editor.scene.active().unwrap().id;
    for line in [
        format!("operandi.passGroup.create name:Looks channels:{id}:pos.X"),
        "operandi.pass.create name:Left".into(),
        "operandi.pass.create name:Right".into(),
        "operandi.pass.create name:Off".into(),
        format!("operandi.pass.setValue pass:Left channel:{id}:pos.X value:-3"),
        format!("operandi.pass.setValue pass:Right channel:{id}:pos.X value:3"),
        "operandi.pass.setRender pass:Off value:false".into(),
    ] {
        a.execute(&line);
        assert_eq!(a.last_failure, None, "{line}: {}", a.status);
    }
    id
}

/// Steps frames until the batch is done.
fn run_batch(a: &mut Operandi, ctx: &egui::Context) {
    for _ in 0..12_000 {
        a.pass_frame();
        a.poll_render(ctx);
        if a.passes_ui.job.is_none() && !a.render.busy() {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("the pass batch never finished");
}

#[test]
fn a_batch_renders_each_ticked_pass_with_its_values_and_puts_things_back() {
    let (mut a, ctx, folder) = app("batch");
    let id = with_passes(&mut a);
    let x0 = a.editor.scene.item(id).unwrap().transform.translation.x;
    let steps = a.editor.history.undo.len();
    let out = folder.join("out");
    a.execute(&format!(
        "operandi.pass.render folder:{{{}}} name:Shot",
        out.display()
    ));
    run_batch(&mut a, &ctx);
    assert!(a.status.starts_with("Rendered 2 passes"), "{}", a.status);
    assert!(out.join("Shot_Left.png").exists());
    assert!(out.join("Shot_Right.png").exists());
    assert!(!out.join("Shot_Off.png").exists(), "Render unticked");
    // Each picture saw its pass's position (the box's mean x).
    let slots = &a.render.history.slots;
    assert_eq!(slots[0].pass.as_deref(), Some("Right"));
    assert_eq!(slots[1].pass.as_deref(), Some("Left"));
    assert_eq!(a.render.history.pass_names(), ["Right", "Left"]);
    let (_, _, px) = a.shown_raw_pixels().unwrap();
    assert!(
        (px[0] - 3.0).abs() < 1e-3,
        "the last picture is Right: {}",
        px[0]
    );
    // The scene is back as it was, with no new undo step.
    let g = a.editor.scene.current_pass_group().unwrap();
    assert_eq!(g.active, None);
    assert_eq!(a.editor.scene.item(id).unwrap().transform.translation.x, x0);
    assert_eq!(a.editor.history.undo.len(), steps);
    let _ = std::fs::remove_dir_all(folder);
}

/// Frames: each pass over a frame range, the frame in the file name; the
/// time and the passes come back afterwards with no undo step.
#[test]
fn a_frames_batch_renders_every_pass_at_every_frame() {
    let (mut a, ctx, folder) = app("frames");
    let id = with_passes(&mut a);
    let x0 = a.editor.scene.item(id).unwrap().transform.translation.x;
    let time = a.editor.scene.time.current;
    let steps = a.editor.history.undo.len();
    let out = folder.join("out");
    a.execute(&format!(
        "operandi.pass.render folder:{{{}}} name:Shot start:2 end:3",
        out.display()
    ));
    run_batch(&mut a, &ctx);
    assert!(a.status.starts_with("Rendered 4 pictures"), "{}", a.status);
    for f in [
        "Shot_Left_0002",
        "Shot_Left_0003",
        "Shot_Right_0002",
        "Shot_Right_0003",
    ] {
        assert!(out.join(format!("{f}.png")).exists(), "{f}");
    }
    assert_eq!(a.editor.scene.time.current, time, "the time comes back");
    assert_eq!(a.editor.scene.item(id).unwrap().transform.translation.x, x0);
    assert_eq!(a.editor.history.undo.len(), steps);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_batch_puts_back_the_pass_that_was_active_and_stop_ends_it() {
    let (mut a, ctx, folder) = app("restore");
    let id = with_passes(&mut a);
    a.execute("operandi.pass.activate pass:Right");
    let steps = a.editor.history.undo.len();
    let out = folder.join("out");
    a.execute(&format!(
        "operandi.pass.render folder:{{{}}} passes:Left,Off",
        out.display()
    ));
    a.pass_frame();
    a.execute("operandi.pass.render cancel:true");
    run_batch(&mut a, &ctx);
    assert!(a.status.contains("stopped after 1"), "{}", a.status);
    assert!(out.join("Render_Left.png").exists());
    assert!(!out.join("Render_Off.png").exists());
    let g = a.editor.scene.current_pass_group().unwrap();
    assert_eq!(g.active_pass().map(|p| p.name.as_str()), Some("Right"));
    assert_eq!(a.editor.scene.item(id).unwrap().transform.translation.x, 3.);
    assert_eq!(a.editor.history.undo.len(), steps);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn combinations_render_one_picture_each() {
    let (mut a, ctx, folder) = app("combos");
    let id = with_passes(&mut a);
    for line in [
        format!("operandi.passGroup.create name:Height channels:{id}:pos.Y"),
        "operandi.pass.create name:Low".into(),
        "operandi.pass.create name:High".into(),
        format!("operandi.pass.setValue pass:High channel:{id}:pos.Y value:2"),
        "operandi.passCombo.addCross".into(),
        "operandi.passCombo.setRender all:true value:false".into(),
        "operandi.passCombo.setRender index:1 value:true".into(),
    ] {
        a.execute(&line);
        assert_eq!(a.last_failure, None, "{line}: {}", a.status);
    }
    let out = folder.join("out");
    a.execute(&format!(
        "operandi.pass.render combinations:true folder:{{{}}}",
        out.display()
    ));
    run_batch(&mut a, &ctx);
    assert!(out.join("Render_Left + High.png").exists(), "{}", a.status);
    assert_eq!(a.render.history.pass_names(), ["Left + High"]);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn the_panel_draws_both_views_and_both_orientations() {
    let (mut a, ctx, folder) = app("panel");
    // Empty first: it explains what to do.
    a.execute("operandi.panel.show kind:{Render Passes}");
    assert_eq!(a.last_failure, None, "{}", a.status);
    draw(&mut a, &ctx, Vec2::new(1000., 700.), vec![]);
    with_passes(&mut a);
    a.execute("operandi.pass.activate pass:Left");
    for (combos, rows, highlight) in [
        (false, false, false),
        (false, true, true),
        (true, false, false),
    ] {
        a.passes_ui.view = if combos {
            crate::pass_list_ui::PassView::Combinations
        } else {
            crate::pass_list_ui::PassView::Table
        };
        a.passes_ui.as_rows = rows;
        a.passes_ui.highlight = highlight;
        for _ in 0..2 {
            draw(&mut a, &ctx, Vec2::new(1000., 700.), vec![]);
        }
    }
    a.passes_ui.view = crate::pass_list_ui::PassView::Table;
    a.passes_ui.filter = "Right".into();
    a.passes_ui.differences_only = true;
    draw(&mut a, &ctx, Vec2::new(1000., 700.), vec![]);
    let _ = std::fs::remove_dir_all(folder);
}

/// The shot list renders through the same batch: each ticked shot enters
/// (its passes), every combination of several picked passes is its own
/// render named by the template, and the scene comes back as it was.
#[test]
fn shot_renders_enter_each_shot_and_name_files_from_the_template() {
    let (mut a, ctx, folder) = app("shots");
    let id = with_passes(&mut a);
    let x0 = a.editor.scene.item(id).unwrap().transform.translation.x;
    let out = folder.join("out");
    for line in [
        "operandi.shot.showGroup group:Looks",
        "operandi.shot.add code:SH010 frames:1",
        "operandi.shot.set shot:SH010 group:Looks passes:{Left|Right}",
        "operandi.shot.add code:SH020 frames:1",
        "operandi.shot.set shot:SH020 render:false",
    ] {
        a.execute(line);
        assert_eq!(a.last_failure, None, "{line}: {}", a.status);
    }
    let steps = a.editor.history.undo.len();
    a.execute(&format!(
        "operandi.shot.render folder:{{{}}}",
        out.display()
    ));
    assert_eq!(a.last_failure, None, "{}", a.status);
    run_batch(&mut a, &ctx);
    assert!(a.status.starts_with("Rendered 2 pictures"), "{}", a.status);
    assert!(out.join("SH010_Left_0001.png").exists());
    assert!(out.join("SH010_Right_0001.png").exists());
    assert!(!out.join("SH020_0001.png").exists(), "Render unticked");
    let slots = &a.render.history.slots;
    assert_eq!(slots[0].pass.as_deref(), Some("SH010_Right"));
    let (_, _, px) = a.shown_raw_pixels().unwrap();
    assert!(
        (px[0] - 3.0).abs() < 1e-3,
        "the last render is Right: {}",
        px[0]
    );
    // Back as it was: no shot entered, the box in place, no new step.
    assert!(a.editor.scene.shots.active.is_none());
    assert_eq!(a.editor.scene.item(id).unwrap().transform.translation.x, x0);
    assert_eq!(a.editor.history.undo.len(), steps);
    let _ = std::fs::remove_dir_all(folder);
}

/// What `noting` rendered, in order.
static PICTURES: std::sync::Mutex<Vec<f32>> = std::sync::Mutex::new(Vec::new());

/// `fake`, noting each picture's value.
fn noting(
    meshes: &[RenderMesh],
    s: &Settings,
    base: Option<Vec<f32>>,
    control: &RenderControl,
) -> operandi_core::Result<Image> {
    let image = fake(meshes, s, base, control)?;
    PICTURES.lock().unwrap().push(image.rgba[0].round());
    Ok(image)
}

/// Each shot renders with the action it picks, on every frame, and
/// afterwards the actor plays what it played.
#[test]
fn shot_renders_play_each_shots_action() {
    let (mut a, ctx, folder) = app("shot-actions");
    a.render.set_renderer(noting, folder.join("cache"));
    let id = a.editor.scene.active().unwrap().id;
    let actor = a.editor.new_actor("Robot", &[id], &[]).unwrap();
    let mut actions = Vec::new();
    for (name, x) in [("Walk", 1), ("Wave", -2), ("Idle", 5)] {
        actions.push(a.editor.new_action(name, false).unwrap());
        for (frame, x) in [(1, x), (2, 2 * x)] {
            for line in [
                format!("operandi.time.set frame:{frame}"),
                format!("transform.channel name:pos.X value:{x} item:{id}"),
                format!("operandi.key.set channels:{id}:pos.X"),
            ] {
                a.execute(&line);
                assert_eq!(a.last_failure, None, "{line}: {}", a.status);
            }
        }
    }
    let out = folder.join("out");
    for line in [
        "operandi.shot.add code:SH010 frames:1-2".to_owned(),
        "operandi.shot.set shot:SH010 actor:Robot action:Walk".into(),
        "operandi.shot.add code:SH020 frames:1-2".into(),
        "operandi.shot.set shot:SH020 actor:Robot action:Wave".into(),
        // Entered with one action, then another picked by hand.
        "operandi.shot.enter shot:SH020".into(),
        format!("operandi.action.activate action:{}", actions[2]),
    ] {
        a.execute(&line);
        assert_eq!(a.last_failure, None, "{line}: {}", a.status);
    }
    let (steps, before) = (a.editor.history.undo.len(), a.editor.scene.clone());
    a.execute(&format!(
        "operandi.shot.render folder:{{{}}}",
        out.display()
    ));
    run_batch(&mut a, &ctx);
    assert!(a.status.starts_with("Rendered 4 pictures"), "{}", a.status);
    for name in ["SH010_0001", "SH010_0002", "SH020_0001", "SH020_0002"] {
        assert!(out.join(format!("{name}.png")).exists(), "{name}");
    }
    let seen = PICTURES.lock().unwrap().clone();
    assert_eq!(seen, [1., 2., -2., -4.], "Walk, then Wave");
    let playing = &a.editor.scene.animation.actors;
    assert_eq!(playing.actor(actor).unwrap().active, Some(actions[2]));
    assert_eq!(a.editor.scene, before);
    assert_eq!(a.editor.history.undo.len(), steps);
    let _ = std::fs::remove_dir_all(folder);
}
