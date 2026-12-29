//! Granular and continuum materials (stage 8): a sand pile keeps a slope,
//! snow lands and packs but keeps its shape, a liquid column spreads,
//! material rests on bodies and is pushed by moving ones, bad bodies are
//! refused, and runs are exact: again, resumed and from the cache file.
//!
//! The scenes are thin slabs (two points deep between the domain's Z
//! walls) with 5 cm points in 10 cm cells, so they stay affordable
//! unoptimised (a few hundred points each).

use std::sync::atomic::AtomicBool;

use crate::cloth_tests::cube;
use crate::mpm_material::svd3;
use crate::opsim_tests::scratch;
use crate::test_scenes::*;
use crate::*;

pub(crate) const MPM: u64 = 400;
pub(crate) const SECOND: i32 = 24;
const SPACING: f32 = 0.05;
/// The slab's domain: 2 m wide, ground at y = 0, 30 cm deep (3 cells).
const DOMAIN_MIN: Vec3 = [-1.0, -0.3, -0.15];
const DOMAIN_MAX: Vec3 = [1.0, 1.5, 0.15];

pub(crate) fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

pub(crate) fn points(sim: &Simulation, frame: i32) -> MpmFrame {
    sim.frame(frame).unwrap().state.mpms[0].clone()
}

pub(crate) fn all_points(sim: &Simulation, frame: i32) -> Vec<MpmFrame> {
    sim.frame(frame).unwrap().state.mpms.clone()
}

/// Points `SPACING` apart filling the box from `lo` to `hi`, lattice
/// centred in it.
pub(crate) fn block(lo: Vec3, hi: Vec3) -> Vec<Vec3> {
    let n: [usize; 3] = std::array::from_fn(|a| ((hi[a] - lo[a]) / SPACING).round() as usize);
    let mut out = Vec::new();
    for k in 0..n[2] {
        for j in 0..n[1] {
            for i in 0..n[0] {
                let at = [i, j, k];
                out.push(std::array::from_fn(|a| {
                    lo[a] + (at[a] as f32 + 0.5) * SPACING
                }));
            }
        }
    }
    out
}

/// A slab material body of these points; liquids a quarter as stiff as
/// the default, so they need half the substeps.
pub(crate) fn slab(material: MpmMaterial, points: Vec<Vec3>) -> MpmDesc {
    let material = match material {
        MpmMaterial::Liquid {
            bulk_modulus,
            viscosity,
        } => MpmMaterial::Liquid {
            bulk_modulus: bulk_modulus / 4.0,
            viscosity,
        },
        other => other,
    };
    MpmDesc::new(
        MpmId(MPM),
        material,
        MpmSource::Points { points },
        SPACING,
        DOMAIN_MIN,
        DOMAIN_MAX,
    )
}

/// A ground and one material body.
pub(crate) fn scene(desc: MpmDesc, frames: i32) -> SimSetup {
    let (ground, ground_collider) = ground();
    SimSetup {
        settings: settings(frames),
        bodies: vec![ground],
        colliders: vec![ground_collider],
        kinematic_tracks: Vec::new(),
        constraint_tracks: Vec::new(),
        constraints: Vec::new(),
        flips: Vec::new(),
        forces: Vec::new(),
        goals: Vec::new(),
        hook_key: None,
        shape_hook_key: None,
        particles: Vec::new(),
        cloths: Vec::new(),
        mpms: vec![desc],
        smokes: Vec::new(),
        whitewaters: Vec::new(),
        worlds: Vec::new(),
        rules: Vec::new(),
    }
}

/// A column 40 cm wide and 80 cm tall standing on the ground.
pub(crate) fn column() -> Vec<Vec3> {
    block([-0.2, 0.0, -0.05], [0.2, 0.8, 0.05])
}

pub(crate) fn top(p: &MpmFrame) -> f32 {
    p.positions.iter().map(|x| x[1]).fold(f32::MIN, f32::max)
}

