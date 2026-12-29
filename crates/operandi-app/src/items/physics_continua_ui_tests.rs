//! The sand, snow, soil and liquid UI in the real app
//! (physics_continua_ui.rs, physics stages 8 and 10): Make Sand gives a
//! mesh its Material Body tab, its rows and buttons map to the commands,
//! the tab draws for every type, and the simulated grains show in the
//! drawn scene. Core behaviour is in operandi-core/tests/physics_continua.rs.
use crate::tests::draw;
use crate::*;
use operandi_core::physics_continua::ContinuumKind;

const SIZE: Vec2 = vec2(1440., 900.);

/// A 0.4 m block at y = 1 made sand, in a small domain.
fn app_with_sand() -> (Operandi, Context, u64) {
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
    a.run_command_line("operandi.physics.continuum.make type:sand");
    a.run_command_line("operandi.physics.continuum.set attr:domainMargin value:0.3");
    (a, ctx, block)
}

#[test]
fn make_sand_gives_the_mesh_its_material_tab() {
    let (mut a, ctx, block) = app_with_sand();
    assert!(a.editor.scene.item(block).unwrap().is_continuum());
    assert!(
        a.property_tabs()
            .contains(&physics_continua_ui::MATERIAL_TAB)
    );
    assert!(!a.property_tabs().contains(&physics_cloth_ui::CLOTH_TAB));
    for label in ["Resolution", "Friction Angle", "Splashiness", "Margin"] {
        assert_eq!(
            physics_ui::control_command(physics_continua_ui::MATERIAL_TAB, label),
            Some("operandi.physics.continuum.set")
        );
    }
    assert_eq!(
        physics_ui::control_command(physics_continua_ui::MATERIAL_TAB, "Remove Material"),
        Some("operandi.physics.continuum.remove")
    );
    draw(&mut a, &ctx, SIZE, vec![]);
    a.run(Command::Undo);
    a.run(Command::Undo);
    assert!(!a.editor.scene.item(block).unwrap().is_continuum());
    assert!(
        !a.property_tabs()
            .contains(&physics_continua_ui::MATERIAL_TAB)
    );
}

#[test]
fn the_tab_draws_for_every_type() {
    let (mut a, ctx, block) = app_with_sand();
    for kind in ContinuumKind::ALL {
        a.run_command_line(&format!(
            "operandi.physics.continuum.set attr:type value:{}",
            kind.word()
        ));
        assert_eq!(
            a.editor
                .scene
                .item(block)
                .unwrap()
                .continuum()
                .unwrap()
                .kind,
            kind
        );
        let _ = Context::default().run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| a.physics_continuum_tab(ui));
        });
        draw(&mut a, &ctx, SIZE, vec![]);
    }
}

#[test]
fn simulated_sand_shows_as_points_in_the_drawn_scene() {
    let (mut a, ctx, block) = app_with_sand();
    let before = a.editor.scene.item(block).unwrap().mesh.vertices.clone();
    a.run_command_line("operandi.physics.simulate frame:12");
    a.run_command_line("operandi.time.set frame:12");
    draw(&mut a, &ctx, SIZE, vec![]);
    let shown = a
        .editor
        .evaluated(operandi_core::evaluate::Purpose::Final)
        .item(block)
        .unwrap()
        .mesh
        .clone();
    assert!(shown.vertices.len() > 300, "{}", shown.vertices.len());
    assert_eq!(shown.faces.len(), 0);
    assert_eq!(a.editor.scene.item(block).unwrap().mesh.vertices, before);
}

/// Draws the Material Body tab once on its own.
fn draw_tab(a: &mut Operandi) {
    let _ = Context::default().run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| a.physics_continuum_tab(ui));
    });
}

#[test]
fn showing_the_types_own_values_writes_nothing() {
    // The rows show the type's own numbers where the body has none; just
    // drawing them must not turn them into set values.
    let (mut a, ctx, block) = app_with_sand();
    for kind in ContinuumKind::ALL {
        a.run_command_line(&format!(
            "operandi.physics.continuum.set attr:type value:{}",
            kind.word()
        ));
        let before = a.editor.scene.item(block).unwrap().continuum().cloned();
        draw_tab(&mut a);
        draw(&mut a, &ctx, SIZE, vec![]);
        let after = a.editor.scene.item(block).unwrap().continuum().cloned();
        assert_eq!(after, before, "{kind:?}");
        assert!(!after.unwrap().has_fine_material_settings(), "{kind:?}");
    }
}

#[test]
fn every_preset_draws_and_stays_put() {
    let (mut a, _ctx, block) = app_with_sand();
    for p in operandi_core::physics_continua::CONTINUUM_PRESETS {
        a.run_command_line(&format!(
            "operandi.physics.continuum.set attr:preset value:{}",
            p.word
        ));
        let before = a.editor.scene.item(block).unwrap().continuum().cloned();
        draw_tab(&mut a);
        assert_eq!(
            a.editor.scene.item(block).unwrap().continuum().cloned(),
            before,
            "{}",
            p.word
        );
    }
    for label in [
        "Preset",
        "Poisson's Ratio",
        "Critical Compression",
        "Hardening",
        "Bulk Modulus",
    ] {
        assert_eq!(
            physics_ui::control_command(physics_continua_ui::MATERIAL_TAB, label),
            Some("operandi.physics.continuum.set")
        );
    }
}

