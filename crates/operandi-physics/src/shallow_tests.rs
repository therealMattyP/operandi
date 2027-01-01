//! Shallow water on its own (shallow_world.rs, shallow_grid.rs): a lake at
//! rest stays at rest over uneven ground, a closed domain keeps its water,
//! a dam break runs out about as fast as the exact solution says, water
//! runs down a slope and pools, an open side lets it out, sources and
//! drains add and take what they say, rain and soak likewise, the ground
//! comes from the static bodies, and a body moving through the water
//! makes waves.

use crate::abort::Abort;
use crate::results::{BodyState, FrameState};
use crate::shallow::*;
use crate::shallow_world::ShallowWorld;
use crate::shape_cache::ShapeCache;
use crate::test_scenes::*;
use crate::*;

const POOL: ShallowId = ShallowId(500);

/// Ground only (a static box with its top at y = 0) and `extra` bodies.
fn setup_with(extra: Vec<(BodyDesc, ColliderDesc)>) -> SimSetup {
    let mut setup = falling_cubes(0, 48);
    for (b, c) in extra {
        setup.bodies.push(b);
        setup.colliders.push(c);
    }
    setup
}

/// A static box centred at `at` with half extents `half`.
fn block(id: u64, at: Vec3, half: Vec3) -> (BodyDesc, ColliderDesc) {
    let b = body(id, BodyKind::Static, at);
    (
        b,
        collider(BodyId(id), ColliderShape::Box { half_extents: half }),
    )
}

/// A 2 m × 2 m domain over the ground, `cell` metres a cell.
fn pool(cell: f32) -> ShallowDesc {
    ShallowDesc::new(POOL, [-1.0, -0.5, -1.0], [1.0, 1.0, 1.0], cell)
}

/// The bodies of `setup` where they start.
fn start_state(setup: &SimSetup) -> FrameState {
    let bodies = (setup.bodies.iter())
        .map(|b| BodyState {
            id: b.id,
            pose: b.start_pose,
            velocity: b.start_velocity,
            asleep: false,
        })
        .collect();
    FrameState {
        frame: setup.settings.frame_start,
        bodies,
        broken: Vec::new(),
        flips: Vec::new(),
        particles: Vec::new(),
        cloths: Vec::new(),
        mpms: Vec::new(),
        smokes: Vec::new(),
        whitewaters: Vec::new(),
        shapes: Vec::new(),
        body_values: Default::default(),
        constraint_values: Default::default(),
        worlds: Vec::new(),
    }
}

/// `desc` over `setup` run for `frames` frames with the bodies where they
/// start; every frame's water.
fn run(desc: ShallowDesc, setup: &SimSetup, frames: i32) -> Vec<ShallowFrame> {
    let mut world = ShallowWorld::new(&[desc], setup, &mut ShapeCache::default())
        .unwrap()
        .unwrap();
    let bodies = start_state(setup);
    let mut state = world.start(&bodies);
    let mut out = vec![state[0].clone()];
    for frame in 2..=frames + 1 {
        world.step(
            &mut state,
            (&bodies, &bodies),
            Vec::new(),
            frame,
            &Abort::never(),
        );
        out.push(state[0].clone());
    }
    out
}

fn fastest(f: &ShallowFrame) -> f32 {
    f.u.iter().chain(&f.w).fold(0.0f32, |m, v| m.max(v.abs()))
}

#[test]
fn a_lake_at_rest_stays_at_rest_over_uneven_ground() {
    let setup = setup_with(vec![
        block(2, [0.3, 0.1, 0.0], [0.2, 0.1, 0.4]),
        block(3, [-0.4, 0.2, 0.3], [0.1, 0.2, 0.1]),
    ]);
    let mut desc = pool(0.05);
    desc.fills.push(ShallowFill {
        min: [-1.0, -1.0],
        max: [1.0, 1.0],
        level: 0.3,
        velocity: [0.0; 2],
    });
    let frames = run(desc, &setup, 24);
    let last = frames.last().unwrap();
    assert!(fastest(last) < 1.0e-4, "the lake moved: {}", fastest(last));
    // The surface is flat at the level, the block poking out stays dry.
    for (c, &h) in last.depth.iter().enumerate() {
        if h > 0.0 {
            assert!(
                (last.surface[c] - 0.3).abs() < 1.0e-4,
                "surface {}",
                last.surface[c]
            );
        }
    }
    let top = last.cell_at(-0.4, 0.3).unwrap();
    assert_eq!(last.depth[top], 0.0, "the block's top is out of the water");
}

