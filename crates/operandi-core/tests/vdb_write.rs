//! Writing OpenVDB files (vdb_write.rs): round trips through vdb-rs and
//! through the VDB Volume item's own reader (volume_bricks.rs), sparse
//! leaves, grids whose size isn't a multiple of 8, several grids, an empty
//! grid, bad input and bad paths. When OpenVDB's `vdb_print` is installed
//! the file is also checked with it.
use glam::{DVec3, IVec3};
use operandi_core::vdb_write::{self, DenseGrid, DenseVec3Grid, VdbGrid};
use operandi_core::volume_bricks::{self, LoadOptions};
use std::collections::HashMap;
use std::path::PathBuf;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("operandi-vdb-write-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

/// A soft ball centred in a `dims` block, 0 outside radius `r` voxels.
fn ball(dims: [u32; 3], r: f32) -> Vec<f32> {
    let c = dims.map(|d| d as f32 * 0.5);
    let mut v = Vec::new();
    for z in 0..dims[2] {
        for y in 0..dims[1] {
            for x in 0..dims[0] {
                let p = [
                    x as f32 + 0.5 - c[0],
                    y as f32 + 0.5 - c[1],
                    z as f32 + 0.5 - c[2],
                ];
                let d = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
                v.push((1.0 - d / r).max(0.0));
            }
        }
    }
    v
}

/// Every stored voxel of a float grid by index coordinate, background
/// values included.
fn voxels(grid: &vdb_rs::Grid<f32>) -> HashMap<IVec3, f32> {
    let mut out = HashMap::new();
    for n5 in &grid.tree.root_nodes {
        for n4 in n5.nodes.values() {
            for n3 in n4.nodes.values() {
                for (i, v) in n3.buffer.iter().enumerate() {
                    let c = IVec3::new((i >> 6) as i32, ((i >> 3) & 7) as i32, (i & 7) as i32);
                    out.insert(n3.origin + c, *v);
                }
            }
        }
    }
    out
}

fn read(path: &std::path::Path) -> vdb_rs::VdbReader<std::io::BufReader<std::fs::File>> {
    vdb_rs::VdbReader::new(std::io::BufReader::new(std::fs::File::open(path).unwrap())).unwrap()
}

fn check_values(grid: &vdb_rs::Grid<f32>, dims: [u32; 3], values: &[f32], cutoff: f32) {
    let got = voxels(grid);
    for z in 0..dims[2] {
        for y in 0..dims[1] {
            for x in 0..dims[0] {
                let want = values[(x + dims[0] * (y + dims[1] * z)) as usize];
                let at = IVec3::new(x as i32, y as i32, z as i32);
                match got.get(&at) {
                    Some(v) => assert_eq!(*v, want, "voxel {at}"),
                    // A left-out leaf: every value is within the cutoff.
                    None => assert!(want.abs() <= cutoff, "voxel {at} ({want}) was dropped"),
                }
            }
        }
    }
    // Voxels outside the block, in partly filled leaves, are background.
    for (at, v) in &got {
        if at.x >= dims[0] as i32 || at.y >= dims[1] as i32 || at.z >= dims[2] as i32 {
            assert_eq!(*v, 0.0, "voxel {at} outside the block");
        }
    }
}

#[test]
fn a_grid_round_trips_through_vdb_rs_with_its_transform_and_bounds() {
    let dims = [32, 24, 40];
    let values = ball(dims, 10.0);
    let path = scratch("ball.vdb");
    let origin = DVec3::new(-1.0, 2.0, 0.5);
    let size = 0.05;
    let grid = DenseGrid {
        name: "density",
        dims,
        values: &values,
        background: 0.0,
    };
    vdb_write::write_vdb(&path, origin, size, &[grid], 0.0).unwrap();

    let mut r = read(&path);
    assert_eq!(r.header.file_version, vdb_write::FILE_VERSION);
    let d = &r.grid_descriptors["density"];
    assert_eq!(d.grid_type, "Tree_float_5_4_3");
    // The ball spans voxels 6..=25 (x), 2..=21 (y), 10..=29 (z).
    let mut lo = IVec3::MAX;
    let mut hi = IVec3::MIN;
    for z in 0..dims[2] {
        for y in 0..dims[1] {
            for x in 0..dims[0] {
                if values[(x + dims[0] * (y + dims[1] * z)) as usize] != 0.0 {
                    let c = IVec3::new(x as i32, y as i32, z as i32);
                    lo = lo.min(c);
                    hi = hi.max(c);
                }
            }
        }
    }
    assert_eq!(d.aabb_min().unwrap(), lo);
    assert_eq!(d.aabb_max().unwrap(), hi);
    let count = values.iter().filter(|v| **v != 0.0).count() as i64;
    assert_eq!(d.voxel_count().unwrap(), count);
    match d.meta_data.0.get("class") {
        Some(vdb_rs::MetadataValue::String(s)) => assert_eq!(s, "fog volume"),
        other => panic!("class is {other:?}"),
    }

    let g = r.read_grid::<f32>("density").unwrap();
    match g.transform {
        vdb_rs::Map::ScaleTranslateMap {
            translation,
            scale_values,
            voxel_size,
            ..
        } => {
            // Index (0,0,0) is voxel (0,0,0)'s centre.
            assert!(translation.abs_diff_eq(origin + DVec3::splat(size * 0.5), 1e-12));
            assert_eq!(scale_values, DVec3::splat(size));
            assert_eq!(voxel_size, DVec3::splat(size));
        }
        ref m => panic!("transform {m:?}"),
    }
    check_values(&g, dims, &values, 0.0);
}

#[test]
fn leaves_within_the_cutoff_are_left_out() {
    let dims = [64, 64, 64];
    let mut values = vec![0.0f32; 64 * 64 * 64];
    // One leaf with a real value, one with only noise below the cutoff.
    values[3 + 64 * (4 + 64 * 5)] = 0.5;
    values[40 + 64 * (40 + 64 * 40)] = 0.001;
    let path = scratch("sparse.vdb");
    let grid = DenseGrid {
        name: "density",
        dims,
        values: &values,
        background: 0.0,
    };
    vdb_write::write_vdb(&path, DVec3::ZERO, 1.0, &[grid], 0.01).unwrap();
    let g = read(&path).read_grid::<f32>("density").unwrap();
    let leaves: Vec<IVec3> = g
        .tree
        .root_nodes
        .iter()
        .flat_map(|n5| n5.nodes.values())
        .flat_map(|n4| n4.nodes.values())
        .map(|n3| n3.origin)
        .collect();
    assert_eq!(leaves, vec![IVec3::ZERO]);
    check_values(&g, dims, &values, 0.01);
}

#[test]
fn a_grid_whose_size_is_not_a_multiple_of_8_keeps_every_voxel() {
    // Wide enough in x to need two lower internal nodes (128 voxels each).
    let dims = [131, 9, 13];
    let values: Vec<f32> = (0..dims.iter().product::<u32>())
        .map(|i| 1.0 + (i % 97) as f32)
        .collect();
    let path = scratch("odd.vdb");
    let grid = DenseGrid {
        name: "temperature",
        dims,
        values: &values,
        background: 0.0,
    };
    vdb_write::write_vdb(&path, DVec3::ZERO, 0.1, &[grid], 0.0).unwrap();
    let mut r = read(&path);
    let d = &r.grid_descriptors["temperature"];
    assert_eq!(d.aabb_min().unwrap(), IVec3::ZERO);
    assert_eq!(d.aabb_max().unwrap(), IVec3::new(130, 8, 12));
    let g = r.read_grid::<f32>("temperature").unwrap();
    assert_eq!(g.tree.root_nodes[0].nodes.len(), 2);
    check_values(&g, dims, &values, 0.0);
}

#[test]
fn two_grids_share_one_file_and_a_volume_item_reads_both() {
    let dims = [24, 24, 24];
    let density = ball(dims, 9.0);
    let temperature: Vec<f32> = density.iter().map(|d| d * 3.0).collect();
    let path = scratch("two.vdb");
    let origin = DVec3::new(1.0, 0.0, -2.0);
    let size = 0.1;
    let grids = [
        DenseGrid {
            name: "density",
            dims,
            values: &density,
            background: 0.0,
        },
        DenseGrid {
            name: "temperature",
            dims,
            values: &temperature,
            background: 0.0,
        },
    ];
    vdb_write::write_vdb(&path, origin, size, &grids, 0.0).unwrap();
    let mut r = read(&path);
    let mut names = r.available_grids();
    names.sort();
    assert_eq!(names, ["density", "temperature"]);
    check_values(&r.read_grid("density").unwrap(), dims, &density, 0.0);
    check_values(
        &r.read_grid("temperature").unwrap(),
        dims,
        &temperature,
        0.0,
    );

    // The VDB Volume item's reader: both grids, the world box where the
    // solver had the voxels.
    let b = volume_bricks::load(&path, &LoadOptions::default()).unwrap();
    assert_eq!(b.density_grid, "density");
    assert_eq!(b.temperature_grid.as_deref(), Some("temperature"));
    assert!((b.voxel_size - size).abs() < 1e-12);
    // The ball covers voxels 3..=20 on every axis.
    let want = [
        origin + DVec3::splat(3.0 * size),
        origin + DVec3::splat(21.0 * size),
    ];
    let fb = volume_bricks::file_bounds(&path, "").unwrap();
    for (got, want) in fb.iter().zip(&want) {
        assert!(got.abs_diff_eq(*want, 1e-9), "{fb:?} vs {want:?}");
    }
    for (got, want) in b.file_bounds.iter().zip(&want) {
        assert!(got.abs_diff_eq(*want, 1e-9));
    }
    // The brick box is whole leaves, starting at the block's corner.
    assert!(b.bounds[0].abs_diff_eq(origin, 1e-9), "{:?}", b.bounds);
    assert!(b.density_range[1] > 0.8);
}

#[test]
fn a_full_block_shows_exactly_where_the_solver_had_it() {
    let dims = [16, 8, 8];
    let values = vec![1.0f32; 16 * 8 * 8];
    let path = scratch("full.vdb");
    let origin = DVec3::new(0.25, -0.5, 3.0);
    let grid = DenseGrid {
        name: "density",
        dims,
        values: &values,
        background: 0.0,
    };
    vdb_write::write_vdb(&path, origin, 0.5, &[grid], 0.0).unwrap();
    let fb = volume_bricks::file_bounds(&path, "density").unwrap();
    assert!(fb[0].abs_diff_eq(origin, 1e-12), "{fb:?}");
    assert!(
        fb[1].abs_diff_eq(origin + DVec3::new(8.0, 4.0, 4.0), 1e-12),
        "{fb:?}"
    );
}

#[test]
fn an_empty_grid_writes_a_file_with_no_leaves() {
    let dims = [16, 16, 16];
    let values = vec![0.0f32; 16 * 16 * 16];
    let path = scratch("empty.vdb");
    let origin = DVec3::new(1.0, 2.0, 3.0);
    let grid = DenseGrid {
        name: "density",
        dims,
        values: &values,
        background: 0.0,
    };
    vdb_write::write_vdb(&path, origin, 0.1, &[grid], 0.0).unwrap();
    let mut r = read(&path);
    assert_eq!(r.grid_descriptors["density"].voxel_count().unwrap(), 0);
    let g = r.read_grid::<f32>("density").unwrap();
    assert!(g.tree.root_nodes.is_empty());
    // The item's reader says so instead of failing to parse.
    let e = volume_bricks::load(&path, &LoadOptions::default()).unwrap_err();
    assert!(e.contains("no voxels"), "{e}");
    // Its box is an empty point at the origin.
    let fb = volume_bricks::file_bounds(&path, "").unwrap();
    assert!(fb[0].abs_diff_eq(origin, 1e-12) && fb[1].abs_diff_eq(origin, 1e-12));

    // A grid of no voxels at all.
    vdb_write::write_vdb(
        &path,
        DVec3::ZERO,
        1.0,
        &[DenseGrid {
            name: "density",
            dims: [0, 4, 4],
            values: &[],
            background: 0.0,
        }],
        0.0,
    )
    .unwrap();
    assert!(read(&path).read_grid::<f32>("density").is_ok());
}

#[test]
fn a_velocity_grid_beside_float_grids_leaves_them_readable() {
    let dims = [8, 8, 16];
    let density = ball(dims, 5.0);
    let velocity: Vec<[f32; 3]> = density.iter().map(|d| [*d, 0.0, -*d]).collect();
    let path = scratch("velocity.vdb");
    let grids = [
        VdbGrid::Vec3(DenseVec3Grid {
            name: "velocity",
            dims,
            values: &velocity,
            background: [0.0; 3],
        }),
        VdbGrid::Float(DenseGrid {
            name: "density",
            dims,
            values: &density,
            background: 0.0,
        }),
    ];
    vdb_write::write_vdb_grids(&path, DVec3::ZERO, 0.1, &grids, 0.0).unwrap();
    let mut r = read(&path);
    assert_eq!(r.grid_descriptors["velocity"].grid_type, "Tree_vec3s_5_4_3");
    check_values(&r.read_grid("density").unwrap(), dims, &density, 0.0);
    let b = volume_bricks::load(&path, &LoadOptions::default()).unwrap();
    assert_eq!(b.density_grid, "density");
}

#[test]
fn bad_input_and_bad_paths_are_errors() {
    let values = vec![0.5f32; 8];
    let ok = DenseGrid {
        name: "density",
        dims: [2, 2, 2],
        values: &values,
        background: 0.0,
    };
    let missing = scratch("no-such-folder").join("x.vdb");
    let e = vdb_write::write_vdb(&missing, DVec3::ZERO, 1.0, &[ok], 0.0).unwrap_err();
    assert!(e.contains("Can't write"), "{e}");
    assert!(!missing.exists());

    let path = scratch("bad.vdb");
    let wrong_len = DenseGrid {
        dims: [3, 2, 2],
        ..ok
    };
    assert!(vdb_write::write_vdb(&path, DVec3::ZERO, 1.0, &[wrong_len], 0.0).is_err());
    assert!(vdb_write::write_vdb(&path, DVec3::ZERO, 0.0, &[ok], 0.0).is_err());
    assert!(vdb_write::write_vdb(&path, DVec3::ZERO, f64::NAN, &[ok], 0.0).is_err());
    assert!(vdb_write::write_vdb(&path, DVec3::NAN, 1.0, &[ok], 0.0).is_err());
    assert!(vdb_write::write_vdb(&path, DVec3::ZERO, 1.0, &[ok], -1.0).is_err());
    assert!(vdb_write::write_vdb(&path, DVec3::ZERO, 1.0, &[ok, ok], 0.0).is_err());
    let unnamed = DenseGrid { name: "", ..ok };
    assert!(vdb_write::write_vdb(&path, DVec3::ZERO, 1.0, &[unnamed], 0.0).is_err());
    assert!(!path.exists());
    // A folder as the target: the rename fails and leaves no temporary file.
    // (In its own folder: other tests write beside the scratch files.)
    let dir = scratch("own-folder").join("a-folder.vdb");
    std::fs::create_dir_all(&dir).unwrap();
    assert!(vdb_write::write_vdb(&dir, DVec3::ZERO, 1.0, &[ok], 0.0).is_err());
    let leftovers: Vec<_> = std::fs::read_dir(dir.parent().unwrap())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty());
}

