//! Material against bodies and its own limits (stage 8): snow sticks to
//! what it touches and sand doesn't, packed snow that can't pack further
//! pushes back, grains stay inside a mesh glass (its corners too), and an
//! elastic jelly springs back where sand slumps, and material rests on the
//! domain box's floor, not a cell above it.

use crate::cloth_tests::cube;
use crate::mpm_material::{SnowYield, snow_yield};
use crate::mpm_tests::*;
use crate::test_scenes::*;
use crate::*;

/// A static box whose underside is at y = 0.55, over a block of
/// `material` 10 cm thick touching it.
fn under_a_ceiling(material: MpmMaterial, solver: MpmSolver) -> SimSetup {
    let mut d = slab(material, block([-0.2, 0.45, -0.05], [0.2, 0.55, 0.05]));
    d.solver = solver;
    let mut s = scene(d, SECOND / 2);
    s.bodies.push(body(2, BodyKind::Static, [0.0, 0.8, 0.0]));
    s.colliders.push(collider(
        BodyId(2),
        ColliderShape::Box {
            half_extents: [0.5, 0.25, 0.5],
        },
    ));
    s
}

fn mean_height(p: &MpmFrame) -> f32 {
    p.positions.iter().map(|x| x[1]).sum::<f32>() / p.positions.len() as f32
}

/// Snow pressed against a ceiling hangs there (its adhesion, 5 kPa, is
/// far more than its weight), with either solver; sand, which has none,
/// falls away.
#[test]
fn snow_hangs_from_a_ceiling_and_sand_falls() {
    for solver in [MpmSolver::Mls, MpmSolver::POSITION_BASED] {
        let frames = SECOND / 2;
        let snow = points(
            &run(under_a_ceiling(MpmMaterial::snow(), solver), frames),
            frames,
        );
        let sand = points(
            &run(under_a_ceiling(MpmMaterial::sand(), solver), frames),
            frames,
        );
        assert!(
            mean_height(&snow) > 0.45,
            "{solver:?}: snow hangs on ({})",
            mean_height(&snow)
        );
        assert!(
            mean_height(&sand) < 0.3,
            "{solver:?}: sand falls ({})",
            mean_height(&sand)
        );
    }
}

/// Without adhesion snow falls off the ceiling too.
#[test]
fn snow_without_adhesion_falls() {
    let mut s = under_a_ceiling(MpmMaterial::snow(), MpmSolver::Mls);
    s.mpms[0].adhesion = 0.0;
    let frames = SECOND / 2;
    let snow = points(&run(s, frames), frames);
    assert!(mean_height(&snow) < 0.3, "{}", mean_height(&snow));
}

/// Snow packed to the end of its plastic range takes no more volume
/// plastically: a further squeeze stays elastic (and so pushes back), and
/// the deformation still splits into elastic times plastic.
#[test]
fn snow_at_its_packing_limit_pushes_back() {
    use parry3d::math::Vector;
    let compression = 0.025;
    let law = SnowYield {
        compression,
        stretch: 0.0075,
        hardening: 10.0,
    };
    let squeezed = Vector::splat(0.9);
    let (elastic, plastic) = snow_yield(squeezed, 0.6, law);
    assert_eq!(plastic, 0.6, "the plastic ratio stays at its limit");
    let det = |s: Vector| s.x * s.y * s.z;
    assert!((det(elastic) * plastic - det(squeezed) * 0.6).abs() < 1.0e-5);
    assert!(det(elastic) < 0.75, "the squeeze stays elastic");
    // Inside the range it packs plastically as before.
    let (elastic, plastic) = snow_yield(squeezed, 1.0, law);
    assert_eq!(elastic, Vector::splat(1.0 - compression));
    assert!((plastic - 0.9f32.powi(3) / 0.975f32.powi(3)).abs() < 1.0e-5);
}

/// A closed box surface 40 cm wide and 50 cm tall standing on y = 0 with
/// its normals facing in: a glass, the material lives inside it.
fn glass() -> ColliderShape {
    let (points, triangles) = cube(1.0, [0.0, 0.0, 0.0]);
    let points = points
        .iter()
        .map(|p| [p[0] * 0.4, (p[1] + 0.5) * 0.5, p[2] * 0.4])
        .collect();
    let triangles = triangles.iter().map(|t| [t[0], t[2], t[1]]).collect();
    ColliderShape::TriMesh { points, triangles }
}

