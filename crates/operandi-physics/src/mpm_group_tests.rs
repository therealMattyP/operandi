//! Material bodies that touch share one grid (stage 8, `mpm_group.rs`):
//! sand dropped on snow rests on it, an elastic skin holds the soil inside
//! it, a body alone steps exactly as it did, and bodies that can't share a
//! grid still pass through each other as before.

use crate::mpm_tests::*;
use crate::*;

const SAND_ID: u64 = MPM + 1;

/// A snow bed 20 cm deep on the ground and a sand block dropped onto it.
fn sand_on_snow(snow_cell: f32) -> SimSetup {
    let mut snow = slab(
        MpmMaterial::snow(),
        block([-0.4, 0.0, -0.05], [0.4, 0.2, 0.05]),
    );
    snow.cell_size = snow_cell;
    let mut sand = slab(
        MpmMaterial::sand(),
        block([-0.1, 0.4, -0.05], [0.1, 0.6, 0.05]),
    );
    sand.id = MpmId(SAND_ID);
    let mut s = scene(snow, SECOND);
    s.mpms.push(sand);
    s
}

fn lowest(p: &MpmFrame) -> f32 {
    p.positions.iter().map(|x| x[1]).fold(f32::MAX, f32::min)
}

/// On a shared grid the sand lands on the snow and stays above it.
#[test]
fn sand_dropped_on_snow_rests_on_it() {
    let sim = run(sand_on_snow(0.1), SECOND);
    let [snow, sand] = &all_points(&sim, SECOND)[..] else {
        panic!("two bodies")
    };
    assert!(
        lowest(sand) > top(snow) - 0.1,
        "sand {} sinks into snow topped at {}",
        lowest(sand),
        top(snow)
    );
}

/// Bodies on different cells can't share a grid: the sand falls through
/// the snow to the ground, as every pair of bodies did before.
#[test]
fn bodies_on_different_cells_still_pass_through() {
    let sim = run(sand_on_snow(0.08), SECOND);
    let sand = &all_points(&sim, SECOND)[1];
    assert!(
        lowest(sand) < 0.1,
        "sand reaches the ground ({})",
        lowest(sand)
    );
}

/// A body alone gives exactly the frames it gave before groups existed:
/// the same as the same body next to another one far away.
#[test]
fn a_body_alone_steps_as_before() {
    let alone = scene(slab(MpmMaterial::sand(), column()), 6);
    let mut far = slab(
        MpmMaterial::snow(),
        block([-0.2, 0.0, -0.05], [0.2, 0.2, 0.05]),
    );
    far.id = MpmId(SAND_ID);
    far.domain_min = [5.0, -0.3, -0.25];
    far.domain_max = [7.0, 1.5, 0.25];
    far.source = MpmSource::Points {
        points: block([5.8, 0.0, -0.05], [6.2, 0.2, 0.05]),
    };
    let mut beside = alone.clone();
    beside.mpms.push(far);
    let a = run(alone, 6);
    let b = run(beside, 6);
    for f in 1..=6 {
        assert_eq!(points(&a, f), points(&b, f), "frame {f}");
    }
}

/// A ball of soil inside an elastic skin, dropped on the ground: the flesh
/// stays inside the skin (on separate grids it fell straight out).
#[test]
fn an_elastic_skin_holds_its_flesh() {
    let (centre, radius, skin) = ([0.0f32, 0.5, 0.0], 0.3f32, 0.06f32);
    let spacing = 0.05;
    let (mut shell, mut flesh) = (Vec::new(), Vec::new());
    let n = (radius / spacing) as i32 + 1;
    for i in -n..=n {
        for j in -n..=n {
            for k in -1..=0 {
                let p = [
                    i as f32 * spacing,
                    j as f32 * spacing,
                    (k as f32 + 0.5) * spacing,
                ];
                let r = (p[0] * p[0] + p[1] * p[1]).sqrt();
                let at = [centre[0] + p[0], centre[1] + p[1], p[2]];
                if r < radius - skin {
                    flesh.push(at);
                } else if r < radius {
                    shell.push(at);
                }
            }
        }
    }
    let mut skin_desc = slab(MpmMaterial::elastic(), shell);
    skin_desc.youngs_modulus = 2.0e5;
    let mut flesh_desc = slab(MpmMaterial::soil(), flesh);
    flesh_desc.id = MpmId(SAND_ID);
    let mut s = scene(skin_desc, SECOND);
    s.mpms.push(flesh_desc);
    let sim = run(s, SECOND);
    let [skin, flesh] = &all_points(&sim, SECOND)[..] else {
        panic!("two bodies")
    };
    let mean = |p: &MpmFrame| {
        let n = p.positions.len() as f32;
        let sum = p
            .positions
            .iter()
            .fold([0.0f32; 2], |a, x| [a[0] + x[0], a[1] + x[1]]);
        [sum[0] / n, sum[1] / n]
    };
    let (c, f) = (mean(skin), mean(flesh));
    let apart = ((c[0] - f[0]).powi(2) + (c[1] - f[1]).powi(2)).sqrt();
    assert!(
        apart < 0.1,
        "the flesh's centre is {apart} m from the skin's"
    );
}
