//! Smoke and fire in Cycles (volumes.rs): a ball of smoke darkens what is
//! behind it, a hot or burning ball glows, a ball read from a .vdb file
//! renders like the same voxels handed over in memory, and a flame sheet a
//! voxel thick renders smooth instead of striped.
#![cfg_attr(not(feature = "cycles"), allow(dead_code))]
use super::volumes::{RenderVolume, VolumeGrids, VolumeLook};
use super::*;
use std::sync::Arc;

const N: u32 = 24;

/// A ball of `value` filling an N³ box 1 m wide around the origin (soft
/// edge), zero outside.
fn ball(value: f32) -> Vec<f32> {
    let n = N as usize;
    let mut v = vec![0.0; n * n * n];
    for z in 0..n {
        for y in 0..n {
            for x in 0..n {
                let p = [x, y, z].map(|c| (c as f32 + 0.5) / N as f32 - 0.5);
                let r = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
                let w = ((0.45 - r) / 0.05).clamp(0.0, 1.0);
                v[x + n * (y + n * z)] = value * w;
            }
        }
    }
    v
}

fn identity() -> [f32; 12] {
    [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]
}

fn dense(density: f32, temperature: f32, flame: f32) -> VolumeGrids {
    let grid = |v: f32| Arc::new(if v > 0.0 { ball(v) } else { Vec::new() });
    VolumeGrids::Dense {
        dims: [N; 3],
        origin: [-0.5; 3],
        voxel_size: 1.0 / N as f32,
        density: grid(density),
        temperature: grid(temperature),
        flame: grid(flame),
    }
}

fn volume(grids: VolumeGrids, look: VolumeLook) -> RenderVolume {
    RenderVolume {
        grids,
        cutoff: 1.0e-4,
        transform: identity(),
        look,
        name: "Smoke".into(),
    }
}

/// A white wall behind the origin, seen straight on, lit by the studio sun.
fn wall() -> Vec<RenderMesh> {
    let mut scene = Scene::default();
    scene.new_mesh().unwrap();
    let item = scene.items.last_mut().unwrap();
    item.mesh = operandi_core::mesh::Mesh::box_mesh(DVec3::ZERO, DVec3::new(6.0, 6.0, 0.1), 1)
        .unwrap()
        .into();
    item.transform.translation = DVec3::new(0.0, 0.0, -1.5);
    scene_meshes(&scene).unwrap()
}

fn settings(volumes: Vec<RenderVolume>) -> Settings {
    let eye = DVec3::new(0.0, 0.0, 4.0);
    let mut s = Settings::studio(
        32,
        32,
        View::perspective(eye, DVec3::X, DVec3::Y, DVec3::NEG_Z, 0.2),
    );
    s.samples = 16;
    s.gpu = false;
    s.denoise = false;
    s.threads = 2;
    s.volumes = volumes;
    s
}

/// Mean RGB of the picture's middle 8 x 8 pixels.
fn middle(image: &Image) -> [f32; 3] {
    let w = image.width as usize;
    let mut sum = [0.0; 3];
    for y in 12..20 {
        for x in 12..20 {
            let i = (y * w + x) * 4;
            for (c, s) in sum.iter_mut().enumerate() {
                *s += image.rgba[i + c];
            }
        }
    }
    sum.map(|v| v / 64.0)
}

/// True (and says so) when the library renders without volumes: built
/// without OpenVDB and NanoVDB. An out-of-date library fails the test.
#[cfg(feature = "cycles")]
fn no_volumes() -> bool {
    super::ffi::check_abi().unwrap();
    let none = !volumes_supported();
    if none {
        eprintln!("skipped: this Cycles library has no OpenVDB/NanoVDB");
    }
    none
}

