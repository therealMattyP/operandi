//! Whitewater, core side (physics_whitewater.rs): the item in the scene
//! (add, settings, undo, refusals, save and reopen), and with the
//! simulation: spray, foam and bubbles show as points once a splash is
//! simulated, a change to the whitewater leaves the liquid's frames as
//! they are, the cache file holds it, and a whitewater without a liquid
//! says why. Names and defaults are Operandi's own provisional ones
//! (PHYS-Q27).
use glam::{DVec3, dvec3};
#[cfg(feature = "physics")]
use operandi_core::evaluate::Purpose;
use operandi_core::physics_whitewater::Whitewater;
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

#[cfg(feature = "physics")]
fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

/// A 0.4 m cube mesh item centred at `at`.
fn add_block(e: &mut Editor, at: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = "Block".into();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.4))
        .unwrap()
        .into();
    item.transform.translation = at;
    item.id
}

/// A block of liquid 0.8 m above the floor of its box.
fn add_liquid(e: &mut Editor) -> u64 {
    let block = add_block(e, dvec3(0., 1., 0.));
    ok(
        e,
        &format!("operandi.physics.continuum.make item:{block} type:liquid"),
    );
    ok(
        e,
        &format!(
            "operandi.physics.continuum.set item:{block} attr:domain value:[-0.6,0,-0.6,0.6,1.4,0.6]"
        ),
    );
    block
}

fn whitewaters(e: &Editor) -> Vec<u64> {
    e.scene.whitewaters().map(|i| i.id).collect()
}

fn settings(e: &Editor, id: u64) -> Whitewater {
    e.scene.item(id).unwrap().whitewater().unwrap().clone()
}

fn set(e: &mut Editor, id: u64, attr: &str, value: &str) {
    ok(
        e,
        &format!("operandi.physics.whitewater.set item:{id} attr:{attr} value:{value}"),
    );
}

#[test]
fn add_set_and_undo_are_one_step_each() {
    let mut e = Editor::default();
    let block = add_liquid(&mut e);
    ok(
        &mut e,
        &format!("operandi.physics.whitewater.add item:{block}"),
    );
    let w = whitewaters(&e)[0];
    let item = e.scene.item(w).unwrap();
    assert_eq!(item.name, "Block Whitewater");
    assert_eq!(e.scene.selection.item, Some(w), "the new one is selected");
    assert!(item.mesh.vertices.is_empty(), "it has no mesh of its own");
    let first = settings(&e, w);
    assert_eq!(
        first,
        Whitewater {
            source: Some(block),
            ..Whitewater::default()
        }
    );

    set(&mut e, w, "waveCrestRate", "400");
    set(&mut e, w, "seed", "3");
    let now = settings(&e, w);
    assert_eq!((now.wave_crest_rate, now.seed), (400.0, 3));
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(settings(&e, w), first);
    e.dispatch(Command::Undo).unwrap();
    assert!(whitewaters(&e).is_empty());
}