/// Sand thrown down into a corner of a mesh glass whose floor and walls
/// lie in the domain's wall cells stays inside it: behind a mesh that
/// faces in is outside its bounding box, where grains were once never
/// put back.
#[test]
fn grains_stay_inside_a_glass_corner() {
    let spacing = 0.025;
    let mut d = MpmDesc::new(
        MpmId(MPM),
        MpmMaterial::sand(),
        MpmSource::Points {
            points: block([-0.15, 0.05, -0.15], [0.15, 0.25, 0.15])
                .into_iter()
                .filter(|p| p[0] > -0.15 + spacing && p[2] > -0.15 + spacing)
                .collect(),
        },
        spacing,
        // A little more than a cell past the glass: points may go
        // behind it before the domain holds them.
        [-0.27, -0.07, -0.27],
        [0.27, 0.57, 0.27],
    );
    d.initial_velocity = [3.0, -3.0, 3.0];
    let mut s = scene(d, SECOND / 2);
    s.bodies = vec![body(2, BodyKind::Static, [0.0; 3])];
    s.colliders = vec![collider(BodyId(2), glass())];
    let sim = run(s, SECOND / 2);
    for frame in [SECOND / 4, SECOND / 2] {
        let out = points(&sim, frame)
            .positions
            .iter()
            .filter(|p| p[0].abs() > 0.2 + 0.005 || p[2].abs() > 0.2 + 0.005 || p[1] < -0.005)
            .count();
        assert_eq!(out, 0, "frame {frame}: grains outside the glass");
    }
}

/// A jelly cube dropped on a slippery ground comes back to the shape it
/// has resting there (within a tenth; the drop squashes it by more) and
/// gives up nothing plastically, where sand dropped the same way slumps.
#[test]
fn an_elastic_jelly_springs_back() {
    let frames = 2 * SECOND;
    let height = |material: MpmMaterial, drop: f32| {
        let mut d = slab(
            material,
            block([-0.15, drop, -0.05], [0.15, drop + 0.3, 0.05]),
        );
        // Friction would hold the feet it spread to on landing.
        d.friction = 0.0;
        let sim = run(scene(d, frames), frames);
        let p = points(&sim, frames);
        let low = p.positions.iter().map(|x| x[1]).fold(f32::MAX, f32::min);
        (top(&p) - low, p)
    };
    let (resting, _) = height(MpmMaterial::elastic(), 0.0);
    let (jelly, p) = height(MpmMaterial::elastic(), 0.2);
    let (sand, _) = height(MpmMaterial::sand(), 0.2);
    assert!(
        (jelly - resting).abs() < 0.1 * resting,
        "jelly {jelly} vs {resting} resting"
    );
    assert!(sand < 0.5 * jelly, "sand {sand} slumps, jelly {jelly}");
    assert!(p.plastic.iter().all(|&j| j == 1.0));
}

/// Sand in a domain whose floor is at y = 0, with no ground: it rests on
/// the floor of the box, as on a ground plane there.
fn on_the_domain_floor(solver: MpmSolver) -> SimSetup {
    let mut d = slab(
        MpmMaterial::sand(),
        block([-0.2, 0.0, -0.05], [0.2, 0.2, 0.05]),
    );
    d.solver = solver;
    d.domain_min[1] = 0.0;
    let mut s = scene(d, SECOND / 2);
    (s.bodies, s.colliders) = (Vec::new(), Vec::new());
    s
}

fn lowest(p: &MpmFrame) -> f32 {
    p.positions.iter().map(|x| x[1]).fold(f32::MAX, f32::min)
}

#[test]
fn material_rests_on_the_domain_floor() {
    for solver in [MpmSolver::Mls, MpmSolver::POSITION_BASED] {
        let s = on_the_domain_floor(solver);
        let cell = s.mpms[0].cell_size;
        let sim = run(s, SECOND / 2);
        let low = lowest(&points(&sim, SECOND / 2));
        // It stood a whole cell above the floor before.
        assert!(
            (-0.01..0.3 * cell).contains(&low),
            "{solver:?}: lowest {low}"
        );
    }
}

/// The card keeps snow on a ceiling like the CPU does.
#[cfg(feature = "gpu")]
#[test]
fn the_card_hangs_snow_like_the_cpu() {
    if crate::test_scenes::gpu_tests_off() || crate::mpm_gpu::mpm_gpu().is_none() {
        println!("no graphics card that can compute here");
        return;
    }
    let frames = SECOND / 2;
    let mut heights = Vec::new();
    for compute in [setup::Compute::Cpu, setup::Compute::Gpu] {
        let mut s = under_a_ceiling(MpmMaterial::snow(), MpmSolver::POSITION_BASED);
        s.settings.compute = compute;
        let sim = run(s, frames);
        heights.push(mean_height(&points(&sim, frames)));
    }
    assert!(heights[1] > 0.45, "the card holds snow up ({heights:?})");
    assert!((heights[0] - heights[1]).abs() < 0.03, "{heights:?}");
}

/// The card puts material on the domain's floor like the CPU does.
#[cfg(feature = "gpu")]
#[test]
fn the_card_rests_material_on_the_domain_floor() {
    if crate::test_scenes::gpu_tests_off() || crate::mpm_gpu::mpm_gpu().is_none() {
        println!("no graphics card that can compute here");
        return;
    }
    let mut s = on_the_domain_floor(MpmSolver::POSITION_BASED);
    s.settings.compute = setup::Compute::Gpu;
    let cell = s.mpms[0].cell_size;
    let sim = run(s, SECOND / 2);
    let low = lowest(&points(&sim, SECOND / 2));
    assert!((-0.01..0.3 * cell).contains(&low), "lowest {low}");
}

