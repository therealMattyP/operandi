//! The Dynamic Replicator, core side (physics stage 5): an Instancer made
//! Dynamic or Collider simulates each copy as a body at its own size,
//! forces naming the Instancer push its copies, Freeze Simulation writes
//! the copies' places into the Point Source, and Bake to Keys leaves the
//! copies alone. Names and rules are provisional (PHYS-Q14).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::physics_commands::PhysicsCommand;
use operandi_core::replicator::{self, ROTATION_MAP, SCALE_MAP};
use operandi_core::scene::Transform;
use operandi_core::*;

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

fn add_box(e: &mut Editor, name: &str, at: DVec3, size: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    item.mesh = cube_geometry(DVec3::ZERO, size).unwrap().into();
    item.transform.translation = at;
    item.id
}

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

/// A floor collider, a 0.5 m cube prototype far off to the side, and an
/// Instancer putting it on a cloud of `places` (world, the cloud sits at
/// the origin). Returns (editor, solver, instancer, cloud, prototype).
fn pile(places: &[Transform]) -> (Editor, u64, u64, u64, u64) {
    let mut e = Editor::default();
    let floor = add_box(&mut e, "Floor", dvec3(0., -0.5, 0.), dvec3(40., 1., 40.));
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{floor}"),
    );
    let proto = add_box(&mut e, "Rock", dvec3(50., 0., 0.), dvec3(0.5, 0.5, 0.5));
    e.dispatch(Command::NewMesh).unwrap();
    let cloud = {
        let item = e.scene.active_mut().unwrap();
        item.name = "Points".into();
        item.mesh = replicator::cloud(places).into();
        item.id
    };
    let rep = e.scene.add_replicator().unwrap();
    {
        let r = e
            .scene
            .item_mut(rep)
            .unwrap()
            .replicator
            .as_deref_mut()
            .unwrap();
        r.point_source = cloud;
        r.prototype = proto;
    }
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    (e, solver, rep, cloud, proto)
}

fn at(p: DVec3) -> Transform {
    Transform {
        translation: p,
        ..Transform::default()
    }
}

fn copies(e: &Editor, rep: u64) -> Vec<replicator::Copy> {
    replicator::copies(&e.scene, rep, false)
}

fn height(c: &replicator::Copy) -> f64 {
    c.world.w_axis.y
}

/// Make Dynamic on an Instancer gives every copy a body: the copies fall
/// onto the floor and rest on it at their own size, the Point Source is
/// untouched, and undo takes the body off again.
#[test]
fn an_instancers_copies_fall_and_rest_at_their_own_size() {
    let big = Transform {
        translation: dvec3(3., 2., 0.),
        scale: DVec3::splat(2.),
        ..Transform::default()
    };
    let (mut e, solver, rep, cloud, _) = pile(&[at(dvec3(0., 2., 0.)), big]);
    let points_before = e.scene.item(cloud).unwrap().mesh.vertices.clone();
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{rep}"));
    assert!(e.scene.item(rep).unwrap().physics_body().is_some());
    ok(&mut e, "operandi.physics.simulate frame:72");
    assert!(
        e.physics_problems(solver).is_empty(),
        "{:?}",
        e.physics_problems(solver)
    );
    go_to(&mut e, 0);
    let start: Vec<f64> = copies(&e, rep).iter().map(height).collect();
    assert_eq!(start, vec![2.0, 2.0]);
    go_to(&mut e, 72);
    let rest: Vec<f64> = copies(&e, rep).iter().map(height).collect();
    // The 0.5 m cube rests with its centre 0.25 m up, the doubled one 0.5 m.
    assert!((rest[0] - 0.25).abs() < 0.03, "small copy at {}", rest[0]);
    assert!((rest[1] - 0.5).abs() < 0.03, "big copy at {}", rest[1]);
    // The big copy keeps its size.
    let (scale, _, _) = copies(&e, rep)[1].world.to_scale_rotation_translation();
    assert!((scale - DVec3::splat(2.)).abs().max_element() < 1e-4);
    assert_eq!(e.scene.item(cloud).unwrap().mesh.vertices, points_before);
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.item(rep).unwrap().physics_body().is_none());
}

