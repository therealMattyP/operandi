//! Secondary Shatter (physics stage 8c): `levels` breaks every piece again
//! into `subPieces` pieces; the pieces still fill the mesh, every piece is
//! glued to the rest, deeper bonds are twice as strong per level, the same
//! seed gives the same pieces, bad levels are refused, and it is one undo
//! step. Names and the strength factor are provisional (PHYS-Q18).
use std::collections::BTreeMap;

use glam::DVec3;
use operandi_core::physics_items::PhysicsData;
use operandi_core::*;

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

fn add_cube(e: &mut Editor) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = "Block".into();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::ONE).unwrap().into();
    item.id
}

/// The pieces under the selected group with their volumes.
fn pieces(e: &Editor) -> Vec<(u64, f64, DVec3)> {
    let group = e.scene.selection.item.expect("the group is selected");
    e.scene
        .items
        .iter()
        .filter(|i| i.parent == Some(group) && i.is_mesh())
        .map(|i| {
            let m = &i.mesh;
            let mut v = 0.0;
            for f in m.faces.iter() {
                let p: Vec<DVec3> = f.vertices.iter().map(|&k| m.vertices[k as usize]).collect();
                for w in 1..p.len() - 1 {
                    v += p[0].dot(p[w].cross(p[w + 1])) / 6.0;
                }
            }
            (i.id, v, i.transform.translation)
        })
        .collect()
}

/// Every bond's two pieces and Break Force.
fn bonds(e: &Editor) -> Vec<(u64, u64, Option<f64>)> {
    e.scene
        .items
        .iter()
        .filter_map(|i| match i.common.physics.as_deref() {
            Some(PhysicsData::Constraint(c)) => Some((c.body_a?, c.body_b?, c.break_force)),
            _ => None,
        })
        .collect()
}

/// Whether the bonds join every piece into one.
fn all_glued(pieces: &[(u64, f64, DVec3)], bonds: &[(u64, u64, Option<f64>)]) -> bool {
    let mut root: BTreeMap<u64, u64> = pieces.iter().map(|p| (p.0, p.0)).collect();
    fn find(root: &mut BTreeMap<u64, u64>, x: u64) -> u64 {
        let r = root[&x];
        if r == x {
            return x;
        }
        let top = find(root, r);
        root.insert(x, top);
        top
    }
    for &(a, b, _) in bonds {
        let (ra, rb) = (find(&mut root, a), find(&mut root, b));
        root.insert(ra, rb);
    }
    let first = find(&mut root, pieces[0].0);
    pieces.iter().all(|p| find(&mut root, p.0) == first)
}

#[test]
fn two_levels_break_every_piece_again_and_keep_them_glued() {
    let mut e = Editor::default();
    let cube = add_cube(&mut e);
    ok(
        &mut e,
        &format!("operandi.physics.shatter item:{cube} pieces:6 levels:2 subPieces:4"),
    );
    let found = pieces(&e);
    assert!(found.len() > 12, "most pieces broke again: {}", found.len());
    let total: f64 = found.iter().map(|p| p.1).sum();
    assert!((total - 1.0).abs() < 1e-5, "they fill the cube: {total}");
    for (id, v, _) in &found {
        assert!(*v > 0.0);
        assert!(e.scene.item(*id).unwrap().mesh.validate().is_ok());
    }
    let glue = bonds(&e);
    assert!(all_glued(&found, &glue), "every piece is glued to the rest");
    let forces: Vec<f64> = glue.iter().filter_map(|b| b.2).collect();
    assert!(forces.contains(&500.0), "the first cuts keep Break Force");
    assert!(
        forces.contains(&1000.0),
        "the deeper cuts are twice as strong"
    );
    assert!(forces.iter().all(|f| *f == 500.0 || *f == 1000.0));

    e.dispatch(Command::Undo).unwrap();
    assert!(bonds(&e).is_empty(), "one undo step");
    assert_eq!(e.scene.items.iter().filter(|i| i.is_mesh()).count(), 1);
}

#[test]
fn three_levels_glue_each_level_more_strongly() {
    let mut e = Editor::default();
    let cube = add_cube(&mut e);
    ok(
        &mut e,
        &format!(
            "operandi.physics.shatter item:{cube} pieces:3 levels:3 subPieces:3 breakForce:100"
        ),
    );
    let found = pieces(&e);
    assert!(found.len() > 9, "{}", found.len());
    let glue = bonds(&e);
    assert!(all_glued(&found, &glue));
    let mut forces: Vec<f64> = glue.iter().filter_map(|b| b.2).collect();
    forces.sort_by(f64::total_cmp);
    forces.dedup();
    assert_eq!(forces, vec![100.0, 200.0, 400.0]);
}

