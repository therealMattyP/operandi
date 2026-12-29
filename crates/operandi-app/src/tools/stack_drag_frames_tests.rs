//! Opt-in whole-frame probe of dragging a falloff under a Mesh Stack
//! Polygon Bevel on a dense grid (a tester's scene, 2026-12-09): each
//! frame sets the falloff as the handle drag does and draws, so a frame
//! holds the command, the stack run and the viewport's rebuild. Run:
//! `cargo test --release -p operandi-app stack_drag_frames -- --ignored --nocapture`
//! `OPERANDI_PROBE_GRID` sets the grid's side in polygons (default 100).
use crate::*;
use operandi_core::meshop_tool_chain::{FalloffEdit, FalloffKind};
use std::time::Instant;

/// Frames timed.
const FRAMES: usize = 20;
/// Distance between grid points, in metres.
const CELL: f64 = 0.1;

fn grid(n: u32) -> operandi_core::Mesh {
    let mut mesh = operandi_core::Mesh::default();
    for j in 0..=n {
        for i in 0..=n {
            mesh.vertices
                .push(DVec3::new(i as f64 * CELL, 0., j as f64 * CELL));
        }
    }
    for j in 0..n {
        for i in 0..n {
            let a = j * (n + 1) + i;
            mesh.faces.push(Face {
                vertices: vec![a, a + n + 1, a + n + 2, a + 1],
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

fn ball(n: u32, step: usize) -> operandi_core::Falloff {
    let side = n as f64 * CELL;
    operandi_core::Falloff::Radial(operandi_core::RadialFalloff {
        center: DVec3::new(side * 0.3 + step as f64 * 0.02, 0., side * 0.5),
        size: DVec3::splat(side * 0.35),
        ..Default::default()
    })
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}

#[test]
#[ignore = "opt-in whole-frame probe; see the file header"]
fn stack_drag_frames() {
    let n: u32 = std::env::var("OPERANDI_PROBE_GRID")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(100);
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    let item = a.editor.scene.active().unwrap().id;
    a.editor.scene.active_mut().unwrap().mesh = grid(n).into();
    a.run(Command::MeshOpCreate("poly.bevel.item".into()));
    let stack = a.editor.scene.item(item).unwrap().mesh_stack.as_ref();
    let op = operandi_core::mesh_stack_editor::OpRef {
        item,
        op: stack.unwrap().ops.last().unwrap().id,
    };
    let values = serde_json::json!({ "shift": 0.52, "group": false });
    a.run(Command::MeshOpSet {
        op,
        values: values.as_object().unwrap().clone(),
    });
    a.run(Command::MeshOpFalloff(Box::new(FalloffEdit::Add {
        op,
        kind: FalloffKind::Radial,
    })));
    let falloff = a.editor.scene.items.iter().rev().find(|i| i.is_falloff());
    let falloff = falloff.unwrap().id;
    let set = |a: &mut Operandi, step: usize| {
        let layers = operandi_core::ShapeWeights::new(ball(n, step), Vec::new()).unwrap();
        a.run(Command::MeshOpFalloff(Box::new(FalloffEdit::Set {
            falloff,
            layers,
        })));
    };
    set(&mut a, 0);
    a.force_resident = true;
    a.camera.view = crate::camera::View::Perspective;
    a.frame(false);
    let ctx = Context::default();
    theme::install(&ctx);
    let size = vec2(1440., 900.);
    for _ in 0..3 {
        crate::tests::draw(&mut a, &ctx, size, vec![]);
    }
    let out = a
        .editor
        .mesh_stack
        .current(&a.editor.scene, a.editor.scene.item(item).unwrap());
    let out = out.unwrap().mesh.faces.len();
    let mut still = 0.;
    for _ in 0..FRAMES {
        let t = Instant::now();
        crate::tests::draw(&mut a, &ctx, size, vec![]);
        still += ms(t);
    }
    let before = a.rebuild_totals();
    let (mut command, mut stack, mut draw) = (0., 0., 0.);
    for step in 1..=FRAMES {
        let t = Instant::now();
        set(&mut a, step);
        command += ms(t);
        // The stack alone (the frame below then finds it done).
        let t = Instant::now();
        std::hint::black_box(
            a.editor
                .mesh_stack
                .current(&a.editor.scene, a.editor.scene.item(item).unwrap()),
        );
        stack += ms(t);
        let t = Instant::now();
        crate::tests::draw(&mut a, &ctx, size, vec![]);
        draw += ms(t);
    }
    let k = FRAMES as f64;
    println!(
        "PERF stack_drag {} polygons in, {out} out: command {:.2} ms, stack run {:.2} ms, frame after {:.2} ms (still frame {:.2} ms); status {:?}",
        n * n,
        command / k,
        stack / k,
        draw / k,
        still / k,
        a.status
    );
    println!("PERF stack_drag rebuilds over {FRAMES} frames: {:?}", {
        let now = a.rebuild_totals();
        (
            now.gpu_meshes - before.gpu_meshes,
            now.patched_polygons - before.patched_polygons,
            now.subdivision_full - before.subdivision_full,
            now.picking - before.picking,
            now.topology - before.topology,
        )
    });
}
