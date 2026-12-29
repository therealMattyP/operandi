//! Particles, core side (physics stage 4): the Particles item and the
//! Particle Emitter, their commands (particles.add / set / replicate,
//! emitter.add / set), the simulated points with the Replicator's maps,
//! forces on particles, save and reopen, and the cache file. Names and
//! defaults are Operandi's own provisional ones (PHYS-Q13).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::replicator::{ID_MAP, MEMBER_MAP, ROTATION_MAP};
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

fn answer(e: &mut Editor, text: &str) -> Value {
    let answer = command_line::run_line(e, text)
        .expect("headless")
        .expect("answers")
        .expect("some JSON");
    serde_json::from_str(&answer).unwrap()
}

fn add_box(e: &mut Editor, name: &str, at: DVec3, size: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    item.mesh = cube_geometry(DVec3::ZERO, size).unwrap().into();
    item.transform.translation = at;
    item.id
}

fn select(e: &mut Editor, items: &[u64]) {
    e.scene.select_item(None);
    for &id in items {
        e.scene.toggle_item(id);
    }
}

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

fn systems(e: &Editor) -> Vec<u64> {
    e.scene.particle_systems().map(|i| i.id).collect()
}

fn emitters(e: &Editor) -> Vec<u64> {
    e.scene.particle_emitters().map(|i| i.id).collect()
}

/// The shown points of Particles item `id` (in its space; it sits at the
/// origin in these tests, so world space too).
fn points(e: &Editor, id: u64) -> Vec<DVec3> {
    let shown = e.evaluated(Purpose::Final);
    shown.item(id).unwrap().mesh.vertices.clone()
}

/// A point emitter at `at` in a scene with a solver, emitting from frame
/// 1 on; `ground` adds a collider floor at y = 0.
fn emitting(at: DVec3, ground: bool) -> (Editor, u64, u64) {
    let mut e = Editor::default();
    if ground {
        let floor = add_box(&mut e, "Floor", dvec3(0., -0.5, 0.), dvec3(20., 1., 20.));
        ok(
            &mut e,
            &format!("operandi.physics.makeCollider item:{floor}"),
        );
    }
    select(&mut e, &[]);
    ok(
        &mut e,
        &format!(
            "operandi.physics.particles.add position:[{},{},{}]",
            at.x, at.y, at.z
        ),
    );
    let s = systems(&e)[0];
    let m = emitters(&e)[0];
    (e, s, m)
}

/// Add makes a solver, a Particles item and its emitter, selects the
/// Particles item, and is one undo step; an unknown type, or a surface
/// emitter with no mesh, is refused.
#[test]
fn add_makes_a_system_and_its_emitter_in_one_undo_step() {
    let mut e = Editor::default();
    let before = e.scene.items.len();
    ok(
        &mut e,
        "operandi.physics.particles.add type:disc position:[0,2,0]",
    );
    assert_eq!(e.scene.dynamics_solvers().count(), 1);
    let s = systems(&e);
    let m = emitters(&e);
    assert_eq!((s.len(), m.len()), (1, 1));
    assert_eq!(e.scene.selection.item, Some(s[0]));
    let emitter = e.scene.item(m[0]).unwrap();
    assert_eq!(emitter.transform.translation, dvec3(0., 2., 0.));
    assert_eq!(
        emitter.particle_emitter().unwrap().shape,
        physics_particles::EmitterShape::Disc
    );
    assert_eq!(e.scene.system_of_emitter(emitter), Some(s[0]));
    assert!(e.scene.item(s[0]).unwrap().mesh.vertices.is_empty());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.items.len(), before);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(systems(&e), s);

    assert!(err(&mut e, "operandi.physics.particles.add type:fountain").contains("type is"));
    select(&mut e, &[]);
    assert!(
        err(&mut e, "operandi.physics.particles.add type:surface").contains("Surface"),
        "a surface emitter needs a mesh"
    );
    // A second emitter feeds the selected system.
    select(&mut e, &[s[0]]);
    ok(&mut e, "operandi.physics.emitter.add type:sphere");
    assert_eq!(emitters(&e).len(), 2);
    let second = e.scene.item(emitters(&e)[1]).unwrap();
    assert_eq!(second.particle_emitter().unwrap().system, Some(s[0]));
}

