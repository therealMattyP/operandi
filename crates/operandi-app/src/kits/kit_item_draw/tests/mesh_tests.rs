//! Preview meshes in kit item drawings (KIT_HOOKS_P1, A2).
//!
//! Acceptance criteria:
//! 1. A mesh part is drawn as one shaded geometry kept with the meshes,
//!    built once: orbiting and selecting re-use it, a value change builds
//!    it again (one new call, as for strokes).
//! 2. Its corners are flat-shaded in world space, coloured per point or by
//!    the role, and a mirroring placement turns its triangles over.
//! 3. A click on the mesh picks the item; it never becomes a mesh item.
//! 4. Only drawings with a mesh are listed as meshed, so the graphics card
//!    lets the others' mesh buffers go.
//! 5. It adds nothing to the file and no mesh to the scene.
//! 6. It shows selected or not in every built-in look that shades, also
//!    where inactive meshes are wires (#3206).
use super::*;

/// A one-metre square of two triangles at y = 0, red, green, blue and
/// white corners, with the item's radius as its half size.
fn square(arguments: &Value) -> Vec<DrawPrimitive> {
    let r = arguments["values"]["radius"].as_f64().unwrap();
    vec![mark(
        Space::ItemMetres,
        Depth::Tested,
        Primitive::Mesh {
            points: vec![[-r, 0., -r], [r, 0., -r], [r, 0., r], [-r, 0., r]],
            triangles: vec![[0, 2, 1], [0, 3, 2]],
            colors: vec![[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [1., 1., 1.]],
        },
    )]
}

#[test]
fn a_preview_mesh_is_built_once_and_again_only_for_a_new_drawing() {
    let mut rig = Rig::new("mesh", false, Box::new(square));
    let id = rig.add();
    rig.frame();
    let drawing = rig.a.kit_pythons.item_draws.drawing(id).unwrap().clone();
    let world = rig.a.editor.scene.world_matrix(id).unwrap();
    let meshes = &mut rig.a.kit_pythons.item_draws.meshes;
    let (geometry, generation, _) = meshes.mesh(id, &drawing, world, false).unwrap();
    assert_eq!(geometry.fill.len(), 6, "two triangles, three corners each");
    assert!(geometry.edges.is_empty() && geometry.indices.is_empty());
    let (_, again, _) = meshes.mesh(id, &drawing, world, false).unwrap();
    assert_eq!(again, generation, "orbiting re-uses it");
    // A drag moves it through a matrix; settling builds it in place.
    let moved = DMat4::from_translation(DVec3::new(1., 0., 0.)) * world;
    let (_, dragged, through) = meshes.mesh(id, &drawing, moved, true).unwrap();
    assert_eq!(dragged, generation);
    assert_ne!(through, glam::Mat4::IDENTITY);
    rig.a.execute(&format!("item.channel radius 2 item:{id}"));
    rig.frame();
    assert_eq!(rig.calls(), 2, "one new call for the new value");
    let newer = rig.a.kit_pythons.item_draws.drawing(id).unwrap().clone();
    let meshes = &mut rig.a.kit_pythons.item_draws.meshes;
    let (bigger, rebuilt, _) = meshes.mesh(id, &newer, world, false).unwrap();
    assert_ne!(rebuilt, generation);
    assert!(bigger.fill.iter().any(|c| c.position[0] == 2.));
}

#[test]
fn its_corners_are_flat_shaded_coloured_and_turned_over_by_a_mirror() {
    let mut rig = Rig::new("meshlook", false, Box::new(square));
    let id = rig.add();
    rig.frame();
    let drawing = rig.a.kit_pythons.item_draws.drawing(id).unwrap().clone();
    let meshes = &mut rig.a.kit_pythons.item_draws.meshes;
    let (plain, ..) = meshes.mesh(id, &drawing, DMat4::IDENTITY, false).unwrap();
    // Triangle 0, 2, 1 seen from above: its normal points up.
    assert_eq!(plain.fill[0].normal, [0., 1., 0.]);
    assert_eq!(plain.fill[0].color, egui::Color32::RED);
    assert_eq!(plain.fill[1].color, egui::Color32::BLUE);
    let mirror = DMat4::from_scale(DVec3::new(-1., 1., 1.));
    let mut fresh = view::MeshCache::default();
    let (mirrored, ..) = fresh.mesh(id, &drawing, mirror, false).unwrap();
    assert_eq!(mirrored.fill[0].normal, [0., 1., 0.], "still faces up");
    assert_eq!(
        mirrored.fill[1].color,
        egui::Color32::GREEN,
        "wound the other way"
    );
    // Without colours the role's colour.
    let mut list = drawing.list.clone();
    if let Primitive::Mesh { colors, .. } = &mut list[0].primitive {
        colors.clear();
    }
    let grey = Drawing {
        list,
        bytes: drawing.bytes,
        id: drawing.id + 1,
        surfaces: Vec::new(),
        came: drawing.came,
        changed: false,
    };
    let (rolled, ..) = view::MeshCache::default()
        .mesh(id, &grey, DMat4::IDENTITY, false)
        .unwrap();
    assert_eq!(
        rolled.fill[0].color,
        view::role_color(ThemeRole::Guide, false)
    );
}

#[test]
fn a_click_on_the_mesh_picks_the_item_and_no_mesh_joins_the_scene() {
    let mut rig = Rig::new("meshpick", false, Box::new(square));
    let id = rig.add();
    let items = rig.a.editor.scene.items.len();
    rig.a.run(Command::ClearSelection);
    let before = operandi_core::persistence::encode(&rig.a.editor.scene).unwrap();
    rig.frame();
    let r = view_rect();
    // Inside the square, away from any edge: only the fill is there.
    let inside = rig.a.camera.project(DVec3::new(0.2, 0., 0.1), r).unwrap().0;
    assert_eq!(rig.a.pick_glyph(inside, r), Some(id));
    let outside = rig.a.camera.project(DVec3::new(3., 0., 3.), r).unwrap().0;
    assert_eq!(rig.a.pick_glyph(outside, r), None);
    assert_eq!(rig.a.editor.scene.items.len(), items);
    assert!(
        rig.a
            .editor
            .scene
            .item(id)
            .unwrap()
            .mesh
            .vertices
            .is_empty()
    );
    rig.a.run(Command::ClearSelection);
    let after = operandi_core::persistence::encode(&rig.a.editor.scene).unwrap();
    assert!(before == after, "the preview adds nothing to the file");
}

#[test]
fn only_drawings_with_a_mesh_are_listed_as_meshed() {
    let mut rig = Rig::new("meshed", false, Box::new(square));
    let solid = rig.add();
    rig.frame();
    let draws = &rig.a.kit_pythons.item_draws;
    assert_eq!(draws.meshed().collect::<Vec<_>>(), vec![solid]);
    let mut ring = Rig::new("unmeshed", false, Box::new(ring_and_label));
    let id = ring.add();
    ring.frame();
    assert!(ring.drawn(id));
    assert_eq!(ring.a.kit_pythons.item_draws.meshed().count(), 0);
    let drawing = ring.a.kit_pythons.item_draws.drawing(id).unwrap().clone();
    assert!(
        ring.a
            .kit_pythons
            .item_draws
            .meshes
            .mesh(id, &drawing, DMat4::IDENTITY, false)
            .is_none()
    );
}

#[test]
fn a_mesh_colour_fills_the_points_that_have_none() {
    let mut rig = Rig::new("meshtint", false, Box::new(square));
    let id = rig.add();
    rig.frame();
    let drawing = rig.a.kit_pythons.item_draws.drawing(id).unwrap().clone();
    let mut list = drawing.list.clone();
    list[0].color = Some([0., 1., 1.]);
    if let Primitive::Mesh { colors, .. } = &mut list[0].primitive {
        colors.clear();
    }
    let tinted = Drawing {
        list,
        bytes: drawing.bytes,
        id: drawing.id + 1,
        surfaces: Vec::new(),
        came: drawing.came,
        changed: false,
    };
    let (geometry, ..) = view::MeshCache::default()
        .mesh(id, &tinted, DMat4::IDENTITY, false)
        .unwrap();
    assert!(
        geometry
            .fill
            .iter()
            .all(|c| c.color == egui::Color32::from_rgb(0, 255, 255))
    );
}

/// How many pixels of the 3D view the graphics card drew in each corner's
/// colour: mostly red, mostly green, mostly blue. `None` without a card.
fn corner_pixels(style: crate::view_display::Style, selected: bool) -> Option<[usize; 3]> {
    let state = crate::performance_tests::headless_gpu()?;
    let mut rig = Rig::new("meshgpu", false, Box::new(square));
    let id = rig.add();
    // Wide enough to show round the test scene's box.
    rig.a.execute(&format!("item.channel radius 3 item:{id}"));
    rig.frame();
    let a = &mut rig.a;
    a.kit_pythons.item_draws.stand_in = true;
    a.camera.view = crate::camera::View::Perspective;
    a.camera.pitch = 0.9;
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    a.display.settings.active.style = style;
    a.display.settings.inactive.style = style;
    a.editor.scene.select_item(selected.then_some(id));
    let ctx = Context::default();
    theme::install(&ctx);
    for _ in 0..3 {
        crate::tests::draw(a, &ctx, vec2(800., 800.), vec![]);
    }
    let (_, [w, h], rgba) = a.viewport_gpu.as_ref().unwrap().read_views().remove(0);
    // For a look by eye: OPERANDI_KIT_MESH_DIR=<folder> keeps the pictures.
    if let Some(dir) = std::env::var_os("OPERANDI_KIT_MESH_DIR") {
        let file = PathBuf::from(dir).join(format!("kit-mesh-{style:?}-{selected}.png"));
        let picture = image::RgbaImage::from_raw(w, h, rgba.clone()).unwrap();
        picture.save(file).unwrap();
    }
    let mostly = |c: usize| {
        let others = [(c + 1) % 3, (c + 2) % 3];
        rgba.chunks(4)
            .filter(|p| p[3] == 255 && p[c] > 60)
            .filter(|p| {
                others
                    .iter()
                    .all(|&o| u32::from(p[c]) > 2 * u32::from(p[o]))
            })
            .count()
    };
    Some([0, 1, 2].map(mostly))
}

/// The card's own picture, on whatever graphics the machine has (Metal on
/// the Mac check).
#[test]
fn the_graphics_card_draws_the_mesh_in_its_colours() {
    use crate::view_display::Style;
    for style in [Style::Shaded, Style::Texture, Style::Advanced] {
        let Some(plain) = corner_pixels(style, false) else {
            return;
        };
        assert!(plain.iter().all(|&n| n > 500), "{style:?}: {plain:?}");
        // Selected, it lights up as a selected mesh does.
        let lit = corner_pixels(style, true).unwrap();
        assert_ne!(lit, plain, "{style:?}");
    }
}

/// The look group `id`'s preview mesh draws in under `display`, and
/// whether that group's look fills.
fn preview_group(
    rig: &mut Rig,
    id: u64,
    display: &crate::view_display::ViewDisplay,
) -> (crate::gpu::LookGroup, bool) {
    use crate::viewport::KitItemDrawings;
    let scene = &rig.a.editor.scene;
    let mode = scene.selection.mode;
    let mut draw = crate::graphics::frame_key::tests::world();
    draw.items.clear();
    draw.looks = crate::gpu::Look::pair(display, mode);
    let item = crate::viewport::KitItemView {
        id,
        world: scene.world_matrix(id).unwrap(),
        selected: scene.selection.has_item(id),
        live: false,
        camera: &rig.a.camera,
        rect: view_rect(),
        half_while_moving: false,
        navigating: false,
    };
    rig.a.kit_pythons.item_draws.add_to_world(&mut draw, item);
    let (.., group, _) = draw.items.first().unwrap();
    let look = match group {
        crate::gpu::LookGroup::Active => draw.looks[0],
        _ => draw.looks[1],
    };
    (*group, look.fills())
}

#[test]
fn an_unselected_preview_mesh_shades_where_inactive_meshes_are_wires() {
    use crate::view_display::{Style, ViewDisplay, built_in};
    let mut rig = Rig::new("meshlooks", false, Box::new(square));
    let id = rig.add();
    rig.frame();
    rig.a.run(Command::ClearSelection);
    assert!(!rig.a.editor.scene.selection.has_item(id));
    for mode in [Mode::Item, Mode::Polygon, Mode::Vertex] {
        rig.a.run(Command::Mode(mode));
        for preset in built_in() {
            let mut display = ViewDisplay::default();
            display.settings = preset.apply_to(display.settings);
            let shades = display.settings.active.style != Style::Wireframe;
            let (_, fills) = preview_group(&mut rig, id, &display);
            assert_eq!(fills, shades, "{} in {mode:?}", preset.name);
        }
    }
    // Inactive meshes that shade give the preview their own look.
    let mut display = ViewDisplay::default();
    display.settings.inactive.style = Style::Texture;
    let (group, _) = preview_group(&mut rig, id, &display);
    assert_eq!(group, crate::gpu::LookGroup::Inactive);
}
