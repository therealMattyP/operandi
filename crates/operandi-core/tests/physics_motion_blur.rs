//! Motion blur sees the simulation move (physics_motion.rs): a render's
//! samples across the shutter read the scene through
//! `Editor::evaluated_at`, and the shown bodies, cloth and particles are
//! there where they are at that time, not frozen at the shown frame.
#![cfg(feature = "physics")]
use glam::{DMat4, DQuat, DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::physics_motion::{BodySteps, body_at, toward};
use operandi_core::time_tick::Tick;
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

/// The time of `frame` (any fraction).
fn at_frame(e: &Editor, frame: f64) -> Tick {
    Tick::from_seconds(frame / e.scene.time.rate.as_f64())
}

/// The shown scene at `frame` (any fraction), as a motion blur sample.
fn sample(e: &Editor, frame: f64) -> Scene {
    e.evaluated_at(at_frame(e, frame), Purpose::Final)
}

fn seconds_per_frame(e: &Editor) -> f64 {
    1.0 / e.scene.time.rate.as_f64()
}

fn add_box(e: &mut Editor, at: DVec3, centre: DVec3, size: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = "Box".into();
    item.mesh = cube_geometry(centre, size).unwrap().into();
    item.transform.translation = at;
    item.id
}

/// A 1 m box dropped from 3 m above a ground slab, simulated to `end`.
fn falling(end: i64) -> (Editor, u64) {
    let mut e = Editor::default();
    let ground = add_box(
        &mut e,
        dvec3(0., -0.5, 0.),
        DVec3::ZERO,
        dvec3(20., 1., 20.),
    );
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{ground}"),
    );
    let body = add_box(&mut e, dvec3(0., 3., 0.), DVec3::ZERO, DVec3::ONE);
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{body}"));
    ok(&mut e, &format!("operandi.physics.simulate frame:{end}"));
    (e, body)
}

