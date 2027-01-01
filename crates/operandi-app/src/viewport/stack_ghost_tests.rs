//! The Mesh Stack's Shade ghost from the graphics card: the fill the egui
//! shape gave, past the 100,000 polygons that stopped at.
use super::*;
use crate::view::camera::View;
use crate::viewport::falloff_marks_gpu::tests::{SIZE, differing, picture, view};
use crate::viewport::falloff_weights::tests::app;
use crate::viewport_preferences::GhostStyle;
use glam::{DMat4, DQuat, DVec3};
use operandi_core::mesh_stack_editor::OpRow;

/// A wavy sheet of `side` x `side` polygons, so some face the eye and some
/// don't, with one dented polygon of five corners over it.
fn wavy(side: u32) -> (Operandi, Shared<Mesh>) {
    let mut a = app(side);
    a.run(Command::SpatialFalloff(None));
    let mesh = &mut a.editor.scene.active_mut().unwrap().mesh;
    for p in &mut mesh.vertices {
        p.y = 0.2 * (p.x * 9.).sin() * (p.z * 7.).cos();
    }
    let first = mesh.vertices.len() as u32;
    // Its second triangle alone faces the other way.
    for (x, z) in [(0., 0.), (-0.3, 0.3), (0., 0.1), (0.3, 0.3), (0.2, -0.2)] {
        mesh.vertices.push(DVec3::new(x, 0.4, z));
    }
    let mut dented = mesh.faces[0].clone();
    dented.vertices = (first..first + 5).collect();
    mesh.faces.push(dented);
    let shared = mesh.shared().clone();
    a.viewport_preferences.ghost_style = GhostStyle::Shade;
    (a, shared)
}

/// The same fill, still, mirrored and squashed, in perspective and flat
/// views.
#[test]
fn the_card_fills_the_same_polygons() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        return;
    };
    let (mut a, mesh) = wavy(40);
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state.clone()));
    a.camera.distance = 1.6;
    let turned = DQuat::from_rotation_x(0.3) * DQuat::from_rotation_y(0.5);
    let worlds = [
        DVec3::ONE,
        DVec3::new(1., -1., 1.),
        DVec3::new(1., 0.3, 1.5),
    ]
    .map(|scale| DMat4::from_scale_rotation_translation(scale, turned, DVec3::splat(0.1)));
    for (kind, ppp) in [
        (View::Perspective, 1.),
        (View::Top, 1.),
        (View::Front, 1.),
        (View::Perspective, 2.),
    ] {
        a.camera.view = kind;
        for (k, &world) in worlds.iter().enumerate() {
            let shape = picture(&state, ppp, |p| {
                a.paint_stack_ghost(&p.with_clip_rect(view()), view(), world, &mesh);
            });
            let card = picture(&state, ppp, |p| {
                let paint = a.ghost_paint(view(), world, &mesh).unwrap();
                p.add(egui_wgpu::Callback::new_paint_callback(view(), paint));
            });
            let (far, lit) = differing(&shape, &card, 1);
            println!("{kind:?} {ppp} placing {k}: {far} of {lit} pixels differ");
            if let Some(dir) = std::env::var_os("OPERANDI_GHOST_PICTURES") {
                for (way, pixels) in [("shape", &shape), ("card", &card)] {
                    let file = format!("ghost-{kind:?}-{ppp}-{k}-{way}.png");
                    let path = std::path::Path::new(&dir).join(file);
                    let colours = image::ColorType::Rgba8;
                    image::save_buffer(path, pixels, SIZE[0], SIZE[1], colours).unwrap();
                }
            }
            assert!(lit > 5_000, "{kind:?} {k} filled only {lit} pixels");
            // A pixel's middle right on an edge can fall to either side, and
            // cards round differently: 0.43% on an M1 Max, none on llvmpipe.
            assert!(far * 50 < lit, "{kind:?} {ppp} {k}: {far} of {lit} differ");
        }
    }
}

/// A picked lower row of a big mesh's stack shows the whole result, through
/// the card, and lets go of it after.
#[test]
fn a_big_stack_shows_its_whole_ghost() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        return;
    };
    let (mut a, _) = wavy(240);
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state.clone()));
    for _ in 0..2 {
        a.run(Command::MeshOpCreate("pmodel.triangulate.item".into()));
    }
    let item = a.editor.scene.active().unwrap();
    let (id, op) = (item.id, item.mesh_stack.as_ref().unwrap().ops[0].id);
    a.run(Command::MeshOpSelect(Some(OpRow {
        item: id,
        op: Some(op),
    })));
    let result = a.stack_ghost_mesh().expect("a lower row is picked").1;
    assert!(result.faces.len() > GHOST_FACE_BUDGET, "{}", a.status);

    a.camera.view = View::Top;
    a.camera.distance = 1.6;
    let whole = picture(&state, 1., |p| a.draw_stack_ghost(p, view()));
    let world = a.editor.scene.world_matrix(id).unwrap();
    let budget = picture(&state, 1., |p| {
        a.paint_stack_ghost(&p.with_clip_rect(view()), view(), world, &result);
    });
    let (whole, budget) = (
        differing(&whole, &whole, 0).1,
        differing(&budget, &budget, 0).1,
    );
    println!("{whole} pixels filled, {budget} by the first 100,000 polygons");
    assert!(whole * 10 > budget * 11, "{whole} pixels, {budget} before");

    a.viewport_preferences.ghost_style = GhostStyle::Hide;
    let hidden = picture(&state, 1., |p| a.draw_stack_ghost(p, view()));
    assert_eq!(differing(&hidden, &hidden, 0).1, 0);
    assert!(!a.stack_ghost_memo.holds_a_mesh());
}

/// Times a frame's share of this on the processor. Run by hand with
/// `--ignored --nocapture`.
#[test]
#[ignore = "timing, by hand"]
fn stack_ghost_speed() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        return;
    };
    for side in [100, 316, 1_000] {
        let (mut a, mesh) = wavy(side);
        a.viewport_gpu = Some(gpu::ViewportGpu::new(state.clone()));
        a.camera.distance = 1.6;
        for card in [false, true] {
            let mut times = Vec::new();
            for _ in 0..5 {
                let start = std::time::Instant::now();
                picture(&state, 1., |p| {
                    if card {
                        let paint = a.ghost_paint(view(), DMat4::IDENTITY, &mesh).unwrap();
                        p.add(egui_wgpu::Callback::new_paint_callback(view(), paint));
                    } else {
                        a.paint_stack_ghost(p, view(), DMat4::IDENTITY, &mesh);
                    }
                });
                times.push(start.elapsed().as_secs_f64() * 1e3);
            }
            println!("{} polygons, card {card}: {times:.1?}", mesh.faces.len());
        }
    }
}
