//! `operandi.write_vdb` (volume_hooks.rs): what Python writes reads back
//! with vdb-rs voxel for voxel, and what can't be written is refused with
//! the right exception before anything is written.
use super::*;
use std::collections::HashMap;

/// Every stored voxel of a float grid by index (x, y, z).
fn voxels(grid: &vdb_rs::Grid<f32>) -> HashMap<[i32; 3], f32> {
    let mut out = HashMap::new();
    for n5 in &grid.tree.root_nodes {
        for n4 in n5.nodes.values() {
            for n3 in n4.nodes.values() {
                for (i, v) in n3.buffer.iter().enumerate() {
                    let o = n3.origin;
                    let c = [(i >> 6) as i32, ((i >> 3) & 7) as i32, (i & 7) as i32];
                    out.insert([o.x + c[0], o.y + c[1], o.z + c[2]], *v);
                }
            }
        }
    }
    out
}

fn py_path(p: &std::path::Path) -> String {
    serde_json::Value::String(p.to_string_lossy().into_owned()).to_string()
}

#[test]
fn a_volume_written_from_python_reads_back_voxel_for_voxel() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sub").join("cloud.vdb");
    let mut e = Editor::default();
    let out = ok(
        &mut e,
        &format!(
            "import operandi, array, struct
nx, ny, nz = 10, 9, 17
def d(x, y, z):
    return max(0.0, 1.0 - ((x - 5) ** 2 + (y - 4) ** 2 + (z - 8) ** 2) / 30.0)
dens = array.array('f', [d(x, y, z) for z in range(nz) for y in range(ny) for x in range(nx)])
# float64 is converted; bytes are read as little-endian float32
temp = array.array('d', [300.0 * v for v in dens])
flame = struct.pack('<%df' % len(dens), *[v * 0.5 for v in dens])
vel = array.array('f', [1.0, 0.0, 0.0] * len(dens))
n = operandi.write_vdb({path}, (nx, ny, nz), (-0.5, 0.0, 1.0), 0.1,
    {{'density': dens, 'temperature': temp, 'flame': flame, 'vel': ('vec3', vel)}},
    cutoff=1e-3)
print(n)
",
            path = py_path(&path)
        ),
    );
    let bytes: u64 = out.trim().parse().unwrap();
    assert_eq!(bytes, std::fs::metadata(&path).unwrap().len());
    let mut r =
        vdb_rs::VdbReader::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()))
            .unwrap();
    assert!(r.grid_descriptors.contains_key("vel"));
    let d = |x: i32, y: i32, z: i32| {
        let v = 1.0 - (((x - 5).pow(2) + (y - 4).pow(2) + (z - 8).pow(2)) as f32) / 30.0;
        v.max(0.0)
    };
    for (grid, scale) in [("density", 1.0f32), ("temperature", 300.0), ("flame", 0.5)] {
        let g = r.read_grid::<f32>(grid).unwrap();
        let got = voxels(&g);
        for z in 0..17 {
            for y in 0..9 {
                for x in 0..10 {
                    let want = d(x, y, z) * scale;
                    let have = got.get(&[x, y, z]).copied().unwrap_or(0.0);
                    assert!(
                        (have - want).abs() <= want.abs() * 1e-6,
                        "{grid} at {x},{y},{z}: {have} != {want}"
                    );
                }
            }
        }
    }
}

#[test]
fn what_python_cannot_write_is_refused_and_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let mine = dir.path().join("mine");
    operandi_core::kit_write_folders::set_expanded("volume_refusals", vec![mine.clone()]);
    let inside = py_path(&mine.join("v.vdb"));
    let outside = py_path(&dir.path().join("other").join("v.vdb"));
    let mut e = Editor::default();
    let cases = [
        (
            "ValueError",
            format!(
                "operandi.write_vdb({inside}, (4, 4, 4), (0, 0, 0), 0.1, {{'density': array.array('f', [0.5] * 63)}}, kit=K)"
            ),
        ),
        (
            "ValueError",
            format!(
                "operandi.write_vdb({inside}, (4, 4, 4), (0, float('nan'), 0), 0.1, {{'density': G}}, kit=K)"
            ),
        ),
        (
            "ValueError",
            format!(
                "operandi.write_vdb({inside}, (4, 4, 4), (0, 0, 0), float('inf'), {{'density': G}}, kit=K)"
            ),
        ),
        (
            "ValueError",
            format!(
                "operandi.write_vdb({inside}, (257, 256, 256), (0, 0, 0), 0.1, {{'density': G}}, kit=K)"
            ),
        ),
        (
            "ValueError",
            format!(
                "operandi.write_vdb({inside}, (4, 4, 4), (0, 0, 0), 0.1, {{'vel': ('vec3', G)}}, kit=K)"
            ),
        ),
        (
            "ValueError",
            format!("operandi.write_vdb({inside}, (4, 4, 4), (0, 0, 0), 0.1, {{}}, kit=K)"),
        ),
        (
            "ValueError",
            format!(
                "operandi.write_vdb({inside}, (4, 4, 4), (0, 0, 0), 0.1, {{'density': 'text'}}, kit=K)"
            ),
        ),
        (
            "ValueError",
            format!(
                "operandi.write_vdb({:?}, (4, 4, 4), (0, 0, 0), 0.1, {{'density': G}}, kit=K)",
                mine.join("v.txt").to_string_lossy()
            ),
        ),
        (
            "ValueError",
            "operandi.write_vdb('v.vdb', (4, 4, 4), (0, 0, 0), 0.1, {'density': G})".to_string(),
        ),
        (
            "PermissionError",
            format!(
                "operandi.write_vdb({outside}, (4, 4, 4), (0, 0, 0), 0.1, {{'density': G}}, kit=K)"
            ),
        ),
        (
            "PermissionError",
            format!(
                "operandi.write_vdb({inside}, (4, 4, 4), (0, 0, 0), 0.1, {{'density': G}}, kit='not_on')"
            ),
        ),
    ];
    for (exception, call) in &cases {
        let code = format!(
            "import operandi, array\nK = 'volume_refusals'\nG = array.array('f', [0.5] * 64)\ntry:\n    {call}\nexcept {exception} as e:\n    print('refused:', e)\n"
        );
        let out = ok(&mut e, &code);
        assert!(out.starts_with("refused:"), "{call}: {out}");
    }
    assert!(!mine.exists() && !dir.path().join("other").exists());
    // The same call inside the kit's folder writes.
    let out = ok(
        &mut e,
        &format!(
            "import operandi, array\nprint(operandi.write_vdb({inside}, (4, 4, 4), (0, 0, 0), 0.1, {{'density': array.array('f', [0.5] * 64)}}, kit='volume_refusals'))"
        ),
    );
    assert!(out.trim().parse::<u64>().unwrap() > 0, "{out}");
    operandi_core::kit_write_folders::clear("volume_refusals");
}

