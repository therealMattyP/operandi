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

/// Points of a cloth held on a rigid body (native version 197): the
/// points weighted above one half in the mesh's weight map `map` move
/// with body item `body`, and a dynamic body feels their pull. An
/// attached point isn't pinned.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClothAttach {
    pub body: u64,
    pub map: String,
}

/// The weight map attaching points to body `body` unless named.
pub fn attach_map(body: u64) -> String {
    format!("Attach {body}")
}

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
    /// The cloth pushes the dynamic bodies it touches back (native
    /// version 195); a cloth from an older file doesn't. Left out of the
    /// file while on.
    #[serde(skip_serializing_if = "is_true")]
    pub push_bodies: bool,
    /// The cloth meets other cloths that meet cloths: a sheet lies on a
    /// hammock, soft bodies bounce off each other. A cloth from a file
    /// saved before this had its own switch takes Push Bodies
    /// ([`meet_as_before`]). Left out of the file while on.
    #[serde(skip_serializing_if = "is_true")]
    pub meet_cloths: bool,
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
    /// Simulation values every point starts with (physics_values.rs,
    /// native version 164); `remove` burns a point away.
    #[serde(skip_serializing_if = "crate::physics_values::GivenValues::is_empty")]
    pub values: crate::physics_values::GivenValues,
    /// Points held on rigid bodies (native version 197). Left out of the
    /// file while there are none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<ClothAttach>,
    /// Filled with tetrahedra: a closed mesh becomes a solid soft body
    /// (`physics_cloth_solid.rs`). Left out of the file at its default.
    #[serde(skip_serializing_if = "crate::physics_cloth_solid::SolidFill::is_default")]
    pub solid: crate::physics_cloth_solid::SolidFill,
    /// The lines as strands: hair, fur, cables (physics_strands.rs). Left
    /// out of the file at their defaults.
    #[serde(skip_serializing_if = "crate::physics_strands::StrandSettings::is_default")]
    pub strands: crate::physics_strands::StrandSettings,
    /// The item whose surface the pinned points ride on as it changes
    /// shape (physics_cloth_surface.rs); `None`: they ride on the item.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ride_on: Option<u64>,
    /// m/s the cloth or soft body starts with, world space: a thrown
    /// ball (#2518). Pinned and attached points don't take it. Left out
    /// of the file while still (`scene-features/cloth_start_velocity.feature`).
    #[serde(default, skip_serializing_if = "is_still")]
    pub velocity: DVec3,
}