#[test]
fn the_same_seed_gives_the_same_secondary_pieces() {
    let run = |seed: u32| {
        let mut e = Editor::default();
        let cube = add_cube(&mut e);
        ok(
            &mut e,
            &format!(
                "operandi.physics.shatter item:{cube} pieces:4 levels:2 subPieces:3 seed:{seed}"
            ),
        );
        pieces(&e).into_iter().map(|p| p.2).collect::<Vec<_>>()
    };
    assert_eq!(run(5), run(5));
    assert_ne!(run(5), run(6));
}

#[test]
fn bad_levels_are_refused() {
    let mut e = Editor::default();
    let cube = add_cube(&mut e);
    for bad in [
        "levels:0",
        "levels:4",
        "levels:1.5",
        "subPieces:1",
        "subPieces:51",
    ] {
        err(
            &mut e,
            &format!("operandi.physics.shatter item:{cube} {bad}"),
        );
    }
    let too_many = err(
        &mut e,
        &format!("operandi.physics.shatter item:{cube} pieces:200 levels:3 subPieces:50"),
    );
    assert!(too_many.contains("at most"), "{too_many}");
    assert!(bonds(&e).is_empty(), "nothing changed");
}

#[cfg(feature = "physics")]
fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

/// How many drops `broken_shares` pools. One drop is chaotic: turning
/// it by 0.0001 rad moved the share of first cuts that broke from 0.39 to
/// 0.77, and Windows' maths differs by more than that (#2570). Over 16
/// drops at different turns the shares held within 0.04 for such nudges.
#[cfg(feature = "physics")]
const DROPS: usize = 16;

/// Of the bonds with the lower and the higher Break Force, the shares
/// that broke when a two-level cube landed corner first from 3 m, over
/// `DROPS` drops each turned a little further.
#[cfg(feature = "physics")]
fn broken_shares(break_force: f64) -> (f64, f64) {
    let (mut first, mut deeper) = (0.0, 0.0);
    for k in 0..DROPS {
        let turn = glam::dvec3(0.4 + 0.07 * k as f64, 0.0, 0.5 + 0.031 * k as f64);
        let (a, b) = broken_shares_turned(break_force, turn);
        first += a / DROPS as f64;
        deeper += b / DROPS as f64;
    }
    (first, deeper)
}

/// `broken_shares` for one drop, the cube turned by `turn`.
#[cfg(feature = "physics")]
fn broken_shares_turned(break_force: f64, turn: glam::DVec3) -> (f64, f64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let floor = e.scene.active().unwrap().id;
    e.scene.active_mut().unwrap().mesh =
        cube_geometry(glam::dvec3(0., -0.25, 0.), glam::dvec3(10., 0.5, 10.))
            .unwrap()
            .into();
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{floor}"),
    );
    let cube = add_cube(&mut e);
    let item = e.scene.item_mut(cube).unwrap();
    item.transform.translation = glam::dvec3(0., 3., 0.);
    item.transform.rotation = turn;
    ok(
        &mut e,
        &format!(
            "operandi.physics.shatter item:{cube} pieces:6 levels:2 subPieces:4 breakForce:{break_force}"
        ),
    );
    let all: Vec<(u64, f64)> = e
        .scene
        .items
        .iter()
        .filter_map(|i| match i.common.physics.as_deref() {
            Some(PhysicsData::Constraint(c)) => Some((i.id, c.break_force?)),
            _ => None,
        })
        .collect();
    ok(&mut e, "operandi.physics.simulate frame:36");
    go_to(&mut e, 36);
    let broken = e.physics_broken_constraints();
    let share = |force: f64| {
        let of: Vec<u64> = all.iter().filter(|b| b.1 == force).map(|b| b.0).collect();
        of.iter().filter(|id| broken.contains(id)).count() as f64 / of.len() as f64
    };
    (share(break_force), share(2.0 * break_force))
}

#[cfg(feature = "physics")]
#[test]
fn a_landing_breaks_the_first_cuts_before_the_deeper_ones() {
    // A tonne-cube landing corner first from 3 m on bonds of 20 kN: many
    // first cuts break, fewer of the twice-as-strong deeper ones. (The
    // hit spreads through every bond it passes, PHYS-Q19.) Over the drops,
    // on Linux: about 0.47 of the first cuts and 0.68 times as many of the
    // deeper bonds.
    let (first, deeper) = broken_shares(2.0e4);
    assert!(first > 0.35, "the landing breaks the first cuts: {first}");
    assert!(
        deeper < first * 0.8,
        "deeper bonds hold better: {deeper} / {first}"
    );
}
