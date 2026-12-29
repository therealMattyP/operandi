//! The particle UI in the real app (physics_particle_ui.rs, physics stage
//! 4): Animate > Dynamics adds particles, the Particles and Particle
//! Emitter tabs, the emitter's glyph for every type, and simulated
//! particles drawn and replicated. Core behaviour is in
//! operandi-core/tests/physics_particles.rs.
use crate::tests::draw;
use crate::*;
use operandi_core::physics_particles::EmitterShape;

const SIZE: Vec2 = vec2(1440., 900.);

fn app() -> (Operandi, Context) {
    let mut a = Operandi::empty();
    let ctx = Context::default();
    theme::install(&ctx);
    draw(&mut a, &ctx, SIZE, vec![]);
    (a, ctx)
}

/// Add Particles makes a Particles item (its own tab) and an emitter (its
/// own tab, a glyph for every type); a second emitter comes from Add
/// Emitter; each step undoes in one go.
#[test]
fn particles_and_emitters_have_their_tabs_and_glyphs() {
    let (mut a, ctx) = app();
    a.run_command_line("operandi.physics.particles.add type:disc position:[0,2,0]");
    let system = a.editor.scene.active().unwrap().id;
    assert!(a.editor.scene.item(system).unwrap().is_particles());
    assert_eq!(a.property_tabs()[0], physics_particle_ui::PARTICLES_TAB);
    let emitter = a.editor.scene.particle_emitters().next().unwrap().id;
    a.editor.scene.select_item(Some(emitter));
    assert_eq!(a.property_tabs()[0], physics_particle_ui::EMITTER_TAB);
    draw(&mut a, &ctx, SIZE, vec![]);
    let r = Rect::from_min_size(Pos2::ZERO, SIZE);
    for shape in EmitterShape::ALL {
        if shape == EmitterShape::Surface {
            continue;
        }
        a.run_command_line(&format!(
            "operandi.physics.emitter.set attr:type value:{}",
            shape.word()
        ));
        let item = a.editor.scene.item(emitter).unwrap().clone();
        let marks = a.particle_emitter_marks(&item, r, 1.0).unwrap();
        assert!(!marks.is_empty(), "{shape:?} draws something");
    }
    a.run(Command::Undo);
    let shape = |a: &Operandi| {
        a.editor
            .scene
            .item(emitter)
            .unwrap()
            .particle_emitter()
            .unwrap()
            .shape
    };
    assert_eq!(
        shape(&a),
        EmitterShape::Elements,
        "the step before Water Crests"
    );
    a.editor.scene.select_item(Some(system));
    a.run_command_line("operandi.physics.emitter.add type:sphere");
    assert_eq!(a.editor.scene.particle_emitters().count(), 2);
    a.run(Command::Undo);
    assert_eq!(a.editor.scene.particle_emitters().count(), 1);
}

/// Simulated particles show at the current frame and draw without
/// trouble; Replicate on Particles puts a copy of the selected mesh on
/// every particle.
#[test]
fn particles_simulate_draw_and_replicate() {
    let (mut a, ctx) = app();
    a.run_command_line("operandi.physics.particles.add position:[0,3,0]");
    let system = a.editor.scene.active().unwrap().id;
    a.run(Command::NewMesh);
    let rock = a.editor.scene.active().unwrap().id;
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(DVec3::ZERO, DVec3::splat(0.1))
            .unwrap()
            .into();
    a.run_command_line("operandi.physics.simulate frame:24");
    a.run_command_line("operandi.time.set frame:24");
    draw(&mut a, &ctx, SIZE, vec![]);
    let shown = a
        .editor
        .scene
        .particle_points
        .get(system)
        .map_or(0, |p| p.data.len());
    assert!(shown > 20, "{shown} particles shown");
    a.editor.scene.select_item(Some(system));
    a.editor.scene.toggle_item(rock);
    a.run_command_line("operandi.physics.particles.replicate");
    let rep = a.editor.scene.active().unwrap().id;
    assert_eq!(
        a.editor
            .scene
            .item(rep)
            .unwrap()
            .replicator
            .as_deref()
            .unwrap()
            .point_source,
        system
    );
    draw(&mut a, &ctx, SIZE, vec![]);
    let copies = a
        .editor
        .evaluated(operandi_core::evaluate::Purpose::Final)
        .items
        .iter()
        .filter(|i| i.instance_of == Some(rock))
        .count();
    assert_eq!(copies, shown);
}

