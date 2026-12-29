//! Reading a VDB Volume's voxels (volume.rs) from an OpenVDB file into a
//! sparse brick atlas the viewport ray marches (the app's `volume_gpu.rs`).
//!
//! Why bricks and not the VDB tree: the shader then needs two lookups per
//! sample instead of a tree walk, and still skips empty space a whole
//! brick at a time, which is where the speed comes from on real smoke
//! (typically 70–90 % empty). The layout follows Leonard Billeke's VDBKit
//! for Modo (MIT, his own code):
//!
//! - **atlas**: only the non-empty 8³ bricks, packed side by side, two
//!   half floats per voxel (density, temperature);
//! - **indirection**: one entry per brick slot of the volume's box, the
//!   brick's index in the atlas or [`EMPTY`].
//!
//! 8 is OpenVDB's leaf size, so at full resolution a leaf is copied into
//! its brick as it is. A volume bigger than the memory cap is read at
//! every 2nd (3rd...) voxel until it fits.
//!
//! The file is read with vdb-rs (MIT, vendored in `vendor/vdb-rs` with
//! fixes that turn its panics into errors). Blosc and Zip compressed files
//! (Houdini's and EmberGen's defaults) and half-float grids are read.
use glam::{DMat4, DVec3, IVec3};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use crate::volume_memory::DenseVolume;

/// Voxels along a brick's edge (OpenVDB's leaf size).
pub const BRICK: i32 = 8;
const BRICK_VOXELS: usize = (BRICK * BRICK * BRICK) as usize;
/// An indirection entry with no brick.
pub const EMPTY: u32 = u32::MAX;
/// Most bricks along one axis of the atlas or the indirection (the
/// graphics card's 3D texture limit, 2048 texels, over 8).
pub const MAX_AXIS_BRICKS: i32 = 256;
/// Largest step between read voxels before giving up.
const MAX_STRIDE: i32 = 16;

/// How to read a volume.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadOptions {
    /// Empty: `density`, `smoke`, `d`, then the first float grid.
    pub density_grid: String,
    /// Empty: `temperature`, `flames`, `flame`, `heat`, `fire`, `temp`.
    pub temperature_grid: String,
    /// Bricks with no voxel above this density are dropped.
    pub cutoff: f32,
    /// Most bytes the atlas may take on the graphics card.
    pub max_bytes: usize,
}

impl Default for LoadOptions {
    fn default() -> Self {
        Self {
            density_grid: String::new(),
            temperature_grid: String::new(),
            cutoff: 0.001,
            max_bytes: 512 << 20,
        }
    }
}

impl LoadOptions {
    pub fn of(source: &crate::volume::VolumeSource) -> Self {
        Self {
            density_grid: source.density_grid.clone(),
            temperature_grid: source.temperature_grid.clone(),
            cutoff: source.cutoff(),
            max_bytes: (source.max_memory as usize) << 20,
        }
    }
}

/// One volume, ready for the graphics card.
#[derive(Clone, Debug, PartialEq)]
pub struct Bricks {
    /// (density, temperature) per voxel as half-float bits, brick after
    /// brick in atlas order: x fastest, then y, then z, over the whole
    /// atlas (`atlas_bricks * BRICK` voxels per axis).
    pub atlas: Vec<[u16; 2]>,
    /// The atlas's size in bricks.
    pub atlas_bricks: [u32; 3],
    /// One entry per brick slot of the box (x fastest): the brick's index
    /// in the atlas, or [`EMPTY`].
    pub indirection: Vec<u32>,
    /// The box's size in bricks.
    pub slots: [u32; 3],
    /// Bricks kept.
    pub bricks: usize,
    /// The index-space voxel the box's first texel is centred on.
    pub origin: IVec3,
    /// Index-space voxels between neighbouring texels (1 at full
    /// resolution).
    pub stride: i32,
    /// The file's index space (voxel centres on whole numbers) to its world
    /// space.
    pub index_to_world: DMat4,
    /// One voxel's size in world units (the mean of the three axes).
    pub voxel_size: f64,
    /// The bricks' box in the file's world space (whole bricks, so a
    /// little bigger than the voxels).
    pub bounds: [DVec3; 2],
    /// The box the grid's active voxels fill, from the file's header (the
    /// bricks' box when the file doesn't say), in the file's world space.
    /// Center and the drawn box use this one, as `file_bounds` does.
    pub file_bounds: [DVec3; 2],
    /// Smallest and largest density kept.
    pub density_range: [f32; 2],
    /// The temperature range fire lives in: the 50th and 95th percentiles
    /// of the voxels carrying heat (raw min and max are an empty voxel and
    /// a lone outlier, VDBKit's finding). The range is `[0.0, 1.0]`
    /// when no kept density voxel carries heat.
    pub temperature_range: [f32; 2],
    pub density_grid: String,
    pub temperature_grid: Option<String>,
    /// Every grid in the file.
    pub grids: Vec<String>,
    /// No grid had a usual density name: the first float grid was taken.
    pub guessed_density: bool,
}

