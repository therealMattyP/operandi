//! Cloth (physics stage 6, core side): a mesh item whose points the
//! simulation moves. Its polygons are the cloth (split into triangles for
//! the solver), its points at the solver's start frame are both where the
//! cloth starts and its rest shape, and points weighted in its Pin map
//! ride on the item instead: animate the item and the pinned points
//! follow, the rest trail behind. Its lines (polylines and two-point
//! polygons) hang as ropes, and with Keep Shape above 0 a closed mesh is
//! a soft body.
//!
//! The document keeps the mesh as it is. At any frame a solver has
//! simulated, the shown scene (`meshops/evaluate.rs`) replaces the mesh's
//! points with the simulated ones; Freeze Simulation writes them into the
//! mesh for good.
//!
//! Scene data only, like `physics_particles.rs`: it saves, loads and undoes
//! whether or not the build links the solver. Every name, default and
//! range here is Operandi's own and *provisional* until the Dynamics
//! behaviour spec lands (PHYS-Q15 in docs/SPECIFICATION_QUESTIONS.md).
use std::collections::BTreeMap;
use std::sync::Arc;

use glam::{DMat4, DVec3};
use serde::{Deserialize, Serialize};

use crate::physics_items::PhysicsData;
use crate::scene::{Item, Scene};
use crate::{Result, TypedMap};

/// The weight map whose points (weight above one half) are pinned.
pub const PIN_MAP: &str = "Pin";

/// A cloth's settings (`PhysicsData::Cloth` on a mesh item). SI units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ClothSettings {
    /// The Dynamics Solver it belongs to; `None` is the scene's first one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub solver: Option<u64>,
    /// Switched off without deleting it.
    pub enabled: bool,
    /// kg per square metre.
    pub mass_per_area: f64,
    /// How far an edge gives under a newton, m/N (0: it doesn't stretch).
    pub stretch: f64,
    /// The same across inner edges (0: it doesn't bend).
    pub bend: f64,
    /// No edge grows past this share of its rest length (0.1: +10 %); 0 is
    /// no limit.
    pub strain_limit: f64,
    /// Points never get further from their nearest pin than along the
    /// cloth (a hanging cloth doesn't sag long).
    pub tethers: bool,
    /// A closed cloth keeps this many times its start volume (above 1
    /// inflates); 0 is no pressure.
    pub pressure: f64,
    /// Air drag across the cloth (lift, flutter) and along it, N·s/m³.
    pub drag: f64,
    pub drag_along: f64,
    /// Velocity lost per second.
    pub damping: f64,
    pub gravity_scale: f64,
    /// Collide with the rigid bodies, keeping Thickness away from them.
    pub collide: bool,
    /// Metres.
    pub thickness: f64,
    pub friction: f64,
    /// The cloth keeps Thickness apart from itself.
    pub self_collide: bool,
    /// Small steps per frame.
    pub substeps: u32,
    /// How strongly it pulls back toward its start shape each frame, 0 to
    /// 1: above 0 it is a soft body that keeps its form while it tumbles.
    /// Left out of the file while 0.
    #[serde(skip_serializing_if = "is_zero")]
    pub shape: f64,
    /// kg per metre of the mesh's lines (polylines and two-point
    /// polygons), which hang as ropes. Left out of the file at its
    /// default.
    #[serde(skip_serializing_if = "is_default_mass_per_length")]
    pub mass_per_length: f64,
    /// How the springs are solved each substep. Left out of the file at
    /// its default (XPBD).
    #[serde(skip_serializing_if = "ClothMethod::is_default")]
    pub method: ClothMethod,
    /// Vertex Block Descent's sweeps per substep. Left out of the file at
    /// its default.
    #[serde(skip_serializing_if = "is_default_passes")]
    pub passes: u32,
}

/// How a cloth's springs are solved (`operandi_physics::ClothSolver`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ClothMethod {
    /// One projection per spring and substep: fast; stiff cloth needs
    /// many substeps.
    #[default]
    Xpbd,
    /// Vertex Block Descent: a few sweeps per substep keep stiff cloth
    /// stiff at fewer substeps.
    Vbd,
}

