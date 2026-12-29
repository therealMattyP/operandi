//! Liquid a closed cloth holds (cloth_hold.rs): a water balloon keeps its
//! water and its size, and lets it go once it tears.

use parry3d::math::Vector;

use crate::cloth_hold::{closed, held, keep_out};
use crate::cloth_liquid::{LiquidField, LiquidOf};
use crate::cloth_tests::{CLOTH, cloth, cube, grid, volume};
use crate::flip_cloth::{ClothSheet, ClothWalls};
use crate::flip_tests::{liquid, run};
use crate::values::HOLDING;
use crate::*;

const FRAMES: i32 = 24;
/// The balloon's radius and centre, metres.
const R: f32 = 0.04;
const CENTRE: Vec3 = [0.1, 0.12, 0.1];

#[test]
fn a_closed_surface_is_told_from_an_open_one() {
    let (_, box_triangles) = cube(1.0, [0.0; 3]);
    assert!(closed(&box_triangles));
    assert!(!closed(&box_triangles[1..]), "a missing triangle opens it");
    let (_, sheet) = grid(4, 1.0, [0.0; 3], false);
    assert!(!closed(&sheet));
    assert!(!closed(&[]));
}

/// A block of liquid points filling `lo` to `hi` at `per` per voxel of
/// `dx`, as a frame's state.
fn block_state(lo: Vec3, hi: Vec3, dx: f32, per: u32) -> FrameState {
    let mut positions = Vec::new();
    let steps = (per as f32).cbrt().round().max(1.0) as i32;
    let n = [0, 1, 2].map(|a| ((hi[a] - lo[a]) / dx).round() as i32 * steps);
    for i in 0..n[0] {
        for j in 0..n[1] {
            for k in 0..n[2] {
                let at = |a: usize, c: i32| lo[a] + (c as f32 + 0.5) * dx / steps as f32;
                positions.push([at(0, i), at(1, j), at(2, k)]);
            }
        }
    }
    let velocities = vec![[0.0; 3]; positions.len()];
    let mut state = Simulation::new(crate::flip_tests::scene(
        FlipDesc::new(FlipId(700), [0.0; 3], [1.0; 3], dx),
        2,
    ))
    .unwrap()
    .frame(1)
    .unwrap()
    .state
    .clone();
    state.flips = vec![FlipFrame {
        flip: FlipId(700),
        ids: (0..positions.len() as u64).collect(),
        positions,
        velocities,
        ..FlipFrame::default()
    }];
    state
}

#[test]
fn the_liquid_inside_a_closed_cloth_is_measured_and_its_mass_shared() {
    let dx = 0.02;
    let of = LiquidOf {
        flip: FlipId(700),
        dx,
        per_cell: 8.0,
        density: 1000.0,
    };
    // Liquid fills a 0.2 m cube's lower half; the cloth is that cube.
    let state = block_state([0.0; 3], [0.2, 0.1, 0.2], dx, 8);
    let field = LiquidField::new(&[of], &state);
    let (points, triangles) = cube(0.2, [0.1, 0.1, 0.1]);
    let x: Vec<Vector> = points.iter().map(|p| Vector::from_array(*p)).collect();
    let h = held(&field, &triangles, &x).expect("it holds the liquid");
    assert!(
        (h.volume - 0.004).abs() < 0.0004,
        "half the cube: {} m³",
        h.volume
    );
    let mass: f32 = h.mass.iter().sum();
    assert!(
        (mass - 1000.0 * h.volume).abs() < 1e-3,
        "all of it rides on the cloth: {mass}"
    );
    // A cloth beside the liquid holds none.
    let away: Vec<Vector> = x.iter().map(|p| *p + Vector::new(1.0, 0.0, 0.0)).collect();
    assert!(held(&field, &triangles, &away).is_none());
}