/// The X extent holding all but the outermost 2 % of the points on each
/// side (a few strays don't count).
pub(crate) fn spread(p: &MpmFrame) -> (f32, f32) {
    let mut xs: Vec<f32> = p.positions.iter().map(|x| x[0]).collect();
    xs.sort_by(f32::total_cmp);
    let cut = xs.len() / 50;
    (xs[cut], xs[xs.len() - 1 - cut])
}

/// The highest point within `half_width` of x = `at`.
pub(crate) fn height_near(p: &MpmFrame, at: f32, half_width: f32) -> f32 {
    p.positions
        .iter()
        .filter(|x| (x[0] - at).abs() <= half_width)
        .map(|x| x[1])
        .fold(0.0, f32::max)
}

pub(crate) fn assert_finite(p: &MpmFrame) {
    assert!(
        p.positions
            .iter()
            .chain(&p.velocities)
            .flatten()
            .all(|v| v.is_finite()),
        "every point is a number"
    );
}

#[test]
fn the_svd_rebuilds_the_matrix_with_rotations() {
    let cases = [
        Mat::from_cols_array(&[1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]),
        Mat::from_cols_array(&[1.2, 0.1, -0.3, 0.05, 0.9, 0.2, 0.4, -0.1, 1.1]),
        Mat::from_cols_array(&[0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 2.0]),
        // Inverted (a reflection).
        Mat::from_cols_array(&[-1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]),
    ];
    for f in cases {
        let (u, s, v) = svd3(f);
        let back = u * Mat::from_diagonal(s) * v.transpose();
        for (a, b) in back.to_cols_array().iter().zip(f.to_cols_array()) {
            assert!((a - b).abs() < 1.0e-5, "{f:?} came back as {back:?}");
        }
        assert!((u.determinant() - 1.0).abs() < 1.0e-5);
        assert!((v.determinant() - 1.0).abs() < 1.0e-5);
        assert!(s.x >= s.y && s.y >= s.z.abs() - 1.0e-6, "{s:?}");
    }
}

type Mat = parry3d::math::Matrix;

#[test]
fn a_closed_mesh_is_filled_with_jittered_points() {
    let (mesh_points, triangles) = cube(0.2, [0.0, 0.3, 0.0]);
    let mut desc = slab(
        MpmMaterial::sand(),
        Vec::new(), // replaced below
    );
    desc.source = MpmSource::Mesh {
        points: mesh_points,
        triangles,
    };
    let sim = Simulation::new(scene(desc.clone(), 2)).unwrap();
    let start = points(&sim, 1);
    // 0.2 / 0.05 = 4 places a side.
    assert_eq!(start.positions.len(), 4 * 4 * 4);
    let inside = |x: &Vec3| {
        x[0].abs() <= 0.1 + SPACING
            && (x[1] - 0.3).abs() <= 0.1 + SPACING
            && x[2].abs() <= 0.1 + SPACING
    };
    assert!(start.positions.iter().all(inside));
    assert_ne!(
        start.positions[0][0] + 0.1,
        SPACING / 2.0,
        "points are jittered off the lattice"
    );
    // The same seed fills the same way; another seed differently.
    let again = Simulation::new(scene(desc.clone(), 2)).unwrap();
    assert_eq!(points(&again, 1), start);
    let mut other = scene(desc, 2);
    other.settings.seed += 1;
    assert_ne!(points(&Simulation::new(other).unwrap(), 1), start);
}