impl ClothMethod {
    pub const ALL: [ClothMethod; 2] = [ClothMethod::Xpbd, ClothMethod::Vbd];
    pub fn label(self) -> &'static str {
        match self {
            ClothMethod::Xpbd => "XPBD",
            ClothMethod::Vbd => "VBD",
        }
    }
    /// The name `operandi.physics.cloth.set attr:method` takes.
    pub fn name(self) -> &'static str {
        match self {
            ClothMethod::Xpbd => "xpbd",
            ClothMethod::Vbd => "vbd",
        }
    }
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.name() == name)
    }
    fn is_default(&self) -> bool {
        *self == ClothMethod::Xpbd
    }
}

/// VBD's sweeps per substep unless set.
pub const PASSES: u32 = 8;
/// The most VBD sweeps a cloth may ask for.
pub const MAX_PASSES: u32 = 100;

fn is_default_passes(v: &u32) -> bool {
    *v == PASSES
}

/// A rope's mass per metre unless set.
pub const MASS_PER_LENGTH: f64 = 0.05;

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

fn is_default_mass_per_length(v: &f64) -> bool {
    *v == MASS_PER_LENGTH
}

impl ClothSettings {
    /// A soft body's start: it keeps its shape, bends little and stretches
    /// little (Make Soft Body).
    pub fn soft_body() -> Self {
        Self {
            mass_per_area: 1.0,
            stretch: 0.001,
            bend: 1.0,
            shape: 0.5,
            ..Self::default()
        }
    }
}

impl Default for ClothSettings {
    fn default() -> Self {
        Self {
            solver: None,
            enabled: true,
            mass_per_area: 0.2,
            stretch: 0.0,
            bend: 0.01,
            strain_limit: 0.0,
            tethers: false,
            pressure: 0.0,
            drag: 0.2,
            drag_along: 0.02,
            damping: 0.1,
            gravity_scale: 1.0,
            collide: true,
            thickness: 0.01,
            friction: 0.3,
            self_collide: false,
            substeps: 20,
            shape: 0.0,
            mass_per_length: MASS_PER_LENGTH,
            method: ClothMethod::Xpbd,
            passes: PASSES,
        }
    }
}

/// One change to a cloth.
#[derive(Clone, Debug, PartialEq)]
pub enum ClothEdit {
    Solver(Option<u64>),
    Enabled(bool),
    MassPerArea(f64),
    Stretch(f64),
    Bend(f64),
    StrainLimit(f64),
    Tethers(bool),
    Pressure(f64),
    Drag(f64),
    DragAlong(f64),
    Damping(f64),
    GravityScale(f64),
    Collide(bool),
    Thickness(f64),
    Friction(f64),
    SelfCollide(bool),
    Substeps(u32),
    Shape(f64),
    MassPerLength(f64),
    Method(ClothMethod),
    Passes(u32),
}

/// The most substeps a cloth may ask for.
pub const MAX_SUBSTEPS: u32 = 400;

fn between(name: &str, v: f64, lo: f64, hi: f64) -> Result<()> {
    if v.is_finite() && (lo..=hi).contains(&v) {
        Ok(())
    } else {
        Err(format!("{name} must be between {lo} and {hi}"))
    }
}

