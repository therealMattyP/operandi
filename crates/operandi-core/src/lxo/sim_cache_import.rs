//! LXO import: a dynamics simulation that Modo cached with the scene,
//! played back as keys.
//!
//! When a scene is saved after a simulation, Modo keeps the result in
//! `BAKE` chunks: per simulated item and channel, the samples from one
//! frame after the simulation's start to its end. Each chunk is the item's
//! reference id, the sample count, the first sample's time in seconds, the
//! samples per second, the channel name, the value type and the samples.
//! For a rigid body the channels are `wposMatrix` (its world position) and
//! `wrotMatrix` (its world rotation), one 4×4 matrix per sample stored row
//! by row with the position in the last row (read straight into a glam
//! matrix, that is the same matrix column by column).
//!
//! Bodies that Operandi has an item for get position and rotation keys:
//! one at the frame before the first sample with the item's setup place,
//! then the samples, thinned as Bake to Keys thins a simulation of our own
//! (`physics_bake.rs`). Items that already carry transform keys (Modo's
//! kinematic bodies follow their keys) keep them.
//!
//! A soft body's points come as a `BAKE` of channel `mesh`, type
//! `tgroup`, with no samples of its own, followed by three chunks per
//! sample: `3GRP` (one group, the sample's number with the top bit set,
//! 0), `3SRF` (the point count, then 0, 1, 0, 0) and `VRTS` (the points in
//! the item's own space, three 32-bit floats each, in the mesh's point
//! order). They become the item's embedded point cache with a Point Cache
//! Playback row (meshop_point_cache.rs). Other cached channels, the
//! scene's time and the solver's state, are reported, not imported.
use super::Report;
use super::phase1::RawItem;
use super::wire::Reader;
use super::{Control, Result};
use crate::Scene;
use crate::meshop_point_cache::PointFrames;
use std::collections::BTreeMap;

/// The two rigid-body channels Modo caches, position and rotation.
const POSITION: &str = "wposMatrix";
const ROTATION: &str = "wrotMatrix";
/// Bytes in one cached 4×4 matrix of 32-bit floats.
const MATRIX_BYTES: usize = 64;

/// One cached channel of one item.
#[derive(Clone, Debug)]
pub(super) struct Bake {
    /// The first sample's time, seconds.
    pub(super) start: f64,
    /// Samples per second.
    pub(super) rate: f64,
    /// The matrices, 16 values each in file order.
    pub(super) matrices: Vec<[f64; 16]>,
}

/// One item's cached points.
#[derive(Clone, Debug, Default)]
pub(super) struct PointBake {
    pub(super) start: f64,
    pub(super) rate: f64,
    /// Samples the `BAKE` announced.
    pub(super) count: usize,
    /// Each sample's points, as read.
    pub(super) frames: Vec<Vec<glam::DVec3>>,
    /// A layout this reader doesn't know (more than one group).
    pub(super) unknown: bool,
}

/// The cached channels read from the file.
#[derive(Clone, Debug, Default)]
pub(super) struct SimCache {
    /// Matrix channels, by item reference id and channel name.
    pub(super) matrices: BTreeMap<(u32, String), Bake>,
    /// Point caches, by item reference id.
    pub(super) points: BTreeMap<u32, PointBake>,
    /// The item whose point chunks come next, after its `mesh` BAKE.
    current: Option<u32>,
    /// Cached channels that aren't rigid-body matrices, by channel name.
    pub(super) other: BTreeMap<String, usize>,
}