/// Kinematic copies and mesh shapes are refused with a problem; the
/// copies then stay where their points put them. A Particles Point Source
/// is refused too.
#[test]
fn unsupported_instancer_bodies_are_reported() {
    let (mut e, solver, rep, _, _) = pile(&[at(dvec3(0., 2., 0.))]);
    ok(
        &mut e,
        &format!("operandi.physics.makeKinematic item:{rep}"),
    );
    ok(&mut e, "operandi.physics.simulate frame:12");
    let problems = e.physics_problems(solver).join("\n");
    assert!(problems.contains("not Kinematic"), "{problems}");
    go_to(&mut e, 12);
    assert_eq!(height(&copies(&e, rep)[0]), 2.0);

    ok(&mut e, &format!("operandi.physics.makeDynamic item:{rep}"));
    ok(
        &mut e,
        &format!("operandi.physics.set item:{rep} attr:shape value:decomposition"),
    );
    ok(&mut e, "operandi.physics.simulate frame:12");
    let problems = e.physics_problems(solver).join("\n");
    assert!(problems.contains("Convex Hull"), "{problems}");
}

/// A force whose body list names the Instancer pushes all its copies.
#[test]
fn a_force_naming_the_instancer_pushes_its_copies() {
    let (mut e, _, rep, _, _) = pile(&[at(dvec3(0., 5., 0.)), at(dvec3(2., 5., 0.))]);
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{rep}"));
    ok(
        &mut e,
        "operandi.physics.force.add type:directional position:[0,0,0]",
    );
    let force = e
        .scene
        .items
        .iter()
        .find(|i| i.physics_force().is_some())
        .unwrap()
        .id;
    // Straight up, stronger than gravity, for the Instancer only.
    ok(
        &mut e,
        &format!("operandi.physics.force.set item:{force} attr:strength value:20"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.force.set item:{force} attr:bodies value:[{rep}]"),
    );
    ok(&mut e, "operandi.physics.simulate frame:24");
    go_to(&mut e, 24);
    for c in copies(&e, rep) {
        assert!(height(&c) > 5.5, "a copy went up: {}", height(&c));
    }
}

/// Freeze Simulation moves the cloud's points to where the copies are at
/// the current frame (the copies don't move), ends the Instancer's
/// physics, and is one undo step; nothing simulated is refused.
#[test]
fn freeze_writes_the_copies_into_the_points() {
    let turned = Transform {
        translation: dvec3(2., 3., 0.),
        rotation: dvec3(0.6, 0.2, 0.9),
        ..Transform::default()
    };
    let (mut e, _, rep, cloud, _) = pile(&[at(dvec3(0., 2., 0.)), turned]);
    {
        let r = e
            .scene
            .item_mut(rep)
            .unwrap()
            .replicator
            .as_deref_mut()
            .unwrap();
        // The Instancer's own randoms stay on top of the frozen points.
        r.random_rotation = dvec3(30., 30., 30.);
        r.random_scale = dvec3(40., 0., 0.);
    }
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{rep}"));
    let refused = err(
        &mut e,
        &format!("operandi.physics.replicas.freeze item:{rep}"),
    );
    assert!(refused.contains("simulate first"), "{refused}");

    ok(&mut e, "operandi.physics.simulate frame:60");
    go_to(&mut e, 60);
    let settled = copies(&e, rep);
    let before = e.scene.item(cloud).unwrap().mesh.vertices.clone();
    ok(
        &mut e,
        &format!("operandi.physics.replicas.freeze item:{rep}"),
    );
    assert!(e.scene.item(rep).unwrap().physics_body().is_none());
    let mesh = &e.scene.item(cloud).unwrap().mesh;
    assert_ne!(mesh.vertices, before);
    assert!(mesh.attributes.typed_maps.contains_key(ROTATION_MAP));
    // The second copy was scaled by the Instancer's random, not its point.
    assert!(!mesh.attributes.typed_maps.contains_key(SCALE_MAP));
    // Without any simulation now, the copies are where they settled.
    let frozen = copies(&e, rep);
    for (a, b) in settled.iter().zip(&frozen) {
        assert!(
            a.world.abs_diff_eq(b.world, 1e-6),
            "copy {} moved:\n{:?}\n{:?}",
            a.id,
            a.world,
            b.world
        );
    }
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.item(cloud).unwrap().mesh.vertices, before);
    assert!(e.scene.item(rep).unwrap().physics_body().is_some());
}

