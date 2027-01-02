//! The Spiral's promises from Jason's design (2027-01-01): exact turns, a
//! ring added on the line changes nothing, and odd cases don't break it.
use super::*;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// Four rings on a bent line, with every setting off its default.
fn bent() -> SpiralOptions {
    let mut o = SpiralOptions::between(v(0., 0., 0.), v(1., 2., 0.3));
    o.add_after(1, v(3., 2.5, 1.)).unwrap();
    o.add_after(2, v(4., 5., -1.)).unwrap();
    for (ring, (radius, turns, bias)) in o.rings.iter_mut().zip([
        (0.3, 12., 0.4),
        (0.1, 6., -0.7),
        (0.5, 3.5, 1.),
        (0.2, 1., -1.),
    ]) {
        (ring.radius, ring.turns, ring.bias) = (radius, turns, bias);
    }
    o.easing = 0.6;
    o.start_angle = 25.;
    o
}

/// The coil at evenly spaced lengths, to compare shapes whatever their rings.
fn coil(o: &SpiralOptions, places: usize) -> Vec<(DVec3, f64)> {
    let shape = o.shape().unwrap();
    let lengths = shape.lengths();
    let whole: f64 = lengths.iter().sum();
    (0..=places)
        .map(|n| {
            let mut at = whole * n as f64 / places as f64;
            let mut i = 0;
            while i + 1 < lengths.len() && at > lengths[i] {
                at -= lengths[i];
                i += 1;
            }
            shape.coil_at(i, (at / lengths[i]).min(1.))
        })
        .collect()
}
fn same(a: &SpiralOptions, b: &SpiralOptions, near: f64) {
    for (n, (p, q)) in coil(a, 400).iter().zip(coil(b, 400)).enumerate() {
        assert!(p.0.distance(q.0) < near, "place {n}: {} and {}", p.0, q.0);
        assert!((p.1 - q.1).abs() < near, "turns at {n}: {} {}", p.1, q.1);
    }
}

#[test]
fn two_clicks_make_twelve_even_turns() {
    let o = SpiralOptions::between(DVec3::ZERO, v(0., 4., 0.));
    assert_eq!(o.rings[0].radius, 1.);
    let points = o.shape().unwrap().points().unwrap();
    assert_eq!(points.len(), 12 * 12 + 1);
    for (n, p) in points.iter().enumerate() {
        let angle = (n as f64 * 30.).to_radians();
        let out = o.frame * v(angle.cos(), angle.sin(), 0.);
        let want = out + DVec3::Y * (4. * n as f64 / 144.);
        assert!(p.distance(want) < 1e-9, "point {n}: {p} not {want}");
    }
}

#[test]
fn turns_are_exact_and_never_run_back_whatever_bias_and_easing_do() {
    for easing in [0., 0.5, 1.] {
        for bias in [-1., -0.3, 0., 0.8, 1.] {
            let mut o = bent();
            o.easing = easing;
            o.rings.iter_mut().for_each(|r| r.bias = bias);
            let shape = o.shape().unwrap();
            let mut done = 0.;
            for i in 0..o.last() {
                assert!((shape.coil_at(i, 0.).1 - done).abs() < 1e-9);
                let mut before = done;
                for n in 1..=100 {
                    let turns = shape.coil_at(i, f64::from(n) / 100.).1;
                    assert!(turns >= before);
                    before = turns;
                }
                done += o.rings[i].turns;
                assert!((before - done).abs() < 1e-9);
            }
        }
    }
}

#[test]
fn bias_gathers_the_turns_at_its_ring() {
    let mut o = SpiralOptions::between(DVec3::ZERO, v(0., 4., 0.));
    let near_start = |o: &SpiralOptions| o.shape().unwrap().coil_at(0, 0.25).1;
    let even = near_start(&o);
    o.rings[0].bias = 1.;
    assert!(near_start(&o) > even * 1.3);
    o.rings[0].bias = -1.;
    assert!(near_start(&o) < even * 0.7);
}

#[test]
fn a_ring_on_the_line_leaves_the_curve_alone() {
    for easing in [0., 0.6, 1.] {
        let mut start = bent();
        start.easing = easing;
        let points = start.shape().unwrap().points().unwrap();
        let mut o = start.clone();
        // Cuts of cuts too, in every stretch.
        for (after, share) in [(0, 0.3), (1, 0.8), (3, 0.5), (0, 0.5), (6, 0.2)] {
            o.insert(after, share).unwrap();
            assert_eq!(o.current, after + 1);
            same(&start, &o, 1e-6);
        }
        assert!((o.all_turns() - start.all_turns()).abs() < 1e-9);
        let now = o.shape().unwrap().points().unwrap();
        assert_eq!(points.len(), now.len());
        for (p, q) in points.iter().zip(&now) {
            assert!(p.distance(*q) < 1e-6, "{p} and {q}");
        }
    }
}

