//! VDB Volume items (volume.rs) and reading their voxels into bricks
//! (volume_bricks.rs): Add Item, one undo step per change, channels,
//! save/reopen at native version 71 and refused by a version 70 reader,
//! files read whole, in halves and at a coarser stride, and damaged files
//! refused with an error instead of a crash.
use glam::DVec3;
use operandi_core::channels::{self, Target};
use operandi_core::item_list::AddItemKind;
use operandi_core::vdb_write::{DenseGrid, write_vdb};
use operandi_core::volume::Volume;
use operandi_core::volume_bricks::{self, BRICK, EMPTY, LoadOptions};
use operandi_core::volume_memory::{self, DenseVolume};
use operandi_core::*;
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/volumes"
    ))
    .join(name)
}

fn version(bytes: &[u8]) -> u64 {
    let doc: serde_json::Value = serde_json::from_slice(bytes).unwrap();
    doc["version"].as_u64().unwrap()
}

fn new_volume(e: &mut Editor) -> u64 {
    e.dispatch(Command::AddItem(AddItemKind::Volume)).unwrap();
    let id = e.scene.selection.item.unwrap();
    assert!(e.scene.item(id).unwrap().is_volume());
    id
}

#[test]
fn the_sphere_reads_into_bricks_with_both_grids() {
    let b = volume_bricks::load(&fixture("sphere.vdb"), &LoadOptions::default()).unwrap();
    assert_eq!(b.density_grid, "density");
    assert_eq!(b.temperature_grid.as_deref(), Some("temperature"));
    assert_eq!(
        b.grids,
        vec!["density".to_string(), "temperature".to_string()]
    );
    assert!(!b.guessed_density);
    assert_eq!(b.stride, 1);
    // Radius 6 around the origin: index -6..6 spans the leaves at -8 and 0
    // on each axis, 2 x 2 x 2 bricks.
    assert_eq!(b.slots, [2, 2, 2]);
    assert_eq!(b.origin, glam::IVec3::splat(-8));
    assert_eq!(b.bricks, 8);
    assert_eq!(b.indirection.iter().filter(|&&s| s != EMPTY).count(), 8);
    assert_eq!(
        b.atlas.len(),
        (b.atlas_bricks.iter().product::<u32>() * (BRICK * BRICK * BRICK) as u32) as usize
    );
    assert!((b.voxel_size - 0.1).abs() < 1e-9);
    // The densest voxel is the centre's, 1.
    assert!(
        (b.density_range[1] - 1.0).abs() < 1e-3,
        "{:?}",
        b.density_range
    );
    // Heat only in the upper half, between 0 and 1.
    let [lo, hi] = b.temperature_range;
    assert!(
        0.0 < lo && lo < hi && hi <= 1.0,
        "{:?}",
        b.temperature_range
    );
    // The active voxels' box from the header: index -5..5 (radius below 6)
    // plus half a voxel, at 0.1 a voxel.
    for k in 0..3 {
        assert!(
            (b.file_bounds[0][k] + 0.55).abs() < 1e-6,
            "{:?}",
            b.file_bounds
        );
        assert!(
            (b.file_bounds[1][k] - 0.55).abs() < 1e-6,
            "{:?}",
            b.file_bounds
        );
    }
    // The bricks' box is whole bricks: index -8..8, less half a voxel.
    assert!((b.bounds[0].x + 0.85).abs() < 1e-6 && (b.bounds[1].x - 0.75).abs() < 1e-6);
    // The centre voxel's density sits where the indirection says.
    let centre = glam::IVec3::ZERO - b.origin;
    let slot = centre / BRICK;
    let s = b.indirection[(slot.z * 4 + slot.y * 2 + slot.x) as usize] as usize;
    let ab = b.atlas_bricks.map(|n| n as usize);
    let (cx, cy, cz) = (s % ab[0], (s / ab[0]) % ab[1], s / (ab[0] * ab[1]));
    let local = (centre - slot * BRICK).as_uvec3();
    let dim = [ab[0] * 8, ab[1] * 8];
    let at = ((cz * 8 + local.z as usize) * dim[1] + cy * 8 + local.y as usize) * dim[0]
        + cx * 8
        + local.x as usize;
    let d = half::f16::from_bits(b.atlas[at][0]).to_f32();
    assert!((d - 1.0).abs() < 1e-3, "centre density {d}");
}

