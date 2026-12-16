//! Any mesh as a cage deformer (deformer sources step 6): a Cage Deformer
//! step binds a mesh into another mesh item (mean value coordinates), and
//! moving, scaling, turning, keying, deforming or skinning the cage moves
//! the mesh inside with it.
use crate::mesh_stack_tools::{add, add_effector, with_base};
use glam::{DQuat, DVec3};
use operandi_core::mesh_stack::OpStatus;
use operandi_core::meshop_cage::{cage_triangles, mean_value_coordinates};
use operandi_core::*;
use serde_json::{Value, json};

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

/// A box of 0.6 m with 4 segments a side (a mesh with inside-the-cage
/// points all over), the mesh to deform.
fn inner() -> Mesh {
    primitive::segmented_cube(DVec3::ZERO, DVec3::splat(0.6), [4, 4, 4]).unwrap()
}

/// The inner mesh and a 1 m cube cage item around it; no step yet.
fn scene() -> (Editor, u64, u64) {
    let (mut e, id) = with_base(inner());
    e.scene.new_mesh().unwrap();
    let cage = e.scene.items.last().unwrap().id;
    e.scene.item_mut(cage).unwrap().mesh = cube_geometry(DVec3::ZERO, DVec3::ONE).unwrap().into();
    (e, id, cage)
}

/// [`scene`] with the cage step added and bound by the command.
fn bound() -> (Editor, u64, u64) {
    let (mut e, id, cage) = scene();
    ok(&mut e, &format!("operandi.cage.add item:{id} cage:{cage}"));
    (e, id, cage)
}

fn shown(e: &Editor, item: u64) -> Mesh {
    let s = e.evaluated(evaluate::Purpose::Final);
    s.item(item).unwrap().mesh.open().clone()
}

fn statuses(e: &Editor, item: u64) -> Vec<OpStatus> {
    e.mesh_stack
        .current(&e.scene, e.scene.item(item).unwrap())
        .unwrap()
        .statuses
}

fn noted(e: &Editor, item: u64, what: &str) -> bool {
    matches!(statuses(e, item).last(), Some(OpStatus::Noted(n)) if n[0].text.contains(what))
}

fn query(e: &Editor) -> Value {
    let text = command_exec::answer(e, "operandi.cage.query", &Default::default())
        .expect("a query")
        .expect("it answers");
    serde_json::from_str(&text).unwrap()
}

/// Every point of `got` is `want(p)` of the inner mesh's point `p`.
fn moved_by(got: &Mesh, want: impl Fn(DVec3) -> DVec3, tol: f64) {
    let base = inner();
    assert_eq!(got.vertices.len(), base.vertices.len());
    for (p, was) in got.vertices.iter().zip(&base.vertices) {
        let w = want(*was);
        assert!(p.distance(w) < tol, "{was} went to {p}, not {w}");
    }
}

#[test]
fn mean_value_coordinates_give_the_point_back() {
    let cage = cube_geometry(DVec3::ZERO, DVec3::ONE).unwrap();
    let tris = cage_triangles(&cage);
    let mut w = vec![0.; cage.vertices.len()];
    for x in [
        DVec3::ZERO,
        DVec3::new(0.1, -0.3, 0.2),
        DVec3::new(0.49, 0.49, -0.49),
        // On a face, on an edge, on a corner.
        DVec3::new(0.5, 0.1, 0.2),
        DVec3::new(0.5, 0.5, 0.),
        DVec3::new(-0.5, 0.5, 0.5),
        // Outside.
        DVec3::new(0.9, 0.2, -0.1),
    ] {
        assert!(mean_value_coordinates(x, &cage.vertices, &tris, &mut w));
        let sum: f64 = w.iter().sum();
        assert!((sum - 1.).abs() < 1e-12, "{x}: sum {sum}");
        let back: DVec3 = w.iter().zip(&cage.vertices).map(|(w, p)| *p * *w).sum();
        assert!(back.distance(x) < 1e-9, "{x} came back as {back}");
    }
}

#[test]
fn an_unbound_or_cageless_step_passes_the_mesh_through() {
    let (mut e, id, _) = scene();
    add(&mut e, id, "deform.cage.item", json!({}));
    assert_eq!(shown(&e, id), inner());
    assert_eq!(statuses(&e, id), vec![OpStatus::Ok]);
    let (mut e, id, cage) = scene();
    add(&mut e, id, "deform.cage.item", json!({ "cage": cage }));
    assert_eq!(shown(&e, id), inner());
    assert!(noted(&e, id, "press Bind"), "{:?}", statuses(&e, id));
}

