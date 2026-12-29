//! A heavy cloth body resting on a light cloth (`cloth_cloth.rs`): the
//! light one carries its weight and neither blows apart (#2530).

use crate::cloth_tests::{CLOTH, grid, run, scene};
use crate::*;

const FRAMES: i32 = 96;
const TOP: u64 = CLOTH + 1;

/// A 1 m square held all round, 1 m up, light cotton, solved with VBD.
fn hammock() -> ClothDesc {
    let n = 15u32;
    let (points, triangles) = grid(n, 1.0, [0.0, 1.0, 0.0], false);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.mass_per_area = 0.3;
    desc.thickness = 0.01;
    desc.solver = ClothSolver::VBD;
    desc.pinned = (0..n * n)
        .filter(|&p| p % n == 0 || p % n == n - 1 || p / n == 0 || p / n == n - 1)
        .collect();
    desc.push_bodies = true;
    desc
}

/// A closed box `side` wide with its bottom `y` up, `n` quads a side
/// (as triangles), weighing `kg`, held round by Pressure.
fn heavy_box(side: f32, y: f32, n: u32, kg: f32) -> ClothDesc {
    let (points, triangles) = boxed([side; 3], [0.0, y + side / 2.0, 0.0], n);
    let mut desc = ClothDesc::new(ClothId(TOP), points, triangles);
    desc.mass_per_area = kg / (6.0 * side * side);
    desc.pressure = Some(1.0);
    desc.thickness = 0.01;
    desc.solver = ClothSolver::VBD;
    desc.push_bodies = true;
    desc
}

/// A box's surface: `n` × `n` quads a side, points shared along edges.
fn boxed(size: [f32; 3], centre: [f32; 3], n: u32) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    let mut points: Vec<[f32; 3]> = Vec::new();
    let mut index = std::collections::HashMap::new();
    let mut at = |p: [f32; 3], points: &mut Vec<[f32; 3]>| -> u32 {
        let key = p.map(|c| (c * 1.0e5).round() as i64);
        *index.entry(key).or_insert_with(|| {
            points.push([p[0] + centre[0], p[1] + centre[1], p[2] + centre[2]]);
            points.len() as u32 - 1
        })
    };
    let mut triangles = Vec::new();
    for (axis, sign) in [
        (0, 1.0),
        (0, -1.0),
        (1, 1.0),
        (1, -1.0),
        (2, 1.0),
        (2, -1.0),
    ] {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        let corner = |i: u32, j: u32| {
            let mut p = [0.0f32; 3];
            p[axis] = sign * size[axis] / 2.0;
            p[u] = (i as f32 / n as f32 - 0.5) * size[u];
            p[v] = (j as f32 / n as f32 - 0.5) * size[v];
            p
        };
        for i in 0..n {
            for j in 0..n {
                let q = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)]
                    .map(|(a, b)| at(corner(a, b), &mut points));
                let (a, b) = if sign > 0.0 {
                    ([q[0], q[1], q[2]], [q[0], q[2], q[3]])
                } else {
                    ([q[0], q[2], q[1]], [q[0], q[3], q[2]])
                };
                triangles.push(a);
                triangles.push(b);
            }
        }
    }
    (points, triangles)
}

fn of(sim: &Simulation, f: i32, id: u64) -> ClothFrame {
    (sim.frame(f).unwrap().state.cloths.iter())
        .find(|c| c.cloth.0 == id)
        .unwrap()
        .clone()
}

fn lowest(c: &ClothFrame) -> f32 {
    c.positions.iter().map(|p| p[1]).fold(f32::MAX, f32::min)
}

fn widest(c: &ClothFrame) -> f32 {
    (c.positions.iter())
        .map(|p| p[0].abs().max(p[1].abs()).max(p[2].abs()))
        .fold(0.0, f32::max)
}

fn fastest(c: &ClothFrame) -> f32 {
    (c.velocities.iter())
        .map(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt())
        .fold(0.0, f32::max)
}

/// An 8 kg box dropped into a hammock of light cotton (#2530). Its whole
/// push landed on the hammock's light points as speed a slice late,
/// threw them up into the box, and the push back blew both apart. The
/// hammock now carries it: the box lies in it, pulls it down, and stays
/// put.
#[test]
fn a_heavy_box_lies_in_a_light_hammock() {
    let mut setup = scene(hammock(), FRAMES);
    setup.cloths.push(heavy_box(0.2, 1.1, 3, 8.0));
    let sim = run(setup, FRAMES);
    let alone = run(scene(hammock(), FRAMES), FRAMES);
    for f in 1..=FRAMES {
        let (low, top) = (of(&sim, f, CLOTH), of(&sim, f, TOP));
        assert!(
            widest(&low) < 1.5 && widest(&top) < 1.5,
            "frame {f}: blown apart"
        );
        assert!(lowest(&top) > lowest(&low) - 0.01, "frame {f}: through");
    }
    // 8 kg pulls the hammock down further than it sags alone.
    let (low, free) = (of(&sim, FRAMES, CLOTH), of(&alone, FRAMES, CLOTH));
    println!("hammock {:.3}, alone {:.3}", lowest(&low), lowest(&free));
    assert!(lowest(&low) < lowest(&free) - 0.02, "it carries the weight");
    // Over the last two seconds the box keeps its height. It still bobs
    // about a centimetre (the push comes a slice late); on main it was
    // thrown out within two seconds.
    let heights: Vec<f32> = (FRAMES - 48..=FRAMES)
        .map(|f| lowest(&of(&sim, f, TOP)))
        .collect();
    let (lo, hi) = heights
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), h| (a.min(*h), b.max(*h)));
    println!(
        "box between {lo:.3} and {hi:.3}, at last {:.2} m/s",
        fastest(&of(&sim, FRAMES, TOP))
    );
    assert!(hi - lo < 0.015, "the box comes to rest: {lo} to {hi}");
}