/// Bake to Keys bakes the ordinary bodies and leaves an Instancer's
/// copies alone (they have no keys of their own).
#[test]
fn bake_to_keys_skips_instancer_copies() {
    let (mut e, _, rep, _, _) = pile(&[at(dvec3(0., 2., 0.))]);
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{rep}"));
    let cube = add_box(&mut e, "Cube", dvec3(5., 3., 0.), DVec3::splat(0.5));
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{cube}"));
    ok(&mut e, "operandi.physics.simulate frame:24");
    ok(&mut e, "operandi.physics.bake");
    assert!(e.scene.animation.channels.keys().any(|k| k.item == cube));
}

/// An Instancer body saves and reopens like any other body.
#[test]
fn an_instancer_body_saves_and_reopens() {
    let (mut e, _, rep, _, _) = pile(&[at(dvec3(0., 2., 0.))]);
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{rep}"));
    ok(
        &mut e,
        &format!("operandi.physics.set item:{rep} attr:shape value:sphere"),
    );
    let bytes = persistence::encode(&e.scene).unwrap();
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(rep).unwrap().physics_body(),
        e.scene.item(rep).unwrap().physics_body()
    );
}

/// Speed probe: 2,000 copies of a cube dropped in a loose stack, 48
/// frames. Run with
/// `cargo test --release --workspace --features operandi-app/physics -- replica_speed_probe --ignored --nocapture`.
#[test]
#[ignore = "speed probe"]
fn replica_speed_probe() {
    let places: Vec<Transform> = (0..2000)
        .map(|k| {
            let (x, z, y) = ((k % 20) as f64, ((k / 20) % 10) as f64, (k / 200) as f64);
            at(dvec3(x * 0.6 - 6., 1. + y * 0.6, z * 0.6 - 3.))
        })
        .collect();
    let (mut e, solver, rep, _, _) = pile(&places);
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{rep}"));
    let t = std::time::Instant::now();
    e.physics_sync();
    let setup = t.elapsed();
    let t = std::time::Instant::now();
    ok(&mut e, "operandi.physics.simulate frame:48");
    let run = t.elapsed();
    let t = std::time::Instant::now();
    go_to(&mut e, 48);
    let shown = copies(&e, rep).len();
    let show = t.elapsed();
    assert!(e.physics_problems(solver).is_empty());
    println!(
        "2000 copies: setup {setup:?}, 48 frames {run:?} ({:?}/frame), show a frame {show:?} ({shown} copies)",
        run / 48
    );
}

