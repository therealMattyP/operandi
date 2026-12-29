//! Cloth and sand push each other (`mpm_cloth.rs`, `cloth_grains.rs`).

use crate::cloth_tests::{CLOTH, cloth};
use crate::mpm_tests::{block, points, run, scene, slab};
use crate::*;

const FRAMES: i32 = 48;

/// A membrane `y` up across the whole slab domain, held all round, 31 × 7
/// points, solved with `solver`.
pub(crate) fn hammock(y: f32, solver: ClothSolver) -> ClothDesc {
    let (nx, nz) = (31usize, 7usize);
    let (lo, hi) = ([-1.05, -0.3], [1.05, 0.3]);
    let at: Vec<Vec3> = (0..nz)
        .flat_map(|j| {
            (0..nx).map(move |i| {
                let u = i as f32 / (nx - 1) as f32;
                let v = j as f32 / (nz - 1) as f32;
                [lo[0] + u * (hi[0] - lo[0]), y, lo[1] + v * (hi[1] - lo[1])]
            })
        })
        .collect();
    let mut triangles = Vec::new();
    for j in 0..nz - 1 {
        for i in 0..nx - 1 {
            let a = (j * nx + i) as u32;
            let (b, c, d) = (a + 1, a + nx as u32, a + nx as u32 + 1);
            triangles.push([a, c, b]);
            triangles.push([b, c, d]);
        }
    }
    let mut desc = ClothDesc::new(ClothId(CLOTH), at, triangles);
    desc.mass_per_area = 0.3;
    desc.thickness = 0.01;
    desc.pinned = (0..nx * nz)
        .filter(|&p| p % nx == 0 || p % nx == nx - 1 || p / nx == 0 || p / nx == nz - 1)
        .map(|p| p as u32)
        .collect();
    desc.solver = solver;
    desc.push_bodies = true;
    desc
}

/// The slab's sand from `lo` to `hi` and `cloth`, both pushing.
fn sandy(lo: Vec3, hi: Vec3, cloth: ClothDesc, frames: i32) -> SimSetup {
    let mut sand = slab(MpmMaterial::sand(), block(lo, hi));
    sand.push_bodies = true;
    let mut setup = scene(sand, frames);
    setup.cloths.push(cloth);
    setup
}

fn lowest(sim: &Simulation, f: i32) -> f32 {
    (cloth(sim, f).positions.iter())
        .map(|p| p[1])
        .fold(f32::MAX, f32::min)
}

fn share_above(sim: &Simulation, f: i32, y: f32) -> f32 {
    let p = points(sim, f);
    p.positions.iter().filter(|x| x[1] > y).count() as f32 / p.positions.len().max(1) as f32
}

fn fastest(v: &[Vec3]) -> f32 {
    (v.iter())
        .map(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt())
        .fold(0.0f32, f32::max)
}

#[test]
fn sand_poured_into_a_hammock_stays_in_it() {
    // 13 kg of sand on a 0.4 kg sheet.
    let setup = sandy(
        [-0.2, 1.1, -0.05],
        [0.2, 1.3, 0.05],
        hammock(1.0, ClothSolver::VBD),
        FRAMES,
    );
    let sim = run(setup.clone(), FRAMES);
    let mut empty = setup.clone();
    empty.mpms[0].push_bodies = false;
    let bare = run(empty, FRAMES);
    for f in [12, 24, FRAMES] {
        let share = share_above(&sim, f, 0.5);
        println!(
            "frame {f}: {share:.2} held, sheet down to {:.3} (empty {:.3})",
            lowest(&sim, f),
            lowest(&bare, f)
        );
        assert!(share > 0.98, "frame {f}: only {share} of the sand is held");
    }
    // The load pulls the sheet down further than its own weight does.
    assert!(lowest(&sim, FRAMES) < lowest(&bare, FRAMES) - 0.02);
    // Without the coupling the sand falls through to the ground.
    assert!(share_above(&bare, FRAMES, 0.5) < 0.2);
}

#[test]
fn a_heap_on_a_sheet_comes_to_rest() {
    // A heavy load on a light sheet is where a loose coupling shakes: the
    // sheet thrown about by the heap's weight throws the heap about.
    let frames = 72;
    let setup = sandy(
        [-0.2, 1.02, -0.05],
        [0.2, 1.12, 0.05],
        hammock(1.0, ClothSolver::VBD),
        frames,
    );
    let sim = run(setup, frames);
    let (mut sand, mut sheet) = (0.0f32, 0.0f32);
    for f in frames - 12..=frames {
        sand = sand.max(fastest(&points(&sim, f).velocities));
        sheet = sheet.max(fastest(&cloth(&sim, f).velocities));
    }
    println!("at rest: sand {sand:.3} m/s, sheet {sheet:.3} m/s");
    assert!(sand < 0.15, "the sand still moves at {sand} m/s");
    assert!(sheet < 0.15, "the sheet still moves at {sheet} m/s");
}

