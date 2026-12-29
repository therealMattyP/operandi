//! What a scene's shown simulation was last built from
//! (`Scene::physics_shown`).
//!
//! `Editor::physics_show_current` runs after every frame a Simulate
//! steps, every time change and every edit. Building the poses, points,
//! cloth and smoke of the current frame again each time cost a pass over
//! every particle (and a new point mesh for whoever reads it) although
//! the frame on screen hadn't changed. With this it builds them only
//! when what they are made from did.
use std::sync::Arc;

use glam::DMat4;

use crate::Scene;
use crate::physics_cloth::ClothPoints;
use crate::physics_items::PhysicsPoses;
use crate::physics_particles::ParticlePoints;
use crate::physics_runtime::FrameStatus;
use crate::physics_smoke::SmokeFiles;

/// The simulated shape of each body with Reshape Each Frame on at the
/// current time, as its item's mesh in the item's own space
/// (`Scene::body_shapes`, physics stage 6). Shared by scene copies, never
/// saved, and equal to any other, like `ClothPoints`.
#[derive(Clone, Default)]
pub struct BodyShapes(Arc<std::collections::BTreeMap<u64, Arc<crate::Mesh>>>);

impl BodyShapes {
    pub fn new(shapes: std::collections::BTreeMap<u64, Arc<crate::Mesh>>) -> Self {
        Self(Arc::new(shapes))
    }
    /// Cache identity, as `PhysicsPoses::same_snapshot`.
    pub(crate) fn same_snapshot(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || (self.is_empty() && other.is_empty())
    }
    pub fn get(&self, id: u64) -> Option<&Arc<crate::Mesh>> {
        self.0.get(&id)
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl PartialEq for BodyShapes {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for BodyShapes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "BodyShapes({} bodies)", self.0.len())
    }
}

/// One Water force's wake at the current time (`Scene::water_wakes`): the
/// height of the waves its floating bodies made, per cell of a square
/// grid, cell centres from `origin` (world XZ of the first cell's
/// corner). The Ocean op adds it to its sea (physics_ocean.rs).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WakeGrid {
    pub origin: [f64; 2],
    pub cell: f64,
    pub side: usize,
    pub heights: Vec<f32>,
}

impl WakeGrid {
    /// The wake at world `(x, z)`, between cell centres; 0 outside.
    pub fn height(&self, x: f64, z: f64) -> f64 {
        let n = self.side;
        if n < 2 || self.cell <= 0.0 || self.heights.len() < n * n {
            return 0.0;
        }
        let fx = (x - self.origin[0]) / self.cell - 0.5;
        let fz = (z - self.origin[1]) / self.cell - 0.5;
        let last = (n - 1) as f64;
        if !(fx >= 0.0 && fz >= 0.0 && fx < last && fz < last) {
            return 0.0;
        }
        let (i, k) = (fx as usize, fz as usize);
        let (tx, tz) = (fx - i as f64, fz - k as f64);
        let at = |i: usize, k: usize| f64::from(self.heights[k * n + i]);
        let a = at(i, k) + (at(i + 1, k) - at(i, k)) * tx;
        let b = at(i, k + 1) + (at(i + 1, k + 1) - at(i, k + 1)) * tx;
        a + (b - a) * tz
    }

    /// As numbers, for a Mesh Stack op's scene reads (its cache key).
    pub fn to_reads(&self, out: &mut Vec<f64>) {
        out.extend([self.origin[0], self.origin[1], self.cell, self.side as f64]);
        out.extend(self.heights.iter().map(|&h| f64::from(h)));
    }

    /// Back from [`WakeGrid::to_reads`]; `None` when `reads` is too short.
    pub fn from_reads(reads: &[f64]) -> Option<WakeGrid> {
        let [x, z, cell, side] = <[f64; 4]>::try_from(reads.get(..4)?).ok()?;
        let side = side as usize;
        let heights = reads.get(4..4 + side * side)?;
        Some(WakeGrid {
            origin: [x, z],
            cell,
            side,
            heights: heights.iter().map(|&h| h as f32).collect(),
        })
    }
}

