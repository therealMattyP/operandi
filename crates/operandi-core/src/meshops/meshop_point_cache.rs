//! A point cache kept in the scene file: a mesh's points at a run of
//! times, played back by a Point Cache Playback row in its Mesh Stack
//! (scene feature `embedded_point_cache`).
//!
//! It is the MDD Cache (meshop_mdd.rs) without the file: importers fill
//! it with point animation that arrives inside another file, such as a
//! Modo scene's simulated soft body (lxo/sim_cache_import.rs). The frames
//! live on the item (`ItemCommon::point_cache`), packed like a big mesh's
//! points (mesh_pack.rs), so they go wherever the item goes: save and
//! open, undo, copy and paste, presets. The row names them by a digest of
//! their contents and finds them through a table of the caches that are
//! loaded, which holds them only while an item does.
//!
//! Playback is the MDD Cache's: points in the item's own space, linear
//! between samples, the first and last sample held outside them, and a
//! refusal when the mesh below no longer has the rest points the cache
//! was made for.
use crate::mesh_stack::{MeshOp, OpKind};
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, Typed, TypedOp};
use crate::{Mesh, Result, Scene, Shared};
use glam::DVec3;
use operandi_files::digest::sha256_hex;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};

/// The row's type id.
pub const TYPE_ID: &str = "deform.pointCache.item";

/// The most points (all frames together) one cache may hold: 384 MiB of
/// coordinates, past MDD's own 256 MiB file limit.
pub const MAX_SAMPLES: usize = 16 * 1024 * 1024;

/// Points per sample time.
#[derive(Debug)]
pub struct PointFrames {
    /// Sample times in seconds, rising.
    times: Vec<f64>,
    /// Points in each sample.
    points: usize,
    /// `points` points per sample, sample after sample.
    frames: Vec<DVec3>,
    digest: String,
}

impl PointFrames {
    /// Frames of `points` points each at `times` (seconds, rising);
    /// refuses a cache whose sizes don't agree or that is too big.
    pub fn new(times: Vec<f64>, points: usize, frames: Vec<DVec3>) -> Result<Self> {
        if times.is_empty() || points == 0 {
            return Err("A point cache needs at least one sample of one point".into());
        }
        if !times.iter().all(|t| t.is_finite()) || times.windows(2).any(|w| w[1] <= w[0]) {
            return Err("A point cache's sample times must be finite and rising".into());
        }
        let expected = times
            .len()
            .checked_mul(points)
            .ok_or("Point cache too big")?;
        if expected != frames.len() {
            return Err(format!(
                "A point cache of {} samples of {points} points holds {} points",
                times.len(),
                frames.len()
            ));
        }
        if expected > MAX_SAMPLES {
            return Err(format!("A point cache holds at most {MAX_SAMPLES} points"));
        }
        if !frames.iter().all(|p| p.is_finite()) {
            return Err("A point cache's points must be finite".into());
        }
        let digest = digest(&times, points, &frames);
        Ok(Self {
            times,
            points,
            frames,
            digest,
        })
    }

    pub fn point_count(&self) -> usize {
        self.points
    }

    pub fn sample_count(&self) -> usize {
        self.times.len()
    }

    pub fn times(&self) -> &[f64] {
        &self.times
    }

    /// What names the cache: a digest of its times and points.
    pub fn digest(&self) -> &str {
        &self.digest
    }

    fn frame(&self, k: usize) -> &[DVec3] {
        &self.frames[k * self.points..(k + 1) * self.points]
    }

    /// The points at `seconds`: linear between samples, the end samples
    /// held outside them (as MddClip::sample).
    pub fn sample(&self, seconds: f64) -> Result<Vec<DVec3>> {
        if !seconds.is_finite() {
            return Err("Point cache playback time must be finite".into());
        }
        let after = self.times.partition_point(|t| *t < seconds);
        if after == 0 || after == self.times.len() || self.times[after] == seconds {
            return Ok(self.frame(after.min(self.times.len() - 1)).to_vec());
        }
        let (t0, t1) = (self.times[after - 1], self.times[after]);
        let f = (seconds - t0) / (t1 - t0);
        let (a, b) = (self.frame(after - 1), self.frame(after));
        Ok(a.iter().zip(b).map(|(a, b)| a.lerp(*b, f)).collect())
    }
}

fn digest(times: &[f64], points: usize, frames: &[DVec3]) -> String {
    let mut bytes = Vec::with_capacity(8 + 8 * times.len() + 24 * frames.len());
    bytes.extend_from_slice(&(points as u64).to_le_bytes());
    for t in times {
        bytes.extend_from_slice(&t.to_le_bytes());
    }
    for p in frames {
        for v in p.to_array() {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
    }
    sha256_hex(&bytes)
}

/// The caches some item holds, by digest. Weak: a cache goes when the
/// last item holding it does.
static LOADED: Mutex<Option<HashMap<String, Weak<PointFrames>>>> = Mutex::new(None);

/// Makes `frames` findable by its digest; returns the copy already known
/// when there is one, so the same frames are held once.
fn register(frames: Arc<PointFrames>) -> Arc<PointFrames> {
    let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    let table = loaded.get_or_insert_with(HashMap::new);
    if let Some(known) = table.get(frames.digest()).and_then(Weak::upgrade) {
        return known;
    }
    table.retain(|_, w| w.strong_count() > 0);
    table.insert(frames.digest().to_owned(), Arc::downgrade(&frames));
    frames
}

fn find(digest: &str) -> Option<Arc<PointFrames>> {
    let loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    loaded.as_ref()?.get(digest)?.upgrade()
}

/// The point cache an item carries (`ItemCommon::point_cache`).
#[derive(Clone, Debug)]
pub struct EmbeddedPointCache(Arc<PointFrames>);

impl EmbeddedPointCache {
    pub fn new(frames: PointFrames) -> Self {
        Self(register(Arc::new(frames)))
    }

    pub fn frames(&self) -> &PointFrames {
        &self.0
    }
}

impl PartialEq for EmbeddedPointCache {
    fn eq(&self, other: &Self) -> bool {
        self.0.digest == other.0.digest
    }
}

/// How a cache is written: its times, its point count and its points,
/// packed (mesh_pack.rs).
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Stored {
    times: Vec<f64>,
    points: usize,
    #[serde(with = "crate::mesh_pack::points")]
    frames: Vec<DVec3>,
}

impl Serialize for EmbeddedPointCache {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        // The packed writer borrows nothing it can't copy; a cache is
        // written once per save.
        Stored {
            times: self.0.times.clone(),
            points: self.0.points,
            frames: self.0.frames.clone(),
        }
        .serialize(s)
    }
}

