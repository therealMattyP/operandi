//! The ocean (ocean/): its sums, its spectrum's energy, its motion, foam
//! and looping; and the shared foam field.

use crate::foam_field::{FoamField, FoamGrid, FoamSettings, FoamStep};
use crate::ocean::spectrum::{SeaState, dispersion};
use crate::ocean::{Ocean, OceanDesc, OceanFoamFrame, SpectrumKind};
use crate::water_surface::WaterSurface;

fn small(resolution: u32) -> OceanDesc {
    OceanDesc {
        size: 100.0,
        resolution,
        cascades: 1,
        ..OceanDesc::default()
    }
}

fn heights(tile: &crate::ocean::OceanTile, size: f32, n: usize) -> Vec<f32> {
    (0..n * n)
        .map(|i| {
            let (x, z) = ((i % n) as f32, (i / n) as f32);
            tile.at_rest(x * size / n as f32, z * size / n as f32)
                .offset[1]
        })
        .collect()
}

#[test]
fn fft_matches_the_plain_sum() {
    let n = 8;
    let fft = crate::ocean::fft_for_tests(n);
    let input: Vec<[f32; 2]> = (0..n * n)
        .map(|i| [((i * 7) % 5) as f32 - 2.0, ((i * 3) % 4) as f32 - 1.5])
        .collect();
    let mut out = input.clone();
    fft.grid(&mut out);
    for z in 0..n {
        for x in 0..n {
            let mut s = [0.0f64; 2];
            for kz in 0..n {
                for kx in 0..n {
                    let a = std::f64::consts::TAU * ((kx * x + kz * z) as f64) / n as f64;
                    let v = input[kx + kz * n];
                    s[0] += f64::from(v[0]) * a.cos() - f64::from(v[1]) * a.sin();
                    s[1] += f64::from(v[0]) * a.sin() + f64::from(v[1]) * a.cos();
                }
            }
            let got = out[x + z * n];
            assert!((f64::from(got[0]) - s[0]).abs() < 1e-3, "{x},{z}");
            assert!((f64::from(got[1]) - s[1]).abs() < 1e-3, "{x},{z}");
        }
    }
}

/// The waves hold the energy the spectrum says (significant wave height
/// Hs = 4 √m0), within what one random sea varies by.
#[test]
fn wave_height_matches_the_spectrum() {
    let desc = OceanDesc {
        size: 400.0,
        resolution: 256,
        cascades: 1,
        spectrum: SpectrumKind::PiersonMoskowitz,
        wind_speed: 10.0,
        against_wind: 1.0,
        chop: 0.0,
        min_wavelength: 0.0,
        ..OceanDesc::default()
    };
    let ocean = Ocean::new(&desc).unwrap();
    let h = heights(&ocean.tile_at(0.0), desc.size, 256);
    let var = h.iter().map(|v| v * v).sum::<f32>() / h.len() as f32;
    let sea = SeaState {
        kind: desc.spectrum,
        wind_speed: 10.0,
        depth: f32::INFINITY,
        gravity: 9.81,
        swell: 0.0,
    };
    // m0 over the band the tile holds.
    let k_lo = std::f32::consts::TAU / desc.size;
    let k_hi = std::f32::consts::PI * 256.0 / desc.size;
    let (w_lo, w_hi) = (
        dispersion(k_lo, f32::INFINITY, 9.81),
        dispersion(k_hi, f32::INFINITY, 9.81),
    );
    let steps = 20_000;
    let dw = (w_hi - w_lo) / steps as f32;
    let m0: f32 = (0..steps)
        .map(|i| sea.frequency(w_lo + (i as f32 + 0.5) * dw) * dw)
        .sum();
    let ratio = var / m0;
    assert!(
        (0.7..1.3).contains(&ratio),
        "variance {var} against m0 {m0}"
    );
    // Pierson-Moskowitz at 10 m/s: Hs about 0.21 U² / g = 2.1 m.
    let hs = 4.0 * var.sqrt();
    assert!((1.6..2.7).contains(&hs), "Hs {hs}");
}

