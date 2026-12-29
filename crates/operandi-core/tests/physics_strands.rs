//! Strands, core side: hair grown with Grow Strands, made a cloth with
//! Strands on, its roots attached to a head, simulates; the strand
//! settings undo, save, reopen and query, and stay out of the file at
//! their defaults. Names and defaults are provisional (PHYS-Q15).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::meshop_strand_grow::ROOTS_MAP;
use operandi_core::physics_cloth::weighted_points;
use operandi_core::*;
use serde_json::{Value, json};

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

/// A box head as a static collider, and hair grown on its top, frozen
/// into the hair item's mesh: the item id and its roots.
fn head_and_hair(e: &mut Editor) -> (u64, u64, Vec<u32>) {
    head_and_hair_with(e, json!({}))
}

/// [`head_and_hair`] with Grow Strands' `more` values as well.
fn head_and_hair_with(e: &mut Editor, more: Value) -> (u64, u64, Vec<u32>) {
    e.dispatch(Command::NewMesh).unwrap();
    let head = e.scene.active_mut().unwrap();
    head.name = "Head".into();
    head.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.2))
        .unwrap()
        .into();
    head.transform.translation = dvec3(0., 1.6, 0.);
    let head = head.id;
    ok(e, &format!("operandi.physics.makeCollider item:{head}"));
    e.dispatch(Command::NewMesh).unwrap();
    let hair = e.scene.active_mut().unwrap();
    hair.name = "Hair".into();
    hair.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.2))
        .unwrap()
        .into();
    hair.transform.translation = dvec3(0., 1.6, 0.);
    let hair = hair.id;
    e.scene.select_item(Some(hair));
    e.dispatch(Command::MeshOpCreate("strand.grow".into()))
        .unwrap();
    let op = e.scene.item(hair).unwrap().mesh_stack.as_ref().unwrap().ops[0].id;
    let mut values = json!({ "count": 40, "length": 0.15, "segments": 10, "keepSurface": false });
    for (k, v) in more.as_object().unwrap() {
        values[k] = v.clone();
    }
    e.dispatch(Command::MeshOpSet {
        op: mesh_stack_editor::OpRef { item: hair, op },
        values: values.as_object().unwrap().clone(),
    })
    .unwrap();
    e.dispatch(Command::MeshOpFreezeAll).unwrap();
    let roots = weighted_points(&e.scene.item(hair).unwrap().mesh, ROOTS_MAP);
    assert_eq!(roots.len(), 40, "the frozen mesh keeps the roots");
    (head, hair, roots)
}

#[test]
fn grown_hair_attached_to_a_head_simulates_as_strands() {
    let mut e = Editor::default();
    let (head, hair, roots) = head_and_hair(&mut e);
    ok(&mut e, &format!("operandi.physics.cloth.make item:{hair}"));
    for (attr, value) in [
        ("strands", "true"),
        ("styleHold", "0.2"),
        ("styleTip", "0.3"),
        ("strandVolume", "true"),
        ("massPerLength", "0.0005"),
        ("thickness", "0.002"),
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.cloth.set item:{hair} attr:{attr} value:{value}"),
        );
    }
    let points: Vec<String> = roots.iter().map(u32::to_string).collect();
    ok(
        &mut e,
        &format!(
            "operandi.physics.cloth.attach item:{hair} body:{head} points:[{}]",
            points.join(",")
        ),
    );
    let rest: Vec<DVec3> = {
        let item = e.scene.item(hair).unwrap();
        let world = e.scene.world_matrix(hair).unwrap();
        item.mesh
            .vertices
            .iter()
            .map(|p| world.transform_point3(*p))
            .collect()
    };
    ok(&mut e, "operandi.physics.simulate frame:24");
    go_to(&mut e, 24);
    let world = e.scene.world_matrix(hair).unwrap();
    let shown: Vec<DVec3> = (e
        .evaluated(Purpose::Final)
        .item(hair)
        .unwrap()
        .mesh
        .vertices)
        .iter()
        .map(|p| world.transform_point3(*p))
        .collect();
    assert!(shown.iter().all(|p| p.is_finite()));
    for &r in &roots {
        let off = shown[r as usize].distance(rest[r as usize]);
        assert!(off < 1e-3, "root {r} stays on the head, moved {off}");
    }
    let moved = (shown.iter().zip(&rest))
        .map(|(a, b)| a.distance(*b))
        .fold(0.0, f64::max);
    assert!(moved > 1e-3, "the strands move under gravity: {moved}");
}