#[test]
fn a_128_cube_writes_quickly() {
    let dims = [128, 128, 128];
    let values = ball(dims, 50.0);
    let path = scratch("big.vdb");
    let grid = DenseGrid {
        name: "density",
        dims,
        values: &values,
        background: 0.0,
    };
    let t = std::time::Instant::now();
    vdb_write::write_vdb(&path, DVec3::ZERO, 0.01, &[grid], 0.0).unwrap();
    let took = t.elapsed();
    // Generous for debug builds; release takes a small fraction of this.
    assert!(took.as_secs_f64() < 10.0, "{took:?}");
    check_values(
        &read(&path).read_grid("density").unwrap(),
        dims,
        &values,
        0.0,
    );
}

/// OpenVDB's own reader, when installed (`vdb_print`, Homebrew's openvdb).
#[test]
fn openvdb_reads_the_file_when_vdb_print_is_installed() {
    if std::process::Command::new("vdb_print")
        .arg("-version")
        .output()
        .is_err()
    {
        eprintln!("vdb_print not found; skipped");
        return;
    }
    let dims = [20, 12, 9];
    let density = ball(dims, 6.0);
    let velocity: Vec<[f32; 3]> = density.iter().map(|d| [*d, 1.0, 0.0]).collect();
    let path = scratch("openvdb.vdb");
    let grids = [
        VdbGrid::Float(DenseGrid {
            name: "density",
            dims,
            values: &density,
            background: 0.0,
        }),
        VdbGrid::Vec3(DenseVec3Grid {
            name: "velocity",
            dims,
            values: &velocity,
            background: [0.0; 3],
        }),
    ];
    vdb_write::write_vdb_grids(&path, DVec3::new(1.0, 2.0, 3.0), 0.5, &grids, 0.0).unwrap();
    let out = std::process::Command::new("vdb_print")
        .args(["-l", "-m"])
        .arg(&path)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let count = density.iter().filter(|v| **v != 0.0).count();
    assert!(text.contains("Name: density"), "{text}");
    assert!(text.contains("Name: velocity"), "{text}");
    assert!(text.contains("class: fog volume"), "{text}");
    assert!(
        text.contains(&format!("Number of active voxels:       {count}")),
        "{text}"
    );
    assert!(text.contains("voxel size: 0.5"), "{text}");
    // Index (0,0,0) at the origin plus half a voxel.
    assert!(text.contains("[1.25, 2.25, 3.25, 1]"), "{text}");
}