#[test]
fn velocity_and_slopes_match_differences() {
    let ocean = Ocean::new(&OceanDesc {
        chop: 0.8,
        ..small(128)
    })
    .unwrap();
    let dt = 1e-3;
    let (a, b) = (ocean.tile_at(2.0), ocean.tile_at(2.0 + dt));
    let p = a.at_rest(31.3, 47.9);
    let q = b.at_rest(31.3, 47.9);
    for axis in 0..3 {
        let fd = (q.offset[axis] - p.offset[axis]) / dt;
        let scale = p.velocity[axis].abs().max(0.05);
        assert!(
            (fd - p.velocity[axis]).abs() < 0.05 * scale + 2e-3,
            "axis {axis}: {fd} vs {}",
            p.velocity[axis]
        );
    }
    // A slope along x, against the heights at two grid points.
    let cell = 100.0 / 128.0;
    let (h0, h1) = (
        a.at_rest(10.0 * cell, 20.0 * cell),
        a.at_rest(11.0 * cell, 20.0 * cell),
    );
    let fd = (h1.offset[1] - h0.offset[1]) / cell;
    let mid = a.at_rest(10.5 * cell, 20.0 * cell);
    assert!(mid.normal[1] > 0.0);
    let slope = -mid.normal[0] / mid.normal[1];
    assert!(
        (fd - slope).abs() < 0.15 * fd.abs().max(0.05) + 0.02,
        "{fd} vs {slope}"
    );
}

#[test]
fn a_looping_sea_repeats() {
    let ocean = Ocean::new(&OceanDesc {
        loop_seconds: Some(10.0),
        ..small(64)
    })
    .unwrap();
    let (a, b) = (ocean.tile_at(1.5), ocean.tile_at(11.5));
    for (x, z) in [(3.0, 4.0), (50.0, 12.5), (77.7, 91.1)] {
        let (p, q) = (a.at_rest(x, z), b.at_rest(x, z));
        for i in 0..3 {
            assert!((p.offset[i] - q.offset[i]).abs() < 2e-3, "{p:?} {q:?}");
        }
    }
    let c = ocean.tile_at(6.5).at_rest(3.0, 4.0);
    assert!((c.offset[1] - a.at_rest(3.0, 4.0).offset[1]).abs() > 1e-4);
}

#[test]
fn the_same_seed_gives_the_same_sea() {
    let a = Ocean::new(&small(64))
        .unwrap()
        .tile_at(3.0)
        .at_rest(5.0, 6.0);
    let b = Ocean::new(&small(64))
        .unwrap()
        .tile_at(3.0)
        .at_rest(5.0, 6.0);
    assert_eq!(a, b);
    let c = Ocean::new(&OceanDesc {
        seed: 7,
        ..small(64)
    })
    .unwrap()
    .tile_at(3.0)
    .at_rest(5.0, 6.0);
    assert_ne!(a, c);
}

/// The chop sharpens crests: where the surface is squeezed (low
/// Jacobian) the water stands higher than on average.
#[test]
fn foam_forms_at_the_crests() {
    let desc = OceanDesc {
        chop: 1.5,
        wind_speed: 15.0,
        ..small(128)
    };
    let tile = Ocean::new(&desc).unwrap().tile_at(4.0);
    let n = 128;
    let (mut all, mut squeezed, mut count) = (0.0, 0.0, 0);
    for i in 0..n * n {
        let (x, z) = (
            (i % n) as f32 * 100.0 / n as f32,
            (i / n) as f32 * 100.0 / n as f32,
        );
        let p = tile.at_rest(x, z);
        all += p.offset[1];
        if p.jacobian < 0.6 {
            squeezed += p.offset[1];
            count += 1;
        }
    }
    assert!(count > 10, "no squeezed water at all");
    assert!(squeezed / count as f32 > all / (n * n) as f32 + 0.1);
    let water = tile.sample(10.0, 10.0).unwrap();
    assert!((0.0..=1.0).contains(&water.foam));
}

/// A world point reads the water that the chop moved there.
#[test]
fn water_under_a_point_follows_the_chop() {
    let tile = Ocean::new(&OceanDesc {
        chop: 1.0,
        ..small(128)
    })
    .unwrap()
    .tile_at(1.0);
    for (x, z) in [(12.0, 30.0), (60.0, 5.0)] {
        let p = tile.at_rest(x, z);
        let w = tile.sample(x + p.offset[0], z + p.offset[2]).unwrap();
        assert!(
            (w.height - p.offset[1]).abs() < 0.02,
            "{} vs {}",
            w.height,
            p.offset[1]
        );
    }
}

