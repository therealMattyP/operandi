//! Gaussian Splats draw in the viewport (splat_gpu.rs), a mesh in front
//! hides them (the shader tests the scene's depth), and the cleanup hides
//! splats without touching the file.
use crate::camera::View;
use crate::*;
use operandi_core::channels::{self, Target};
use operandi_core::item_list::AddItemKind;

/// A 40 m square floor at height `y`, filling the view.
fn floor(y: f64) -> operandi_core::Mesh {
    let mut mesh = operandi_core::Mesh::default();
    for (x, z) in [(-20., -20.), (20., -20.), (20., 20.), (-20., 20.)] {
        mesh.vertices.push(DVec3::new(x, y, z));
    }
    mesh.faces.push(Face {
        vertices: vec![0, 3, 2, 1],
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    });
    mesh
}

/// A 3DGS file: a 21 x 21 grid of red splats in the XZ plane, 1 m across
/// (written with Y up, so no axis flip is needed).
fn capture() -> std::path::PathBuf {
    let names = [
        "x", "y", "z", "f_dc_0", "f_dc_1", "f_dc_2", "opacity", "scale_0", "scale_1", "scale_2",
        "rot_0", "rot_1", "rot_2", "rot_3",
    ];
    let mut bytes = format!(
        "ply\nformat binary_little_endian 1.0\nelement vertex {}\n",
        21 * 21
    );
    for n in names {
        bytes += &format!("property float {n}\n");
    }
    bytes += "end_header\n";
    let mut bytes = bytes.into_bytes();
    let dc = |c: f32| (c - 0.5) / operandi_core::splat_cloud::SH_C0;
    for i in 0..21 {
        for j in 0..21 {
            let v = [
                -0.5 + i as f32 * 0.05,
                0.0,
                -0.5 + j as f32 * 0.05,
                dc(0.9),
                dc(0.1),
                dc(0.1),
                4.0, // opacity ~0.98
                (0.04f32).ln(),
                (0.001f32).ln(),
                (0.04f32).ln(),
                1.0,
                0.0,
                0.0,
                0.0,
            ];
            for f in v {
                bytes.extend_from_slice(&f.to_le_bytes());
            }
        }
    }
    let dir = std::env::temp_dir().join(format!("operandi-splat-draw-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("grid.ply");
    std::fs::write(&path, bytes).unwrap();
    path
}

/// The Top view's picture of a floor at `y`, with or without the splat
/// grid at the origin; `hide` sets Hide Below Opacity to 100 %.
fn picture(y: f64, splats: bool, hide: bool) -> Option<Vec<u8>> {
    let state = crate::performance_tests::headless_gpu()?;
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = Operandi::empty();
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh = floor(y).into();
    if splats {
        a.run(Command::AddItem(AddItemKind::Splats));
        let id = a.editor.scene.selection.item.unwrap();
        let t = Target::Item(id);
        let file = capture();
        channels::set(&mut a.editor, t, "gsFile", file.to_str().unwrap()).unwrap();
        channels::set(&mut a.editor, t, "gsFlipAxes", "false").unwrap();
        if hide {
            channels::set(&mut a.editor, t, "gsAlphaMin", "1").unwrap();
        }
        // Unselected, so only the splats differ, not their box.
        a.editor.scene.selection.item = None;
        let s = a.editor.scene.item(id).unwrap().splats.clone().unwrap();
        let state = a.splat_clouds.get_blocking(&s.source_key());
        assert!(
            matches!(state, Some(crate::splat_cache::SplatState::Ready(_))),
            "the capture reads"
        );
    }
    a.display.settings.drawing.grid = false;
    a.display.settings.drawing.grid_axes = false;
    a.camera.view = View::Top;
    a.camera.target = DVec3::ZERO;
    a.camera.distance = 3.;
    for _ in 0..3 {
        crate::tests::draw(&mut a, &ctx, vec2(600., 400.), vec![]);
    }
    let views = a.viewport_gpu.as_ref().unwrap().read_views();
    views
        .into_iter()
        .max_by_key(|(_, [w, h], _)| w * h)
        .map(|(_, _, rgba)| rgba)
}

/// Pixels that differ, and how many of those are clearly red.
fn changed(a: &[u8], b: &[u8]) -> (usize, usize) {
    let mut n = 0;
    let mut red = 0;
    for (p, q) in a.chunks(4).zip(b.chunks(4)) {
        if p.iter().zip(q).any(|(x, y)| x.abs_diff(*y) > 2) {
            n += 1;
            if q[0] > q[1].saturating_add(60) && q[0] > q[2].saturating_add(60) {
                red += 1;
            }
        }
    }
    (n, red)
}

#[test]
fn splats_draw_over_geometry_behind_and_hide_behind_geometry_in_front() {
    let Some(behind_off) = picture(-1., false, false) else {
        eprintln!("skipped: no graphics device");
        return;
    };
    let behind_on = picture(-1., true, false).unwrap();
    let pixels = behind_on.len() / 4;
    let (n, red) = changed(&behind_off, &behind_on);
    // The 1 m grid covers about a third of the 3 m-high view's height.
    assert!(n > pixels / 20, "the splats should show ({n} of {pixels})");
    assert!(red > n / 2, "and be red ({red} of {n})");
    let front_off = picture(1., false, false).unwrap();
    let front_on = picture(1., true, false).unwrap();
    assert_eq!(
        changed(&front_off, &front_on).0,
        0,
        "the floor above the splats should hide them"
    );
    // Hide Below Opacity 100 % hides every splat.
    let hidden = picture(-1., true, true).unwrap();
    assert_eq!(changed(&behind_off, &hidden).0, 0);
}
