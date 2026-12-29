//! Particle Surface frame cache (physics stage 11): the finished surface
//! of every frame built, so playback and scrubbing over frames already
//! built only fetch a mesh.
//!
//! - An entry is keyed by a hash of everything its mesh is built from:
//!   the particles (positions and sizes), the settings that shape it, the
//!   surface's world matrix and its material. A new simulation, an edit or
//!   a moved item gives new keys; stale entries age out.
//! - It keeps the finished mesh slot (in the surface item's space), so the
//!   same frame shown again is the same slot with the same content stamp
//!   and the viewport reuses what it uploaded.
//! - [`CACHE_BYTES`] bounds it; the entry used longest ago goes first.
//! - Workers fill it ahead of time ([`SurfaceJob`], built by
//!   `Editor::particle_surface_jobs`), so a frame can be ready before it
//!   is shown.
//!
//! Per-point extras are the mesh's own point attributes (`Mesh::attributes`)
//! and the key hashes their inputs too: the particles' values as weight
//! maps (`physics_surface_values.rs`).
//!
//! In memory only, nothing is saved. The budget is Operandi's own and
//! provisional (PHYS-Q22).
use std::hash::Hasher;
use std::sync::Mutex;

use glam::{DMat4, DVec3};

use crate::MeshSlot;
use crate::Result;
use crate::fxhash::{FxHashMap, FxHasher};
use crate::physics::physics_surface::ParticleSurface;
use crate::physics::physics_surface_mesh::mesh_particles;

/// Bytes the cache may hold before it drops the entries used longest ago.
pub const CACHE_BYTES: usize = 1 << 30;
/// Bytes one point and one quad take in a finished surface (position;
/// four corners plus the face's own data), for the budget.
const POINT_BYTES: usize = 24;
const FACE_BYTES: usize = 96;
/// Bytes one point's value takes in a weight map (`physics_surface_values.rs`).
const WEIGHT_BYTES: usize = 40;

struct Entry {
    slot: MeshSlot,
    bytes: usize,
    used: u64,
}

#[derive(Default)]
struct Cache {
    entries: FxHashMap<u64, Entry>,
    bytes: usize,
    clock: u64,
}

impl Cache {
    fn get(&mut self, key: u64) -> Option<MeshSlot> {
        self.clock += 1;
        let entry = self.entries.get_mut(&key)?;
        entry.used = self.clock;
        Some(entry.slot.clone())
    }

