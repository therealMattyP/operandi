//! Position-based MPM (`mpm_pb.rs`): the same scenes as MLS-MPM's tests
//! (`mpm_tests.rs`) hold with far fewer substeps, and runs stay exact.

use std::sync::atomic::AtomicBool;

use crate::mpm_tests::*;
use crate::opsim_tests::scratch;
use crate::*;

/// A slab body solved position-based.
fn pb(material: MpmMaterial, points: Vec<Vec3>) -> MpmDesc {
    let mut d = slab(material, points);
    d.solver = MpmSolver::POSITION_BASED;
    d
}

#[test]
fn a_pb_sand_column_settles_into_a_sloped_pile() {
    // Position-based sand slumps a little slower than MLS-MPM's, so give
    // it two seconds rather than one and a half.
    let end_frame = 2 * SECOND;
    let sim = run(
        scene(pb(MpmMaterial::sand(), column()), end_frame),
        end_frame,
    );
    let end = points(&sim, end_frame);
    assert_finite(&end);
    let (left, right) = spread(&end);
    let half_width = (right - left) / 2.0;
    let (h, middle) = (top(&end), height_near(&end, 0.0, 0.5 * half_width));
    eprintln!("pb sand: top {h}, spread {left}..{right}, middle {middle}");
    assert!(h < 0.7, "the column slumps (top {h})");
    assert!(right - left > 0.6, "it spreads ({left}..{right})");
    assert!(
        right - left < 1.4,
        "but not like a liquid ({left}..{right})"
    );
    assert!(
        h / half_width > 0.27,
        "the pile slopes (top {h} over half its width {half_width})"
    );
    assert!(middle > 0.5 * h, "with its top in the middle ({middle})");
    let earlier = points(&sim, end_frame - 6);
    let still = end
        .positions
        .iter()
        .zip(&earlier.positions)
        .map(|(a, b)| (a[1] - b[1]).abs())
        .fold(0.0, f32::max);
    assert!(
        still < 0.05,
        "and it comes to rest (moved {still} m in 1/4 s)"
    );
}

#[test]
fn pb_soil_holds_a_steeper_bank_than_pb_sand() {
    let settle = |material| {
        let sim = run(scene(pb(material, column()), SECOND), SECOND);
        let end = points(&sim, SECOND);
        assert_finite(&end);
        let (left, right) = spread(&end);
        (top(&end), right - left)
    };
    let (sand_top, sand_width) = settle(MpmMaterial::sand());
    let (soil_top, soil_width) = settle(MpmMaterial::soil());
    eprintln!(
        "pb sand {sand_top} high, {sand_width} wide; soil {soil_top} high, {soil_width} wide"
    );
    assert!(soil_top > sand_top + 0.05, "cohesion keeps soil taller");
    assert!(soil_width < sand_width, "and narrower");
}

#[test]
fn a_pb_liquid_column_collapses_spreads_and_keeps_its_volume() {
    let sim = run(scene(pb(MpmMaterial::liquid(), column()), SECOND), SECOND);
    let end = points(&sim, SECOND);
    assert_finite(&end);
    let (left, right) = spread(&end);
    let n = end.positions.len() as f32;
    let mean_height = end.positions.iter().map(|x| x[1]).sum::<f32>() / n;
    let mean_j = end.plastic.iter().sum::<f32>() / n;
    eprintln!("pb liquid: mean height {mean_height}, spread {left}..{right}, volume {mean_j}");
    assert!(mean_height < 0.12, "the column falls ({mean_height})");
    assert!(
        right - left > 1.3,
        "and runs out across the floor ({left}..{right})"
    );
    assert!(
        end.positions.iter().all(|x| x[1] > -0.01),
        "it stays on the ground"
    );
    assert!(
        (0.9..1.1).contains(&mean_j),
        "the liquid keeps its volume ({mean_j})"
    );
}

#[test]
fn pb_snow_lands_and_keeps_its_shape() {
    let start = block([-0.15, 0.5, -0.05], [0.15, 0.8, 0.05]);
    let sim = run(
        scene(pb(MpmMaterial::snow(), start), SECOND + 6),
        SECOND + 6,
    );
    let end = points(&sim, SECOND + 6);
    assert_finite(&end);
    let (left, right) = spread(&end);
    let bottom = end.positions.iter().map(|x| x[1]).fold(f32::MAX, f32::min);
    let height = top(&end) - bottom;
    eprintln!("pb snow: bottom {bottom}, height {height}, spread {left}..{right}");
    assert!(bottom < 0.03, "it lands ({bottom})");
    assert!(height > 0.15, "and stays a chunk ({height})");
    assert!(
        right - left < 0.45,
        "without splashing out ({left}..{right})"
    );
}

