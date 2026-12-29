mod preset_loads;

use super::*;
use operandi_core::ShaderTreeEdit;
use operandi_core::shader_tree::NodeKind;
use operandi_core::{Command, Editor, Scene};

fn scene(tags: &[&str]) -> Scene {
    let mut scene = Scene::default();
    for tag in tags {
        scene.new_mesh().unwrap();
        let mut mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap();
        for face in mesh.faces.iter_mut() {
            face.material = (*tag).into();
        }
        scene.items.last_mut().unwrap().mesh = mesh.into();
        scene
            .shader_tree
            .ensure_material(tag, &Default::default())
            .unwrap();
    }
    scene
}

fn edit(editor: &mut Editor, tag: &str, colour: [f64; 3], continuing: bool) {
    let tree = &editor.scene.shader_tree;
    let id = tree.material_for_tag(tag).unwrap();
    let mut node = tree.get(id).unwrap().clone();
    let NodeKind::Material(m) = &mut node.kind else {
        panic!("material")
    };
    m.diffuse_color = colour;
    editor
        .dispatch(Command::ShaderTree(ShaderTreeEdit::Replace {
            node,
            continuing,
        }))
        .unwrap();
}

fn draw(cache: &mut Resident, scene: &Scene) -> Vec<u64> {
    cache.sync_materials(scene, false);
    cache.carry_looks_of(scene.items.iter());
    scene
        .items
        .iter()
        .map(|item| {
            cache
                .item(item, DMat4::IDENTITY, None, None, &scene.smoothing)
                .1
        })
        .collect()
}

#[test]
fn diffuse_command_keeps_every_geometry_generation() {
    let mut e = Editor {
        scene: scene(&["Paint", "Paint"]),
        ..Default::default()
    };
    let mut resident = Resident::default();
    let before = draw(&mut resident, &e.scene);
    let builds = resident.builds();
    edit(&mut e, "Paint", [0.1, 0.6, 0.9], false);
    assert_eq!(draw(&mut resident, &e.scene), before);
    assert_eq!(resident.builds(), builds);
}

fn row(cache: &mut Resident, tag: &str) -> (u32, [f32; 4]) {
    let table = cache.gpu_materials().unwrap();
    let index = table.diffuse_slots[tag];
    (index, table.clear[index as usize])
}

#[test]
fn deleting_last_material_group_restores_viewport_base_colour() {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.items[0].mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap().into();
    e.dispatch(Command::SetMaterial(operandi_core::MaterialAssignment {
        name: "Paint".into(),
        expected: None,
        material: Some(operandi_core::Material {
            color: [1., 0., 0.],
            diffuse: 1.,
            ..Default::default()
        }),
    }))
    .unwrap();

    let mut cache = Resident::default();
    let painted = draw(&mut cache, &e.scene);
    assert_eq!(row(&mut cache, "Paint").1, [1., 0., 0., 0.]);
    let tree = &e.scene.shader_tree;
    let layer = tree.material_for_tag("Paint").unwrap();
    let group = tree.get(layer).unwrap().parent.unwrap();
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Remove(vec![group])))
        .unwrap();

    assert_ne!(draw(&mut cache, &e.scene), painted);
    let geometry = &cache.items[&e.scene.items[0].id].geometry;
    assert!(geometry.diffuse_tag.is_none());
    assert!(!geometry.fill.is_empty());
    assert!(geometry.fill.iter().all(|v| v.color == palette::solid()));
    assert_eq!(e.scene.items[0].mesh.faces[0].material, "Paint");
}