#[test]
fn half_float_files_read_the_same() {
    let full = volume_bricks::load(&fixture("sphere.vdb"), &LoadOptions::default()).unwrap();
    let half = volume_bricks::load(&fixture("sphere-half.vdb"), &LoadOptions::default()).unwrap();
    assert_eq!(full.slots, half.slots);
    assert_eq!(full.bricks, half.bricks);
    assert_eq!(
        full.atlas, half.atlas,
        "the atlas is half floats either way"
    );
}

#[test]
fn a_tight_memory_cap_reads_every_other_voxel() {
    let options = LoadOptions {
        max_bytes: 4 * 512 * 4,
        ..Default::default()
    };
    let b = volume_bricks::load(&fixture("sphere.vdb"), &options).unwrap();
    assert!(b.stride >= 2, "stride {}", b.stride);
    assert!(b.atlas_bytes() <= 4 * 512 * 4 || b.bricks == 1);
    assert!((b.voxel_size - 0.1 * f64::from(b.stride)).abs() < 1e-9);
    // Same place in the world, coarser.
    let full = volume_bricks::load(&fixture("sphere.vdb"), &LoadOptions::default()).unwrap();
    assert!((b.file_bounds[0] - full.file_bounds[0]).length() < 1e-9);
}

#[test]
fn grids_are_picked_by_name_and_wrong_names_say_so() {
    let only_density = LoadOptions {
        temperature_grid: "density".into(),
        ..Default::default()
    };
    // Temperature named as the density grid itself: shown without fire.
    let b = volume_bricks::load(&fixture("sphere.vdb"), &only_density).unwrap();
    assert_eq!(b.temperature_grid, None);
    let as_density = LoadOptions {
        density_grid: "TEMPERATURE".into(),
        ..Default::default()
    };
    let b = volume_bricks::load(&fixture("sphere.vdb"), &as_density).unwrap();
    assert_eq!(
        b.density_grid, "temperature",
        "names match case-insensitively"
    );
    let missing = LoadOptions {
        density_grid: "smoke".into(),
        ..Default::default()
    };
    let e = volume_bricks::load(&fixture("sphere.vdb"), &missing).unwrap_err();
    assert!(e.contains("smoke"), "{e}");
    let cut = LoadOptions {
        cutoff: 2.0,
        ..Default::default()
    };
    let e = volume_bricks::load(&fixture("sphere.vdb"), &cut).unwrap_err();
    assert!(e.contains("Density Cutoff"), "{e}");
}