impl Bricks {
    /// The box in index space: `[min, max]` around the texel centres.
    pub fn index_box(&self) -> [DVec3; 2] {
        let half = f64::from(self.stride) * 0.5;
        let lo = self.origin.as_dvec3() - DVec3::splat(half);
        let size = DVec3::new(
            f64::from(self.slots[0]),
            f64::from(self.slots[1]),
            f64::from(self.slots[2]),
        ) * f64::from(BRICK * self.stride);
        [lo, lo + size]
    }
    /// The box's size in texels (its slots times [`BRICK`]).
    pub fn texel_dims(&self) -> DVec3 {
        DVec3::new(
            f64::from(self.slots[0]),
            f64::from(self.slots[1]),
            f64::from(self.slots[2]),
        ) * f64::from(BRICK)
    }
    /// Bytes the atlas takes on the graphics card.
    pub fn atlas_bytes(&self) -> usize {
        self.atlas.len() * 4
    }
    /// A short line for the item's panel ("2,314 bricks, 37 MB...").
    pub fn summary(&self) -> String {
        let mut s = format!(
            "{} bricks, {:.1} MB, grids: {}",
            self.bricks,
            self.atlas_bytes() as f64 / 1e6,
            self.density_grid
        );
        if let Some(t) = &self.temperature_grid {
            s.push_str(&format!(", {t}"));
        }
        if self.stride > 1 {
            s.push_str(&format!(" (every {}th voxel, Max Memory)", self.stride));
        }
        if self.guessed_density {
            s.push_str(" (no grid called density: set Density Grid)");
        }
        s
    }
}

const DENSITY_NAMES: &[&str] = &["density", "smoke", "d"];
// EmberGen writes "flames", Houdini "temperature", Blender "flame".
const TEMPERATURE_NAMES: &[&str] = &["temperature", "flames", "flame", "heat", "fire", "temp"];

// The ones that hold fire itself: where they have a value something burns,
// smoke or not. The others are also warm where nothing glows.
const FIRE_NAMES: &[&str] = &["flames", "flame", "fire"];
/// Fire dimmer than this isn't kept where there is no smoke.
const FIRE_CUTOFF: f32 = 0.001;

/// Read the volume in `path`.
pub fn load(path: &Path, options: &LoadOptions) -> Result<Bricks, String> {
    // A simulated frame still in memory skips unzipping and parsing.
    if let Some(volume) = crate::volume_memory::voxels(path) {
        let read = read_dense(&volume, options)?;
        // The dense copy is the biggest part: gone before the bricks are made.
        drop(volume);
        return bake(read, options);
    }
    let file =
        std::fs::File::open(path).map_err(|e| format!("Can't open {}: {e}", path.display()))?;
    // A safety net under vdb-rs's own checks: an unexpected panic on a
    // damaged file is an error message, not a crash.
    let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        read_grids(std::io::BufReader::new(file), options)
    }))
    .unwrap_or_else(|_| {
        Err("The file is damaged or uses a VDB feature Operandi can't read".into())
    })?;
    bake(read, options)
}

