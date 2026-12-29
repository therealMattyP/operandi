//! #2533 from Jason's dynamics reel: a soft body on a finely cut Mesh
//! collider. Each cloth triangle was tested against every mesh triangle
//! under it; on a fine mesh the corners under it are measured instead
//! (`cloth_mesh_spans.rs`), and the ball rests as it does on a coarse one.
#![cfg(feature = "physics")]
use glam::dvec3;
use operandi_core::evaluate::Purpose;
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

/// A 0.8 m square ground at height 0 cut into `n` × `n` quads, with
/// ripples 2 mm high.
fn ground(n: usize) -> Mesh {
    let mut vertices = Vec::new();
    for j in 0..=n {
        for i in 0..=n {
            let x = -0.4 + 0.8 * i as f64 / n as f64;
            let z = -0.4 + 0.8 * j as f64 / n as f64;
            vertices.push(dvec3(x, 0.002 * (x * 40.).sin() * (z * 30.).cos(), z));
        }
    }
    let at = |i: usize, j: usize| (j * (n + 1) + i) as u32;
    let faces = (0..n * n)
        .map(|k| {
            let (i, j) = (k % n, k / n);
            Face {
                vertices: vec![at(i, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j)],
                uv: None,
                material: "Default".into(),
                smooth: false,
                part: None,
                material_label: None,
            }
        })
        .collect::<Vec<_>>();
    Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
}

/// The lowest point of a soft ball of radius 0.2 m dropped on a ground of
/// `n` × `n` quads (shape Mesh), after 30 frames.
fn lowest_on(n: usize) -> f64 {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = ground(n).into();
    let floor = item.id;
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{floor}"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.set item:{floor} attr:shape value:mesh"),
    );
    e.dispatch(Command::NewMesh).unwrap();
    let mut mesh = preset::matcap::sphere(24, 16, "Default").unwrap();
    let scale = 0.2 / preset::matcap::RADIUS;
    for p in &mut mesh.vertices {
        *p *= scale;
    }
    let item = e.scene.active_mut().unwrap();
    item.mesh = mesh.into();
    item.transform.translation = dvec3(0., 0.3, 0.);
    let ball = item.id;
    ok(
        &mut e,
        &format!("operandi.physics.cloth.make item:{ball} preset:softBody"),
    );
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    ok(
        &mut e,
        &format!("operandi.physics.solver.set item:{solver} attr:end value:30"),
    );
    ok(&mut e, "operandi.physics.simulate frame:30");
    let t = e.scene.time.rate.tick_of(30);
    e.set_current_time(t, false).unwrap();
    let shown = e.evaluated(Purpose::Final);
    let world = shown.world_matrix(ball).unwrap();
    (shown.item(ball).unwrap().mesh.vertices.iter())
        .map(|p| world.transform_point3(*p).y)
        .fold(f64::INFINITY, f64::min)
}

/// On 120 × 120 quads (each 7 mm, far smaller than the ball's 5 cm
/// triangles) the ball rests as on 4 × 4 quads, on the ground.
#[test]
fn a_soft_ball_rests_on_a_finely_cut_mesh_as_on_a_coarse_one() {
    let (coarse, fine) = (lowest_on(4), lowest_on(120));
    assert!(coarse > -0.01 && coarse < 0.02, "coarse: {coarse}");
    assert!(fine > -0.01 && fine < 0.02, "fine: {fine}");
    assert!(
        (coarse - fine).abs() < 0.005,
        "coarse {coarse}, fine {fine}"
    );
}