#[test]
fn a_closed_domain_keeps_its_water() {
    let setup = setup_with(vec![block(2, [0.0, 0.05, 0.0], [0.3, 0.05, 0.3])]);
    let mut desc = pool(0.04);
    desc.fills.push(ShallowFill {
        min: [-1.0, -1.0],
        max: [-0.2, 1.0],
        level: 0.4,
        velocity: [0.0; 2],
    });
    let frames = run(desc, &setup, 36);
    let start = frames[0].volume();
    for f in &frames {
        let rel = (f.volume() - start).abs() / start;
        assert!(rel < 1.0e-4, "volume changed by {rel}");
        assert!(f.depth.iter().all(|&h| h >= 0.0 && h.is_finite()));
    }
    assert!(fastest(&frames[6]) > 0.5, "the dam ran");
}

#[test]
fn a_dam_break_over_dry_ground_runs_out_like_ritter_says() {
    // A long channel: water 0.2 m deep on the left half, dry on the
    // right, no friction. Ritter's front runs at 2 √(g h0).
    let setup = setup_with(Vec::new());
    let mut desc = ShallowDesc::new(POOL, [-4.0, -0.5, -0.1], [4.0, 1.0, 0.1], 0.02);
    desc.roughness = 0.0;
    desc.fills.push(ShallowFill {
        min: [-4.0, -1.0],
        max: [0.0, 1.0],
        level: 0.2,
        velocity: [0.0; 2],
    });
    let frames = run(desc, &setup, 12);
    let at = &frames[12];
    let t = 12.0 / 24.0;
    let front_exact = 2.0 * (9.81f32 * 0.2).sqrt() * t;
    // Where the water thins out to a millimetre.
    let row: Vec<f32> = (0..at.nx as usize).map(|i| at.depth[i]).collect();
    let last_wet = row.iter().rposition(|&h| h > 1.0e-3).unwrap();
    let front = at.corner[0] + (last_wet as f32 + 0.5) * at.cell;
    assert!(
        front > 0.6 * front_exact && front < 1.1 * front_exact,
        "front at {front} m, Ritter {front_exact} m"
    );
    // The depth at the dam is 4/9 of the start's (Ritter).
    let dam = at.cell_at(0.0, 0.0).unwrap();
    let h = at.depth[dam];
    assert!((h - 0.2 * 4.0 / 9.0).abs() < 0.02, "depth at the dam {h}");
}

#[test]
fn water_runs_down_a_slope_and_pools_at_the_bottom() {
    // A ramp from the left (high) down to the right, then a wall.
    let ramp = body(2, BodyKind::Static, [0.0, 0.0, 0.0]);
    let points: Vec<Vec3> = vec![
        [-1.0, 0.5, -1.0],
        [-1.0, 0.5, 1.0],
        [1.0, 0.0, -1.0],
        [1.0, 0.0, 1.0],
        [-1.0, -0.1, -1.0],
        [-1.0, -0.1, 1.0],
        [1.0, -0.1, -1.0],
        [1.0, -0.1, 1.0],
    ];
    let shape = ColliderShape::ConvexHull { points };
    let setup = setup_with(vec![(ramp, collider(BodyId(2), shape))]);
    let mut desc = pool(0.05);
    desc.fills.push(ShallowFill {
        min: [-1.0, -1.0],
        max: [-0.6, 1.0],
        level: 0.5,
        velocity: [0.0; 2],
    });
    let frames = run(desc, &setup, 72);
    let last = frames.last().unwrap();
    let high = last.cell_at(-0.8, 0.0).unwrap();
    let low = last.cell_at(0.9, 0.0).unwrap();
    assert!(
        last.depth[high] < 2.0e-3,
        "the top ran off: {}",
        last.depth[high]
    );
    assert!(
        last.depth[low] > 5.0e-3,
        "it pooled at the bottom: {}",
        last.depth[low]
    );
    let rel = (last.volume() - frames[0].volume()).abs() / frames[0].volume();
    assert!(rel < 1.0e-4, "volume changed by {rel}");
}