/// Every Water force's wake at the current time, by force item. Shared by
/// scene copies, never saved, equal to any other (the Ocean op's reads
/// carry the heights).
#[derive(Clone, Default)]
pub struct WaterWakes(Arc<std::collections::BTreeMap<u64, Arc<WakeGrid>>>);

impl WaterWakes {
    pub fn new(wakes: std::collections::BTreeMap<u64, Arc<WakeGrid>>) -> Self {
        Self(Arc::new(wakes))
    }
    pub fn get(&self, force: u64) -> Option<&Arc<WakeGrid>> {
        self.0.get(&force)
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl PartialEq for WaterWakes {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for WaterWakes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "WaterWakes({} forces)", self.0.len())
    }
}

/// The scene with every reshaped body showing its simulated shape;
/// `None` when no body has one (`meshops/evaluate.rs`).
pub fn with_body_shapes(scene: &Scene) -> Option<Scene> {
    if scene.body_shapes.is_empty() {
        return None;
    }
    let mut out = scene.clone();
    for (id, mesh) in scene.body_shapes.0.iter() {
        if let Some(item) = out.items.iter_mut().find(|i| i.id == *id) {
            item.mesh = (**mesh).clone().into();
        }
    }
    Some(out)
}

/// Takes the shown simulation off `scene`: every item is where its own
/// settings, keys and rig put it.
#[cfg(feature = "physics")]
pub(crate) fn clear(scene: &mut Scene) {
    scene.physics_poses = Default::default();
    scene.physics_motion = Default::default();
    scene.particle_points = Default::default();
    scene.cloth_points = Default::default();
    scene.body_shapes = Default::default();
    scene.water_wakes = Default::default();
    scene.smoke_files = Default::default();
}

/// Everything the shown simulation is built from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShownKey {
    /// The runtime's runs as they are: a new number whenever a setup, a
    /// solver's items or a whole cache is replaced. Under one number a
    /// frame's result only changes together with its status.
    pub epoch: u64,
    /// Each solver's shown frame and that frame's state in its cache;
    /// `None` at or before the solver's start, where nothing is shown.
    pub frames: Vec<(u64, Option<(i64, FrameStatus)>)>,
    /// The world matrix of each item whose points or smoke are stored
    /// against it.
    pub worlds: Vec<(u64, DMat4)>,
    /// The kinds each whitewater shows (`Whitewater::shown`), for the
    /// ones that hide one.
    pub kinds: Vec<(u64, [bool; 3])>,
}

/// The key a scene's shown simulation was built from, with what was
/// built: the snapshots tell when someone else replaced one since.
/// Shared by scene copies, never saved, and equal to any other, like
/// the snapshots themselves.
#[derive(Clone, Default)]
pub struct PhysicsShown(Option<Arc<Built>>);

struct Built {
    key: ShownKey,
    poses: PhysicsPoses,
    points: ParticlePoints,
    cloth: ClothPoints,
    smoke: SmokeFiles,
    shapes: BodyShapes,
}

impl PhysicsShown {
    /// `scene`'s shown simulation, just built from `key`.
    pub fn of(key: ShownKey, scene: &Scene) -> Self {
        Self(Some(Arc::new(Built {
            key,
            poses: scene.physics_poses.clone(),
            points: scene.particle_points.clone(),
            cloth: scene.cloth_points.clone(),
            smoke: scene.smoke_files.clone(),
            shapes: scene.body_shapes.clone(),
        })))
    }

    /// Whether `scene` still shows what was built from `key`.
    pub fn shows(&self, key: &ShownKey, scene: &Scene) -> bool {
        self.0.as_ref().is_some_and(|built| {
            built.key == *key
                && built.poses.same_snapshot(&scene.physics_poses)
                && built.points.same_snapshot(&scene.particle_points)
                && built.cloth.same_snapshot(&scene.cloth_points)
                && built.smoke.same_snapshot(&scene.smoke_files)
                && built.shapes.same_snapshot(&scene.body_shapes)
        })
    }
}

impl PartialEq for PhysicsShown {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for PhysicsShown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PhysicsShown")
    }
}