#[test]
fn every_setting_is_set_by_its_name_and_a_range_keeps_its_order() {
    let mut e = Editor::default();
    let block = add_liquid(&mut e);
    let other = add_liquid(&mut e);
    ok(
        &mut e,
        &format!("operandi.physics.whitewater.add item:{block}"),
    );
    let w = whitewaters(&e)[0];
    for (attr, value) in [
        ("enable", "off"),
        ("source", other.to_string().as_str()),
        ("waveCrestRate", "1"),
        ("trappedAirRate", "2"),
        ("waveCrestFrom", "0.25"),
        ("waveCrestTo", "3"),
        ("trappedAirFrom", "5"),
        ("trappedAirTo", "6"),
        ("speedFrom", "0.75"),
        ("speedTo", "8"),
        ("foamLifetimeFrom", "0.5"),
        ("foamLifetimeTo", "9"),
        ("buoyancy", "-1.5"),
        ("bubbleDrag", "10"),
        ("sprayDrag", "0.5"),
        ("maxParticles", "1000"),
        ("seed", "12"),
        ("size", "0.5"),
        ("sizeRandom", "0.25"),
        ("showSpray", "off"),
        ("showBubbles", "off"),
    ] {
        set(&mut e, w, attr, value);
    }
    let all = Whitewater {
        source: Some(other),
        enabled: false,
        wave_crest_rate: 1.0,
        trapped_air_rate: 2.0,
        wave_crest_range: [0.25, 3.0],
        trapped_air_range: [5.0, 6.0],
        speed_range: [0.75, 8.0],
        foam_lifetime: [0.5, 9.0],
        buoyancy: -1.5,
        bubble_drag: 10.0,
        spray_drag: 0.5,
        max_particles: 1000,
        seed: 12,
        size: 0.5,
        size_random: 0.25,
        shown: [false, true, false],
        ..Whitewater::default()
    };
    assert_eq!(settings(&e, w), all);
    // operandi.physics.query lists it under the same names.
    let answer = command_line::run_line(&mut e, "operandi.physics.query")
        .expect("headless")
        .expect("answers")
        .expect("some JSON");
    let q: Value = serde_json::from_str(&answer).unwrap();
    let listed = &q["whitewaters"][0];
    assert_eq!(listed["item"], w);
    assert_eq!(listed["name"], "Block Whitewater");
    assert_eq!(listed["source"], other);
    assert_eq!(listed["enable"], false);
    for (name, value) in [
        ("waveCrestRate", 1.0),
        ("trappedAirRate", 2.0),
        ("waveCrestFrom", 0.25),
        ("waveCrestTo", 3.0),
        ("trappedAirFrom", 5.0),
        ("trappedAirTo", 6.0),
        ("speedFrom", 0.75),
        ("speedTo", 8.0),
        ("foamLifetimeFrom", 0.5),
        ("foamLifetimeTo", 9.0),
        ("buoyancy", -1.5),
        ("bubbleDrag", 10.0),
        ("sprayDrag", 0.5),
        ("maxParticles", 1000.0),
        ("seed", 12.0),
        ("size", 0.5),
        ("sizeRandom", 0.25),
    ] {
        assert_eq!(listed[name].as_f64(), Some(value), "{name}");
    }
    assert_eq!(listed["showSpray"], false);
    assert_eq!(listed["showFoam"], true);
    assert_eq!(listed["showBubbles"], false);
    // A From above its To takes the To with it, and the other way round.
    set(&mut e, w, "speedFrom", "20");
    assert_eq!(settings(&e, w).speed_range, [20.0, 20.0]);
    set(&mut e, w, "speedTo", "2");
    assert_eq!(settings(&e, w).speed_range, [2.0, 2.0]);
    set(&mut e, w, "foamLifetimeTo", "0.25");
    assert_eq!(settings(&e, w).foam_lifetime, [0.25, 0.25]);
}

#[test]
fn what_cannot_be_is_refused_and_changes_nothing() {
    let mut e = Editor::default();
    let block = add_liquid(&mut e);
    let sand = add_block(&mut e, dvec3(3., 0., 0.));
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{sand} type:sand"),
    );
    let plain = add_block(&mut e, dvec3(6., 0., 0.));
    ok(
        &mut e,
        &format!("operandi.physics.whitewater.add item:{block}"),
    );
    let w = whitewaters(&e)[0];
    let before = settings(&e, w);
    for bad in [
        "attr:waveCrestRate value:-1".to_owned(),
        "attr:trappedAirRate value:1e9".to_owned(),
        "attr:speedTo value:-0.5".to_owned(),
        "attr:foamLifetimeFrom value:1e9".to_owned(),
        "attr:buoyancy value:1000".to_owned(),
        "attr:maxParticles value:16000001".to_owned(),
        "attr:seed value:1.5".to_owned(),
        "attr:nonsense value:1".to_owned(),
        format!("attr:source value:{sand}"),
        format!("attr:source value:{plain}"),
        format!("attr:source value:{w}"),
    ] {
        err(
            &mut e,
            &format!("operandi.physics.whitewater.set item:{w} {bad}"),
        );
    }
    assert_eq!(settings(&e, w), before);
    // Only a liquid makes whitewater, and only a Whitewater has its settings.
    for not_liquid in [sand, plain, w] {
        let why = err(
            &mut e,
            &format!("operandi.physics.whitewater.add item:{not_liquid}"),
        );
        assert!(why.contains("Select the liquid"), "{why}");
    }
    let why = err(
        &mut e,
        &format!("operandi.physics.whitewater.set item:{block} attr:seed value:1"),
    );
    assert!(why.contains("Select Whitewater"), "{why}");
    assert_eq!(whitewaters(&e), [w]);
}