#[test]
fn held_diffuse_moves_publish_the_current_row() {
    let mut e = Editor {
        scene: scene(&["Paint"]),
        ..Default::default()
    };
    let mut cache = Resident::default();
    draw(&mut cache, &e.scene);
    for (i, colour) in [[0.2, 0.4, 0.6], [0.9, 0.7, 0.5], [0.1, 0.3, 0.8]]
        .into_iter()
        .enumerate()
    {
        let previous = cache.gpu_materials().unwrap().generation;
        edit(&mut e, "Paint", colour, i > 0);
        draw(&mut cache, &e.scene);
        let expected = MaterialLooks::of(&e.scene)
            .look(e.scene.items[0].id, "Paint", None, 0)
            .unwrap();
        assert_ne!(previous, cache.gpu_materials().unwrap().generation);
        let (_, rgb) = row(&mut cache, "Paint");
        assert_eq!(
            rgb[..3],
            expected.to_array().map(|v| f32::from(v) / 255.)[..3]
        );
        assert!(!cache.looks_changed(&e.scene.items[0]));
    }
}

#[test]
fn diffuse_row_agrees_after_undo_redo_and_reopen() {
    let mut e = Editor {
        scene: scene(&["Paint"]),
        ..Default::default()
    };
    let mut cache = Resident::default();
    draw(&mut cache, &e.scene);
    let original = row(&mut cache, "Paint").1;
    edit(&mut e, "Paint", [0.1, 0.8, 0.2], false);
    draw(&mut cache, &e.scene);
    let live = row(&mut cache, "Paint").1;
    assert_ne!(original, live);
    for (command, expected) in [(Command::Undo, original), (Command::Redo, live)] {
        e.dispatch(command).unwrap();
        draw(&mut cache, &e.scene);
        assert_eq!(row(&mut cache, "Paint").1, expected);
    }
    let path = std::env::temp_dir().join(format!(
        "operandi-diffuse-row-{}.opscene",
        std::process::id()
    ));
    operandi_core::persistence::save(&path, &e.scene).unwrap();
    let reopened = operandi_core::persistence::load(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    let mut fresh = Resident::default();
    draw(&mut fresh, &reopened);
    assert_eq!(row(&mut fresh, "Paint").1, live);
}

#[test]
fn shared_diffuse_tags_only_change_the_edited_material() {
    let mut e = Editor {
        scene: scene(&["Red", "Blue", "Red", "Blue"]),
        ..Default::default()
    };
    let mut cache = Resident::default();
    let before = draw(&mut cache, &e.scene);
    let (red, previous) = row(&mut cache, "Red");
    let blue = row(&mut cache, "Blue");
    assert_ne!(red, blue.0);
    edit(&mut e, "Red", [0.8, 0.1, 0.3], false);
    assert_eq!(draw(&mut cache, &e.scene), before);
    let (now, changed) = row(&mut cache, "Red");
    assert_eq!(red, now);
    assert_ne!(changed, previous);
    assert_eq!(row(&mut cache, "Blue"), blue);
    for item in &e.scene.items {
        let (geometry, ..) = cache.item(item, DMat4::IDENTITY, None, None, &e.scene.smoothing);
        assert_eq!(
            geometry.diffuse_tag.as_deref(),
            Some(item.mesh.faces[0].material.as_str())
        );
    }
}

#[test]
fn diffuse_fills_rebuild_when_their_surface_or_mesh_changes() {
    let mut scene = scene(&["Paint"]);
    let mut cache = Resident::default();
    let id = scene.shader_tree.material_for_tag("Paint").unwrap();
    let base = draw(&mut cache, &scene);
    let mut node = scene.shader_tree.get(id).unwrap().clone();
    let NodeKind::Material(m) = &mut node.kind else {
        unreachable!()
    };
    m.transparent_amount = 0.5;
    scene.shader_tree.replace(node).unwrap();
    let clear = draw(&mut cache, &scene);
    assert_ne!(base, clear);
    assert!(cache.items[&scene.items[0].id].geometry.clear);
    let mut mesh = (*scene.items[0].mesh).clone();
    mesh.faces[0].material = "Other".into();
    scene.items[0].mesh = mesh.into();
    let retagged = draw(&mut cache, &scene);
    assert_ne!(retagged, clear);
    scene.items[0].mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 2).unwrap().into();
    assert_ne!(draw(&mut cache, &scene), retagged);
}

