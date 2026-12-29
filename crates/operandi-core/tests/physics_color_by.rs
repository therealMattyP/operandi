//! Color By (PHYS-Q74): Particles and Material Bodies show their points
//! in colours by a value. The settings, what the commands refuse, one
//! undo step each, the colours the shown points get, and save and reopen
//! as the `color_by_value` scene feature.
#![cfg(feature = "physics")]
use glam::DVec3;
use operandi_core::physics_point_values::ColorByValue;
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

fn particles() -> (Editor, u64) {
    let mut e = Editor::default();
    ok(&mut e, "operandi.physics.particles.add position:[0,1,0]");
    let s = e.scene.particle_systems().next().unwrap().id;
    (e, s)
}

fn color_by(e: &Editor, s: u64) -> ColorByValue {
    e.scene
        .item(s)
        .unwrap()
        .particles()
        .unwrap()
        .color_by
        .as_ref()
        .clone()
}

#[test]
fn color_by_is_set_refused_out_of_range_and_one_undo_step_each() {
    let (mut e, s) = particles();
    let set = |attr: &str| format!("operandi.physics.particles.set item:{s} attr:{attr}");
    ok(&mut e, &set("colorBy value:heat"));
    ok(&mut e, &set("colorLow value:[0,0,1]"));
    ok(&mut e, &set("colorHigh value:[1,0.5,0]"));
    ok(&mut e, &set("colorFrom value:20"));
    ok(&mut e, &set("colorTo value:300"));
    let c = color_by(&e, s);
    assert_eq!(c.value, "heat");
    assert_eq!(
        (c.low, c.high, c.from, c.to),
        ([0., 0., 1.], [1., 0.5, 0.], 20., 300.)
    );
    assert!(err(&mut e, &set("colorLow value:[2,0,0]")).contains("0 to 1"));
    assert!(err(&mut e, &set("colorBy value:\"two words\"")).contains("letters"));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(color_by(&e, s).to, 1.0, "To is one undo step");
    ok(&mut e, &set("colorBy value:none"));
    assert!(!color_by(&e, s).is_on());
    let q: Value = serde_json::from_str(
        &command_line::run_line(&mut e, "operandi.physics.query")
            .unwrap()
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(q["particles"][0]["colorBy"]["from"], 20.0);
}

#[test]
fn a_material_body_takes_color_by_too() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.4))
        .unwrap()
        .into();
    let id = item.id;
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{id} type:liquid"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.continuum.set item:{id} attr:colorBy value:density"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.continuum.set item:{id} attr:colorFrom value:600"),
    );
    let c = &e.scene.item(id).unwrap().continuum().unwrap().color_by;
    assert_eq!((c.value.as_str(), c.from), ("density", 600.0));
}

#[test]
fn points_take_colours_by_their_value() {
    let c = ColorByValue {
        value: "heat".into(),
        low: [0.0, 0.0, 1.0],
        high: [1.0, 0.0, 0.0],
        from: 0.0,
        to: 10.0,
    };
    let data = physics_particles::PointData {
        positions: vec![DVec3::ZERO; 3],
        values: vec![("heat".into(), vec![-5.0, 5.0, 50.0])],
        ..Default::default()
    };
    let colors = c.colors(&data).expect("the points carry heat");
    assert_eq!(colors[0], [0, 0, 255], "below From: Low Color");
    assert_eq!(colors[2], [255, 0, 0], "above To: High Color");
    // Halfway in linear light, shown in sRGB bytes.
    assert_eq!(colors[1], [188, 0, 188]);
    let other = ColorByValue {
        value: "fuel".into(),
        ..c.clone()
    };
    assert!(
        other.colors(&data).is_none(),
        "a value the points don't carry"
    );
    assert!(ColorByValue::default().colors(&data).is_none(), "off");
}

#[test]
fn color_by_saves_as_its_feature_and_older_files_refuse_it() {
    let version = scene_features::version_of("color_by_value").expect("a feature");
    let (mut e, s) = particles();
    let plain: Value = serde_json::from_slice(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert!(
        plain["version"].as_u64().unwrap() < u64::from(version),
        "unused, not needed"
    );
    ok(
        &mut e,
        &format!("operandi.physics.particles.set item:{s} attr:colorBy value:heat"),
    );
    let bytes = persistence::encode(&e.scene).unwrap();
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], version);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        *back.item(s).unwrap().particles().unwrap().color_by,
        color_by(&e, s)
    );
    doc["version"] = (version - 1).into();
    let older = serde_json::to_vec(&doc).unwrap();
    assert!(
        persistence::decode(&older)
            .unwrap_err()
            .contains(&version.to_string())
    );
}

#[test]
fn a_liquid_shows_its_particles_values() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.2))
        .unwrap()
        .into();
    item.transform.translation = DVec3::new(0.0, 0.3, 0.0);
    let id = item.id;
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{id} type:liquid"),
    );
    for set in [
        "resolution value:0.05",
        "domain value:[-0.3,0,-0.3,0.3,0.6,0.3]",
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.continuum.set item:{id} attr:{set}"),
        );
    }
    ok(
        &mut e,
        &format!("operandi.physics.rule.add target:{id} set:dye to:\"if(@x < 0, 0, 1)\""),
    );
    ok(&mut e, "operandi.physics.simulate frame:4");
    let points = e.physics_points_at(4).expect("simulated");
    let data = &points.get(id).expect("the liquid shows").data;
    let (_, dye) = (data.values.iter())
        .find(|(name, _)| name == "dye")
        .expect("the shown points carry the rule's value");
    assert_eq!(dye.len(), data.positions.len());
    for (p, &v) in data.positions.iter().zip(dye) {
        if p.x.abs() > 0.04 {
            assert_eq!(v, if p.x < 0.0 { 0.0 } else { 1.0 }, "at {p}");
        }
    }
}

#[test]
fn a_whitewater_takes_color_by_too() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.4))
        .unwrap()
        .into();
    let liquid = item.id;
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{liquid} type:liquid"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.whitewater.add item:{liquid}"),
    );
    let white = e.scene.whitewaters().next().expect("added").id;
    for set in ["colorBy value:age", "colorTo value:2"] {
        ok(
            &mut e,
            &format!("operandi.physics.whitewater.set item:{white} attr:{set}"),
        );
    }
    let c = &e.scene.item(white).unwrap().whitewater().unwrap().color_by;
    assert_eq!((c.value.as_str(), c.to), ("age", 2.0));
}