/// Reads one `BAKE` chunk into `cache`.
pub(super) fn read(r: &mut Reader<'_>, cache: &mut SimCache, c: &mut Control<'_>) -> Result<()> {
    let item = r.u32()?;
    let count = r.u32()? as usize;
    let start = r.f32()?;
    let rate = r.f32()?;
    let channel = r.string(c)?;
    let kind = r.string(c)?;
    cache.current = None;
    if channel == "mesh" && kind == "tgroup" {
        if rate.is_nan() || rate <= 0.0 {
            return Err(r.error("truncated_payload", "BAKE rate must be positive"));
        }
        cache.points.insert(
            item,
            PointBake {
                start,
                rate,
                count,
                ..PointBake::default()
            },
        );
        cache.current = Some(item);
        return Ok(());
    }
    let matrix = kind == "matrix4" && (channel == POSITION || channel == ROTATION);
    if !matrix {
        *cache.other.entry(channel).or_default() += 1;
        return Ok(());
    }
    if count > (r.data.len() - r.pos) / MATRIX_BYTES || rate.is_nan() || rate <= 0.0 {
        return Err(r.error("truncated_payload", "BAKE samples exceed the chunk"));
    }
    c.charge(count * size_of::<[f64; 16]>())?;
    let mut matrices = Vec::with_capacity(count);
    for _ in 0..count {
        let mut m = [0.0; 16];
        for v in &mut m {
            *v = r.f32()?;
        }
        matrices.push(m);
    }
    cache.matrices.insert(
        (item, channel),
        Bake {
            start,
            rate,
            matrices,
        },
    );
    Ok(())
}

impl SimCache {
    /// Whether point chunks (`3GRP`, `3SRF`, `VRTS`) belong to a cache now.
    pub(super) fn reading_points(&self) -> bool {
        self.current.is_some()
    }
}

/// Reads one of a point cache's chunks (`id`: `3GRP`, `3SRF` or `VRTS`).
pub(super) fn read_points(
    r: &mut Reader<'_>,
    id: &[u8; 4],
    cache: &mut SimCache,
    c: &mut Control<'_>,
) -> Result<()> {
    let Some(bake) = cache.current.and_then(|i| cache.points.get_mut(&i)) else {
        return Ok(());
    };
    match id {
        b"3GRP" => {
            if r.u32()? != 1 {
                bake.unknown = true;
            }
        }
        b"VRTS" => {
            let n = (r.data.len() - r.pos) / 12;
            if bake.frames.len() >= bake.count {
                bake.unknown = true;
                return Ok(());
            }
            c.charge(n * size_of::<glam::DVec3>())?;
            let mut points = Vec::with_capacity(n);
            for _ in 0..n {
                points.push(glam::DVec3::new(r.f32()?, r.f32()?, r.f32()?));
            }
            bake.frames.push(points);
        }
        _ => {}
    }
    Ok(())
}

/// One body's world placement per frame: the setup place at the frame
/// before the first sample, then each sample. `None` when the two
/// channels don't line up.
fn track(
    scene: &Scene,
    id: u64,
    position: &Bake,
    rotation: &Bake,
) -> Option<Vec<(i64, glam::DMat4)>> {
    use glam::{DMat4, DQuat};
    let same = position.matrices.len() == rotation.matrices.len()
        && position.start == rotation.start
        && position.rate == rotation.rate;
    if !same || position.matrices.is_empty() {
        return None;
    }
    let fps = scene.time.rate.as_f64();
    let frame = |k: usize| ((position.start + k as f64 / position.rate) * fps).round() as i64;
    let first = frame(0);
    let mut track = vec![(first - 1, scene.world_matrix(id).ok()?)];
    for (k, (p, r)) in position.matrices.iter().zip(&rotation.matrices).enumerate() {
        let at = DMat4::from_cols_array(p).w_axis.truncate();
        let turn = DQuat::from_mat4(&DMat4::from_cols_array(r)).normalize();
        let f = frame(k);
        if f > track.last()?.0 {
            track.push((f, DMat4::from_rotation_translation(turn, at)));
        }
    }
    Some(track)
}

/// Whether item `id` already has keys on a position or rotation channel.
fn keyed(scene: &Scene, id: u64) -> bool {
    scene
        .animation
        .channels
        .keys()
        .any(|k| k.item == id && matches!(k.transform_part(), Some(("pos" | "rot", _))))
}

impl SimCache {
    /// Whether the file holds a cached result this import plays back.
    pub(super) fn plays_back(&self) -> bool {
        (cfg!(feature = "physics") && !self.matrices.is_empty()) || !self.points.is_empty()
    }
}

