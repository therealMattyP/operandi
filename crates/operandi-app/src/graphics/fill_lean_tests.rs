//! The opaque fills' lean outputs (gpu.rs `vs_fill_lean` for a slim fill,
//! `vs_fill_uv` for a full one, `vs_fill_trim` for a full one in a view
//! that shows tints, `vs_fill_copy_inst` for a slim fill's Instancer
//! copies) draw what their full outputs drew.

use crate::*;

/// The first view's picture of a dense wavy grid (slim: nothing but
/// positions, normals and colours) after `setup`, with the lean outputs or
/// the full ones.
fn picture(setup: &dyn Fn(&mut Operandi), full: bool) -> Option<Vec<u8>> {
    let state = crate::performance_tests::headless_gpu()?;
    gpu::FULL_FILL_TRIAL.set(full);
    let made = gpu::ViewportGpu::new(state);
    gpu::FULL_FILL_TRIAL.set(false);
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = Operandi::empty();
    a.viewport_gpu = Some(made);
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh =
        crate::graphics::drawing_equivalence_tests::wavy(60).into();
    a.camera.view = crate::camera::View::Perspective;
    a.frame(false);
    a.camera.yaw += 0.4;
    a.camera.pitch -= 0.3;
    setup(&mut a);
    for _ in 0..3 {
        crate::tests::draw(&mut a, &ctx, vec2(900., 600.), vec![]);
    }
    let views = a.viewport_gpu.as_ref().unwrap().read_views();
    views.into_iter().next().map(|(_, _, rgba)| rgba)
}

/// What readies a scene for its picture.
type Setup = Box<dyn Fn(&mut Operandi)>;

/// Every shading style, with the item selected, with nothing selected and
/// with its polygons selected: the same picture either way.
#[test]
fn lean_outputs_draw_the_same_pictures() {
    use crate::view_display::Style;
    let styles = [
        Style::Solid,
        Style::Shaded,
        Style::Gooch,
        Style::Cel,
        Style::Advanced,
    ];
    let mut scenes: Vec<(String, Setup)> = Vec::new();
    for style in styles {
        scenes.push((
            format!("{style:?}, item mode"),
            Box::new(move |a| {
                a.display.settings.active.style = style;
                a.run(Command::Mode(Mode::Item));
            }),
        ));
        // Nothing selected: the mesh draws in the inactive look.
        scenes.push((
            format!("{style:?}, nothing selected"),
            Box::new(move |a| {
                a.display.settings.active.style = style;
                a.display.settings.inactive.style = style;
                a.run(Command::Mode(Mode::Item));
                a.editor.scene.select_item(None);
            }),
        ));
        scenes.push((
            format!("{style:?}, polygon mode, all selected"),
            Box::new(move |a| {
                a.display.settings.active.style = style;
                a.run(Command::Mode(Mode::Polygon));
                a.execute("select.all");
            }),
        ));
    }
    for (name, setup) in &scenes {
        let (Some(lean), Some(full)) = (
            picture(setup.as_ref(), false),
            picture(setup.as_ref(), true),
        ) else {
            println!("no graphics device");
            return;
        };
        let most = lean.iter().zip(&full).map(|(p, q)| p.abs_diff(*q)).max();
        let apart = lean
            .chunks(4)
            .zip(full.chunks(4))
            .filter(|(p, q)| p != q)
            .count();
        println!("LEAN {name}: {apart} pixels differ, by at most {most:?}/255");
        // Advanced lights from the world position, which the lean outputs
        // rebuild from the eye-relative one: a float step apart, so a
        // pixel may round one step of 255 the other way.
        let allowed = u8::from(name.starts_with("Advanced"));
        assert!(
            most <= Some(allowed),
            "{name}: pictures differ by {most:?}/255"
        );
        assert!(full.chunks(4).any(|p| p[3] > 0), "{name}: nothing drawn");
    }
}

/// A big mesh and a Mesh Instance of it, nothing selected (the scene of
/// shared_geometry_tests.rs): the same picture either way.
#[test]
fn lean_outputs_draw_a_mesh_and_its_instance_the_same() {
    use crate::graphics::shared_geometry_tests as shared;
    let draw = |full: bool| {
        gpu::FULL_FILL_TRIAL.set(full);
        let made = shared::app(1).map(|(mut a, ctx, ..)| shared::picture(&mut a, &ctx));
        gpu::FULL_FILL_TRIAL.set(false);
        made
    };
    let (Some(lean), Some(full)) = (draw(false), draw(true)) else {
        println!("no graphics device");
        return;
    };
    let most = lean.iter().zip(&full).map(|(p, q)| p.abs_diff(*q)).max();
    let apart = lean
        .chunks(4)
        .zip(full.chunks(4))
        .filter(|(p, q)| p != q)
        .count();
    println!("LEAN mesh and instance: {apart} pixels differ, by at most {most:?}/255");
    assert_eq!(most, Some(0), "{apart} pixels differ");
    assert!(full.chunks(4).any(|p| p[3] > 0), "nothing drawn");
}

/// How many pixels differ between two pictures, and the most a channel
/// differs by.
fn apart(p: &[u8], q: &[u8]) -> (usize, Option<u8>) {
    let most = p.iter().zip(q).map(|(a, b)| a.abs_diff(*b)).max();
    let count = p.chunks(4).zip(q.chunks(4)).filter(|(a, b)| a != b).count();
    (count, most)
}