fn height(scene: &Scene, id: u64) -> f64 {
    scene.world_matrix(id).unwrap().w_axis.y
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn a_falling_body_blurs_along_its_fall() {
    let (mut e, body) = falling(12);
    let simulated: Vec<f64> = (7..=9)
        .map(|f| {
            go_to(&mut e, f);
            height(&e.scene, body)
        })
        .collect();
    go_to(&mut e, 8);
    let (h7, h8, h9) = (simulated[0], simulated[1], simulated[2]);
    assert!(h7 > h8 && h8 > h9, "falling: {simulated:?}");
    let shown = |f: f64| height(&sample(&e, f), body);
    // Exactly on the simulated frames, between them in between.
    assert!(close(shown(8.0), h8));
    assert!(close(shown(7.0), h7), "{} {h7}", shown(7.0));
    assert!(close(shown(9.0), h9), "{} {h9}", shown(9.0));
    assert!(h7 > shown(7.5) && shown(7.5) > h8);
    assert!(h8 > shown(8.5) && shown(8.5) > h9);
    // The document stays where it was.
    assert!(close(height(&e.scene, body), h8));
}

#[test]
fn the_last_simulated_frame_carries_on() {
    let (mut e, body) = falling(8);
    go_to(&mut e, 7);
    let h7 = height(&e.scene, body);
    go_to(&mut e, 8);
    let h8 = height(&e.scene, body);
    // Frame 9 isn't simulated: the step from 7 to 8 goes on.
    let half = height(&sample(&e, 8.5), body);
    assert!(
        (half - (h8 + (h8 - h7) * 0.5)).abs() < 1e-9,
        "{half} {h7} {h8}"
    );
}

#[test]
fn a_spinning_body_turns_about_its_centre() {
    let mut e = Editor::default();
    // The mesh sits a metre off the item's origin.
    let body = add_box(&mut e, dvec3(0., 3., 0.), dvec3(1., 0., 0.), DVec3::ONE);
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{body}"));
    ok(
        &mut e,
        "operandi.physics.solver.set attr:gravity value:[0,0,0]",
    );
    ok(
        &mut e,
        &format!("operandi.physics.set item:{body} attr:spin value:[0,6,0]"),
    );
    ok(&mut e, "operandi.physics.simulate frame:10");
    go_to(&mut e, 5);
    let centre = |s: &Scene| {
        s.world_matrix(body)
            .unwrap()
            .transform_point3(dvec3(1., 0., 0.))
    };
    let origin = |s: &Scene| s.world_matrix(body).unwrap().w_axis.truncate();
    let now = e.scene.clone();
    let half = sample(&e, 5.5);
    let next = sample(&e, 6.0);
    assert!(
        centre(&now).distance(centre(&half)) < 1e-4,
        "the centre stays"
    );
    // The origin swings round the centre: on the arc, not the chord.
    let radius = origin(&now).distance(centre(&now));
    assert!((origin(&half).distance(centre(&half)) - radius).abs() < 1e-6);
    let chord_middle = origin(&now).lerp(origin(&next), 0.5);
    assert!(
        origin(&half).distance(chord_middle) > 1e-4,
        "{chord_middle}"
    );
    // Half the turn of the whole frame.
    let turn = |s: &Scene| {
        s.world_matrix(body)
            .unwrap()
            .to_scale_rotation_translation()
            .1
    };
    let whole = turn(&next).angle_between(turn(&now));
    let part = turn(&half).angle_between(turn(&now));
    assert!(
        whole > 0.2,
        "6 rad/s turn a quarter radian a frame: {whole}"
    );
    assert!((part - whole * 0.5).abs() < 1e-6, "{part} {whole}");
}

#[test]
fn particles_go_on_at_their_velocity() {
    let mut e = Editor::default();
    ok(&mut e, "operandi.physics.particles.add position:[0,2,0]");
    let system = e.scene.particle_systems().next().unwrap().id;
    ok(&mut e, "operandi.physics.simulate frame:6");
    go_to(&mut e, 4);
    let now = e.scene.particle_points.get(system).unwrap().data.clone();
    assert!(!now.is_empty(), "frame 4 has particles");
    let later = sample(&e, 4.5);
    let moved = &later.particle_points.get(system).unwrap().data;
    assert_eq!(moved.ids, now.ids);
    let seconds = 0.5 * seconds_per_frame(&e);
    for ((p, q), v) in now
        .positions
        .iter()
        .zip(&moved.positions)
        .zip(&now.velocities)
    {
        assert!(q.distance(*p + *v * seconds) < 1e-9);
    }
    assert!(now.velocities.iter().any(|v| v.length() > 0.1), "they fly");
    // The shown mesh carries the moved points.
    let shown = later.item(system).unwrap().mesh.vertices[0];
    let world = later.world_matrix(system).unwrap();
    assert!(world.transform_point3(shown).distance(moved.positions[0]) < 1e-9);
}

/// A falling 1 m cloth sheet of 9 × 9 points at y = 2.
fn sheet(e: &mut Editor) -> u64 {
    const N: u32 = 9;
    e.dispatch(Command::NewMesh).unwrap();
    let mut vertices = Vec::new();
    let mut faces = Vec::new();
    for j in 0..N {
        for i in 0..N {
            let (u, v) = (i as f64 / (N - 1) as f64, j as f64 / (N - 1) as f64);
            vertices.push(dvec3(u - 0.5, 0., v - 0.5));
            if i + 1 < N && j + 1 < N {
                let a = j * N + i;
                faces.push(Face {
                    vertices: vec![a, a + N, a + N + 1, a + 1],
                    uv: None,
                    material: "Default".into(),
                    smooth: true,
                    part: None,
                    material_label: None,
                });
            }
        }
    }
    let item = e.scene.active_mut().unwrap();
    item.mesh = Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
    .into();
    item.transform.translation = dvec3(0., 2., 0.);
    let sheet = item.id;
    ok(e, &format!("operandi.physics.cloth.make item:{sheet}"));
    sheet
}

#[test]
fn cloth_goes_on_at_its_velocity() {
    let mut e = Editor::default();
    let sheet = sheet(&mut e);
    ok(&mut e, "operandi.physics.simulate frame:10");
    go_to(&mut e, 6);
    let velocities = (e.scene.physics_motion.parts())
        .and_then(|p| p.cloth.get(&sheet).cloned())
        .expect("cloth velocities");
    let points = |s: &Scene| {
        let world = s.world_matrix(sheet).unwrap();
        let mesh = &s.item(sheet).unwrap().mesh;
        (mesh.vertices.iter())
            .map(|p| world.transform_point3(*p))
            .collect::<Vec<_>>()
    };
    let now = points(&e.evaluated(Purpose::Final));
    let later = points(&sample(&e, 6.25));
    let seconds = 0.25 * seconds_per_frame(&e);
    for ((p, q), v) in now.iter().zip(&later).zip(velocities.iter()) {
        assert!(q.distance(*p + *v * seconds) < 1e-9);
    }
    assert!(velocities.iter().all(|v| v.y < -1.0), "it falls");
}

#[test]
fn nothing_moves_before_the_start_after_the_end_or_at_the_frame() {
    let (mut e, body) = falling(12);
    ok(&mut e, "operandi.physics.solver.set attr:end value:12");
    go_to(&mut e, 8);
    let h8 = height(&e.scene, body);
    assert!(close(height(&sample(&e, 8.0), body), h8));
    // After the end the last frame holds still.
    go_to(&mut e, 20);
    let held = height(&e.scene, body);
    assert!(close(height(&sample(&e, 20.4), body), held));
    // Before the start the body shows its own place.
    go_to(&mut e, 0);
    assert!(e.scene.physics_motion.is_empty());
    assert!(close(height(&sample(&e, 0.4), body), 3.0));
}

#[test]
fn a_move_toward_a_place_lands_on_it_and_goes_on_past_it() {
    let centre = dvec3(0.5, 0., 0.);
    let a = DMat4::from_scale_rotation_translation(
        dvec3(2., 2., 2.),
        DQuat::from_rotation_y(0.3),
        dvec3(1., 2., 3.),
    );
    let b = DMat4::from_scale_rotation_translation(
        dvec3(2., 2., 2.),
        DQuat::from_rotation_y(0.9),
        dvec3(2., 1., 3.),
    );
    let same = |x: DMat4, y: DMat4| x.abs_diff_eq(y, 1e-9);
    assert!(same(toward(a, b, centre, 0.0).unwrap(), a));
    assert!(same(toward(a, b, centre, 1.0).unwrap(), b));
    // On past b at the same pace, and back before a.
    let past = toward(a, b, centre, 2.0).unwrap();
    let back = toward(b, a, centre, 1.0).unwrap();
    assert!(same(toward(a, past, centre, 0.5).unwrap(), b));
    assert!(same(back, a));
    // Only one side known: the other side's step goes on.
    let steps = BodySteps {
        before: Some(a),
        after: None,
    };
    let ahead = body_at(b, &steps, centre, 1.0).unwrap();
    assert!(same(toward(a, ahead, centre, 0.5).unwrap(), b));
    assert!(body_at(b, &BodySteps::default(), centre, 0.5).is_none());
}

#[test]
fn a_particle_surface_keeps_its_polygons_and_moves_with_its_particles() {
    let mut e = Editor::default();
    ok(&mut e, "operandi.physics.particles.add position:[0,2,0]");
    let system = e.scene.particle_systems().next().unwrap().id;
    ok(
        &mut e,
        &format!("operandi.physics.surface.add item:{system}"),
    );
    let surface = e.scene.particle_surfaces().next().unwrap().id;
    ok(&mut e, "operandi.physics.simulate frame:6");
    go_to(&mut e, 4);
    let world_points = |s: &Scene| {
        let world = s.world_matrix(surface).unwrap();
        let mesh = &s.item(surface).unwrap().mesh;
        let points: Vec<DVec3> = mesh
            .vertices
            .iter()
            .map(|p| world.transform_point3(*p))
            .collect();
        (points, mesh.faces.len())
    };
    let (now, faces) = world_points(&e.evaluated(Purpose::Final));
    assert!(faces > 0, "the particles have a surface");
    let (later, later_faces) = world_points(&sample(&e, 4.5));
    assert_eq!(
        (later.len(), later_faces),
        (now.len(), faces),
        "the same polygons"
    );
    // Each point goes on at a blend of its particles' velocities.
    let velocities = &e.scene.particle_points.get(system).unwrap().data.velocities;
    let seconds = 0.5 * seconds_per_frame(&e);
    let lo = velocities.iter().fold(DVec3::INFINITY, |a, v| a.min(*v)) * seconds;
    let hi = velocities
        .iter()
        .fold(DVec3::NEG_INFINITY, |a, v| a.max(*v))
        * seconds;
    for (p, q) in now.iter().zip(&later) {
        let step = *q - *p;
        assert!(
            step.cmpge(lo - 1e-9).all() && step.cmple(hi + 1e-9).all(),
            "{step}"
        );
    }
    assert!(
        now.iter().zip(&later).all(|(p, q)| p.distance(*q) > 1e-4),
        "all of it moves"
    );
}