/// One item's cached points as a point cache: the mesh as it is at the
/// sample before the first (as the rigid bodies' setup key), then the
/// samples. `None` when the samples don't fit the mesh.
fn point_frames(scene: &Scene, id: u64, bake: &PointBake) -> Option<PointFrames> {
    let mesh = &scene.item(id)?.mesh;
    let n = mesh.vertices.len();
    if bake.unknown || bake.frames.len() != bake.count || bake.frames.is_empty() {
        return None;
    }
    if bake.frames.iter().any(|f| f.len() != n) {
        return None;
    }
    let first = bake.start - 1.0 / bake.rate;
    let times = (0..=bake.count)
        .map(|k| first + k as f64 / bake.rate)
        .collect();
    let mut points = Vec::with_capacity(n * (bake.count + 1));
    points.extend_from_slice(&mesh.vertices);
    bake.frames.iter().for_each(|f| points.extend_from_slice(f));
    PointFrames::new(times, n, points).ok()
}

/// Gives each item with cached points its point cache and playback row.
fn apply_points(scene: &mut Scene, cache: &SimCache, report: &mut Report) {
    let (mut made, mut skipped) = (0usize, 0usize);
    for (item, bake) in &cache.points {
        let id = u64::from(*item) + 1;
        let played = point_frames(scene, id, bake)
            .is_some_and(|frames| crate::meshop_point_cache::embed(scene, id, frames).is_ok());
        if played {
            made += 1;
        } else {
            skipped += 1;
        }
    }
    if made > 0 {
        report.notes.push(format!(
            "Modo simulation cache: {made} soft bodies' points imported as point caches"
        ));
    }
    if skipped > 0 {
        report.omit(format!(
            "cached soft-body points ({skipped}) that don't fit their mesh"
        ));
    }
}

/// Writes the cached rigid bodies of `cache` as keys and its soft bodies'
/// points as point caches.
pub(super) fn apply(
    scene: &mut Scene,
    items: &BTreeMap<u32, RawItem>,
    cache: &SimCache,
    report: &mut Report,
) {
    apply_points(scene, cache, report);
    if cfg!(not(feature = "physics")) {
        if !cache.matrices.is_empty() {
            report.omit("Modo simulation cache (this build has no physics)");
        }
        return;
    }
    let mut bodies = 0usize;
    let mut kept_keys = 0usize;
    let mut skipped = 0usize;
    let mut frames: Option<(i64, i64)> = None;
    for ((item, channel), position) in &cache.matrices {
        if channel != POSITION {
            continue;
        }
        let id = u64::from(*item) + 1;
        let is_item = items
            .get(item)
            .is_some_and(|i| super::phase1::scene_kind(&i.kind));
        let rotation = cache.matrices.get(&(*item, ROTATION.to_owned()));
        if !is_item || scene.item(id).is_none() {
            // Constraints and other Modo items Operandi keeps as records.
            continue;
        }
        if keyed(scene, id) {
            kept_keys += 1;
            continue;
        }
        let Some(track) = rotation.and_then(|r| track(scene, id, position, r)) else {
            skipped += 1;
            continue;
        };
        if !write(scene, id, &track) {
            skipped += 1;
            continue;
        }
        let (a, b) = (track[0].0, track[track.len() - 1].0);
        frames = Some(frames.map_or((a, b), |(x, y)| (x.min(a), y.max(b))));
        bodies += 1;
    }
    if let Some((a, b)) = frames {
        report.notes.push(format!(
            "Modo simulation cache: {bodies} bodies imported as position and rotation keys, frames {a} to {b}"
        ));
    }
    if kept_keys > 0 {
        report.notes.push(format!(
            "Modo simulation cache: {kept_keys} keyed bodies kept their own keys"
        ));
    }
    if skipped > 0 {
        report.omit(format!(
            "cached simulated bodies ({skipped}) that couldn't be read"
        ));
    }
    for (channel, n) in &cache.other {
        report.omissions.insert(
            format!("Modo simulation cache of {channel} not imported"),
            *n,
        );
    }
}

/// Writes `track` as item `id`'s keys; false when it can't.
#[cfg(feature = "physics")]
fn write(scene: &mut Scene, id: u64, track: &[(i64, glam::DMat4)]) -> bool {
    crate::physics_bake::bake_track(scene, id, track).is_ok()
}

/// Without the physics crate there is no Bake to Keys to write with
/// (`apply` reports the cache as not imported).
#[cfg(not(feature = "physics"))]
fn write(_scene: &mut Scene, _id: u64, _track: &[(i64, glam::DMat4)]) -> bool {
    false
}