#[test]
fn an_open_side_lets_water_out() {
    let setup = setup_with(Vec::new());
    let mut desc = pool(0.05);
    desc.open_sides.max_x = true;
    desc.fills.push(ShallowFill {
        min: [-1.0, -1.0],
        max: [1.0, 1.0],
        level: 0.1,
        velocity: [0.5, 0.0],
    });
    let frames = run(desc.clone(), &setup, 96);
    let (start, end) = (frames[0].volume(), frames.last().unwrap().volume());
    assert!(end < 0.5 * start, "kept {end} of {start} m³");
    // Out of the open side only: the closed ones hold.
    desc.open_sides = ShallowSides::default();
    let frames = run(desc, &setup, 24);
    let rel = (frames.last().unwrap().volume() - start).abs() / start;
    assert!(rel < 1.0e-4, "closed, it changed by {rel}");
}

#[test]
fn a_source_adds_and_a_drain_takes_what_they_say() {
    let setup = setup_with(Vec::new());
    let mut desc = pool(0.05);
    desc.sources.push(ShallowSource {
        position: [0.2, 0.0, 0.1],
        radius: 0.15,
        rate: 0.002,
        velocity: [0.0; 2],
        frames: Some([2, 25]),
        track: Vec::new(),
        track_first: 0,
        body: None,
        offset: [0.0; 3],
    });
    let frames = run(desc.clone(), &setup, 24);
    let added = frames.last().unwrap().volume();
    let expected = 0.002 * 24.0 / 24.0;
    assert!(
        (added - expected).abs() < 1.0e-5,
        "added {added} m³, not {expected}"
    );
    // A drain where it ran takes it out again, and never more than there is.
    desc.fills.push(ShallowFill {
        min: [-1.0, -1.0],
        max: [1.0, 1.0],
        level: 0.05,
        velocity: [0.0; 2],
    });
    desc.sources[0].rate = -1.0;
    desc.sources[0].frames = None;
    let frames = run(desc, &setup, 48);
    let last = frames.last().unwrap();
    assert!(last.depth.iter().all(|&h| h >= 0.0));
    assert!(
        last.volume() < frames[0].volume() * 0.95,
        "it drains: {} of {}",
        last.volume(),
        frames[0].volume()
    );
    let over = last.cell_at(0.2, 0.1).unwrap();
    assert!(
        last.depth[over] < 1.0e-3,
        "the drain is all but dry: {}",
        last.depth[over]
    );
}

#[test]
fn rain_falls_and_soaks_away() {
    let setup = setup_with(Vec::new());
    let mut desc = pool(0.1);
    desc.rain = 0.01;
    let frames = run(desc.clone(), &setup, 24);
    let h = frames.last().unwrap().depth[0];
    assert!((h - 0.01).abs() < 1.0e-5, "a second of rain: {h} m");
    desc.soak = 0.02;
    let frames = run(desc, &setup, 24);
    assert!(
        frames.last().unwrap().volume() == 0.0,
        "it soaks faster than it rains"
    );
}

#[test]
fn the_ground_is_the_static_bodies_seen_from_above() {
    let setup = setup_with(vec![block(2, [0.5, 0.25, 0.5], [0.2, 0.25, 0.2])]);
    let world = ShallowWorld::new(&[pool(0.1)], &setup, &mut ShapeCache::default())
        .unwrap()
        .unwrap();
    let run = &world.runs[0];
    let at = |x: f32, z: f32| {
        let f = run.filled();
        run.bed[f.cell_at(x, z).unwrap()]
    };
    assert!(
        (at(0.5, 0.5) - 0.5).abs() < 1.0e-4,
        "on the block: {}",
        at(0.5, 0.5)
    );
    assert!(
        at(-0.5, -0.5).abs() < 1.0e-4,
        "on the ground: {}",
        at(-0.5, -0.5)
    );
    // Only the listed ground: without the block it is the floor.
    let mut desc = pool(0.1);
    desc.ground = vec![GROUND_ID];
    let world = ShallowWorld::new(&[desc], &setup, &mut ShapeCache::default())
        .unwrap()
        .unwrap();
    let f = world.runs[0].filled();
    assert!(world.runs[0].bed[f.cell_at(0.5, 0.5).unwrap()].abs() < 1.0e-4);
}