#[test]
fn an_unmoved_cage_changes_nothing() {
    let (mut e, id, cage) = bound();
    assert_eq!(shown(&e, id), inner(), "exactly as it was");
    assert_eq!(statuses(&e, id), vec![OpStatus::Ok]);
    // Moving the deformed mesh's item moves both spaces alike: still no
    // change to its points.
    e.scene.item_mut(id).unwrap().transform.translation = DVec3::new(3., 0., 1.);
    e.scene.item_mut(cage).unwrap().transform.translation = DVec3::new(3., 0., 1.);
    assert_eq!(shown(&e, id), inner());
}

#[test]
fn moving_the_cage_moves_the_mesh_exactly() {
    let (mut e, id, cage) = bound();
    let by = DVec3::new(0.7, -0.2, 1.5);
    e.scene.item_mut(cage).unwrap().transform.translation = by;
    moved_by(&shown(&e, id), |p| p + by, 1e-5);
}

#[test]
fn scaling_and_turning_the_cage_carry_the_mesh_exactly() {
    let (mut e, id, cage) = bound();
    e.scene.item_mut(cage).unwrap().transform.scale = DVec3::new(2., 0.5, 1.5);
    moved_by(&shown(&e, id), |p| p * DVec3::new(2., 0.5, 1.5), 1e-5);
    e.scene.item_mut(cage).unwrap().transform.scale = DVec3::ONE;
    e.scene.item_mut(cage).unwrap().transform.rotation.y = std::f64::consts::FRAC_PI_2;
    let turn = DQuat::from_rotation_y(std::f64::consts::FRAC_PI_2);
    moved_by(&shown(&e, id), |p| turn * p, 1e-5);
}

#[test]
fn moving_one_cage_point_bends_the_mesh_smoothly_and_strength_scales_it() {
    let (mut e, id, cage) = bound();
    let mut m = (*e.scene.item(cage).unwrap().mesh).clone();
    let corner = m
        .vertices
        .iter()
        .position(|p| *p == DVec3::splat(0.5))
        .unwrap();
    m.vertices[corner] += DVec3::splat(0.5);
    e.scene.item_mut(cage).unwrap().mesh = m.into();
    let out = shown(&e, id);
    let base = inner();
    let far = base
        .vertices
        .iter()
        .position(|p| *p == DVec3::splat(-0.3))
        .unwrap();
    let near = base
        .vertices
        .iter()
        .position(|p| *p == DVec3::splat(0.3))
        .unwrap();
    let moved = |i: usize| out.vertices[i] - base.vertices[i];
    assert!(
        moved(near).length() > moved(far).length() * 3.,
        "near moves most"
    );
    for i in 0..base.vertices.len() {
        let d = moved(i);
        assert!(
            d.x > 0. && d.y > 0. && d.z > 0.,
            "everything leans the corner's way"
        );
    }
    // Half strength, half the move.
    let op = e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap().ops[0].id;
    let op = mesh_stack_editor::OpRef { item: id, op };
    e.dispatch(Command::MeshOpSet {
        op,
        values: json!({ "strength": 0.5 }).as_object().unwrap().clone(),
    })
    .unwrap();
    let half = shown(&e, id);
    for i in 0..base.vertices.len() {
        let d = half.vertices[i] - base.vertices[i];
        assert!(d.distance(moved(i) * 0.5) < 1e-9);
    }
}

#[test]
fn a_keyed_or_deformed_cage_drives_the_mesh() {
    let (mut e, id, cage) = bound();
    ok(&mut e, "operandi.time.set frame:0");
    ok(&mut e, &format!("operandi.key.set channels:{cage}:pos.X"));
    ok(&mut e, "operandi.time.set frame:10");
    let mut transform = e.scene.item(cage).unwrap().transform.clone();
    transform.translation.x = 2.;
    e.dispatch(Command::ItemTransform {
        item: cage,
        transform,
    })
    .unwrap();
    moved_by(&shown(&e, id), |p| p + DVec3::X * 2., 1e-5);
    ok(&mut e, "operandi.time.set frame:0");
    assert_eq!(shown(&e, id), inner());
    // The cage's own stack counts: an effector stretching it in Y.
    add_effector(&mut e, cage, "deform.transform.item", json!({ "sclY": 2. }));
    moved_by(&shown(&e, id), |p| p * DVec3::new(1., 2., 1.), 1e-5);
}

