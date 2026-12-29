//! The physics UI in the real app (physics_ui.rs): the Physics and
//! Dynamics Solver tabs, the per-frame refresh of simulated poses after
//! undo, and the cache file written on save and read on open. Core
//! behaviour is in operandi-core/tests/physics_core.rs.
use crate::tests::draw;
use crate::*;
use operandi_core::physics_commands::PhysicsCommand;
use operandi_core::physics_items::BodyRole;

const SIZE: Vec2 = vec2(1440., 900.);

/// A box 3 m up over a ground slab, both bodies, drawn twice.
fn setup() -> (Operandi, Context, u64) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    let ground = a.editor.scene.active().unwrap().id;
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(DVec3::ZERO, DVec3::new(20., 1., 20.))
            .unwrap()
            .into();
    a.editor.scene.active_mut().unwrap().transform.translation = DVec3::new(0., -0.5, 0.);
    a.run(Command::Physics(PhysicsCommand::Make {
        items: vec![ground],
        role: BodyRole::Collider,
    }));
    a.run(Command::NewMesh);
    let body = a.editor.scene.active().unwrap().id;
    a.editor.scene.active_mut().unwrap().transform.translation = DVec3::new(0., 3., 0.);
    a.run(Command::Physics(PhysicsCommand::Make {
        items: vec![body],
        role: BodyRole::Dynamic,
    }));
    let ctx = Context::default();
    theme::install(&ctx);
    for _ in 0..2 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx, body)
}

fn height(a: &Operandi, id: u64) -> f64 {
    a.editor.scene.world_matrix(id).unwrap().w_axis.y
}

/// A mesh body has a Physics tab; a Dynamics Solver has its own tab.
#[test]
fn bodies_and_solvers_have_their_tabs() {
    let (mut a, _ctx, body) = setup();
    assert!(a.property_tabs().contains(&physics_ui::PHYSICS_TAB));
    let solver = a.editor.scene.dynamics_solvers().next().unwrap().id;
    a.editor.scene.select_item(Some(solver));
    assert_eq!(a.property_tabs()[0], physics_ui::SOLVER_TAB);
    a.editor.scene.select_item(Some(body));
    assert!(a.property_tabs().contains(&physics_ui::PHYSICS_TAB));
}

/// Only bodies have a Physics tab; Animate > Dynamics makes an item one,
/// and undo restores the ordinary mesh.
#[test]
fn only_bodies_have_a_physics_tab() {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    assert!(!a.property_tabs().contains(&physics_ui::PHYSICS_TAB));
    let make = "operandi.physics.makeDynamic";
    assert!(a.line_enabled(make));
    assert!(a.line_enabled("operandi.physics.solver.add"));
    a.run_command_line(make);
    assert!(a.property_tabs().contains(&physics_ui::PHYSICS_TAB));
    a.run(Command::Undo);
    assert!(!a.property_tabs().contains(&physics_ui::PHYSICS_TAB));
}

/// Simulate, go to a frame, undo a setup edit: the shown pose follows
/// the cache every frame without a time change.
#[test]
fn poses_follow_the_cache_after_undo() {
    let (mut a, ctx, body) = setup();
    a.run_command_line("operandi.physics.simulate");
    a.run_command_line("operandi.time.set frame:40");
    draw(&mut a, &ctx, SIZE, vec![]);
    let landed = height(&a, body);
    assert!(landed < 1.0, "landed: {landed}");
    a.run_command_line(&format!(
        "operandi.physics.set item:{body} attr:density value:400"
    ));
    a.run(Command::Undo);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!((height(&a, body) - landed).abs() < 1e-9);
    assert_eq!(
        a.editor.scene.item(body).unwrap().transform.translation.y,
        3.0
    );
}

