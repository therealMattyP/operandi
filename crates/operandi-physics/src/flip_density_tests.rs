//! A liquid's own density (`FlipDesc::density`): bodies float against it,
//! viscosity slows it by the viscosity over the density, the same flow
//! comes from the same ratio, and the setting's range and default.

use crate::flip_tests::{block_fill, liquid, run, scene, tank};
use crate::test_scenes::*;
use crate::*;

const BOX: BodyId = BodyId(500);
const POOL: u64 = 700;
/// Voxels of 1/24 m.
const DX: f32 = 1.0 / 24.0;
/// How deep the pool's liquid stands, metres.
const LEVEL: f32 = 0.5;
/// The cube's side, metres: six voxels.
const SIDE: f32 = 0.25;
/// Half the pool's width, metres.
const HALF: f32 = 0.375;

/// A closed tank standing on y = 0 with liquid of `density` up to
/// [`LEVEL`], that pushes bodies.
fn pool(density: f32) -> FlipDesc {
    let (lo, hi) = ([-HALF, 0.0, -HALF], [HALF, 0.875, HALF]);
    let mut d = FlipDesc::new(FlipId(POOL), lo, hi, DX);
    d.fills.push(block_fill(lo, [HALF, LEVEL, HALF]));
    d.transfer = FlipTransfer::Apic;
    d.reseed = true;
    d.push_bodies = true;
    d.density = density;
    d
}

/// Where a cube of `cube` kg/m³ floats in liquid of `liquid` kg/m³: as
/// deep in as the ratio says, in liquid the cube itself has raised.
fn afloat_at(cube: f32, liquid: f32) -> f32 {
    let draft = SIDE * cube / liquid;
    let raised = SIDE * SIDE * draft / (4.0 * HALF * HALF);
    LEVEL + raised + 0.5 * SIDE - draft
}

/// The cube's height after `frames` in a pool of `liquid` kg/m³.
fn floats_at(cube: f32, liquid: f32, start: f32, frames: i32) -> f32 {
    let mut s = falling_cubes(0, frames);
    let mut b = body(BOX.0, BodyKind::Dynamic, [0.0, start, 0.0]);
    b.mass = MassSpec::Density(cube);
    let shape = ColliderShape::Box {
        half_extents: [0.5 * SIDE; 3],
    };
    s.bodies.push(b);
    s.colliders.push(collider(BOX, shape));
    s.flips.push(pool(liquid));
    let sim = run(s, frames);
    sim.frame(frames)
        .unwrap()
        .state
        .body(BOX)
        .unwrap()
        .pose
        .position[1]
}

/// A cube heavier than water floats in a heavier liquid, as deep as the
/// ratio of the two says, and the same cube sinks in water.
#[test]
fn a_box_floats_against_the_liquids_own_density() {
    let (cube, heavy) = (1275.0, 1500.0);
    let at = afloat_at(cube, heavy);
    let off = floats_at(cube, heavy, at, 36) - at;
    // Within a voxel: the grid sees the cube's faces no finer.
    assert!(off.abs() < DX, "afloat {off} m off");
    let sunk = floats_at(cube, WATER_DENSITY, at, 36);
    assert!(sunk < at - 2.0 * DX, "in water it sinks: {sunk} vs {at}");
}

/// The front of a dam of thick liquid after 13 frames.
fn front(viscosity: f32, density: f32) -> (f32, Vec<[f32; 3]>) {
    let mut desc = tank();
    desc.fills.push(block_fill([0.0; 3], [0.25, 0.375, 0.25]));
    desc.viscosity = viscosity;
    desc.density = density;
    desc.no_slip = true;
    let f = liquid(&run(scene(desc, 13), 13), 13);
    let x = f.positions.iter().map(|p| p[0]).fold(0.0, f32::max);
    (x, f.positions)
}

/// Viscosity slows a liquid by itself over the density: the same
/// viscosity holds a heavy liquid back less, and the same ratio gives the
/// very same flow.
#[test]
fn viscosity_slows_the_liquid_by_its_ratio_to_the_density() {
    let (light, _) = front(100.0, WATER_DENSITY);
    let (heavy, heavy_points) = front(100.0, 4.0 * WATER_DENSITY);
    assert!(
        heavy > light + 2.0 * tank().voxel_size,
        "{heavy} vs {light}"
    );
    let (_, same_points) = front(25.0, WATER_DENSITY);
    assert_eq!(heavy_points, same_points, "25 / 1000 is 100 / 4000");
}

#[test]
fn density_out_of_range_is_refused_and_water_is_not_saved() {
    for bad in [0.0, -1.0, f32::NAN, f32::INFINITY, MAX_LIQUID_DENSITY * 2.0] {
        let mut desc = tank();
        desc.density = bad;
        assert!(Simulation::new(scene(desc, 2)).is_err(), "{bad} was taken");
    }
    assert!(Simulation::new(scene(tank(), 2)).is_ok());
    let json = serde_json::to_string(&tank()).unwrap();
    assert!(!json.contains("density"), "water is the default");
    let back: FlipDesc = serde_json::from_str(&json).unwrap();
    assert_eq!(back.density, WATER_DENSITY, "older setups are water");
    let mut desc = tank();
    desc.density = 1330.0;
    let json = serde_json::to_string(&desc).unwrap();
    assert!(json.contains("\"density\":1330.0"), "{json}");
    assert_eq!(serde_json::from_str::<FlipDesc>(&json).unwrap(), desc);
}
