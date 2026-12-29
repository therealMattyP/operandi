//! Simulated points draw with the scene's depth (particle_gpu.rs): a
//! surface in front of them hides them, one behind doesn't (#1690).
use crate::camera::View;
use crate::*;

/// A horizontal 40 m square at height `y`, filling the Top view.
fn sheet(y: f64) -> operandi_core::Mesh {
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

/// The Top view's picture of a 0.4 m block of sand around y = 1 at frame 6,
/// with a sheet at `sheet_y`; `shown` is the sand's eye.
fn picture(sheet_y: f64, shown: bool) -> Option<Vec<u8>> {
    let state = crate::performance_tests::headless_gpu()?;
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = Operandi::empty();
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh = sheet(sheet_y).into();
    a.run(Command::NewMesh);
    let sand = a.editor.scene.active().unwrap().id;
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(DVec3::new(0., 1., 0.), DVec3::splat(0.4))
            .unwrap()
            .into();
    a.run_command_line("operandi.physics.continuum.make type:sand");
    a.run_command_line("operandi.physics.continuum.set attr:domainMargin value:0.3");
    a.run_command_line("operandi.physics.simulate frame:6");
    a.run_command_line("operandi.time.set frame:6");
    a.editor.scene.selection.item = None;
    if !shown {
        let index = a.editor.scene.items.iter().position(|i| i.id == sand);
        a.editor.scene.items[index.unwrap()].visible = false;
    }
    a.display.settings.drawing.grid = false;
    a.display.settings.drawing.grid_axes = false;
    // Only the points differ, not the items' origin crosses.
    a.display.settings.drawing.locators = false;
    a.camera.view = View::Top;
    a.camera.target = DVec3::ZERO;
    a.camera.distance = 3.;
    for _ in 0..3 {
        crate::tests::draw(&mut a, &ctx, vec2(600., 400.), vec![]);
    }
    assert!(
        a.editor.scene.particle_points.get(sand).is_some(),
        "the sand is simulated"
    );
    let views = a.viewport_gpu.as_ref().unwrap().read_views();
    views
        .into_iter()
        .max_by_key(|(_, [w, h], _)| w * h)
        .map(|(_, _, rgba)| rgba)
}

fn changed(a: &[u8], b: &[u8]) -> usize {
    a.chunks(4)
        .zip(b.chunks(4))
        .filter(|(p, q)| p.iter().zip(*q).any(|(x, y)| x.abs_diff(*y) > 2))
        .count()
}

#[test]
fn a_surface_in_front_hides_simulated_points() {
    let Some(behind_off) = picture(-1., false) else {
        eprintln!("skipped: no graphics device");
        return;
    };
    let behind_on = picture(-1., true).unwrap();
    let pixels = behind_on.len() / 4;
    let n = changed(&behind_off, &behind_on);
    assert!(
        n > pixels / 200,
        "sand over a sheet shows ({n} of {pixels})"
    );
    let front_off = picture(2., false).unwrap();
    let front_on = picture(2., true).unwrap();
    assert_eq!(
        changed(&front_off, &front_on),
        0,
        "a sheet above the sand hides it"
    );
}