    /// Keeps `slot` for `key` within `budget` bytes, dropping the entries
    /// used longest ago; the slot already kept when two workers built the
    /// same surface (so a frame keeps one content stamp).
    fn put(&mut self, key: u64, slot: MeshSlot, budget: usize) -> MeshSlot {
        if let Some(kept) = self.get(key) {
            return kept;
        }
        let bytes = slot_bytes(&slot);
        self.clock += 1;
        while self.bytes + bytes > budget && !self.entries.is_empty() {
            let oldest = self
                .entries
                .iter()
                .min_by_key(|(_, e)| e.used)
                .map(|(k, _)| *k)
                .expect("not empty");
            if let Some(gone) = self.entries.remove(&oldest) {
                self.bytes -= gone.bytes;
            }
        }
        self.bytes += bytes;
        self.entries.insert(
            key,
            Entry {
                slot: slot.clone(),
                bytes,
                used: self.clock,
            },
        );
        slot
    }
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

fn with_cache<T>(f: impl FnOnce(&mut Cache) -> T) -> Option<T> {
    let mut guard = CACHE.lock().ok()?;
    Some(f(guard.get_or_insert_with(Cache::default)))
}

fn slot_bytes(slot: &MeshSlot) -> usize {
    let m = slot.read();
    let m = m.as_read();
    let weights: usize = m.attributes().point_weights.values().map(|w| w.len()).sum();
    m.point_count() * POINT_BYTES + m.polygon_count() * FACE_BYTES + weights * WEIGHT_BYTES
}

/// The cached surface for `key`, if one was built.
pub(crate) fn cached(key: u64) -> Option<MeshSlot> {
    with_cache(|c| c.get(key)).flatten()
}

/// Whether `key` has a finished surface, without counting it as used.
pub fn is_cached(key: u64) -> bool {
    with_cache(|c| c.entries.contains_key(&key)).unwrap_or(false)
}

/// Keeps `slot` for `key`; the slot to show (the one kept first when two
/// workers built it).
pub(crate) fn store(key: u64, slot: MeshSlot) -> MeshSlot {
    with_cache(|c| c.put(key, slot.clone(), CACHE_BYTES)).unwrap_or(slot)
}

/// Drops every cached surface (tests; Clear Cache).
pub fn clear_surface_cache() {
    with_cache(|c| *c = Cache::default());
}

/// Frames held and the bytes they take.
pub fn surface_cache_size() -> (usize, usize) {
    with_cache(|c| (c.entries.len(), c.bytes)).unwrap_or((0, 0))
}

/// A hash of everything one surface is built from.
pub(crate) fn surface_key(
    points: &[DVec3],
    sizes: &[f64],
    s: &ParticleSurface,
    world: DMat4,
) -> u64 {
    let mut h = FxHasher::default();
    h.write_usize(points.len());
    for q in points {
        for c in q.to_array() {
            h.write_u64(c.to_bits());
        }
    }
    h.write_usize(sizes.len());
    for v in sizes {
        h.write_u64(v.to_bits());
    }
    let p = s.params();
    for v in [p.radius, p.voxel_size, p.reach, p.point_smoothing] {
        h.write_u64(v.to_bits());
    }
    h.write_u32(p.smoothing);
    h.write_u64(p.stretch.map_or(0, f64::to_bits));
    for v in world.to_cols_array() {
        h.write_u64(v.to_bits());
    }
    h.write(s.material.as_bytes());
    h.finish()
}

/// One frame's surface to build, cut loose from the scene so a worker can
/// build it ([`SurfaceJob::run`]).
#[derive(Clone, Debug)]
pub struct SurfaceJob {
    pub key: u64,
    pub(crate) points: Vec<DVec3>,
    pub(crate) sizes: Vec<f64>,
    /// The particles' simulation values, each a weight map on the surface
    /// (`physics_surface_values.rs`).
    pub(crate) values: Vec<(String, Vec<f32>)>,
    pub(crate) settings: ParticleSurface,
    pub(crate) world: DMat4,
}

/// What a surface is built from: its source's particles in world space,
/// their sizes (empty when they don't scale) and their values.
#[derive(Clone, Debug, Default)]
pub(crate) struct SurfaceSource {
    pub(crate) points: Vec<DVec3>,
    pub(crate) sizes: Vec<f64>,
    pub(crate) values: Vec<(String, Vec<f32>)>,
}

impl SurfaceSource {
    /// Only the points `only` keeps, by their value of its name.
    pub(crate) fn only_where(self, only: &crate::point_filter::PointFilter) -> Self {
        let n = self.points.len();
        let values = (self.values.iter())
            .find(|(name, _)| *name == only.value)
            .map(|(_, v)| v.as_slice());
        let keep = only.keep_mask(n, values);
        Self {
            points: kept_of(self.points, &keep),
            sizes: kept_of(self.sizes, &keep),
            values: (self.values.into_iter())
                .map(|(name, v)| (name, kept_of(v, &keep)))
                .collect(),
        }
    }
}

/// The entries of `list` that `keep` holds true for; `list` as it is when
/// it isn't one per point.
fn kept_of<T>(list: Vec<T>, keep: &[bool]) -> Vec<T> {
    if list.len() != keep.len() {
        return list;
    }
    (list.into_iter().zip(keep))
        .filter(|(_, k)| **k)
        .map(|(x, _)| x)
        .collect()
}

impl SurfaceJob {
    pub(crate) fn new(source: SurfaceSource, settings: &ParticleSurface, world: DMat4) -> Self {
        let SurfaceSource {
            points,
            sizes,
            values,
        } = source;
        let key = surface_key(&points, &sizes, settings, world);
        Self {
            key: crate::physics::physics_surface_values::with_values_key(key, &values),
            points,
            sizes,
            values,
            settings: settings.clone(),
            world,
        }
    }