#[test]
fn a_skinned_low_poly_cage_drives_a_denser_mesh() {
    // A 30-segment box arm as the cage, bound to three joints; a denser,
    // thinner arm inside it deformed by the cage.
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let cage = e.scene.items.last().unwrap().id;
    e.scene.item_mut(cage).unwrap().mesh = primitive::segmented_cube(
        DVec3::new(0.25, 0., 0.),
        DVec3::new(1.5, 0.2, 0.2),
        [30, 2, 2],
    )
    .unwrap()
    .into();
    e.scene.new_mesh().unwrap();
    let arm = e.scene.items.last().unwrap().id;
    e.scene.item_mut(arm).unwrap().mesh = primitive::segmented_cube(
        DVec3::new(0.25, 0., 0.),
        DVec3::new(1.4, 0.1, 0.1),
        [70, 4, 4],
    )
    .unwrap()
    .into();
    ok(&mut e, "operandi.skel.add position:-0.4,0,0 name:Shoulder");
    let shoulder = e.scene.items.last().unwrap().id;
    ok(
        &mut e,
        &format!("operandi.skel.add position:0.25,0,0 parent:{shoulder} name:Elbow"),
    );
    let elbow = e.scene.items.last().unwrap().id;
    ok(
        &mut e,
        &format!("operandi.skel.add position:0.9,0,0 parent:{elbow} name:Wrist"),
    );
    ok(&mut e, "operandi.anim.setup on:true");
    ok(
        &mut e,
        &format!("operandi.skin.bind items:{cage} root:{shoulder}"),
    );
    ok(&mut e, &format!("operandi.cage.add item:{arm} cage:{cage}"));
    ok(&mut e, "operandi.anim.setup on:false");
    let rest = shown(&e, arm);
    for (p, was) in rest
        .vertices
        .iter()
        .zip(&e.scene.item(arm).unwrap().mesh.vertices)
    {
        assert!(
            p.distance(*was) < 1e-9,
            "bound in the setup pose: nothing moves"
        );
    }
    // Fold the elbow 90 degrees about Z: the forearm of the dense mesh
    // comes up with the cage's.
    let parent = e.scene.world_matrix(shoulder).unwrap();
    let (_, pq, _) = parent.to_scale_rotation_translation();
    let t = &mut e.scene.item_mut(elbow).unwrap().transform;
    let q =
        pq.inverse() * DQuat::from_rotation_z(std::f64::consts::FRAC_PI_2) * pq * t.rotation_quat();
    t.rotation = t.angles_for(q);
    let bent = shown(&e, arm);
    let tip = rest
        .vertices
        .iter()
        .enumerate()
        .filter(|(_, p)| p.x > 0.94 && p.y.abs() < 1e-9 && p.z.abs() < 1e-9)
        .map(|(i, _)| i)
        .next()
        .expect("a point at the tip's middle");
    // It goes with the cage's own end: it started 5 cm inside the middle
    // of the cage's end, and stays about that close.
    let cage_rest = e.scene.item(cage).unwrap().mesh.vertices.clone();
    let end = cage_rest
        .iter()
        .position(|p| p.distance(DVec3::new(1., 0., 0.)) < 1e-9)
        .expect("the cage's end has a middle point");
    let cage_now = shown(&e, cage).vertices[end];
    assert!(cage_now.y > 0.6, "the cage's end came up: {cage_now}");
    let tip_now = bent.vertices[tip];
    assert!(
        tip_now.distance(cage_now) < 0.06 && tip_now.y > 0.6,
        "the tip went to {tip_now}, the cage's end to {cage_now}"
    );
    // The upper arm stays put.
    for (p, was) in bent.vertices.iter().zip(&rest.vertices) {
        if was.x < -0.2 {
            assert!(p.distance(*was) < 0.01, "{was} went to {p}");
        }
    }
}

#[test]
fn the_binding_survives_save_and_reopen() {
    let (mut e, id, cage) = bound();
    e.scene.item_mut(cage).unwrap().transform.translation = DVec3::Y;
    let before = shown(&e, id);
    let scene = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(
        scene.item(id).unwrap().mesh_stack,
        e.scene.item(id).unwrap().mesh_stack
    );
    let reopened = Editor {
        scene,
        ..Default::default()
    };
    assert_eq!(shown(&reopened, id), before);
}

