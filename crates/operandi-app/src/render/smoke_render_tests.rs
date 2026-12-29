//! Simulated smoke and fire reach the renderer.
#![cfg(feature = "physics")]
use crate::tests::{box_app, draw};
use crate::*;
use std::sync::atomic::{AtomicUsize, Ordering};

/// How many volumes the stand-in render was given.
static VOLUMES: AtomicUsize = AtomicUsize::new(usize::MAX);

/// A simulated Smoke Domain has no file of its own in the document: only
/// the evaluated scene names its current frame. Renders took the
/// document's, so the fire the viewport shows was missing from them.
#[test]
fn a_simulated_fire_is_in_the_render() {
    let mut a = box_app();
    a.camera.view = crate::camera::View::Perspective;
    let ctx = egui::Context::default();
    for _ in 0..2 {
        draw(&mut a, &ctx, Vec2::new(800., 600.), vec![]);
    }
    let burner = a.editor.scene.selected_items()[0];
    let mut run = |line: &str| {
        operandi_core::command_line::run_line(&mut a.editor, line)
            .expect("a command")
            .unwrap_or_else(|e| panic!("{line}: {e}"));
        a.editor.scene.smoke_domains().next().map(|i| i.id)
    };
    let domain = run(&format!(
        "operandi.physics.smoke.source item:{burner} type:fire"
    ))
    .expect("a domain comes with the source");
    run(&format!(
        "operandi.physics.smoke.set item:{domain} attr:voxelSize value:0.2"
    ));
    run("operandi.physics.simulate frame:6");
    let frame = a.editor.scene.time.rate.tick_of(5);
    a.editor.set_current_time(frame, false).unwrap();
    let folder = std::env::temp_dir().join(format!("operandi-fire-{}", std::process::id()));
    a.render.set_renderer(
        |_, settings, _, _| {
            VOLUMES.store(settings.volumes.len(), Ordering::SeqCst);
            Err("looked at the volumes".into())
        },
        folder,
    );
    a.start_render(&ctx);
    assert!(a.render.busy(), "{}", a.status);
    while a.render.busy() {
        std::thread::sleep(std::time::Duration::from_millis(5));
        a.poll_render(&ctx);
    }
    assert_eq!(VOLUMES.load(Ordering::SeqCst), 1, "the fire's volume");
}
