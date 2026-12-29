//! What a frame of a talking head costs: a keyed Morph Influence per
//! expression on a head-sized mesh, split into reading the keys, adding up
//! the morphs, and the frame that draws the moved mesh, against one that
//! only turns the view (a tester's slow face, 2026-12-27). Synthetic: no
//! scene file is read.
//! `cargo test --release -p operandi-app morph_frames -- --ignored --nocapture`
use crate::perf_drags_tests::{Bench, ms, report};
use crate::*;
use operandi_core::evaluate::Purpose;
use operandi_core::meshop_morph_influence::{MorphInfluenceOp, add_morph_influence};
use operandi_core::subdivision::Toggle;

/// Rings and sides of the ball that stands in for the head: about the
/// tester's 35,000 triangles.
const SIDES: u32 = 132;
/// Frames timed per case.
const FRAMES: i64 = 15;

/// The app showing the ball with `morphs` keyed Morph Influences, each on
/// every point, drawn a few times.
fn head(morphs: i64, smooth: Option<Toggle>) -> Option<(Bench, Operandi)> {
    let state = crate::performance_tests::headless_gpu()?;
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
    a.editor.scene.new_mesh().unwrap();
    let mut mesh = operandi_core::globe_geometry(
        DVec3::ZERO,
        RadialParameters {
            radius: DVec3::ONE,
            sides: SIDES,
            segments: SIDES,
        },
    )
    .unwrap();
    for m in 0..morphs {
        let offset = |v: u32| {
            let wave = (f64::from(v) * 0.01 + m as f64).sin() * 0.002;
            DVec3::new(wave, -wave, wave * 0.5)
        };
        let values = (0..mesh.vertices.len() as u32)
            .map(|v| (v, offset(v)))
            .collect();
        (mesh.attributes.relative_morphs).insert(format!("m{m}"), values);
    }
    let item = a.editor.scene.items.last_mut().unwrap();
    item.mesh = mesh.into();
    let id = item.id;
    if let Some(kind) = smooth {
        a.run(Command::Mode(Mode::Polygon));
        a.run(Command::ToggleSubdivision(kind));
    }
    let rate = a.editor.scene.time.rate;
    for m in 0..morphs {
        let op = MorphInfluenceOp {
            map_name: format!("m{m}"),
            ..Default::default()
        };
        let keys: Vec<_> = (0..=FRAMES)
            .map(|f| (rate.tick_of(f), ((f + m) as f64 * 0.7).sin().abs()))
            .collect();
        add_morph_influence(&mut a.editor.scene, id, &op, None, &keys, &[]).unwrap();
    }
    a.run(Command::Mode(Mode::Item));
    a.editor.scene.select_item(None);
    a.execute("operandi.time.set frame:0");
    a.frame(false);
    for _ in 0..4 {
        b.frame(&mut a, vec![]);
        a.editor.mesh_stack.wait();
    }
    Some((b, a))
}

#[test]
#[ignore = "opt-in whole-frame timings; run in release with --nocapture"]
fn morph_frames() {
    let (tab, shift_tab) = (Some(Toggle::Subdivision), Some(Toggle::CatmullClark));
    for (morphs, smooth, kind) in [
        (1, None, ""),
        (50, None, ""),
        (200, None, ""),
        (1, tab, "_tab"),
        (1, shift_tab, "_shift_tab"),
        (200, tab, "_tab"),
        (200, shift_tab, "_shift_tab"),
    ] {
        let name = format!("morphs{morphs}{kind}");
        let (b, mut a) = head(morphs, smooth).expect("graphics device");
        let mut still: Vec<f64> = (0..FRAMES).map(|_| b.frame(&mut a, vec![])).collect();
        report(&format!("{name}/still_frame"), &mut still);
        // Turning the view draws the same mesh again: what is left of a
        // moved frame past this is the mesh made ready and sent.
        let mut turned: Vec<f64> = (0..FRAMES)
            .map(|_| {
                a.camera.yaw += 0.01;
                b.frame(&mut a, vec![])
            })
            .collect();
        report(&format!("{name}/turned_frame"), &mut turned);
        let (mut keys, mut shape, mut draw) = (Vec::new(), Vec::new(), Vec::new());
        for f in 1..=FRAMES {
            let t = std::time::Instant::now();
            a.execute(&format!("operandi.time.set frame:{f}"));
            keys.push(ms(t));
            // Made now and kept, so the frame below only draws it.
            let t = std::time::Instant::now();
            std::hint::black_box(a.editor.evaluated(Purpose::Final));
            shape.push(ms(t));
            draw.push(b.frame(&mut a, vec![]));
        }
        report(&format!("{name}/keys"), &mut keys);
        report(&format!("{name}/add_up"), &mut shape);
        report(&format!("{name}/moved_frame"), &mut draw);
    }
}
