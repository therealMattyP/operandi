//! Slim fill corners (fill_slim.rs, GPU memory review O4) draw exactly the
//! picture full corners do. Each scene is drawn twice on a real graphics
//! device, once with plain meshes slim and once with every fill full, and
//! the pictures compared; the slim run must also have sent fewer fill
//! bytes (or the same, where a scene keeps the mesh full).
use crate::view_display::{Style, TransparencyMode};
use crate::*;

/// `n` × `n` quads on a wave (smooth, or faceted when `smooth` is off).
fn wavy(n: u32, smooth: bool) -> operandi_core::Mesh {
    let mut mesh = operandi_core::Mesh::default();
    for j in 0..=n {
        for i in 0..=n {
            let (x, y) = (i as f64 / n as f64 - 0.5, j as f64 / n as f64 - 0.5);
            mesh.vertices
                .push(DVec3::new(x, y, 0.15 * (x * 9.).sin() * (y * 7.).cos()));
        }
    }
    for j in 0..n {
        for i in 0..n {
            let a = j * (n + 1) + i;
            mesh.faces.push(Face {
                vertices: vec![a, a + 1, a + n + 2, a + n + 1],
                uv: None,
                material: Default::default(),
                smooth,
                part: None,
                material_label: None,
            });
        }
    }
    mesh
}

type Setup = Box<dyn Fn(&mut Operandi)>;

/// At most one drawn pixel in this many may round differently.
const SHARE_CHANGED: usize = 200;

/// The first view's picture after `setup`, a few frames, then `later` and
/// a few more frames; with every fill full (`full`) or plain ones slim.
/// Also the fill bytes sent.
fn picture(
    smooth: bool,
    setup: &dyn Fn(&mut Operandi),
    later: &dyn Fn(&mut Operandi),
    full: bool,
) -> Option<(Vec<u8>, u64)> {
    let state = crate::performance_tests::headless_gpu()?;
    crate::graphics::fill_slim::set_full_only(full);
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = Operandi::empty();
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh = wavy(16, smooth).into();
    a.camera.view = crate::camera::View::Perspective;
    a.frame(false);
    a.camera.yaw += 0.4;
    a.camera.pitch -= 0.3;
    setup(&mut a);
    for _ in 0..3 {
        crate::tests::draw(&mut a, &ctx, vec2(600., 400.), vec![]);
    }
    later(&mut a);
    for _ in 0..3 {
        crate::tests::draw(&mut a, &ctx, vec2(600., 400.), vec![]);
    }
    crate::graphics::fill_slim::set_full_only(false);
    let gpu = a.viewport_gpu.as_ref().unwrap();
    let fill = gpu.sent_lists()[0].1;
    let rgba = gpu.read_views().into_iter().next()?.2;
    Some((rgba, fill))
}

#[test]
fn slim_fills_make_the_same_pictures() {
    let style = |s: Style| -> Setup {
        Box::new(move |a: &mut Operandi| {
            a.display.settings.active.style = s;
            a.display.settings.inactive.style = s;
        })
    };
    let nothing = || -> Setup { Box::new(|_: &mut Operandi| {}) };
    let polygons = |a: &mut Operandi| a.run(Command::Mode(Mode::Polygon));
    // (name, smooth, setup, later, goes slim)
    let scenes: Vec<(&str, bool, Setup, Setup, bool)> = vec![
        ("default style", true, nothing(), nothing(), true),
        ("faceted", false, nothing(), nothing(), true),
        ("shaded", true, style(Style::Shaded), nothing(), true),
        ("vertex map", true, style(Style::VertexMap), nothing(), true),
        ("gooch", false, style(Style::Gooch), nothing(), true),
        (
            "advanced, shadows",
            true,
            style(Style::Advanced),
            nothing(),
            true,
        ),
        (
            "item selected (outline)",
            true,
            Box::new(|a: &mut Operandi| a.run(Command::Mode(Mode::Item))),
            nothing(),
            true,
        ),
        (
            "see-through override",
            true,
            Box::new(|a: &mut Operandi| {
                a.display.settings.active.transparency.mode = TransparencyMode::Ghost;
            }),
            nothing(),
            true,
        ),
        (
            "polygons selected",
            true,
            Box::new(move |a: &mut Operandi| {
                polygons(a);
                a.editor.scene.selection.faces = vec![100, 101, 117, 5].into();
            }),
            nothing(),
            false,
        ),
        (
            "selected after drawing slim",
            true,
            Box::new(polygons),
            Box::new(|a: &mut Operandi| a.editor.scene.selection.faces = vec![3, 40, 41].into()),
            false,
        ),
    ];
    for (name, smooth, setup, later, goes_slim) in &scenes {
        let (Some((slim, slim_bytes)), Some((full, full_bytes))) = (
            picture(*smooth, setup.as_ref(), later.as_ref(), false),
            picture(*smooth, setup.as_ref(), later.as_ref(), true),
        ) else {
            println!("no graphics device");
            return;
        };
        assert_eq!(slim.len(), full.len(), "{name}");
        assert!(full.chunks(4).any(|p| p[3] > 0), "{name}: nothing drawn");
        // The packed normal is within about 3e-5 radians of the stored
        // one: a pixel whose lit colour sits on a rounding boundary can
        // round one step of 255 the other way, and nothing more.
        let most = slim.iter().zip(&full).map(|(p, q)| p.abs_diff(*q)).max();
        assert!(most <= Some(1), "{name}: pictures differ by {most:?}/255");
        let pixels = |rgba: &[u8]| rgba.chunks(4).filter(|p| p[3] > 0).count();
        let changed = slim
            .chunks(4)
            .zip(full.chunks(4))
            .filter(|(p, q)| p != q)
            .count();
        assert!(
            changed * SHARE_CHANGED < pixels(&full),
            "{name}: {changed} of {} pixels changed",
            pixels(&full)
        );
        if *goes_slim {
            assert!(
                slim_bytes * 2 < full_bytes,
                "{name}: sent {slim_bytes} fill bytes slim, {full_bytes} full"
            );
        } else {
            // Full from the start, or slim until a selection needed more
            // (then uploaded whole again, full).
            assert!(slim_bytes >= full_bytes, "{name}: kept full");
        }
    }
}
