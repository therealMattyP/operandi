//! Cloth values and burning (stage 4): a cloth's points start with their
//! values and keep them through the cache, rules run on them, `around`
//! spreads a value from point to point, and a burnt point (`remove`)
//! takes its triangles out of the cloth so the part below falls away.

use crate::cloth_tests::{CLOTH, cloth, grid, run, scene};
use crate::opsim_tests::scratch;
use crate::rules::{RuleDesc, RuleTarget};
use crate::values::REMOVE;
use crate::*;

const N: u32 = 11;
/// Grid spacing of the 1 m curtain.
const SPACING: f32 = 1.0 / (N - 1) as f32;

/// A 1 m curtain in the XY plane, its whole top row pinned at y = 2.
fn curtain() -> ClothDesc {
    let (points, triangles) = grid(N, 1.0, [0.0, 2.0, 0.0], true);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.pinned = (0..N).collect();
    desc
}

fn rule(when: &str, set: &str, to: &str) -> RuleDesc {
    RuleDesc {
        every_substep: false,
        name: set.into(),
        target: RuleTarget::Cloth(ClothId(CLOTH)),
        when: when.into(),
        set: set.into(),
        to: to.into(),
        points: Vec::new(),
        fields: Vec::new(),
    }
}

fn lowest(c: &ClothFrame) -> f32 {
    c.positions.iter().map(|p| p[1]).fold(f32::MAX, f32::min)
}

#[test]
fn cloth_points_start_with_their_values_and_keep_them_in_the_cache() {
    let mut desc = curtain();
    desc.values = vec![("heat".into(), 0.5)];
    let mut setup = scene(desc, 10);
    setup.rules = vec![rule("@y < 1.6", "heat", "@heat + 1")];
    let sim = run(setup.clone(), 10);
    let c = cloth(&sim, 10);
    let heat = c.values.get("heat").expect("heat");
    assert_eq!(heat.len(), (N * N) as usize);
    // The pinned top row never gets below 1.6: it keeps 0.5.
    assert_eq!(heat[0], 0.5);
    let low = heat.last().copied().unwrap();
    assert!(low > 5.0, "the bottom row counted up: {low}");
    let path = scratch("cloth-values").join("c.opsim");
    sim.save(&path, 1).unwrap();
    let loaded = Simulation::load(&path, 1, setup).unwrap();
    assert_eq!(cloth(&loaded, 10), c);
}

/// Burning the middle row away cuts the curtain: what hangs below falls;
/// without the burn it keeps hanging.
#[test]
fn a_burnt_row_cuts_the_cloth() {
    let mut setup = scene(curtain(), 30);
    let whole = lowest(&cloth(&run(setup.clone(), 30), 30));
    setup.rules = vec![rule(
        &format!("frame >= 5 && abs(@y - 2.0) < {}", SPACING * 0.6),
        REMOVE,
        "1",
    )];
    let sim = run(setup, 30);
    let c = cloth(&sim, 30);
    let burnt = c.removed();
    assert_eq!(burnt.iter().filter(|&&b| b).count(), N as usize, "one row");
    let cut = lowest(&c);
    assert!(whole > 1.4, "the whole curtain hangs: {whole}");
    assert!(cut < whole - 0.5, "the lower part fell: {cut} vs {whole}");
    // A burnt point stays where it burnt.
    let at5 = cloth(&sim, 5);
    for (i, b) in burnt.iter().enumerate() {
        if *b {
            assert_eq!(c.positions[i], at5.positions[i]);
        }
    }
}

/// A value spreads from one corner through its neighbours, one ring a
/// frame, and reaches the far corner after enough frames.
#[test]
fn around_spreads_a_value_from_point_to_point() {
    let mut desc = curtain();
    desc.pinned = (0..N * N).collect();
    let mut setup = scene(desc, 30);
    let reach = SPACING * 1.05;
    setup.rules = vec![
        rule("@id == 0", "burn", "1"),
        rule("", "burn", &format!("max(@burn, around(@burn, {reach}))")),
    ];
    let sim = run(setup, 30);
    let count = |f: i32| {
        let c = cloth(&sim, f);
        let b = c.values.get("burn").unwrap().to_vec();
        b.iter().filter(|&&v| v >= 1.0).count()
    };
    let (two, five) = (count(2), count(5));
    assert!(
        two > 1 && two < 12,
        "a few near the corner at frame 2: {two}"
    );
    assert!(five > two, "it grows: {two} then {five}");
    assert_eq!(count(30), (N * N) as usize, "everything burns in the end");
}

#[test]
fn rules_on_a_cloth_that_isnt_there_are_refused() {
    let mut setup = scene(curtain(), 5);
    let mut r = rule("", "heat", "1");
    r.target = RuleTarget::Cloth(ClothId(CLOTH + 1));
    setup.rules = vec![r];
    let e = Simulation::new(setup).err().expect("refused");
    assert!(e.to_string().contains("isn't simulated"), "{e}");
}

/// Points left with no triangle once their neighbours burn fall loose
/// instead of hanging in the air.
#[test]
fn points_cut_off_from_everything_fall() {
    let mut setup = scene(curtain(), 30);
    setup.rules = vec![rule(
        &format!("frame >= 5 && abs(@y - 1.6) < {}", SPACING * 0.6),
        REMOVE,
        "1",
    )];
    let c = cloth(&run(setup, 30), 30);
    let last = c.positions.last().unwrap()[1];
    assert!(last < 1.0, "the bottom row fell: {last}");
}
