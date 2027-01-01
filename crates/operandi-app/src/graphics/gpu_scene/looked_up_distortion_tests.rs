//! UV distortion colours looked up on the graphics card draw what colours
//! carried by the corners drew, and an edit builds nothing again.
use super::super::looked_up_weights::tests::{Setup, active, app, frame, picture, same};
use super::{CARRIED, numbered};
use crate::perf_drags_tests::{Bench, one, report};
use crate::*;
use glam::{DVec2, DVec3};
use operandi_core::{LinearFalloff, subdivision::Toggle};

/// `looked_up_weights`' mesh with a UV map laid on it from above, a few
/// polygons left out of it, showing its distortion instead of weights.
fn stretched(a: &mut Operandi) {
    a.display.settings.drawing.weights = false;
    a.display.settings.drawing.distortion = true;
    let mesh = &mut *a.editor.scene.active_mut().unwrap().mesh;
    let bent = |p: DVec3| DVec2::new(p.x + 0.2 * (3. * p.z).sin(), p.y + 0.5 * p.z);
    let rows = (mesh.faces.iter().enumerate())
        .map(|(f, face)| {
            let uv = |&v: &u32| (f % 23 != 4).then(|| bent(mesh.vertices[v as usize]));
            face.vertices.iter().map(uv).collect()
        })
        .collect();
    mesh.uv_maps.insert("Texture".into(), rows);
}

/// Moves points `from..from + 40` of the active mesh.
fn push(a: &mut Operandi, from: usize, by: f64) {
    let mesh = &mut *a.editor.scene.active_mut().unwrap().mesh;
    let most = mesh.vertices.len();
    for p in &mut mesh.vertices[from.min(most)..(from + 40).min(most)] {
        *p += DVec3::new(by, 0.3 * by, -by);
    }
}

/// Doubles polygon `f`'s size in the map.
fn stretch_uvs(a: &mut Operandi, f: usize) {
    let mesh = &mut *a.editor.scene.active_mut().unwrap().mesh;
    let rows = mesh.uv_maps.get_mut("Texture").unwrap();
    for uv in rows[f].iter_mut().flatten() {
        *uv *= 2.;
    }
}

fn tints(a: &Operandi, id: u64) -> crate::gpu_scene::Tints {
    a.resident_cache.items[&id].key.tints.clone()
}

/// Whether item `id` is drawn with corners that name their polygons.
fn looked_up(a: &Operandi, id: u64) -> bool {
    let tints = tints(a, id);
    assert_ne!(tints.distortion_looked_up.is_some(), tints.distortion);
    tints.distortion_looked_up == Some(id)
}

#[test]
fn looked_up_distortion_makes_the_same_pictures() {
    let scenes: [(&str, Setup); 8] = [
        ("plain", |_| {}),
        ("polygons selected", |a| {
            a.editor.scene.selection.faces = vec![100, 101, 117, 5].into();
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
        ("weights shown too", |a| {
            a.display.settings.drawing.weights = true;
        }),
        ("Vertex Map style", |a| {
            (a.display).set_style(crate::view_display::Style::VertexMap, false);
        }),
    ];
    let mut differ = Vec::new();
    for (name, setup) in scenes {
        let [now, before] = [false, true].map(|carried| {
            let state = crate::performance_tests::headless_gpu()?;
            CARRIED.set(carried);
            let ctx = Context::default();
            let mut a = app(state, &ctx, 16);
            stretched(&mut a);
            setup(&mut a);
            frame(&mut a, &ctx);
            let mut pictures = Vec::new();
            let steps: [Setup; 3] = [
                |a| push(a, 90, 0.06),
                |a| push(a, 150, -0.05),
                |a| stretch_uvs(a, 130),
            ];
            for step in steps {
                step(&mut a);
                for _ in 0..3 {
                    frame(&mut a, &ctx);
                }
                assert_eq!(looked_up(&a, active(&a)), !carried, "{name}");
                pictures.push(picture(&a));
            }
            CARRIED.set(false);
            a.display.settings.drawing.distortion = false;
            frame(&mut a, &ctx);
            // Weights and that style's own colours cover distortion's.
            let covered = ["weights shown too", "Vertex Map style"].contains(&name);
            assert_eq!(pictures[2] == picture(&a), covered, "{name}");
            Some(pictures)
        });
        let (Some(now), Some(before)) = (now, before) else {
            println!("no graphics device");
            return;
        };
        for (now, before) in now.iter().zip(&before) {
            if !same(now, before, name) {
                differ.push(name);
            }
        }
    }
    assert!(differ.is_empty(), "the pictures differ: {differ:?}");
}

/// The point of it: after the first step an edit sends the polygons it
/// touched and the list, not the mesh.
#[test]
fn an_edit_builds_nothing_again() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        println!("no graphics device");
        return;
    };
    let ctx = Context::default();
    let mut a = app(state, &ctx, 150);
    stretched(&mut a);
    for _ in 0..3 {
        frame(&mut a, &ctx);
    }
    let id = active(&a);
    assert!(!looked_up(&a, id), "nothing is edited yet");
    push(&mut a, 9000, 0.02);
    frame(&mut a, &ctx);
    assert!(looked_up(&a, id));
    let polygons = a.editor.scene.active().unwrap().mesh.faces.len() as u64;
    let work = |a: &Operandi| {
        let gpu = a.viewport_gpu.as_ref().unwrap();
        (a.resident_cache.builds(), gpu.uploaded_bytes())
    };
    let steps: [(&str, Setup); 3] = [
        ("moved points", |a| push(a, 9000, 0.05)),
        ("others", |a| push(a, 12_000, 0.05)),
        ("moved UVs", |a| stretch_uvs(a, 11_000)),
    ];
    for (name, step) in steps {
        let ((builds, sent), before) = (work(&a), picture(&a));
        step(&mut a);
        frame(&mut a, &ctx);
        assert!(picture(&a) != before, "{name} shows");
        let (now, bytes) = work(&a);
        assert_eq!(now, builds, "{name}");
        // The mesh is over 200 bytes a polygon; the list is four, padded.
        assert!(bytes - sent < 24 * polygons, "{name}: {}", bytes - sent);
    }
    // Nothing changed: nothing sent.
    let still = work(&a);
    frame(&mut a, &ctx);
    assert_eq!(work(&a), still);
}