#[test]
fn a_body_moving_through_the_water_makes_waves() {
    // A kinematic post moving along X through still water.
    let post = body(2, BodyKind::Kinematic, [-0.6, 0.2, 0.0]);
    let shape = ColliderShape::Box {
        half_extents: [0.05, 0.3, 0.05],
    };
    let setup = setup_with(vec![(post, collider(BodyId(2), shape))]);
    let mut desc = pool(0.025);
    desc.fills.push(ShallowFill {
        min: [-1.0, -1.0],
        max: [1.0, 1.0],
        level: 0.1,
        velocity: [0.0; 2],
    });
    let mut world = ShallowWorld::new(&[desc], &setup, &mut ShapeCache::default())
        .unwrap()
        .unwrap();
    let mut before = start_state(&setup);
    let mut state = world.start(&before);
    let start_volume = state[0].volume();
    let speed = 1.0;
    for frame in 2..=25 {
        let mut now = before.clone();
        now.frame = frame;
        let post = now.bodies.iter_mut().find(|b| b.id == BodyId(2)).unwrap();
        post.pose.position[0] += speed / 24.0;
        post.velocity.linear = [speed, 0.0, 0.0];
        world.step(
            &mut state,
            (&before, &now),
            Vec::new(),
            frame,
            &Abort::never(),
        );
        before = now;
    }
    let f = &state[0];
    let rise = f
        .surface
        .iter()
        .zip(&f.depth)
        .filter(|(_, h)| **h > 0.0)
        .fold(0.0f32, |m, (s, _)| m.max(s - 0.1));
    assert!(rise > 0.005, "a bow wave: {rise} m");
    assert!(fastest(f) > 0.05, "the water moves: {}", fastest(f));
    let rel = (f.volume() - start_volume).abs() / start_volume;
    assert!(rel < 1.0e-4, "volume changed by {rel}");
    // Where the post has been the water is back.
    let behind = f.cell_at(-0.5, 0.0).unwrap();
    assert!(
        f.depth[behind] > 0.03,
        "behind the post: {}",
        f.depth[behind]
    );
}