impl ClothEdit {
    pub fn label(&self) -> &'static str {
        match self {
            ClothEdit::Solver(_) => "Cloth Solver",
            ClothEdit::Enabled(_) => "Cloth Enabled",
            ClothEdit::MassPerArea(_) => "Cloth Mass",
            ClothEdit::Stretch(_) => "Cloth Stretch",
            ClothEdit::Bend(_) => "Cloth Bend",
            ClothEdit::StrainLimit(_) => "Strain Limit",
            ClothEdit::Tethers(_) => "Cloth Tethers",
            ClothEdit::Pressure(_) => "Cloth Pressure",
            ClothEdit::Drag(_) => "Cloth Drag",
            ClothEdit::DragAlong(_) => "Cloth Drag Along",
            ClothEdit::Damping(_) => "Cloth Damping",
            ClothEdit::GravityScale(_) => "Gravity Scale",
            ClothEdit::Collide(_) => "Cloth Collisions",
            ClothEdit::Thickness(_) => "Cloth Thickness",
            ClothEdit::Friction(_) => "Cloth Friction",
            ClothEdit::SelfCollide(_) => "Self Collision",
            ClothEdit::Substeps(_) => "Cloth Substeps",
            ClothEdit::Shape(_) => "Keep Shape",
            ClothEdit::MassPerLength(_) => "Mass per Length",
            ClothEdit::Method(_) => "Cloth Method",
            ClothEdit::Passes(_) => "Cloth Passes",
        }
    }

    /// Refuses a value out of range, with what is allowed.
    pub fn check(&self) -> Result<()> {
        match self {
            ClothEdit::MassPerArea(v) => between("Mass", *v, 1.0e-6, 1.0e4),
            ClothEdit::Stretch(v) => between("Stretch", *v, 0.0, 1.0e3),
            ClothEdit::Bend(v) => between("Bend", *v, 0.0, 1.0e3),
            ClothEdit::StrainLimit(v) => between("Strain Limit", *v, 0.0, 10.0),
            ClothEdit::Pressure(v) => between("Pressure", *v, 0.0, 100.0),
            ClothEdit::Drag(v) => between("Drag", *v, 0.0, 1.0e4),
            ClothEdit::DragAlong(v) => between("Drag Along", *v, 0.0, 1.0e4),
            ClothEdit::Damping(v) => between("Damping", *v, 0.0, 1.0e3),
            ClothEdit::GravityScale(v) => between("Gravity Scale", *v, -1.0e3, 1.0e3),
            ClothEdit::Thickness(v) => between("Thickness", *v, 0.0, 10.0),
            ClothEdit::Friction(v) => between("Friction", *v, 0.0, 1.0e3),
            ClothEdit::Shape(v) => between("Keep Shape", *v, 0.0, 1.0),
            ClothEdit::MassPerLength(v) => between("Mass per Length", *v, 1.0e-6, 1.0e4),
            ClothEdit::Substeps(v) if !(1..=MAX_SUBSTEPS).contains(v) => {
                Err(format!("Substeps must be between 1 and {MAX_SUBSTEPS}"))
            }
            ClothEdit::Passes(v) if !(1..=MAX_PASSES).contains(v) => {
                Err(format!("Passes must be between 1 and {MAX_PASSES}"))
            }
            _ => Ok(()),
        }
    }

    pub fn apply(&self, c: &mut ClothSettings) {
        match self {
            ClothEdit::Solver(v) => c.solver = *v,
            ClothEdit::Enabled(v) => c.enabled = *v,
            ClothEdit::MassPerArea(v) => c.mass_per_area = *v,
            ClothEdit::Stretch(v) => c.stretch = *v,
            ClothEdit::Bend(v) => c.bend = *v,
            ClothEdit::StrainLimit(v) => c.strain_limit = *v,
            ClothEdit::Tethers(v) => c.tethers = *v,
            ClothEdit::Pressure(v) => c.pressure = *v,
            ClothEdit::Drag(v) => c.drag = *v,
            ClothEdit::DragAlong(v) => c.drag_along = *v,
            ClothEdit::Damping(v) => c.damping = *v,
            ClothEdit::GravityScale(v) => c.gravity_scale = *v,
            ClothEdit::Collide(v) => c.collide = *v,
            ClothEdit::Thickness(v) => c.thickness = *v,
            ClothEdit::Friction(v) => c.friction = *v,
            ClothEdit::SelfCollide(v) => c.self_collide = *v,
            ClothEdit::Substeps(v) => c.substeps = *v,
            ClothEdit::Shape(v) => c.shape = *v,
            ClothEdit::MassPerLength(v) => c.mass_per_length = *v,
            ClothEdit::Method(v) => c.method = *v,
            ClothEdit::Passes(v) => c.passes = *v,
        }
    }
}

impl Item {
    /// Its cloth settings, when it is a cloth (a mesh item).
    pub fn cloth(&self) -> Option<&ClothSettings> {
        if !self.is_mesh() {
            return None;
        }
        match self.common.physics.as_deref() {
            Some(PhysicsData::Cloth(c)) => Some(c),
            _ => None,
        }
    }
    /// A cloth's settings to change.
    pub fn cloth_mut(&mut self) -> Option<&mut ClothSettings> {
        if !self.is_mesh() {
            return None;
        }
        match self.common.physics.as_deref_mut() {
            Some(PhysicsData::Cloth(c)) => Some(c),
            _ => None,
        }
    }
    pub fn is_cloth(&self) -> bool {
        self.cloth().is_some()
    }
    /// Whether it can become a cloth: a mesh item with polygons or lines that is
    /// no Particles item, Instancer or Static Mesh.
    pub fn can_be_cloth(&self) -> bool {
        self.is_mesh() && !self.is_particles() && self.replicator.is_none()
    }
}

