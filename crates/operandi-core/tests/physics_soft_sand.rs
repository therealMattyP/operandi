//! #2514 from Jason's dynamics reel: a soft ball thrown into a block of
//! sand. Points the sand leant on carry its mass for the frame, and shape
//! matching took the centre of those laden masses with a rest shape
//! centred on the cloth's own: every substep it pulled the whole ball
//! into the sand, which flattened it and threw the grains metres away.
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn add_box(e: &mut Editor, at: DVec3, size: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, size).unwrap().into();
    item.transform.translation = at;
    item.id
}

fn points(e: &Editor, id: u64) -> Vec<DVec3> {
    let shown = e.evaluated(Purpose::Final);
    let world = shown.world_matrix(id).unwrap();
    (shown.item(id).unwrap().mesh.vertices.iter())
        .map(|p| world.transform_point3(*p))
        .collect()
}

/// Jason's setup: a 0.4 × 0.5 × 0.3 m block of sand on a floor, and a soft
/// ball of radius 0.2 m 1.6 m away that a rule throws at it at 4 m/s.
/// The grains and the ball's points at frame `last`.
fn ball_into_sand(method: &str, last: i64) -> (Vec<DVec3>, Vec<DVec3>) {
    let mut e = Editor::default();
    let floor = add_box(&mut e, dvec3(0., -0.1, 0.), dvec3(8., 0.2, 8.));
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{floor}"),
    );
    let sand = add_box(&mut e, dvec3(0., 0.25, 0.), dvec3(0.4, 0.5, 0.3));
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{sand} type:sand"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.continuum.set item:{sand} attr:method value:{method}"),
    );
    e.dispatch(Command::NewMesh).unwrap();
    let mut mesh = preset::matcap::sphere(24, 16, "Default").unwrap();
    let scale = 0.2 / preset::matcap::RADIUS;
    for p in &mut mesh.vertices {
        *p *= scale;
    }
    let item = e.scene.active_mut().unwrap();
    item.mesh = mesh.into();
    item.transform.translation = dvec3(-1.6, 0.6, 0.);
    let ball = item.id;
    ok(
        &mut e,
        &format!("operandi.physics.cloth.make item:{ball} preset:softBody"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.rule.add target:{ball} when:\"frame < 1.5\" set:vx to:4"),
    );
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    ok(
        &mut e,
        &format!("operandi.physics.solver.set item:{solver} attr:end value:{last}"),
    );
    ok(&mut e, &format!("operandi.physics.simulate frame:{last}"));
    let t = e.scene.time.rate.tick_of(last);
    e.set_current_time(t, false).unwrap();
    (points(&e, sand), points(&e, ball))
}

fn settles(method: &str) {
    let (grains, ball) = ball_into_sand(method, 16);
    let under = grains.iter().filter(|p| p.y < -0.02).count();
    let far = grains.iter().map(|p| p.length()).fold(0.0, f64::max);
    assert!(
        under == 0 && far < 1.0,
        "{method}: {under} grains under the floor, one {far} m away"
    );
    let (lo, hi) = (ball.iter()).fold((f64::MAX, f64::MIN), |(lo, hi), p| {
        (lo.min(p.y), hi.max(p.y))
    });
    assert!(
        hi - lo > 0.3,
        "{method}: the ball flattened to {} m",
        hi - lo
    );
}

#[test]
fn a_soft_ball_thrown_into_sand_leaves_it_on_the_floor() {
    settles("mls");
}

#[test]
fn a_soft_ball_thrown_into_position_based_sand_leaves_it_on_the_floor() {
    settles("positionBased");
}
