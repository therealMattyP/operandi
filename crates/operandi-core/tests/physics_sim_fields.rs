//! Simulation values on a cloth, rules on a cloth and a smoke source's
//! Emit by Value, core side: the commands and their undo, burnt cloth
//! polygons gone from the shown mesh and from Freeze Simulation, and
//! save and reopen as version 164. Names are Operandi's own provisional
//! ones (PHYS-Q31).
#![cfg(feature = "physics")]
use glam::dvec3;
use operandi_core::evaluate::Purpose;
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

const N: u32 = 9;

/// A 1 m curtain of `N` × `N` points at y = 2 made cloth, its top row
/// pinned. Gives the cloth item and the solver.
fn curtain() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let mut vertices = Vec::new();
    for j in 0..N {
        for i in 0..N {
            let u = i as f64 / (N - 1) as f64 - 0.5;
            let v = j as f64 / (N - 1) as f64 - 0.5;
            vertices.push(dvec3(u, -v, 0.));
        }
    }
    let mut faces = Vec::new();
    for j in 0..N - 1 {
        for i in 0..N - 1 {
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
    let item = e.scene.active_mut().unwrap();
    item.name = "Flag".into();
    item.mesh = Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
    .into();
    item.transform.translation = dvec3(0., 2., 0.);
    let flag = item.id;
    ok(&mut e, &format!("operandi.physics.cloth.make item:{flag}"));
    // Pushing bodies would ask for version 195; these tests are about 164.
    ok(
        &mut e,
        &format!("operandi.physics.cloth.set item:{flag} attr:pushBodies value:off"),
    );
    let top: Vec<String> = (0..N).map(|i| i.to_string()).collect();
    ok(
        &mut e,
        &format!(
            "operandi.physics.cloth.pin item:{flag} points:[{}]",
            top.join(",")
        ),
    );
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    (e, flag, solver)
}

fn go_to(e: &mut Editor, frame: i64) {
    ok(e, &format!("operandi.physics.simulate frame:{frame}"));
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

fn shown_faces(e: &Editor, id: u64) -> usize {
    e.evaluated(Purpose::Final)
        .item(id)
        .unwrap()
        .mesh
        .faces
        .len()
}

fn version(e: &Editor) -> (u64, Value, Vec<u8>) {
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    (doc["version"].as_u64().unwrap(), doc, bytes)
}

/// Burning the lower rows (a rule on the cloth sets remove) takes their
/// polygons out of the shown mesh from the frame they burn, and Freeze
/// Simulation keeps them out.
#[test]
fn burnt_cloth_polygons_go_from_the_shown_mesh_and_from_a_freeze() {
    let (mut e, flag, _) = curtain();
    let all = shown_faces(&e, flag);
    assert_eq!(all, 64);
    let first_burnt = 5 * N;
    ok(
        &mut e,
        &format!(
            "operandi.physics.rule.add target:{flag} when:\"frame >= 3 && @id >= {first_burnt}\" set:remove to:1"
        ),
    );
    go_to(&mut e, 2);
    assert_eq!(shown_faces(&e, flag), 64, "nothing burnt yet");
    go_to(&mut e, 5);
    // Every polygon on rows 5 to 8 is gone: 4 of the 8 rows of polygons.
    assert_eq!(shown_faces(&e, flag), 32);
    ok(
        &mut e,
        &format!("operandi.physics.cloth.freeze item:{flag}"),
    );
    let frozen = e.scene.item(flag).unwrap();
    assert_eq!(frozen.mesh.faces.len(), 32);
    assert!(frozen.cloth().is_none());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.item(flag).unwrap().mesh.faces.len(), 64, "undo");
}

/// A soft curtain that tears under its own weight (`breakStretch`) loses
/// the polygons on its torn springs from the shown mesh, and Freeze
/// Simulation keeps them out (PHYS-Q38).
#[test]
fn torn_cloth_polygons_go_from_the_shown_mesh_and_from_a_freeze() {
    let (mut e, flag, _) = curtain();
    for (name, value) in [("stiffness", 0.02), ("breakStretch", 0.1)] {
        ok(
            &mut e,
            &format!("operandi.physics.cloth.set item:{flag} attr:value name:{name} value:{value}"),
        );
    }
    go_to(&mut e, 40);
    let left = shown_faces(&e, flag);
    assert!(left > 0 && left < 64, "some polygons tore away: {left}");
    ok(
        &mut e,
        &format!("operandi.physics.cloth.freeze item:{flag}"),
    );
    assert_eq!(e.scene.item(flag).unwrap().mesh.faces.len(), left);
}

#[test]
fn cloth_values_and_emit_by_value_are_one_undo_step_each() {
    let (mut e, flag, _) = curtain();
    ok(
        &mut e,
        &format!("operandi.physics.cloth.set item:{flag} attr:value name:fire value:0.5"),
    );
    let values = |e: &Editor| e.scene.item(flag).unwrap().cloth().unwrap().values.clone();
    assert_eq!(values(&e).get("fire"), Some(&0.5));
    assert!(
        err(
            &mut e,
            &format!("operandi.physics.cloth.set item:{flag} attr:value name:stuck value:1")
        )
        .contains("letters, digits")
    );
    e.dispatch(Command::Undo).unwrap();
    assert!(values(&e).is_empty());

    e.dispatch(Command::NewMesh).unwrap();
    let burner = e.scene.active().unwrap().id;
    ok(&mut e, "operandi.physics.smoke.add position:[0,0,0]");
    ok(
        &mut e,
        &format!("operandi.physics.smoke.source item:{burner}"),
    );
    let set = |attr: &str| format!("operandi.physics.smoke.sourceSet item:{burner} attr:{attr}");
    ok(&mut e, &set(&format!("emitFrom value:{flag}")));
    ok(&mut e, &set("byValue value:fire"));
    let by = |e: &Editor| {
        e.scene
            .item(burner)
            .unwrap()
            .smoke_source()
            .unwrap()
            .by_value
            .clone()
    };
    assert_eq!(by(&e).as_deref(), Some("fire"));
    assert!(err(&mut e, &set("byValue value:\"a b\"")).contains("letters, digits"));
    ok(&mut e, &set("byValue value:none"));
    assert_eq!(by(&e), None);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(by(&e).as_deref(), Some("fire"));
}

#[test]
fn cloth_values_save_as_version_164_and_older_files_refuse_them() {
    let (mut e, flag, _) = curtain();
    assert!(version(&e).0 < 164);
    ok(
        &mut e,
        &format!("operandi.physics.cloth.set item:{flag} attr:value name:burn value:0"),
    );
    let (v, mut doc, bytes) = version(&e);
    assert_eq!(v, 164);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(flag).unwrap().cloth().unwrap().values,
        e.scene.item(flag).unwrap().cloth().unwrap().values
    );
    doc["version"] = 163.into();
    let older = serde_json::to_vec(&doc).unwrap();
    assert!(persistence::decode(&older).unwrap_err().contains("164"));
}

/// A rule may target a cloth, and a rule on a cloth alone asks for 164.
#[test]
fn a_rule_on_a_cloth_saves_as_version_164() {
    let (mut e, flag, solver) = curtain();
    ok(
        &mut e,
        &format!("operandi.physics.rule.add target:{flag} set:burn to:\"around(@burn, 0.2)\""),
    );
    let rules = &e
        .scene
        .item(solver)
        .unwrap()
        .dynamics_solver()
        .unwrap()
        .rules;
    assert_eq!(rules[0].target, Some(flag));
    assert_eq!(version(&e).0, 164);
}
