//! A Particle Surface carries its particles' simulation values as weight
//! maps of the same names (physics_surface_values.rs): blended between
//! the particles around each surface point, offered to a Vertex Map
//! texture before anything is simulated, kept by Freeze, and absent on a
//! surface whose particles have none. Names are Operandi's own
//! provisional ones (PHYS-Q46).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::vertex_map_texture::VertexMapKind;
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn last_emitter(e: &Editor) -> u64 {
    e.scene.particle_emitters().last().unwrap().id
}

fn set_emitter(e: &mut Editor, m: u64, sets: &[&str]) {
    for set in sets {
        ok(
            e,
            &format!("operandi.physics.emitter.set item:{m} attr:{set}"),
        );
    }
}

/// Particles from two emitters 2 m apart, made on frames 1 to 4 and
/// living to the end, the left one's with `phase` 0 and the right one's
/// with 1 (no values when `phases` is false), and a Particle Surface
/// round them. Gives the editor, the Particles item and the surface.
fn two_jets(phases: bool) -> (Editor, u64, u64) {
    let mut e = Editor::default();
    ok(&mut e, "operandi.physics.particles.add position:[-1,1,0]");
    let s = e.scene.particle_systems().next().unwrap().id;
    let left = last_emitter(&e);
    ok(
        &mut e,
        &format!("operandi.physics.emitter.add position:[1,1,0] system:{s}"),
    );
    let right = last_emitter(&e);
    for (m, phase) in [(left, 0), (right, 1)] {
        set_emitter(&mut e, m, &["lifetime value:0", "end value:4"]);
        if phases {
            set_emitter(&mut e, m, &[&format!("value name:phase value:{phase}")]);
        }
    }
    ok(&mut e, &format!("operandi.physics.surface.add item:{s}"));
    let surface = e.scene.particle_surfaces().next().unwrap().id;
    (e, s, surface)
}

fn surface_at(e: &mut Editor, surface: u64, frame: i64) -> Mesh {
    ok(e, &format!("operandi.physics.simulate frame:{frame}"));
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
    let shown = e.evaluated(Purpose::Final);
    Mesh::clone(&shown.item(surface).unwrap().mesh)
}

/// The world position of each of the surface's points, with its weight
/// in map `name`.
fn weights(e: &Editor, surface: u64, mesh: &Mesh, name: &str) -> Vec<(DVec3, f64)> {
    let world = e.scene.world_matrix(surface).unwrap();
    let map = &mesh.attributes.point_weights[name];
    (mesh.vertices.iter().enumerate())
        .map(|(i, p)| (world.transform_point3(*p), map[&(i as u32)]))
        .collect()
}

/// Each jet's surface shows its own particles' phase: 0 round the left
/// one, 1 round the right one, on every point.
#[test]
fn each_surface_point_shows_the_value_of_the_particles_around_it() {
    let (mut e, _, surface) = two_jets(true);
    let mesh = surface_at(&mut e, surface, 10);
    assert!(mesh.faces.len() > 50, "{} polygons", mesh.faces.len());
    let points = weights(&e, surface, &mesh, "phase");
    assert_eq!(points.len(), mesh.vertices.len(), "every point has one");
    for (at, w) in points {
        let want = if at.x < 0.0 { 0.0 } else { 1.0 };
        assert!((w - want).abs() < 1e-6, "{w} at {at}");
    }
}

/// A rule changes the value as the particles age, and the surface's
/// map follows it.
#[test]
fn a_rule_on_a_value_shows_on_the_surface() {
    let (mut e, s, surface) = two_jets(true);
    ok(
        &mut e,
        &format!("operandi.physics.rule.add target:{s} set:phase to:\"min(1, @age)\""),
    );
    let mesh = surface_at(&mut e, surface, 12);
    let points = weights(&e, surface, &mesh, "phase");
    let (lo, hi) = (points.iter()).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
        (lo.min(p.1), hi.max(p.1))
    });
    assert!(
        lo > 0.05 && hi < 0.6,
        "aged a third of a second or so: {lo} {hi}"
    );
    assert!(hi - lo > 0.01, "born on different frames: {lo} {hi}");
}

/// The map a texture can pick is offered as soon as the value is given,
/// before anything is simulated.
#[test]
fn the_maps_list_offers_the_values_before_a_simulation() {
    let (e, _, _) = two_jets(true);
    let maps = e.scene.vertex_maps();
    assert!(
        maps.iter()
            .any(|m| m.name == "phase" && m.kind == VertexMapKind::Weight),
        "{maps:?}"
    );
    let (plain, _, _) = two_jets(false);
    assert!(plain.scene.vertex_maps().is_empty());
}

/// Particles without values give the same surface as before: no maps.
#[test]
fn a_surface_without_values_has_no_maps() {
    let (mut e, _, surface) = two_jets(false);
    let mesh = surface_at(&mut e, surface, 10);
    assert!(!mesh.faces.is_empty());
    assert!(mesh.attributes.point_weights.is_empty());
}

/// Freeze keeps the maps on the mesh it leaves.
#[test]
fn freeze_keeps_the_maps() {
    let (mut e, _, surface) = two_jets(true);
    let shown = surface_at(&mut e, surface, 10);
    ok(
        &mut e,
        &format!("operandi.physics.surface.freeze item:{surface}"),
    );
    let frozen = &e.scene.item(surface).unwrap().mesh;
    assert_eq!(frozen.vertices.len(), shown.vertices.len());
    assert_eq!(
        frozen.attributes.point_weights.get("phase"),
        shown.attributes.point_weights.get("phase")
    );
}

/// A surface round material points carries their values too.
#[test]
fn a_surface_round_sand_carries_its_values() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = "Sand".into();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.4))
        .unwrap()
        .into();
    item.transform.translation = dvec3(0., 1., 0.);
    let id = item.id;
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{id} type:sand"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.continuum.set item:{id} attr:value name:wet value:0.5"),
    );
    ok(&mut e, &format!("operandi.physics.surface.add item:{id}"));
    let surface = e.scene.particle_surfaces().next().unwrap().id;
    let mesh = surface_at(&mut e, surface, 4);
    assert!(!mesh.faces.is_empty());
    let points = weights(&e, surface, &mesh, "wet");
    assert!(points.iter().all(|p| (p.1 - 0.5).abs() < 1e-6));
}
