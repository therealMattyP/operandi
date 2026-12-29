//! Whitewater (whitewater.rs): what the liquid's grid says about a pool,
//! resting liquid makes none, a dam break makes it, spray falls, a bubble
//! rises, turns to foam and goes, bodies are in the way, the most allowed
//! holds, and reruns are the same on any number of threads.

use crate::flip_tests::{DX, block_fill, dam, liquid, run, scene, tank};
use crate::whitewater_field::LiquidField;
use crate::*;

const DT: f32 = 1.0 / 24.0;
const GRAVITY: Vec3 = [0.0, -9.81, 0.0];
/// The tank of the liquid tests, closed on every side.
pub(crate) const TANK: WhitewaterDomain = WhitewaterDomain {
    min: [0.0; 3],
    max: [1.0, 0.5, 0.25],
    closed_walls: [true; 6],
};
/// The tank without bodies.
const WORLD: WhitewaterWorld<'static> = WhitewaterWorld {
    domain: TANK,
    gravity: GRAVITY,
    bodies: None,
    push: None,
    crosses: None,
    forces: None,
    read_depth: false,
};
/// Voxels of water in the pool, from the tank's floor up.
const DEEP: usize = 6;

/// Still water over the tank's whole floor, `DEEP` voxels deep: eight
/// particles a voxel, on a lattice.
fn pool() -> FlipFrame {
    let mut frame = FlipFrame {
        voxel_size: DX,
        particle_volume: DX.powi(3) / 8.0,
        ..FlipFrame::default()
    };
    let at = |i: usize| (i as f32 + 0.5) * 0.5 * DX;
    for z in 0..12 {
        for y in 0..2 * DEEP {
            for x in 0..48 {
                frame.push([at(x), at(y), at(z)], [0.0; 3], None);
            }
        }
    }
    frame
}

/// The pool's surface.
fn top() -> f32 {
    DEEP as f32 * DX
}

/// One particle at `position`, for the pool.
fn one(position: Vec3, velocity: Vec3, lifetime: f32) -> WhitewaterFrame {
    WhitewaterFrame {
        whitewater: WhitewaterId(0),
        ids: vec![0],
        positions: vec![position],
        velocities: vec![velocity],
        kinds: vec![WhitewaterKind::Spray],
        lifetimes: vec![lifetime],
        ages: vec![0.0],
        next_id: 1,
        ..WhitewaterFrame::default()
    }
}

/// `frames` frames of whitewater over the still pool.
fn over_pool(state: &mut WhitewaterFrame, frames: std::ops::Range<i32>) {
    let (desc, pool) = (WhitewaterDesc::default(), pool());
    for frame in frames {
        whitewater_step(&desc, &pool, &WORLD, DT, frame, state);
    }
}

/// The whitewater of every frame of a dam break, from frame 2 on.
fn over_dam(desc: &WhitewaterDesc, last: i32) -> Vec<WhitewaterFrame> {
    let sim = run(scene(dam(), last), last);
    let mut state = WhitewaterFrame::default();
    (2..=last)
        .map(|frame| {
            let water = liquid(&sim, frame);
            whitewater_step(desc, &water, &WORLD, DT, frame, &mut state);
            state.clone()
        })
        .collect()
}

#[test]
fn the_grid_knows_how_deep_a_place_is_and_how_the_liquid_moves() {
    let field = LiquidField::new(&pool(), [TANK.min, TANK.max], None).unwrap();
    let depth = |y: f32| field.depth_at([0.5, y, 0.125]);
    assert!(depth(top()).abs() < 0.05, "{}", depth(top()));
    assert!((depth(top() - 0.5 * DX) - 0.5).abs() < 0.05);
    assert!((depth(top() - 2.5 * DX) - 2.5).abs() < 0.05);
    assert!((depth(top() + 1.5 * DX) + 1.5).abs() < 0.05);
    // Far from the surface it is as far as the grid counts.
    assert_eq!(depth(0.45), -3.5);
    // The tank's floor and walls are no surface: at the floor the
    // water is as deep as it is.
    assert!(depth(0.25 * DX) > 3.0, "{}", depth(0.25 * DX));
    assert!(field.depth_at([0.01, top() - 2.5 * DX, 0.01]) > 2.0);
    assert_eq!(field.velocity_at([0.5, 0.1, 0.125]), Some([0.0; 3]));
    assert_eq!(field.velocity_at([0.5, 0.45, 0.125]), None);
    assert!(LiquidField::new(&FlipFrame::default(), [TANK.min, TANK.max], None).is_none());
}