/// Saving writes the cache beside the scene; opening reads it back, and
/// simulating never marks the scene changed.
#[test]
fn the_cache_saves_and_opens_with_the_scene() {
    let (mut a, ctx, body) = setup();
    let dir = std::env::temp_dir().join(format!("operandi-physics-ui-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("drop.opscene");
    assert!(a.save(path.clone()));
    a.run_command_line("operandi.physics.simulate");
    assert_eq!(
        a.editor.scene, a.saved,
        "simulating doesn't dirty the scene"
    );
    assert!(a.save(path.clone()));
    assert!(operandi_core::physics_runtime::cache_path(&path).exists());
    let scene = operandi_core::persistence::load(&path).unwrap();
    a.open_loaded(path, scene);
    a.run_command_line("operandi.time.set frame:40");
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(height(&a, body) < 1.0);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A Dynamics Force from Animate > Dynamics has its own tab and draws an
/// arrow (or ring) for every type, with its falloff outline (physics
/// stage 3; the push itself is tested in core).
#[test]
fn a_force_has_its_tab_and_marks_and_pushes() {
    use operandi_core::physics_forces::{FalloffKind, ForceType};
    let (mut a, ctx, body) = setup();
    a.run_command_line("operandi.physics.force.add type:wind position:[0,3,0]");
    let force = a.editor.scene.active().unwrap().id;
    assert!(a.editor.scene.item(force).unwrap().is_physics_force());
    assert_eq!(a.property_tabs()[0], physics_force_ui::FORCE_TAB);
    draw(&mut a, &ctx, SIZE, vec![]);
    let r = Rect::from_min_size(Pos2::ZERO, SIZE);
    for kind in ForceType::ALL {
        a.run_command_line(&format!(
            "operandi.physics.force.set attr:type value:{}",
            kind.word()
        ));
        let item = a.editor.scene.item(force).unwrap().clone();
        let marks = a.physics_force_marks(&item, r, 1.0).unwrap();
        assert!(!marks.is_empty(), "{kind:?} draws something");
    }
    a.run_command_line("operandi.physics.force.set attr:falloff value:box");
    let item = a.editor.scene.item(force).unwrap().clone();
    assert_eq!(item.physics_force().unwrap().falloff, FalloffKind::Box);
    let with_box = a.physics_force_marks(&item, r, 1.0).unwrap().len();
    a.run_command_line("operandi.physics.force.set attr:falloff value:none");
    let item = a.editor.scene.item(force).unwrap().clone();
    assert_eq!(
        a.physics_force_marks(&item, r, 1.0).unwrap().len() + 12,
        with_box,
        "a box falloff adds its 12 edges"
    );
    // Its tab edits go through one undo step each.
    a.run(Command::Undo);
    let item = a.editor.scene.item(force).unwrap();
    assert_eq!(item.physics_force().unwrap().falloff, FalloffKind::Box);
    assert!(a.editor.scene.item(body).is_some());
}

/// The Goal rows: picking a goal goes through the body edit and one undo
/// takes it back; a collider's goal rows are greyed (stage 3).
#[test]
fn a_goal_is_a_body_edit() {
    let (mut a, _ctx, body) = setup();
    let target = a.editor.scene.add_locator().unwrap();
    a.editor.scene.select_item(Some(body));
    a.run_command_line(&format!("operandi.physics.set attr:goal value:{target}"));
    let goal = |a: &Operandi| {
        a.editor
            .scene
            .item(body)
            .unwrap()
            .physics_body()
            .unwrap()
            .goal
    };
    assert_eq!(goal(&a), Some(target));
    a.run(Command::Undo);
    assert_eq!(goal(&a), None);
}

/// An Instancer becomes a body from Animate > Dynamics (stage 5): it gets
/// the Physics tab, and Freeze Simulation is offered only once it is one.
#[test]
fn an_instancer_gets_the_physics_tab_and_freeze() {
    let mut a = Operandi::empty();
    let rep = a.editor.scene.add_replicator().unwrap();
    a.editor.scene.select_item(Some(rep));
    assert!(!a.property_tabs().contains(&physics_ui::PHYSICS_TAB));
    let freeze = "operandi.physics.replicas.freeze";
    assert!(!a.line_enabled(freeze));
    a.run_command_line("operandi.physics.makeDynamic");
    if !cfg!(feature = "physics") {
        return;
    }
    assert!(a.property_tabs().contains(&physics_ui::PHYSICS_TAB));
    assert!(a.line_enabled(freeze));
}

/// The solver tab draws its three parts without changing the solver,
/// whether or not anything uses the greyed settings.
#[test]
fn the_solver_tab_draws_its_parts_and_changes_nothing() {
    let (mut a, ctx, _body) = setup();
    let solver = a.editor.scene.dynamics_solvers().next().unwrap().id;
    a.editor.scene.select_item(Some(solver));
    let before = a
        .editor
        .scene
        .item(solver)
        .unwrap()
        .dynamics_solver()
        .cloned();
    for _ in 0..2 {
        let _ = Context::default().run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| a.dynamics_solver_tab(ui));
        });
        draw(&mut a, &ctx, SIZE, vec![]);
        // Second round: a solver with nothing in it, every part greyed.
        a.run(Command::Physics(PhysicsCommand::AddSolver));
    }
    assert_eq!(
        a.editor
            .scene
            .item(solver)
            .unwrap()
            .dynamics_solver()
            .cloned(),
        before
    );
    for label in ["Method", "Iterations", "Substeps", "Compute", "Seed"] {
        assert_eq!(
            physics_ui::control_command(physics_ui::SOLVER_TAB, label),
            Some("operandi.physics.solver.set")
        );
    }
}