impl Scene {
    /// The cloth items, in item order.
    pub fn cloths(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| i.is_cloth())
    }
    /// The solver a cloth belongs to: its own pick when that is still a
    /// solver, else the scene's first one.
    pub fn solver_of_cloth(&self, item: &Item) -> Option<u64> {
        let c = item.cloth()?;
        if let Some(id) = c.solver
            && self.item(id).is_some_and(|s| s.dynamics_solver().is_some())
        {
            return Some(id);
        }
        self.dynamics_solvers().next().map(|s| s.id)
    }
}

/// The pinned points of `mesh`: weight above one half in its Pin map.
pub fn pinned_points(mesh: &crate::Mesh) -> Vec<u32> {
    let Some(map) = mesh.attributes.typed_maps.get(PIN_MAP) else {
        return Vec::new();
    };
    map.points
        .iter()
        .filter(|(v, w)| {
            (**v as usize) < mesh.vertices.len() && w.first().is_some_and(|&w| w > 0.5)
        })
        .map(|(v, _)| *v)
        .collect()
}

/// `mesh` with `points` pinned (or unpinned): their weight in the Pin map
/// set to 1 (or taken out). The map goes when nothing is pinned.
pub fn set_pins(mesh: &mut crate::Mesh, points: &[u32], pinned: bool) {
    let maps = &mut mesh.attributes.typed_maps;
    let map = maps.entry(PIN_MAP.into()).or_insert_with(|| TypedMap {
        kind: "weight1".into(),
        dimension: 1,
        zero_default: true,
        points: BTreeMap::new(),
        corners: Vec::new(),
    });
    for &v in points {
        if pinned {
            map.points.insert(v, vec![1.0]);
        } else {
            map.points.remove(&v);
        }
    }
    if map.points.is_empty() {
        maps.remove(PIN_MAP);
    }
}

/// The simulated cloth at the current time, by cloth item: each point in
/// world space (`Scene::cloth_points`). Shared by scene copies, never
/// saved, and equal to any other: like `PhysicsPoses`, a view of the
/// cache.
#[derive(Clone, Default)]
pub struct ClothPoints(Arc<BTreeMap<u64, Arc<Vec<DVec3>>>>);

impl ClothPoints {
    pub fn new(points: BTreeMap<u64, Arc<Vec<DVec3>>>) -> Self {
        Self(Arc::new(points))
    }
    pub fn get(&self, id: u64) -> Option<&Arc<Vec<DVec3>>> {
        self.0.get(&id)
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn iter(&self) -> impl Iterator<Item = (u64, &Arc<Vec<DVec3>>)> + '_ {
        self.0.iter().map(|(&id, p)| (id, p))
    }
}

impl PartialEq for ClothPoints {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for ClothPoints {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ClothPoints({} cloths)", self.0.len())
    }
}

/// `points` (world) in the space of an item at `world`.
pub fn local_points(points: &[DVec3], world: DMat4) -> Vec<DVec3> {
    let inverse = world.inverse();
    points
        .iter()
        .map(|p| inverse.transform_point3(*p))
        .collect()
}

/// The scene with every simulated cloth showing its simulated points;
/// `None` when no cloth is simulated (`meshops/evaluate.rs`). A mesh
/// whose point count no longer matches (edited since) keeps its own.
pub fn with_cloth(scene: &Scene) -> Option<Scene> {
    if scene.cloth_points.is_empty() {
        return None;
    }
    let mut out = scene.clone();
    let mut changed = false;
    for (id, points) in scene.cloth_points.iter() {
        let Some(n) = out.items.iter().position(|i| i.id == id) else {
            continue;
        };
        if out.items[n].mesh.vertices.len() != points.len() {
            continue;
        }
        let Ok(world) = scene.world_matrix(id) else {
            continue;
        };
        out.items[n].mesh.vertices = local_points(points, world);
        changed = true;
    }
    changed.then_some(out)
}
