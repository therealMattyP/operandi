//! The Simulation tab of World items in the real app
//! (physics_world_ui.rs): the Dynamics menu's Add Shallow Water gives a
//! new item its tab, its rows map to `operandi.physics.world.set`, the
//! tab draws, and keys become titles. Core behaviour is in
//! operandi-core physics_shallow_tests.rs.
use crate::items::physics_world_ui::{WORLD_TAB, title_of};
use crate::tests::draw;
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);

#[test]
fn keys_become_titles() {
    assert_eq!(title_of("cellSize"), "Cell Size");
    assert_eq!(title_of("foam_half_life"), "Foam half life");
    assert_eq!(title_of("drop"), "Drop");
}

#[test]
fn add_shallow_water_gives_the_new_item_its_tab() {
    let mut a = Operandi::empty();
    let ctx = Context::default();
    theme::install(&ctx);
    draw(&mut a, &ctx, SIZE, vec![]);
    a.run_command_line("operandi.physics.solver.add");
    a.run_command_line("operandi.physics.world.add kind:shallow_water links:[]");
    let w = a.editor.scene.active().unwrap().id;
    assert!(a.editor.scene.item(w).unwrap().is_world());
    assert!(a.property_tabs().contains(&WORLD_TAB));
    for label in [
        "Enable",
        "Cell Size",
        "Fill Height",
        "Sources",
        "Rain",
        "Drag",
    ] {
        assert_eq!(
            crate::physics_ui::control_command(WORLD_TAB, label),
            Some("operandi.physics.world.set"),
            "{label}"
        );
    }
    // The tab draws without a panic, with and without a source, and
    // drawing it edits nothing.
    let before = a.editor.scene.item(w).unwrap().world_item().cloned();
    for _ in 0..2 {
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| a.world_tab(ui));
        });
    }
    assert_eq!(
        a.editor.scene.item(w).unwrap().world_item().cloned(),
        before
    );
    a.run(Command::NewMesh);
    let tap = a.editor.scene.active().unwrap().id;
    a.editor.scene.select_item(Some(w));
    a.run_command_line(&format!(
        "operandi.physics.world.set attr:links value:[{tap}]"
    ));
    assert_eq!(
        a.editor.scene.item(w).unwrap().world_item().unwrap().links,
        [tap]
    );
    let _ = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| a.world_tab(ui));
    });
}