/// Under a narrow band the deep liquid is voxels, not particles: the
/// grid takes them as full voxels with their own velocity.
#[test]
fn the_voxels_under_a_narrow_band_are_liquid_too() {
    let mut banded = pool();
    // The pool's lower half as deep voxels, flowing along +X.
    let keep: Vec<bool> = banded.positions.iter().map(|p| p[1] > 3.0 * DX).collect();
    let mut at = 0;
    banded.positions.retain(|_| {
        at += 1;
        keep[at - 1]
    });
    banded.ids.truncate(banded.positions.len());
    banded.velocities.truncate(banded.positions.len());
    banded.grid_size = [24, 12, 6];
    for z in 0..6u32 {
        for y in 0..3u32 {
            for x in 0..24u32 {
                banded.interior.push(InteriorCell {
                    cell: x + 24 * (y + 12 * z),
                    depth: (6 - y) as u16,
                    velocity: [0.5, 0.0, 0.0],
                });
            }
        }
    }
    let whole = LiquidField::new(&pool(), [TANK.min, TANK.max], None).unwrap();
    let field = LiquidField::new(&banded, [TANK.min, TANK.max], None).unwrap();
    for y in [0.5, 1.5, 2.5, 3.5, 5.5, 6.5] {
        let p = [0.5, y * DX, 0.125];
        assert_eq!(field.depth_at(p), whole.depth_at(p), "{y} voxels up");
    }
    assert_eq!(
        field.velocity_at([0.5, 1.5 * DX, 0.125]),
        Some([0.5, 0.0, 0.0])
    );
    assert_eq!(field.velocity_at([0.5, 4.5 * DX, 0.125]), Some([0.0; 3]));
}

#[test]
fn liquid_at_rest_makes_no_whitewater() {
    let mut desc = tank();
    desc.fills.push(block_fill([0.0; 3], [1.0, 0.25, 0.25]));
    let sim = run(scene(desc, 13), 13);
    let mut state = WhitewaterFrame::default();
    for frame in 2..=13 {
        let water = liquid(&sim, frame);
        let made = &WhitewaterDesc::default();
        whitewater_step(made, &water, &WORLD, DT, frame, &mut state);
    }
    assert!(state.is_empty(), "{} particles", state.len());
}

/// The pool's two halves run into each other: air is trapped where
/// they meet, and nowhere else.
#[test]
fn liquid_that_runs_into_itself_traps_air_where_it_meets() {
    let mut closing = pool();
    for (p, v) in closing.positions.iter().zip(&mut closing.velocities) {
        *v = [if p[0] < 0.5 { 2.0 } else { -2.0 }, 0.0, 0.0];
    }
    let made = |desc: WhitewaterDesc| {
        let mut state = WhitewaterFrame::default();
        whitewater_step(&desc, &closing, &WORLD, DT, 2, &mut state);
        state
    };
    let state = made(WhitewaterDesc::default());
    assert!(state.len() > 100, "{}", state.len());
    // Made in the voxels at the seam, and up to a frame along their way.
    let reach = 2.0 * DX + 2.0 * DT;
    for p in &state.positions {
        assert!((p[0] - 0.5).abs() <= reach, "{p:?}");
        assert!(p[1] >= 0.0 && p[1] <= top() + 1.0e-4, "{p:?}");
    }
    assert!(state.velocities.iter().all(|v| v[0].abs() <= 2.0));
    assert!(state.lifetimes.iter().all(|&l| (1.0..=4.0).contains(&l)));
    // Too slow to count, or no rate for trapped air: none.
    let slow = WhitewaterDesc {
        speed_range: [5.0, 10.0],
        ..WhitewaterDesc::default()
    };
    assert!(made(slow).is_empty());
    let crests_only = WhitewaterDesc {
        trapped_air_rate: 0.0,
        ..WhitewaterDesc::default()
    };
    assert!(made(crests_only).is_empty());
    // Twice the rate, about twice as many.
    let double = WhitewaterDesc {
        trapped_air_rate: 400.0,
        ..WhitewaterDesc::default()
    };
    let ratio = made(double).len() as f32 / state.len() as f32;
    assert!((1.8..=2.2).contains(&ratio), "{ratio}");
}