/// Only the box `path`'s density grid fills, in the file's world space,
/// from the grid's header (fast: no voxels are read).
pub fn file_bounds(path: &Path, density_grid: &str) -> Result<[DVec3; 2], String> {
    let file =
        std::fs::File::open(path).map_err(|e| format!("Can't open {}: {e}", path.display()))?;
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut reader =
            vdb_rs::VdbReader::new(std::io::BufReader::new(file)).map_err(vdb_error)?;
        let name = pick_density(&reader, density_grid)?.0;
        let d = &reader.grid_descriptors[&name];
        let (lo, hi) = (
            d.aabb_min().map_err(|e| e.to_string())?,
            d.aabb_max().map_err(|e| e.to_string())?,
        );
        let m = index_to_world(&reader.read_transform_only(&name).map_err(vdb_error)?);
        Ok(world_box(m, lo.as_dvec3() - 0.5, hi.as_dvec3() + 0.5))
    }))
    .unwrap_or_else(|_| Err("The file is damaged or uses a VDB feature Operandi can't read".into()))
}

fn vdb_error(e: vdb_rs::ParseError) -> String {
    match e {
        vdb_rs::ParseError::MagicMismatch => "Not an OpenVDB file".into(),
        vdb_rs::ParseError::IoError(e) => format!("The file ends early or can't be read ({e})"),
        e => format!("Can't read this VDB file: {e}"),
    }
}

fn is_float(reader: &vdb_rs::VdbReader<impl std::io::Read + std::io::Seek>, name: &str) -> bool {
    reader
        .grid_descriptors
        .get(name)
        .is_some_and(|d| d.grid_type.starts_with("Tree_float_5_4_3"))
}

fn find_grid(
    reader: &vdb_rs::VdbReader<impl std::io::Read + std::io::Seek>,
    names: &[&str],
) -> Option<String> {
    names.iter().find_map(|want| {
        let mut grids: Vec<&String> = reader.grid_descriptors.keys().collect();
        grids.sort();
        grids
            .into_iter()
            .find(|g| g.eq_ignore_ascii_case(want) && is_float(reader, g))
            .cloned()
    })
}

/// The density grid: the one named, else a usual name, else the first
/// float grid (`true`: guessed).
fn pick_density(
    reader: &vdb_rs::VdbReader<impl std::io::Read + std::io::Seek>,
    wanted: &str,
) -> Result<(String, bool), String> {
    if !wanted.is_empty() {
        return find_grid(reader, &[wanted])
            .map(|g| (g, false))
            .ok_or(format!("The file has no float grid called {wanted}"));
    }
    if let Some(g) = find_grid(reader, DENSITY_NAMES) {
        return Ok((g, false));
    }
    let mut grids: Vec<&String> = reader.grid_descriptors.keys().collect();
    grids.sort();
    grids
        .into_iter()
        .find(|g| is_float(reader, g))
        .map(|g| (g.clone(), true))
        .ok_or("The file has no float grid to show as density".into())
}

/// The voxels of one float grid: its leaves (8³, by origin) and its
/// constant tiles (origin, edge in voxels, value).
struct Voxels {
    leaves: HashMap<IVec3, Box<[f32; BRICK_VOXELS]>>,
    tiles: Vec<(IVec3, i32, f32)>,
}

impl Voxels {
    fn of(grid: &vdb_rs::Grid<f32>) -> Self {
        use vdb_rs::Node;
        let mut leaves = HashMap::new();
        let mut tiles = Vec::new();
        for n5 in &grid.tree.root_nodes {
            for (idx, n4) in &n5.nodes {
                let _ = idx;
                for n3 in n4.nodes.values() {
                    if n3.buffer.len() != BRICK_VOXELS {
                        continue;
                    }
                    let mut leaf = Box::new([0f32; BRICK_VOXELS]);
                    // OpenVDB's leaf order is x-major: (x << 6) | (y << 3) | z.
                    // Bricks are x-fastest, so transpose.
                    for x in 0..8 {
                        for y in 0..8 {
                            for z in 0..8 {
                                let v = n3.buffer[(x << 6) | (y << 3) | z];
                                // Inactive voxels read as background, which
                                // vdb-rs leaves as stored; keep only finite.
                                leaf[(z * 64) + (y * 8) + x] = if v.is_finite() { v } else { 0.0 };
                            }
                        }
                    }
                    leaves.insert(n3.origin, leaf);
                }
                // Active tiles of a level-1 node: 8³ constant regions.
                if n4.data.len() == 4096 {
                    for i in n4.value_mask.iter_ones() {
                        if !n4.child_mask[i] {
                            let at = n4.offset_to_global_coord(vdb_rs::Index(i as u32)).0;
                            tiles.push((at, 8, n4.data[i]));
                        }
                    }
                }
            }
            // Active tiles of a level-2 node: 128³ constant regions.
            if n5.data.len() == 32768 {
                for i in n5.value_mask.iter_ones() {
                    if !n5.child_mask[i] {
                        let at = n5.offset_to_global_coord(vdb_rs::Index(i as u32)).0;
                        tiles.push((at, 128, n5.data[i]));
                    }
                }
            }
        }
        Self { leaves, tiles }
    }