#[test]
fn pb_material_rests_on_a_static_box() {
    let table = crate::test_scenes::body(2, BodyKind::Static, [0.0, 0.2, 0.0]);
    let table_collider = crate::test_scenes::collider(
        BodyId(2),
        ColliderShape::Box {
            half_extents: [0.35, 0.05, 0.5],
        },
    );
    let sand = block([-0.1, 0.3, -0.05], [0.1, 0.45, 0.05]);
    let mut setup = scene(pb(MpmMaterial::sand(), sand), SECOND);
    setup.bodies.push(table);
    setup.colliders.push(table_collider);
    let sim = run(setup, SECOND);
    for f in [SECOND / 2, SECOND] {
        let p = points(&sim, f);
        assert_finite(&p);
        let lowest = p.positions.iter().map(|x| x[1]).fold(f32::MAX, f32::min);
        eprintln!("pb on the table at frame {f}: lowest {lowest}");
        assert!(
            lowest > 0.25 - 0.01,
            "nothing sinks into the table ({lowest})"
        );
    }
}

#[test]
fn pb_takes_far_fewer_substeps_than_mls() {
    // Sand's sound speed makes MLS-MPM take dozens of substeps a frame;
    // position-based only follows the motion. Counted through the time
    // a frame takes would be flaky, so compare the substep counts.
    let mls = slab(MpmMaterial::sand(), column());
    let pb = pb(MpmMaterial::sand(), column());
    let (a, b) = (substeps_at_start(&mls), substeps_at_start(&pb));
    eprintln!("substeps a frame at rest: mls {a}, pb {b}");
    assert!(
        b * 4 <= a,
        "position-based needs a quarter or fewer ({b} vs {a})"
    );
}

fn substeps_at_start(desc: &MpmDesc) -> u32 {
    crate::mpm_world::substeps_for(desc, &scene(desc.clone(), 2))
}

#[test]
fn pb_runs_are_exact_again_and_resumed() {
    let start = block([-0.4, 0.3, -0.05], [-0.2, 0.5, 0.05]);
    let mut setup = scene(pb(MpmMaterial::snow(), start), SECOND);
    let mut liquid = pb(
        MpmMaterial::liquid(),
        block([0.2, 0.1, -0.05], [0.35, 0.25, 0.05]),
    );
    liquid.id = MpmId(MPM + 1);
    setup.mpms.push(liquid);
    let straight = run(setup.clone(), SECOND);
    let again = run(setup.clone(), SECOND);
    let mut half = Simulation::new(setup.clone()).unwrap();
    half.advance_to(SECOND / 2, &AtomicBool::new(false), |_| {})
        .unwrap();
    let path = scratch("mpm-pb-resume").join("m.opsim");
    half.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, setup).unwrap();
    loaded
        .advance_to(SECOND, &AtomicBool::new(false), |_| {})
        .unwrap();
    for f in [2, SECOND / 2 + 3, SECOND] {
        let a = all_points(&straight, f);
        assert_eq!(a, all_points(&again, f), "frame {f} again");
        assert_eq!(a, all_points(&loaded, f), "frame {f} after a load");
    }
}

#[test]
fn bad_pb_iterations_are_refused() {
    for iterations in [0, MAX_PB_ITERATIONS + 1] {
        let mut d = slab(MpmMaterial::sand(), column());
        d.solver = MpmSolver::PositionBased { iterations };
        assert!(
            Simulation::new(scene(d, 2)).is_err(),
            "{iterations} iterations are refused"
        );
    }
}

/// Per-frame cost and shape of MLS-MPM against position-based MPM on
/// `mpm_speed_probe`'s 34,560-point column. Opt-in:
/// `cargo test --release -p operandi-physics pb_speed_probe -- --ignored --nocapture`
#[test]
#[ignore]
fn pb_speed_probe() {
    for material in [
        MpmMaterial::sand(),
        MpmMaterial::snow(),
        MpmMaterial::liquid(),
    ] {
        for solver in [MpmSolver::Mls, MpmSolver::POSITION_BASED] {
            let mut d = slab(material, fine_column());
            d.spacing = 0.025;
            d.cell_size = 0.05;
            d.domain_min = [-1.0, -0.15, -1.0];
            d.domain_max = [1.0, 1.5, 1.0];
            d.solver = solver;
            let t = std::time::Instant::now();
            let sim = run(scene(d, SECOND), SECOND);
            let ms = t.elapsed().as_secs_f64() * 1000.0 / (SECOND - 1) as f64;
            let end = points(&sim, SECOND);
            let (l, r) = spread(&end);
            eprintln!(
                "{material:?} {solver:?}: {ms:.1} ms a frame, top {:.3}, width {:.3}",
                top(&end),
                r - l
            );
        }
    }
}

/// A 30 × 60 × 30 cm column of 2.5 cm points.
pub(crate) fn fine_column() -> Vec<Vec3> {
    let n = [12, 24, 12];
    (0..n[0] * n[1] * n[2])
        .map(|i| {
            let at = [i % n[0], i / n[0] % n[1], i / (n[0] * n[1])];
            let lo = [-0.15, 0.0, -0.15];
            std::array::from_fn(|a| lo[a] + (at[a] as f32 + 0.5) * 0.025)
        })
        .collect()
}