/// A hump of water that rises: its crest makes whitewater, the flat
/// water around it none.
#[test]
fn a_rising_crest_makes_whitewater() {
    let mut hump = pool();
    let at = |i: usize| (i as f32 + 0.5) * 0.5 * DX;
    // A ridge along Z, two voxels wide and three high, on the pool.
    for z in 0..12 {
        for y in 2 * DEEP..2 * DEEP + 6 {
            for x in 22..26 {
                hump.push([at(x), at(y), at(z)], [0.0; 3], None);
            }
        }
    }
    for (p, v) in hump.positions.iter().zip(&mut hump.velocities) {
        if p[1] > top() {
            *v = [0.0, 2.0, 0.0];
        }
    }
    let desc = WhitewaterDesc {
        trapped_air_rate: 0.0,
        ..WhitewaterDesc::default()
    };
    let mut state = WhitewaterFrame::default();
    whitewater_step(&desc, &hump, &WORLD, DT, 2, &mut state);
    assert!(state.len() > 20, "{}", state.len());
    for p in &state.positions {
        assert!(p[1] > top() && (p[0] - 0.5).abs() < 2.0 * DX, "{p:?}");
    }
    // The same ridge sinking makes none: it doesn't move outward.
    for v in &mut hump.velocities {
        v[1] = -v[1];
    }
    let mut state = WhitewaterFrame::default();
    whitewater_step(&desc, &hump, &WORLD, DT, 2, &mut state);
    assert!(state.is_empty(), "{}", state.len());
}

#[test]
fn a_dam_break_makes_whitewater_of_every_kind() {
    let frames = over_dam(&WhitewaterDesc::default(), 30);
    let seen = |kind| frames.iter().map(|f| f.count(kind)).max().unwrap();
    let (spray, foam, bubbles) = (
        seen(WhitewaterKind::Spray),
        seen(WhitewaterKind::Foam),
        seen(WhitewaterKind::Bubble),
    );
    assert!(
        spray >= 5 && foam >= 5 && bubbles >= 5,
        "{spray} {foam} {bubbles}"
    );
    // Nothing before the column has fallen far enough to move fast.
    assert!(frames[0].is_empty(), "{}", frames[0].len());
    let end = frames.last().unwrap();
    // In id order, every list as long as the others, all in the tank.
    assert!(end.ids.windows(2).all(|w| w[0] < w[1]));
    assert_eq!(
        end.next_id as usize,
        frames
            .iter()
            .map(|f| f.ids.last().map_or(0, |&i| i + 1))
            .max()
            .unwrap() as usize
    );
    let n = end.len();
    assert_eq!(
        [
            end.positions.len(),
            end.velocities.len(),
            end.kinds.len(),
            end.lifetimes.len()
        ],
        [n; 4]
    );
    for p in &end.positions {
        assert!(
            (0..3).all(|a| p[a] >= TANK.min[a] && p[a] <= TANK.max[a]),
            "{p:?}"
        );
    }
}

