//! Separate smoke in separate boxes (`smoke_islands.rs`).

use std::sync::atomic::AtomicBool;

use crate::smoke_advect::Dims;
use crate::smoke_islands::{Busy, rebox};
use crate::smoke_tests::{domain, hot_source, run, scene, smoke, step_world};
use crate::smoke_window::Window;
use crate::smoke_world::SmokeGrid;
use crate::*;

const GRID: Dims = Dims {
    n: [100, 40, 40],
    dx: 0.1,
    origin: [0.0; 3],
};

pub(crate) fn fire(at: [f32; 3]) -> SmokeSource {
    let mut source = hot_source();
    source.frame = Pose::at(at);
    source
}

/// A 4 m wide domain with a small hot source at each place along x.
fn wide(at: &[f32]) -> SmokeDesc {
    let mut desc = domain(fire([at[0], 0.3, 0.0]));
    desc.sources = at.iter().map(|&x| fire([x, 0.3, 0.0])).collect();
    desc.domain_min = [-2.0, 0.0, -0.5];
    desc.domain_max = [2.0, 2.0, 0.5];
    desc
}

#[test]
fn far_voxels_get_boxes_of_their_own_and_near_ones_share() {
    let mut busy = Busy::default();
    busy.add([10, 20, 20]);
    busy.add([80, 20, 20]);
    let apart = busy.windows(&GRID, 8);
    assert_eq!(apart.len(), 2);
    assert_eq!(apart[0].lo, [2, 12, 12]);
    assert_eq!(apart[0].n, [17, 17, 17]);
    // A chain whose boxes just touch is one island, in any order.
    let mut joined = Busy::default();
    for x in [10, 78, 27, 61, 44] {
        joined.add([x, 20, 20]);
    }
    let one = joined.windows(&GRID, 8);
    assert_eq!(one.len(), 1, "{one:?}");
    assert_eq!((one[0].lo[0], one[0].n[0]), (2, 85));
    assert!(Busy::default().windows(&GRID, 8).is_empty());
}

#[test]
fn boxes_never_touch_whatever_is_busy() {
    let mut seed = 7u32;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize % n
    };
    for count in [2, 5, 12] {
        let mut busy = Busy::default();
        let marks: Vec<[usize; 3]> = (0..count)
            .map(|_| [next(100), next(40), next(40)])
            .collect();
        marks.iter().for_each(|&m| busy.add(m));
        let boxes = busy.windows(&GRID, 3);
        for m in &marks {
            let holds = |w: &&Window| (0..3).all(|a| w.lo[a] <= m[a] && m[a] < w.lo[a] + w.n[a]);
            assert_eq!(boxes.iter().filter(holds).count(), 1, "{m:?}");
        }
        for (i, a) in boxes.iter().enumerate() {
            for b in &boxes[i + 1..] {
                let apart =
                    (0..3).any(|x| a.lo[x] + a.n[x] < b.lo[x] || b.lo[x] + b.n[x] < a.lo[x]);
                assert!(apart, "{a:?} {b:?}");
            }
        }
    }
}

#[test]
fn joining_and_parting_boxes_keeps_what_is_in_them() {
    let small = |x: usize| Window {
        lo: [x, 0, 0],
        n: [4, 4, 4],
    };
    let parts = [small(0), small(10)];
    let mut grids: Vec<SmokeGrid> = parts.iter().map(|&w| SmokeGrid::empty(w)).collect();
    for (g, v) in grids.iter_mut().zip([1.0, 2.0]) {
        g.density.fill(v);
        g.u.fill(v);
        g.w.fill(-v);
    }
    let before = grids.clone();
    let whole = Window {
        lo: [0; 3],
        n: [14, 4, 4],
    };
    rebox(&mut grids, &[whole]);
    assert_eq!(grids.len(), 1);
    assert_eq!(
        grids[0].density[..14],
        [1., 1., 1., 1., 0., 0., 0., 0., 0., 0., 2., 2., 2., 2.]
    );
    rebox(&mut grids, &parts);
    assert_eq!(grids, before);
}

#[test]
fn two_far_plumes_run_in_two_boxes_and_rise_like_one_alone() {
    let (_, pair) = step_world(&scene(wide(&[-1.5, 1.5]), 12), 12);
    assert_eq!(pair[0].len(), 2);
    let cells: usize = pair[0].iter().map(|g| g.window.cells()).sum();
    let across = pair[0][1].window.lo[0] + pair[0][1].window.n[0] - pair[0][0].window.lo[0];
    let n = pair[0][0].window.n;
    let one_box = across * n[1] * n[2];
    assert!(4 * cells < 3 * one_box, "{cells} of {one_box}");

    let both = smoke(&run(scene(wide(&[-1.5, 1.5]), 12), 12), 12);
    let alone = smoke(&run(scene(wide(&[-1.5]), 12), 12), 12);
    let (two, one) = (
        both.total(SmokeChannel::Density),
        alone.total(SmokeChannel::Density),
    );
    assert!(one > 0.0);
    assert!((two / one - 2.0).abs() < 1.0e-2, "{two} against {one}");
}

#[test]
fn near_plumes_share_a_box() {
    let (_, grids) = step_world(&scene(wide(&[-0.3, 0.3]), 12), 12);
    assert_eq!(grids[0].len(), 1);
}

