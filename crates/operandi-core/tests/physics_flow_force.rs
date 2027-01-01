//! Smoke Flow forces, core side: a Dynamics Force that moves particles
//! with a Smoke Domain's air, the domain it must name, its row as one
//! undo step, and save and reopen as its own scene file version
//! (`scene-features/flow_force.feature`). Names are Operandi's
//! own design (PHYS-Q50).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::*;
use serde_json::Value;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn err(e: &mut Editor, text: &str) -> String {
    command_line::run_line(e, text)
        .expect("headless")
        .expect_err("should be refused")
}

fn add_box(e: &mut Editor, name: &str, at: DVec3, size: f64) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(size))
        .unwrap()
        .into();
    item.transform.translation = at;
    item.id
}

/// A jet: a box source at y = 0.3 blowing its air up at 2 m/s in a
/// coarse 1 × 1.5 × 1 m Smoke Domain; five weightless particles made
/// still at (0, 0.7, 0) on frame 2; a Smoke Flow force reading the
/// domain. Gives the editor, the domain, the Particles item and the
/// force.
fn jet() -> (Editor, u64, u64, u64) {
    let mut e = Editor::default();
    let source = add_box(&mut e, "Nozzle", dvec3(0., 0.3, 0.), 0.3);
    ok(
        &mut e,
        &format!("operandi.physics.smoke.source item:{source}"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.smoke.sourceSet item:{source} attr:velocity value:[0,2,0]"),
    );
    let d = e.scene.smoke_domains().next().unwrap().id;
    for attr in ["voxelSize value:0.1", "size value:[1,1.5,1]"] {
        ok(
            &mut e,
            &format!("operandi.physics.smoke.set item:{d} attr:{attr}"),
        );
    }
    ok(&mut e, "operandi.physics.particles.add position:[0,0.7,0]");
    let s = e.scene.particle_systems().next().unwrap().id;
    ok(
        &mut e,
        &format!("operandi.physics.particles.set item:{s} attr:gravityScale value:0"),
    );
    let emitter = e.scene.particle_emitters().next().unwrap().id;
    for attr in [
        "rate value:0",
        "burst value:5",
        "start value:2",
        "end value:2",
        "speed value:0",
        "lifetime value:0",
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.emitter.set item:{emitter} attr:{attr}"),
        );
    }
    ok(
        &mut e,
        "operandi.physics.force.add type:flow position:[0,0,0]",
    );
    let force = e.scene.active().unwrap().id;
    ok(
        &mut e,
        &format!("operandi.physics.force.set item:{force} attr:domain value:{d}"),
    );
    (e, d, s, force)
}

/// The mean height of the particles item `s` shows on `frame`.
fn mean_height(e: &mut Editor, s: u64, frame: i64) -> f64 {
    ok(e, &format!("operandi.physics.simulate frame:{frame}"));
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
    let shown = e.evaluated(Purpose::Final);
    let points = &shown.item(s).unwrap().mesh.vertices;
    assert!(!points.is_empty(), "particles on frame {frame}");
    points.iter().map(|p| p.y).sum::<f64>() / points.len() as f64
}

#[test]
fn a_jet_of_air_carries_particles_up() {
    let (mut e, _, s, force) = jet();
    let carried = mean_height(&mut e, s, 10);
    ok(
        &mut e,
        &format!("operandi.physics.force.set item:{force} attr:enable value:off"),
    );
    let still = mean_height(&mut e, s, 10);
    assert!(
        (still - 0.7).abs() < 1e-3,
        "without the force they stay: {still}"
    );
    assert!(carried > still + 0.1, "the jet carries them up: {carried}");
}