#[test]
fn an_xpbd_sheet_holds_a_heap_too() {
    // XPBD gives under a load a hundred times its points' mass and keeps
    // shaking (cloth_grains.rs), but the heap stays on it.
    let setup = sandy(
        [-0.2, 1.02, -0.05],
        [0.2, 1.12, 0.05],
        hammock(1.0, ClothSolver::Xpbd),
        FRAMES,
    );
    let sim = run(setup, FRAMES);
    for f in [24, FRAMES] {
        let share = share_above(&sim, f, 0.5);
        assert!(share > 0.98, "frame {f}: only {share} of the sand is held");
    }
}

#[test]
fn a_sheet_swept_through_sand_pushes_it() {
    // A held upright sheet across the slab, moved 40 cm along +X in a
    // second through a low heap.
    let (ny, nz) = (6usize, 7usize);
    let at: Vec<Vec3> = (0..nz)
        .flat_map(|k| (0..ny).map(move |j| [-0.4, -0.05 + 0.06 * j as f32, -0.3 + 0.1 * k as f32]))
        .collect();
    let mut triangles = Vec::new();
    for k in 0..nz - 1 {
        for j in 0..ny - 1 {
            let a = (k * ny + j) as u32;
            let (b, c, d) = (a + 1, a + ny as u32, a + ny as u32 + 1);
            triangles.push([a, c, b]);
            triangles.push([b, c, d]);
        }
    }
    let mut desc = ClothDesc::new(ClothId(CLOTH), at, triangles);
    desc.mass_per_area = 0.3;
    desc.thickness = 0.01;
    desc.pinned = (0..(ny * nz) as u32).collect();
    desc.track = (1..=30)
        .map(|f| Pose::at([(0.4 * (f - 1) as f32 / 24.0).min(0.4), 0.0, 0.0]))
        .collect();
    desc.track_first_frame = 1;
    desc.push_bodies = true;
    let setup = sandy([-0.3, 0.0, -0.05], [0.3, 0.15, 0.05], desc, 30);
    let behind = |sim: &Simulation, f: i32| {
        let paddle = cloth(sim, f).positions[0][0];
        let p = points(sim, f);
        p.positions.iter().filter(|x| x[0] < paddle).count() as f32 / p.positions.len() as f32
    };
    let sim = run(setup.clone(), 30);
    let (start, end) = (behind(&sim, 1), behind(&sim, 30));
    println!("behind the sheet: {start:.2} at first, {end:.2} at the end");
    assert!(start < 0.01 && end < 0.05, "{start} then {end}");
    let mut alone = setup;
    alone.cloths[0].push_bodies = false;
    let free = run(alone, 30);
    assert!(behind(&free, 30) > 0.3, "without, the sand stays put");
}

#[test]
fn sand_on_a_sheet_resumes_the_same() {
    use std::sync::atomic::AtomicBool;
    let setup = sandy(
        [-0.2, 1.02, -0.05],
        [0.2, 1.12, 0.05],
        hammock(1.0, ClothSolver::VBD),
        24,
    );
    let straight = run(setup.clone(), 24);
    let mut half = Simulation::new(setup.clone()).unwrap();
    half.advance_to(12, &AtomicBool::new(false), |_| {})
        .unwrap();
    let path = crate::opsim_tests::scratch("cloth-sand-resume").join("c.opsim");
    half.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, setup).unwrap();
    loaded
        .advance_to(24, &AtomicBool::new(false), |_| {})
        .unwrap();
    for f in [13, 24] {
        assert_eq!(cloth(&straight, f), cloth(&loaded, f), "frame {f}");
        assert_eq!(points(&straight, f), points(&loaded, f), "frame {f}");
    }
}