/// Two selected Instancers on one Point Source are refused (each would
/// write every point, the last one winning), and one reopened without its
/// cache freezes to where the copies settle (review of #862).
#[test]
fn freeze_refuses_a_shared_cloud_and_needs_no_cache() {
    let (mut e, _, rep, cloud, _) = pile(&[at(dvec3(0., 2., 0.)), at(dvec3(2., 3., 0.))]);
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{rep}"));
    ok(&mut e, "operandi.physics.simulate frame:30");
    go_to(&mut e, 30);
    let settled = copies(&e, rep);

    let bytes = persistence::encode(&e.scene).unwrap();
    let mut fresh = Editor {
        scene: persistence::decode(&bytes).unwrap(),
        ..Editor::default()
    };
    go_to(&mut fresh, 30);
    ok(
        &mut fresh,
        &format!("operandi.physics.replicas.freeze item:{rep}"),
    );
    for (a, b) in settled.iter().zip(&copies(&fresh, rep)) {
        assert!(a.world.abs_diff_eq(b.world, 1e-6), "copy {} moved", a.id);
    }

    let proto = e
        .scene
        .item(rep)
        .unwrap()
        .replicator
        .as_ref()
        .unwrap()
        .prototype;
    let twin = e.scene.add_replicator().unwrap();
    {
        let r = (e.scene.item_mut(twin).unwrap().replicator.as_deref_mut()).unwrap();
        r.point_source = cloud;
        r.prototype = proto;
    }
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{twin}"));
    let freeze = PhysicsCommand::FreezeReplicas {
        items: vec![rep, twin],
    };
    let refused = e.dispatch(Command::Physics(freeze)).unwrap_err();
    assert!(refused.contains("share a Point Source"), "{refused}");
}

/// Issue #2789: an Instancer on a Surface Generator, whose points have
/// hashed ids past the evaluated scene's id space, simulates too. Every
/// copy falls and rests at its own size, in the view (at half the Display
/// Density) as in renders, and a second look at an earlier frame agrees.
#[test]
fn copies_on_a_surface_generator_fall_too() {
    let (mut e, solver, rep, _, _) = pile(&[]);
    let sheet = add_box(&mut e, "Sheet", dvec3(0., 3., 0.), dvec3(8., 0.1, 8.));
    e.dispatch(Command::AddItem(item_list::AddItemKind::SurfaceGenerator))
        .unwrap();
    let source = e.scene.selection.item.unwrap();
    e.dispatch(Command::SetGenerator {
        item: source,
        settings: Box::new(duplication::generator::Generator {
            source: sheet,
            spacing: 2.,
            align: false,
            ..Default::default()
        }),
    })
    .unwrap();
    {
        let item = e.scene.item_mut(rep).unwrap();
        let r = item.replicator.as_deref_mut().unwrap();
        r.point_source = source;
        r.base_scale = 50.;
        r.display_density = 50.;
    }
    let start = copies(&e, rep);
    assert!(start.len() > 20, "{} copies", start.len());
    assert!(start.iter().any(|c| c.id >= 1 << 24), "hashed ids");
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{rep}"));
    ok(&mut e, "operandi.physics.simulate frame:72");
    assert!(
        e.physics_problems(solver).is_empty(),
        "{:?}",
        e.physics_problems(solver)
    );
    go_to(&mut e, 12);
    let falling = copies(&e, rep);
    assert_eq!(falling.len(), start.len());
    for (a, b) in start.iter().zip(&falling) {
        assert_eq!(a.id, b.id);
        assert!(height(b) < height(a) - 0.5, "copy {} fell", a.id);
        let (scale, _, _) = b.world.to_scale_rotation_translation();
        assert!((scale - DVec3::splat(0.5)).abs().max_element() < 1e-4);
    }
    // The evaluated items are where their copies are, for the view too.
    for display in [false, true] {
        let purpose = match display {
            true => evaluate::Purpose::Display { base_edit: None },
            false => evaluate::Purpose::Final,
        };
        let shown = e.evaluated(purpose);
        let made = replicator::copies(&e.scene, rep, display);
        assert!(!made.is_empty() && (made.len() < start.len()) == display);
        for c in made {
            let id = replicator::copy_id(rep, c.slot as usize);
            let world = shown.world_matrix(id).unwrap();
            assert!(world.abs_diff_eq(c.world, 1e-6), "copy {}", c.id);
        }
    }
    go_to(&mut e, 72);
    assert!(copies(&e, rep).iter().all(|c| height(c) < 1.5));
    go_to(&mut e, 12);
    assert_eq!(copies(&e, rep), falling);
}