#[test]
fn a_textured_neighbour_keeps_its_geometry_during_a_diffuse_drag() {
    use operandi_core::{procedural::ProceduralKind, shader_tree::NewLayer};
    let mut e = Editor {
        scene: scene(&["Paint", "Pattern"]),
        ..Default::default()
    };
    let mut cache = Resident::default();
    let original = draw(&mut cache, &e.scene);
    let pattern = e.scene.shader_tree.material_for_tag("Pattern").unwrap();
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Add {
        layer: NewLayer::Procedural(ProceduralKind::Checker),
        selected: Some(pattern),
    }))
    .unwrap();
    let textured = draw(&mut cache, &e.scene);
    assert_ne!(original[1], textured[1]);
    assert!(
        cache.items[&e.scene.items[1].id]
            .geometry
            .diffuse_tag
            .is_none()
    );
    edit(&mut e, "Paint", [0.3, 0.9, 0.2], false);
    assert_eq!(draw(&mut cache, &e.scene), textured);
}

#[test]
fn selecting_a_face_after_a_diffuse_drag_keeps_local_patches() {
    let mut e = Editor {
        scene: scene(&["Paint"]),
        ..Default::default()
    };
    let mut cache = Resident::default();
    draw(&mut cache, &e.scene);
    edit(&mut e, "Paint", [0.2, 0.4, 0.8], false);
    draw(&mut cache, &e.scene);
    let before = cache.builds();
    let picked = Some((false, BTreeSet::from([0]), BTreeSet::new()));
    let (g, _, patch) = cache.item(
        &e.scene.items[0],
        DMat4::IDENTITY,
        picked.clone(),
        None,
        &e.scene.smoothing,
    );
    assert_eq!(cache.builds(), before);
    assert!(patch.is_some());
    let mut reference = Resident::default();
    reference.set_materials(MaterialLooks::of(&e.scene));
    let (full, ..) = reference.item(
        &e.scene.items[0],
        DMat4::IDENTITY,
        picked,
        None,
        &e.scene.smoothing,
    );
    assert_eq!(
        g.fill[g.fill_ranges[0].clone()],
        full.fill[full.fill_ranges[0].clone()]
    );
}
#[test]
fn small_box_draw_colour_matches_the_baked_fill() {
    let mut e = Editor {
        scene: scene(&["Paint"]),
        ..Default::default()
    };
    let mut cache = Resident::default();
    draw(&mut cache, &e.scene);
    edit(&mut e, "Paint", [0.3, 0.6, 0.9], false);
    draw(&mut cache, &e.scene);
    let mut reference = Resident::default();
    reference.set_materials(MaterialLooks::of(&e.scene));
    let (baked, ..) = reference.item(
        &e.scene.items[0],
        DMat4::IDENTITY,
        None,
        None,
        &e.scene.smoothing,
    );
    let (_, rgb) = row(&mut cache, "Paint");
    assert!(!baked.fill.is_empty());
    for corner in &baked.fill {
        assert_eq!(
            rgb[..3],
            corner.color.to_array().map(|c| f32::from(c) / 255.)[..3]
        );
    }
}