#[test]
fn damaged_and_foreign_files_are_errors_not_crashes() {
    let dir = std::env::temp_dir().join(format!("operandi-vdb-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let bytes = std::fs::read(fixture("sphere.vdb")).unwrap();
    // Cut short at many places, and with bytes flipped through it.
    for cut in [
        0,
        4,
        8,
        64,
        200,
        700,
        bytes.len() / 3,
        bytes.len() / 2,
        bytes.len() - 10,
    ] {
        let path = dir.join(format!("cut-{cut}.vdb"));
        std::fs::write(&path, &bytes[..cut]).unwrap();
        assert!(
            volume_bricks::load(&path, &LoadOptions::default()).is_err(),
            "cut at {cut}"
        );
    }
    for at in (100..bytes.len()).step_by(997) {
        let mut damaged = bytes.clone();
        for b in &mut damaged[at..(at + 16).min(bytes.len())] {
            *b ^= 0xa5;
        }
        let path = dir.join("flipped.vdb");
        std::fs::write(&path, &damaged).unwrap();
        // Either refused or read; never a crash.
        let _ = volume_bricks::load(&path, &LoadOptions::default());
    }
    let text = dir.join("not.vdb");
    std::fs::write(&text, b"this is not a volume at all, just some text").unwrap();
    let e = volume_bricks::load(&text, &LoadOptions::default()).unwrap_err();
    assert!(e.contains("Not an OpenVDB file"), "{e}");
    let e = volume_bricks::load(&dir.join("missing.vdb"), &LoadOptions::default()).unwrap_err();
    assert!(e.contains("Can't open"), "{e}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn add_item_makes_an_empty_volume_in_one_undo_step() {
    let mut e = Editor::default();
    let before = e.scene.items.len();
    let id = new_volume(&mut e);
    let item = e.scene.item(id).unwrap();
    assert_eq!(item.name, volume::VOLUME_NAME);
    assert!(!item.is_mesh());
    assert_eq!(item.volume.as_deref(), Some(&Volume::default()));
    assert_eq!(e.history.undo.last().unwrap().label, "New VDB Volume");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.items.len(), before);
    e.dispatch(Command::Redo).unwrap();
    assert!(e.scene.item(id).is_some_and(|i| i.is_volume()));
    // The script key.
    assert_eq!(
        AddItemKind::from_key("volume.vdb"),
        Some(AddItemKind::Volume)
    );
}

#[test]
fn choosing_a_file_reads_its_box_from_the_header() {
    let mut e = Editor::default();
    let id = new_volume(&mut e);
    let path = fixture("sphere.vdb");
    channels::set(&mut e, Target::Item(id), "vdbFile", path.to_str().unwrap()).unwrap();
    let v = e.scene.item(id).unwrap().volume.clone().unwrap();
    assert_eq!(v.file, path.to_str().unwrap());
    let [lo, hi] = v.bounds.expect("the box from the file's header");
    assert!((lo + DVec3::splat(0.55)).length() < 1e-6 && (hi - DVec3::splat(0.55)).length() < 1e-6);
    // Unit Scale moves the box with it; Center keeps it round the origin.
    channels::set(&mut e, Target::Item(id), "vdbUnitScale", "10").unwrap();
    let [lo, _] = e
        .scene
        .item(id)
        .unwrap()
        .volume
        .as_ref()
        .unwrap()
        .bounds
        .unwrap();
    assert!((lo.x + 5.5).abs() < 1e-6, "{lo}");
    // A missing file is kept (the scene may move to another computer); it
    // just has no box.
    channels::set(&mut e, Target::Item(id), "vdbFile", "/nowhere/smoke.vdb").unwrap();
    assert_eq!(
        e.scene.item(id).unwrap().volume.as_ref().unwrap().bounds,
        None
    );
}

#[test]
fn channels_read_and_set_one_undo_step_each() {
    let mut e = Editor::default();
    let id = new_volume(&mut e);
    let t = Target::Item(id);
    assert_eq!(channels::get(&e.scene, t, "vdbDensity").unwrap(), "1");
    let steps = e.history.undo.len();
    channels::set(&mut e, t, "vdbDensity", "2.5").unwrap();
    channels::set(&mut e, t, "vdbShadow", "0").unwrap();
    channels::set(&mut e, t, "vdbSteps", "96").unwrap();
    channels::set(&mut e, t, "vdbOpacity", "50%").unwrap();
    channels::set(&mut e, t, "vdbAxisOrder", "XZY").unwrap();
    channels::set(&mut e, t, "vdbSmokeColor", "1,0.5,0.25").unwrap();
    channels::set(&mut e, t, "vdbLightDirY", "-1").unwrap();
    channels::set(&mut e, t, "vdbJitter", "false").unwrap();
    assert_eq!(e.history.undo.len(), steps + 8);
    let v = e.scene.item(id).unwrap().volume.clone().unwrap();
    assert_eq!(v.density, 2.5);
    assert_eq!(v.shadow, 0.0);
    assert_eq!(v.steps, 96);
    assert_eq!(v.opacity, 0.5);
    assert_eq!(v.axis_order, volume::AxisOrder::Xzy);
    assert_eq!(v.smoke_color, [1.0, 0.5, 0.25]);
    assert_eq!(v.light_dir[1], -1.0);
    assert!(!v.jitter);
    // Out of range is refused and changes nothing.
    assert!(channels::set(&mut e, t, "vdbSteps", "2").is_err());
    assert!(channels::set(&mut e, t, "vdbDensity", "-1").is_err());
    assert_eq!(e.history.undo.len(), steps + 8);
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.item(id).unwrap().volume.as_ref().unwrap().jitter);
    // A mesh has none of them.
    e.dispatch(Command::NewMesh).unwrap();
    let mesh = e.scene.selection.item.unwrap();
    assert!(channels::get(&e.scene, Target::Item(mesh), "vdbDensity").is_err());
}

#[test]
fn volumes_save_at_version_70_and_a_version_69_reader_refuses_them() {
    let mut e = Editor::default();
    let plain = persistence::encode(&e.scene).unwrap();
    assert!(version(&plain) < 71, "no volume, older number");
    let id = new_volume(&mut e);
    channels::set(
        &mut e,
        Target::Item(id),
        "vdbFile",
        fixture("sphere.vdb").to_str().unwrap(),
    )
    .unwrap();
    channels::set(&mut e, Target::Item(id), "vdbEmission", "2").unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    assert_eq!(version(&bytes), 71);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(id).unwrap().volume,
        e.scene.item(id).unwrap().volume
    );
    let mut doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    doc["version"] = 70.into();
    let old = serde_json::to_vec(&doc).unwrap();
    let err = persistence::decode(&old).unwrap_err();
    assert!(
        err.contains("VDB Volumes require native version 71"),
        "{err}"
    );
}