#[test]
fn particles_draw_as_lit_balls() {
    let ball = crate::physics_particle_ui::Ball::new(egui::Color32::from_rgb(100, 150, 200));
    assert_eq!(ball.body, egui::Color32::from_rgb(100, 150, 200));
    for (rim, body, light) in [
        (ball.rim.r(), 100, ball.light.r()),
        (ball.rim.g(), 150, ball.light.g()),
        (ball.rim.b(), 200, ball.light.b()),
    ] {
        assert!(rim < body && body < light, "dark rim, lit highlight");
    }
}

/// Far particles stay lit balls: even the smallest ball is shaded, not a
/// flat dot (Leo, 2026-12-10).
#[test]
fn far_particles_stay_lit_balls() {
    use crate::physics_particle_ui::{Ball, MIN_BALL};
    assert!(Ball::shaded(MIN_BALL));
    assert!(Ball::shaded(2.0), "2 points was flat before");
}

/// The Values section on the emitter and Material Body tabs: rows for
/// the values set, Add Value and New Value run the set commands, and a
/// liquid's section draws greyed.
#[test]
fn values_rows_draw_on_emitter_and_material_tabs() {
    let (mut a, ctx) = app();
    a.run_command_line("operandi.physics.particles.add position:[0,2,0]");
    let emitter = a.editor.scene.particle_emitters().next().unwrap().id;
    a.run_command_line(&format!(
        "operandi.physics.emitter.set item:{emitter} attr:value name:stick value:1"
    ));
    a.run_command_line(&format!(
        "operandi.physics.emitter.set item:{emitter} attr:value name:heat value:0.5"
    ));
    let values = |a: &Operandi| {
        let e = a
            .editor
            .scene
            .item(emitter)
            .unwrap()
            .particle_emitter()
            .unwrap();
        e.values.keys().cloned().collect::<Vec<_>>()
    };
    assert_eq!(values(&a), ["heat", "stick"]);
    for label in ["stick", "Add Value", "New Value"] {
        assert_eq!(
            physics_ui::control_command(physics_particle_ui::EMITTER_TAB, label),
            Some("operandi.physics.emitter.set")
        );
    }
    a.editor.scene.select_item(Some(emitter));
    let _ = Context::default().run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| a.physics_emitter_tab(ui));
    });
    a.run(Command::NewMesh);
    let water = a.editor.scene.active().unwrap().id;
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(DVec3::new(3., 1., 0.), DVec3::splat(0.4))
            .unwrap()
            .into();
    for line in [
        format!("operandi.physics.continuum.make item:{water} type:liquid"),
        format!("operandi.physics.continuum.set item:{water} attr:value name:sleep value:1"),
    ] {
        a.run_command_line(&line);
    }
    let c = a.editor.scene.item(water).unwrap().continuum().unwrap();
    assert_eq!(c.values.get("sleep"), Some(&1.0));
    a.editor.scene.select_item(Some(water));
    let _ = Context::default().run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| a.physics_continuum_tab(ui));
    });
    a.run(Command::Undo);
    assert!(
        a.editor
            .scene
            .item(water)
            .unwrap()
            .continuum()
            .unwrap()
            .values
            .is_empty()
    );
    draw(&mut a, &ctx, SIZE, vec![]);
}

/// The Cloth tab shows a cloth's values, and its rows go to cloth.set;
/// the Smoke Source tab's Emit by Value goes to sourceSet.
#[test]
fn cloth_values_and_emit_by_value_draw() {
    let (mut a, _) = app();
    a.run(Command::NewMesh);
    let flag = a.editor.scene.active().unwrap().id;
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(DVec3::ZERO, DVec3::splat(0.4))
            .unwrap()
            .into();
    for line in [
        format!("operandi.physics.cloth.make item:{flag}"),
        format!("operandi.physics.cloth.set item:{flag} attr:value name:burn value:0"),
    ] {
        a.run_command_line(&line);
    }
    let cloth = a.editor.scene.item(flag).unwrap().cloth().unwrap();
    assert_eq!(cloth.values.get("burn"), Some(&0.0));
    for label in ["burn", "Add Value", "New Value"] {
        assert_eq!(
            physics_ui::control_command(physics_cloth_ui::CLOTH_TAB, label),
            Some("operandi.physics.cloth.set")
        );
    }
    a.editor.scene.select_item(Some(flag));
    let _ = Context::default().run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| a.physics_cloth_tab(ui));
    });
    assert_eq!(
        physics_ui::control_command(physics_smoke_ui::SOURCE_TAB, "Emit by Value"),
        Some("operandi.physics.smoke.sourceSet")
    );
    a.run(Command::Undo);
    assert!(
        a.editor
            .scene
            .item(flag)
            .unwrap()
            .cloth()
            .unwrap()
            .values
            .is_empty()
    );
}