fn is_still(v: &DVec3) -> bool {
    *v == DVec3::ZERO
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

fn is_true(v: &bool) -> bool {
    *v
}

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
            push_bodies: true,
            meet_cloths: true,
            substeps: 20,
            shape: 0.0,
            mass_per_length: MASS_PER_LENGTH,
            method: ClothMethod::Xpbd,
            passes: PASSES,
            values: crate::physics_values::GivenValues::new(),
            attachments: Vec::new(),
            solid: Default::default(),
            strands: Default::default(),
            ride_on: None,
            velocity: DVec3::ZERO,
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
    PushBodies(bool),
    MeetCloths(bool),
    Substeps(u32),
    Shape(f64),
    MassPerLength(f64),
    Method(ClothMethod),
    Passes(u32),
    Velocity(DVec3),
    /// A simulation value, or `None` to take it away.
    Value(String, Option<f64>),
    Solid(crate::physics_cloth_solid::SolidEdit),
    /// A strand setting (physics_strands.rs).
    Strand(crate::physics_strands::StrandEdit),
    /// The item the pinned points ride on, or `None` for the item itself.
    RideOn(Option<u64>),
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
            ClothEdit::RideOn(_) => "Cloth Ride On",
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
            ClothEdit::PushBodies(_) => "Cloth Push Bodies",
            ClothEdit::MeetCloths(_) => "Cloth Meet Cloths",
            ClothEdit::Substeps(_) => "Cloth Substeps",
            ClothEdit::Shape(_) => "Keep Shape",
            ClothEdit::MassPerLength(_) => "Mass per Length",
            ClothEdit::Method(_) => "Cloth Method",
            ClothEdit::Passes(_) => "Cloth Passes",
            ClothEdit::Velocity(_) => "Cloth Start Velocity",
            ClothEdit::Value(..) => "Cloth Value",
            ClothEdit::Solid(e) => e.label(),
            ClothEdit::Strand(e) => e.label(),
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
            ClothEdit::Value(name, v) => crate::physics_values::check(name, *v),
            ClothEdit::Solid(e) => e.check(),
            ClothEdit::Strand(e) => e.check(),
            ClothEdit::Velocity(v) if !v.is_finite() => Err("Start Velocity must be finite".into()),
            _ => Ok(()),
        }
    }

    pub fn apply(&self, c: &mut ClothSettings) {
        match self {
            ClothEdit::Solver(v) => c.solver = *v,
            ClothEdit::RideOn(v) => c.ride_on = *v,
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
            ClothEdit::PushBodies(v) => c.push_bodies = *v,
            ClothEdit::MeetCloths(v) => c.meet_cloths = *v,
            ClothEdit::Substeps(v) => c.substeps = *v,
            ClothEdit::Shape(v) => c.shape = *v,
            ClothEdit::MassPerLength(v) => c.mass_per_length = *v,
            ClothEdit::Method(v) => c.method = *v,
            ClothEdit::Passes(v) => c.passes = *v,
            ClothEdit::Velocity(v) => c.velocity = *v,
            ClothEdit::Value(name, v) => crate::physics_values::set(&mut c.values, name, *v),
            ClothEdit::Solid(e) => e.apply(&mut c.solid),
            ClothEdit::Strand(e) => e.apply(&mut c.strands),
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
    weighted_points(mesh, PIN_MAP)
}

/// The points of `mesh` weighted above one half in weight map `name`.
pub fn weighted_points(mesh: &crate::Mesh, name: &str) -> Vec<u32> {
    let Some(map) = mesh.attributes.typed_maps.get(name) else {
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
    set_weights(mesh, PIN_MAP, points, pinned);
}

/// `mesh` with `points` weighted 1 in weight map `name` (or taken out of
/// it). The map goes when it holds nothing.
pub fn set_weights(mesh: &mut crate::Mesh, name: &str, points: &[u32], on: bool) {
    let maps = &mut mesh.attributes.typed_maps;
    let map = maps.entry(name.into()).or_insert_with(|| TypedMap {
        kind: "weight1".into(),
        dimension: 1,
        zero_default: true,
        points: BTreeMap::new(),
        corners: Vec::new(),
    });
    for &v in points {
        if on {
            map.points.insert(v, vec![1.0]);
        } else {
            map.points.remove(&v);
        }
    }
    if map.points.is_empty() {
        maps.remove(name);
    }
}

/// The simulated cloth at the current time, by cloth item: each point in
/// world space (`Scene::cloth_points`). Shared by scene copies, never
/// saved, and equal to any other: like `PhysicsPoses`, a view of the
/// cache.
#[derive(Clone, Default)]
pub struct ClothPoints {
    points: Arc<BTreeMap<u64, Arc<Vec<DVec3>>>>,
    /// Per cloth with burnt points (`remove`) or torn springs
    /// (`breakStretch`), where it is cut: the polygons there are gone.
    cuts: Arc<BTreeMap<u64, Arc<ClothCut>>>,
}

/// Where a simulated cloth is cut.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClothCut {
    /// Per point, whether it is burnt; empty when none is.
    pub burnt: Vec<bool>,
    /// The torn springs, each as its two points, lower first, sorted.
    pub torn: Vec<[u32; 2]>,
}

impl ClothPoints {
    pub fn new(points: BTreeMap<u64, Arc<Vec<DVec3>>>) -> Self {
        Self::with_cuts(points, BTreeMap::new())
    }
    pub fn with_cuts(
        points: BTreeMap<u64, Arc<Vec<DVec3>>>,
        cuts: BTreeMap<u64, Arc<ClothCut>>,
    ) -> Self {
        Self {
            points: Arc::new(points),
            cuts: Arc::new(cuts),
        }
    }
    /// Cache identity, as `PhysicsPoses::same_snapshot`.
    pub(crate) fn same_snapshot(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.points, &other.points) || (self.is_empty() && other.is_empty())
    }
    pub fn get(&self, id: u64) -> Option<&Arc<Vec<DVec3>>> {
        self.points.get(&id)
    }
    /// Where cloth `id` is cut; `None` when it is whole.
    pub fn cut(&self, id: u64) -> Option<&Arc<ClothCut>> {
        self.cuts.get(&id)
    }
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }
    pub fn iter(&self) -> impl Iterator<Item = (u64, &Arc<Vec<DVec3>>)> + '_ {
        self.points.iter().map(|(&id, p)| (id, p))
    }
    /// These cloths without the ones in `gone`.
    pub(crate) fn without(&self, gone: &[u64]) -> Self {
        let keep = |id: &u64| !gone.contains(id);
        Self::with_cuts(
            (self.points.iter())
                .filter(|(id, _)| keep(id))
                .map(|(&id, p)| (id, p.clone()))
                .collect(),
            (self.cuts.iter())
                .filter(|(id, _)| keep(id))
                .map(|(&id, b)| (id, b.clone()))
                .collect(),
        )
    }
}