#[test]
fn a_flow_force_names_a_smoke_domain_of_its_solver() {
    let (mut e, _, s, force) = jet();
    let problems = |e: &mut Editor| {
        let solver = e.scene.dynamics_solvers().next().unwrap().id;
        e.physics_problems(solver).join("\n")
    };
    ok(
        &mut e,
        &format!("operandi.physics.force.set item:{force} attr:domain value:none"),
    );
    ok(&mut e, "operandi.physics.simulate frame:3");
    assert!(
        problems(&mut e).contains("needs a Smoke Domain or a liquid in Flow Source"),
        "{}",
        problems(&mut e)
    );
    let mesh = add_box(&mut e, "Crate", dvec3(3., 0.5, 0.), 0.2);
    ok(
        &mut e,
        &format!("operandi.physics.force.set item:{force} attr:domain value:{mesh}"),
    );
    ok(&mut e, "operandi.physics.simulate frame:3");
    assert!(
        problems(&mut e).contains("Crate isn't a Smoke Domain this solver simulates"),
        "{}",
        problems(&mut e)
    );
    // The particles still simulate, unpushed.
    assert!((mean_height(&mut e, s, 6) - 0.7).abs() < 1e-3);
    assert!(
        err(
            &mut e,
            &format!("operandi.physics.force.set item:{force} attr:domain value:[1]")
        )
        .contains("value")
    );
}

#[test]
fn flow_forces_save_as_their_version_and_older_files_refuse_them() {
    let version = scene_features::version_of("flow_force").expect("a feature");
    let (mut e, d, _, force) = jet();
    let f = |scene: &Scene| scene.item(force).unwrap().physics_force().cloned();
    assert_eq!(f(&e.scene).unwrap().domain, Some(d));
    let bytes = persistence::encode(&e.scene).unwrap();
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], version);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(f(&back), f(&e.scene));
    assert_eq!(f(&back).unwrap().kind, physics_forces::ForceType::Flow);
    doc["version"] = (version - 1).into();
    let older = serde_json::to_vec(&doc).unwrap();
    let refused = persistence::decode(&older).unwrap_err();
    assert!(refused.contains(&version.to_string()), "{refused}");
    ok(
        &mut e,
        &format!("operandi.physics.force.set item:{force} attr:domain value:none"),
    );
    assert_eq!(f(&e.scene).unwrap().domain, None);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(
        f(&e.scene).unwrap().domain,
        Some(d),
        "the domain row is one undo step"
    );
}

/// The mean side position of the particles item `s` shows on `frame`.
fn mean_side(e: &mut Editor, s: u64, frame: i64) -> f64 {
    ok(e, &format!("operandi.physics.simulate frame:{frame}"));
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
    let shown = e.evaluated(Purpose::Final);
    let points = &shown.item(s).unwrap().mesh.vertices;
    assert!(!points.is_empty(), "particles on frame {frame}");
    points.iter().map(|p| p.x).sum::<f64>() / points.len() as f64
}

#[test]
fn a_force_that_lists_only_the_smoke_domain_leaves_the_particles_alone() {
    let (mut e, d, s, flow) = jet();
    ok(
        &mut e,
        &format!("operandi.physics.force.set item:{flow} attr:enable value:off"),
    );
    ok(
        &mut e,
        "operandi.physics.force.add type:directional position:[0,0,0]",
    );
    let push = e.scene.active().unwrap().id;
    for attr in ["strength value:5", "ignoreMass value:on"] {
        ok(
            &mut e,
            &format!("operandi.physics.force.set item:{push} attr:{attr}"),
        );
    }
    // Directional pushes along its Y; turn it to push along X.
    e.scene.item_mut(push).unwrap().transform.rotation =
        dvec3(0., 0., -std::f64::consts::FRAC_PI_2);
    let pushed = mean_side(&mut e, s, 10);
    assert!(
        pushed.abs() > 0.05,
        "pushing everything moves them: {pushed}"
    );
    ok(
        &mut e,
        &format!("operandi.physics.force.set item:{push} attr:bodies value:[{d}]"),
    );
    let only_smoke = mean_side(&mut e, s, 10);
    assert!(
        only_smoke.abs() < 1e-3,
        "listing only the domain leaves them: {only_smoke}"
    );
    ok(
        &mut e,
        &format!("operandi.physics.force.set item:{push} attr:bodies value:[{d},{s}]"),
    );
    assert!(
        mean_side(&mut e, s, 10).abs() > 0.05,
        "listed again, they move"
    );
    let crate_ = add_box(&mut e, "Crate", dvec3(3., 0.5, 0.), 0.2);
    let refused = err(
        &mut e,
        &format!("operandi.physics.force.set item:{push} attr:bodies value:[{crate_}]"),
    );
    assert!(refused.contains("isn't a body"), "{refused}");
}