/// Tiles (a smoke frame kept in tiles) are written as the file's leaves
/// where they are, an empty tile is left out, and the voxels match the
/// same block written dense; tiles off the leaf lattice or values that
/// don't fit are refused.
#[test]
fn a_tiled_grid_writes_each_tile_as_a_leaf() {
    let tiles = [[0, 0, 0], [8, 0, 0], [800, 16, 64]];
    let mut values = vec![0.0f32; tiles.len() * 512];
    for (i, v) in values.iter_mut().enumerate() {
        let tile = i / 512;
        if tile != 1 {
            *v = 1.0 + (i % 37) as f32 + tile as f32;
        }
    }
    let path = scratch("tiled.vdb");
    let grid = vdb_write::TiledGrid {
        name: "density",
        tiles: &tiles,
        values: &values,
        background: 0.0,
    };
    vdb_write::write_vdb_grids(&path, DVec3::ZERO, 0.1, &[VdbGrid::Tiled(grid)], 0.0).unwrap();
    let g = read(&path).read_grid::<f32>("density").unwrap();
    let mut leaves: Vec<IVec3> = g
        .tree
        .root_nodes
        .iter()
        .flat_map(|n5| n5.nodes.values())
        .flat_map(|n4| n4.nodes.values())
        .map(|n3| n3.origin)
        .collect();
    leaves.sort_by_key(|o| [o.x, o.y, o.z]);
    assert_eq!(
        leaves,
        vec![IVec3::ZERO, IVec3::new(800, 16, 64)],
        "the empty tile is left out"
    );
    let got = voxels(&g);
    for (t, near) in tiles.iter().enumerate() {
        for i in 0..512 {
            let at = IVec3::new(
                near[0] as i32 + (i % 8) as i32,
                near[1] as i32 + ((i / 8) % 8) as i32,
                near[2] as i32 + (i / 64) as i32,
            );
            let want = values[t * 512 + i];
            assert_eq!(got.get(&at).copied().unwrap_or(0.0), want, "voxel {at}");
        }
    }
    // The first tile alone, written dense, gives the same voxels.
    let dense_path = scratch("tiled-dense.vdb");
    let dense = DenseGrid {
        name: "density",
        dims: [8, 8, 8],
        values: &values[..512],
        background: 0.0,
    };
    vdb_write::write_vdb(&dense_path, DVec3::ZERO, 0.1, &[dense], 0.0).unwrap();
    let d = read(&dense_path).read_grid::<f32>("density").unwrap();
    let first: HashMap<IVec3, f32> = got.into_iter().filter(|(at, _)| at.x < 8).collect();
    assert_eq!(voxels(&d), first);

    for (tiles, len) in [(&[[4, 0, 0]][..], 512), (&[[0, 0, 0]][..], 100)] {
        let bad = vdb_write::TiledGrid {
            name: "density",
            tiles,
            values: &values[..len],
            background: 0.0,
        };
        assert!(
            vdb_write::write_vdb_grids(&path, DVec3::ZERO, 0.1, &[VdbGrid::Tiled(bad)], 0.0)
                .is_err()
        );
    }
}