#[test]
fn spray_falls_and_lands_as_foam_that_rides_and_goes() {
    let start = [0.5, top() + 0.1, 0.125];
    let mut state = one(start, [0.0; 3], 0.5);
    over_pool(&mut state, 2..3);
    assert_eq!(state.kinds, [WhitewaterKind::Spray]);
    // One frame of free fall, less the little the air takes.
    let fell = start[1] - state.positions[0][1];
    let free = 0.5 * 9.81 * DT * DT;
    assert!(fell > 0.9 * free && fell < 1.4 * free, "{fell} of {free}");
    assert_eq!(state.lifetimes, [0.5], "only foam ages");
    // 0.1 m takes 0.14 s: by frame 8 it is on the water, and stays there.
    over_pool(&mut state, 3..8);
    assert_eq!(state.kinds, [WhitewaterKind::Foam]);
    let y = state.positions[0][1];
    assert!((y - top()).abs() < DX, "{y} at a surface of {}", top());
    assert_eq!(state.velocities, [[0.0; 3]]);
    // Half a second later the foam is gone.
    over_pool(&mut state, 8..22);
    assert!(state.is_empty());
}

#[test]
fn a_bubble_rises_and_turns_to_foam() {
    let start = [0.5, 1.5 * DX, 0.125];
    let mut state = one(start, [0.0; 3], 100.0);
    over_pool(&mut state, 2..3);
    assert_eq!(state.kinds, [WhitewaterKind::Bubble]);
    let rose = state.positions[0][1] - start[1];
    assert!(rose > 0.0, "{rose}");
    assert_eq!(state.lifetimes, [100.0], "only foam ages");
    over_pool(&mut state, 3..40);
    assert_eq!(state.kinds, [WhitewaterKind::Foam]);
    let y = state.positions[0][1];
    assert!((y - top()).abs() < DX, "{y} at a surface of {}", top());
    assert!(state.lifetimes[0] < 100.0);
}

#[test]
fn spray_is_gone_at_a_wall_and_foam_only_through_an_open_one() {
    let mut state = one([0.5, 0.3, 0.125], [0.0, 30.0, 0.0], 10.0);
    over_pool(&mut state, 2..3);
    assert!(state.is_empty(), "spray at the tank's lid");
    assert_eq!(state.next_id, 1);
    // Foam the liquid carries into a wall: the pool flows towards +X.
    let mut flowing = pool();
    flowing.velocities.fill([2.0, 0.0, 0.0]);
    let desc = WhitewaterDesc {
        trapped_air_rate: 0.0,
        wave_crest_rate: 0.0,
        ..WhitewaterDesc::default()
    };
    let at_the_wall = |domain: WhitewaterDomain| {
        let mut state = one([0.95, top() - 0.25 * DX, 0.125], [0.0; 3], 10.0);
        let world = WhitewaterWorld::new(domain, GRAVITY);
        for frame in 2..5 {
            whitewater_step(&desc, &flowing, &world, DT, frame, &mut state);
        }
        state
    };
    let kept = at_the_wall(TANK);
    assert_eq!(kept.kinds, [WhitewaterKind::Foam]);
    assert_eq!(kept.positions[0][0], 1.0, "held at the closed wall");
    let mut open = TANK;
    open.closed_walls[1] = false;
    assert!(at_the_wall(open).is_empty());
}

/// A block on the tank's floor, across the tank and up through the
/// pool's surface.
fn block(p: Vec3) -> bool {
    (0.35..=0.6).contains(&p[0]) && p[1] <= 0.4
}

/// The pool around the block, moving at `velocity(x)` along +X.
fn pool_around_the_block(velocity: impl Fn(f32) -> f32) -> FlipFrame {
    let whole = pool();
    let mut frame = FlipFrame {
        voxel_size: whole.voxel_size,
        particle_volume: whole.particle_volume,
        ..FlipFrame::default()
    };
    for &p in whole.positions.iter().filter(|p| !block(**p)) {
        frame.push(p, [velocity(p[0]), 0.0, 0.0], None);
    }
    frame
}