#[test]
fn the_surface_mesh_faces_up_and_meets_the_ground_at_the_shore() {
    let setup = setup_with(vec![block(2, [0.5, 0.25, 0.0], [0.5, 0.25, 1.0])]);
    let mut desc = pool(0.1);
    desc.fills.push(ShallowFill {
        min: [-1.0, -1.0],
        max: [1.0, 1.0],
        level: 0.2,
        velocity: [0.0; 2],
    });
    let frame = run(desc, &setup, 0).remove(0);
    let mesh = frame.surface_mesh();
    assert!(!mesh.triangles.is_empty());
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
        let (e1, e2) = (
            [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
            [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
        );
        let ny = e1[2] * e2[0] - e1[0] * e2[2];
        assert!(ny > 0.0, "a triangle faces down");
    }
    // Wet points are at the level; dry ones under the block's top.
    for (p, h) in mesh.positions.iter().zip(&mesh.depth) {
        if *h > 0.0 {
            assert!((p[1] - 0.2).abs() < 1.0e-4);
        } else {
            assert!(p[1] < 0.5, "a dry point shows over the ground: {p:?}");
        }
    }
    // Nothing over the dry block away from the shore.
    assert!(mesh.positions.iter().all(|p| p[0] < 0.2));
}

/// Writes frames of a river running down a hilly terrain mesh to
/// `$SHALLOW_DUMP` for a look (not a check).
#[test]
#[ignore]
fn terrain_probe() {
    let Ok(dir) = std::env::var("SHALLOW_DUMP") else {
        return;
    };
    // A height field mesh: two hills and a valley running down along X.
    let n = 80usize;
    let size = 4.0f32;
    let height = |x: f32, z: f32| {
        let valley = 0.35 * (z / 1.2).powi(2);
        let slope = -0.12 * x;
        let hill = 0.5 * (-((x - 0.6).powi(2) + (z + 0.9).powi(2)) / 0.3).exp()
            + 0.4 * (-((x + 0.8).powi(2) + (z - 1.1).powi(2)) / 0.25).exp();
        let bump = 0.25 * (-((x - 0.2).powi(2) + (z - 0.1).powi(2)) / 0.05).exp();
        valley + slope + hill + bump + 0.6
    };
    let mut points = Vec::new();
    for j in 0..=n {
        for i in 0..=n {
            let (x, z) = (
                -size / 2.0 + size * i as f32 / n as f32,
                -size / 2.0 + size * j as f32 / n as f32,
            );
            points.push([x, height(x, z), z]);
        }
    }
    let mut triangles = Vec::new();
    for j in 0..n as u32 {
        for i in 0..n as u32 {
            let a = i + j * (n as u32 + 1);
            let (b, c, d) = (a + 1, a + n as u32 + 2, a + n as u32 + 1);
            triangles.push([a, c, b]);
            triangles.push([a, d, c]);
        }
    }
    let terrain = body(2, BodyKind::Static, [0.0; 3]);
    let shape = ColliderShape::TriMesh { points, triangles };
    let mut setup = setup_with(vec![(terrain, collider(BodyId(2), shape))]);
    setup.settings.frame_end = 120;
    let mut desc = ShallowDesc::new(POOL, [-2.0, -0.5, -2.0], [2.0, 2.0, 2.0], 0.02);
    desc.open_sides.max_x = true;
    desc.sources.push(ShallowSource {
        position: [-1.7, 0.0, 0.0],
        radius: 0.1,
        rate: 0.01,
        velocity: [0.0; 2],
        frames: None,
        track: Vec::new(),
        track_first: 0,
        body: None,
        offset: [0.0; 3],
    });
    desc.fills.push(ShallowFill {
        min: [-2.0, -2.0],
        max: [2.0, 2.0],
        level: 0.55,
        velocity: [0.0; 2],
    });
    let world = ShallowWorld::new(&[desc.clone()], &setup, &mut ShapeCache::default())
        .unwrap()
        .unwrap();
    let bed = world.runs[0].bed.clone();
    let started = std::time::Instant::now();
    let frames = run(desc, &setup, 120);
    println!(
        "120 frames of {}x{} in {:?}",
        frames[0].nx,
        frames[0].nz,
        started.elapsed()
    );
    let mut out = Vec::new();
    let f0 = &frames[0];
    out.extend_from_slice(&(f0.nx as u32).to_le_bytes());
    out.extend_from_slice(&(f0.nz as u32).to_le_bytes());
    for v in &bed {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for k in [0usize, 24, 48, 72, 120] {
        let f = &frames[k];
        for c in 0..f.depth.len() {
            for v in [f.depth[c], f.surface[c], f.foam[c], {
                let [u, w] = f.velocity_at(c);
                (u * u + w * w).sqrt()
            }] {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
    }
    std::fs::write(format!("{dir}/terrain.bin"), out).unwrap();
}

#[test]
fn a_linked_item_pours_from_its_mesh_s_middle_and_carries_it_along() {
    use crate::solver_world::{ItemDesc, ItemPlace, Link, Mesh};
    let setup = setup_with(Vec::new());
    // Geometry built 2 m off the item's origin, which moves 1 m in X.
    let mesh = Mesh {
        positions: vec![[1.9, 0.4, 0.9], [2.1, 0.6, 1.1]],
        ..Mesh::default()
    };
    let pose = |x: f32| Pose {
        position: [x, 0.0, 0.0],
        rotation: [0.0, 0.0, 0.0, 1.0],
    };
    let item = ItemDesc {
        settings: ShallowSettings::default(),
        item: ItemPlace {
            bounds: [[-3.0, 0.0, -3.0], [3.0, 1.0, 3.0]],
            ..ItemPlace::default()
        },
        mesh: None,
        links: vec![Link {
            item: 7,
            body: None,
            first_frame: 1,
            poses: vec![pose(0.0), pose(1.0)],
            mesh: Some(mesh),
        }],
        extra: serde_json::Value::Null,
    };
    let desc = crate::shallow_item::desc_of(1, &item, &setup);
    let source = &desc.sources[0];
    assert_eq!(source.position, [2.0, 0.5, 1.0]);
    assert_eq!(source.centre_at(1), [2.0, 0.5, 1.0]);
    assert_eq!(source.centre_at(2), [3.0, 0.5, 1.0]);
}

#[test]
fn a_source_on_a_body_pours_where_the_body_is() {
    // A kinematic can, high over a dry floor, that moves 0.8 m along X.
    let can = body(2, BodyKind::Kinematic, [-0.4, 0.8, 0.0]);
    let shape = ColliderShape::Box {
        half_extents: [0.05; 3],
    };
    let setup = setup_with(vec![(can, collider(BodyId(2), shape))]);
    let mut desc = pool(0.05);
    desc.sources.push(ShallowSource {
        position: [-0.4, 0.8, 0.0],
        radius: 0.05,
        rate: 0.001,
        velocity: [0.0; 2],
        frames: None,
        track: Vec::new(),
        track_first: 0,
        body: Some(BodyId(2)),
        offset: [0.0; 3],
    });
    let mut world = ShallowWorld::new(&[desc], &setup, &mut ShapeCache::default())
        .unwrap()
        .unwrap();
    let mut before = start_state(&setup);
    let mut state = world.start(&before);
    for frame in 2..=25 {
        let mut now = before.clone();
        now.frame = frame;
        let can = now.bodies.iter_mut().find(|b| b.id == BodyId(2)).unwrap();
        can.pose.position[0] += 0.8 / 24.0;
        world.step(
            &mut state,
            (&before, &now),
            Vec::new(),
            frame,
            &Abort::never(),
        );
        before = now;
    }
    // Water lies along its way, and the last of it where it ended up.
    let f = &state[0];
    let at = |x: f32| f.depth[f.cell_at(x, 0.0).unwrap()];
    assert!(
        at(0.4) > at(-0.4),
        "deepest where the can ends: {} against {} where it began",
        at(0.4),
        at(-0.4)
    );
    assert!(at(-0.4) > 0.0 && at(0.0) > 0.0, "and along its way");
}

#[test]
fn a_kinematic_ground_body_moves_the_ground_and_the_water_rides_it() {
    // A plate listed as ground, under half the pool, rising 0.2 m.
    let plate = body(2, BodyKind::Kinematic, [0.5, -0.05, 0.0]);
    let shape = ColliderShape::Box {
        half_extents: [0.5, 0.05, 1.0],
    };
    let setup = setup_with(vec![(plate, collider(BodyId(2), shape))]);
    let mut desc = pool(0.05);
    // Listing ground leaves out what isn't listed: the floor too.
    desc.ground = (setup.bodies.iter())
        .filter(|b| b.kind == BodyKind::Static)
        .map(|b| b.id)
        .chain([BodyId(2)])
        .collect();
    desc.fills.push(ShallowFill {
        min: [-1.0, -1.0],
        max: [1.0, 1.0],
        level: 0.1,
        velocity: [0.0; 2],
    });
    let mut world = ShallowWorld::new(&[desc], &setup, &mut ShapeCache::default())
        .unwrap()
        .unwrap();
    let mut before = start_state(&setup);
    let mut state = world.start(&before);
    let volume = state[0].volume();
    let bed_at = |w: &ShallowWorld, x: f32| {
        let run = &w.runs[0];
        run.bed[state_cell(run, x)]
    };
    assert!(
        (bed_at(&world, 0.5) - 0.0).abs() < 1e-4,
        "{}",
        bed_at(&world, 0.5)
    );
    for frame in 2..=25 {
        let mut now = before.clone();
        now.frame = frame;
        let p = now.bodies.iter_mut().find(|b| b.id == BodyId(2)).unwrap();
        p.pose.position[1] += 0.2 / 24.0;
        world.step(
            &mut state,
            (&before, &now),
            Vec::new(),
            frame,
            &Abort::never(),
        );
        before = now;
    }
    assert!(
        (bed_at(&world, 0.5) - 0.2).abs() < 1e-3,
        "the plate rose: {}",
        bed_at(&world, 0.5)
    );
    assert!(
        bed_at(&world, -0.5).abs() < 1e-4,
        "the rest stays: {}",
        bed_at(&world, -0.5)
    );
    // The water is all still there; it ran off the raised half.
    let f = &state[0];
    assert!((f.volume() - volume).abs() < 1e-6 * volume.max(1.0) + 1e-6);
    let depth = |x: f32| f.depth[f.cell_at(x, 0.0).unwrap()];
    assert!(depth(-0.5) > depth(0.5), "{} {}", depth(-0.5), depth(0.5));
}

fn state_cell(run: &crate::shallow_world::ShallowRun, x: f32) -> usize {
    let i = ((x - run.corner[0]) / run.d.dx) as usize;
    i + (run.d.nz / 2) * run.d.nx
}