#[test]
fn held_swatch_and_picker_draw_each_move_without_uploading_geometry() {
    use crate::tests::{draw, pointer};
    use crate::{Operandi, gpu, material_layout, theme, ui_inventory};
    use eframe::egui::{Context, Event, Modifiers, Pos2, Vec2, pos2, vec2};
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("no graphics device for colour readback");
        return;
    };
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    app.editor.scene = scene(&["Paint"]);
    app.run(Command::Mode(operandi_core::Mode::Polygon));
    edit(&mut app.editor, "Paint", [0.25, 0.55, 0.7], false);
    let id = app
        .editor
        .scene
        .shader_tree
        .material_for_tag("Paint")
        .unwrap();
    app.shading.selected = vec![id];
    app.upper_frame.show_page(1);
    app.properties_tab = material_layout::MATERIAL_REF_TAB.into();
    app.frame(false);
    let ctx = Context::default();
    theme::install(&ctx);
    let frame = |app: &mut Operandi, events| {
        draw(app, &ctx, vec2(1440., 900.), events);
    };
    let picture = |app: &Operandi| app.viewport_gpu.as_ref().unwrap().read_views().remove(0).2;
    for _ in 0..3 {
        frame(&mut app, vec![]);
    }
    let swatch = ui_inventory::take_rects()["Diffuse Color"];
    let swatch_pos = pos2(swatch.left() + swatch.width() / 6., swatch.center().y);
    let held = |app: &mut Operandi, from: Pos2, dir: Vec2| {
        frame(app, vec![Event::PointerMoved(from)]);
        frame(app, vec![pointer(from, true, Modifiers::NONE)]);
        let before = app.rebuild_totals();
        let mut previous = picture(app);
        let mut at = from;
        for dx in [8., 16., 24.] {
            at = from + dir * dx;
            frame(app, vec![Event::PointerMoved(at)]);
            let live = picture(app);
            assert!(
                live != previous,
                "the move must change the viewport before release"
            );
            frame(app, vec![]);
            assert!(
                live == picture(app),
                "the held move already showed its final colour"
            );
            previous = live;
        }
        let after = app.rebuild_totals();
        assert_eq!(after.gpu_meshes, before.gpu_meshes);
        assert_eq!(after.uploaded, before.uploaded);
        frame(app, vec![pointer(at, false, Modifiers::NONE)]);
    };
    held(&mut app, swatch_pos, vec2(1., 0.));
    crate::colour_picker::saturation_strip_for_test();
    frame(
        &mut app,
        vec![
            Event::PointerMoved(swatch_pos),
            pointer(swatch_pos, true, Modifiers::NONE),
        ],
    );
    frame(&mut app, vec![pointer(swatch_pos, false, Modifiers::NONE)]);
    for _ in 0..3 {
        frame(&mut app, vec![]);
    }
    assert!(crate::colour_picker::is_open());
    let strip = crate::colour_picker::strip_rect_for_test().expect("picker strip drawn");
    held(
        &mut app,
        pos2(strip.center().x, strip.bottom() - strip.height() * 0.2),
        // The strip stands beside the picker area: drag it upwards.
        vec2(0., -1.),
    );
}

/// An animated Luminous Intensity (or any other Material value) changes
/// the looks on every frame of playback: a textured mesh that doesn't show
/// the changed material keeps its geometry, as it does for a diffuse edit.
#[test]
fn a_textured_neighbour_keeps_its_geometry_when_a_material_value_changes() {
    use operandi_core::{procedural::ProceduralKind, shader_tree::NewLayer};
    let mut e = Editor {
        scene: scene(&["Lamp", "Pattern"]),
        ..Default::default()
    };
    let mut cache = Resident::default();
    draw(&mut cache, &e.scene);
    let pattern = e.scene.shader_tree.material_for_tag("Pattern").unwrap();
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Add {
        layer: NewLayer::Procedural(ProceduralKind::Checker),
        selected: Some(pattern),
    }))
    .unwrap();
    let textured = draw(&mut cache, &e.scene);
    for intensity in [5., 40.] {
        let tree = &e.scene.shader_tree;
        let mut node = tree
            .get(tree.material_for_tag("Lamp").unwrap())
            .unwrap()
            .clone();
        let NodeKind::Material(m) = &mut node.kind else {
            panic!("material")
        };
        m.luminous_intensity = intensity;
        e.dispatch(Command::ShaderTree(ShaderTreeEdit::Replace {
            node,
            continuing: false,
        }))
        .unwrap();
        let now = draw(&mut cache, &e.scene);
        assert_eq!(now[1], textured[1], "the textured mesh was built again");
    }
}