/// Takes the polygons with a burnt point, or with both points of a torn
/// spring, out of `mesh`.
pub(crate) fn drop_cut(mesh: &mut crate::Mesh, cut: &ClothCut) -> crate::Result<()> {
    let gone = cut_faces(mesh, cut);
    mesh.remove_faces(&gone)
}

/// The polygons of `mesh` that `cut` takes out: those with a burnt point,
/// or with both points of a torn spring.
pub(crate) fn cut_faces(mesh: &crate::Mesh, cut: &ClothCut) -> std::collections::BTreeSet<usize> {
    let burnt = |v: u32| cut.burnt.get(v as usize) == Some(&true);
    let torn = |f: &[u32]| (cut.torn.iter()).any(|[a, b]| f.contains(a) && f.contains(b));
    (mesh.faces.iter().enumerate())
        .filter(|(_, f)| f.vertices.iter().any(|&v| burnt(v)) || torn(&f.vertices))
        .map(|(n, _)| n)
        .collect()
}

impl PartialEq for ClothPoints {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for ClothPoints {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ClothPoints({} cloths)", self.points.len())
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
        if let Some(cut) = scene.cloth_points.cut(id) {
            // Faces that can't be taken out leave the mesh whole.
            let _ = drop_cut(&mut out.items[n].mesh, cut);
        }
        let strands = out.items[n].cloth().map(|c| c.strands.clone());
        if let Some(tubed) =
            strands.and_then(|s| crate::physics_strands::shown_mesh(&s, &out.items[n].mesh))
        {
            out.items[n].mesh = tubed.into();
        }
        changed = true;
    }
    changed.then_some(out)
}

/// Whether any cloth of `scene` rides on another item (scene-features).
pub(crate) fn has_ride_on_cloths(scene: &crate::Scene) -> bool {
    (scene.cloths())
        .filter_map(|i| i.cloth())
        .any(|c| c.ride_on.is_some())
}

/// Whether a cloth meets other cloths otherwise than its Push Bodies says,
/// as a build from before Meet Cloths would take it. A lone cloth meets
/// nothing either way, so a scene needs two.
pub(crate) fn has_own_cloth_meeting(scene: &Scene) -> bool {
    let cloths = || scene.items.iter().filter_map(Item::cloth);
    cloths().nth(1).is_some() && cloths().any(|c| c.meet_cloths != c.push_bodies)
}

/// Whether a cloth or soft body starts moving (Start Velocity).
pub(crate) fn has_cloth_start_velocity(scene: &Scene) -> bool {
    (scene.items.iter().filter_map(Item::cloth)).any(|c| c.velocity != DVec3::ZERO)
}

/// A cloth from a file saved before Meet Cloths met other cloths when it
/// pushed bodies.
pub(crate) fn meet_as_before(scene: &mut Scene, version: u32) {
    if version >= crate::scene_features::OWN_CLOTH_MEETING {
        return;
    }
    for item in &mut scene.items {
        if let Some(c) = item.cloth_mut() {
            c.meet_cloths = c.push_bodies;
        }
    }
}