    /// The finished surface: from the cache, or built and stored.
    pub fn run(&self) -> Result<MeshSlot> {
        if let Some(slot) = cached(self.key) {
            return Ok(slot);
        }
        let m = mesh_particles(&self.points, &self.sizes, &self.settings.params())?;
        let mut mesh =
            crate::physics::physics_surface::surface_to_mesh(&m, self.world, &self.settings)?;
        mesh.attributes.point_weights = crate::physics::physics_surface_values::value_weights(
            &self.points,
            &self.values,
            crate::physics::physics_surface_near::reach(&self.settings, &self.sizes),
            &m.points,
        );
        Ok(store(self.key, mesh.into()))
    }
}

/// Builds Particle Surface frames ahead on a worker thread: a copy of
/// the scene and a handle on the solvers' caches, so the window goes on
/// while it runs (`Editor::surface_prebuild`).
pub struct SurfacePrebuild {
    scene: crate::Scene,
    physics: crate::physics_runtime::PhysicsRuntime,
}

/// How a [`SurfacePrebuild::run`] ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrebuildEnd {
    /// It built this many frames and stopped at its limit: run again.
    Built(usize),
    /// Every frame asked for is cached (or has no particles).
    Done,
    /// A solver worker holds the caches, or it was cancelled: try later.
    Busy,
    /// The cache is as full as a prebuild may make it.
    Full,
    /// A frame failed to build (Voxel Size too fine and the like).
    Failed,
}

/// The share of [`CACHE_BYTES`] building ahead may fill, so frames shown
/// are not pushed out by frames built for later.
const PREBUILD_SHARE: f64 = 0.75;

impl SurfacePrebuild {
    /// The surfaces of `frame` not cached yet, with particles to wrap.
    /// `None` while the solvers are busy.
    pub fn jobs(&self, frame: i64) -> Option<Vec<SurfaceJob>> {
        let ids: Vec<u64> = self
            .scene
            .particle_surfaces()
            .filter(|i| self.scene.shows(i) && !self.scene.is_display_hidden(i.id))
            .map(|i| i.id)
            .collect();
        let shown = self.physics.points_at_frame(&self.scene, frame)?;
        Some(
            ids.into_iter()
                .filter_map(|id| self.scene.particle_surface_job(id, &shown)?.ok())
                .filter(|job| !job.points.is_empty() && !is_cached(job.key))
                .collect(),
        )
    }

    /// Builds the surfaces of `frames` in order, up to `limit` frames,
    /// skipping cached ones.
    pub fn run(
        &self,
        frames: impl IntoIterator<Item = i64>,
        limit: usize,
        cancel: &std::sync::atomic::AtomicBool,
    ) -> PrebuildEnd {
        let budget = (CACHE_BYTES as f64 * PREBUILD_SHARE) as usize;
        let mut built = 0;
        for frame in frames {
            if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                return PrebuildEnd::Busy;
            }
            let Some(jobs) = self.jobs(frame) else {
                return PrebuildEnd::Busy;
            };
            if jobs.is_empty() {
                continue;
            }
            if surface_cache_size().1 >= budget {
                return PrebuildEnd::Full;
            }
            if jobs.iter().any(|j| j.run().is_err()) {
                return PrebuildEnd::Failed;
            }
            built += 1;
            if built >= limit {
                return PrebuildEnd::Built(built);
            }
        }
        PrebuildEnd::Done
    }
}

impl crate::Editor {
    /// A prebuild for the Particle Surfaces shown in the viewport; `None`
    /// when there are none. Uses the items' places now, so a surface or
    /// source that moves over time gets keys that miss and is built again
    /// when shown.
    pub fn surface_prebuild(&self) -> Option<SurfacePrebuild> {
        self.scene
            .particle_surfaces()
            .any(|i| self.scene.shows(i) && !self.scene.is_display_hidden(i.id))
            .then(|| SurfacePrebuild {
                scene: self.scene.clone(),
                physics: self.physics.clone(),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(points: usize) -> MeshSlot {
        crate::Mesh {
            vertices: vec![DVec3::ZERO; points],
            ..Default::default()
        }
        .into()
    }

    #[test]
    fn the_entry_used_longest_ago_goes_first() {
        let mut c = Cache::default();
        let budget = 3 * 10 * POINT_BYTES;
        for key in 0..3 {
            c.put(key, slot(10), budget);
        }
        assert!(c.get(0).is_some(), "0 used again: 1 is now the oldest");
        c.put(3, slot(10), budget);
        assert!(c.get(1).is_none());
        for key in [0, 2, 3] {
            assert!(c.get(key).is_some(), "{key}");
        }
        assert_eq!(c.bytes, budget);
    }

    #[test]
    fn a_surface_built_twice_keeps_the_first_slot() {
        let mut c = Cache::default();
        let first = c.put(7, slot(4), CACHE_BYTES);
        let second = c.put(7, slot(4), CACHE_BYTES);
        assert_eq!(first.stamp(), second.stamp());
        assert_eq!(c.entries.len(), 1);
    }
}