#[test]
fn whitewater_saves_and_reopens_as_version_169() {
    let mut e = Editor::default();
    let block = add_liquid(&mut e);
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(
        doc["version"].as_u64().unwrap() < 169,
        "no whitewater, older number"
    );

    ok(
        &mut e,
        &format!("operandi.physics.whitewater.add item:{block}"),
    );
    let w = whitewaters(&e)[0];
    set(&mut e, w, "speedTo", "5");
    let bytes = persistence::encode(&e.scene).unwrap();
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 169);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back.item(w).unwrap().whitewater(), Some(&settings(&e, w)));

    // A file that says 168 but holds a whitewater is refused.
    doc["version"] = 168.into();
    let old = serde_json::to_vec(&doc).unwrap();
    assert!(persistence::decode(&old).unwrap_err().contains("169"));
}

#[test]
fn a_whitewater_that_makes_nothing_says_why() {
    let mut e = Editor::default();
    let block = add_liquid(&mut e);
    ok(
        &mut e,
        &format!("operandi.physics.whitewater.add item:{block}"),
    );
    let w = whitewaters(&e)[0];
    assert_eq!(e.scene.whitewater_problem(w), None);
    assert_eq!(e.scene.whitewater_problem(block), None, "not a whitewater");

    ok(
        &mut e,
        &format!("operandi.physics.continuum.set item:{block} attr:enable value:off"),
    );
    let why = e.scene.whitewater_problem(w).unwrap();
    assert_eq!(why, "Block is switched off");
    // Switched off itself, it has nothing to say.
    set(&mut e, w, "enable", "off");
    assert_eq!(e.scene.whitewater_problem(w), None);
    set(&mut e, w, "enable", "on");

    ok(
        &mut e,
        &format!("operandi.physics.continuum.set item:{block} attr:type value:sand"),
    );
    assert_eq!(
        e.scene.whitewater_problem(w).unwrap(),
        "Block isn't a liquid"
    );

    e.scene
        .item_mut(w)
        .unwrap()
        .whitewater_mut()
        .unwrap()
        .source = Some(u64::MAX);
    let why = e.scene.whitewater_problem(w).unwrap();
    assert_eq!(why, "Pick the liquid it is made from");
}

/// The falling block with a whitewater that makes a lot as soon as the
/// liquid moves, simulated until after it hit the floor.
#[cfg(feature = "physics")]
fn splash() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    let block = add_liquid(&mut e);
    ok(
        &mut e,
        &format!("operandi.physics.whitewater.add item:{block}"),
    );
    let w = whitewaters(&e)[0];
    for (attr, value) in [
        ("waveCrestRate", "4000"),
        ("trappedAirRate", "4000"),
        ("speedFrom", "0.1"),
        ("speedTo", "1"),
        ("trappedAirFrom", "0.5"),
        ("trappedAirTo", "4"),
    ] {
        set(&mut e, w, attr, value);
    }
    (e, block, w)
}

/// When the splash is simulated to.
#[cfg(feature = "physics")]
const LAST: i64 = 16;

#[cfg(feature = "physics")]
fn simulate(e: &mut Editor) {
    ok(e, &format!("operandi.physics.simulate frame:{LAST}"));
}

/// The ids and places of `id`'s shown points.
#[cfg(feature = "physics")]
fn points(e: &Editor, id: u64) -> (Vec<u64>, Vec<DVec3>) {
    let data = &e.scene.particle_points.get(id).expect("simulated").data;
    (data.ids.clone(), data.positions.clone())
}

#[cfg(feature = "physics")]
fn statuses(e: &Editor) -> Vec<physics_runtime::FrameStatus> {
    let bars = e.physics_cache_bars();
    bars.into_iter().next().map_or_else(Vec::new, |b| b.frames)
}