/// The tank with the block in it.
fn around_the_block<'a>(bodies: &'a WhitewaterBodies<'a>) -> WhitewaterWorld<'a> {
    WhitewaterWorld {
        bodies: Some(bodies),
        push: None,
        crosses: None,
        forces: None,
        ..WORLD
    }
}

/// Without the bodies the gap a body leaves in the liquid reads as air,
/// and the liquid beside it as a surface that makes whitewater.
#[test]
fn liquid_against_a_body_is_not_at_a_surface() {
    let water = pool_around_the_block(|_| 0.0);
    let bounds = [TANK.min, TANK.max];
    // In the last voxel of water before the block, deep in the pool.
    let beside = [7.5 * DX, top() - 3.5 * DX, 0.125];
    let open = LiquidField::new(&water, bounds, None).unwrap();
    assert!(open.depth_at(beside) < 2.0, "{}", open.depth_at(beside));
    let field = LiquidField::new(&water, bounds, Some(&block)).unwrap();
    assert!((field.depth_at(beside) - 3.5).abs() < 0.05);
    // The surface itself is where it was.
    assert!(field.depth_at([7.5 * DX, top(), 0.125]).abs() < 0.05);
    // What the frame has of liquid in the block doesn't count.
    let mut full = pool();
    full.velocities.fill([1.0, 0.0, 0.0]);
    let field = LiquidField::new(&full, bounds, Some(&block)).unwrap();
    assert_eq!(field.velocity_at([0.5, 0.1, 0.125]), None);
    assert!((field.depth_at(beside) - 3.5).abs() < 0.05);
}

#[test]
fn spray_is_gone_at_a_body_and_foam_stays_before_it() {
    let desc = WhitewaterDesc {
        trapped_air_rate: 0.0,
        wave_crest_rate: 0.0,
        ..WhitewaterDesc::default()
    };
    let flowing = pool_around_the_block(|_| 2.0);
    let after = |world: &WhitewaterWorld<'_>, mut state: WhitewaterFrame, frames: i32| {
        for frame in 2..2 + frames {
            whitewater_step(&desc, &flowing, world, DT, frame, &mut state);
        }
        state
    };
    let with_block = around_the_block(&block);
    // Spray that flies at the block above the water.
    let spray = || one([0.25, 0.35, 0.125], [3.0, 0.0, 0.0], 10.0);
    assert_eq!(after(&WORLD, spray(), 1).len(), 1);
    assert!(after(&with_block, spray(), 1).is_empty());
    // Foam the water carries to the block.
    let foam = || one([0.2, top() - 0.25 * DX, 0.125], [0.0; 3], 10.0);
    let free = after(&WORLD, foam(), 3);
    assert!(free.positions[0][0] > 0.4, "{:?}", free.positions);
    let held = after(&with_block, foam(), 3);
    assert_eq!(held.kinds, [WhitewaterKind::Foam]);
    let x = held.positions[0][0];
    assert!(x > 0.3 && x < 0.35, "{x}");
    // What a body has moved over is gone: in the middle of it, and at
    // its very face, where the water beside it still carries a bubble.
    let under = one([0.5, top() - 0.25 * DX, 0.125], [0.0; 3], 10.0);
    assert!(after(&with_block, under, 1).is_empty());
    let at_the_face = one([0.352, top() - 3.0 * DX, 0.125], [0.0; 3], 10.0);
    assert!(after(&with_block, at_the_face, 1).is_empty());
}