#[test]
fn invalid_settings_are_refused() {
    let mut e = Editor::default();
    let id = new_volume(&mut e);
    let bad = [
        Volume {
            density: f64::NAN,
            ..Default::default()
        },
        Volume {
            unit_scale: 0.0,
            ..Default::default()
        },
        Volume {
            shadow_steps: 99,
            ..Default::default()
        },
        Volume {
            bounds: Some([DVec3::ONE, DVec3::ZERO]),
            ..Default::default()
        },
    ];
    for v in bad {
        assert!(
            e.dispatch(Command::EditVolume {
                item: id,
                volume: Box::new(v)
            })
            .is_err()
        );
    }
    assert_eq!(
        e.scene.item(id).unwrap().volume.as_deref(),
        Some(&Volume::default())
    );
}

#[test]
fn placement_turns_axes_scales_and_centres() {
    let v = Volume {
        axis_order: volume::AxisOrder::Xzy,
        unit_scale: 2.0,
        center: true,
        ..Default::default()
    };
    let bounds = [DVec3::new(0.0, 0.0, 0.0), DVec3::new(2.0, 4.0, 6.0)];
    let m = v.placement(bounds);
    // The centre (1, 2, 3) lands on the origin.
    assert!(m.transform_point3(DVec3::new(1.0, 2.0, 3.0)).length() < 1e-12);
    // File Z becomes item Y, file Y item Z, doubled.
    let p = m.transform_point3(DVec3::new(1.0, 2.0, 4.0));
    assert!((p - DVec3::new(0.0, 2.0, 0.0)).length() < 1e-12, "{p}");
    let [lo, hi] = v.placed_bounds(bounds);
    assert!((lo - DVec3::new(-2.0, -6.0, -4.0)).length() < 1e-12, "{lo}");
    assert!((hi - DVec3::new(2.0, 6.0, 4.0)).length() < 1e-12, "{hi}");
}

/// VDBKit's sequence, Gamma and Cache Frames channels (volume_sequence.rs):
/// one undo step each, saved at version 79 only when used, and the shown
/// file follows the scene's frame.
#[test]
fn sequence_and_gamma_channels_save_at_version_79() {
    let mut e = Editor::default();
    let id = new_volume(&mut e);
    let t = Target::Item(id);
    channels::set(&mut e, t, "vdbFile", "/caches/smoke.0010.vdb").unwrap();
    let plain = persistence::encode(&e.scene).unwrap();
    assert_eq!(version(&plain), 71, "defaults keep the older number");
    let steps = e.history.undo.len();
    channels::set(&mut e, t, "vdbSequence", "true").unwrap();
    channels::set(&mut e, t, "vdbFrameOffset", "-3").unwrap();
    channels::set(&mut e, t, "vdbCacheFrames", "4").unwrap();
    channels::set(&mut e, t, "vdbGamma", "2.2").unwrap();
    assert_eq!(e.history.undo.len(), steps + 4);
    assert!(channels::set(&mut e, t, "vdbGamma", "0").is_err());
    assert!(channels::set(&mut e, t, "vdbCacheFrames", "100000").is_err());
    let v = e.scene.item(id).unwrap().volume.clone().unwrap();
    assert!(v.plays_sequence());
    assert_eq!(v.file_at(20, None), "/caches/smoke.0017.vdb");
    assert_eq!(v.file_at(20, Some((10, 15))), "/caches/smoke.0015.vdb");
    let bytes = persistence::encode(&e.scene).unwrap();
    assert_eq!(version(&bytes), 79);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back.item(id).unwrap().volume.as_deref(), Some(&*v));
    let mut doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    doc["version"] = 78.into();
    let err = persistence::decode(&serde_json::to_vec(&doc).unwrap()).unwrap_err();
    assert!(err.contains("version 79"), "{err}");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(
        e.scene.item(id).unwrap().volume.as_ref().unwrap().gamma,
        1.0
    );
}