#[cfg(feature = "physics")]
#[test]
fn a_splash_shows_spray_foam_and_bubbles_as_points() {
    let (mut e, block, w) = splash();
    // Not simulated yet: nothing to show.
    go_to(&mut e, LAST);
    let shown = |e: &Editor| {
        e.evaluated(Purpose::Final)
            .item(w)
            .unwrap()
            .mesh
            .vertices
            .len()
    };
    assert_eq!(shown(&e), 0);

    simulate(&mut e);
    go_to(&mut e, LAST);
    let data = e
        .scene
        .particle_points
        .get(w)
        .expect("simulated")
        .data
        .clone();
    assert!(data.len() > 50, "{} particles", data.len());
    assert_eq!(data.prototypes, physics_whitewater::KINDS);
    assert_eq!(data.members.len(), data.len());
    assert!(data.members.iter().all(|&m| m < 3));
    assert_eq!(data.velocities.len(), data.len());
    let mut ids = data.ids.clone();
    ids.dedup();
    assert_eq!(ids.len(), data.len(), "every particle has its own id");
    // All of it is in the liquid's box (f32 in the solver).
    let (lo, hi) = (dvec3(-0.6, 0., -0.6) - 1e-5, dvec3(0.6, 1.4, 0.6) + 1e-5);
    let low = data.positions.iter().fold(DVec3::MAX, |a, p| a.min(*p));
    let high = data.positions.iter().fold(DVec3::MIN, |a, p| a.max(*p));
    assert!(
        low.cmpge(lo).all() && high.cmple(hi).all(),
        "{low} to {high}"
    );
    // The shown scene has them as the item's points; the document's own
    // mesh stays empty, and the liquid still shows its own.
    assert_eq!(shown(&e), data.len());
    assert!(e.scene.item(w).unwrap().mesh.vertices.is_empty());
    assert!(points(&e, block).0.len() > 1000);
    // At the start frame there is none.
    go_to(&mut e, 0);
    assert_eq!(shown(&e), 0);
}

#[cfg(feature = "physics")]
#[test]
fn a_change_to_the_whitewater_leaves_the_liquids_frames() {
    use physics_runtime::FrameStatus;
    let (mut e, block, w) = splash();
    simulate(&mut e);
    go_to(&mut e, LAST);
    let (liquid, white) = (points(&e, block), points(&e, w));
    let last = LAST as usize;
    assert!(
        statuses(&e)[..=last]
            .iter()
            .all(|&f| f == FrameStatus::Valid)
    );

    set(&mut e, w, "seed", "9");
    e.physics_sync_now();
    let after = statuses(&e);
    assert_eq!(after[0], FrameStatus::Valid);
    assert!(after[1..=last].iter().all(|&f| f == FrameStatus::Stale));
    simulate(&mut e);
    go_to(&mut e, LAST);
    assert!(
        statuses(&e)[..=last]
            .iter()
            .all(|&f| f == FrameStatus::Valid)
    );
    assert_eq!(points(&e, block), liquid, "the liquid is as it was");
    let other = points(&e, w);
    assert!(other.0.len() > 50);
    assert_ne!(other, white, "another seed, another whitewater");

    // Switched off, the frames lose theirs at the next Simulate; the
    // liquid stays.
    set(&mut e, w, "enable", "off");
    simulate(&mut e);
    go_to(&mut e, LAST);
    assert!(e.scene.particle_points.get(w).is_none());
    assert_eq!(points(&e, block), liquid);
}

