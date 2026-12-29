//! Writing OpenVDB files from dense voxel blocks: the smoke and fire
//! solver writes each simulated frame as one `.vdb` file of a sequence,
//! which a VDB Volume item (volume.rs, volume_bricks.rs) plays back and
//! Cycles renders.
//!
//! Built from OpenVDB's public file format, checked against what vdb-rs
//! (MIT, `vendor/vdb-rs`) reads and against OpenVDB's own `vdb_print`.
//! What is written:
//!
//! - **File version 224** (OpenVDB 6.0 and later, including the 10-12
//!   releases Blender and Cycles ship; vdb-rs reads 213 and up), library
//!   version 10.0, grid offsets on, so readers can seek to one grid.
//! - **The standard 5-4-3 tree**: a root, 32³ and 16³ internal nodes and
//!   8³ leaves (`Tree_float_5_4_3`, `Tree_vec3s_5_4_3`). Only leaves with
//!   a voxel further than `cutoff` from the background are written; there
//!   are no tiles. In a written leaf a voxel is active when it differs
//!   from the background at all, and voxels outside the dense block are
//!   background and inactive.
//! - **Zip compression** per node (`file_compression` "zip", no active
//!   mask compression, so every node stores all its values), falling back
//!   to raw bytes for a node that doesn't shrink, as OpenVDB does.
//! - **A uniform scale-translate map** (`UniformScaleTranslateMap`).
//! - Grid metadata: `class` ("fog volume" for float grids), `name`, the
//!   active voxel box (`file_bbox_min` / `file_bbox_max`), voxel count,
//!   memory estimate, compression, and `vector_type` for vec3 grids.
//!
//! The file is written to a hidden temporary name in the same folder and
//! renamed into place, so a reader (the viewport playing the cache while
//! the solver runs) never sees half a file.
use flate2::{Compress, Compression, FlushCompress, Status};
use glam::DVec3;
use rayon::prelude::*;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The OpenVDB file format version written.
pub const FILE_VERSION: u32 = 224;
/// The OpenVDB library version recorded in the header (informational).
const LIBRARY_VERSION: (u32, u32) = (10, 0);

/// One dense block of float voxels.
#[derive(Clone, Copy, Debug)]
pub struct DenseGrid<'a> {
    /// The grid's name: `density`, `temperature`, `flame`, `fuel`...
    pub name: &'a str,
    /// Voxels along x, y and z.
    pub dims: [u32; 3],
    /// `dims[0] * dims[1] * dims[2]` values, x fastest, then y, then z.
    pub values: &'a [f32],
    /// The value of empty space (0 for smoke).
    pub background: f32,
}

/// One dense block of 3-vector voxels (a `velocity` grid).
#[derive(Clone, Copy, Debug)]
pub struct DenseVec3Grid<'a> {
    pub name: &'a str,
    pub dims: [u32; 3],
    /// x fastest, then y, then z, as [`DenseGrid::values`].
    pub values: &'a [[f32; 3]],
    pub background: [f32; 3],
}

/// Float voxels in tiles of 8³ (OpenVDB's leaves): a sparse block, such
/// as a smoke frame kept in tiles (physics plan section 12).
#[derive(Clone, Copy, Debug)]
pub struct TiledGrid<'a> {
    pub name: &'a str,
    /// Each tile's near voxel, a multiple of 8 on every axis.
    pub tiles: &'a [[u32; 3]],
    /// 512 values per tile, tile after tile, x fastest within one.
    pub values: &'a [f32],
    pub background: f32,
}