#[test]
fn strand_settings_undo_save_and_query() {
    let mut e = Editor::default();
    let (_, hair, _) = head_and_hair(&mut e);
    ok(&mut e, &format!("operandi.physics.cloth.make item:{hair}"));
    let text = String::from_utf8(persistence::encode(&e.scene).unwrap()).unwrap();
    assert!(
        !text.contains("\"strands\""),
        "the defaults stay out of the file"
    );
    ok(
        &mut e,
        &format!("operandi.physics.cloth.set item:{hair} attr:strands value:true"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.cloth.set item:{hair} attr:volumeCell value:0.02"),
    );
    let c = e.scene.item(hair).unwrap().cloth().unwrap().clone();
    assert!(c.strands.enabled && c.strands.volume_cell == 0.02);
    let q: Value = {
        let a = command_line::run_line(&mut e, "operandi.physics.query")
            .unwrap()
            .unwrap()
            .unwrap();
        serde_json::from_str(&a).unwrap()
    };
    assert_eq!(q["cloths"][0]["strands"]["volumeCell"], 0.02, "{q}");
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back.item(hair).unwrap().cloth(), Some(&c));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(
        e.scene
            .item(hair)
            .unwrap()
            .cloth()
            .unwrap()
            .strands
            .volume_cell,
        0.01
    );
    e.dispatch(Command::Undo).unwrap();
    assert!(!e.scene.item(hair).unwrap().cloth().unwrap().strands.enabled);
    let refused = command_line::run_line(
        &mut e,
        &format!("operandi.physics.cloth.set item:{hair} attr:styleHold value:2"),
    )
    .unwrap();
    assert!(refused.unwrap_err().contains("between"));
}

/// Each root's place and its strand's tip in world space at the current
/// frame, as the view shows them.
fn shown_points(e: &Editor, hair: u64) -> Vec<DVec3> {
    let world = e.scene.world_matrix(hair).unwrap();
    let shown = e.evaluated(Purpose::Final);
    (shown.item(hair).unwrap().mesh.vertices.iter())
        .map(|p| world.transform_point3(*p))
        .collect()
}

#[test]
fn hair_rides_on_a_turning_head_with_guides() {
    let mut e = Editor::default();
    let more = json!({ "pinRoots": true, "guideEvery": 4 });
    let (head, hair, roots) = head_and_hair_with(&mut e, more);
    ok(&mut e, &format!("operandi.physics.cloth.make item:{hair}"));
    for (attr, value) in [
        ("strands", "true"),
        ("rideOn", &head.to_string()),
        ("massPerLength", "0.0005"),
        ("collide", "false"),
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.cloth.set item:{hair} attr:{attr} value:{value}"),
        );
    }
    // The head turns a quarter about Z over the first second.
    ok(&mut e, "operandi.anim.setup on:false");
    ok(&mut e, "operandi.time.set frame:1");
    ok(&mut e, &format!("operandi.key.set channels:{head}:rot.Z"));
    ok(&mut e, "operandi.time.set frame:25");
    let mut transform = e.scene.item(head).unwrap().transform.clone();
    transform.rotation.z = 90f64.to_radians();
    e.dispatch(Command::ItemTransform {
        item: head,
        transform,
    })
    .unwrap();
    ok(&mut e, &format!("operandi.key.set channels:{head}:rot.Z"));
    go_to(&mut e, 1);
    let rest = shown_points(&e, hair);
    ok(&mut e, "operandi.physics.simulate frame:25");
    go_to(&mut e, 25);
    let now = shown_points(&e, hair);
    let turn = glam::DQuat::from_rotation_z(90f64.to_radians());
    let centre = dvec3(0., 1.6, 0.);
    for &r in &roots {
        let want = turn * (rest[r as usize] - centre) + centre;
        let off = now[r as usize].distance(want);
        assert!(off < 1e-3, "root {r} turned with the head, off by {off}");
    }
}

#[test]
fn simulated_strands_show_as_tubes_with_tube_sides() {
    let mut e = Editor::default();
    let (_, hair, _) = head_and_hair_with(&mut e, json!({ "width": 0.002 }));
    ok(&mut e, &format!("operandi.physics.cloth.make item:{hair}"));
    ok(
        &mut e,
        &format!("operandi.physics.cloth.set item:{hair} attr:strands value:true"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.cloth.set item:{hair} attr:tubeSides value:3"),
    );
    ok(&mut e, "operandi.physics.simulate frame:6");
    go_to(&mut e, 6);
    let lines = e.scene.item(hair).unwrap().mesh.vertices.len();
    let shown = e.evaluated(Purpose::Final).item(hair).unwrap().mesh.clone();
    assert_eq!(shown.vertices.len(), lines * 3, "a ring of three per point");
    assert!((0..shown.faces.len()).all(|f| !shown.is_polyline(f)));
    assert!(shown.vertices.iter().all(|p| p.is_finite()));
    // The document keeps its lines; undo takes the tubes away.
    assert_eq!(e.scene.item(hair).unwrap().mesh.vertices.len(), lines);
    e.dispatch(Command::Undo).unwrap();
    let shown = e.evaluated(Purpose::Final).item(hair).unwrap().mesh.clone();
    assert_eq!(shown.vertices.len(), lines, "lines again after undo");
    let refused = command_line::run_line(
        &mut e,
        &format!("operandi.physics.cloth.set item:{hair} attr:tubeSides value:99"),
    );
    assert!(
        matches!(refused, Some(Err(_))),
        "too many sides are refused"
    );
}