/// The Rules section draws a solver's rules; its rows run the rule
/// commands, and a rule added there is one undo step.
#[test]
fn the_solver_tab_lists_rules() {
    let (mut a, ctx, _body) = setup();
    a.run_command_line("operandi.physics.particles.add position:[0,2,0]");
    let system = a.editor.scene.particle_systems().next().unwrap().id;
    let solver = a.editor.scene.dynamics_solvers().next().unwrap().id;
    a.run_command_line(&format!(
        "operandi.physics.rule.add item:{solver} target:{system} when:\"@y > 1\" set:heat to:1"
    ));
    let rules = |a: &Operandi| {
        a.editor
            .scene
            .item(solver)
            .unwrap()
            .dynamics_solver()
            .unwrap()
            .rules
            .clone()
    };
    assert_eq!(rules(&a).len(), 1);
    a.editor.scene.select_item(Some(solver));
    let _ = Context::default().run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| a.dynamics_solver_tab(ui));
    });
    assert_eq!(rules(&a).len(), 1, "drawing changes nothing");
    for (label, command) in [
        ("Rule 1", "operandi.physics.rule.set"),
        ("Target", "operandi.physics.rule.set"),
        ("When", "operandi.physics.rule.set"),
        ("To", "operandi.physics.rule.set"),
        ("Add Rule", "operandi.physics.rule.add"),
    ] {
        assert_eq!(
            physics_ui::control_command(physics_ui::SOLVER_TAB, label),
            Some(command),
            "{label}"
        );
    }
    a.run_command_line("operandi.physics.rule.remove index:1");
    assert!(rules(&a).is_empty());
    a.run(Command::Undo);
    assert_eq!(rules(&a)[0].when, "@y > 1");
    draw(&mut a, &ctx, SIZE, vec![]);
}

/// The channel names (no item) of the rows a tab draws.
fn row_channels(a: &mut Operandi, ctx: &Context, tab: fn(&mut Operandi, &mut Ui)) -> Vec<String> {
    let mut seen = Vec::new();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            seen = crate::form::rows::capture_channels(|| tab(a, ui));
        });
    });
    (seen.iter())
        .filter_map(|key| key.split_once(':').map(|(_, name)| name.to_owned()))
        .collect()
}