#[cfg(feature = "physics")]
#[test]
fn whitewater_reopens_with_the_scene_s_cache() {
    let (mut e, _, w) = splash();
    simulate(&mut e);
    go_to(&mut e, LAST);
    let white = points(&e, w);
    assert!(white.0.len() > 50);
    let dir = std::env::temp_dir().join(format!("operandi-whitewater-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("splash.opscene");
    persistence::save(&path, &e.scene).unwrap();
    e.physics_save_cache(&path).unwrap();
    let mut opened = Editor {
        scene: persistence::load(&path).unwrap(),
        ..Editor::default()
    };
    opened.physics_load_cache(&path);
    go_to(&mut opened, LAST);
    assert_eq!(points(&opened, w), white);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[cfg(feature = "physics")]
#[test]
fn a_particle_surface_can_wrap_whitewater() {
    let (mut e, _, w) = splash();
    ok(&mut e, &format!("operandi.physics.surface.add item:{w}"));
    let surface = e.scene.particle_surfaces().next().unwrap().id;
    ok(
        &mut e,
        &format!("operandi.physics.surface.set item:{surface} attr:radius value:0.03"),
    );
    simulate(&mut e);
    go_to(&mut e, LAST);
    let faces = e
        .evaluated(Purpose::Final)
        .item(surface)
        .unwrap()
        .mesh
        .faces
        .len();
    assert!(faces > 20, "{faces} polygons");
    // At the start frame there is no whitewater, so no surface either.
    go_to(&mut e, 0);
    let faces = e
        .evaluated(Purpose::Final)
        .item(surface)
        .unwrap()
        .mesh
        .faces
        .len();
    assert_eq!(faces, 0);
}

/// Each point says which kind it is the way a particle says which
/// prototype it shows, so an Instancer puts another mesh on each kind.
#[cfg(feature = "physics")]
#[test]
fn an_instancer_shows_another_mesh_on_each_kind() {
    use operandi_core::replicator::{Variant, VariantPick};
    let (mut e, _, w) = splash();
    let meshes = [3., 4., 5.].map(|x| add_block(&mut e, dvec3(x, 0., 0.)));
    let rep_id = e.scene.add_replicator().unwrap();
    let rep = e.scene.item_mut(rep_id).unwrap();
    let rep = rep.replicator.as_deref_mut().unwrap();
    rep.point_source = w;
    rep.prototype = meshes[0];
    rep.variants = meshes
        .iter()
        .map(|&item| Variant {
            item,
            ..Variant::default()
        })
        .collect();
    rep.pick = VariantPick::PointMap;
    simulate(&mut e);
    go_to(&mut e, LAST);
    let data = e
        .scene
        .particle_points
        .get(w)
        .expect("simulated")
        .data
        .clone();
    let shown = e.evaluated(Purpose::Final);
    let mut kinds = 0;
    for (kind, &mesh) in meshes.iter().enumerate() {
        let copies = (shown.items.iter())
            .filter(|i| i.instance_of == Some(mesh))
            .count();
        let of_kind = (data.members.iter()).filter(|&&m| m == kind as u32).count();
        assert_eq!(copies, of_kind, "kind {kind}");
        kinds += usize::from(of_kind > 0);
    }
    assert!(kinds >= 2, "a splash makes more than one kind");
}

/// A whitewater's size: new particles get Size, more or less by Size
/// Random, as their `scale` value, which sizes the shown points; a rule
/// reads it as 1 where it was never set and can change it.
#[cfg(feature = "physics")]
#[test]
fn whitewater_particles_get_a_size_that_a_rule_can_change() {
    let (mut e, _, w) = splash();
    set(&mut e, w, "size", "2");
    set(&mut e, w, "sizeRandom", "0.5");
    simulate(&mut e);
    go_to(&mut e, LAST);
    let data = e
        .scene
        .particle_points
        .get(w)
        .expect("simulated")
        .data
        .clone();
    assert!(data.sizes.iter().all(|s| (1.0..=3.0).contains(s)));
    assert!(data.sizes.iter().any(|&s| s < 1.8) && data.sizes.iter().any(|&s| s > 2.2));
    let scale = &data
        .values
        .iter()
        .find(|(n, _)| n == "scale")
        .expect("a value")
        .1;
    assert_eq!(scale.len(), data.len());

    // Back to 1: a rule sets the spray's to 0.5; foam and bubbles that
    // were never spray keep theirs.
    set(&mut e, w, "size", "1");
    set(&mut e, w, "sizeRandom", "0");
    ok(
        &mut e,
        &format!("operandi.physics.rule.add target:{w} when:\"@kind == 0\" set:scale to:0.5"),
    );
    simulate(&mut e);
    go_to(&mut e, LAST);
    let data = e
        .scene
        .particle_points
        .get(w)
        .expect("simulated")
        .data
        .clone();
    let pairs: Vec<(u32, f64)> = data
        .members
        .iter()
        .copied()
        .zip(data.sizes.iter().copied())
        .collect();
    assert!(pairs.iter().all(|&(_, s)| s == 0.5 || s == 1.0));
    assert!(pairs.iter().filter(|p| p.0 == 0).all(|p| p.1 == 0.5));
    assert!(pairs.iter().any(|&(m, s)| m != 0 && s == 1.0));
}

/// Show Spray, Show Foam and Show Bubbles leave a kind out of the points
/// without simulating again; the scene saves them.
#[cfg(feature = "physics")]
#[test]
fn a_hidden_kind_is_left_out_of_the_points() {
    let (mut e, _, w) = splash();
    simulate(&mut e);
    go_to(&mut e, LAST);
    let all = e
        .scene
        .particle_points
        .get(w)
        .expect("simulated")
        .data
        .clone();
    let foam = all.members.iter().filter(|&&m| m == 1).count();
    assert!(foam > 0 && foam < all.len(), "{foam} of {}", all.len());
    let before = statuses(&e);
    set(&mut e, w, "showSpray", "off");
    set(&mut e, w, "showBubbles", "off");
    assert_eq!(statuses(&e), before, "nothing is simulated again");
    go_to(&mut e, LAST - 1);
    go_to(&mut e, LAST);
    let shown = e
        .scene
        .particle_points
        .get(w)
        .expect("simulated")
        .data
        .clone();
    assert_eq!(shown.len(), foam);
    assert!(shown.members.iter().all(|&m| m == 1));
    let bytes = persistence::encode(&e.scene).unwrap();
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(w).unwrap().whitewater().unwrap().shown,
        [false, true, false]
    );
}

/// Only Where on a Particle Surface and an Instancer: from one Whitewater
/// item, a surface wraps only the foam (`kind` 1) while an Instancer
/// copies a mesh onto the spray only (`kind` 0).
#[cfg(feature = "physics")]
#[test]
fn only_where_takes_one_kind_for_a_surface_and_another_for_an_instancer() {
    use operandi_core::point_filter::PointFilter;
    let (mut e, _, w) = splash();
    ok(&mut e, &format!("operandi.physics.surface.add item:{w}"));
    let surface = e.scene.particle_surfaces().next().unwrap().id;
    for (attr, value) in [
        ("radius", "0.03"),
        ("onlyValue", "kind"),
        ("onlyFrom", "1"),
        ("onlyTo", "1"),
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.surface.set item:{surface} attr:{attr} value:{value}"),
        );
    }
    let only = e
        .scene
        .item(surface)
        .unwrap()
        .particle_surface()
        .unwrap()
        .only
        .clone();
    assert_eq!(
        only,
        Some(PointFilter {
            value: "kind".into(),
            from: 1.0,
            to: 1.0
        })
    );
    let drop = add_block(&mut e, dvec3(3., 0., 0.));
    let rep_id = e.scene.add_replicator().unwrap();
    let rep = e
        .scene
        .item_mut(rep_id)
        .unwrap()
        .replicator
        .as_deref_mut()
        .unwrap();
    rep.point_source = w;
    rep.prototype = drop;
    rep.only = Some(PointFilter {
        value: "kind".into(),
        from: 0.0,
        to: 0.0,
    });
    simulate(&mut e);
    go_to(&mut e, LAST);
    let data = e
        .scene
        .particle_points
        .get(w)
        .expect("simulated")
        .data
        .clone();
    let spray = data.members.iter().filter(|&&m| m == 0).count();
    let foam = data.members.iter().filter(|&&m| m == 1).count();
    assert!(spray > 0 && foam > 0 && spray + foam < data.len());
    let shown = e.evaluated(Purpose::Final);
    let copies = (shown.items.iter())
        .filter(|i| i.instance_of == Some(drop))
        .count();
    assert_eq!(copies, spray, "copies on the spray only");
    let only_foam = shown.item(surface).unwrap().mesh.faces.len();
    assert!(only_foam > 0);
    // Without the filter the surface wraps every kind, so it is bigger.
    ok(
        &mut e,
        &format!("operandi.physics.surface.set item:{surface} attr:onlyValue value:none"),
    );
    go_to(&mut e, LAST);
    let all = e
        .evaluated(Purpose::Final)
        .item(surface)
        .unwrap()
        .mesh
        .faces
        .len();
    assert!(all > only_foam, "{all} > {only_foam}");
    // A name that no point has keeps nothing at a range above 0.
    ok(
        &mut e,
        &format!("operandi.physics.surface.set item:{surface} attr:onlyValue value:nothere"),
    );
    go_to(&mut e, LAST);
    assert_eq!(
        e.evaluated(Purpose::Final)
            .item(surface)
            .unwrap()
            .mesh
            .faces
            .len(),
        0
    );
    // It saves.
    let bytes = persistence::encode(&e.scene).unwrap();
    let back = persistence::decode(&bytes).unwrap();
    assert!(
        back.item(rep_id)
            .unwrap()
            .replicator
            .as_deref()
            .unwrap()
            .only
            .is_some()
    );
}
