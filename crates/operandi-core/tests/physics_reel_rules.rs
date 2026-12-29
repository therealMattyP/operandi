//! #2515 from Jason's dynamics reel: `near()` of an item the simulation
//! moves measured to where that item started, so a rule kept firing
//! after a rigid or soft body had gone past.
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn add_box(e: &mut Editor, name: &str, at: DVec3, size: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    item.mesh = cube_geometry(DVec3::ZERO, size).unwrap().into();
    item.transform.translation = at;
    item.id
}

/// A 0.4 m ball named Mover at `at`, made a rigid body or a soft body.
fn mover(e: &mut Editor, at: DVec3, soft: bool) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let mut mesh = preset::matcap::sphere(16, 12, "Default").unwrap();
    let scale = 0.2 / preset::matcap::RADIUS;
    for p in &mut mesh.vertices {
        *p *= scale;
    }
    let item = e.scene.active_mut().unwrap();
    item.name = "Mover".into();
    item.mesh = mesh.into();
    item.transform.translation = at;
    let id = item.id;
    if soft {
        ok(
            e,
            &format!("operandi.physics.cloth.make item:{id} preset:softBody"),
        );
    } else {
        ok(e, &format!("operandi.physics.makeDynamic item:{id}"));
    }
    id
}

/// The box's height at `frame`.
fn height(e: &mut Editor, id: u64, frame: i64) -> f64 {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
    let shown = e.evaluated(Purpose::Final);
    shown.world_matrix(id).unwrap().w_axis.y
}

/// A box rests about 2.1 m from a ball that a rule keeps moving away at 4 m/s;
/// from frame `from` a second rule throws the box up while `near(Mover)`
/// is under 2.2 m. The box's height at `frames`.
fn box_heights(soft: bool, from: i64, frames: [i64; 3]) -> Vec<f64> {
    let mut e = Editor::default();
    let floor = add_box(&mut e, "Floor", dvec3(0., -0.1, 0.), dvec3(20., 0.2, 4.));
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{floor}"),
    );
    let target = add_box(&mut e, "Target", dvec3(0., 0.15, 0.), DVec3::splat(0.3));
    ok(
        &mut e,
        &format!("operandi.physics.makeDynamic item:{target}"),
    );
    // Beside the box's way, so the two don't meet.
    let ball = mover(&mut e, dvec3(-2.0, 0.6, 0.5), soft);
    ok(
        &mut e,
        &format!("operandi.physics.rule.add target:{ball} set:vx to:4"),
    );
    ok(
        &mut e,
        &format!(
            "operandi.physics.rule.add target:{target} when:\"frame >= {from} && near(Mover) < 2.2\" set:vy to:5"
        ),
    );
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    ok(
        &mut e,
        &format!("operandi.physics.solver.set item:{solver} attr:end value:40"),
    );
    ok(&mut e, "operandi.physics.simulate frame:40");
    frames.map(|f| height(&mut e, target, f)).to_vec()
}

/// From frame 30 the ball is 5 m past its start, so the box stays; from
/// frame 1 it is still within 2.2 m, so the box is thrown.
fn near_follows(soft: bool) {
    let late = box_heights(soft, 30, [32, 36, 40]);
    assert!(
        late.iter().all(|y| *y < 0.2),
        "soft {soft}: thrown late: {late:?}"
    );
    let early = box_heights(soft, 1, [6, 10, 14]);
    assert!(
        early.iter().any(|y| *y > 0.5),
        "soft {soft}: not thrown early: {early:?}"
    );
}

#[test]
fn near_follows_a_rigid_body_the_simulation_moves() {
    near_follows(false);
}

#[test]
fn near_follows_a_soft_body_the_simulation_moves() {
    near_follows(true);
}
