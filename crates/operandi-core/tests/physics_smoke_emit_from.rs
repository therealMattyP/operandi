//! A smoke source's Emit From and Inherit Motion, core side: the settings
//! and what they refuse, smoke that rides a falling rigid body, a source
//! whose item isn't simulated, and save and reopen as version 161. Names
//! and defaults are Operandi's own provisional ones (PHYS-Q28).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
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

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

fn add_box(e: &mut Editor, name: &str, at: DVec3, size: f64) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(size))
        .unwrap()
        .into();
    item.transform.translation = at;
    item.id
}

fn source_of(e: &Editor, id: u64) -> physics_smoke::SmokeSource {
    e.scene.item(id).unwrap().smoke_source().unwrap().clone()
}

/// A dynamic box at y = 1.2, a small cold smoke source 0.3 m beside it
/// and a 1 × 1.5 × 1 m domain on the ground with 0.1 m voxels.
struct Scene {
    e: Editor,
    domain: u64,
    body: u64,
    source: u64,
}

fn scene() -> Scene {
    let mut e = Editor::default();
    ok(&mut e, "operandi.physics.smoke.add position:[0,0,0]");
    let domain = e.scene.smoke_domains().next().unwrap().id;
    for set in ["voxelSize value:0.1", "size value:[1,1.5,1]"] {
        ok(
            &mut e,
            &format!("operandi.physics.smoke.set item:{domain} attr:{set}"),
        );
    }
    let body = add_box(&mut e, "Faller", dvec3(0., 1.2, 0.), 0.2);
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{body}"));
    let source = add_box(&mut e, "Burner", dvec3(0.3, 1.2, 0.), 0.1);
    ok(
        &mut e,
        &format!("operandi.physics.smoke.source item:{source}"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.smoke.sourceSet item:{source} attr:temperature value:0"),
    );
    Scene {
        e,
        domain,
        body,
        source,
    }
}

/// The bottom of the smoke at frame 8, m.
fn lowest_smoke(s: &mut Scene) -> f64 {
    ok(&mut s.e, "operandi.physics.simulate frame:8");
    go_to(&mut s.e, 8);
    let file =
        s.e.scene
            .smoke_files
            .get(s.domain)
            .expect("frame 8")
            .clone();
    let [lo, _] = volume_bricks::file_bounds(&file, "density").unwrap();
    lo.y
}

#[test]
fn emit_from_and_inherit_are_one_undo_step_each_and_refuse_what_cannot_be() {
    let Scene {
        mut e,
        body,
        source,
        ..
    } = scene();
    let set = |what: &str| format!("operandi.physics.smoke.sourceSet item:{source} attr:{what}");
    ok(&mut e, &set(&format!("emitFrom value:{body}")));
    assert_eq!(source_of(&e, source).emit_from, Some(body));
    ok(&mut e, &set("inherit value:0.5"));
    assert_eq!(source_of(&e, source).inherit, 0.5);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(source_of(&e, source).inherit, 0.0);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(source_of(&e, source).emit_from, None);

    let before = source_of(&e, source);
    assert!(err(&mut e, &set(&format!("emitFrom value:{source}"))).contains("itself"));
    // The domain is no simulated item.
    let domain = e.scene.smoke_domains().next().unwrap().id;
    assert!(err(&mut e, &set(&format!("emitFrom value:{domain}"))).contains("Emit From takes"));
    assert!(err(&mut e, &set("emitFrom value:987654")).contains("Emit From takes"));
    assert!(err(&mut e, &set("inherit value:1.5")).contains("Inherit Motion"));
    assert_eq!(source_of(&e, source), before);

    ok(&mut e, &set(&format!("emitFrom value:{body}")));
    ok(&mut e, &set("inherit value:0.25"));
    let answer = command_line::run_line(&mut e, "operandi.physics.query")
        .expect("headless")
        .expect("answers")
        .expect("json");
    let doc: Value = serde_json::from_str(&answer).unwrap();
    let listed = &doc["smokeSources"][0];
    assert_eq!(listed["emitFrom"], body, "{listed}");
    assert_eq!(listed["inherit"], 0.25, "{listed}");
    ok(&mut e, &set("emitFrom value:none"));
    assert_eq!(source_of(&e, source).emit_from, None);
}

#[test]
fn smoke_rides_a_falling_body() {
    let mut standing = scene();
    let still = lowest_smoke(&mut standing);
    let mut riding = scene();
    ok(
        &mut riding.e,
        &format!(
            "operandi.physics.smoke.sourceSet item:{} attr:emitFrom value:{}",
            riding.source, riding.body
        ),
    );
    let fell = lowest_smoke(&mut riding);
    // In 8 frames the body falls about 0.4 m.
    // Standing, cold smoke sinks a little below the source (0.8 m here).
    assert!(fell < still - 0.2, "{still} -> {fell}");
}

#[test]
fn a_source_whose_item_is_not_simulated_is_reported() {
    let Scene {
        mut e,
        body,
        source,
        ..
    } = scene();
    ok(
        &mut e,
        &format!("operandi.physics.smoke.sourceSet item:{source} attr:emitFrom value:{body}"),
    );
    ok(&mut e, &format!("operandi.physics.remove item:{body}"));
    e.physics_sync();
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    let problems = e.physics_problems(solver);
    assert!(
        problems
            .iter()
            .any(|p| p.contains("Burner") && p.contains("Faller isn't simulated")),
        "{problems:?}"
    );
}

#[test]
fn emit_from_saves_as_version_161_and_older_files_refuse_it() {
    let Scene {
        mut e,
        body,
        source,
        ..
    } = scene();
    let version = |e: &Editor| {
        let bytes = persistence::encode(&e.scene).unwrap();
        let doc: Value = serde_json::from_slice(&bytes).unwrap();
        (doc["version"].as_u64().unwrap(), doc, bytes)
    };
    assert!(version(&e).0 < 161);
    ok(
        &mut e,
        &format!("operandi.physics.smoke.sourceSet item:{source} attr:emitFrom value:{body}"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.smoke.sourceSet item:{source} attr:inherit value:0.5"),
    );
    let (v, mut doc, bytes) = version(&e);
    assert_eq!(v, 161);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(source).unwrap().smoke_source(),
        Some(&source_of(&e, source))
    );
    doc["version"] = 160.into();
    let older = serde_json::to_vec(&doc).unwrap();
    assert!(persistence::decode(&older).unwrap_err().contains("161"));
    // Inherit alone needs it too.
    ok(
        &mut e,
        &format!("operandi.physics.smoke.sourceSet item:{source} attr:emitFrom value:none"),
    );
    assert_eq!(version(&e).0, 161);
}