    /// The voxels `vdb_write` keeps of a dense grid (x fastest): its 8³
    /// leaves with any value further than `cutoff` from 0, and the box of
    /// their voxels that aren't 0 (the file's active box), if any.
    fn of_dense(dims: [u32; 3], values: &[f32], cutoff: f32) -> (Self, Option<(IVec3, IVec3)>) {
        let [dx, dy, dz] = dims.map(|d| d as usize);
        let mut leaves = HashMap::new();
        let mut active: Option<(IVec3, IVec3)> = None;
        for bz in (0..dz).step_by(8) {
            for by in (0..dy).step_by(8) {
                for bx in (0..dx).step_by(8) {
                    let mut leaf = Box::new([0f32; BRICK_VOXELS]);
                    let mut keep = false;
                    let (mut lo, mut hi) = (IVec3::MAX, IVec3::MIN);
                    for z in bz..(bz + 8).min(dz) {
                        for y in by..(by + 8).min(dy) {
                            let row = (z * dy + y) * dx;
                            for x in bx..(bx + 8).min(dx) {
                                let v = values[row + x];
                                // As `write_vdb`: NaN is far from anything.
                                keep |= v.is_nan() || v.abs() > cutoff;
                                if v != 0.0 {
                                    let c = IVec3::new(x as i32, y as i32, z as i32);
                                    (lo, hi) = (lo.min(c), hi.max(c));
                                }
                                let at = ((z - bz) * 64) + ((y - by) * 8) + (x - bx);
                                leaf[at] = if v.is_finite() { v } else { 0.0 };
                            }
                        }
                    }
                    if !keep {
                        continue;
                    }
                    if lo.cmple(hi).all() {
                        active = Some(active.map_or((lo, hi), |(a, b)| (a.min(lo), b.max(hi))));
                    }
                    leaves.insert(IVec3::new(bx as i32, by as i32, bz as i32), leaf);
                }
            }
        }
        let tiles = Vec::new();
        (Self { leaves, tiles }, active)
    }

    /// The value at index-space voxel `c`.
    fn at(&self, c: IVec3) -> f32 {
        let origin = c & IVec3::splat(!(BRICK - 1));
        if let Some(leaf) = self.leaves.get(&origin) {
            let l = c - origin;
            return leaf[(l.z * 64 + l.y * 8 + l.x) as usize];
        }
        self.tiles
            .iter()
            .find(|(o, size, _)| c.cmpge(*o).all() && c.cmplt(*o + IVec3::splat(*size)).all())
            .map_or(0.0, |t| t.2)
    }

    /// Every brick origin (multiple of 8) that holds data.
    fn brick_origins(&self) -> Vec<IVec3> {
        let mut out: Vec<IVec3> = self.leaves.keys().copied().collect();
        for &(o, size, value) in &self.tiles {
            if !value.is_finite() || value == 0.0 {
                continue;
            }
            let n = size / BRICK;
            for z in 0..n {
                for y in 0..n {
                    for x in 0..n {
                        out.push(o + IVec3::new(x, y, z) * BRICK);
                    }
                }
            }
        }
        out.sort_by_key(|p| (p.z, p.y, p.x));
        out.dedup();
        out
    }
}

