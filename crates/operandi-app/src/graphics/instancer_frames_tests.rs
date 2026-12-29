//! Whole-frame timings with an Instancer (Leo, 2026-12-07: "Display mit
//! Instanzern ist etwas lahm"): still and orbit frames on a real headless
//! graphics device, with the copies as boxes and shaded, and the share of
//! the frame spent evaluating the copies on the CPU.
//! `cargo test --release -p operandi-app instancer_frames -- --ignored --nocapture`
//! (`OPERANDI_INSTANCER_COPIES`, default 4000; `OPERANDI_INSTANCER_SIDE`,
//! the prototype's quads per side, default 12; `OPERANDI_INSTANCER_FRAMES`,
//! frames per case, default 15).
use crate::perf_drags_tests::{Bench, report};
use crate::*;
use operandi_core::duplication::instance_lod::{InstanceLod, LodStyle};
use operandi_core::evaluate::Purpose;
use std::time::Instant;

fn env(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// A `side` × `side` quad grid bent into a dome, 0.8 m wide.
fn prototype(side: u32) -> operandi_core::Mesh {
    let row = side + 1;
    let mut mesh = operandi_core::Mesh {
        vertices: (0..row * row)
            .map(|i| {
                let (u, v) = (
                    f64::from(i % row) / f64::from(side) - 0.5,
                    f64::from(i / row) / f64::from(side) - 0.5,
                );
                DVec3::new(u * 0.8, 0.3 * (1. - 4. * (u * u + v * v)), v * 0.8)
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

#[test]
#[ignore = "opt-in whole-frame timings; run in release with --nocapture"]
fn instancer_frames() {
    let copies = env("OPERANDI_INSTANCER_COPIES", 4000);
    let side = env("OPERANDI_INSTANCER_SIDE", 12) as u32;
    // OPERANDI_INSTANCER_FRAMES: frames per case (more for a profiler).
    let frames = env("OPERANDI_INSTANCER_FRAMES", 15);
    let state = crate::performance_tests::headless_gpu().expect("graphics device");
    let ctx = Context::default();
    theme::install(&ctx);
    ctx.data_mut(|d| d.insert_temp(Id::new("simulation-scale"), 2f32));
    let b = Bench {
        ctx,
        device: state.device.clone(),
        size: vec2(1440., 900.),
    };
    let mut a = Operandi::empty();
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    a.camera.view = crate::camera::View::Perspective;
    b.frame(&mut a, vec![]);
    // A square of points 1 m apart, and the Instancer.
    let n = (copies as f64).sqrt().ceil() as usize;
    a.run(Command::NewMesh);
    let cloud = a.editor.scene.active().unwrap().id;
    a.editor.scene.item_mut(cloud).unwrap().mesh = operandi_core::Mesh {
        vertices: (0..copies)
            .map(|k| DVec3::new((k % n) as f64, 0., (k / n) as f64))
            .collect(),
        ..Default::default()
    }
    .into();
    a.run(Command::NewMesh);
    let proto = a.editor.scene.active().unwrap().id;
    a.editor.scene.item_mut(proto).unwrap().mesh = prototype(side).into();
    a.run(Command::AddItem(
        operandi_core::item_list::AddItemKind::Replicator,
    ));
    let rep = a.editor.scene.selection.item.unwrap();
    a.run(Command::SetReplicator {
        item: rep,
        settings: Box::new(operandi_core::replicator::Replicator {
            point_source: cloud,
            prototype: proto,
            ..Default::default()
        }),
    });
    a.run(Command::SelectItem(None));
    a.camera.target = DVec3::new(n as f64 / 2., 0., n as f64 / 2.);
    a.camera.distance = n as f64 * 1.2;
    a.camera.pitch = 0.6;
    let name = format!("instancer{copies}x{}", side * side);
    // The CPU evaluation of the copies alone.
    let mut eval: Vec<f64> = (0..10)
        .map(|_| {
            let t = Instant::now();
            std::hint::black_box(a.editor.evaluated(Purpose::Display { base_edit: None }));
            t.elapsed().as_secs_f64() * 1000.
        })
        .collect();
    report(&format!("{name}/evaluate_display"), &mut eval);
    use crate::view_display::ReplicatorDisplay as R;
    for (label, shown) in [("boxes", R::None), ("shaded", R::All)] {
        a.display.settings.drawing.replicators = shown;
        let t = Instant::now();
        b.frame(&mut a, vec![]);
        b.frame(&mut a, vec![]);
        println!(
            "PERF {name}/{label}/first_frames ms={:.1}",
            t.elapsed().as_secs_f64() * 1000.
        );
        let mut still: Vec<f64> = (0..frames).map(|_| b.frame(&mut a, vec![])).collect();
        report(&format!("{name}/{label}/still"), &mut still);
        let mut orbit: Vec<f64> = (0..frames)
            .map(|_| {
                a.camera.yaw += 0.05;
                b.frame(&mut a, vec![])
            })
            .collect();
        report(&format!("{name}/{label}/orbit"), &mut orbit);
    }
    // With viewport level of detail: boxes past 10 m.
    let mut s = a
        .editor
        .scene
        .item(rep)
        .unwrap()
        .replicator
        .as_deref()
        .unwrap()
        .clone();
    s.lod = InstanceLod {
        style: LodStyle::BoundingBox,
        distance: 10.,
        proxy: 0,
    };
    a.run(Command::SetReplicator {
        item: rep,
        settings: Box::new(s),
    });
    b.frame(&mut a, vec![]);
    let mut orbit: Vec<f64> = (0..frames)
        .map(|_| {
            a.camera.yaw += 0.05;
            b.frame(&mut a, vec![])
        })
        .collect();
    report(&format!("{name}/shaded_lod10/orbit"), &mut orbit);
}