/// Keep Apart on the Particles tab and a Surface force with its mesh draw,
/// and the rows run their set commands.
#[test]
fn keep_apart_and_a_surface_force_draw() {
    let (mut a, _) = app();
    a.run(Command::NewMesh);
    let cube = a.editor.scene.active().unwrap().id;
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(DVec3::ZERO, DVec3::ONE)
            .unwrap()
            .into();
    a.editor.scene.select_item(None);
    a.run_command_line("operandi.physics.particles.add position:[0,1,0]");
    let s = a.editor.scene.particle_systems().next().unwrap().id;
    a.run_command_line(&format!(
        "operandi.physics.particles.set item:{s} attr:keepApart value:on"
    ));
    assert!(
        a.editor
            .scene
            .item(s)
            .unwrap()
            .particles()
            .unwrap()
            .keep_apart
    );
    assert_eq!(
        physics_ui::control_command(physics_particle_ui::PARTICLES_TAB, "Keep Apart"),
        Some("operandi.physics.particles.set")
    );
    a.editor.scene.select_item(Some(s));
    let _ = Context::default().run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| a.physics_particles_tab(ui));
    });

    a.editor.scene.select_item(None);
    a.run_command_line("operandi.physics.force.add type:surface");
    let force = a.editor.scene.active().unwrap().id;
    a.run_command_line(&format!(
        "operandi.physics.force.set item:{force} attr:surface value:{cube}"
    ));
    let f = a.editor.scene.item(force).unwrap().physics_force().unwrap();
    assert_eq!(f.surface, Some(cube));
    assert_eq!(
        physics_ui::control_command(physics_force_ui::FORCE_TAB, "Surface"),
        Some("operandi.physics.force.set")
    );
    a.editor.scene.select_item(Some(force));
    let _ = Context::default().run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| a.physics_force_tab(ui));
    });
    a.run(Command::Undo);
    let f = a.editor.scene.item(force).unwrap().physics_force().unwrap();
    assert_eq!(f.surface, None);
}

/// Display Size draws the particles bigger or smaller, only on screen:
/// the radius the graphics card gets and the largest ball grow with it,
/// and its row runs the set command.
#[test]
fn display_size_scales_only_the_drawn_balls() {
    let (mut a, ctx) = app();
    a.run_command_line("operandi.physics.particles.add position:[0,3,0]");
    let s = a.editor.scene.active().unwrap().id;
    a.run_command_line("operandi.physics.simulate frame:12");
    a.run_command_line("operandi.time.set frame:12");
    draw(&mut a, &ctx, SIZE, vec![]);
    let drawn = |a: &Operandi| {
        let draw = physics_particle_ui::point_draws(&a.editor.scene)
            .find(|d| d.item == s)
            .expect("the particles draw");
        let p = draw
            .payload
            .downcast_ref::<crate::particle_gpu::Payload>()
            .unwrap();
        (p.radius, p.screen_radius)
    };
    let (radius, [lo, hi]) = drawn(&a);
    a.run_command_line(&format!(
        "operandi.physics.particles.set item:{s} attr:displaySize value:2.5"
    ));
    draw(&mut a, &ctx, SIZE, vec![]);
    let (bigger, [lo2, hi2]) = drawn(&a);
    assert!((bigger - radius * 2.5).abs() < 1e-12, "{radius} {bigger}");
    assert_eq!(lo2, lo, "far balls keep their smallest size");
    assert!((hi2 - hi * 2.5).abs() < 1e-4, "{hi} {hi2}");
    assert_eq!(
        physics_ui::control_command(physics_particle_ui::PARTICLES_TAB, "Display Size"),
        Some("operandi.physics.particles.set")
    );
    a.editor.scene.select_item(Some(s));
    let _ = Context::default().run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| a.physics_particles_tab(ui));
    });
}