/// A square sheet of `n` × `n` points, `half` metres each way from the
/// middle, `y` up, held only at its corners: loose enough to spring back
/// under a heap.
fn loose_sheet(n: usize, half: f32, y: f32) -> ClothDesc {
    let at: Vec<Vec3> = (0..n * n)
        .map(|p| {
            let (i, j) = ((p % n) as f32, (p / n) as f32);
            let step = 2.0 * half / (n - 1) as f32;
            [-half + i * step, y, -half + j * step]
        })
        .collect();
    let mut triangles = Vec::new();
    for j in 0..n - 1 {
        for i in 0..n - 1 {
            let a = (j * n + i) as u32;
            let (b, c, d) = (a + 1, a + n as u32, a + n as u32 + 1);
            triangles.push([a, c, b]);
            triangles.push([b, c, d]);
        }
    }
    let mut desc = ClothDesc::new(ClothId(CLOTH), at, triangles);
    desc.mass_per_area = 0.3;
    desc.thickness = 0.01;
    desc.stretch_compliance = 1.0e-5;
    desc.bend_compliance = 0.5;
    desc.damping = 0.1;
    let last = (n - 1) as u32;
    let n = n as u32;
    desc.pinned = vec![0, last, last * n, last * n + last];
    desc.solver = ClothSolver::VBD;
    desc.push_bodies = true;
    desc
}

/// A column of sand of radius `r` from `lo` to `hi` up, its points
/// `spacing` apart, each moved a little off the lattice.
fn column(spacing: f32, (r, lo, hi): (f32, f32, f32)) -> Vec<Vec3> {
    // A fixed scatter, so every run starts the same.
    let jitter = |k: u64| {
        let x = k.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        ((x >> 40) as f32 / (1u64 << 24) as f32) - 0.5
    };
    let n = (r / spacing).ceil() as i32;
    let m = ((hi - lo) / spacing).ceil() as i32;
    let mut out = Vec::new();
    let mut k = 0u64;
    for j in 0..m {
        for i in -n..=n {
            for l in -n..=n {
                k += 3;
                let x = (i as f32 + jitter(k)) * spacing;
                let z = (l as f32 + jitter(k + 1)) * spacing;
                if x * x + z * z <= r * r {
                    out.push([x, lo + (j as f32 + 0.5 + jitter(k + 2)) * spacing, z]);
                }
            }
        }
    }
    out
}

/// The sand points more than a centimetre under the sheet point above
/// them (`n` × `n` points, `half` each way).
fn under_sheet(sim: &Simulation, f: i32, (n, half): (usize, f32)) -> usize {
    let sheet = cloth(sim, f);
    let cell = |x: f32| (((x + half) / (2.0 * half)) * (n - 1) as f32).round();
    (points(sim, f).positions.iter())
        .filter(|p| {
            let (i, j) = (cell(p[0]), cell(p[2]));
            if i < 0.0 || j < 0.0 || i > (n - 1) as f32 || j > (n - 1) as f32 {
                return false;
            }
            p[1] < sheet.positions[j as usize * n + i as usize][1] - 0.01
        })
        .count()
}

#[test]
fn a_heap_on_a_loose_sheet_stays_on_top() {
    // Sand met the sheet once a frame where the frame before had left it;
    // a light sheet that sprang back under the heap went through grains
    // that had settled, and some ended up under it. Taking turns through
    // the frame (stepper_slices.rs) none do.
    let (n, half) = (25usize, 0.3f32);
    let frames = 16;
    let spacing = 0.012;
    let mut sand = MpmDesc::new(
        MpmId(crate::mpm_tests::MPM),
        MpmMaterial::sand(),
        MpmSource::Points {
            points: column(spacing, (0.08, 0.56, 0.9)),
        },
        spacing,
        [-0.45, 0.0, -0.45],
        [0.45, 1.25, 0.45],
    );
    sand.push_bodies = true;
    sand.friction = 0.5;
    let mut setup = scene(sand, frames);
    setup.cloths.push(loose_sheet(n, half, 0.55));
    let sim = run(setup, frames);
    for f in [8, 12, frames] {
        let under = under_sheet(&sim, f, (n, half));
        println!("frame {f}: {under} grains under the sheet");
        assert_eq!(under, 0, "frame {f}: {under} grains got under the sheet");
    }
}

/// A loose sheet dropped from 45 cm onto a resting 20 cm sand bed lands on
/// it. The sheet was laden by what its pushes would hold up, far more
/// than the sand behind a fast blow, so it slowed by about 0.4 m/s a
/// frame and was on the ground under the sand by frame 12.
#[test]
fn a_sheet_dropped_on_resting_sand_lands_on_it() {
    let frames = 72;
    let mut sheet = loose_sheet(13, 0.3, 0.45);
    sheet.pinned.clear();
    let setup = sandy([-0.6, 0.0, -0.15], [0.6, 0.2, 0.15], sheet, frames);
    let sim = run(setup, frames);
    let middle = |f: i32| cloth(&sim, f).positions[84][1];
    let top = |f: i32| {
        (points(&sim, f).positions.iter())
            .map(|p| p[1])
            .fold(f32::MIN, f32::max)
    };
    for f in [12, 24, frames] {
        println!(
            "frame {f}: sheet's middle at {:.3}, sand up to {:.3}",
            middle(f),
            top(f)
        );
        assert!(
            middle(f) > 0.14,
            "frame {f}: through the sand, at {}",
            middle(f)
        );
    }
}