/// Fast water that runs into slow water before the block: whitewater is
/// made up to a frame along the fast water's way, and none in the block.
#[test]
fn none_is_made_in_a_body() {
    let meeting = pool_around_the_block(|x| if x < 0.25 { 4.0 } else { 0.0 });
    let made = |world: &WhitewaterWorld<'_>| {
        let mut state = WhitewaterFrame::default();
        whitewater_step(
            &WhitewaterDesc::default(),
            &meeting,
            world,
            DT,
            2,
            &mut state,
        );
        state
    };
    let free = made(&WORLD);
    let in_block = |state: &WhitewaterFrame| state.positions.iter().filter(|p| block(**p)).count();
    assert!(
        in_block(&free) > 10,
        "{} of {}",
        in_block(&free),
        free.len()
    );
    let kept = made(&around_the_block(&block));
    assert_eq!(in_block(&kept), 0);
    assert!(kept.len() > 100, "{}", kept.len());
    // The ids stay without gaps.
    assert_eq!(kept.next_id, kept.len() as u64);
}

/// Liquid that runs at the +X wall and meets a voxel of still liquid
/// before it: what is made where they meet goes along the liquid's way,
/// and that ends past the wall for much of it.
#[test]
fn what_is_made_on_its_way_past_a_wall_does_what_a_moved_one_does() {
    let mut running = pool();
    for (p, v) in running.positions.iter().zip(&mut running.velocities) {
        *v = [if p[0] < TANK.max[0] - DX { 4.0 } else { 0.0 }, 0.0, 0.0];
    }
    let made = |closed: bool| {
        let domain = WhitewaterDomain {
            closed_walls: [true, closed, true, true, true, true],
            ..TANK
        };
        let world = WhitewaterWorld::new(domain, GRAVITY);
        let mut state = WhitewaterFrame::default();
        let desc = WhitewaterDesc::default();
        whitewater_step(&desc, &running, &world, DT, 2, &mut state);
        state
    };
    // A closed wall: foam and bubbles stay at it, none is past it.
    let closed = made(true);
    let wall = TANK.max[0];
    let mut held = 0;
    for ((p, v), kind) in closed
        .positions
        .iter()
        .zip(&closed.velocities)
        .zip(&closed.kinds)
    {
        assert!(p[0] <= wall, "{p:?}");
        if p[0] == wall {
            assert_eq!(v[0], 0.0);
            assert_ne!(*kind, WhitewaterKind::Spray);
            held += 1;
        }
    }
    assert!(held > 10, "{held} of {}", closed.len());
    // An open one: those are gone, the others are the same.
    let open = made(false);
    assert!(open.positions.iter().all(|p| p[0] < wall));
    assert_eq!(open.len(), closed.len() - held);
    assert_eq!(open.next_id, open.len() as u64);
}

#[test]
fn no_more_particles_are_made_than_the_most_allowed() {
    let few = WhitewaterDesc {
        max_particles: 40,
        ..WhitewaterDesc::default()
    };
    let frames = over_dam(&few, 24);
    assert!(frames.iter().all(|f| f.len() <= 40));
    assert_eq!(frames.iter().map(WhitewaterFrame::len).max(), Some(40));
}

#[test]
fn reruns_are_the_same_on_one_thread_and_on_many() {
    let desc = WhitewaterDesc::default();
    let many = over_dam(&desc, 24);
    assert_eq!(many, over_dam(&desc, 24));
    let one = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap()
        .install(|| over_dam(&desc, 24));
    assert_eq!(many, one);
    // Another seed is another whitewater.
    let other = WhitewaterDesc { seed: 7, ..desc };
    assert_ne!(many, over_dam(&other, 24));
}

/// Not a test: how much whitewater a dam break makes, frame by frame.
#[test]
#[ignore]
fn whitewater_probe() {
    let frames = over_dam(&WhitewaterDesc::default(), 36);
    for (i, f) in frames.iter().enumerate() {
        println!(
            "frame {}: {} spray, {} foam, {} bubbles",
            i + 2,
            f.count(WhitewaterKind::Spray),
            f.count(WhitewaterKind::Foam),
            f.count(WhitewaterKind::Bubble)
        );
    }
}
