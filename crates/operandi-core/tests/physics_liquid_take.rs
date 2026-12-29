//! A liquid that takes in other elements, core side (PHYS-Q51): Fill Mesh
//! off starts it empty, Take In From and Take In by Value turn a cloth
//! balloon into water on the frame a rule pops it, what it may take in,
//! the rows as one undo step each, and save and reopen as its own scene
//! file version (`scene-features/liquid_take.feature`). Names are
//! Operandi's own design.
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

fn set(e: &mut Editor, item: u64, what: &str) {
    ok(
        e,
        &format!("operandi.physics.continuum.set item:{item} attr:{what}"),
    );
}

/// The 0.3 m balloon's volume.
const BALLOON: f64 = 0.3 * 0.3 * 0.3;

/// A water balloon: an empty liquid (Fill Mesh off) in a 1 m domain, and
/// a 0.3 m cloth cube inside it that a rule pops on frame 3. Gives the
/// editor, the liquid and the balloon.
fn balloon() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    let water = add_box(&mut e, "Water", dvec3(0., 0.5, 0.), 0.2);
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{water} type:liquid"),
    );
    set(&mut e, water, "domain value:[-0.5,0,-0.5,0.5,1,0.5]");
    // Not the start size a 0.2 m box would get: the counts below are for
    // 0.05 m voxels.
    set(&mut e, water, "resolution value:0.05");
    set(&mut e, water, "fillMesh value:off");
    let skin = add_box(&mut e, "Balloon", dvec3(0., 0.5, 0.), 0.3);
    ok(&mut e, &format!("operandi.physics.cloth.make item:{skin}"));
    ok(
        &mut e,
        &format!("operandi.physics.rule.add target:{skin} set:pop to:\"frame == 3\""),
    );
    set(&mut e, water, &format!("takeFrom value:{skin}"));
    set(&mut e, water, "takeBy value:pop");
    (e, water, skin)
}

/// How many liquid particles item `water` shows on `frame`.
fn drops(e: &mut Editor, water: u64, frame: i64) -> usize {
    ok(e, &format!("operandi.physics.simulate frame:{frame}"));
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
    let shown = e.evaluated(Purpose::Final);
    shown.item(water).unwrap().mesh.vertices.len()
}

fn problems(e: &mut Editor) -> String {
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    e.physics_sync();
    e.physics_problems(solver).join("\n")
}

#[test]
fn a_popped_balloon_turns_into_water_of_its_shape() {
    let (mut e, water, _) = balloon();
    assert_eq!(drops(&mut e, water, 3), 0, "empty until it pops");
    let n = drops(&mut e, water, 4);
    // Resolution 0.05 m, 8 particles a voxel.
    let per_drop = 0.05f64.powi(3) / 8.0;
    let volume = n as f64 * per_drop;
    assert!(
        (volume - BALLOON).abs() < 0.25 * BALLOON,
        "{n} drops, {volume} m³ for {BALLOON} m³"
    );
    assert!(problems(&mut e).is_empty(), "{}", problems(&mut e));
    set(&mut e, water, "takeFrom value:none");
    assert_eq!(drops(&mut e, water, 4), 0, "without Take In From: none");
}

#[test]
fn take_in_from_names_particles_a_cloth_or_a_material_body() {
    let (mut e, water, _) = balloon();
    let plain = add_box(&mut e, "Crate", dvec3(3., 0.5, 0.), 0.2);
    let said = err(
        &mut e,
        &format!("operandi.physics.continuum.set item:{water} attr:takeFrom value:{plain}"),
    );
    assert!(
        said.contains("isn't a Particles item, cloth or Material Body"),
        "{said}"
    );
    let said = err(
        &mut e,
        &format!("operandi.physics.continuum.set item:{water} attr:takeFrom value:{water}"),
    );
    assert!(said.contains("that isn't liquid"), "{said}");
    let said = err(
        &mut e,
        &format!("operandi.physics.continuum.set item:{water} attr:takeBy value:\"a b\""),
    );
    assert!(!said.is_empty());
    ok(&mut e, "operandi.physics.particles.add position:[0,0.5,0]");
    let s = e.scene.particle_systems().next().unwrap().id;
    set(&mut e, water, &format!("takeFrom value:{s}"));
    set(&mut e, water, "takeBy value:none");
    drops(&mut e, water, 2);
    assert!(
        problems(&mut e).contains("Water: give Take In by Value"),
        "{}",
        problems(&mut e)
    );
}

#[test]
fn liquid_takes_save_as_their_version_and_older_files_refuse_them() {
    let version = scene_features::version_of("liquid_take").expect("a feature");
    let (mut e, water, skin) = balloon();
    let c = |scene: &Scene| scene.item(water).unwrap().continuum().cloned().unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], version);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(c(&back), c(&e.scene));
    assert_eq!(
        (
            c(&back).fill_mesh,
            c(&back).take_from,
            c(&back).take_by.as_str()
        ),
        (false, Some(skin), "pop")
    );
    doc["version"] = (version - 1).into();
    let older = serde_json::to_vec(&doc).unwrap();
    let refused = persistence::decode(&older).unwrap_err();
    assert!(refused.contains(&version.to_string()), "{refused}");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(c(&e.scene).take_by, "", "Take In by Value is one undo step");
    assert_eq!(c(&e.scene).take_from, Some(skin));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(c(&e.scene).take_from, None, "Take In From is one undo step");
}