#[test]
fn a_sand_column_settles_into_a_sloped_pile() {
    let end_frame = 3 * SECOND / 2;
    let sim = run(
        scene(slab(MpmMaterial::sand(), column()), end_frame),
        end_frame,
    );
    let end = points(&sim, end_frame);
    assert_finite(&end);
    let (left, right) = spread(&end);
    let half_width = (right - left) / 2.0;
    let (h, middle) = (top(&end), height_near(&end, 0.0, 0.5 * half_width));
    eprintln!("sand: top {h}, spread {left}..{right}, middle {middle}");
    assert!(h < 0.7, "the column slumps (top {h})");
    assert!(right - left > 0.6, "it spreads ({left}..{right})");
    assert!(
        right - left < 1.4,
        "but not like a liquid ({left}..{right})"
    );
    // A pile at its angle of repose (30°) rises ~0.58 m a metre; a liquid
    // lies flat. Anything over 15° is a pile.
    assert!(
        h / half_width > 0.27,
        "the pile slopes (top {h} over half its width {half_width})"
    );
    assert!(middle > 0.5 * h, "with its top in the middle ({middle})");
    let last_second = points(&sim, end_frame - 6);
    let still = end
        .positions
        .iter()
        .zip(&last_second.positions)
        .map(|(a, b)| (a[1] - b[1]).abs())
        .fold(0.0, f32::max);
    assert!(
        still < 0.05,
        "and it comes to rest (moved {still} m in 1/4 s)"
    );
}

#[test]
fn soil_holds_a_steeper_bank_than_sand() {
    let end_frame = SECOND;
    let settle = |material| {
        let sim = run(scene(slab(material, column()), end_frame), end_frame);
        let end = points(&sim, end_frame);
        assert_finite(&end);
        let (left, right) = spread(&end);
        (top(&end), right - left)
    };
    let (sand_top, sand_width) = settle(MpmMaterial::sand());
    let (soil_top, soil_width) = settle(MpmMaterial::soil());
    eprintln!("sand {sand_top} high, {sand_width} wide; soil {soil_top} high, {soil_width} wide");
    assert!(soil_top > sand_top + 0.05, "cohesion keeps soil taller");
    assert!(soil_width < sand_width, "and narrower");
}

#[test]
fn a_liquid_column_collapses_and_spreads() {
    let sim = run(scene(slab(MpmMaterial::liquid(), column()), SECOND), SECOND);
    let end = points(&sim, SECOND);
    assert_finite(&end);
    let (left, right) = spread(&end);
    let mean_height = end.positions.iter().map(|x| x[1]).sum::<f32>() / end.positions.len() as f32;
    eprintln!("liquid: mean height {mean_height}, spread {left}..{right}");
    // It starts at 0.4 m on average; spread over the floor, a fifth of
    // that (it splashes up the walls a little).
    assert!(mean_height < 0.12, "the column falls ({mean_height})");
    assert!(
        right - left > 1.3,
        "and runs out across the floor ({left}..{right})"
    );
    assert!(
        end.positions.iter().all(|x| x[1] > -0.01),
        "it stays on the ground"
    );
}

#[test]
fn snow_lands_packs_and_keeps_its_shape() {
    // A 30 cm block dropped from 50 cm.
    let start = block([-0.15, 0.5, -0.05], [0.15, 0.8, 0.05]);
    let sim = run(
        scene(slab(MpmMaterial::snow(), start), SECOND + 6),
        SECOND + 6,
    );
    let end = points(&sim, SECOND + 6);
    assert_finite(&end);
    let (left, right) = spread(&end);
    let bottom = end.positions.iter().map(|x| x[1]).fold(f32::MAX, f32::min);
    let height = top(&end) - bottom;
    eprintln!("snow: bottom {bottom}, height {height}, spread {left}..{right}");
    assert!(bottom < 0.03, "it lands ({bottom})");
    assert!(height < 0.29, "it packs ({height} of 0.3 m)");
    assert!(height > 0.15, "but stays a chunk ({height})");
    assert!(
        right - left < 0.45,
        "and doesn't splash out ({left}..{right})"
    );
    let packed = end.plastic.iter().filter(|&&jp| jp < 0.999).count();
    assert!(
        packed > end.plastic.len() / 10,
        "it was compressed for good"
    );
}

