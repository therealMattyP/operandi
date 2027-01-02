//! The falloff's weights looked up on the graphics card draw what weights
//! carried by the corners drew, and changing them builds nothing again.
use super::*;
use crate::graphics::drawing_equivalence_tests::wavy;
use crate::graphics::gpu_scene::looked_up_weights::tests::same;
use crate::*;
use operandi_core::{LinearFalloff, subdivision::Toggle};

fn linear(end: f64) -> Falloff {
    Falloff::Linear(LinearFalloff {
        start: DVec3::new(-0.5, 0., 0.),
        end: DVec3::new(end, 0., 0.),
        ..Default::default()
    })
}

fn app(state: egui_wgpu::RenderState, ctx: &Context, side: u32) -> Operandi {
    theme::install(ctx);
    let mut a = Operandi::empty();
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh = wavy(side).into();
    a.camera.view = crate::camera::View::Perspective;
    a.frame(false);
    a.camera.yaw += 0.4;
    a.camera.pitch -= 0.3;
    a.run(Command::Mode(Mode::Polygon));
    a.run(Command::SpatialFalloff(Some(linear(0.3))));
    a
}

fn frame(a: &mut Operandi, ctx: &Context) {
    crate::tests::draw(a, ctx, vec2(900., 600.), vec![]);
}

fn picture(a: &Operandi) -> Vec<u8> {
    let views = a.viewport_gpu.as_ref().unwrap().read_views();
    views.into_iter().next().unwrap().2
}

#[test]
fn looked_up_weights_make_the_same_pictures() {
    type Setup = fn(&mut Operandi);
    let scenes: [(&str, Setup); 7] = [
        ("plain", |_| {}),
        ("polygons selected", |a| {
            a.editor.scene.selection.faces = vec![100, 101, 117, 5].into();
        }),
        ("every polygon selected", |a| {
            a.editor.scene.selection.faces = (0..256).collect();
        }),
        ("item mode", |a| a.run(Command::Mode(Mode::Item))),
        ("Advanced", |a| {
            (a.display).set_style(crate::view_display::Style::Advanced, false);
        }),
        ("Subdivision", |a| {
            a.run(Command::ToggleSubdivision(Toggle::Subdivision));
        }),
        ("Catmull-Clark", |a| {
            a.run(Command::ToggleSubdivision(Toggle::CatmullClark));
        }),
    ];
    for (name, setup) in scenes {
        let [looked_up, carried] = [false, true].map(|carried| {
            let state = crate::performance_tests::headless_gpu()?;
            let ctx = Context::default();
            let mut a = app(state, &ctx, 16);
            setup(&mut a);
            let weights = a.falloff_tint().expect("shading").weights;
            crate::gpu_scene::set_baked_falloff(carried.then_some(weights));
            for _ in 0..3 {
                frame(&mut a, &ctx);
            }
            crate::gpu_scene::set_baked_falloff(None);
            let shaded = picture(&a);
            a.show_falloffs = false;
            frame(&mut a, &ctx);
            assert!(picture(&a) != shaded, "{name}: no shading");
            Some(shaded)
        });
        let (Some(looked_up), Some(carried)) = (looked_up, carried) else {
            println!("no graphics device");
            return;
        };
        // A rounding step apart is the same (`same`): how the card rounds
        // depends on the colours, and the warm one is Selection's.
        assert!(
            same(&looked_up, &carried, name),
            "{name}: the pictures differ"
        );
    }
}

/// The point of it: a falloff's drag and a selection send the list, or the
/// changed polygons, not the mesh.
#[test]
fn a_changed_falloff_builds_nothing_again() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        println!("no graphics device");
        return;
    };
    const SIDE: u32 = 150;
    let ctx = Context::default();
    let mut a = app(state, &ctx, SIDE);
    for _ in 0..3 {
        frame(&mut a, &ctx);
    }
    let points = a.editor.scene.active().unwrap().mesh.vertices.len() as u64;
    let id = a.editor.scene.active().unwrap().id;
    let work = |a: &Operandi| {
        (
            a.resident_cache.builds(),
            a.viewport_gpu.as_ref().unwrap().uploaded_bytes(),
        )
    };
    let shape = |a: &Operandi| a.resident_cache.cached(id).unwrap().0;
    let (builds, sent) = work(&a);
    let (before, held) = (picture(&a), shape(&a));
    a.editor.begin_falloff_edit();
    a.editor.spatial_falloff = Some(linear(-0.1));
    frame(&mut a, &ctx);
    assert!(picture(&a) != before, "the drag shows as it goes");
    let (now, bytes) = work(&a);
    assert_eq!(now, builds);
    assert!(Arc::ptr_eq(&held, &shape(&a)));
    // The list, padded to whole rows.
    assert!(bytes - sent < 2 * points + SIDE as u64, "{}", bytes - sent);
    a.editor.finish_falloff_edit();
    // Nothing changed: nothing sent.
    let (_, sent) = work(&a);
    frame(&mut a, &ctx);
    assert_eq!(work(&a), (builds, sent));
    // Off again: the list's room on the card comes back.
    a.run(Command::SpatialFalloff(None));
    frame(&mut a, &ctx);
    let gpu = a.viewport_gpu.as_ref().unwrap();
    assert_eq!(gpu.point_lists.values.size(), [1, 1, 1]);
}

/// Points past one row, and polygons, land where the shader looks.
#[test]
fn the_picture_has_room_for_every_value() {
    let list = |points: usize, polygons: usize| {
        let sizes = [1, 4].map(|bytes| {
            let values = PointValues {
                generation: 1,
                points: vec![0; points * bytes].into(),
                polygons: vec![0; polygons * bytes].into(),
            };
            size_of(&values, bytes)
        });
        assert_eq!(sizes[0], sizes[1], "weights and colours");
        sizes[0]
    };
    assert_eq!(list(0, 0), [1, 1, 1]);
    assert_eq!(list(100, 0), [100, 1, 1]);
    assert_eq!(list(SIDE + 1, 0), [SIDE as u32, 2, 1]);
    assert_eq!(list(10, SIDE * 3), [SIDE as u32, 3, 2]);
}

/// The same weights keep their list; a subdivided mesh's polygons get their
/// points' average, and points a tool added count as 0.
#[test]
fn lists_are_kept_and_polygons_averaged() {
    let mut item = operandi_core::Scene::default();
    item.new_mesh().unwrap();
    let mut item = item.items[0].clone();
    item.mesh = wavy(1).into();
    let tint = FalloffTint {
        item: item.id,
        weights: vec![1., 0.5, 0.5].into(),
    };
    let mut memo = PointValuesMemo::default();
    let plain = memo.falloff(&tint, None);
    assert_eq!(memo.falloff(&tint, None).generation, plain.generation);
    assert_eq!(plain.points[..], [254, 191, 191]);
    assert!(plain.polygons.is_empty());
    let cage = memo.falloff(&tint, Some(&item));
    assert_ne!(cage.generation, plain.generation);
    assert_eq!(cage.polygons[..], [Tint::weight(0.5)[0]]);
}

/// On DirectX 12 wgpu answers `textureNumLayers` with the number of mip
/// levels (naga 27): asking it left subdivided meshes with no shading there
/// (WinDev, 2026-12-30). No viewport shader may ask.
#[test]
fn no_viewport_shader_asks_for_a_layer_count() {
    let shader = world_shader_for_tests("");
    let code = shader.lines().filter(|l| !l.trim_start().starts_with("//"));
    assert!(code.into_iter().all(|l| !l.contains("textureNumLayers")));
}
