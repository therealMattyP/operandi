//! Whitewater as elements, core side (plan B3): a Whitewater item is a
//! target for rules, a smoke source's Emit From and an Element Values
//! emitter's Elements From; its values show as weight maps on its points;
//! and a waterfall whose spray turns into mist is built from the nodes
//! alone (a liquid tap over a ledge, Whitewater, a Smoke Domain, a smoke
//! source and two rules, the guide's). With `OPERANDI_WRITE_PHYSICS_SCENES=<folder>`
//! the waterfall is also written to `<folder>/waterfall_mist.opscene`, to
//! open in the app (like physics_test_scenes.rs). Names are Operandi's
//! own provisional ones (PHYS-Q27, PHYS-Q30).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

/// A box mesh item of `size` centred at `at`.
fn add_box(e: &mut Editor, name: &str, at: DVec3, size: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    item.mesh = cube_geometry(DVec3::ZERO, size).unwrap().into();
    item.transform.translation = at;
    item.id
}

/// When the waterfall is simulated to.
const LAST: i64 = 18;

/// The waterfall: a tap pours water sideways over a ledge, the water
/// falls to the floor of its box and makes whitewater. Gives the editor,
/// the liquid and the Whitewater item.
fn waterfall() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    let ledge = add_box(
        &mut e,
        "Ledge",
        dvec3(-0.35, 0.45, 0.),
        dvec3(0.3, 0.9, 0.4),
    );
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{ledge}"),
    );
    let tap = add_box(&mut e, "Tap", dvec3(-0.4, 1.0, 0.), dvec3(0.1, 0.1, 0.2));
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{tap} type:liquid"),
    );
    for what in [
        "domain value:[-0.5,0,-0.2,0.5,1.1,0.2]",
        "resolution value:0.04",
        "velocity value:[1.5,0,0]",
        "keepFull value:on",
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.continuum.set item:{tap} attr:{what}"),
        );
    }
    ok(
        &mut e,
        &format!("operandi.physics.whitewater.add item:{tap}"),
    );
    let w = e.scene.whitewaters().next().unwrap().id;
    for (attr, value) in [
        ("waveCrestRate", "4000"),
        ("trappedAirRate", "4000"),
        ("speedFrom", "0.2"),
        ("speedTo", "1.5"),
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.whitewater.set item:{w} attr:{attr} value:{value}"),
        );
    }
    (e, tap, w)
}

/// Mist for the waterfall: a Smoke Domain around the fall, a cold source
/// that emits from the whitewater by `mist`, and the guide's two rules
/// (whitewater.md): spray thrown up just above the water is mist, mist
/// goes a little later and everything after 1.5 seconds. Gives the
/// Smoke Domain.
fn add_mist(e: &mut Editor, w: u64) -> u64 {
    ok(e, "operandi.physics.smoke.add position:[0,0,0]");
    let domain = e.scene.smoke_domains().next().unwrap().id;
    for set in ["voxelSize value:0.05", "size value:[1,1.1,0.4]"] {
        ok(
            e,
            &format!("operandi.physics.smoke.set item:{domain} attr:{set}"),
        );
    }
    let source = add_box(e, "Mist", dvec3(0.3, 1.0, 0.), DVec3::splat(0.05));
    ok(e, &format!("operandi.physics.smoke.source item:{source}"));
    for set in [
        "temperature value:0".to_string(),
        format!("emitFrom value:{w}"),
        "byValue value:mist".to_string(),
        "radius value:0.03".to_string(),
    ] {
        ok(
            e,
            &format!("operandi.physics.smoke.sourceSet item:{source} attr:{set}"),
        );
    }
    ok(
        e,
        &format!(
            "operandi.physics.rule.add target:{w} when:\"@kind == 0 && @vy > 0 && @depth > -0.1\" set:mist to:1"
        ),
    );
    ok(
        e,
        &format!(
            "operandi.physics.rule.add target:{w} when:\"(@mist > 0.5 && @age > 0.4) || @age > 1.5\" set:remove to:1"
        ),
    );
    domain
}

/// Writes the scene at frame 1 into the folder
/// `OPERANDI_WRITE_PHYSICS_SCENES` names, when it names one.
fn keep(e: &mut Editor, name: &str) {
    let Some(dir) = std::env::var_os("OPERANDI_WRITE_PHYSICS_SCENES") else {
        return;
    };
    go_to(e, 1);
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    std::fs::write(dir.join(format!("{name}.opscene")), bytes).unwrap();
}

fn problems(e: &mut Editor) -> Vec<String> {
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    e.physics_sync();
    e.physics_problems(solver)
}

/// The density in the smoke domain's file at the frame shown.
fn has_smoke(e: &Editor, domain: u64) -> bool {
    let Some(file) = e.scene.smoke_files.get(domain) else {
        return false;
    };
    volume_bricks::file_bounds(file, "density").is_ok()
}

#[test]
fn whitewater_is_a_rule_target_a_smoke_source_and_an_element_source() {
    let (mut e, _, w) = waterfall();
    assert!(physics_rules::can_target(&e.scene, w));
    assert!(e.scene.item(w).unwrap().can_emit_smoke());
    ok(&mut e, "operandi.physics.particles.add position:[0,1,0]");
    let s = e.scene.particle_systems().next().unwrap().id;
    ok(&mut e, &format!("operandi.physics.emitter.add system:{s}"));
    let drops = e.scene.active().unwrap().id;
    for attr in [
        "type value:elements".to_string(),
        format!("eventSystem value:{w}"),
        "byValue value:drip".to_string(),
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.emitter.set item:{drops} attr:{attr}"),
        );
    }
    ok(
        &mut e,
        &format!("operandi.physics.rule.add target:{w} set:drip to:\"@kind == 0\""),
    );
    assert!(problems(&mut e).is_empty(), "{:?}", problems(&mut e));
}

#[test]
fn a_waterfalls_spray_turns_into_mist_built_from_nodes() {
    let (mut e, tap, w) = waterfall();
    let domain = add_mist(&mut e, w);
    assert!(problems(&mut e).is_empty(), "{:?}", problems(&mut e));
    keep(&mut e, "waterfall_mist");
    ok(&mut e, &format!("operandi.physics.simulate frame:{LAST}"));
    go_to(&mut e, LAST);
    // The water went over the ledge's edge and down.
    let water = &e.scene.particle_points.get(tap).expect("simulated").data;
    let past = water.positions.iter().filter(|p| p.x > -0.2 && p.y < 0.8);
    assert!(past.count() > 50, "it falls past the ledge");
    // Its whitewater carries the rules' value as a weight map.
    let data = &e.scene.particle_points.get(w).expect("simulated").data;
    assert!(data.len() > 50, "{} particles", data.len());
    let value = |name: &str| data.values.iter().find(|(n, _)| n == name);
    assert!(value("mist").is_some(), "mist shows as a weight map");
    let (_, kinds) = value("kind").expect("kind");
    assert_eq!(kinds.len(), data.len());
    assert!(kinds.iter().all(|&k| k == 0.0 || k == 1.0 || k == 2.0));
    // The marked spray made smoke in the domain.
    assert!(has_smoke(&e, domain), "the spray turned into mist");
}