/// The same drop with the cloth as the app makes it: XPBD, stiff (no
/// stretch), light and with air drag. XPBD cloth stepped the frame in 4
/// slices while sand ran several substeps against the same sheet in each,
/// so the sheet was flung up off the bed and the sand blew apart by
/// frame 24.
#[test]
fn an_app_sheet_dropped_on_resting_sand_lands_on_it() {
    let frames = 36;
    let mut sheet = loose_sheet(13, 0.3, 0.45);
    sheet.pinned.clear();
    sheet.solver = ClothSolver::Xpbd;
    sheet.mass_per_area = 0.2;
    sheet.stretch_compliance = 0.0;
    sheet.bend_compliance = 0.01;
    sheet.drag_normal = 0.2;
    let setup = sandy([-0.6, 0.0, -0.15], [0.6, 0.2, 0.15], sheet, frames);
    let sim = run(setup, frames);
    for f in [12, 16, 20, 24, 30, frames] {
        let (middle, sheet) = (cloth(&sim, f).positions[84][1], cloth(&sim, f));
        let sand = fastest(&points(&sim, f).velocities);
        println!("frame {f}: sheet's middle at {middle:.3}, fastest sand {sand:.2} m/s");
        let shakes = fastest(&sheet.velocities);
        assert!(
            (0.14..0.3).contains(&middle),
            "frame {f}: sheet's middle at {middle}"
        );
        assert!(shakes < 5.0, "frame {f}: the sheet shakes at {shakes} m/s");
        assert!(sand < 1.5, "frame {f}: the sand flies at {sand} m/s");
    }
}

/// A strip `width` wide and `length` long, two points across and `n`
/// along, `y` up, as the app makes a light ribbon: XPBD, stiff, with air
/// drag.
fn ribbon(n: usize, (length, width): (f32, f32), y: f32) -> ClothDesc {
    let at: Vec<Vec3> = (0..2 * n)
        .map(|p| {
            let (i, j) = ((p / 2) as f32, (p % 2) as f32);
            [
                -length / 2.0 + i * length / (n - 1) as f32,
                y,
                (j - 0.5) * width,
            ]
        })
        .collect();
    let triangles = (0..n as u32 - 1)
        .flat_map(|i| {
            let a = 2 * i;
            [[a, a + 1, a + 2], [a + 1, a + 3, a + 2]]
        })
        .collect();
    let mut desc = ClothDesc::new(ClothId(CLOTH), at, triangles);
    desc.solver = ClothSolver::Xpbd;
    desc.mass_per_area = 0.2;
    desc.thickness = 0.01;
    desc.stretch_compliance = 0.0;
    desc.bend_compliance = 0.01;
    desc.drag_normal = 0.2;
    desc.push_bodies = true;
    desc
}

/// A ribbon 10 cm wide (two sand points across), its points some 0.1 g
/// each, dropped on resting
/// sand comes to rest on it. Sand stops at the cloth as it was at the
/// slice's start, so it met a point again every substep and handed over
/// every stop: on the little sand that leant on it the point took many
/// times the speed it met the sand with, the other way, and the ribbon
/// sprang about at up to 150 m/s.
#[test]
fn a_light_ribbon_dropped_on_resting_sand_comes_to_rest() {
    let frames = 48;
    let mut strip = ribbon(9, (0.8, 0.1), 0.3);
    strip.mass_per_area = 0.02;
    let setup = sandy([-0.6, 0.0, -0.15], [0.6, 0.2, 0.15], strip, frames);
    let sim = run(setup, frames);
    for f in [12, 24, 36, frames] {
        let strip = cloth(&sim, f);
        let (low, shakes) = (lowest(&sim, f), fastest(&strip.velocities));
        let high = (strip.positions.iter())
            .map(|p| p[1])
            .fold(f32::MIN, f32::max);
        let sand = fastest(&points(&sim, f).velocities);
        println!(
            "frame {f}: ribbon from {low:.3} to {high:.3}, at most {shakes:.2} m/s, sand {sand:.2} m/s"
        );
        assert!(shakes < 2.0, "frame {f}: the ribbon shakes at {shakes} m/s");
        assert!(
            (0.12..0.3).contains(&low),
            "frame {f}: the ribbon's lowest point at {low}"
        );
        assert!(high < 0.35, "frame {f}: the ribbon sprang up to {high}");
        assert!(sand < 1.5, "frame {f}: the sand flies at {sand} m/s");
    }
}