struct Read {
    density: Voxels,
    active_box: Option<[DVec3; 2]>,
    temperature: Option<Voxels>,
    index_to_world: DMat4,
    density_grid: String,
    temperature_grid: Option<String>,
    grids: Vec<String>,
    guessed: bool,
}

impl Read {
    /// The temperature grid when it holds fire itself ([`FIRE_NAMES`]).
    fn fire(&self) -> Option<&Voxels> {
        let name = self.temperature_grid.as_deref()?;
        let fire = FIRE_NAMES.iter().any(|f| name.eq_ignore_ascii_case(f));
        self.temperature.as_ref().filter(|_| fire)
    }
}

/// What makes a voxel show: smoke thicker than Density Cutoff, or fire,
/// which burns without smoke too.
#[derive(Clone, Copy)]
struct Shows {
    density: f32,
    fire: Option<f32>,
}

impl Shows {
    fn voxel(self, d: f32, t: f32) -> bool {
        d > self.density || self.fire.is_some_and(|f| t > f)
    }
}

fn read_grids(
    reader: impl std::io::Read + std::io::Seek,
    options: &LoadOptions,
) -> Result<Read, String> {
    let mut reader = vdb_rs::VdbReader::new(reader).map_err(vdb_error)?;
    let mut grids: Vec<String> = reader.grid_descriptors.keys().cloned().collect();
    grids.sort();
    let (density_grid, guessed) = pick_density(&reader, &options.density_grid)?;
    let temperature_grid = if options.temperature_grid.is_empty() {
        find_grid(&reader, TEMPERATURE_NAMES)
    } else {
        Some(
            find_grid(&reader, &[options.temperature_grid.as_str()]).ok_or(format!(
                "The file has no float grid called {}",
                options.temperature_grid
            ))?,
        )
    }
    .filter(|t| *t != density_grid);
    let header_box = reader.grid_descriptors.get(&density_grid).and_then(|d| {
        Some((
            d.aabb_min().ok()?.as_dvec3() - 0.5,
            d.aabb_max().ok()?.as_dvec3() + 0.5,
        ))
    });
    let density = reader.read_grid::<f32>(&density_grid).map_err(vdb_error)?;
    let to_world = index_to_world(&density.transform);
    let active_box = header_box.map(|(lo, hi)| world_box(to_world, lo, hi));
    let temperature = match &temperature_grid {
        Some(name) => {
            let t = reader.read_grid::<f32>(name).map_err(vdb_error)?;
            // A temperature grid on another voxel grid is read through the
            // density grid's voxels (provisional: nearest voxel).
            if index_to_world(&t.transform).abs_diff_eq(to_world, 1e-9) {
                Some(Voxels::of(&t))
            } else {
                None
            }
        }
        None => None,
    };
    let temperature_grid = temperature.as_ref().and(temperature_grid);
    Ok(Read {
        density: Voxels::of(&density),
        active_box,
        temperature,
        index_to_world: to_world,
        density_grid,
        temperature_grid,
        grids,
        guessed,
    })
}