#[test]
fn use_scene_lights_is_a_channel_that_saves_as_its_version() {
    let feature = scene_features::version_of("volume_scene_lights").expect("a feature");
    let mut e = Editor::default();
    let id = new_volume(&mut e);
    let t = Target::Item(id);
    assert_eq!(
        channels::get(&e.scene, t, "vdbSceneLights").unwrap(),
        "false"
    );
    let plain = persistence::encode(&e.scene).unwrap();
    assert!(
        version(&plain) < u64::from(feature),
        "off isn't a new kind of data"
    );
    assert!(!String::from_utf8_lossy(&plain).contains("scene_lights"));
    let steps = e.history.undo.len();
    channels::set(&mut e, t, "vdbSceneLights", "true").unwrap();
    assert_eq!(e.history.undo.len(), steps + 1);
    let bytes = persistence::encode(&e.scene).unwrap();
    assert_eq!(version(&bytes), u64::from(feature));
    let back = persistence::decode(&bytes).unwrap();
    assert!(back.item(id).unwrap().volume.as_ref().unwrap().scene_lights);
    let mut doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    doc["version"] = (feature - 1).into();
    let refused = persistence::decode(&serde_json::to_vec(&doc).unwrap()).unwrap_err();
    assert!(refused.contains(&feature.to_string()), "{refused}");
    e.dispatch(Command::Undo).unwrap();
    assert!(
        !e.scene
            .item(id)
            .unwrap()
            .volume
            .as_ref()
            .unwrap()
            .scene_lights
    );
}

/// Two bricks along x, 16 x 8 x 8 voxels: smoke in the first when
/// `smoke`, a flame in the second.
fn flame_beside_smoke(name: &str, smoke: bool, fire_grid: &str) -> (PathBuf, PathBuf) {
    let dims = [16u32, 8, 8];
    let mut density = vec![0f32; 16 * 8 * 8];
    let mut fire = density.clone();
    let at = |x: usize| 4 * 16 * 8 + 4 * 16 + x;
    density[at(4)] = if smoke { 1.0 } else { 0.0 };
    for x in 10..14 {
        fire[at(x)] = x as f32;
    }
    let dir = std::env::temp_dir().join(format!("operandi-fire-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("file.vdb");
    let grid = |name, values| DenseGrid {
        name,
        dims,
        values,
        background: 0.0,
    };
    let grids = [grid("density", &density[..]), grid(fire_grid, &fire[..])];
    write_vdb(&file, DVec3::ZERO, 0.1, &grids, 1.0e-4).unwrap();
    let memory = dir.join("memory.vdb");
    let volume = DenseVolume {
        dims,
        origin: DVec3::ZERO,
        voxel_size: 0.1,
        grids: vec![("density".into(), density), (fire_grid.into(), fire)],
        cutoff: 1.0e-4,
    };
    volume_memory::serve_dense(name, memory.clone(), volume);
    (file, memory)
}

#[test]
fn fire_shows_without_smoke_and_outside_it() {
    for smoke in [false, true] {
        let name = format!("flame-{smoke}");
        let (file, memory) = flame_beside_smoke(&name, smoke, "flame");
        for path in [&file, &memory] {
            let b = volume_bricks::load(path, &LoadOptions::default()).unwrap();
            assert_eq!(b.bricks, 1 + usize::from(smoke), "{path:?}");
            assert_eq!(b.temperature_grid.as_deref(), Some("flame"));
            let [_, hot] = b.temperature_range;
            assert!((12.0..=13.0).contains(&hot), "the flame's range: {hot}");
            // Placed by a box it really fills, not an empty grid's.
            let [lo, hi] = b.file_bounds;
            assert!((lo - hi).max_element() < 0.0, "{lo} {hi}");
            assert!(lo.min_element() >= -1e-9 && hi.max_element() <= 1.6 + 1e-9);
        }
    }
}

#[test]
fn warm_air_without_smoke_stays_out() {
    // A temperature grid is warm where nothing burns, so it shows only
    // inside the smoke.
    let (file, memory) = flame_beside_smoke("warm", true, "temperature");
    for path in [&file, &memory] {
        let b = volume_bricks::load(path, &LoadOptions::default()).unwrap();
        assert_eq!(b.bricks, 1);
    }
    let (file, _) = flame_beside_smoke("warm-only", false, "temperature");
    let e = volume_bricks::load(&file, &LoadOptions::default()).unwrap_err();
    assert!(e.contains("no voxels"), "{e}");
}