#[test]
fn material_rests_on_a_static_box_and_does_not_fall_through() {
    // A table: a box whose top is at y = 0.25, wider than the sand on it.
    let table = body(2, BodyKind::Static, [0.0, 0.2, 0.0]);
    let table_collider = collider(
        BodyId(2),
        ColliderShape::Box {
            half_extents: [0.35, 0.05, 0.5],
        },
    );
    let sand = block([-0.1, 0.3, -0.05], [0.1, 0.45, 0.05]);
    let mut setup = scene(slab(MpmMaterial::sand(), sand), SECOND);
    setup.bodies.push(table);
    setup.colliders.push(table_collider);
    let sim = run(setup, SECOND);
    for f in [SECOND / 2, SECOND] {
        let p = points(&sim, f);
        assert_finite(&p);
        let lowest = p.positions.iter().map(|x| x[1]).fold(f32::MAX, f32::min);
        eprintln!("on the table at frame {f}: lowest {lowest}");
        assert!(
            lowest > 0.25 - 0.01,
            "nothing sinks into the table ({lowest})"
        );
    }
}

#[test]
fn a_moving_kinematic_box_pushes_sand() {
    // A paddle sweeping +x at 0.5 m/s through a low bed of sand, 2 cm
    // above the ground (a thinner gap than a cell can trap points).
    let paddle_at = |frame: i32| [-0.6 + 0.5 * (frame - 1) as f32 / SECOND as f32, 0.17, 0.0];
    let paddle = body(2, BodyKind::Kinematic, paddle_at(1));
    let paddle_collider = collider(
        BodyId(2),
        ColliderShape::Box {
            half_extents: [0.05, 0.15, 0.5],
        },
    );
    let sand = block([-0.4, 0.0, -0.05], [0.4, 0.15, 0.05]);
    let mut setup = scene(slab(MpmMaterial::sand(), sand), SECOND);
    setup.bodies.push(paddle);
    setup.colliders.push(paddle_collider);
    setup.kinematic_tracks.push(KinematicTrack {
        body: BodyId(2),
        first_frame: 1,
        poses: (1..=SECOND).map(|f| Pose::at(paddle_at(f))).collect(),
    });
    let sim = run(setup, SECOND);
    let start = points(&sim, 1);
    let end = points(&sim, SECOND);
    assert_finite(&end);
    let face = paddle_at(SECOND)[0] + 0.05;
    let behind = end
        .positions
        .iter()
        .filter(|x| x[0] < face - 0.02 && x[1] > 0.04 && x[1] < 0.31)
        .count();
    let mean_x =
        |p: &MpmFrame| p.positions.iter().map(|x| x[0]).sum::<f32>() / p.positions.len() as f32;
    eprintln!(
        "pushed: mean x {} -> {}, {behind} behind the face at {face}",
        mean_x(&start),
        mean_x(&end)
    );
    assert_eq!(behind, 0, "the paddle sweeps the sand ahead of it");
    assert!(mean_x(&end) > mean_x(&start) + 0.05, "the sand moved along");
}

#[test]
fn a_force_naming_the_material_pushes_it() {
    let mut setup = scene(slab(MpmMaterial::liquid(), column()), 6);
    let h = std::f32::consts::FRAC_1_SQRT_2;
    setup.forces.push(ForceDesc {
        by_value: None,
        id: ForceId(9),
        kind: ForceKind::Directional,
        // Y turned to +x.
        frame: Pose {
            position: [0.0; 3],
            rotation: [0.0, 0.0, -h, h],
        },
        strength: 20.0,
        per_mass: true,
        falloff: None,
        bodies: Some(vec![BodyId(MPM)]),
        track: None,
        surface: None,
    });
    let pushed = run(setup.clone(), 6);
    let plain = run(scene(slab(MpmMaterial::liquid(), column()), 6), 6);
    let mean_x =
        |p: &MpmFrame| p.positions.iter().map(|x| x[0]).sum::<f32>() / p.positions.len() as f32;
    let (a, b) = (mean_x(&points(&pushed, 6)), mean_x(&points(&plain, 6)));
    assert!(
        a > b + 0.02,
        "the force moves the liquid along +x ({a} vs {b})"
    );
}