/// Settings change in one undo step each, out-of-range values and the
/// wrong items are refused, and a Particles item can't become a body.
#[test]
fn settings_are_checked_and_particles_are_not_bodies() {
    let (mut e, s, m) = emitting(DVec3::ZERO, false);
    ok(
        &mut e,
        &format!("operandi.physics.particles.set item:{s} attr:bounce value:0.7"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.particles.set item:{s} attr:roll value:off"),
    );
    let sys = e.scene.item(s).unwrap().particles().unwrap();
    assert_eq!((sys.bounce, sys.roll), (0.7, false));
    assert!(
        err(
            &mut e,
            &format!("operandi.physics.particles.set item:{s} attr:bounce value:2")
        )
        .contains("Bounce")
    );
    ok(
        &mut e,
        &format!("operandi.physics.emitter.set item:{m} attr:rate value:200"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.emitter.set item:{m} attr:size value:[1,2,3]"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.emitter.set item:{m} attr:start value:5"),
    );
    let em = e.scene.item(m).unwrap().particle_emitter().unwrap();
    assert_eq!(
        (em.rate, em.extent, em.start),
        (200.0, [1., 2., 3.], Some(5))
    );
    ok(
        &mut e,
        &format!("operandi.physics.emitter.set item:{m} attr:start value:auto"),
    );
    assert_eq!(
        e.scene.item(m).unwrap().particle_emitter().unwrap().start,
        None
    );
    assert!(
        err(
            &mut e,
            &format!("operandi.physics.emitter.set item:{m} attr:spread value:200")
        )
        .contains("Spread")
    );
    assert!(
        err(
            &mut e,
            &format!("operandi.physics.emitter.set item:{m} attr:system value:{m}")
        )
        .contains("isn't a Particles item")
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(
        e.scene.item(m).unwrap().particle_emitter().unwrap().start,
        Some(5)
    );
    assert!(
        err(
            &mut e,
            &format!("operandi.physics.particles.set item:{m} attr:radius value:1")
        )
        .contains("Particles")
    );
    assert!(
        err(&mut e, &format!("operandi.physics.makeDynamic item:{s}")).contains("Select"),
        "a Particles item isn't a body"
    );
}

/// Simulated particles show as the item's points: none at the start
/// frame, more as the emitter runs, and each carries the Replicator's
/// rotation and id maps (and member map with several prototypes) once a
/// Replicator reads them. With no floor they fall below the emitter.
#[test]
fn simulated_particles_show_as_points_with_replicator_maps() {
    let (mut e, s, _) = emitting(dvec3(0., 5., 0.), false);
    // Only a Replicator reads the per-point maps (review of #862), so one
    // with three prototypes reads these.
    let prototypes: Vec<u64> = ["A", "B", "C"]
        .iter()
        .map(|name| add_box(&mut e, name, DVec3::ZERO, DVec3::splat(0.1)))
        .collect();
    select(&mut e, &[&[s][..], &prototypes].concat());
    ok(&mut e, "operandi.physics.particles.replicate");
    assert_eq!(e.scene.item(s).unwrap().particles().unwrap().prototypes, 3);
    ok(&mut e, "operandi.physics.simulate frame:24");
    go_to(&mut e, 0);
    assert!(points(&e, s).is_empty(), "nothing at the start frame");
    go_to(&mut e, 24);
    let shown = e.evaluated(Purpose::Final);
    let mesh = &shown.item(s).unwrap().mesh;
    let n = mesh.vertices.len();
    // 50 a second for one second at 24 fps, give or take a carried part.
    assert!((45..=51).contains(&n), "{n} particles");
    let maps = &mesh.attributes.typed_maps;
    for name in [ROTATION_MAP, ID_MAP, MEMBER_MAP] {
        assert_eq!(maps[name].points.len(), n, "{name}");
    }
    assert!(maps[MEMBER_MAP].points.values().all(|v| v[0] < 3.0));
    // The oldest particles have fallen below where they started.
    assert!(mesh.vertices.iter().any(|p| p.y < 5.0));
    // The document mesh stays empty.
    assert!(e.scene.item(s).unwrap().mesh.vertices.is_empty());
    let q = answer(&mut e, "operandi.physics.query");
    assert_eq!(q["particles"][0]["particles"], n);
    assert_eq!(q["emitters"][0]["type"], "point");
}

/// Particles hit a collider floor and stay on it.
#[test]
fn particles_land_on_a_collider() {
    let (mut e, s, m) = emitting(dvec3(0., 1., 0.), true);
    ok(
        &mut e,
        &format!("operandi.physics.emitter.set item:{m} attr:lifetime value:0"),
    );
    ok(&mut e, "operandi.physics.simulate frame:72");
    go_to(&mut e, 72);
    let pts = points(&e, s);
    assert!(!pts.is_empty());
    let radius = e.scene.item(s).unwrap().particles().unwrap().radius;
    let lowest = pts.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    assert!(lowest > -1e-3, "none fell through: {lowest}");
    let resting = pts.iter().filter(|p| p.y < radius * 2.0).count();
    assert!(resting > 0, "some came to rest on the floor");
}

/// A burst goes off in the first simulated step when the emitter starts
/// with the solver (Start Auto, or the solver's start frame), not only
/// when it starts later.
#[test]
fn a_burst_fires_when_the_emitter_starts_with_the_solver() {
    let (mut e, s, m) = emitting(dvec3(0., 1., 0.), false);
    for set in ["rate value:0", "burst value:60", "lifetime value:0"] {
        ok(
            &mut e,
            &format!("operandi.physics.emitter.set item:{m} attr:{set}"),
        );
    }
    for (start, at) in [("auto", 1), ("0", 1), ("5", 5)] {
        ok(
            &mut e,
            &format!("operandi.physics.emitter.set item:{m} attr:start value:{start}"),
        );
        ok(&mut e, "operandi.physics.simulate frame:8");
        go_to(&mut e, at - 1);
        assert!(points(&e, s).is_empty(), "start {start}: none before");
        go_to(&mut e, at);
        assert_eq!(points(&e, s).len(), 60, "start {start}: the burst");
    }
}

/// A directional force along +X with no gravity carries the particles
/// along X; listing only the system in the force's body list still
/// reaches it.
#[test]
fn a_force_pushes_particles() {
    let run = |only: bool| {
        let (mut e, s, m) = emitting(DVec3::ZERO, false);
        ok(
            &mut e,
            "operandi.physics.solver.set attr:gravity value:[0,0,0]",
        );
        ok(
            &mut e,
            &format!("operandi.physics.emitter.set item:{m} attr:speed value:0"),
        );
        ok(&mut e, "operandi.physics.force.add type:directional");
        let f = e.scene.physics_forces().next().unwrap().id;
        e.scene.item_mut(f).unwrap().transform.rotation =
            dvec3(0., 0., -std::f64::consts::FRAC_PI_2);
        ok(
            &mut e,
            &format!("operandi.physics.force.set item:{f} attr:strength value:4"),
        );
        if only {
            ok(
                &mut e,
                &format!("operandi.physics.force.set item:{f} attr:bodies value:[{s}]"),
            );
        }
        ok(&mut e, "operandi.physics.simulate frame:24");
        go_to(&mut e, 24);
        points(&e, s)
            .iter()
            .map(|p| p.x)
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let all = run(false);
    assert!(all > 0.5, "pushed along +X: {all}");
    let listed = run(true);
    assert!((listed - all).abs() < 1e-9, "{listed} vs {all}");
}

/// A Replicator on the particles shows a copy of the prototype on each
/// particle; with two prototypes each particle picks one of them.
#[test]
fn replicate_puts_a_copy_on_every_particle() {
    let (mut e, s, _) = emitting(dvec3(0., 5., 0.), false);
    let rock = add_box(&mut e, "Rock", DVec3::ZERO, DVec3::splat(0.1));
    let pebble = add_box(&mut e, "Pebble", DVec3::ZERO, DVec3::splat(0.05));
    select(&mut e, &[s]);
    assert!(
        err(&mut e, "operandi.physics.particles.replicate").contains("meshes"),
        "needs a prototype"
    );
    select(&mut e, &[s, rock, pebble]);
    ok(&mut e, "operandi.physics.particles.replicate");
    let rep_id = e.scene.selection.item.unwrap();
    let rep = e.scene.item(rep_id).unwrap().replicator.as_deref().unwrap();
    assert_eq!(rep.point_source, s);
    assert_eq!(rep.variants.len(), 2);
    assert_eq!(e.scene.item(s).unwrap().particles().unwrap().prototypes, 2);
    ok(&mut e, "operandi.physics.simulate frame:12");
    go_to(&mut e, 12);
    let n = points(&e, s).len();
    assert!(n > 10, "{n}");
    let shown = e.evaluated(Purpose::Final);
    let copies: Vec<u64> = shown
        .items
        .iter()
        .filter_map(|i| i.instance_of)
        .filter(|&src| src == rock || src == pebble)
        .collect();
    assert_eq!(copies.len(), n, "a copy per particle");
    assert!(copies.contains(&rock) && copies.contains(&pebble));
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.item(rep_id).is_none());
    assert_eq!(e.scene.item(s).unwrap().particles().unwrap().prototypes, 1);
}

/// A surface emitter emits from its mesh: particles start on the mesh's
/// box, which sits away from the emitter item.
#[test]
fn a_surface_emitter_emits_from_its_mesh() {
    let mut e = Editor::default();
    let ball = add_box(&mut e, "Source", dvec3(10., 0., 0.), DVec3::splat(1.));
    select(&mut e, &[ball]);
    ok(
        &mut e,
        "operandi.physics.particles.add type:surface position:[0,0,0]",
    );
    let s = systems(&e)[0];
    let m = emitters(&e)[0];
    assert_eq!(
        e.scene.item(m).unwrap().particle_emitter().unwrap().surface,
        Some(ball)
    );
    ok(
        &mut e,
        "operandi.physics.solver.set attr:gravity value:[0,0,0]",
    );
    ok(
        &mut e,
        &format!("operandi.physics.emitter.set item:{m} attr:speed value:0"),
    );
    ok(&mut e, "operandi.physics.simulate frame:6");
    go_to(&mut e, 6);
    let pts = points(&e, s);
    assert!(!pts.is_empty());
    for p in pts {
        let local = p - dvec3(10., 0., 0.);
        assert!(local.abs().max_element() < 0.5 + 1e-3, "{p} on the box");
        assert!(local.abs().max_element() > 0.5 - 1e-3, "{p} on its surface");
    }
}

/// Particles and emitters save and reopen with every setting, as native
/// version 103; the cache file brings the simulated particles back.
#[test]
fn particles_save_reopen_and_keep_their_cache() {
    let (mut e, s, m) = emitting(dvec3(0., 2., 0.), false);
    ok(
        &mut e,
        &format!("operandi.physics.particles.set item:{s} attr:seed value:7"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.emitter.set item:{m} attr:type value:box"),
    );
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 103);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(s).unwrap().particles(),
        e.scene.item(s).unwrap().particles()
    );
    assert_eq!(
        back.item(m).unwrap().particle_emitter(),
        e.scene.item(m).unwrap().particle_emitter()
    );

    let dir = std::env::temp_dir().join(format!("operandi-particles-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("spray.opscene");
    persistence::save(&path, &e.scene).unwrap();
    ok(&mut e, "operandi.physics.simulate frame:20");
    go_to(&mut e, 20);
    let simulated = points(&e, s);
    e.physics_save_cache(&path).unwrap();
    let mut opened = Editor {
        scene: persistence::load(&path).unwrap(),
        ..Editor::default()
    };
    opened.physics_load_cache(&path);
    go_to(&mut opened, 20);
    assert_eq!(points(&opened, s), simulated);
    std::fs::remove_dir_all(&dir).unwrap();
}