fn luminance(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

#[cfg(feature = "cycles")]
#[test]
fn smoke_darkens_the_wall_behind_it() {
    if no_volumes() {
        return;
    }
    let meshes = wall();
    let clear = middle(&render(&meshes, &settings(Vec::new())).unwrap());
    let look = VolumeLook {
        density: 20.0,
        color: [0.2, 0.2, 0.2],
        ..VolumeLook::default()
    };
    let smoky =
        middle(&render(&meshes, &settings(vec![volume(dense(1.0, 0.0, 0.0), look)])).unwrap());
    assert!(
        luminance(smoky) < 0.5 * luminance(clear),
        "smoke {smoky:?} vs clear {clear:?}"
    );
}

/// Smoke before the wall, and fire alone in the dark, on the graphics card
/// and on the processor. Ignored by default: it needs a card, and Cycles
/// first builds its programs for that card, which takes minutes.
#[cfg(feature = "cycles")]
#[test]
#[ignore = "needs a graphics card; run with --ignored"]
fn the_graphics_card_renders_volumes_like_the_processor() {
    assert!(!no_volumes(), "this library can't render volumes");
    let smoke = VolumeLook {
        density: 20.0,
        color: [0.2, 0.2, 0.2],
        ..VolumeLook::default()
    };
    let fire = VolumeLook {
        density: 2.0,
        flame_strength: 5.0,
        flame_color: [1.0, 0.5, 0.1],
        ..VolumeLook::default()
    };
    let before_a_wall = settings(vec![volume(dense(1.0, 0.0, 0.0), smoke)]);
    let mut in_the_dark = settings(vec![volume(dense(1.0, 0.0, 1.0), fire)]);
    in_the_dark.sun_strength = 0.0;
    in_the_dark.world.clear();
    for (name, meshes, mut s) in [
        ("smoke", wall(), before_a_wall),
        ("fire", Vec::new(), in_the_dark),
    ] {
        s.samples = 64;
        let processor = middle(&render(&meshes, &s).unwrap());
        s.gpu = true;
        let image = render(&meshes, &s).unwrap();
        assert!(image.used_gpu, "{name} rendered on {}", image.device);
        let card = middle(&image);
        eprintln!("{name}: {} {card:?}, processor {processor:?}", image.device);
        let (a, b) = (luminance(card), luminance(processor));
        assert!(b > 0.0 && (a - b).abs() < 0.1 * b, "{name}: {a} vs {b}");
    }
}

#[cfg(feature = "cycles")]
#[test]
fn heat_and_flame_glow() {
    if no_volumes() {
        return;
    }
    // Nothing else in the scene: only the volume can light the picture.
    let mut s = settings(Vec::new());
    s.sun_strength = 0.0;
    s.world.clear();
    let dark = middle(&render(&[], &s).unwrap());
    let hot = VolumeLook {
        density: 2.0,
        blackbody_intensity: 1.0,
        ..VolumeLook::default()
    };
    s.volumes = vec![volume(dense(1.0, 1500.0, 0.0), hot)];
    let glow = middle(&render(&[], &s).unwrap());
    assert!(
        luminance(glow) > luminance(dark) + 0.01,
        "heat {glow:?} vs {dark:?}"
    );
    // Blackbody at ~1800 K is red over blue.
    assert!(glow[0] > glow[2], "{glow:?}");
    let burning = VolumeLook {
        density: 2.0,
        flame_strength: 5.0,
        flame_color: [1.0, 0.5, 0.1],
        ..VolumeLook::default()
    };
    s.volumes = vec![volume(dense(1.0, 0.0, 1.0), burning)];
    let flame = middle(&render(&[], &s).unwrap());
    assert!(luminance(flame) > luminance(dark) + 0.05, "flame {flame:?}");
    assert!(flame[0] > flame[1] && flame[1] > flame[2], "{flame:?}");
    // The viewport's fire: the temperature grid through a hot range.
    let fire = VolumeLook {
        density: 2.0,
        fire: super::volumes::Fire {
            strength: 4.0,
            low: 100.0,
            high: 1000.0,
            color: [1.0, 0.45, 0.12],
            blackbody: 1.0,
            ..Default::default()
        },
        ..VolumeLook::default()
    };
    s.volumes = vec![volume(dense(1.0, 800.0, 0.0), fire)];
    let warm = middle(&render(&[], &s).unwrap());
    s.volumes = vec![volume(dense(1.0, 50.0, 0.0), fire)];
    let cold = middle(&render(&[], &s).unwrap());
    assert!(luminance(warm) > luminance(dark) + 0.05, "fire {warm:?}");
    assert!(
        luminance(cold) < luminance(dark) + 0.01,
        "below the range {cold:?}"
    );
    // Half flat colour, half blackbody: Cycles keeps the blend node, which
    // once crashed its volume optimiser.
    let half = VolumeLook {
        fire: super::volumes::Fire {
            blackbody: 0.5,
            ..fire.fire
        },
        ..fire
    };
    s.volumes = vec![volume(dense(1.0, 800.0, 0.0), half)];
    let blend = middle(&render(&[], &s).unwrap());
    assert!(
        luminance(blend) > luminance(dark) + 0.05,
        "half blackbody {blend:?}"
    );
    // Flame Core: the hottest fire turns the core colour (blue here).
    let cored = VolumeLook {
        fire: super::volumes::Fire {
            core: 1.0,
            core_color: [0.1, 0.2, 0.8],
            core_range: [500.0, 900.0],
            ..fire.fire
        },
        ..fire
    };
    s.volumes = vec![volume(dense(1.0, 1000.0, 0.0), cored)];
    let blue = middle(&render(&[], &s).unwrap());
    assert!(blue[2] > blue[0], "a blue core {blue:?}");
    s.volumes = vec![volume(dense(1.0, 1000.0, 0.0), fire)];
    let white = middle(&render(&[], &s).unwrap());
    assert!(white[0] >= white[2], "no core, blackbody {white:?}");
}

/// Mean RGB of a 6 x 8 patch of the picture's middle rows, from column `x`.
fn patch(image: &Image, x: usize) -> [f32; 3] {
    let w = image.width as usize;
    let mut sum = [0.0; 3];
    for y in 12..20 {
        for x in x..x + 6 {
            let i = (y * w + x) * 4;
            for (c, s) in sum.iter_mut().enumerate() {
                *s += image.rgba[i + c];
            }
        }
    }
    sum.map(|v| v / 48.0)
}

/// 1 in the voxels left of the middle (x < 0), 0 elsewhere: x is the
/// fastest index in memory, so a mix-up of axes moves it.
fn left_half() -> Vec<f32> {
    let n = N as usize;
    let mut v = vec![0.0; n * n * n];
    for z in 0..n {
        for y in 0..n {
            for x in 0..n / 2 {
                v[x + n * (y + n * z)] = 1.0;
            }
        }
    }
    v
}

/// The N³ box around the origin with `density` and no heat or flame.
fn smoke_only(density: Vec<f32>) -> VolumeGrids {
    VolumeGrids::Dense {
        dims: [N; 3],
        origin: [-0.5; 3],
        voxel_size: 1.0 / N as f32,
        density: Arc::new(density),
        temperature: Arc::new(Vec::new()),
        flame: Arc::new(Vec::new()),
    }
}

#[cfg(feature = "cycles")]
#[test]
fn smoke_stays_where_its_voxels_are() {
    if no_volumes() {
        return;
    }
    // Seen from the front, the left of the wall is darker than the right.
    let grids = smoke_only(left_half());
    let look = VolumeLook {
        density: 4.0,
        ..VolumeLook::default()
    };
    let s = settings(vec![volume(grids, look)]);
    let image = render(&wall(), &s).unwrap();
    let (dark, light) = (patch(&image, 8), patch(&image, 18));
    assert!(
        luminance(dark) + 0.05 < luminance(light),
        "left {dark:?} vs right {light:?}"
    );
}

#[cfg(feature = "cycles")]
#[test]
fn a_vdb_file_renders_like_the_same_voxels_in_memory() {
    if no_volumes() {
        return;
    }
    use operandi_core::vdb_write::{DenseGrid, write_vdb};
    // Lopsided on purpose: both paths must agree on which axis is which.
    let density = left_half();
    let dir = std::env::temp_dir().join(format!("operandi-volume-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("ball.vdb");
    let grids = [DenseGrid {
        name: "density",
        dims: [N; 3],
        values: &density,
        background: 0.0,
    }];
    write_vdb(
        &path,
        DVec3::splat(-0.5),
        1.0 / f64::from(N),
        &grids,
        1.0e-4,
    )
    .unwrap();
    let look = VolumeLook {
        density: 20.0,
        color: [0.2, 0.2, 0.2],
        ..VolumeLook::default()
    };
    let meshes = wall();
    let memory = render(
        &meshes,
        &settings(vec![volume(smoke_only(density.clone()), look)]),
    )
    .unwrap();
    let file = VolumeGrids::File {
        path: path.to_string_lossy().into_owned(),
        density: "density".into(),
        temperature: String::new(),
        flame: String::new(),
    };
    let read = render(&meshes, &settings(vec![volume(file, look)])).unwrap();
    std::fs::remove_dir_all(&dir).ok();
    for x in [8, 18] {
        let (a, b) = (patch(&memory, x), patch(&read, x));
        assert!(
            (luminance(a) - luminance(b)).abs() < 0.02,
            "column {x}: memory {a:?} vs file {b:?}"
        );
    }
}

fn fixture(name: &str) -> String {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/volumes")
        .join(name)
        .to_string_lossy()
        .into_owned()
}

/// A shown VDB Volume renders from its file with the grids, placement and
/// density the viewport uses; a hidden one and one without a file don't,
/// and one that can't be read is named.
#[test]
fn scene_volumes_follow_the_viewport() {
    use operandi_core::volume::Volume;
    let mut scene = Scene::default();
    let shown = Volume {
        file: fixture("sphere.vdb"),
        density: 2.0,
        unit_scale: 0.5,
        emission: 3.0,
        ..Volume::default()
    };
    let id = scene.add_volume(shown.clone()).unwrap();
    scene.item_mut(id).unwrap().transform.translation = DVec3::new(1.0, 2.0, 3.0);
    let hidden = scene.add_volume(shown.clone()).unwrap();
    scene.item_mut(hidden).unwrap().visible = false;
    scene
        .add_volume(Volume {
            file: String::new(),
            ..Volume::default()
        })
        .unwrap();
    let broken = scene
        .add_volume(Volume {
            file: fixture("no-such-file.vdb"),
            ..Volume::default()
        })
        .unwrap();
    let (volumes, failed) = super::volumes::scene_volumes(&scene);
    assert_eq!(volumes.len(), 1, "{volumes:?}");
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(failed[0].starts_with(&scene.item(broken).unwrap().name));
    let v = &volumes[0];
    assert_eq!(v.name, scene.item(id).unwrap().name);
    let VolumeGrids::File {
        path,
        density,
        temperature,
        flame,
    } = &v.grids
    else {
        panic!("{:?}", v.grids);
    };
    assert_eq!(path, &fixture("sphere.vdb"));
    assert_eq!(
        (density.as_str(), temperature.as_str()),
        ("density", "temperature")
    );
    assert!(flame.is_empty());
    // The item's move and Unit Scale: row-major, translation last per row.
    assert_eq!([v.transform[0], v.transform[5], v.transform[10]], [0.5; 3]);
    assert_eq!(
        [v.transform[3], v.transform[7], v.transform[11]],
        [1.0, 2.0, 3.0]
    );
    // The fixture's voxels are 0.1 wide: 2 * 4 / 0.1 per unit of density.
    assert!((v.look.density - 80.0).abs() < 1e-3, "{}", v.look.density);
    assert!(v.look.fire.strength > 0.0 && v.look.fire.high > v.look.fire.low);
}

/// Voxels across the tilted sheet's box.
const SHEET_N: u32 = 32;
/// The sheet's plane is y = SHEET_SLOPE · x, so it crosses the voxel rows.
const SHEET_SLOPE: f32 = 0.3;

/// A flame sheet about a voxel thick: 1 on the plane, falling to 0 one
/// voxel either side, the same at every depth (z), so a pixel looking down
/// -z sees the grid's value at one spot of the sheet.
fn tilted_sheet() -> Vec<f32> {
    let n = SHEET_N as usize;
    let voxel = 1.0 / SHEET_N as f32;
    let across = (1.0 + SHEET_SLOPE * SHEET_SLOPE).sqrt();
    let mut v = vec![0.0; n * n * n];
    for z in 0..n {
        for y in 0..n {
            for x in 0..n {
                let [px, py] = [x, y].map(|c| (c as f32 + 0.5) * voxel - 0.5);
                let d = (py - SHEET_SLOPE * px) / across;
                v[x + n * (y + n * z)] = (1.0 - d.abs() / voxel).max(0.0);
            }
        }
    }
    v
}

/// How much the sheet's brightest pixel changes along it: the spread
/// (standard deviation over mean) of each column's peak, over the middle
/// of the picture, each averaged with its neighbours to quiet the noise
/// (a stripe is several columns wide).
fn ripple(image: &Image) -> f32 {
    let (w, h) = (image.width as usize, image.height as usize);
    let peak = |x: usize| {
        (0..h)
            .map(|y| {
                let i = (y * w + x) * 4;
                luminance([image.rgba[i], image.rgba[i + 1], image.rgba[i + 2]])
            })
            .fold(0.0, f32::max)
    };
    let peaks: Vec<f32> = (w / 6..w - w / 6)
        .map(|x| (peak(x - 1) + peak(x) + peak(x + 1)) / 3.0)
        .collect();
    let n = peaks.len() as f32;
    let mean = peaks.iter().sum::<f32>() / n;
    let spread = (peaks.iter().map(|p| (p - mean).powi(2)).sum::<f32>() / n).sqrt();
    spread / mean.max(1e-6)
}

#[cfg(feature = "cycles")]
#[test]
fn a_thin_flame_sheet_renders_smooth_not_striped() {
    if no_volumes() {
        return;
    }
    let sheet = Arc::new(tilted_sheet());
    let grids = VolumeGrids::Dense {
        dims: [SHEET_N; 3],
        origin: [-0.5; 3],
        voxel_size: 1.0 / SHEET_N as f32,
        density: sheet.clone(),
        temperature: Arc::new(Vec::new()),
        flame: sheet,
    };
    // Close up on the band the sheet crosses, about three pixels a voxel,
    // and only the sheet lights the picture.
    let eye = DVec3::new(0.0, 0.0, 4.0);
    let mut s = Settings::studio(
        64,
        24,
        View::perspective(eye, DVec3::X, DVec3::Y, DVec3::NEG_Z, 0.03),
    );
    s.samples = 96;
    s.gpu = false;
    s.denoise = false;
    s.threads = 2;
    s.sun_strength = 0.0;
    s.world.clear();
    let mut look = VolumeLook {
        density: 0.1,
        flame_strength: 1.0,
        flame_color: [1.0, 1.0, 1.0],
        ..VolumeLook::default()
    };
    assert!(look.smooth, "smooth sampling is the default");
    s.volumes = vec![volume(grids.clone(), look)];
    let smooth = ripple(&render(&[], &s).unwrap());
    look.smooth = false;
    s.volumes = vec![volume(grids, look)];
    let linear = ripple(&render(&[], &s).unwrap());
    eprintln!("ripple along the sheet: smooth {smooth:.3}, linear {linear:.3}");
    // Measured: linear 0.110, smooth 0.050 (the rest is noise).
    assert!(linear > 0.08, "linear sampling shows the voxels: {linear}");
    assert!(smooth < 0.7 * linear, "smooth {smooth} vs linear {linear}");
}