#[test]
fn bad_material_bodies_are_refused() {
    let good = slab(MpmMaterial::sand(), column());
    assert!(scene(good.clone(), 2).validate().is_ok());
    let refused = |change: &dyn Fn(&mut MpmDesc)| {
        let mut d = good.clone();
        change(&mut d);
        scene(d, 2).validate().is_err()
    };
    assert!(refused(
        &|d| d.source = MpmSource::Points { points: Vec::new() }
    ));
    assert!(refused(&|d| d.spacing = 0.0));
    assert!(refused(&|d| d.cell_size = -1.0));
    assert!(refused(&|d| d.spacing = d.cell_size * 2.0));
    assert!(refused(&|d| d.density = 0.0));
    assert!(refused(&|d| d.youngs_modulus = f32::NAN));
    assert!(refused(&|d| d.poisson_ratio = 0.5));
    assert!(refused(&|d| d.material = MpmMaterial::Sand {
        friction_angle: 95.0
    }));
    assert!(refused(&|d| d.cfl = 0.0));
    assert!(refused(&|d| d.substeps = crate::mpm::MAX_MPM_SUBSTEPS + 1));
    assert!(
        refused(&|d| d.domain_max = [1.0, 1.5, -0.1]),
        "an empty domain"
    );
    assert!(
        refused(&|d| d.domain_max = [1.0e4, 1.0e4, 1.0e4]),
        "a grid too big"
    );
    assert!(
        refused(&|d| d.source = MpmSource::Points {
            points: vec![[0.0, 3.0, 0.0]]
        }),
        "a point outside the domain"
    );
    assert!(
        refused(&|d| d.source = MpmSource::Points {
            points: vec![[0.0, 0.5, 0.0]; MAX_MPM_POINTS + 1]
        }),
        "too many points"
    );
    let (mesh_points, triangles) = cube(1.0, [0.0, 0.5, 0.0]);
    assert!(
        refused(&|d| {
            d.domain_min = [-1.0; 3];
            d.domain_max = [1.0, 2.0, 1.0];
            d.cell_size = 1.0e-3;
            d.spacing = 1.0e-4;
            d.source = MpmSource::Mesh {
                points: mesh_points.clone(),
                triangles: triangles.clone(),
            };
        }),
        "a fill with too many points"
    );
    // A mesh too small to hold a point at this spacing (a sliver) fails
    // when the simulation starts.
    let sliver = MpmSource::Mesh {
        points: vec![
            [0.0, 0.5, 0.0],
            [0.3, 0.5, 0.0],
            [0.0, 0.5, 0.001],
            [0.0, 0.5001, 0.0],
        ],
        triangles: vec![[0, 1, 2], [0, 3, 1], [0, 2, 3], [1, 3, 2]],
    };
    let mut d = good.clone();
    d.source = sliver;
    assert!(Simulation::new(scene(d, 2)).is_err());
    // An id another item already has.
    let mut twice = scene(good.clone(), 2);
    twice.mpms.push(good);
    assert!(twice.validate().is_err());
    let mut clash = scene(slab(MpmMaterial::sand(), column()), 2);
    clash.mpms[0].id = MpmId(GROUND_ID.0);
    assert!(clash.validate().is_err());
}

#[test]
fn an_empty_setup_keeps_its_hash() {
    let plain = falling_cubes(1, 4);
    let json = serde_json::to_string(&plain).unwrap();
    assert!(
        !json.contains("mpms"),
        "no material bodies, nothing written"
    );
}