/// Every Solver and Force setting that is a channel has its key light in
/// Properties (UIC-112), and the Channels list shows it under the item's
/// own type.
#[test]
fn solver_and_force_rows_are_keyable_and_listed() {
    use crate::anim::channels_list_rows::type_name;
    use crate::anim::channels_list_ui::listed_channels;
    let (mut a, ctx, _) = setup();
    let solver = a.editor.scene.dynamics_solvers().next().unwrap().id;
    a.editor.scene.select_item(Some(solver));
    let rows = row_channels(&mut a, &ctx, Operandi::dynamics_solver_tab);
    let of = |a: &Operandi, id: u64, prefix: &str| -> Vec<String> {
        (listed_channels(&a.editor.scene, id).into_iter())
            .filter(|n| n.starts_with(prefix))
            .collect()
    };
    let listed = of(&a, solver, "solver");
    assert_eq!(listed.len(), 11, "{listed:?}");
    for name in &listed {
        assert!(rows.contains(name), "{name} has no key light: {rows:?}");
    }
    assert_eq!(type_name(&a.editor.scene, solver), "Dynamics Solver");

    a.run_command_line("operandi.physics.force.add type:directional");
    let force = a.editor.scene.physics_forces().next().unwrap().id;
    a.editor.scene.select_item(Some(force));
    // Each type shows its own settings; together they are all of them.
    let mut rows = Vec::new();
    for kind in ["wind", "newton", "drag", "vortex", "turbulence", "water"] {
        a.run_command_line(&format!(
            "item.channel item:{force} name:forceType value:{kind}"
        ));
        rows.extend(row_channels(&mut a, &ctx, Operandi::physics_force_tab));
    }
    let listed = of(&a, force, "force");
    assert_eq!(listed.len(), 19, "{listed:?}");
    for name in &listed {
        assert!(rows.contains(name), "{name} has no key light: {rows:?}");
    }
    assert_eq!(type_name(&a.editor.scene, force), "Dynamics Force");
}

/// Reshape Each Frame is a row on the Physics tab with its key light, and
/// the command sets it on the body.
#[test]
fn reshape_each_frame_is_a_body_row() {
    let (mut a, ctx, body) = setup();
    a.editor.scene.select_item(Some(body));
    let rows = row_channels(&mut a, &ctx, Operandi::physics_body_tab);
    assert!(rows.iter().any(|r| r == "bodyReshape"), "{rows:?}");
    a.run_command_line(&format!(
        "operandi.physics.set item:{body} attr:reshape value:on"
    ));
    let b = a.editor.scene.item(body).unwrap().physics_body().unwrap();
    assert!(b.reshape);
    // Drawn with it on, the tab changes nothing.
    let before = a.editor.scene.item(body).unwrap().physics_body().cloned();
    row_channels(&mut a, &ctx, Operandi::physics_body_tab);
    assert_eq!(
        a.editor.scene.item(body).unwrap().physics_body().cloned(),
        before
    );
}

/// A Water force floats whole bodies by the water they push aside, so its
/// tab leaves out the rows that do nothing for it: Ignore Mass and the
/// Falloff (found in the app, 2026-12-25).
#[test]
fn a_water_force_shows_only_rows_that_work() {
    let (mut a, ctx, _) = setup();
    a.run_command_line("operandi.physics.force.add type:water");
    let force = a.editor.scene.physics_forces().next().unwrap().id;
    a.editor.scene.select_item(Some(force));
    let rows = row_channels(&mut a, &ctx, Operandi::physics_force_tab);
    assert!(rows.iter().any(|r| r == "forceStrength"), "{rows:?}");
    for gone in [
        "forceIgnoreMass",
        "forceFalloff",
        "forceCurve",
        "forceInvert",
    ] {
        assert!(!rows.iter().any(|r| r == gone), "{gone} shown: {rows:?}");
    }
}
