//! Cloth that tears (cloth_tear.rs): a spring stretched past its points'
//! `breakStretch` tears, its points get `torn`, the cloth comes apart
//! there, and the tears keep through the cache.

use crate::cloth_tear::on_torn;
use crate::cloth_tests::{CLOTH, cloth, cube, grid, run, scene, volume};
use crate::opsim_tests::scratch;
use crate::values::{BREAK_STRETCH, STIFFNESS, TORN};
use crate::*;

const N: u32 = 11;

/// A soft 1 m curtain in the XY plane, its top row pinned at y = 2.5, that
/// stretches under its own weight (`stiffness` 0.02), with
/// `breakStretch` on every point when given.
fn soft_curtain(break_stretch: Option<f32>) -> ClothDesc {
    let (points, triangles) = grid(N, 1.0, [0.0, 2.0, 0.0], true);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.pinned = (0..N).collect();
    desc.values = vec![(STIFFNESS.into(), 0.02)];
    if let Some(b) = break_stretch {
        desc.values.push((BREAK_STRETCH.into(), b));
    }
    desc
}

fn lowest(c: &ClothFrame) -> f32 {
    c.positions.iter().map(|p| p[1]).fold(f32::MAX, f32::min)
}

#[test]
fn a_spring_stretched_past_its_limit_tears_and_the_cloth_falls_away() {
    let hangs = cloth(&run(scene(soft_curtain(None), 40), 40), 40);
    assert!(hangs.torn.is_empty());
    assert!(hangs.values.get(TORN).is_none());
    assert!(lowest(&hangs) > 0.5, "it hangs: {}", lowest(&hangs));

    let c = cloth(&run(scene(soft_curtain(Some(0.1)), 40), 40), 40);
    assert!(!c.torn.is_empty(), "it tore");
    let torn = c.values.get(TORN).expect("torn written");
    for &[i, j] in &c.torn {
        assert!(i < j);
        assert_eq!((torn[i as usize], torn[j as usize]), (1.0, 1.0));
    }
    assert!(c.torn.windows(2).all(|w| w[0] < w[1]), "sorted, once each");
    assert!(lowest(&c) < 0.1, "the cloth fell away: {}", lowest(&c));
}

#[test]
fn a_limit_it_never_reaches_tears_nothing() {
    let c = cloth(&run(scene(soft_curtain(Some(5.0)), 30), 30), 30);
    assert!(c.torn.is_empty());
    let plain = cloth(&run(scene(soft_curtain(None), 30), 30), 30);
    assert_eq!(c.positions, plain.positions);
    // 0 never tears either.
    let zero = cloth(&run(scene(soft_curtain(Some(0.0)), 30), 30), 30);
    assert!(zero.torn.is_empty());
}

#[test]
fn tears_keep_through_the_cache_and_a_resumed_run_matches() {
    let setup = scene(soft_curtain(Some(0.1)), 40);
    let sim = run(setup.clone(), 40);
    let at = (20..=40)
        .find(|&f| !cloth(&sim, f).torn.is_empty())
        .expect("torn by frame 40");
    let path = scratch("cloth-tear").join("c.opsim");
    sim.save(&path, 1).unwrap();
    let loaded = Simulation::load(&path, 1, setup.clone()).unwrap();
    assert_eq!(cloth(&loaded, at), cloth(&sim, at));
    assert_eq!(cloth(&loaded, 40), cloth(&sim, 40));
}

#[test]
fn a_triangle_or_line_lies_on_a_torn_spring_when_two_of_its_points_do() {
    let torn = [[1, 4], [2, 7]];
    assert!(on_torn(&[4, 1, 9], &torn));
    assert!(on_torn(&[7, 2], &torn));
    assert!(!on_torn(&[1, 2, 7], &[[1, 4]]));
    assert!(!on_torn(&[1, 9], &torn));
}

/// The mean of the cloth's points.
fn centre(c: &ClothFrame) -> [f32; 3] {
    let n = c.positions.len() as f32;
    [0, 1, 2].map(|k| c.positions.iter().map(|p| p[k]).sum::<f32>() / n)
}

#[test]
fn a_torn_cloth_is_open_and_stops_keeping_its_volume() {
    // A cube that keeps 1.5 times its volume floats without gravity; at
    // frame 12 one corner's springs tear.
    let (points, triangles) = cube(0.5, [0.0, 1.0, 0.0]);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles.clone());
    desc.gravity_scale = 0.0;
    desc.pressure = Some(1.5);
    desc.stretch_compliance = 1.0e-2;
    let mut setup = scene(desc, 36);
    setup.rules = vec![crate::rules::RuleDesc {
        every_substep: false,
        name: "tear".into(),
        target: crate::rules::RuleTarget::Cloth(ClothId(CLOTH)),
        when: "frame >= 12 && @id == 7".into(),
        set: BREAK_STRETCH.into(),
        to: "0.001".into(),
        points: Vec::new(),
        fields: Vec::new(),
    }];
    let sim = run(setup, 36);
    let torn_at = (12..36)
        .find(|&f| !cloth(&sim, f).torn.is_empty())
        .expect("it tears");
    let (then, later) = (cloth(&sim, torn_at), cloth(&sim, 36));
    let (a, b) = (centre(&then), centre(&later));
    let moved = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
    assert!(
        moved < 0.05,
        "an open cloth isn't pushed anywhere: it moved {moved} m"
    );
    let swollen = volume(&later.positions, &triangles) / volume(&then.positions, &triangles);
    assert!(swollen < 1.2, "nothing blows it up: {swollen}");
}