#[test]
fn a_volume_served_from_python_gives_the_bricks_its_file_gives() {
    use operandi_core::volume_bricks::{LoadOptions, load};
    let dir = tempfile::tempdir().unwrap();
    let written = dir.path().join("written.vdb");
    let served = dir.path().join("served.vdb");
    let both = dir.path().join("both.vdb");
    let mut e = Editor::default();
    // Float grids only: vec3 grids aren't served (the viewport doesn't
    // draw them), so a file with one would list one grid more.
    let grids = "{'density': dens, 'temperature': temp}";
    ok(
        &mut e,
        &format!(
            "import operandi, array
n = 20
dens = array.array('f', [max(0.0, 1.0 - abs(i % n - 10) / 8.0) * (i // (n * n) % 3) for i in range(n ** 3)])
temp = array.array('f', [v * 500.0 for v in dens])
operandi.write_vdb({w}, (n, n, n), (0.5, -1, 2), 0.05, {g})
operandi.serve_volume({s}, (n, n, n), (0.5, -1, 2), 0.05, {g})
operandi.write_vdb({b}, (n, n, n), (0.5, -1, 2), 0.05, {g}, serve=True)
",
            w = py_path(&written),
            s = py_path(&served),
            b = py_path(&both),
            g = grids
        ),
    );
    assert!(!served.exists(), "serve_volume writes no file");
    assert!(both.exists());
    assert!(operandi_core::volume_memory::state(&served).0);
    assert!(operandi_core::volume_memory::state(&both).0);
    let o = LoadOptions::default();
    let from_file = load(&written, &o).unwrap();
    assert_eq!(load(&served, &o).unwrap(), from_file);
    assert_eq!(load(&both, &o).unwrap(), from_file);
    let out = ok(
        &mut e,
        &format!(
            "import operandi\nprint(operandi.forget_volume({s}), operandi.forget_volume({s}))",
            s = py_path(&served)
        ),
    );
    assert_eq!(out.trim(), "True False");
    assert!(
        load(&served, &o).is_err(),
        "forgotten, and there is no file"
    );
    operandi_core::volume_memory::forget(&both);
}

/// The example kit (examples/kits/procedural_volume) makes its cloud: a
/// VDB Volume item pointing at the file it wrote into its folder, served
/// from memory, and a second update rewrites the same path.
#[test]
fn the_procedural_volume_example_kit_makes_and_updates_its_cloud() {
    let _kits = super::KITS.lock().unwrap_or_else(|p| p.into_inner());
    kit_jobs::own_queue_on_this_thread();
    let kit = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/kits/procedural_volume");
    let cache = tempfile::tempdir().unwrap();
    operandi_core::kit_write_folders::set_expanded(
        "procedural_volume",
        vec![cache.path().to_path_buf()],
    );
    let mut e = Editor::default();
    kit_jobs::push(kit_jobs::start_job(
        "procedural_volume",
        "Procedural Volume",
        &kit.to_string_lossy(),
        &kit.join("python").to_string_lossy(),
    ));
    let update = |resolution: &str, time_offset: &str| {
        let mut args = serde_json::Map::new();
        for (k, v) in [("resolution", resolution), ("time_offset", time_offset)] {
            args.insert(k.into(), v.into());
        }
        kit_jobs::command_job("procedural_volume", "update", "Update Cloud", &args)
    };
    kit_jobs::push(update("0", "0"));
    let outs = run_kit_jobs(&mut e);
    assert!(outs.iter().all(|o| o.ok), "{outs:?}");
    let volumes: Vec<_> = (e.scene.items.iter())
        .filter_map(|i| i.volume.as_deref())
        .collect();
    assert_eq!(volumes.len(), 1);
    let path = std::path::PathBuf::from(&volumes[0].file);
    assert!(path.starts_with(cache.path()) && path.exists(), "{path:?}");
    assert!(operandi_core::volume_memory::state(&path).0, "served");
    let first = std::fs::metadata(&path).unwrap().len();
    // The noise moved on: the same item and path, other voxels.
    kit_jobs::push(update("0", "0.7"));
    assert!(run_kit_jobs(&mut e).iter().all(|o| o.ok));
    let count = e.scene.items.iter().filter(|i| i.volume.is_some()).count();
    assert_eq!(count, 1);
    assert_ne!(std::fs::metadata(&path).unwrap().len(), first);
    kit_jobs::push(kit_jobs::stop_job("procedural_volume", "Procedural Volume"));
    run_kit_jobs(&mut e);
    operandi_core::volume_memory::forget_owner("procedural_volume");
    operandi_core::kit_write_folders::clear("procedural_volume");
}