#[test]
fn an_inserted_ring_moves_smoothly() {
    let mut o = bent();
    o.insert(1, 0.4).unwrap();
    let mut moved = o.clone();
    moved.rings[2].at += DVec3::X * 1e-4;
    same(&o, &moved, 0.01);
}

#[test]
fn going_on_keeps_the_coil_spacing() {
    let mut o = SpiralOptions::between(DVec3::ZERO, v(0., 4., 0.));
    o.add_after(1, v(0., 6., 0.)).unwrap();
    assert!((o.rings[1].turns - 6.).abs() < 1e-9);
    assert_eq!((o.rings[2].radius, o.current), (1., 2));
}

#[test]
fn a_middle_ring_gives_its_turns_to_the_stretch_before() {
    let mut o = bent();
    o.remove(1).unwrap();
    assert_eq!(o.rings[0].turns, 18.);
    assert_eq!(o.rings.len(), 3);
    o.remove(2).unwrap();
    assert_eq!(o.all_turns(), 18.);
    assert!(o.remove(0).is_err());
}

#[test]
fn taking_the_first_ring_off_keeps_the_coil_in_step() {
    // A straight line, so the rest of the line doesn't change.
    let mut o = SpiralOptions::between(DVec3::ZERO, v(4., 0., 0.));
    o.add_after(1, v(8., 0., 0.)).unwrap();
    o.rings[0].turns = 3.3;
    o.easing = 0.;
    let before = o.shape().unwrap().coil_at(1, 0.).0;
    o.remove(0).unwrap();
    assert!(o.shape().unwrap().coil_at(0, 0.).0.distance(before) < 1e-9);
}

#[test]
fn no_radius_and_points_on_one_spot_are_fine() {
    let mut o = bent();
    o.rings[0].radius = 0.;
    o.rings[3].radius = 0.;
    let points = o.shape().unwrap().points().unwrap();
    assert!(points[0].distance(o.rings[0].at) < 1e-9);
    assert!(points[points.len() - 1].distance(o.rings[3].at) < 1e-9);
    for (a, b) in [(0, 1), (1, 2), (2, 3)] {
        let mut o = bent();
        o.rings[b].at = o.rings[a].at;
        let points = o.shape().unwrap().points().unwrap();
        assert!(points.iter().all(|p| p.is_finite()));
        o.insert(a, 0.5).unwrap();
        o.shape().unwrap().points().unwrap();
    }
    // Everything on one spot: a flat spiral while there is a radius.
    let mut o = SpiralOptions::between(DVec3::ONE, DVec3::ONE);
    assert!(o.shape().unwrap().points().is_err());
    o.rings[1].radius = 1.;
    assert!(o.shape().unwrap().points().unwrap().len() > 100);
}

#[test]
fn flat_lies_on_one_plane_and_off_gives_the_spring_back() {
    let spring = SpiralOptions::between(DVec3::ONE, v(3., 2., 5.));
    let mut o = spring.clone();
    o.set_flat(true);
    assert_eq!(o.rings[0].radius, 0.);
    let way = (o.rings[1].at - DVec3::ONE).normalize();
    for p in o.shape().unwrap().points().unwrap() {
        assert!((p - DVec3::ONE).dot(way).abs() < 1e-9);
    }
    o.set_flat(false);
    assert_eq!(o, spring);
    // Rings of different sizes keep them.
    let mut o = bent();
    o.set_flat(true);
    assert_eq!(o.rings, bent().rings);
}

#[test]
fn tight_bends_are_noticed() {
    let mut o = SpiralOptions::between(DVec3::ZERO, v(1., 0., 0.));
    o.add_after(1, v(1., 1., 0.)).unwrap();
    o.rings.iter_mut().for_each(|r| r.radius = 0.01);
    assert!(!o.shape().unwrap().coils_collide());
    o.rings.iter_mut().for_each(|r| r.radius = 2.);
    assert!(o.shape().unwrap().coils_collide());
}

