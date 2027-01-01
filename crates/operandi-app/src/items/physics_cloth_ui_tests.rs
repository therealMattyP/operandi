//! The cloth UI in the real app (physics_cloth_ui.rs, physics stage 6):
//! Make Cloth gives a mesh its Cloth tab, its rows and buttons map to the
//! cloth commands, and the simulated shape shows in the drawn scene.
//! Core behaviour is in operandi-core/tests/physics_cloth.rs.
use crate::tests::{draw, draw_held, pointer};
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);

/// A flat 1 m sheet of 5 × 5 points at y = 1, made cloth.
fn app_with_cloth() -> (Operandi, Context, u64) {
    let mut a = Operandi::empty();
    let ctx = Context::default();
    theme::install(&ctx);
    draw(&mut a, &ctx, SIZE, vec![]);
    a.run(Command::NewMesh);
    let sheet = a.editor.scene.active().unwrap().id;
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(DVec3::new(0., 1., 0.), DVec3::new(1., 0.02, 1.))
            .unwrap()
            .into();
    a.run_command_line("operandi.physics.cloth.make");
    (a, ctx, sheet)
}

#[test]
fn make_cloth_gives_the_mesh_its_cloth_tab() {
    let (mut a, ctx, sheet) = app_with_cloth();
    assert!(a.editor.scene.item(sheet).unwrap().is_cloth());
    assert!(a.property_tabs().contains(&physics_cloth_ui::CLOTH_TAB));
    assert!(!a.property_tabs().contains(&physics_ui::PHYSICS_TAB));
    for label in [
        "Stretch",
        "Pressure",
        "Keep Shape",
        "Mass per Length",
        "Thickness",
    ] {
        assert_eq!(
            physics_ui::control_command(physics_cloth_ui::CLOTH_TAB, label),
            Some("operandi.physics.cloth.set")
        );
    }
    for label in ["Freeze Simulation", "Duplicate and Freeze"] {
        assert_eq!(
            physics_ui::control_command(physics_cloth_ui::CLOTH_TAB, label),
            Some("operandi.physics.cloth.freeze")
        );
    }
    draw(&mut a, &ctx, SIZE, vec![]);
    a.run(Command::Undo);
    assert!(!a.editor.scene.item(sheet).unwrap().is_cloth());
    assert!(!a.property_tabs().contains(&physics_cloth_ui::CLOTH_TAB));
}

#[test]
fn simulated_cloth_shows_in_the_drawn_scene() {
    let (mut a, ctx, sheet) = app_with_cloth();
    let before = a.editor.scene.item(sheet).unwrap().mesh.vertices.clone();
    a.run_command_line("operandi.physics.simulate frame:12");
    a.run_command_line("operandi.time.set frame:12");
    draw(&mut a, &ctx, SIZE, vec![]);
    let shown = a
        .editor
        .evaluated(operandi_core::evaluate::Purpose::Final)
        .item(sheet)
        .unwrap()
        .mesh
        .vertices
        .clone();
    assert_eq!(shown.len(), before.len());
    assert!(shown[0].y < before[0].y - 0.1, "it fell: {:?}", shown[0]);
    assert_eq!(a.editor.scene.item(sheet).unwrap().mesh.vertices, before);
}