#[test]
fn deleting_the_cage_is_safe_and_undoes() {
    let (mut e, id, cage) = bound();
    e.scene.item_mut(cage).unwrap().transform.translation = DVec3::X;
    let followed = shown(&e, id);
    e.scene.select_item(Some(cage));
    e.dispatch(Command::DeleteItems(Default::default()))
        .unwrap();
    assert!(e.scene.item(cage).is_none());
    assert_eq!(shown(&e, id), inner(), "the mesh as it was, no crash");
    assert_eq!(query(&e)["steps"][0]["item"], id);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(shown(&e, id), followed);
}

#[test]
fn a_cage_whose_points_change_asks_for_rebind_and_rebind_rests_there() {
    let (mut e, id, cage) = bound();
    let mut m = (*e.scene.item(cage).unwrap().mesh).clone();
    m.vertices.push(DVec3::ZERO);
    e.scene.item_mut(cage).unwrap().mesh = m.into();
    assert_eq!(shown(&e, id), inner());
    assert!(noted(&e, id, "press Rebind"));
    // A bigger cage, rebound: the mesh stays where it is.
    let big = cube_geometry(DVec3::ZERO, DVec3::splat(2.)).unwrap();
    e.scene.item_mut(cage).unwrap().mesh = big.into();
    ok(&mut e, &format!("operandi.cage.bind item:{id}"));
    assert_eq!(shown(&e, id), inner());
    // Bind is one undo step: undone, the old rest is back, so the big
    // cage reads as the small one scaled up 2 times.
    e.dispatch(Command::Undo).unwrap();
    moved_by(&shown(&e, id), |p| p * 2., 1e-5);
}

#[test]
fn the_commands_add_bind_and_query() {
    let (mut e, id, cage) = scene();
    // Select the cage, then the mesh.
    e.scene.select_item(Some(id));
    e.scene.selection.also = vec![cage].into();
    let steps = e.history.undo.len();
    ok(&mut e, "operandi.cage.add");
    assert_eq!(e.history.undo.len(), steps + 1, "one undo step");
    let q = query(&e);
    let s = &q["steps"][0];
    assert_eq!(s["item"], id);
    assert_eq!(s["cage"], cage);
    assert_eq!(s["bound"], true);
    assert_eq!(s["restPoints"], 8);
    assert_eq!(s["cagePoints"], 8);
    assert!(s.get("problem").is_none(), "{s}");
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.item(id).unwrap().mesh_stack.is_none() || query(&e)["steps"] == json!([]));
    // Refusals.
    assert!(
        err(&mut e, &format!("operandi.cage.add item:{id} cage:{id}")).contains("another mesh")
    );
    ok(&mut e, "item.create camera");
    let camera = e.scene.selection.item.unwrap();
    assert!(
        err(
            &mut e,
            &format!("operandi.cage.add item:{id} cage:{camera}")
        )
        .contains("can't be a cage")
    );
    assert!(err(&mut e, &format!("operandi.cage.bind item:{id}")).contains("no Cage Deformer"));
}

/// Speed on a big mesh: bind (the weights) once, then a frame of a drag
/// of one cage point. Run with
/// `cargo test --release --workspace -- cage_deformer::cage_speed_probe --ignored --nocapture`.
#[test]
#[ignore]
fn cage_speed_probe() {
    let (mut e, id) =
        with_base(primitive::segmented_cube(DVec3::ZERO, DVec3::splat(0.6), [92, 92, 92]).unwrap());
    let points = e.scene.item(id).unwrap().mesh.vertices.len();
    e.scene.new_mesh().unwrap();
    let cage = e.scene.items.last().unwrap().id;
    e.scene.item_mut(cage).unwrap().mesh =
        primitive::segmented_cube(DVec3::ZERO, DVec3::ONE, [4, 4, 4])
            .unwrap()
            .into();
    let cage_points = e.scene.item(cage).unwrap().mesh.vertices.len();
    let t = std::time::Instant::now();
    ok(&mut e, &format!("operandi.cage.add item:{id} cage:{cage}"));
    let bind = t.elapsed();
    let mut frames = Vec::new();
    for k in 1..=10 {
        let mut m = (*e.scene.item(cage).unwrap().mesh).clone();
        m.vertices[0] += DVec3::X * 0.01 * k as f64;
        e.scene.item_mut(cage).unwrap().mesh = m.into();
        let t = std::time::Instant::now();
        shown(&e, id);
        frames.push(t.elapsed());
    }
    println!(
        "cage: {points} points in a {cage_points}-point cage: bind {bind:?}, drag frames {frames:?}"
    );
}
