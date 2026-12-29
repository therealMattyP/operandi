//! Simulated points shown by their values (physics_point_values.rs):
//! `scale` sizes a Replicator's copies, `member` picks their mesh, every
//! value shows as a weight map on the points, and none of it changes the
//! simulation. Names are Operandi's own provisional ones (PHYS-Q46).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn add_box(e: &mut Editor, name: &str, size: f64) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(size))
        .unwrap()
        .into();
    item.id
}

fn select(e: &mut Editor, items: &[u64]) {
    e.scene.select_item(None);
    for &id in items {
        e.scene.toggle_item(id);
    }
}

/// Particles made on frames 1 to 3 at (0, 5, 0) that live to the end,
/// with `values` on their emitter and a Replicator showing `meshes` on
/// them (none: no Replicator). Gives the editor, the Particles item and
/// the meshes.
fn particles(values: &[(&str, f64)], meshes: usize) -> (Editor, u64, Vec<u64>) {
    let mut e = Editor::default();
    let protos: Vec<u64> = (0..meshes)
        .map(|n| add_box(&mut e, &format!("Mesh{n}"), 0.1))
        .collect();
    select(&mut e, &[]);
    ok(&mut e, "operandi.physics.particles.add position:[0,5,0]");
    let s = e.scene.particle_systems().next().unwrap().id;
    let m = e.scene.particle_emitters().next().unwrap().id;
    for set in ["lifetime value:0", "end value:3"] {
        ok(
            &mut e,
            &format!("operandi.physics.emitter.set item:{m} attr:{set}"),
        );
    }
    for (name, v) in values {
        ok(
            &mut e,
            &format!("operandi.physics.emitter.set item:{m} attr:value name:{name} value:{v}"),
        );
    }
    if meshes > 0 {
        let mut picked = vec![s];
        picked.extend(&protos);
        select(&mut e, &picked);
        ok(&mut e, "operandi.physics.particles.replicate");
    }
    (e, s, protos)
}

fn at_frame(e: &mut Editor, frame: i64) -> Scene {
    ok(e, &format!("operandi.physics.simulate frame:{frame}"));
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
    e.evaluated(Purpose::Final).into_owned()
}

/// The shown copies of `protos`: which mesh, and its scale.
fn copies(shown: &Scene, protos: &[u64]) -> Vec<(u64, DVec3)> {
    (shown.items.iter())
        .filter_map(|i| Some((i.instance_of?, i.transform.scale)))
        .filter(|(src, _)| protos.contains(src))
        .collect()
}

/// A `scale` value of 0.5 shows every copy at half the size it has
/// without one; the particles fly exactly as before.
#[test]
fn a_scale_value_sizes_the_copies_and_leaves_the_flight_alone() {
    let (mut plain, s, protos) = particles(&[], 1);
    let before = at_frame(&mut plain, 10);
    let (mut halved, s2, protos2) = particles(&[("scale", 0.5)], 1);
    let after = at_frame(&mut halved, 10);
    let big = copies(&before, &protos);
    let small = copies(&after, &protos2);
    assert!(big.len() > 5, "{}", big.len());
    assert_eq!(big.len(), small.len());
    for ((_, a), (_, b)) in big.iter().zip(&small) {
        assert!((*b - *a * 0.5).abs().max_element() < 1e-9, "{a} vs {b}");
    }
    let flown = |scene: &Scene, id: u64| scene.item(id).unwrap().mesh.vertices.clone();
    assert_eq!(
        flown(&before, s),
        flown(&after, s2),
        "only the look changes"
    );
    let (mut gone, _, protos3) = particles(&[("scale", 0.0)], 1);
    let none = at_frame(&mut gone, 10);
    let left = copies(&none, &protos3);
    assert!(
        left.iter().all(|(_, s)| *s == DVec3::ZERO),
        "a scale of 0 shows nothing: {left:?}"
    );
}

/// A rule that shrinks `scale` with age shows older particles smaller:
/// sparks that dwindle as they cool.
#[test]
fn a_rule_on_scale_shrinks_older_particles() {
    let (mut e, s, protos) = particles(&[("scale", 1.0)], 1);
    ok(
        &mut e,
        &format!("operandi.physics.rule.add target:{s} set:scale to:\"max(0.1, 1 - @age)\""),
    );
    let shown = at_frame(&mut e, 12);
    let sizes: Vec<f64> = copies(&shown, &protos).iter().map(|c| c.1.x).collect();
    let (least, most) = sizes
        .iter()
        .fold((f64::INFINITY, 0f64), |(lo, hi), &v| (lo.min(v), hi.max(v)));
    assert!(most < 1.0, "every particle has aged: {most}");
    assert!(
        least < most - 0.05,
        "born on different frames: {least} {most}"
    );
}

/// `member` picks which mesh a copy shows, held to the meshes there are.
#[test]
fn a_member_value_picks_the_mesh() {
    let (mut e, _, protos) = particles(&[("member", 1.0)], 2);
    let shown = at_frame(&mut e, 8);
    let made = copies(&shown, &protos);
    assert!(!made.is_empty());
    assert!(made.iter().all(|c| c.0 == protos[1]), "all the second mesh");
    let (mut e, _, protos) = particles(&[("member", 9.0)], 2);
    let shown = at_frame(&mut e, 8);
    assert!(
        copies(&shown, &protos).iter().all(|c| c.0 == protos[1]),
        "held to the last"
    );
}

/// Every value shows as a weight map of its name on the Particles item's
/// points, following the rules that change it; without values or a
/// Replicator the points carry no maps.
#[test]
fn values_show_as_maps_on_the_points() {
    let (mut e, s, _) = particles(&[("temp", 300.0)], 0);
    ok(
        &mut e,
        &format!("operandi.physics.rule.add target:{s} set:temp to:\"@temp + 10\""),
    );
    let shown = at_frame(&mut e, 6);
    let mesh = &shown.item(s).unwrap().mesh;
    let temp = mesh.attributes.typed_maps.get("temp").expect("a temp map");
    assert_eq!(temp.points.len(), mesh.vertices.len());
    assert!(temp.points.values().all(|v| v[0] > 300.0), "the rule ran");
    let (mut e, s, _) = particles(&[], 0);
    let shown = at_frame(&mut e, 6);
    assert!(shown.item(s).unwrap().mesh.attributes.typed_maps.is_empty());
}

/// Material points carry their values too: a sand body's `scale` sizes
/// the points it shows.
#[test]
fn material_points_show_their_values() {
    let mut e = Editor::default();
    let id = add_box(&mut e, "Sand", 0.4);
    e.scene.active_mut().unwrap().transform.translation = dvec3(0., 1., 0.);
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{id} type:sand"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.continuum.set item:{id} attr:value name:scale value:0.25"),
    );
    let shown = at_frame(&mut e, 4);
    let data = shown
        .particle_points
        .get(id)
        .expect("shown points")
        .data
        .clone();
    assert!(!data.is_empty());
    assert!(data.sizes.iter().all(|&s| (s - 0.25).abs() < 1e-6));
    assert_eq!(data.values[0].0, "scale");
}