#[test]
fn smoke_in_two_boxes_goes_on_from_a_checkpoint_bit_for_bit() {
    let straight = run(scene(wide(&[-1.5, 1.5]), 20), 20);
    let mut again = run(scene(wide(&[-1.5, 1.5]), 20), 12);
    again
        .advance_to(20, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(smoke(&straight, 20), smoke(&again, 20));
    let (_, grids) = step_world(&scene(wide(&[-1.5, 1.5]), 12), 12);
    let mut bytes = b"solver".to_vec();
    crate::smoke_world::append_state(&mut bytes, &grids).unwrap();
    let (solver, back) = crate::smoke_world::split_state(&bytes).unwrap();
    assert_eq!((solver, back), (&b"solver"[..], grids));
}

/// Plumes that stand apart, in a 2 × 3 × 2 m domain at 64 voxels a metre.
/// Opt-in:
/// `cargo test --release -p operandi-physics smoke_islands_probe -- --ignored --nocapture`
#[test]
#[ignore = "timing probe; run with --release --ignored"]
fn smoke_islands_probe() {
    let ring = |i: i32| {
        let a = i as f32 * std::f32::consts::FRAC_PI_4;
        [0.75 * a.cos(), 0.2, 0.75 * a.sin()]
    };
    let cases: [(&str, Vec<[f32; 3]>); 3] = [
        ("one plume", vec![[0.0, 0.2, 0.0]]),
        (
            "two in opposite corners",
            vec![[-0.75, 0.2, -0.75], [0.75, 0.2, 0.75]],
        ),
        ("a ring of eight", (0..8).map(ring).collect()),
    ];
    for (name, at) in cases {
        let mut desc = domain(fire(at[0]));
        desc.sources = at
            .iter()
            .map(|&p| SmokeSource {
                fuel: 3.0,
                ..fire(p)
            })
            .collect();
        desc.domain_min = [-1.0, 0.0, -1.0];
        desc.domain_max = [1.0, 3.0, 1.0];
        desc.voxel_size = 1.0 / 64.0;
        desc.fire = Some(FireSettings::default());
        let mut sim = Simulation::new(scene(desc, 48)).unwrap();
        for frame in [12, 24, 48] {
            let t = std::time::Instant::now();
            sim.advance_to(frame, &AtomicBool::new(false), |_| {})
                .unwrap();
            let s = t.elapsed().as_secs_f64();
            let dims = smoke(&sim, frame).active_dims();
            println!("{name}, to frame {frame}: {s:.1} s, smoke in {dims:?}");
        }
    }
}

/// A hot source in a domain 0.6 m high.
fn low() -> SmokeDesc {
    let mut desc = domain(fire([0.0, 0.3, 0.0]));
    desc.domain_max[1] = 0.6;
    desc.closed_walls[2] = true;
    desc
}

/// The world heights of the lowest and highest smoke.
fn span(f: &SmokeFrame) -> (f32, f32) {
    let y = |v: u32| f.origin[1] + v as f32 * f.voxel_size;
    (y(f.active_min[1]), y(f.active_max[1]))
}

#[test]
fn a_growing_domain_follows_the_smoke_past_its_open_sides() {
    let grown = SmokeDesc {
        grow: true,
        ..low()
    };
    let held = smoke(&run(scene(low(), 24), 24), 24);
    let free = smoke(&run(scene(grown, 24), 24), 24);
    assert!(span(&held).1 <= 0.6 + 1.0e-4);
    assert!(span(&free).1 > 1.2, "it rises on: {:?}", span(&free));
    assert!(span(&free).0 >= -1.0e-4, "the closed floor holds");
    assert!(free.total(SmokeChannel::Density) > 1.2 * held.total(SmokeChannel::Density));
}

#[test]
fn growing_changes_nothing_while_the_smoke_is_inside() {
    let roomy = |grow: bool| {
        let mut desc = domain(hot_source());
        desc.domain_min = [-2.0, 0.0, -2.0];
        desc.domain_max = [2.0, 4.0, 2.0];
        desc.grow = grow;
        smoke(&run(scene(desc, 8), 8), 8)
    };
    let (a, b) = (roomy(false), roomy(true));
    assert_eq!(a.active_dims(), b.active_dims());
    let (x, y) = (
        a.total(SmokeChannel::Density),
        b.total(SmokeChannel::Density),
    );
    assert!((x - y).abs() < 1.0e-3 * x, "{x} against {y}");
    for (p, q) in a
        .voxel_centre(a.active_min)
        .iter()
        .zip(b.voxel_centre(b.active_min))
    {
        assert!((p - q).abs() < 1.0e-3 * a.voxel_size, "{p} against {q}");
    }
}

#[test]
fn a_source_outside_the_domain_smokes_only_when_it_grows() {
    let away = |grow: bool| {
        let mut desc = domain(fire([5.0, 2.0, 0.0]));
        desc.grow = grow;
        smoke(&run(scene(desc, 4), 4), 4).total(SmokeChannel::Density)
    };
    assert_eq!(away(false), 0.0);
    assert!(away(true) > 0.0);
}

#[test]
fn a_growing_domain_follows_far_plumes_and_keeps_its_frame_in_tiles() {
    // Two sources so far apart that the box around both is past 256³:
    // each smokes in a box of its own, and the frame keeps only its tiles.
    let mut desc = domain(fire([0.0, 0.5, 0.0]));
    desc.sources.push(fire([50.0, 50.0, 50.0]));
    desc.grow = true;
    let f = smoke(&run(scene(desc, 4), 4), 4);
    assert!(f.active_len() as u64 > MAX_VOXELS && f.is_tiled());
    assert!(f.density.len() as u64 <= MAX_VOXELS);
    let near = |at: [f32; 3]| {
        let v = [0, 1, 2].map(|a| ((at[a] - f.origin[a]) / f.voxel_size) as u32);
        f.value(SmokeChannel::Density, v)
    };
    assert!(near([0.0, 0.5, 0.0]) > 0.0, "the near one smokes");
    assert!(near([50.0, 50.0, 50.0]) > 0.0, "and so does the far one");
}