/// Any grid [`write_vdb_grids`] writes.
#[derive(Clone, Copy, Debug)]
pub enum VdbGrid<'a> {
    Float(DenseGrid<'a>),
    Vec3(DenseVec3Grid<'a>),
    Tiled(TiledGrid<'a>),
}

/// Write float `grids` to an OpenVDB file at `path`.
///
/// Voxel (0, 0, 0)'s corner sits at `origin` in world space and voxels are
/// `voxel_size` wide, the same for every grid. Leaves (8³ voxels) whose
/// every value is within `cutoff` of the grid's background are left out.
pub fn write_vdb(
    path: &Path,
    origin: DVec3,
    voxel_size: f64,
    grids: &[DenseGrid],
    cutoff: f32,
) -> Result<(), String> {
    let grids: Vec<VdbGrid> = grids.iter().map(|g| VdbGrid::Float(*g)).collect();
    write_vdb_grids(path, origin, voxel_size, &grids, cutoff)
}

/// [`write_vdb`] for float and vec3 grids together. For a vec3 grid a
/// leaf is kept when any component of any voxel is further than `cutoff`
/// from the background's.
///
/// vdb-rs, and so Operandi's own VDB Volume item, can't read vec3 grids
/// (it skips them); OpenVDB and Cycles can.
pub fn write_vdb_grids(
    path: &Path,
    origin: DVec3,
    voxel_size: f64,
    grids: &[VdbGrid],
    cutoff: f32,
) -> Result<(), String> {
    if !(voxel_size.is_finite() && voxel_size > 0.0) {
        return Err(format!(
            "The voxel size must be above zero (got {voxel_size})"
        ));
    }
    if !origin.is_finite() {
        return Err("The volume's origin isn't a finite point".into());
    }
    if cutoff.is_nan() || cutoff < 0.0 {
        return Err(format!("The cutoff must be zero or more (got {cutoff})"));
    }
    let mut names = HashSet::new();
    for g in grids {
        check_grid(g, &mut names)?;
    }
    let file_name = path
        .file_name()
        .ok_or_else(|| format!("{} isn't a file name", path.display()))?;

    let translation = origin + DVec3::splat(0.5 * voxel_size);
    let place = (translation, voxel_size);
    let mut out = Vec::new();
    write_header(&mut out, grids.len() as u32);
    for g in grids {
        match g {
            VdbGrid::Float(g) => {
                let leaves = build_leaves(g.dims, g.values, g.background, cutoff);
                write_grid(&mut out, g.name, leaves, g.background, place);
            }
            VdbGrid::Vec3(g) => {
                let leaves = build_leaves(g.dims, g.values, g.background, cutoff);
                write_grid(&mut out, g.name, leaves, g.background, place);
            }
            VdbGrid::Tiled(g) => {
                let leaves = build_tiled_leaves(g.tiles, g.values, g.background, cutoff);
                write_grid(&mut out, g.name, leaves, g.background, place);
            }
        }
    }

    // Write beside the target under a hidden name, then rename: a rename
    // within one folder replaces the file in one step.
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut tmp_name = std::ffi::OsString::from(".");
    tmp_name.push(file_name);
    tmp_name.push(format!(
        ".{}-{}.tmp",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let tmp: PathBuf = path.with_file_name(tmp_name);
    std::fs::write(&tmp, &out).map_err(|e| format!("Can't write {}: {e}", path.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Can't write {}: {e}", path.display())
    })
}

/// Refuses grid `g` when it has no name, one of `names`, or values that
/// don't fit its size; adds its name to `names`.
fn check_grid<'a>(g: &VdbGrid<'a>, names: &mut HashSet<&'a str>) -> Result<(), String> {
    let (name, len) = match g {
        VdbGrid::Float(g) => (g.name, g.values.len()),
        VdbGrid::Vec3(g) => (g.name, g.values.len()),
        VdbGrid::Tiled(g) => (g.name, g.values.len()),
    };
    if name.is_empty() {
        return Err("A grid has no name".into());
    }
    if !names.insert(name) {
        return Err(format!("Two grids are called {name}"));
    }
    if let VdbGrid::Tiled(t) = g {
        if t.tiles
            .iter()
            .flatten()
            .any(|&c| c % 8 != 0 || c > i32::MAX as u32)
        {
            return Err(format!("The grid {name} has a tile off OpenVDB's leaves"));
        }
        if t.tiles.len().checked_mul(LEAF_VOXELS) != Some(len) {
            return Err(format!(
                "The grid {name} has {} tiles but {len} values",
                t.tiles.len()
            ));
        }
        return Ok(());
    }
    let dims = match g {
        VdbGrid::Float(g) => g.dims,
        VdbGrid::Vec3(g) => g.dims,
        VdbGrid::Tiled(_) => unreachable!("checked above"),
    };
    if dims.iter().any(|&d| d > i32::MAX as u32) {
        return Err(format!("The grid {name} is too big for OpenVDB"));
    }
    let want = dims
        .iter()
        .try_fold(1usize, |n, &d| n.checked_mul(d as usize));
    if want != Some(len) {
        return Err(format!(
            "The grid {name} is {}x{}x{} voxels but has {len} values",
            dims[0], dims[1], dims[2]
        ));
    }
    Ok(())
}

/// A voxel value type OpenVDB stores.
trait Voxel: Copy + PartialEq + Send + Sync {
    /// The grid type name (`Tree_<value>_5_4_3`).
    const TREE_TYPE: &'static str;
    /// The grid class metadata.
    const CLASS: &'static str;
    /// The value an internal node stores in a child's slot.
    const ZERO: Self;
    /// Further than `cutoff` from `bg` (NaN counts as far, so a solver
    /// that blew up shows rather than vanishes).
    fn far(self, bg: Self, cutoff: f32) -> bool;
    fn put(self, out: &mut Vec<u8>);
}

impl Voxel for f32 {
    const TREE_TYPE: &'static str = "Tree_float_5_4_3";
    const CLASS: &'static str = "fog volume";
    const ZERO: Self = 0.0;
    fn far(self, bg: Self, cutoff: f32) -> bool {
        !matches!(
            (self - bg).abs().partial_cmp(&cutoff),
            Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal)
        )
    }
    fn put(self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
}

impl Voxel for [f32; 3] {
    const TREE_TYPE: &'static str = "Tree_vec3s_5_4_3";
    const CLASS: &'static str = "unknown";
    const ZERO: Self = [0.0; 3];
    fn far(self, bg: Self, cutoff: f32) -> bool {
        (0..3).any(|i| self[i].far(bg[i], cutoff))
    }
    fn put(self, out: &mut Vec<u8>) {
        for v in self {
            v.put(out);
        }
    }
}

/// OpenVDB's node sizes: log2 of a leaf's, a lower and an upper internal
/// node's edge in voxels.
const LEAF_LOG2: u32 = 3;
const LOWER_LOG2: u32 = LEAF_LOG2 + 4;
const UPPER_LOG2: u32 = LOWER_LOG2 + 5;
const LEAF_VOXELS: usize = 512;

/// One written leaf.
struct Leaf {
    origin: [i32; 3],
    /// Active voxels, OpenVDB's order (bit `x << 6 | y << 3 | z`).
    mask: [u64; 8],
    /// Its buffer after the mask: the compression byte and the values.
    data: Vec<u8>,
}

impl Leaf {
    /// The upper node's origin, and the leaf's place under it.
    fn key(&self) -> ([i32; 3], usize, usize) {
        let o = self.origin;
        let upper = o.map(|c| c & !((1 << UPPER_LOG2) - 1));
        (
            upper,
            child_offset(o, UPPER_LOG2, LOWER_LOG2),
            child_offset(o, LOWER_LOG2, LEAF_LOG2),
        )
    }
}

/// Where a child (of edge `2^child_log2` voxels) sits in a node of edge
/// `2^node_log2`: x slowest, z fastest, as OpenVDB numbers it.
fn child_offset(c: [i32; 3], node_log2: u32, child_log2: u32) -> usize {
    let n = node_log2 - child_log2;
    let m = (1i32 << node_log2) - 1;
    let [x, y, z] = c.map(|v| ((v & m) >> child_log2) as usize);
    (x << (2 * n)) | (y << n) | z
}

/// Writes one grid of `leaves` (in file order), placed as `(translation,
/// voxel size)`.
fn write_grid<T: Voxel>(
    out: &mut Vec<u8>,
    name: &str,
    leaves: Vec<Leaf>,
    background: T,
    (translation, voxel_size): (DVec3, f64),
) {
    // Grid descriptor: name, type, instance parent, then three offsets
    // (grid, blocks, end) patched once they are known.
    put_str(out, name);
    put_str(out, T::TREE_TYPE);
    put_str(out, "");
    let offsets_at = out.len();
    out.extend_from_slice(&[0; 24]);
    let grid_pos = out.len();

    put_u32(out, 1); // compression: zip
    write_grid_metadata::<T>(out, name, &leaves);

    // Transform: index (i, j, k) names the centre of dense voxel (i, j, k)
    // (OpenVDB's convention: a voxel spans index i - 0.5 to i + 0.5), so
    // the translation is the origin plus half a voxel, and voxel x spans
    // origin + x * size to origin + (x + 1) * size in world space.
    put_str(out, "UniformScaleTranslateMap");
    let s = voxel_size;
    for v in [translation, DVec3::splat(s), DVec3::splat(s)]
        .into_iter()
        .chain([1.0 / s, 1.0 / (s * s), 0.5 / s].map(DVec3::splat))
    {
        for c in v.to_array() {
            out.extend_from_slice(&c.to_le_bytes());
        }
    }

    // Tree topology. The leaves arrive sorted by upper node, lower node and
    // place, which is OpenVDB's order (root children by origin, x first;
    // internal children by offset).
    put_u32(out, 1); // buffer count
    background.put(out);
    let mut uppers: BTreeMap<[i32; 3], BTreeMap<usize, Vec<&Leaf>>> = BTreeMap::new();
    for leaf in &leaves {
        let (upper, lower, _) = leaf.key();
        uppers
            .entry(upper)
            .or_default()
            .entry(lower)
            .or_default()
            .push(leaf);
    }
    put_u32(out, 0); // tiles
    put_u32(out, uppers.len() as u32);
    let mut zip = Compress::new(Compression::fast(), true);
    let mut values_buf = Vec::new();
    for (origin, lowers) in &uppers {
        for c in origin {
            out.extend_from_slice(&c.to_le_bytes());
        }
        let child_mask = mask_of(1 << (3 * (UPPER_LOG2 - LOWER_LOG2)), lowers.keys().copied());
        write_internal_node(out, &child_mask, background, &mut zip, &mut values_buf);
        for leaves in lowers.values() {
            let child_mask = mask_of(
                1 << (3 * (LOWER_LOG2 - LEAF_LOG2)),
                leaves.iter().map(|l| l.key().2),
            );
            write_internal_node(out, &child_mask, background, &mut zip, &mut values_buf);
            for leaf in leaves {
                put_mask(out, &leaf.mask);
            }
        }
    }

    // Leaf buffers, in the same order.
    let block_pos = out.len();
    for lowers in uppers.values() {
        for leaves in lowers.values() {
            for leaf in leaves {
                put_mask(out, &leaf.mask);
                out.extend_from_slice(&leaf.data);
            }
        }
    }
    let end_pos = out.len();
    for (i, pos) in [grid_pos, block_pos, end_pos].into_iter().enumerate() {
        let at = offsets_at + 8 * i;
        out[at..at + 8].copy_from_slice(&(pos as u64).to_le_bytes());
    }
}

/// Every leaf of the dense block that holds a voxel further than `cutoff`
/// from the background, sorted in file order.
fn build_leaves<T: Voxel>(dims: [u32; 3], values: &[T], bg: T, cutoff: f32) -> Vec<Leaf> {
    let [dx, dy, dz] = dims.map(|d| d as usize);
    let blocks = dims.map(|d| d.div_ceil(8) as usize);
    let count = blocks[0] * blocks[1] * blocks[2];
    let mut leaves: Vec<Leaf> = (0..count)
        .into_par_iter()
        .map_init(
            || Compress::new(Compression::fast(), true),
            |zip, i| {
                let b = [
                    i % blocks[0],
                    (i / blocks[0]) % blocks[1],
                    i / (blocks[0] * blocks[1]),
                ];
                let mut vals = [bg; LEAF_VOXELS];
                for lz in 0..8.min(dz - b[2] * 8) {
                    let z = b[2] * 8 + lz;
                    for ly in 0..8.min(dy - b[1] * 8) {
                        let y = b[1] * 8 + ly;
                        let row = (z * dy + y) * dx + b[0] * 8;
                        for lx in 0..8.min(dx - b[0] * 8) {
                            vals[(lx << 6) | (ly << 3) | lz] = values[row + lx];
                        }
                    }
                }
                leaf_of(b.map(|c| (c * 8) as i32), &vals, bg, cutoff, zip)
            },
        )
        .flatten()
        .collect();
    leaves.sort_by_key(Leaf::key);
    leaves
}

/// The leaf at `origin` holding `vals` (OpenVDB's order, bit `x << 6 |
/// y << 3 | z`), or `None` when no voxel is further than `cutoff` from the
/// background. Voxels at the background are inactive.
fn leaf_of<T: Voxel>(
    origin: [i32; 3],
    vals: &[T; LEAF_VOXELS],
    bg: T,
    cutoff: f32,
    zip: &mut Compress,
) -> Option<Leaf> {
    if !vals.iter().any(|v| v.far(bg, cutoff)) {
        return None;
    }
    let mut mask = [0u64; 8];
    for (at, v) in vals.iter().enumerate() {
        if *v != bg {
            mask[at >> 6] |= 1 << (at & 63);
        }
    }
    let mut data = Vec::with_capacity(LEAF_VOXELS * 4 + 16);
    write_values(&mut data, vals, zip);
    Some(Leaf { origin, mask, data })
}

/// Every tile of a tiled block that holds a voxel further than `cutoff`
/// from the background, as a leaf, sorted in file order.
fn build_tiled_leaves<T: Voxel>(tiles: &[[u32; 3]], values: &[T], bg: T, cutoff: f32) -> Vec<Leaf> {
    let mut leaves: Vec<Leaf> = (0..tiles.len())
        .into_par_iter()
        .map_init(
            || Compress::new(Compression::fast(), true),
            |zip, t| {
                let tile = &values[t * LEAF_VOXELS..(t + 1) * LEAF_VOXELS];
                let mut vals = [bg; LEAF_VOXELS];
                for (i, &v) in tile.iter().enumerate() {
                    let (lx, ly, lz) = (i % 8, (i / 8) % 8, i / 64);
                    vals[(lx << 6) | (ly << 3) | lz] = v;
                }
                leaf_of(tiles[t].map(|c| c as i32), &vals, bg, cutoff, zip)
            },
        )
        .flatten()
        .collect();
    leaves.sort_by_key(Leaf::key);
    leaves
}

/// An internal node's masks (no active tiles) and values: the background
/// where there is no child, zero where there is one (OpenVDB's choice).
fn write_internal_node<T: Voxel>(
    out: &mut Vec<u8>,
    child_mask: &[u64],
    background: T,
    zip: &mut Compress,
    values: &mut Vec<T>,
) {
    put_mask(out, child_mask);
    put_mask(out, &vec![0; child_mask.len()]);
    values.clear();
    values.extend((0..child_mask.len() * 64).map(|i| {
        if child_mask[i >> 6] >> (i & 63) & 1 == 1 {
            T::ZERO
        } else {
            background
        }
    }));
    write_values(out, values, zip);
}

/// One node's values: the per-node compression byte (6, "no mask, all
/// values") and the values, zipped, or raw with a negative size when
/// zipping doesn't make them smaller.
fn write_values<T: Voxel>(out: &mut Vec<u8>, values: &[T], zip: &mut Compress) {
    out.push(6);
    let mut raw = Vec::with_capacity(std::mem::size_of_val(values));
    for v in values {
        v.put(&mut raw);
    }
    zip.reset();
    let mut zipped = Vec::with_capacity(raw.len() + 64);
    let ok = matches!(
        zip.compress_vec(&raw, &mut zipped, FlushCompress::Finish),
        Ok(Status::StreamEnd)
    );
    if ok && zipped.len() < raw.len() {
        out.extend_from_slice(&(zipped.len() as i64).to_le_bytes());
        out.extend_from_slice(&zipped);
    } else {
        out.extend_from_slice(&(-(raw.len() as i64)).to_le_bytes());
        out.extend_from_slice(&raw);
    }
}

fn write_header(out: &mut Vec<u8>, grid_count: u32) {
    out.extend_from_slice(&0x5644_4220u64.to_le_bytes()); // "VDB "
    put_u32(out, FILE_VERSION);
    put_u32(out, LIBRARY_VERSION.0);
    put_u32(out, LIBRARY_VERSION.1);
    out.push(1); // grid offsets present
    out.extend_from_slice(uuid().as_bytes());
    put_u32(out, 1); // file metadata
    put_meta_str(out, "creator", "Operandi");
    put_u32(out, grid_count);
}

/// The grid's metadata, sorted by name as OpenVDB keeps it.
fn write_grid_metadata<T: Voxel>(out: &mut Vec<u8>, name: &str, leaves: &[Leaf]) {
    let mut lo = [i32::MAX; 3];
    let mut hi = [i32::MIN; 3];
    let mut active = 0i64;
    for leaf in leaves {
        for (w, &word) in leaf.mask.iter().enumerate() {
            active += i64::from(word.count_ones());
            let mut bits = word;
            while bits != 0 {
                let at = w * 64 + bits.trailing_zeros() as usize;
                bits &= bits - 1;
                let c = [at >> 6, (at >> 3) & 7, at & 7];
                for i in 0..3 {
                    let v = leaf.origin[i] + c[i] as i32;
                    lo[i] = lo[i].min(v);
                    hi[i] = hi[i].max(v);
                }
            }
        }
    }
    if active == 0 {
        // No active voxels: an empty box (max below min) at index 0, which
        // a reader widening by half a voxel sees as a point at the origin.
        (lo, hi) = ([0; 3], [-1; 3]);
    }
    let value_bytes = std::mem::size_of::<T>() as i64;
    let mem_bytes = leaves.len() as i64 * (LEAF_VOXELS as i64 * value_bytes + 96);
    let is_vec = T::TREE_TYPE.contains("vec3");
    put_u32(out, if is_vec { 10 } else { 9 });
    put_meta_str(out, "class", T::CLASS);
    put_meta(out, "file_bbox_max", "vec3i", &vec3i(hi));
    put_meta(out, "file_bbox_min", "vec3i", &vec3i(lo));
    put_meta_str(out, "file_compression", "zip");
    put_meta(out, "file_mem_bytes", "int64", &mem_bytes.to_le_bytes());
    put_meta(out, "file_voxel_count", "int64", &active.to_le_bytes());
    put_meta(out, "is_local_space", "bool", &[0]);
    put_meta(out, "is_saved_as_half_float", "bool", &[0]);
    put_meta_str(out, "name", name);
    if is_vec {
        put_meta_str(out, "vector_type", "invariant");
    }
}

fn vec3i(v: [i32; 3]) -> Vec<u8> {
    v.iter().flat_map(|c| c.to_le_bytes()).collect()
}

fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    put_u32(out, s.len() as u32);
    out.extend_from_slice(s.as_bytes());
}

fn put_meta(out: &mut Vec<u8>, name: &str, type_name: &str, value: &[u8]) {
    put_str(out, name);
    put_str(out, type_name);
    put_u32(out, value.len() as u32);
    out.extend_from_slice(value);
}

fn put_meta_str(out: &mut Vec<u8>, name: &str, value: &str) {
    put_meta(out, name, "string", value.as_bytes());
}

fn put_mask(out: &mut Vec<u8>, words: &[u64]) {
    for w in words {
        out.extend_from_slice(&w.to_le_bytes());
    }
}

/// A node mask of `bits` bits with `set` on.
fn mask_of(bits: usize, set: impl Iterator<Item = usize>) -> Vec<u64> {
    let mut m = vec![0u64; bits / 64];
    for i in set {
        m[i >> 6] |= 1 << (i & 63);
    }
    m
}

/// A version-4-style UUID string (36 characters) for the file header. It
/// only has to differ between files, so it's mixed from the clock, the
/// process and a counter rather than a random source.
fn uuid() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    let mut state = nanos
        ^ (u64::from(std::process::id()) << 32)
        ^ COUNTER
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut next = || {
        // splitmix64
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    let (a, b) = (next(), next());
    let b = (b & !0xC000_0000_0000_0000) | 0x8000_0000_0000_0000; // variant
    let a = (a & !0xF000) | 0x4000; // version 4
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        a >> 32,
        (a >> 16) & 0xFFFF,
        a & 0xFFFF,
        b >> 48,
        b & 0xFFFF_FFFF_FFFF
    )
}