#[test]
fn an_edited_value_becomes_the_bodys_own() {
    use operandi_core::physics_continua::{ContinuumEdit, ContinuumSettings};
    let old = ContinuumSettings::of(ContinuumKind::Snow).resolved();
    let mut next = old.clone();
    next.hardening = Some(4.0);
    assert_eq!(
        physics_continua_ui::continuum_change(&old, &next),
        Some(ContinuumEdit::Hardening(Some(4.0)))
    );
    let mut next = old.clone();
    next.stiffness = 2.0e5;
    assert_eq!(
        physics_continua_ui::continuum_change(&old, &next),
        Some(ContinuumEdit::Stiffness(2.0e5))
    );
    assert_eq!(physics_continua_ui::continuum_change(&old, &old), None);
}

/// A selected material body shows the box it is simulated in, down to the
/// collider under it, not only the box its Domain rows spell out.
#[test]
fn the_shown_domain_is_the_simulated_one() {
    let (mut a, ctx, block) = app_with_sand();
    a.run_command_line("operandi.physics.continuum.set attr:grow value:off");
    let domain = |a: &Operandi| {
        let item = a.editor.scene.item(block).unwrap();
        a.material_domain(item).unwrap()
    };
    draw(&mut a, &ctx, SIZE, vec![]);
    let ([lo, hi], simulated) = domain(&a);
    assert!(simulated);
    let close = |a: DVec3, b: DVec3| a.distance(b) < 1e-5;
    assert!(close(lo, DVec3::new(-0.5, 0.5, -0.5)), "{lo}");
    assert!(close(hi, DVec3::new(0.5, 1.5, 0.5)), "{hi}");
    // A collider on the ground: the box reaches down to it.
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(DVec3::new(0., -0.1, 0.), DVec3::new(4., 0.2, 4.))
            .unwrap()
            .into();
    a.run_command_line("operandi.physics.makeCollider");
    a.editor.scene.select_item(Some(block));
    draw(&mut a, &ctx, SIZE, vec![]);
    let ([lo, _], simulated) = domain(&a);
    assert!(simulated && lo.y < 0.01, "the box reaches the ground: {lo}");
}

/// With Grow on the shown box follows the material down.
#[test]
fn a_growing_domain_shows_around_the_material() {
    let (mut a, _, block) = app_with_sand();
    a.run_command_line("operandi.physics.simulate frame:20");
    let t = a.editor.scene.time.rate.tick_of(20);
    a.editor.set_current_time(t, false).unwrap();
    let item = a.editor.scene.item(block).unwrap();
    let ([lo, hi], simulated) = a.material_domain(item).unwrap();
    assert!(simulated);
    assert!(hi.y < 0.0, "it fell past its first box: {lo} to {hi}");
    assert!((hi - lo).max_element() < 0.6, "only around the sand");
}

/// Take In (PHYS-Q51): a liquid lists Particles items, cloths and
/// Material Bodies that aren't liquid, never itself, and each row is its
/// own edit.
#[test]
fn a_liquid_takes_in_particles_cloth_and_material_but_no_liquid() {
    use operandi_core::physics_continua::{ContinuumEdit, ContinuumSettings};
    let (mut a, ctx, block) = app_with_sand();
    a.run_command_line("operandi.physics.continuum.set attr:type value:liquid");
    a.run_command_line("operandi.physics.particles.add position:[0,1,0]");
    let particles = a.editor.scene.particle_systems().next().unwrap().id;
    let sources = super::physics_liquid_take_ui::take_sources(&a.editor.scene, block);
    let ids: Vec<Option<u64>> = sources.iter().map(|s| s.0).collect();
    assert_eq!(sources[0], (None, "Nothing".to_string()));
    assert!(ids.contains(&Some(particles)));
    assert!(!ids.contains(&Some(block)), "not the liquid itself");
    a.editor.scene.select_item(Some(block));
    let _ = Context::default().run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| a.physics_continuum_tab(ui));
    });
    draw(&mut a, &ctx, SIZE, vec![]);
    let old = ContinuumSettings::default();
    let mut next = old.clone();
    next.fill_mesh = false;
    assert_eq!(
        physics_continua_ui::continuum_change(&old, &next),
        Some(ContinuumEdit::FillMesh(false))
    );
    let mut next = old.clone();
    next.take_from = Some(particles);
    assert_eq!(
        physics_continua_ui::continuum_change(&old, &next),
        Some(ContinuumEdit::TakeFrom(Some(particles)))
    );
    let mut next = old.clone();
    next.take_by = "pop".into();
    assert_eq!(
        physics_continua_ui::continuum_change(&old, &next),
        Some(ContinuumEdit::TakeBy("pop".into()))
    );
}