/// [`read_grids`] for voxels still in memory (volume_memory.rs): what
/// reading the file `vdb_write::write_vdb` makes of them gives.
fn read_dense(volume: &DenseVolume, options: &LoadOptions) -> Result<Read, String> {
    let want = volume.dims.iter().map(|&d| d as usize).product::<usize>();
    if let Some((name, _)) = volume.grids.iter().find(|g| g.1.len() != want) {
        return Err(format!("The grid {name} doesn't fill its box"));
    }
    let mut grids: Vec<String> = volume.grids.iter().map(|g| g.0.clone()).collect();
    grids.sort();
    // As `find_grid`: every grid here is a float grid.
    let find = |names: &[&str]| {
        names
            .iter()
            .find_map(|want| grids.iter().find(|g| g.eq_ignore_ascii_case(want)).cloned())
    };
    let named =
        |name: &str| find(&[name]).ok_or(format!("The file has no float grid called {name}"));
    let (density_grid, guessed) = if !options.density_grid.is_empty() {
        (named(&options.density_grid)?, false)
    } else if let Some(g) = find(DENSITY_NAMES) {
        (g, false)
    } else {
        let first = grids.first().cloned();
        (
            first.ok_or("The file has no float grid to show as density")?,
            true,
        )
    };
    let temperature_grid = if options.temperature_grid.is_empty() {
        find(TEMPERATURE_NAMES)
    } else {
        Some(named(&options.temperature_grid)?)
    }
    .filter(|t| *t != density_grid);
    let voxels = |name: &str| {
        let values = &volume.grids.iter().find(|g| g.0 == name)?.1;
        Some(Voxels::of_dense(volume.dims, values, volume.cutoff))
    };
    let Some((density, active)) = voxels(&density_grid) else {
        return Err(format!("The file has no float grid called {density_grid}"));
    };
    let vs = volume.voxel_size;
    let to_world = DMat4::from_translation(volume.origin + DVec3::splat(0.5 * vs))
        * DMat4::from_scale(DVec3::splat(vs));
    // The file's header box: its active voxels, or an empty box at 0.
    let (lo, hi) = active.unwrap_or((IVec3::ZERO, IVec3::NEG_ONE));
    let active_box = world_box(to_world, lo.as_dvec3() - 0.5, hi.as_dvec3() + 0.5);
    let temperature = temperature_grid.as_deref().and_then(voxels).map(|t| t.0);
    Ok(Read {
        density,
        active_box: Some(active_box),
        temperature,
        index_to_world: to_world,
        density_grid,
        temperature_grid,
        grids,
        guessed,
    })
}

/// A grid's index-to-world matrix.
fn index_to_world(map: &vdb_rs::Map) -> DMat4 {
    match map {
        vdb_rs::Map::UniformScaleMap { scale_values, .. }
        | vdb_rs::Map::ScaleMap { scale_values, .. } => DMat4::from_scale(*scale_values),
        vdb_rs::Map::ScaleTranslateMap {
            translation,
            scale_values,
            ..
        } => DMat4::from_translation(*translation) * DMat4::from_scale(*scale_values),
        vdb_rs::Map::TranslationMap { translation } => DMat4::from_translation(*translation),
        // OpenVDB's row-major matrix for row vectors is glam's column-major
        // matrix for column vectors.
        vdb_rs::Map::AffineMap { matrix } => DMat4::from_cols_array(matrix),
    }
}

fn world_box(m: DMat4, lo: DVec3, hi: DVec3) -> [DVec3; 2] {
    let mut a = DVec3::splat(f64::INFINITY);
    let mut b = DVec3::splat(f64::NEG_INFINITY);
    for i in 0..8 {
        let p = DVec3::new(
            if i & 1 == 0 { lo.x } else { hi.x },
            if i & 2 == 0 { lo.y } else { hi.y },
            if i & 4 == 0 { lo.z } else { hi.z },
        );
        let q = m.transform_point3(p);
        a = a.min(q);
        b = b.max(q);
    }
    [a, b]
}

fn floor_div(a: IVec3, b: i32) -> IVec3 {
    IVec3::new(a.x.div_euclid(b), a.y.div_euclid(b), a.z.div_euclid(b))
}

/// The bricks a volume is stored in: their places in the coarse grid,
/// from its lowest brick, at the stride that fits the memory cap.
struct Layout {
    stride: i32,
    /// Voxel index of the lowest brick's first voxel.
    origin: IVec3,
    /// Occupied places, sorted z, y, x.
    keys: Vec<IVec3>,
    /// Places along each axis.
    slots: IVec3,
}