/// A ball's surface: `rings` rings of `2 × rings` points round it.
fn ball(centre: [f32; 3], radius: f32, rings: u32) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    let sides = 2 * rings;
    let mut points = vec![[centre[0], centre[1] + radius, centre[2]]];
    for r in 1..rings {
        let t = r as f32 / rings as f32 * std::f32::consts::PI;
        for s in 0..sides {
            let a = s as f32 / sides as f32 * std::f32::consts::TAU;
            points.push([
                centre[0] + radius * t.sin() * a.cos(),
                centre[1] + radius * t.cos(),
                centre[2] + radius * t.sin() * a.sin(),
            ]);
        }
    }
    points.push([centre[0], centre[1] - radius, centre[2]]);
    let bottom = points.len() as u32 - 1;
    let at = |r: u32, s: u32| 1 + (r - 1) * sides + s % sides;
    let mut triangles = Vec::new();
    for s in 0..sides {
        triangles.push([0, at(1, s + 1), at(1, s)]);
        triangles.push([bottom, at(rings - 1, s), at(rings - 1, s + 1)]);
        for r in 1..rings - 1 {
            triangles.push([at(r, s), at(r, s + 1), at(r + 1, s)]);
            triangles.push([at(r, s + 1), at(r + 1, s + 1), at(r + 1, s)]);
        }
    }
    (points, triangles)
}

/// The longest edge of `c` over its length in `desc`.
fn worst_stretch(desc: &ClothDesc, c: &ClothFrame) -> f32 {
    let length = |p: &[[f32; 3]], a: u32, b: u32| {
        let (a, b) = (p[a as usize], p[b as usize]);
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    };
    (desc.triangles.iter())
        .flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])])
        .map(|(a, b)| length(&c.positions, a, b) / length(&desc.points, a, b).max(1.0e-9))
        .fold(1.0, f32::max)
}

/// #2530 as reported: a soft ball (25 cm, the Soft Body settings, three
/// times the block's weight) dropped onto a flat cloth block held round
/// by Pressure, on the floor. The block's points took the ball's push on
/// their own mass, a frame late, and both blew apart between frames 18
/// and 20. The ball now lands on the block.
#[test]
fn a_soft_ball_lands_on_a_pressure_block() {
    const FRAMES: i32 = 24;
    let (points, triangles) = boxed([0.8, 0.2, 0.8], [0.0, 0.12, 0.0], 8);
    let mut block = ClothDesc::new(ClothId(CLOTH), points, triangles);
    block.mass_per_area = 0.2;
    block.pressure = Some(1.0);
    block.push_bodies = true;
    let (points, triangles) = ball([0.05, 0.75, 0.0], 0.25, 12);
    let mut soft = ClothDesc::new(ClothId(TOP), points, triangles);
    soft.mass_per_area = 1.0;
    soft.stretch_compliance = 0.001;
    soft.bend_compliance = 1.0;
    soft.shape_stiffness = 0.5;
    soft.push_bodies = true;
    let mut setup = scene(block.clone(), FRAMES);
    setup.cloths.push(soft.clone());
    let sim = run(setup, FRAMES);
    for f in 1..=FRAMES {
        let (low, top) = (of(&sim, f, CLOTH), of(&sim, f, TOP));
        for (name, desc, c) in [("block", &block, &low), ("ball", &soft, &top)] {
            assert!(
                c.positions.iter().flatten().all(|v| v.is_finite()),
                "frame {f}: the {name} has NaN points"
            );
            let stretch = worst_stretch(desc, c);
            assert!(stretch < 3.0, "frame {f}: the {name} stretches {stretch}");
        }
    }
    let (low, top) = (of(&sim, FRAMES, CLOTH), of(&sim, FRAMES, TOP));
    let block_top = low.positions.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
    println!("ball {:.3} on block {block_top:.3}", lowest(&top));
    assert!(lowest(&top) > block_top - 0.1, "the ball sank in");
}

/// A cloth blown up to 200 m across, met in 2 cm buckets: its triangles'
/// boxes reached billions of buckets, and building the walls asked for
/// gigabytes. The buckets now grow instead, and a point still stops on
/// a triangle.
#[test]
fn a_blown_up_cloth_builds_its_walls_in_little_memory() {
    use crate::flip_cloth::{ClothSheet, ClothWalls};
    use parry3d::math::Vector;
    let frame = ClothFrame {
        cloth: ClothId(CLOTH),
        positions: vec![
            [-100.0, 0.0, -100.0],
            [100.0, 0.0, -100.0],
            [0.0, 0.0, 100.0],
        ],
        velocities: vec![[0.0; 3]; 3],
        ..ClothFrame::default()
    };
    let sheet = ClothSheet {
        cloth: ClothId(CLOTH),
        triangles: vec![[0, 1, 2]],
    };
    let walls = ClothWalls::still(&[sheet], &[frame], 0.02);
    let mut p = Vector::new(1.0, 0.01, 1.0);
    let hit = walls.keep_apart(Vector::new(1.0, 0.5, 1.0), &mut p, 0.05);
    assert!(hit.is_some() && p.y > 0.04, "kept apart: {p}");
}