impl<'de> Deserialize<'de> for EmbeddedPointCache {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let s = Stored::deserialize(d)?;
        let frames =
            PointFrames::new(s.times, s.points, s.frames).map_err(serde::de::Error::custom)?;
        Ok(Self::new(frames))
    }
}

/// Whether an item in `scene` carries a point cache
/// (`scene-features/embedded_point_cache.feature`).
pub(crate) fn has_point_caches(scene: &Scene) -> bool {
    scene.items.iter().any(|i| i.common.point_cache.is_some())
}

/// A Point Cache Playback row's settings.
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Playback {
    /// The digest of the cache it plays.
    cache: String,
    /// The rest mesh it was made for (meshop_mdd.rs `rest_signature`).
    rest: String,
    offset_seconds: f64,
}

impl TypedOp for Playback {
    const VERSION: u32 = 1;

    fn validate(&self) -> Result<()> {
        if !self.offset_seconds.is_finite() {
            return Err("Point cache time offset must be finite".into());
        }
        Ok(())
    }

    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        self.run_on_shared(ctx, None)
    }

    fn run_on_shared(&self, ctx: &OpContext, shared: Option<&Shared<Mesh>>) -> Result<Mesh> {
        let frames = find(&self.cache).ok_or(
            "This row's point cache isn't in the scene. Import the file it came from again",
        )?;
        let same_rest = match shared {
            Some(mesh) => self.rest == crate::meshop_mdd::cached_rest(mesh).0,
            None => self.rest == crate::meshop_mdd::rest_signature(ctx.input),
        };
        if !same_rest {
            return Err(
                "The mesh below changed since the point cache was made. Play it on the original mesh"
                    .into(),
            );
        }
        if frames.point_count() != ctx.input.vertices.len() {
            return Err("The point cache's point count differs from the mesh's".into());
        }
        let vertices = frames.sample(ctx.time.seconds() - self.offset_seconds)?;
        Ok(Mesh {
            vertices,
            attributes: ctx.input.attributes.clone(),
            faces: ctx.input.faces.clone(),
            uv_maps: ctx.input.uv_maps.clone(),
        })
    }
}

pub(crate) fn entry() -> Arc<dyn OpDef> {
    let mut op = Typed::<Playback>::new(
        TYPE_ID,
        "Point Cache Playback",
        super::meshop_deformer_common::FOLDER,
        false,
        vec![
            Field::new("cache", "Point Cache", FieldKind::Hidden),
            Field::new("rest", "Rest Signature", FieldKind::Hidden),
            Field::new("offsetSeconds", "Time Offset (seconds)", FieldKind::Number),
        ],
    );
    op.time = true;
    Arc::new(op)
}

/// Gives mesh item `item` the point cache `frames` and a Point Cache
/// Playback row at the end of its Mesh Stack, in one go and without an
/// undo step of its own (importers build whole scenes). The frames must
/// have one point per mesh point.
pub fn embed(scene: &mut Scene, item: u64, frames: PointFrames) -> Result<u64> {
    let target = scene.item(item).ok_or("No item to give a point cache")?;
    if !target.is_mesh() || target.mesh.is_packed() || target.mesh.vertices.is_empty() {
        return Err(format!(
            "{} must be an editable mesh with points",
            target.name
        ));
    }
    if target.mesh.vertices.len() != frames.point_count() {
        return Err(format!(
            "The point cache has {} points but {} has {}",
            frames.point_count(),
            target.name,
            target.mesh.vertices.len()
        ));
    }
    let playback = Playback {
        cache: frames.digest().to_owned(),
        rest: crate::meshop_mdd::rest_signature(&target.mesh),
        offset_seconds: 0.0,
    };
    let values = serde_json::to_value(playback).map_err(|e| e.to_string())?;
    let item = scene.item_mut(item).expect("checked above");
    let stack = item.mesh_stack.get_or_insert_with(Default::default);
    let op = stack.next_id;
    stack.next_id = op.checked_add(1).ok_or("Mesh Stack row limit reached")?;
    stack.ops.push(MeshOp {
        name: None,
        id: op,
        enabled: true,
        kind: OpKind::Op {
            type_id: TYPE_ID.into(),
            values,
        },
        selection: Vec::new(),
        falloffs: Vec::new(),
        stash: None,
        unplugged: false,
    });
    item.common.point_cache = Some(EmbeddedPointCache::new(frames));
    Ok(op)
}