/// The smallest stride whose bricks fit the memory cap and the texture
/// size limit, for bricks with data at `origins` (voxel indices).
fn layout(origins: &[IVec3], max_bytes: usize) -> Result<Layout, String> {
    // Leaf coordinates (origin / 8) of every brick with data, from the
    // volume's lowest corner, so a coarser stride groups bricks from there.
    let leaf_keys: Vec<IVec3> = origins.iter().map(|o| floor_div(*o, BRICK)).collect();
    let low_key = leaf_keys.iter().fold(IVec3::MAX, |a, b| a.min(*b));
    let mut stride = 1;
    loop {
        let mut keys: Vec<IVec3> = leaf_keys.iter().map(|k| (*k - low_key) / stride).collect();
        keys.sort_by_key(|p| (p.z, p.y, p.x));
        keys.dedup();
        let hi = keys.iter().fold(IVec3::ZERO, |a, b| a.max(*b));
        let slots = hi + IVec3::ONE;
        let bytes = keys.len() * BRICK_VOXELS * 4;
        let fits = bytes <= max_bytes.max(BRICK_VOXELS * 4)
            && slots.max_element() <= MAX_AXIS_BRICKS * 8
            && (keys.len() as f64).cbrt().ceil() as i32 <= MAX_AXIS_BRICKS;
        if fits {
            return Ok(Layout {
                stride,
                origin: low_key * BRICK,
                keys,
                slots,
            });
        }
        if stride >= MAX_STRIDE {
            return Err("The volume is too big to show even at every 16th voxel".into());
        }
        stride += 1;
    }
}

type Brick = Box<[[f32; 2]; BRICK_VOXELS]>;

/// The (density, temperature) voxels of the brick at `base`, and whether
/// any of them shows.
fn read_brick(read: &Read, base: IVec3, stride: i32, shows: Shows) -> (Brick, bool) {
    let mut brick = Box::new([[0f32; 2]; BRICK_VOXELS]);
    let mut any = false;
    let direct = (stride == 1)
        .then(|| read.density.leaves.get(&base))
        .flatten();
    let direct_t = (stride == 1)
        .then(|| read.temperature.as_ref().and_then(|t| t.leaves.get(&base)))
        .flatten();
    for z in 0..BRICK {
        for y in 0..BRICK {
            for x in 0..BRICK {
                let i = (z * 64 + y * 8 + x) as usize;
                let c = base + IVec3::new(x, y, z) * stride;
                let d = match direct {
                    Some(leaf) => leaf[i],
                    None => read.density.at(c),
                };
                let t = match (direct_t, &read.temperature) {
                    (Some(leaf), _) => leaf[i],
                    (None, Some(t)) => t.at(c),
                    (None, None) => 0.0,
                };
                let (d, t) = (finite(d), finite(t));
                brick[i] = [d, t];
                any |= shows.voxel(d, t);
            }
        }
    }
    (brick, any)
}

/// The value range fire is drawn in, from the voxels carrying heat:
/// robust percentiles at fixed memory.
fn hot_range(hot: &[f32], hot_max: f32) -> [f32; 2] {
    const BINS: usize = 4096;
    if hot.is_empty() || hot_max <= 0.0 {
        return [0.0, 1.0];
    }
    let mut hist = vec![0u32; BINS];
    for t in hot {
        hist[((t / hot_max) * (BINS - 1) as f32) as usize] += 1;
    }
    let at = |p: f64| {
        let want = (hot.len() as f64 * p) as u64;
        let mut seen = 0u64;
        for (i, n) in hist.iter().enumerate() {
            seen += u64::from(*n);
            if seen > want {
                return (i as f32 + 0.5) / BINS as f32 * hot_max;
            }
        }
        hot_max
    };
    // p50 as the floor (below it is warm smoke, not visible fire); p95
    // as the ceiling: the top half-percent jumps around between frames.
    let (lo, hi) = (at(0.50), at(0.95));
    if hi > lo { [lo, hi] } else { [0.0, hot_max] }
}

/// The bricks side by side in a near-cube, so no axis passes the limit:
/// the half-float texels and the bricks along each axis.
fn pack_atlas(kept: &[Brick]) -> (Vec<[u16; 2]>, [usize; 3]) {
    let n = kept.len();
    let ax = ((n as f64).cbrt().ceil() as usize).max(1);
    let ay = ax;
    let az = n.div_ceil(ax * ay).max(1);
    let dim = [ax * 8, ay * 8, az * 8];
    let mut atlas = vec![[0u16; 2]; dim[0] * dim[1] * dim[2]];
    for (b, brick) in kept.iter().enumerate() {
        let (cx, cy, cz) = (b % ax, (b / ax) % ay, b / (ax * ay));
        for z in 0..8 {
            for y in 0..8 {
                for x in 0..8 {
                    let [d, t] = brick[z * 64 + y * 8 + x];
                    let at = ((cz * 8 + z) * dim[1] + cy * 8 + y) * dim[0] + cx * 8 + x;
                    atlas[at] = [
                        half::f16::from_f32(d).to_bits(),
                        half::f16::from_f32(t).to_bits(),
                    ];
                }
            }
        }
    }
    (atlas, [ax, ay, az])
}

