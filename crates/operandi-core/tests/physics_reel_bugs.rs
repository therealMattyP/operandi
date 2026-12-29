//! Soft-body cases from Jason's dynamics reel (#2531, #2516), rebuilt
//! from simple shapes: each one blew up or fell through before its fix.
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

/// A floor collider with its top at y 0.
fn floor(e: &mut Editor) -> u64 {
    let id = add_box(e, "Floor", dvec3(0., -0.1, 0.), dvec3(4., 0.2, 4.));
    ok(e, &format!("operandi.physics.makeCollider item:{id}"));
    id
}

/// A UV sphere of `radius` centred at `at`, made a soft body with its
/// default settings.
fn soft_ball(e: &mut Editor, at: DVec3, radius: f64, sides: u32, rings: u32) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let mut mesh = preset::matcap::sphere(sides, rings, "Default").unwrap();
    let scale = radius / preset::matcap::RADIUS;
    for p in &mut mesh.vertices {
        *p *= scale;
    }
    let item = e.scene.active_mut().unwrap();
    item.name = "Ball".into();
    item.mesh = mesh.into();
    item.transform.translation = at;
    let id = item.id;
    ok(
        e,
        &format!("operandi.physics.cloth.make item:{id} preset:softBody"),
    );
    id
}

fn end_at(e: &mut Editor, last: i64) {
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    ok(
        e,
        &format!("operandi.physics.solver.set item:{solver} attr:end value:{last}"),
    );
}

fn go_to(e: &mut Editor, frame: i64) -> std::result::Result<(), String> {
    command_line::run_line(e, &format!("operandi.physics.simulate frame:{frame}"))
        .expect("headless")?;
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
    Ok(())
}

/// World-space points item `id` shows now.
fn points(e: &Editor, id: u64) -> Vec<DVec3> {
    let shown = e.evaluated(Purpose::Final);
    let world = shown.world_matrix(id).unwrap();
    (shown.item(id).unwrap().mesh.vertices.iter())
        .map(|p| world.transform_point3(*p))
        .collect()
}

/// #2531: a soft ball resting on the floor with its lowest points pinned
/// (the ones within 4 mm of the floor) stays calm.
#[test]
fn a_soft_ball_pinned_where_it_touches_the_floor_stays_calm() {
    let mut e = Editor::default();
    floor(&mut e);
    let ball = soft_ball(&mut e, dvec3(0., 0.25, 0.), 0.25, 64, 48);
    let low: Vec<String> = (points(&e, ball).iter().enumerate())
        .filter(|(_, p)| p.y < 0.004)
        .map(|(i, _)| i.to_string())
        .collect();
    assert!(low.len() > 50, "{} low points", low.len());
    ok(
        &mut e,
        &format!(
            "operandi.physics.cloth.pin item:{ball} points:[{}]",
            low.join(",")
        ),
    );
    end_at(&mut e, 24);
    go_to(&mut e, 24).expect("simulates");
    let after = points(&e, ball);
    assert!(
        after.iter().all(|p| p.is_finite()),
        "every point is a number"
    );
    let top = after.iter().map(|p| p.y).fold(f64::MIN, f64::max);
    assert!(
        (0.3..0.6).contains(&top),
        "the ball keeps its shape, top at {top}"
    );
}

/// #2531, the other cases Jason measured: fewer pinned points, and the
/// lowest point alone on the fine ball.
#[test]
fn soft_balls_pinned_low_on_the_floor_stay_calm() {
    for (sides, rings, reach) in [(48, 32, 0.004), (64, 48, 1e-6)] {
        let mut e = Editor::default();
        floor(&mut e);
        let ball = soft_ball(&mut e, dvec3(0., 0.25, 0.), 0.25, sides, rings);
        let low: Vec<String> = (points(&e, ball).iter().enumerate())
            .filter(|(_, p)| p.y < reach)
            .map(|(i, _)| i.to_string())
            .collect();
        assert!(!low.is_empty());
        ok(
            &mut e,
            &format!(
                "operandi.physics.cloth.pin item:{ball} points:[{}]",
                low.join(",")
            ),
        );
        end_at(&mut e, 24);
        go_to(&mut e, 24).expect("simulates");
        let after = points(&e, ball);
        assert!(
            after.iter().all(|p| p.is_finite()),
            "{sides} x {rings}: every point is a number"
        );
        let top = after.iter().map(|p| p.y).fold(f64::MIN, f64::max);
        assert!((0.3..0.6).contains(&top), "{sides} x {rings}: top at {top}");
    }
}

/// #2516: a soft ball with a thin Thickness, dropped from 1 m, rests on a
/// floor whose Collision Shape is Mesh: a closed box or one flat
/// polygon. It fell straight through both.
#[test]
fn a_thin_soft_ball_rests_on_a_mesh_floor() {
    for (floor_kind, radius) in [("box", 0.2), ("box", 0.05), ("plane", 0.2), ("plane", 0.05)] {
        let mut e = Editor::default();
        let ground = match floor_kind {
            "box" => add_box(&mut e, "Floor", dvec3(0., -0.1, 0.), dvec3(4., 0.2, 4.)),
            _ => {
                e.dispatch(Command::NewMesh).unwrap();
                let item = e.scene.active_mut().unwrap();
                item.name = "Floor".into();
                item.mesh = Mesh {
                    vertices: vec![
                        dvec3(-2., 0., -2.),
                        dvec3(-2., 0., 2.),
                        dvec3(2., 0., 2.),
                        dvec3(2., 0., -2.),
                    ],
                    faces: vec![Face {
                        vertices: vec![0, 1, 2, 3],
                        uv: None,
                        material: "Default".into(),
                        smooth: false,
                        part: None,
                        material_label: None,
                    }]
                    .into(),
                    ..Default::default()
                }
                .into();
                item.id
            }
        };
        ok(
            &mut e,
            &format!("operandi.physics.makeCollider item:{ground}"),
        );
        ok(
            &mut e,
            &format!("operandi.physics.set item:{ground} attr:shape value:mesh"),
        );
        let ball = soft_ball(&mut e, dvec3(0., 1. + radius, 0.), radius, 24, 16);
        ok(
            &mut e,
            &format!("operandi.physics.cloth.set item:{ball} attr:thickness value:0.004"),
        );
        end_at(&mut e, 36);
        go_to(&mut e, 36).expect("simulates");
        let low = points(&e, ball)
            .iter()
            .map(|p| p.y)
            .fold(f64::MAX, f64::min);
        assert!(
            low > -0.05,
            "{floor_kind} floor, radius {radius}: the ball's lowest point is at {low}"
        );
    }
}