#[test]
fn squeezed_liquid_counts_in_full() {
    // Capped at one voxel's worth per voxel, liquid the cloth had squeezed
    // counted less each frame, so the cloth squeezed it further: a hanging
    // teardrop balloon lost a fifth of its volume in 8 frames and burst.
    let dx = 0.02;
    let of = LiquidOf {
        flip: FlipId(700),
        dx,
        per_cell: 8.0,
        density: 1000.0,
    };
    // 27 particles in each voxel where 8 fill one: squeezed to 8/27.
    let state = block_state([0.0; 3], [0.2, 0.1, 0.2], dx, 27);
    let field = LiquidField::new(&[of], &state);
    let (points, triangles) = cube(0.2, [0.1, 0.1, 0.1]);
    let x: Vec<Vector> = points.iter().map(|p| Vector::from_array(*p)).collect();
    let h = held(&field, &triangles, &x).expect("it holds the liquid");
    let full = 0.004 * 27.0 / 8.0;
    assert!(
        (h.volume - full).abs() < 0.1 * full,
        "the liquid's own volume, {full} m³: {} m³",
        h.volume
    );
}

/// An icosphere of `level` subdivisions, triangles facing out.
fn ball(level: u32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let g = (1.0 + 5f32.sqrt()) / 2.0;
    let mut p: Vec<[f32; 3]> = vec![
        [-1.0, g, 0.0],
        [1.0, g, 0.0],
        [-1.0, -g, 0.0],
        [1.0, -g, 0.0],
        [0.0, -1.0, g],
        [0.0, 1.0, g],
        [0.0, -1.0, -g],
        [0.0, 1.0, -g],
        [g, 0.0, -1.0],
        [g, 0.0, 1.0],
        [-g, 0.0, -1.0],
        [-g, 0.0, 1.0],
    ];
    let mut t: Vec<[u32; 3]> = vec![
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    for _ in 0..level {
        let mut mid = std::collections::HashMap::new();
        let mut next = Vec::new();
        for tri in &t {
            let mut m = [0u32; 3];
            for k in 0..3 {
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                m[k] = *mid.entry((a.min(b), a.max(b))).or_insert_with(|| {
                    let (pa, pb) = (p[a as usize], p[b as usize]);
                    p.push([0, 1, 2].map(|c| (pa[c] + pb[c]) / 2.0));
                    p.len() as u32 - 1
                });
            }
            next.extend([
                [tri[0], m[0], m[2]],
                [tri[1], m[1], m[0]],
                [tri[2], m[2], m[1]],
                m,
            ]);
        }
        t = next;
    }
    let p = (p.iter())
        .map(|q| {
            let l = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt();
            [0, 1, 2].map(|c| CENTRE[c] + R * q[c] / l)
        })
        .collect();
    (p, t)
}

/// A water balloon: light rubber pulling in (restScale 0.8), tied at the
/// top, filled with water; it tears where `tear` says from `from` on.
fn balloon(tear: Option<(&str, i32)>) -> SimSetup {
    let (points, triangles) = ball(3);
    let top = CENTRE[1] + R;
    let mut desc = ClothDesc::new(ClothId(CLOTH), points.clone(), triangles);
    desc.mass_per_area = 0.3;
    desc.stretch_compliance = 5.0e-3;
    desc.bend_compliance = 1.0;
    desc.thickness = 0.003;
    desc.push_bodies = true;
    desc.pinned = (0..points.len() as u32)
        .filter(|&i| points[i as usize][1] > top - 0.01)
        .collect();
    desc.values = vec![("restScale".into(), 0.8), ("breakStretch".into(), 0.6)];
    let dx = 0.005;
    let mut flip = FlipDesc::new(FlipId(700), [0.0; 3], [0.2, 0.2, 0.2], dx);
    flip.fills = vec![FlipFill {
        shape: FlipShape::Sphere {
            radius: R - desc.thickness - 0.5 * dx,
        },
        frame: Pose::at(CENTRE),
        velocity: [0.0; 3],
    }];
    flip.push_bodies = true;
    let mut setup = crate::flip_tests::scene(flip, FRAMES);
    setup.cloths.push(desc);
    if let Some((near, from)) = tear {
        setup.rules = vec![crate::rules::RuleDesc {
            every_substep: false,
            name: "pop".into(),
            target: crate::rules::RuleTarget::Cloth(ClothId(CLOTH)),
            when: format!("frame >= {from} && {near}"),
            set: "breakStretch".into(),
            to: "0.01".into(),
            points: Vec::new(),
            fields: Vec::new(),
        }];
    }
    setup
}

/// The share of the liquid's particles within `reach` of the balloon's
/// centre.
fn kept(sim: &Simulation, frame: i32, reach: f32) -> f32 {
    let w = liquid(sim, frame);
    let inside = (w.positions.iter())
        .filter(|p| {
            (0..3)
                .map(|a| (p[a] - CENTRE[a]).powi(2))
                .sum::<f32>()
                .sqrt()
                < reach
        })
        .count();
    inside as f32 / w.positions.len().max(1) as f32
}

#[test]
fn a_water_balloon_holds_its_water_and_its_size() {
    let sim = run(balloon(None), FRAMES);
    let (_, triangles) = ball(3);
    let start = volume(&cloth(&sim, 1).positions, &triangles);
    for f in [12, FRAMES] {
        let c = cloth(&sim, f);
        assert!(c.torn.is_empty(), "frame {f}: it holds together");
        // The water fills 0.58 of it; the rubber alone pulls in to 0.51.
        let size = volume(&c.positions, &triangles) / start;
        assert!(size > 0.55, "frame {f}: the water holds it out: {size}");
        let share = kept(&sim, f, 1.2 * R);
        assert!(
            share > 0.95,
            "frame {f}: {share} of the water is still in it"
        );
    }
}

#[test]
fn a_torn_balloon_lets_its_water_go() {
    // From frame 12 the rubber gives where it faces +X.
    let near = format!("@x > {}", CENTRE[0] + 0.7 * R);
    let sim = run(balloon(Some((&near, 12))), FRAMES);
    let c = cloth(&sim, FRAMES);
    assert!(!c.torn.is_empty(), "it tore");
    let share = kept(&sim, FRAMES, 1.2 * R);
    assert!(share < 0.8, "the water falls out: {share} is still there");
}

#[test]
fn a_holding_point_goes_back_as_far_as_it_went_into_the_liquid() {
    let dx = 0.02;
    let of = LiquidOf {
        flip: FlipId(700),
        dx,
        per_cell: 8.0,
        density: 1000.0,
    };
    // Liquid fills the lower 0.1 m: its surface is y = 0.1.
    let state = block_state([0.0; 3], [0.2, 0.1, 0.2], dx, 8);
    let field = LiquidField::new(&[of], &state);
    let v = |x: f32, y: f32| Vector::new(x, y, 0.1);
    // On the surface before; then 5 mm in, 5 mm in but not holding, along
    // the surface, and above it.
    let prev = [v(0.1, 0.1), v(0.1, 0.1), v(0.1, 0.1), v(0.1, 0.12)];
    let mut x = [v(0.1, 0.095), v(0.1, 0.095), v(0.13, 0.1), v(0.1, 0.15)];
    let moved = x;
    keep_out(&field, (&[1.0, 0.0, 1.0, 1.0], &[1.0; 4]), &prev, &mut x);
    assert!(x[0].y > 0.099, "back out to the surface: {}", x[0].y);
    assert!((x[0].x - 0.1).abs() < 1e-4, "straight out: {}", x[0]);
    assert_eq!(&x[1..], &moved[1..], "the rest stay where they went");
    // One that was 5 mm in already and stays there isn't pushed out.
    let mut deep = [v(0.1, 0.095)];
    keep_out(&field, (&[1.0], &[1.0]), &deep.clone(), &mut deep);
    assert_eq!(deep, [v(0.1, 0.095)]);
}

#[test]
fn a_point_isnt_pushed_out_further_than_it_went_in() {
    let dx = 0.02;
    let of = LiquidOf {
        flip: FlipId(700),
        dx,
        per_cell: 8.0,
        density: 1000.0,
    };
    let state = block_state([0.0; 3], [0.2, 0.1, 0.2], dx, 8);
    let field = LiquidField::new(&[of], &state);
    let v = |y: f32| Vector::new(0.1, y, 0.1);
    // 1.5 mm up towards the surface (y = 0.1), from where the liquid
    // around reads too flat for a way out to where it reads 2 cm deep.
    let (prev, to) = (v(0.0815), v(0.083));
    assert!(field.way_out(prev).is_none());
    let out = field.way_out(to).expect("a way out").length();
    assert!(out > 0.01, "read {out} m deep");
    // It went out, not in: it stays. It was pushed 2 cm up in one
    // substep, flung out of a popped balloon at hundreds of m/s.
    let mut x = [to];
    keep_out(&field, (&[1.0], &[1.0]), &[prev], &mut x);
    assert_eq!(x, [to]);
    // 1 cm in from the surface, where it reads 2 cm deep: back to the
    // surface, not 1 cm above it.
    let mut x = [v(0.09)];
    keep_out(&field, (&[1.0], &[1.0]), &[v(0.1)], &mut x);
    assert!((x[0].y - 0.1).abs() < 1e-4, "back to {}", x[0].y);
}

#[test]
fn a_popped_balloon_peels_off_and_leaves_its_water_whole() {
    // Popped at frame 12 where it faces +X, filmed at 1/50 speed from
    // there: 8 frames are 7 ms, too short for the water to fall far.
    let near = format!("@x > {}", CENTRE[0] + 0.7 * R);
    let mut setup = balloon(Some((&near, 12)));
    let slow = |f: i32| if f < 12 { 1.0 } else { 0.02 };
    setup.settings.time_scale = (1..=FRAMES).map(slow).collect();
    let sim = run(setup, 20);
    let c = cloth(&sim, 20);
    assert!(c.torn.len() > 10, "it tore: {} springs", c.torn.len());
    let share = kept(&sim, 20, 1.1 * R);
    assert!(share > 0.97, "the water keeps its shape: {share} of it");
    let holding = c.values.get(crate::values::HOLDING).expect("marked");
    assert!(
        holding.iter().any(|h| *h > 0.5),
        "the rubber on the water still holds it"
    );
}

#[test]
fn rubber_peeling_off_its_water_is_no_wall_for_it() {
    // A closed cloth that held liquid, its points marked holding. Whole,
    // it walls the liquid in. Torn, the points still on the water peel
    // off it and wall nothing; once off the water they are walls again.
    let (points, triangles) = ball(1);
    let sheets = [ClothSheet {
        cloth: ClothId(CLOTH),
        triangles: triangles.clone(),
    }];
    let frame = |torn: bool, holding: f32| {
        let mut f = ClothFrame {
            cloth: ClothId(CLOTH),
            positions: points.clone(),
            velocities: vec![[0.0; 3]; points.len()],
            ..ClothFrame::default()
        };
        f.values.channel_mut(HOLDING, points.len()).fill(holding);
        if torn {
            let [a, b, _] = triangles[0];
            f.torn = vec![[a.min(b), a.max(b)]];
        }
        f
    };
    let walls = |f: ClothFrame| !ClothWalls::new(&sheets, &[f], 0.0, 0.01).is_empty();
    assert!(walls(frame(false, 1.0)), "whole, it holds the water in");
    assert!(!walls(frame(true, 1.0)), "torn, it peels off the water");
    assert!(walls(frame(true, 0.0)), "off the water, it is a wall again");
}

#[test]
fn a_water_balloon_is_the_same_every_run() {
    let a = run(balloon(None), 6);
    let b = run(balloon(None), 6);
    assert_eq!(cloth(&a, 6), cloth(&b, 6));
    assert_eq!(liquid(&a, 6), liquid(&b, 6));
}