fn bake(read: Read, options: &LoadOptions) -> Result<Bricks, String> {
    let mut origins = read.density.brick_origins();
    let smoke = !origins.is_empty();
    if let Some(fire) = read.fire() {
        origins.extend(fire.brick_origins());
    }
    if origins.is_empty() {
        return Err(format!("The grid {} has no voxels", read.density_grid));
    }
    let shows = Shows {
        density: options.cutoff.max(0.0),
        fire: read.fire().map(|_| FIRE_CUTOFF),
    };
    let Layout {
        stride,
        origin,
        keys,
        slots,
    } = layout(&origins, options.max_bytes)?;
    let slot_count = slots.x as usize * slots.y as usize * slots.z as usize;
    let mut indirection = vec![EMPTY; slot_count];
    let mut kept: Vec<Brick> = Vec::new();
    let mut d_range = [f32::INFINITY, f32::NEG_INFINITY];
    let mut hot: Vec<f32> = Vec::new();
    let mut hot_max = 0f32;
    for s in &keys {
        let (brick, any) = read_brick(&read, origin + *s * BRICK * stride, stride, shows);
        if !any {
            continue;
        }
        for &[d, t] in brick.iter() {
            d_range[0] = d_range[0].min(d);
            d_range[1] = d_range[1].max(d);
            if t > 0.0 && shows.voxel(d, t) {
                hot_max = hot_max.max(t);
                if hot.len() < (1 << 22) {
                    hot.push(t);
                }
            }
        }
        indirection[(s.z * slots.y * slots.x + s.y * slots.x + s.x) as usize] = kept.len() as u32;
        kept.push(brick);
    }
    if kept.is_empty() {
        return Err("Every voxel is below Density Cutoff: lower it".into());
    }
    let (atlas, atlas_bricks) = pack_atlas(&kept);
    let m = read.index_to_world;
    let voxel_size = (m.x_axis.truncate().length()
        + m.y_axis.truncate().length()
        + m.z_axis.truncate().length())
        / 3.0;
    let mut out = Bricks {
        atlas,
        atlas_bricks: atlas_bricks.map(|n| n as u32),
        indirection,
        slots: [slots.x as u32, slots.y as u32, slots.z as u32],
        bricks: kept.len(),
        origin,
        stride,
        index_to_world: m,
        voxel_size: if voxel_size > 1e-12 {
            voxel_size * f64::from(stride)
        } else {
            1.0
        },
        bounds: [DVec3::ZERO; 2],
        file_bounds: [DVec3::ZERO; 2],
        density_range: if d_range[0] <= d_range[1] {
            d_range
        } else {
            [0.0, 1.0]
        },
        temperature_range: hot_range(&hot, hot_max),
        density_grid: read.density_grid,
        temperature_grid: read.temperature_grid,
        grids: read.grids,
        guessed_density: read.guessed,
    };
    let [lo, hi] = out.index_box();
    out.bounds = world_box(m, lo, hi);
    // The density grid's box, or without smoke the box of the fire.
    out.file_bounds = read.active_box.filter(|_| smoke).unwrap_or(out.bounds);
    Ok(out)
}

fn finite(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

/// Grids and their types in `path`, for the panel's grid lists.
pub fn grid_names(path: &Path) -> Result<BTreeMap<String, String>, String> {
    let file =
        std::fs::File::open(path).map_err(|e| format!("Can't open {}: {e}", path.display()))?;
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let reader = vdb_rs::VdbReader::new(std::io::BufReader::new(file)).map_err(vdb_error)?;
        Ok(reader
            .grid_descriptors
            .iter()
            .map(|(k, d)| (k.clone(), d.grid_type.clone()))
            .collect())
    }))
    .unwrap_or_else(|_| Err("The file is damaged or uses a VDB feature Operandi can't read".into()))
}