/// The Solid rows map to the cloth command, and a solid cloth shows its
/// own mesh points, not the interior ones the solver adds.
#[test]
fn a_solid_cloth_draws_its_own_points() {
    for label in [
        "Solid",
        "Tetrahedron Size",
        "Density",
        "Stiffness",
        "Poisson's Ratio",
    ] {
        assert_eq!(
            physics_ui::control_command(physics_cloth_ui::CLOTH_TAB, label),
            Some("operandi.physics.cloth.set"),
            "{label}"
        );
    }
    let mut a = Operandi::empty();
    let ctx = Context::default();
    theme::install(&ctx);
    draw(&mut a, &ctx, SIZE, vec![]);
    a.run(Command::NewMesh);
    let id = a.editor.scene.active().unwrap().id;
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(DVec3::new(0., 1., 0.), DVec3::splat(0.3))
            .unwrap()
            .into();
    a.run_command_line("operandi.physics.cloth.make");
    a.run_command_line("operandi.physics.cloth.set attr:solid value:true");
    a.run_command_line("operandi.physics.cloth.set attr:tetSize value:0.1");
    assert!(a.editor.scene.item(id).unwrap().cloth().unwrap().solid.on);
    draw(&mut a, &ctx, SIZE, vec![]);
    let before = a.editor.scene.item(id).unwrap().mesh.vertices.clone();
    a.run_command_line("operandi.physics.simulate frame:12");
    a.run_command_line("operandi.time.set frame:12");
    draw(&mut a, &ctx, SIZE, vec![]);
    let final_scene = a.editor.evaluated(operandi_core::evaluate::Purpose::Final);
    let shown = &final_scene.item(id).unwrap().mesh.vertices;
    assert_eq!(shown.len(), before.len());
    assert!(shown[0].y < before[0].y - 0.1, "it fell: {:?}", shown[0]);
}
/// The centre of the first drawn text that reads `label`.
fn text_at(output: &FullOutput, label: &str) -> Option<Pos2> {
    fn find(s: &egui::Shape, label: &str) -> Option<Pos2> {
        match s {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.visual_bounding_rect().center())
            }
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|s| find(s, label)),
            _ => None,
        }
    }
    output.shapes.iter().find_map(|s| find(&s.shape, label))
}

/// UIC-27: with Option (Alt) held, Freeze Simulation reads Duplicate and
/// Freeze. A click then makes a new mesh and keeps the cloth, also when
/// Option is let go before the mouse button; one undo takes it back. A
/// plain click still freezes the cloth itself.
#[test]
fn option_turns_freeze_simulation_into_duplicate_and_freeze() {
    // Tall, so the whole Cloth tab is on screen.
    const TALL: Vec2 = vec2(1440., 3200.);
    let (mut a, ctx, sheet) = app_with_cloth();
    a.run_command_line("operandi.physics.simulate frame:12");
    a.run_command_line("operandi.time.set frame:12");
    a.properties_tab = physics_cloth_ui::CLOTH_TAB.into();
    draw(&mut a, &ctx, TALL, vec![]);
    let out = draw(&mut a, &ctx, TALL, vec![]);
    let button = text_at(&out, "Freeze Simulation").expect("the freeze button");
    assert!(text_at(&out, "Duplicate and Freeze").is_none());
    let count = a.editor.scene.items.len();

    let alt = Modifiers::ALT;
    let out = draw_held(&mut a, &ctx, TALL, vec![Event::PointerMoved(button)], alt);
    assert!(text_at(&out, "Freeze Simulation").is_none());
    assert!(text_at(&out, "Duplicate and Freeze").is_some());
    draw_held(&mut a, &ctx, TALL, vec![pointer(button, true, alt)], alt);
    let none = Modifiers::NONE;
    draw_held(&mut a, &ctx, TALL, vec![pointer(button, false, none)], none);
    assert_eq!(a.editor.scene.items.len(), count + 1);
    let copy = a.editor.scene.active().unwrap();
    assert_ne!(copy.id, sheet);
    assert!(!copy.is_cloth());
    assert!(a.editor.scene.item(sheet).unwrap().is_cloth());

    a.run(Command::Undo);
    assert_eq!(a.editor.scene.items.len(), count);
    assert_eq!(a.editor.scene.active().unwrap().id, sheet);
    a.properties_tab = physics_cloth_ui::CLOTH_TAB.into();
    draw(&mut a, &ctx, TALL, vec![]);
    let out = draw(&mut a, &ctx, TALL, vec![Event::PointerMoved(button)]);
    let button = text_at(&out, "Freeze Simulation").expect("back to itself");
    draw(&mut a, &ctx, TALL, vec![pointer(button, true, none)]);
    draw(&mut a, &ctx, TALL, vec![pointer(button, false, none)]);
    assert_eq!(a.editor.scene.items.len(), count, "no new item");
    assert!(!a.editor.scene.item(sheet).unwrap().is_cloth());
}