/// A static box whose side faces -x at x = 0.35, with a block of
/// `material` 6 cm thick on it, 60 cm above the ground, 1 cm apart.
fn beside_a_wall(material: MpmMaterial, solver: MpmSolver) -> SimSetup {
    let spacing = 0.01;
    let mut wall = Vec::new();
    for i in 0..6 {
        for j in 0..20 {
            for k in 0..10 {
                let at = [i, j, k].map(|v| (v as f32 + 0.5) * spacing);
                wall.push([0.29 + at[0], 0.6 + at[1], -0.05 + at[2]]);
            }
        }
    }
    let mut d = MpmDesc::new(
        MpmId(50),
        material,
        MpmSource::Points { points: wall },
        spacing,
        [0.0, 0.0, -0.15],
        [0.4, 0.9, 0.15],
    );
    d.solver = solver;
    let mut s = scene(d, SECOND / 2);
    s.bodies.push(body(2, BodyKind::Static, [0.6, 0.75, 0.0]));
    s.colliders.push(collider(
        BodyId(2),
        ColliderShape::Box {
            half_extents: [0.25, 0.5, 0.5],
        },
    ));
    s
}

/// Snow pressed on a wall stays there: its adhesion holds it against
/// sliding down too, not only against coming away; sand slides off. (MLS:
/// a Position Based block this thick shears off inside, short of the
/// wall, so it shows nothing about the hold.)
#[test]
fn snow_stays_on_a_wall_and_sand_slides_down() {
    let frames = SECOND / 2;
    let at = |material| {
        mean_height(&points(
            &run(beside_a_wall(material, MpmSolver::Mls), frames),
            frames,
        ))
    };
    let (snow, sand) = (at(MpmMaterial::snow()), at(MpmMaterial::sand()));
    assert!(snow > 0.65, "snow stays on the wall ({snow})");
    assert!(sand < 0.3, "sand slides down ({sand})");
}

/// Snow packed past its critical compression is stiffer, but it gives way
/// in tension at the stress fresh snow does: its critical stretch shrinks
/// by the hardening factor.
#[test]
fn packed_snow_is_no_stronger_in_tension() {
    use parry3d::math::Vector;
    let law = SnowYield {
        compression: 0.025,
        stretch: 0.0075,
        hardening: 10.0,
    };
    let pulled = Vector::new(1.005, 1.0, 1.0);
    let (fresh, fresh_plastic) = snow_yield(pulled, 1.0, law);
    assert_eq!(fresh, pulled, "fresh snow holds a 0.5 % stretch");
    assert_eq!(fresh_plastic, 1.0);
    let packed = 0.8;
    let (elastic, plastic) = snow_yield(pulled, packed, law);
    let factor = (law.hardening * (1.0 - packed)).exp();
    assert!((elastic.x - (1.0 + law.stretch / factor)).abs() < 1.0e-6);
    assert!(plastic > packed, "packed snow loosens as it gives way");
}

/// A 10 cm snowball thrown at `speed` m/s at a wall whose face is at
/// x = 0.3: the share of it on the wall and on the ground after a second.
fn snowball_shares(speed: f32) -> (f32, f32) {
    let spacing = 0.008;
    let (radius, centre) = (0.05, [0.0, 0.4, 0.0]);
    let n = (radius / spacing) as i32;
    let mut ball = Vec::new();
    for i in -n..=n {
        for j in -n..=n {
            for k in -n..=n {
                let p = [i, j, k].map(|v| v as f32 * spacing);
                if p.iter().map(|v| v * v).sum::<f32>() < radius * radius {
                    ball.push(std::array::from_fn(|a| centre[a] + p[a]));
                }
            }
        }
    }
    let mut d = MpmDesc::new(
        MpmId(50),
        MpmMaterial::snow(),
        MpmSource::Points { points: ball },
        spacing,
        [-0.1, 0.0, -0.3],
        [0.45, 0.7, 0.3],
    );
    d.initial_velocity = [speed, 0.0, 0.0];
    let mut s = scene(d, SECOND);
    s.bodies.push(body(2, BodyKind::Static, [0.4, 0.5, 0.0]));
    s.colliders.push(collider(
        BodyId(2),
        ColliderShape::Box {
            half_extents: [0.1, 0.5, 0.5],
        },
    ));
    let snow = points(&run(s, SECOND), SECOND).positions;
    let share = |keep: &dyn Fn(&Vec3) -> bool| {
        snow.iter().filter(|p| keep(p)).count() as f32 / snow.len() as f32
    };
    (
        share(&|p| p[0] > 0.3 - 2.0 * spacing && p[1] > 0.05),
        share(&|p| p[1] < 0.03),
    )
}

/// A snowball thrown at a wall at 6 m/s doesn't spring back whole: it
/// breaks, a patch stays stuck on the wall and the rest falls.
#[test]
fn a_snowball_leaves_a_patch_on_the_wall() {
    let (wall, ground) = snowball_shares(6.0);
    assert!(wall > 0.05, "a patch stays on the wall ({wall})");
    assert!(ground > 0.2, "the rest falls to the ground ({ground})");
}
