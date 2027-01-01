//! A 3D view drawn by a kit's `live_command` (storm_view.rs,
//! operandi_core::kits::kit_live_command), with the example kit
//! `dot_render` and its real Python.
use crate::kits::kit_tutorial_tests::{
    KitApp, app_with_kit, kit_table_and_python_turns, run_python,
};
use crate::render::preview_by_command_tests::{WAIT, example, kit_with};
use crate::storm_gpu::STRETCHED;
use crate::tests::draw;
use crate::*;
use std::path::Path;
use std::time::{Duration, Instant};

const SIZE: Vec2 = Vec2::new(800., 600.);
const DRAW_DOTS: &str = "operandi.view.hydra on:true renderer:dot_render.dots";

/// The app with a box in view, drawn by the kit in `kit`.
fn app(tag: &str, kit: &Path) -> (KitApp, Context) {
    let mut a = app_with_kit("dot_render", tag, kit);
    operandi_python::kit_jobs::own_posts("dot_render");
    add_box(&mut a, DVec3::ZERO, DVec3::ONE);
    a.camera.view = crate::camera::View::Perspective;
    let ctx = Context::default();
    for _ in 0..2 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    a.execute(DRAW_DOTS);
    assert!(a.storm_on(a.active_view), "{}", a.status);
    assert_eq!(a.status, "Shading style: Dots");
    (a, ctx)
}

fn add_box(a: &mut Operandi, centre: DVec3, size: DVec3) {
    a.execute("mesh.new");
    let mesh = operandi_core::Mesh::box_mesh(centre, size, 0).unwrap();
    a.editor.scene.active_mut().unwrap().mesh = mesh.into();
}

/// The app's frames until `done`.
fn until(a: &mut Operandi, ctx: &Context, what: &str, done: impl Fn(&Operandi) -> bool) {
    let end = Instant::now() + WAIT;
    while !done(a) {
        let why = a.storm_views.stopped(a.active_view);
        assert!(
            Instant::now() < end,
            "timed out waiting for {what}: {why:?}"
        );
        a.python_frame(ctx);
        draw(a, ctx, SIZE, vec![]);
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// How many pixels of the view's picture the kit drew.
fn drawn(a: &Operandi) -> usize {
    let picture = a.storm_views.picture(a.active_view);
    picture.map_or(0, |p| p.rgba.chunks(4).filter(|c| c[3] > 0).count())
}

#[test]
fn a_view_follows_the_camera_edits_and_settings() {
    let _turns = kit_table_and_python_turns();
    let (mut a, ctx) = app("viewcmd-ok", &example());
    until(&mut a, &ctx, "the picture", |a| drawn(a) > 0);
    let small = drawn(&a);
    assert!((9..=8 * 9).contains(&small), "eight dots of 3 x 3: {small}");
    let depth = a.storm_views.picture(a.active_view).unwrap().depth.clone();
    assert!(depth.is_some(), "the kit's distances hide the wire behind");
    let first = a.storm_views.picture(a.active_view).unwrap().rgba.clone();
    a.camera.yaw += 0.3;
    until(&mut a, &ctx, "the turned view", |a| {
        a.storm_views.picture(a.active_view).unwrap().rgba != first
    });
    let id = "dot_render.dots";
    a.execute(&format!(
        "operandi.render.rendererSetting renderer:{id} key:size value:9"
    ));
    until(&mut a, &ctx, "bigger dots", |a| drawn(a) > small * 4);
    let one_box = drawn(&a);
    add_box(&mut a, DVec3::new(0.3, 0.2, 0.1), DVec3::ONE * 0.5);
    until(&mut a, &ctx, "the second box", |a| drawn(a) > one_box);
    let r = &a.editor.scene.render.renderer;
    assert_ne!(r, id, "F9's renderer stays as it was");
    // Another shading style takes the view back.
    a.execute("view3d.shadingStyle Shaded");
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(!a.storm_on(a.active_view));
}

/// A live command that shows one 4 x 3 half red, half clear picture file.
fn file_picture(tag: &str) -> std::path::PathBuf {
    let code = r#"
def drawLive(session):
    live = operandi.live_session(session)
    def follow():
        while not live.ended:
            if live.orders(wait=0.1) and live.scene and live.view:
                with open(os.path.join(os.path.dirname(__file__), "red.png"), "rb") as f:
                    red = f.read()
                name = os.path.join(live.folder, "red.png")
                with open(name + ".tmp", "wb") as t:
                    t.write(red)
                os.replace(name + ".tmp", name)
                live.show_file("red.png", finished=True)
    threading.Thread(target=follow, daemon=True).start()
"#;
    let kit = kit_with(tag, code);
    let red = image::RgbaImage::from_fn(4, 3, |x, _| {
        image::Rgba(if x < 2 { [255, 0, 0, 255] } else { [0; 4] })
    });
    red.save(kit.join("python/dot_render/red.png")).unwrap();
    kit
}

/// A saved picture has no distances: Operandi's own surfaces decide what
/// the view's wire and handles hide behind.
#[test]
fn a_picture_file_fills_the_view_over_operandis_own_depth() {
    let _turns = kit_table_and_python_turns();
    let (mut a, ctx) = app("viewcmd-file", &file_picture("viewcmd-file"));
    let gpu = crate::performance_tests::headless_gpu();
    a.viewport_gpu = gpu.map(crate::gpu::ViewportGpu::new);
    until(&mut a, &ctx, "the picture", |a| drawn(a) == 6);
    let view = a.active_view;
    let picture = a.storm_views.picture(view).unwrap();
    assert!(picture.depth.is_none());
    assert_eq!(picture.pixel_size, STRETCHED);
    if a.viewport_gpu.is_none() {
        eprintln!("the drawn view not checked: no graphics device");
        return;
    }
    draw(&mut a, &ctx, SIZE, vec![]);
    let ([w, h], shown) = a.viewport_gpu.as_ref().unwrap().read_view(view).unwrap();
    let at = |x: u32, y: u32| shown.as_chunks::<4>().0[(y * w + x) as usize];
    let red = [255, 0, 0, 255];
    assert_eq!(at(w / 2 - w / 20, 5), red, "stretched to the middle");
    assert_eq!(at(5, h - 5), red, "and to the bottom corner");
    assert_ne!(at(w - 5, 5), red, "clear: the view's background");
}

#[test]
fn a_kit_that_stops_says_why_and_restarts() {
    let _turns = kit_table_and_python_turns();
    let code = r#"
runs = 0
def drawLive(session):
    global runs
    runs += 1
    if runs == 1:
        raise operandi.CommandError("Dots is out of ink")
"#;
    let (mut a, ctx) = app("viewcmd-stop", &kit_with("viewcmd-stop", code));
    let view = a.active_view;
    until(&mut a, &ctx, "the error", |a| {
        a.storm_views.stopped(view).is_some()
    });
    let why = a.storm_views.stopped(view).unwrap();
    assert_eq!(why, "Dots: Dots is out of ink");
    assert!(a.storm_on(view), "the view stays, saying why");
    a.restart_storm(view);
    a.python_frame(&ctx);
    run_python(&mut a);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(a.storm_views.stopped(view).is_none());
    assert!(a.storm_views.running(view));
    // Its kit goes: so does the picture, and the view is as before.
    a.execute("operandi.kit.disable id:dot_render");
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(!a.storm_on(view));
}