#[test]
fn slips_are_refused() {
    let refused = |change: fn(&mut SpiralOptions)| {
        let mut o = bent();
        change(&mut o);
        assert!(o.shape().is_err());
    };
    refused(|o| o.rings[0].turns = 1e9);
    refused(|o| o.rings[0].turns = f64::NAN);
    refused(|o| o.rings[1].radius = -1.);
    refused(|o| o.rings[1].bias = 1.1);
    refused(|o| o.points_per_turn = 2);
    refused(|o| o.rings[1].id = o.rings[0].id);
    refused(|o| o.rings.truncate(1));
}

#[test]
fn it_saves_and_opens_the_same() {
    let mut o = bent();
    o.insert(1, 0.3).unwrap();
    let text = serde_json::to_string(&o).unwrap();
    assert_eq!(serde_json::from_str::<SpiralOptions>(&text).unwrap(), o);
}

/// Spacing for screw threads (Jason, 2027-01-01).
#[test]
fn spacing_is_exact_and_stays_when_a_ring_moves() {
    // M8: 1.25 mm from one turn to the next, 20 mm long.
    let mut o = SpiralOptions::between(DVec3::ZERO, v(0., 0.02, 0.));
    o.set_by_spacing(true);
    assert!((o.rings[0].turns - 12.).abs() < 1e-9);
    assert!((o.rings[0].spacing - 0.02 / 12.).abs() < 1e-12);
    o.rings[0].spacing = 0.00125;
    o.settle();
    assert!((o.rings[0].turns - 16.).abs() < 1e-9);
    let points = o.shape().unwrap().points().unwrap();
    for (n, p) in points.iter().enumerate() {
        assert!((p.y - 0.00125 * n as f64 / 12.).abs() < 1e-12, "point {n}");
        assert!((p.x.hypot(p.z) - o.rings[0].radius).abs() < 1e-12);
    }
    o.rings[1].at.y = 0.03;
    o.settle();
    assert!((o.rings[0].turns - 24.).abs() < 1e-9);
    assert_eq!(o.rings[0].spacing, 0.00125);
    // Going on keeps it too.
    o.add_after(1, v(0., 0.04, 0.)).unwrap();
    assert!((o.rings[1].turns - 8.).abs() < 1e-9);
}

#[test]
fn spaced_coils_are_even_whatever_easing_and_bias_say() {
    let mut o = bent();
    let turns: Vec<f64> = o.rings.iter().map(|r| r.turns).collect();
    o.set_by_spacing(true);
    // The average gap of each stretch stays.
    for (ring, was) in o.rings.iter().zip(&turns).take(3) {
        assert!((ring.turns - was).abs() < 1e-9);
    }
    let mut plain = o.clone();
    plain.easing = 1.;
    plain.rings.iter_mut().for_each(|r| r.bias = 0.);
    same(&o, &plain, 1e-12);
    let (shape, lengths) = (o.shape().unwrap(), o.shape().unwrap().lengths());
    for (i, length) in lengths.iter().enumerate() {
        let from = shape.coil_at(i, 0.).1;
        for share in [0.1, 0.35, 0.8] {
            let want = length * share / o.rings[i].spacing;
            assert!((shape.coil_at(i, share).1 - from - want).abs() < 1e-9);
        }
    }
    // A ring on the line changes nothing, and back to Turns keeps the count.
    let mut cut = o.clone();
    cut.insert(1, 0.3).unwrap();
    assert_eq!(cut.rings[1].spacing, cut.rings[2].spacing);
    same(&o, &cut, 1e-7);
    let all = cut.all_turns();
    cut.set_by_spacing(false);
    assert!((cut.all_turns() - all).abs() < 1e-9);
    o.shape().unwrap();
}

#[test]
fn spacing_copes_with_no_turns_and_points_on_one_spot() {
    let mut o = bent();
    o.rings[0].turns = 0.;
    o.rings[2].at = o.rings[1].at;
    o.set_by_spacing(true);
    assert!(
        o.rings
            .iter()
            .all(|r| r.spacing > 0. && r.spacing.is_finite())
    );
    o.shape().unwrap().points().unwrap();
    o.rings[1].spacing = 0.;
    assert_eq!(o.validate().unwrap_err(), "Spacing must be more than 0");
    o.rings[1].spacing = 1e-9;
    assert!(o.shape().is_ok(), "nothing to go along");
    o.rings[2].at.x += 1.;
    assert!(o.shape().unwrap_err().contains("larger Spacing"));
}