/// The first view's picture of the image-layer fixture (four items with
/// UVs, each drawn through its own material program: full fills) in
/// `style`, with an item selected or none, with the UV distortion tint
/// shown or no tint, the lean way or the full one.
fn fixture_picture(
    style: crate::view_display::Style,
    selected: bool,
    tints: bool,
    full: bool,
) -> Option<Vec<u8>> {
    use crate::graphics::material_gpu_tests as fixture;
    let state = crate::performance_tests::headless_gpu()?;
    // Set until the last frame: material programs' pipelines are made
    // while drawing.
    gpu::FULL_FILL_TRIAL.set(full);
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = Operandi::empty();
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    let root = fixture::repo_root();
    let path = root.join(fixture::FIXTURE_DIR).join("image-layers.opscene");
    a.editor.scene = fixture::rooted(operandi_core::persistence::load(&path).unwrap(), &root);
    a.display.settings.active.style = style;
    a.display.settings.inactive.style = style;
    a.display.settings.drawing.distortion = tints;
    a.run(Command::Mode(Mode::Item));
    a.camera.view = crate::camera::View::Perspective;
    a.frame(false);
    a.camera.yaw += 0.4;
    a.camera.pitch -= 0.3;
    if !selected {
        a.editor.scene.select_item(None);
    }
    // A program's pipeline compiles beside the frames: wait for it.
    for _ in 0..40 {
        crate::tests::draw(&mut a, &ctx, vec2(900., 600.), vec![]);
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    gpu::FULL_FILL_TRIAL.set(false);
    let views = a.viewport_gpu.as_ref().unwrap().read_views();
    views.into_iter().next().map(|(_, _, rgba)| rgba)
}

/// Full fills (UVs and material programs), in a style that shows
/// materials and one that doesn't, in views without tints (`vs_fill_uv`):
/// the same picture either way.
#[test]
fn trimmed_outputs_draw_textured_items_the_same() {
    use crate::view_display::Style;
    for style in [Style::Shaded, Style::Advanced] {
        for (selected, tints) in [(true, false), (false, false)] {
            let (Some(lean), Some(full)) = (
                fixture_picture(style, selected, tints, false),
                fixture_picture(style, selected, tints, true),
            ) else {
                println!("no graphics device");
                return;
            };
            let (count, most) = apart(&lean, &full);
            println!(
                "LEAN textured {style:?}, selected {selected}, tints {tints}: {count} pixels differ, by at most {most:?}/255"
            );
            // As above: Advanced lights from a rebuilt world position.
            let allowed = u8::from(style == Style::Advanced);
            assert!(
                most <= Some(allowed),
                "{style:?}, selected {selected}, tints {tints}: pictures differ by {most:?}/255"
            );
            assert!(full.chunks(4).any(|p| p[3] > 0), "nothing drawn");
        }
    }
}

/// The first view's picture of a box with UVs whose every point weighs 1
/// in the selected weight map (weights_distortion_tests.rs), with Show
/// Weight Maps on or off, the lean way or the full one.
fn weighted_picture(tint: bool, full: bool) -> Option<Vec<u8>> {
    use crate::deformers::weights_distortion_tests as weighted;
    gpu::FULL_FILL_TRIAL.set(full);
    let app = weighted::cube(crate::camera::View::Perspective, 1.);
    let made = weighted::on_gpu(app).map(|mut a| {
        a.display.settings.drawing.weights = tint;
        weighted::draw(&mut a).rgba
    });
    gpu::FULL_FILL_TRIAL.set(false);
    made
}

/// A view that shows the weight tint (full fills through `vs_fill_trim`,
/// which hands the tints on): the tint shows, and the picture is the same
/// either way.
#[test]
fn trimmed_outputs_draw_a_tinted_view_the_same() {
    let (Some(lean), Some(full), Some(plain)) = (
        weighted_picture(true, false),
        weighted_picture(true, true),
        weighted_picture(false, false),
    ) else {
        println!("no graphics device");
        return;
    };
    let (count, most) = apart(&lean, &full);
    println!("LEAN weight tint: {count} pixels differ, by at most {most:?}/255");
    assert_eq!(most, Some(0), "{count} pixels differ");
    assert!(apart(&lean, &plain).0 > 1000, "the tint shows nowhere");
}

/// Instancer copies of a slim mesh, turned and unevenly scaled, shaded
/// and in the Advanced style: the same picture either way.
#[test]
fn lean_outputs_draw_instancer_copies_the_same() {
    use crate::view_display::Style;
    for style in [Style::Shaded, Style::Advanced] {
        let draw = |full: bool| {
            gpu::FULL_FILL_TRIAL.set(full);
            let made = crate::graphics::instance_draw_tests::picture(12, true, &|a| {
                a.display.settings.active.style = style;
                a.display.settings.inactive.style = style;
            });
            gpu::FULL_FILL_TRIAL.set(false);
            made.map(|(rgba, _)| rgba)
        };
        let (Some(lean), Some(full)) = (draw(false), draw(true)) else {
            println!("no graphics device");
            return;
        };
        let (count, most) = apart(&lean, &full);
        println!("LEAN copies {style:?}: {count} pixels differ, by at most {most:?}/255");
        let allowed = u8::from(style == Style::Advanced);
        assert!(
            most <= Some(allowed),
            "{style:?}: pictures differ by {most:?}/255"
        );
        assert!(full.chunks(4).any(|p| p[3] > 0), "nothing drawn");
    }
}