/// Only the edited mesh has the list, a mesh without UVs none, and a falloff
/// covers it and gives it back.
#[test]
fn the_edited_mesh_has_the_list() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        println!("no graphics device");
        return;
    };
    let ctx = Context::default();
    let mut a = app(state, &ctx, 8);
    stretched(&mut a);
    let first = active(&a);
    frame(&mut a, &ctx);
    push(&mut a, 10, 0.02);
    frame(&mut a, &ctx);
    assert!(looked_up(&a, first));
    let linear = Falloff::Linear(LinearFalloff {
        end: DVec3::X,
        ..Default::default()
    });
    let shown = picture(&a);
    a.run(Command::SpatialFalloff(Some(linear)));
    frame(&mut a, &ctx);
    let under = tints(&a, first);
    assert!(!under.distortion && under.distortion_looked_up.is_none());
    assert!(picture(&a) != shown, "the falloff shows");
    a.run(Command::SpatialFalloff(None));
    for _ in 0..2 {
        frame(&mut a, &ctx);
    }
    assert!(same(&picture(&a), &shown, "the falloff gone"));

    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh =
        crate::graphics::drawing_equivalence_tests::wavy(9).into();
    let second = active(&a);
    frame(&mut a, &ctx);
    push(&mut a, 10, 0.02);
    frame(&mut a, &ctx);
    assert!(!looked_up(&a, second), "no UVs, no list");
    stretched(&mut a);
    for _ in 0..2 {
        frame(&mut a, &ctx);
        push(&mut a, 10, 0.02);
    }
    frame(&mut a, &ctx);
    assert!(looked_up(&a, second) && !looked_up(&a, first));
}

#[test]
fn a_number_never_reads_as_a_colour() {
    let [r, g, b, kind] = numbered(70_000);
    assert_eq!(u32::from_le_bytes([r, g, b, 0]), 70_000);
    // A real distortion colour's alpha, and the weights' four kinds.
    assert!(kind < 150 && kind > 2 * crate::gpu_scene::Tint::OF_MAP);
}

/// Whole-frame times while points of a big mesh are dragged with its UV
/// distortion showing, both ways: `cargo test --release -p operandi-app
/// distortion_big_mesh_frames -- --ignored --nocapture`.
/// OPERANDI_WEIGHT_SIDES picks the grids (quads a side).
#[test]
#[ignore = "opt-in whole-frame timings; run in release with --nocapture"]
fn distortion_big_mesh_frames() {
    let sides = std::env::var("OPERANDI_WEIGHT_SIDES").unwrap_or("140,315,1000".into());
    for side in sides.split(',').map(|s| s.parse::<u32>().unwrap()) {
        for (way, carried, shown) in [
            ("carried", true, true),
            ("looked_up", false, true),
            ("off", false, false),
        ] {
            CARRIED.set(carried);
            let state = crate::performance_tests::headless_gpu().expect("graphics device");
            let ctx = Context::default();
            let device = state.device.clone();
            let mut a = app(state, &ctx, side);
            stretched(&mut a);
            a.display.settings.drawing.distortion = shown;
            ctx.data_mut(|d| d.insert_temp(Id::new("simulation-scale"), 2f32));
            let size = vec2(1440., 900.);
            let b = Bench { ctx, device, size };
            let polygons = a.editor.scene.active().unwrap().mesh.faces.len();
            let name = format!("{polygons}/{way}");
            one(&format!("{name}/first"), b.frame(&mut a, vec![]));
            for _ in 0..5 {
                b.frame(&mut a, vec![]);
            }
            push(&mut a, 5000, 0.001);
            one(&format!("{name}/drag_start"), b.frame(&mut a, vec![]));
            let mut drag: Vec<f64> = (0..20)
                .map(|_| {
                    push(&mut a, 5000, 0.001);
                    b.frame(&mut a, vec![])
                })
                .collect();
            report(&format!("{name}/drag"), &mut drag);
            let mut orbit: Vec<f64> = (0..30)
                .map(|_| {
                    a.camera.yaw += 0.02;
                    b.frame(&mut a, vec![])
                })
                .collect();
            report(&format!("{name}/orbit"), &mut orbit);
            CARRIED.set(false);
        }
    }
}