#[test]
fn runs_are_exact_again_resumed_and_from_the_cache_file() {
    // A snow chunk and, as a second body, a liquid one beside it.
    let start = block([-0.4, 0.3, -0.05], [-0.2, 0.5, 0.05]);
    let mut setup = scene(slab(MpmMaterial::snow(), start), SECOND);
    let mut liquid = slab(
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
    let path = scratch("mpm-resume").join("m.opsim");
    half.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, setup).unwrap();
    assert_eq!(
        all_points(&loaded, SECOND / 2),
        all_points(&half, SECOND / 2),
        "the file keeps every point's state"
    );
    loaded
        .advance_to(SECOND, &AtomicBool::new(false), |_| {})
        .unwrap();
    half.advance_to(SECOND, &AtomicBool::new(false), |_| {})
        .unwrap();
    for f in [2, SECOND / 2, SECOND / 2 + 3, SECOND] {
        let a = all_points(&straight, f);
        assert_eq!(a, all_points(&again, f), "frame {f} again");
        assert_eq!(a, all_points(&half, f), "frame {f} carried on");
        assert_eq!(a, all_points(&loaded, f), "frame {f} after a load");
    }
}

/// Per-frame cost on a bigger scene: a 30 × 60 × 30 cm column of 2.5 cm
/// points in 5 cm cells (34,560 points). Opt-in:
/// `cargo test --release -p operandi-physics mpm_speed_probe -- --ignored --nocapture`
#[test]
#[ignore]
fn mpm_speed_probe() {
    for material in [
        MpmMaterial::sand(),
        MpmMaterial::snow(),
        MpmMaterial::liquid(),
    ] {
        let n = [12, 24, 12];
        let points: Vec<Vec3> = (0..n[0] * n[1] * n[2])
            .map(|i| {
                let (x, y, z) = (i % n[0], i / n[0] % n[1], i / (n[0] * n[1]));
                [
                    -0.15 + (x as f32 + 0.5) * 0.025,
                    (y as f32 + 0.5) * 0.025,
                    -0.15 + (z as f32 + 0.5) * 0.025,
                ]
            })
            .collect();
        let mut desc = slab(material, points);
        desc.spacing = 0.025;
        desc.cell_size = 0.05;
        desc.domain_min = [-1.0, -0.15, -1.0];
        desc.domain_max = [1.0, 1.5, 1.0];
        let n = match &desc.source {
            MpmSource::Points { points } => points.len(),
            _ => 0,
        };
        let mut sim = Simulation::new(scene(desc, SECOND)).unwrap();
        let t = std::time::Instant::now();
        sim.advance_to(SECOND, &AtomicBool::new(false), |_| {})
            .unwrap();
        let ms = t.elapsed().as_secs_f64() * 1000.0 / (SECOND - 1) as f64;
        eprintln!("{material:?}: {n} points, {ms:.1} ms a frame");
    }
}

/// Two blocks of sand in far corners of a wide domain. Opt-in:
/// `cargo test --release -p operandi-physics mpm_far_probe -- --ignored --nocapture`
#[test]
#[ignore = "timing probe; run with --release --ignored"]
fn mpm_far_probe() {
    for (name, shift) in [("one pile", 0.0f32), ("far corners", 3.4)] {
        let points: Vec<Vec3> = (0..16 * 16 * 16)
            .flat_map(|i| {
                let p = [i % 16, i / 16 % 16, i / 256].map(|v| (v as f32 + 0.5) * 0.02);
                [p, [p[0] + shift, p[1] + shift.max(0.4), p[2] + shift]]
            })
            .collect();
        let mut desc = slab(MpmMaterial::sand(), points);
        desc.spacing = 0.02;
        desc.cell_size = 0.04;
        desc.domain_min = [-0.2, -0.2, -0.2];
        desc.domain_max = [4.0, 4.0, 4.0];
        let mut sim = Simulation::new(scene(desc, 5)).unwrap();
        let t = std::time::Instant::now();
        sim.advance_to(5, &AtomicBool::new(false), |_| {}).unwrap();
        let ms = t.elapsed().as_secs_f64() * 1000.0 / 4.0;
        let sum: f64 = sim.frame(5).unwrap().state.mpms[0]
            .positions
            .iter()
            .flatten()
            .map(|&v| f64::from(v))
            .sum();
        println!("{name}: {ms:.1} ms a frame (position sum {sum:.12})");
    }
}