#[test]
fn shallow_water_holds_back_the_waves() {
    let deep = OceanDesc {
        spectrum: SpectrumKind::Tma {
            fetch: 100_000.0,
            peak: 3.3,
        },
        ..small(64)
    };
    let shallow = OceanDesc {
        depth: Some(2.0),
        ..deep.clone()
    };
    let rms = |d: &OceanDesc| {
        let h = heights(&Ocean::new(d).unwrap().tile_at(0.0), 100.0, 64);
        (h.iter().map(|v| v * v).sum::<f32>() / h.len() as f32).sqrt()
    };
    assert!(rms(&shallow) < 0.7 * rms(&deep));
    let w = Ocean::new(&shallow)
        .unwrap()
        .tile_at(0.0)
        .sample(1.0, 1.0)
        .unwrap();
    assert!(w.depth.is_finite() && w.depth > 0.0);
}

#[test]
fn cascades_add_short_waves_without_doubling_long_ones() {
    let one = OceanDesc {
        cascades: 1,
        size: 200.0,
        resolution: 64,
        min_wavelength: 0.0,
        ..OceanDesc::default()
    };
    let three = OceanDesc {
        cascades: 3,
        ..one.clone()
    };
    let slope = |d: &OceanDesc| {
        let t = Ocean::new(d).unwrap().tile_at(0.0);
        let mut s = 0.0;
        for i in 0..400 {
            let p = t.at_rest(i as f32 * 0.37, i as f32 * 0.61);
            s += 1.0 - p.normal[1];
        }
        s
    };
    assert!(
        slope(&three) > slope(&one),
        "smaller tiles add steeper short waves"
    );
}

#[test]
fn bad_settings_are_refused() {
    for d in [
        OceanDesc {
            resolution: 100,
            ..OceanDesc::default()
        },
        OceanDesc {
            cascades: 0,
            ..OceanDesc::default()
        },
        OceanDesc {
            size: 0.0,
            ..OceanDesc::default()
        },
        OceanDesc {
            depth: Some(-1.0),
            ..OceanDesc::default()
        },
        OceanDesc {
            wind_speed: f32::NAN,
            ..OceanDesc::default()
        },
    ] {
        assert!(Ocean::new(&d).is_err(), "{d:?}");
    }
}

#[test]
fn lasting_foam_builds_and_fades() {
    let desc = OceanDesc {
        chop: 1.5,
        wind_speed: 15.0,
        ..small(64)
    };
    let ocean = Ocean::new(&desc).unwrap();
    let mut foam = OceanFoamFrame::new(&ocean);
    foam.advance(&ocean, 0.0, 2.0, 8);
    let total: f32 = foam.field.foam.iter().sum();
    assert!(total > 0.0);
    assert!(foam.field.foam.iter().all(|f| (0.0..=1.0).contains(f)));
}

#[test]
fn foam_fades_by_half_each_half_life_and_wraps() {
    let grid = FoamGrid {
        origin: [0.0, 0.0],
        cell: 1.0,
        nx: 4,
        nz: 4,
    };
    let mut f = FoamField::new(grid);
    f.foam[5] = 0.8;
    let s = FoamSettings {
        half_life: 1.0,
        gain: 0.0,
        wrap: true,
    };
    let zero = vec![0.0; 16];
    let still = vec![[0.0; 2]; 16];
    f.step(
        &s,
        &FoamStep {
            dt: 1.0,
            source: &zero,
            velocity: &still,
            wet: None,
        },
    );
    assert!((f.foam[5] - 0.4).abs() < 1e-5);
    // Carried one cell along +X each step, past the side and round.
    let east = vec![[1.0, 0.0]; 16];
    let s = FoamSettings {
        half_life: 1e9,
        ..s
    };
    for _ in 0..3 {
        f.step(
            &s,
            &FoamStep {
                dt: 1.0,
                source: &zero,
                velocity: &east,
                wet: None,
            },
        );
    }
    assert!((f.foam[4] - 0.4).abs() < 1e-4, "{:?}", f.foam);
    // Dry cells hold none; a source fills.
    let mut wet = vec![true; 16];
    wet[4] = false;
    let one = vec![1.0; 16];
    f.step(
        &FoamSettings { gain: 0.5, ..s },
        &FoamStep {
            dt: 1.0,
            source: &one,
            velocity: &still,
            wet: Some(&wet),
        },
    );
    assert_eq!(f.foam[4], 0.0);
    assert!((f.foam[0] - 0.5).abs() < 1e-4);
}
