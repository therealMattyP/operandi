//! Opt-in probe: what a face with many Morph Influences costs per frame
//! (a tester's slow talking head, 2026-12-27). Run in release:
//! `cargo test --release --locked -p operandi-core --test all morph_influence_speed_probe:: -- --ignored --nocapture`
//! `OPERANDI_PROBE_SIDE` sets the grid's side in points (default 132, a
//! head of 17,424 points).
use crate::mesh_stack_tools::with_base;
use glam::DVec3;
use operandi_core::evaluate::Purpose;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::meshop_morph_influence::{MorphInfluenceOp, add_morph_influence};
use operandi_core::*;
use std::collections::BTreeMap;
use std::time::Instant;

/// Frames timed per case.
const FRAMES: i64 = 12;
/// One point in this many has a value in a "local" morph (a brow, a lip).
const LOCAL: u32 = 10;

fn grid(side: u32) -> Mesh {
    let vertices = (0..side * side)
        .map(|i| DVec3::new((i % side) as f64 * 0.01, 0., (i / side) as f64 * 0.01))
        .collect();
    let faces: Vec<Face> = (0..side - 1)
        .flat_map(|r| (0..side - 1).map(move |c| r * side + c))
        .map(|a| Face {
            vertices: vec![a, a + side, a + side + 1, a + 1],
            uv: None,
            material: "Default".into(),
            smooth: true,
            part: None,
            material_label: None,
        })
        .collect();
    Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
}

/// `count` morphs on the grid, each keyed on every frame. `local`: each
/// holds a run of a tenth of the points instead of all of them. `used`:
/// how many have a strength other than 0.
fn scene(side: u32, count: u32, local: bool, used: u32) -> (Editor, u64, Vec<u64>) {
    let points = side * side;
    let mut mesh = grid(side);
    for m in 0..count {
        let (from, len) = if local {
            (m * 997 % (points - points / LOCAL), points / LOCAL)
        } else {
            (0, points)
        };
        let values: BTreeMap<u32, DVec3> = (from..from + len)
            .map(|v| {
                let wave = f64::from(v * (m + 1) % 97) * 1e-6;
                (v, DVec3::new(wave, wave * 2., -wave))
            })
            .collect();
        mesh.attributes
            .relative_morphs
            .insert(format!("m{m}"), values);
    }
    let (mut e, item) = with_base(mesh);
    let rate = e.scene.time.rate;
    let ops = (0..count)
        .map(|m| {
            let on = if m < used { 1. } else { 0. };
            let keys: Vec<_> = (0..=FRAMES)
                .map(|f| {
                    let wave = ((f + i64::from(m)) as f64 * 0.7).sin().abs();
                    (rate.tick_of(f), on * wave)
                })
                .collect();
            let op = MorphInfluenceOp {
                map_name: format!("m{m}"),
                ..Default::default()
            };
            add_morph_influence(&mut e.scene, item, &op, None, &keys, &[]).unwrap()
        })
        .collect();
    (e, item, ops)
}

fn ms(f: impl FnOnce()) -> f64 {
    let t = Instant::now();
    f();
    t.elapsed().as_secs_f64() * 1e3
}

/// Per frame of playback: reading the keys, then the shown scene.
fn play(e: &mut Editor) -> (f64, f64) {
    let rate = e.scene.time.rate;
    let (mut keys, mut shown) = (0., 0.);
    for f in 1..=FRAMES {
        keys += ms(|| e.set_current_time(rate.tick_of(f), false).unwrap());
        shown += ms(|| {
            std::hint::black_box(e.evaluated(Purpose::Final));
        });
    }
    (keys / FRAMES as f64, shown / FRAMES as f64)
}

/// Per step of dragging step `op`'s Strength: the command, then the shown
/// scene.
fn drag(e: &mut Editor, item: u64, op: u64) -> (f64, f64) {
    let (mut command, mut shown) = (0., 0.);
    for f in 1..=FRAMES {
        let mut values = serde_json::Map::new();
        values.insert("strength".into(), (0.05 * f as f64).into());
        command += ms(|| {
            e.dispatch(Command::MeshOpSet {
                op: OpRef { item, op },
                values,
            })
            .unwrap()
        });
        shown += ms(|| {
            std::hint::black_box(e.evaluated(Purpose::Final));
        });
    }
    (command / FRAMES as f64, shown / FRAMES as f64)
}

#[test]
#[ignore = "timing probe; see the file header"]
fn many_morph_influences() {
    let side: u32 = std::env::var("OPERANDI_PROBE_SIDE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(132);
    println!("{} points; ms per frame", side * side);
    for (label, local, share) in [
        ("every point, all used", false, 1),
        ("a tenth of the points, all used", true, 1),
        ("every point, 1 in 10 used", false, 10),
    ] {
        for count in [10, 50, 200, 500] {
            let (mut e, item, ops) = scene(side, count, local, count / share);
            e.evaluated(Purpose::Final);
            let (keys, shown) = play(&mut e);
            // Unkeyed, so the drag's values hold.
            e.scene.animation.channels.clear();
            e.evaluated(Purpose::Final);
            let first = drag(&mut e, item, ops[0]);
            let last = drag(&mut e, item, ops[ops.len() - 1]);
            println!(
                "{label:32} {count:4} morphs | play: keys {keys:7.2} + shape {shown:8.2} | drag \
                 first: command {:7.2} + shape {:8.2} | drag last: command {:7.2} + shape {:8.2}",
                first.0, first.1, last.0, last.1
            );
        }
    }
}
