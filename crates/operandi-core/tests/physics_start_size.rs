//! New materials and smoke as fine as the thing they are made from
//! (physics_start_size.rs), and the estimate of what they take
//! (physics_estimate.rs) against what the solver then makes.
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::physics_estimate;
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

/// A box mesh `size` big, scaled by `scale`, its middle at y = `up`.
fn add_box(e: &mut Editor, size: DVec3, scale: f64, up: f64) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = "Box".into();
    item.mesh = cube_geometry(DVec3::ZERO, size).unwrap().into();
    item.transform.translation = dvec3(0., up, 0.);
    item.transform.scale = DVec3::splat(scale);
    item.id
}

fn numbers(e: &Editor, id: u64) -> (f64, f64) {
    let c = e.scene.item(id).unwrap().continuum().unwrap();
    (c.resolution, c.domain_margin)
}

#[test]
fn a_new_material_is_as_fine_as_its_mesh_is_big() {
    let mut e = Editor::default();
    let usual = add_box(&mut e, DVec3::ONE, 1.0, 0.0);
    let glass = add_box(&mut e, DVec3::splat(0.1), 1.0, 0.0);
    // The item's scale counts, not only the mesh.
    let scaled = add_box(&mut e, DVec3::ONE, 0.1, 0.0);
    for id in [usual, glass, scaled] {
        ok(
            &mut e,
            &format!("operandi.physics.continuum.make item:{id} type:liquid"),
        );
    }
    assert_eq!(numbers(&e, usual), (0.05, 1.0), "as always");
    assert_eq!(numbers(&e, glass), (0.01, 0.2));
    assert_eq!(numbers(&e, scaled), (0.01, 0.2));

    // Another type keeps the Resolution that was set; the Margin, still
    // liquid's start for this mesh, takes sand's.
    ok(
        &mut e,
        &format!("operandi.physics.continuum.set item:{glass} attr:resolution value:0.008"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{glass} type:sand"),
    );
    assert_eq!(numbers(&e, glass), (0.008, 0.1));
}

/// Changing the type gives a setting still at the old type's start the
/// new type's start, and keeps one the person set (physics QA, 25.12.).
#[test]
fn a_new_type_takes_its_own_start_where_nothing_was_set() {
    let mut e = Editor::default();
    let cube = add_box(&mut e, DVec3::splat(0.1), 1.0, 0.0);
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{cube} type:sand"),
    );
    let sand = numbers(&e, cube);
    ok(
        &mut e,
        &format!("operandi.physics.continuum.set item:{cube} attr:type value:liquid"),
    );
    assert_eq!(numbers(&e, cube), (0.01, 0.2), "liquid's own start");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(numbers(&e, cube), sand, "one undo step");
    // The Make menu does the same.
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{cube} type:liquid"),
    );
    assert_eq!(numbers(&e, cube), (0.01, 0.2));
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{cube} type:sand"),
    );
    assert_eq!(numbers(&e, cube), sand, "and back");
    // A Resolution the person set stays; the Margin still follows.
    ok(
        &mut e,
        &format!("operandi.physics.continuum.set item:{cube} attr:resolution value:0.008"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.continuum.set item:{cube} attr:type value:liquid"),
    );
    assert_eq!(numbers(&e, cube), (0.008, 0.2));
}

#[test]
fn a_new_domain_is_as_big_as_its_source() {
    let mut e = Editor::default();
    let candle = add_box(&mut e, DVec3::splat(0.1), 1.0, 2.0);
    ok(
        &mut e,
        &format!("operandi.physics.smoke.source item:{candle} type:fire"),
    );
    let item = e.scene.smoke_domains().next().unwrap();
    let d = item.smoke_domain().unwrap();
    assert_eq!((d.voxel_size, d.size), (0.01, dvec3(0.4, 0.6, 0.4)));
    // The floor a sixth of the box below the source, the volume's own
    // box with it.
    let floor = item.transform.translation.y;
    assert!((floor - 1.9).abs() < 1e-9, "{floor}");
    let (lo, hi) = d.local_box();
    assert_eq!(item.volume.as_ref().unwrap().bounds, Some([lo, hi]));
    let s = e.scene.item(candle).unwrap().smoke_source().unwrap();
    assert_eq!((s.thickness, s.radius), (0.02, 0.05));
}

/// The estimate against the frames: the count within a few percent and
/// the memory with it.
#[test]
fn the_estimate_is_what_the_solver_makes() {
    for kind in ["sand", "slurry", "liquid"] {
        let mut e = Editor::default();
        let id = add_box(&mut e, dvec3(0.2, 0.1, 0.2), 1.0, 0.5);
        ok(
            &mut e,
            &format!("operandi.physics.continuum.make item:{id} type:{kind}"),
        );
        let guess = physics_estimate::material(&e.scene, e.scene.item(id).unwrap()).unwrap();
        assert!(!guess.too_many());
        // What the second frame adds: the start frame has no matrices yet.
        let mut held = [0, 0];
        for (at, frame) in [(0, 1), (1, 2)] {
            ok(&mut e, &format!("operandi.physics.simulate frame:{frame}"));
            let memory = e.physics.cache_memory();
            held[at] = memory.in_memory + memory.on_disk;
        }
        let t = e.scene.time.rate.tick_of(1);
        e.set_current_time(t, false).unwrap();
        let made = e.scene.particle_points.get(id).unwrap().data.len() as f64;
        let near = |a: f64, b: f64| (a / b - 1.0).abs() < 0.1;
        assert!(near(guess.count as f64, made), "{kind}: {guess:?}, {made}");
        let a_frame = (held[1] - held[0]) as f64;
        assert!(
            near(guess.frame_bytes as f64, a_frame),
            "{kind}: {guess:?}, {a_frame}"
        );
    }
}

#[test]
fn far_too_fine_says_so_before_it_runs() {
    let mut e = Editor::default();
    let id = add_box(&mut e, DVec3::ONE, 1.0, 0.0);
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{id} type:liquid"),
    );
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    let text = |e: &Editor| {
        let item = e.scene.item(id).unwrap();
        physics_estimate::material(&e.scene, item).unwrap().text()
    };
    assert_eq!(text(&e), "about 64,000 particles, 4.2 MB a frame");
    assert!(physics_estimate::cache_text(&e.scene, solver).is_some());
    ok(
        &mut e,
        &format!("operandi.physics.continuum.set item:{id} attr:resolution value:0.01"),
    );
    assert_eq!(
        text(&e),
        "about 8 million particles, more than the 4 million it may have"
    );
    assert!(physics_estimate::cache_text(&e.scene, solver).is_none());
}

#[test]
fn cancel_without_a_simulation_says_so() {
    let mut e = Editor::default();
    ok(&mut e, "operandi.physics.solver.add");
    let said = command_line::run_line(&mut e, "operandi.physics.cancel")
        .expect("headless")
        .expect_err("nothing runs");
    assert!(said.contains("No simulation is running"), "{said}");
}
