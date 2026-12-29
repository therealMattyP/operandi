//! Liquid in a tank built of Collider bodies (a floor and four walls),
//! the way a scene builds one, rather than in a domain with closed walls.

use crate::flip_tests::{block_fill, liquid, run};
use crate::test_scenes::*;
use crate::*;

const LIQUID: FlipId = FlipId(30);
const FLOOR: u64 = 31;
/// The first wall; the other three follow.
const WALL: u64 = 32;
const WOOD: BodyId = BodyId(40);
const STONE: BodyId = BodyId(41);
/// Voxels of 5 cm.
const DX: f32 = 0.05;
/// Half the tank's inside width, metres.
const HALF: f32 = 0.5;
/// How thick the floor and the walls are: two voxels.
const THICK: f32 = 0.1;
/// How deep the water stands at the start, metres.
const LEVEL: f32 = 0.5;

fn static_box(id: u64, at: Vec3, half: Vec3) -> (BodyDesc, ColliderDesc) {
    let b = body(id, BodyKind::Static, at);
    let shape = ColliderShape::Box { half_extents: half };
    (b, collider(BodyId(id), shape))
}

fn cube(id: BodyId, at: Vec3, density: f32) -> (BodyDesc, ColliderDesc) {
    let mut b = body(id.0, BodyKind::Dynamic, at);
    b.mass = MassSpec::Density(density);
    let shape = ColliderShape::Box {
        half_extents: [0.125; 3],
    };
    (b, collider(id, shape))
}

/// A floor whose top lies on a grid plane (y = 0), four walls standing on
/// it whose insides lie a fifth of a voxel off the grid, water up to
/// [`LEVEL`] and `bodies`. The liquid's domain is much bigger than the
/// tank, open all round and growing, so only the Colliders hold it.
fn tank(bodies: Vec<(BodyDesc, ColliderDesc)>, frames: i32) -> SimSetup {
    let (h, w, t) = (0.6, HALF + 0.5 * THICK, 0.5 * THICK);
    let mut parts = vec![
        static_box(FLOOR, [0.0, -t, 0.0], [0.8, t, 0.8]),
        static_box(WALL, [-w, h, 0.0], [t, h, w + t]),
        static_box(WALL + 1, [w, h, 0.0], [t, h, w + t]),
        static_box(WALL + 2, [0.0, h, -w], [HALF, h, t]),
        static_box(WALL + 3, [0.0, h, w], [HALF, h, t]),
    ];
    parts.extend(bodies);
    let mut s = falling_cubes(0, frames);
    (s.bodies, s.colliders) = parts.into_iter().unzip();
    let mut d = FlipDesc::new(LIQUID, [-1.49, -1.0, -1.49], [1.49, 1.5, 1.49], DX);
    let inside = HALF - 0.01;
    d.fills
        .push(block_fill([-inside, 0.0, -inside], [inside, LEVEL, inside]));
    d.transfer = FlipTransfer::Apic;
    d.reseed = true;
    d.grow = true;
    d.closed_walls = [false; 6];
    d.push_bodies = true;
    s.flips.push(d);
    s
}

/// Particles inside the floor or a wall, or past them.
fn out_of_the_tank(particles: &FlipFrame) -> usize {
    let margin = 1.0e-3;
    (particles.positions.iter())
        .filter(|p| p[0].abs().max(p[2].abs()) > HALF + margin || p[1] < -margin)
        .count()
}

fn fastest(particles: &FlipFrame) -> f32 {
    (particles.velocities.iter())
        .map(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt())
        .fold(0.0, f32::max)
}

/// The water stays in the tank. It used to run along the seam between a
/// wall's foot and the floor (the grid saw a channel through the floor's
/// top row of voxels, ending in "air" under the wall), and with a frame's
/// steps capped particles also hopped through the walls: in 8 frames 60
/// had left the tank and over 3,000 sat in its walls and floor.
#[test]
fn a_tank_of_collider_walls_holds_its_water() {
    let sim = run(tank(Vec::new(), 8), 8);
    let start = liquid(&sim, 1).len();
    for frame in 1..=8 {
        let water = liquid(&sim, frame);
        assert_eq!(out_of_the_tank(&water), 0, "frame {frame}");
        assert!(
            water.len() * 100 >= start * 99,
            "frame {frame}: {}",
            water.len()
        );
    }
}

/// A stone landing on the floor beside a floating wooden cube leaves the
/// water calm. Under the stone the grid saw a dozen pockets of water shut
/// in between it and the floor, which a body's six ways of moving can't
/// all make room for: the pressure solve blew up in frame 6 and flung the
/// water and both bodies millions of kilometres.
#[test]
fn a_stone_landing_on_a_collider_floor_leaves_the_water_calm() {
    let bodies = vec![
        cube(WOOD, [0.0, 0.68, -0.25], 600.0),
        cube(STONE, [0.25, 0.3, 0.22], 2500.0),
    ];
    let sim = run(tank(bodies, 9), 9);
    for frame in 1..=9 {
        let water = liquid(&sim, frame);
        assert!(fastest(&water) < 5.0, "frame {frame}: {}", fastest(&water));
        assert_eq!(out_of_the_tank(&water), 0, "frame {frame}");
        let state = &sim.frame(frame).unwrap().state;
        for id in [WOOD, STONE] {
            let b = state.body(id).unwrap();
            let p = b.pose.position;
            assert!(
                p[0].abs().max(p[2].abs()) < HALF && (0.0..1.0).contains(&p[1]),
                "{b:?}"
            );
        }
    }
    // The stone lies on the floor.
    let stone = sim
        .frame(9)
        .unwrap()
        .state
        .body(STONE)
        .unwrap()
        .pose
        .position;
    assert!((stone[1] - 0.125).abs() < 0.01, "{stone:?}");
}
