//! Opt-in probe: what one step of dragging a falloff costs when a Mesh
//! Stack re-runs a Polygon Bevel on a dense grid under that falloff (a
//! tester's scene, 2026-12-09). Run:
//! `cargo test --release --locked --workspace -- stack_falloff_drag_probe:: --ignored --nocapture`
//! `OPERANDI_PROBE_GRID` sets the grid's side in polygons (default 100);
//! `OPERANDI_PROBE_GROUP=1` turns Group Polygons on (one big region).
use crate::mesh_stack_tools::{add, add_falloff, with_base};
use glam::DVec3;
use operandi_core::meshop_tool_chain::FalloffEdit;
use operandi_core::*;
use serde_json::json;
use std::time::Instant;

/// Drag steps timed per run.
const STEPS: usize = 20;

fn grid(n: u32) -> Mesh {
    let mut mesh = Mesh::default();
    for j in 0..=n {
        for i in 0..=n {
            mesh.vertices
                .push(DVec3::new(i as f64 * 0.1, 0., j as f64 * 0.1));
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

fn ball(n: u32, step: usize) -> Falloff {
    let side = n as f64 * 0.1;
    Falloff::Radial(RadialFalloff {
        center: DVec3::new(side * 0.3 + step as f64 * 0.02, 0., side * 0.5),
        size: DVec3::splat(side * 0.35),
        ..Default::default()
    })
}

fn ms(f: impl FnOnce()) -> f64 {
    let t = Instant::now();
    f();
    t.elapsed().as_secs_f64() * 1e3
}

#[test]
#[ignore = "timing probe; see the file header"]
fn bevel_under_a_dragged_falloff() {
    let n: u32 = std::env::var("OPERANDI_PROBE_GRID")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(100);
    let group = std::env::var_os("OPERANDI_PROBE_GROUP").is_some();
    let (mut e, item) = with_base(grid(n));
    let op = add(
        &mut e,
        item,
        "poly.bevel.item",
        json!({ "shift": 0.52, "group": group }),
    );
    let falloff = add_falloff(&mut e, op, ball(n, 0));
    let result = |e: &Editor| {
        e.mesh_stack
            .current(&e.scene, e.scene.item(item).unwrap())
            .unwrap()
    };
    let first = result(&e);
    assert!(
        first
            .statuses
            .iter()
            .all(|s| *s == mesh_stack::OpStatus::Ok)
    );
    let (mut command, mut run, mut display) = (0., 0., 0.);
    for step in 1..=STEPS {
        let layers = ShapeWeights::new(ball(n, step), Vec::new()).unwrap();
        command += ms(|| {
            e.dispatch(Command::MeshOpFalloff(Box::new(FalloffEdit::Set {
                falloff,
                layers,
            })))
            .unwrap()
        });
        run += ms(|| {
            std::hint::black_box(result(&e));
        });
        display += ms(|| {
            std::hint::black_box(e.evaluated_display());
        });
    }
    let k = STEPS as f64;
    println!(
        "STACK DRAG: group {group}, {} polygons in, {} out: command {:.2} ms, stack run {:.2} ms, display scene {:.2} ms per step",
        n * n,
        first.mesh.faces.len(),
        command / k,
        run / k,
        display / k
    );
}
