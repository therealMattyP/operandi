//! Solid soft bodies meet liquid, sand and other cloth (through the
//! cloth couplings: `cloth_liquid.rs`, `flip_cloth.rs`, `cloth_grains.rs`,
//! `mpm_cloth.rs`, `cloth_cloth.rs`).

use crate::cloth_tests::{CLOTH, cloth, volume};
use crate::solid_fill_tests::boxed;
use crate::*;

/// A solid cube of `side` filled at `cell`, centred on `centre`.
fn cube(side: f32, cell: f32, centre: Vec3, density: f32) -> ClothDesc {
    let (points, triangles) = boxed(3, [side; 3], centre);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    let mut solid = SolidDesc::new(cell);
    solid.density = density;
    desc.extensions.push(solid.extension());
    desc.solver = ClothSolver::VBD;
    desc.substeps = 10;
    desc
}

fn mean_y(c: &ClothFrame, n: usize) -> f32 {
    c.positions[..n].iter().map(|p| p[1]).sum::<f32>() / n as f32
}

/// The tank's water, metres deep.
const DEPTH: f32 = 0.2;
const WET_FRAMES: i32 = 48;

/// A cube of `density` dropped on the tank's water: the mean height of
/// its mesh points over frames 24 to the end, and its volume at the end
/// over its rest volume.
fn in_water(density: f32) -> (Vec<f32>, f32) {
    let water = vec![crate::flip_tests::block_fill([0.0; 3], [0.6, DEPTH, 0.25])];
    let mut flip = FlipDesc::new(FlipId(700), [0.0; 3], [0.6, 0.4, 0.25], 0.02);
    flip.fills = water;
    flip.push_bodies = true;
    let mut desc = cube(0.12, 0.04, [0.3, DEPTH + 0.08, 0.125], density);
    desc.push_bodies = true;
    let n = desc.points.len();
    let rest = volume(&desc.points, &desc.triangles);
    let triangles = desc.triangles.clone();
    let mut setup = crate::flip_tests::scene(flip, WET_FRAMES);
    setup.cloths.push(desc);
    let sim = crate::flip_tests::run(setup, WET_FRAMES);
    let heights = (24..=WET_FRAMES)
        .map(|f| mean_y(&cloth(&sim, f), n))
        .collect();
    let c = cloth(&sim, WET_FRAMES);
    (heights, volume(&c.positions[..n], &triangles) / rest)
}

/// Foam floats on water with about a third of it under (its density over
/// the water's) and keeps its volume; a stone-heavy one sinks.
#[test]
fn a_light_solid_floats_and_a_heavy_one_sinks() {
    let (light, light_volume) = in_water(300.0);
    // Floating, its middle is half its side less the 3.6 cm under.
    let afloat = DEPTH + 0.06 - 0.3 * 0.12;
    for y in &light {
        assert!((y - afloat).abs() < 0.04, "foam floats: {y} vs {afloat}");
    }
    assert!(
        (light_volume - 1.0).abs() < 0.15,
        "keeps its volume: {light_volume}"
    );
    let (heavy, _) = in_water(3000.0);
    assert!(heavy[0] < DEPTH - 0.1, "stone-heavy sinks: {heavy:?}");
}

const SAND_FRAMES: i32 = 48;

/// The slab's sand from `lo` to `hi` and `solid`, both pushing.
fn sandy(lo: Vec3, hi: Vec3, mut solid: ClothDesc) -> Simulation {
    use crate::mpm_tests::{block, scene, slab};
    let mut sand = slab(MpmMaterial::sand(), block(lo, hi));
    sand.push_bodies = true;
    solid.push_bodies = true;
    let mut setup = scene(sand, SAND_FRAMES);
    setup.cloths.push(solid);
    crate::mpm_tests::run(setup, SAND_FRAMES)
}

fn sand_above(sim: &Simulation, y: f32) -> f32 {
    let p = crate::mpm_tests::points(sim, SAND_FRAMES);
    p.positions.iter().filter(|x| x[1] > y).count() as f32 / p.positions.len().max(1) as f32
}

/// Sand poured on a rubber block on the ground heaps on its top; the
/// block holds its shape under it.
#[test]
fn sand_heaps_on_a_solid_block() {
    let mut block = cube(0.3, 0.1, [0.0, 0.15, 0.0], 1000.0);
    crate::solid_tests::change_solid(&mut block, |s| s.stiffness = 1.0e6);
    let n = block.points.len();
    let rest = volume(&block.points, &block.triangles);
    let triangles = block.triangles.clone();
    let sim = sandy([-0.1, 0.4, -0.1], [0.1, 0.55, 0.1], block);
    let held = sand_above(&sim, 0.28);
    let c = cloth(&sim, SAND_FRAMES);
    let kept = volume(&c.positions[..n], &triangles) / rest;
    println!("{held:.2} of the sand on the block, volume {kept:.3}");
    assert!(held > 0.6, "the sand stays on top: {held}");
    assert!(
        (kept - 1.0).abs() < 0.1,
        "the block keeps its volume: {kept}"
    );
}

const CLOTH_FRAMES: i32 = 48;
const SHEET: u64 = CLOTH + 1;

/// A rubber block dropped in a hammock lies in it and pulls it down.
#[test]
fn a_solid_block_lies_in_a_hammock() {
    let n = 15u32;
    let (points, triangles) = crate::cloth_tests::grid(n, 1.0, [0.0, 1.0, 0.0], false);
    let mut hammock = ClothDesc::new(ClothId(SHEET), points, triangles);
    hammock.pinned = (0..n * n)
        .filter(|&p| p % n == 0 || p % n == n - 1 || p / n == 0 || p / n == n - 1)
        .collect();
    hammock.solver = ClothSolver::VBD;
    hammock.push_bodies = true;
    let mut block = cube(0.2, 0.07, [0.0, 1.3, 0.0], 1000.0);
    block.push_bodies = true;
    let n = block.points.len();
    let mut setup = crate::cloth_tests::scene(hammock, CLOTH_FRAMES);
    setup.cloths.push(block);
    let sim = crate::cloth_tests::run(setup, CLOTH_FRAMES);
    let low = |c: &ClothFrame, n: usize| {
        c.positions[..n]
            .iter()
            .map(|p| p[1])
            .fold(f32::INFINITY, f32::min)
    };
    // The pushes between two cloths come a frame late, so the block
    // bobs a little on the hammock: look at every frame once it has
    // landed, not at one.
    let mut deepest = f32::INFINITY;
    for f in 12..=CLOTH_FRAMES {
        let state = &sim.frame(f).unwrap().state;
        let of = |id: u64| {
            state
                .cloths
                .iter()
                .find(|c| c.cloth == ClothId(id))
                .unwrap()
        };
        let (h, b) = (of(SHEET), of(CLOTH));
        let (hl, bl) = (low(h, h.positions.len()), low(b, n));
        assert!(
            bl > hl - 0.01,
            "frame {f}: the block lies in it: {bl} vs {hl}"
        );
        deepest = deepest.min(hl);
    }
    println!("hammock down to {deepest:.3}");
    assert!(deepest < 0.97, "it pulls the hammock down: {deepest}");
}
