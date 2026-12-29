//! The Whitewater UI in the real app (physics_whitewater_ui.rs): Add
//! Whitewater gives a new item its Whitewater tab, its rows and button
//! map to the commands, the tab draws, the button is greyed on anything
//! but a liquid, and the whitewater shows in the drawn scene once a
//! splash is simulated. Core behaviour is in
//! operandi-core/tests/physics_whitewater.rs.
use crate::items::physics_whitewater_ui::{WHITEWATER_TAB, shown_line};
use crate::tests::draw;
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);

/// A 0.4 m block at y = 1 made liquid, in a small domain, with a
/// whitewater that makes a lot as soon as the liquid moves.
fn app_with_whitewater() -> (Operandi, Context, u64, u64) {
    let mut a = Operandi::empty();
    let ctx = Context::default();
    theme::install(&ctx);
    draw(&mut a, &ctx, SIZE, vec![]);
    a.run(Command::NewMesh);
    let block = a.editor.scene.active().unwrap().id;
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(DVec3::new(0., 1., 0.), DVec3::splat(0.4))
            .unwrap()
            .into();
    a.run_command_line("operandi.physics.continuum.make type:liquid");
    a.run_command_line(
        "operandi.physics.continuum.set attr:domain value:[-0.6,0,-0.6,0.6,1.4,0.6]",
    );
    a.run_command_line("operandi.physics.whitewater.add");
    let white = a.editor.scene.active().unwrap().id;
    for (attr, value) in [
        ("waveCrestRate", "4000"),
        ("trappedAirRate", "4000"),
        ("speedFrom", "0.1"),
        ("speedTo", "1"),
        ("trappedAirFrom", "0.5"),
        ("trappedAirTo", "4"),
    ] {
        a.run_command_line(&format!(
            "operandi.physics.whitewater.set attr:{attr} value:{value}"
        ));
    }
    (a, ctx, block, white)
}

#[test]
fn add_whitewater_gives_the_new_item_its_tab() {
    let (mut a, ctx, block, white) = app_with_whitewater();
    assert_ne!(block, white);
    let item = a.editor.scene.item(white).unwrap();
    assert_eq!(item.whitewater().unwrap().source, Some(block));
    assert_eq!(item.whitewater().unwrap().wave_crest_rate, 4000.0);
    // Its own picture in the lists, and the liquid keeps the mesh's.
    use crate::{icons::Icon, render::item_icons::row_icon, tree_list::RowIcon};
    assert_eq!(row_icon(item), RowIcon::Icon(Icon::ListWhitewater));
    let liquid = a.editor.scene.item(block).unwrap();
    assert_eq!(row_icon(liquid), RowIcon::Icon(Icon::ListMesh));
    assert!(a.property_tabs().contains(&WHITEWATER_TAB));
    for label in [
        "Enable",
        "Liquid",
        "Wave Crest Rate",
        "Crest Sharpness From",
        "Crest Sharpness To",
        "Trapped Air Rate",
        "Trapped Air From",
        "Trapped Air To",
        "Speed From",
        "Speed To",
        "Foam Lifetime From",
        "Foam Lifetime To",
        "Buoyancy",
        "Bubble Drag",
        "Spray Drag",
        "Most Particles",
        "Seed",
    ] {
        assert_eq!(
            physics_ui::control_command(WHITEWATER_TAB, label),
            Some("operandi.physics.whitewater.set"),
            "{label}"
        );
    }
    assert_eq!(
        physics_ui::control_command(physics_continua_ui::MATERIAL_TAB, "Add Whitewater"),
        Some("operandi.physics.whitewater.add")
    );
    draw(&mut a, &ctx, SIZE, vec![]);
    let _ = Context::default().run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| a.whitewater_tab(ui));
    });
    // Drawing the tab edits nothing.
    assert_eq!(
        a.editor
            .scene
            .item(white)
            .unwrap()
            .whitewater()
            .unwrap()
            .wave_crest_rate,
        4000.0
    );
    for _ in 0..7 {
        a.run(Command::Undo);
    }
    assert!(a.editor.scene.item(white).is_none());
    assert!(!a.property_tabs().contains(&WHITEWATER_TAB));
}

#[test]
fn add_whitewater_is_for_liquids_only() {
    let (mut a, ctx, block, white) = app_with_whitewater();
    let state = |a: &mut Operandi| a.line_state("operandi.physics.whitewater.add").unwrap();
    // The whitewater itself is selected: not a liquid.
    assert_eq!(a.editor.scene.selection.item, Some(white));
    assert_eq!(
        state(&mut a).unavailable.as_deref(),
        Some("Select a liquid")
    );
    a.editor.scene.select_item(Some(block));
    assert_eq!(state(&mut a).unavailable, None);
    // The liquid's own tab has the button, and it draws.
    assert!(
        a.property_tabs()
            .contains(&physics_continua_ui::MATERIAL_TAB)
    );
    draw(&mut a, &ctx, SIZE, vec![]);
    let _ = Context::default().run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| a.physics_continuum_tab(ui));
    });
    assert_eq!(a.editor.scene.whitewaters().count(), 1);
    // Sand makes none: the command says so.
    a.run_command_line("operandi.physics.continuum.set attr:type value:sand");
    assert_eq!(
        state(&mut a).unavailable.as_deref(),
        Some("Select a liquid")
    );
}

#[test]
fn the_whitewater_shows_as_points_in_the_drawn_scene() {
    let (mut a, ctx, _, white) = app_with_whitewater();
    a.run_command_line("operandi.physics.simulate frame:16");
    a.run_command_line("operandi.time.set frame:16");
    draw(&mut a, &ctx, SIZE, vec![]);
    let shown = a
        .editor
        .evaluated(operandi_core::evaluate::Purpose::Final)
        .item(white)
        .unwrap()
        .mesh
        .clone();
    assert!(shown.vertices.len() > 50, "{}", shown.vertices.len());
    assert!(shown.faces.is_empty(), "points only");
    assert!(a.editor.scene.item(white).unwrap().mesh.vertices.is_empty());
    // The tab says how much there is at the frame shown.
    let _ = Context::default().run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| a.whitewater_tab(ui));
    });
    assert_eq!(shown_line(0), "No whitewater at this frame");
    assert_eq!(shown_line(1), "1 particle at this frame");
    assert_eq!(shown_line(2500), "2500 particles at this frame");
}
