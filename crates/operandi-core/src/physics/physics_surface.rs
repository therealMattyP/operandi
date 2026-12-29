//! Particle Surface (physics stage 11, core side): a mesh item that shows
//! a closed, smooth surface around another item's particles at every
//! frame, so a liquid, a sand pile or a particle system renders, exports
//! and freezes like any mesh.
//!
//! The item's settings (`PhysicsData::ParticleSurface`) name the source:
//! a Particles item or a material body (sand, snow, soil, liquid). Where
//! the source is simulated at the shown frame, its particles are used
//! (at and before the start, those of the start frame; with nothing
//! simulated yet there are none, so the surface is empty). A plain
//! mesh as the source gives its own points, so a point cloud can be
//! meshed as well. The
//! shown scene (`meshops/evaluate.rs`) replaces the item's own mesh with
//! the surface (physics_surface_mesh.rs); the document keeps its own mesh
//! (empty when it was added), so the surface is never saved per frame,
//! only Freeze writes it in.
//!
//! Scene data only, like `physics_continua.rs`. Every name, default and
//! range here is Operandi's own and *provisional* (PHYS-Q22 in
//! docs/SPECIFICATION_QUESTIONS.md).
use glam::DMat4;
use serde::{Deserialize, Serialize};

use crate::MeshSlot;
use crate::fxhash::FxHashMap;
use crate::physics::physics_surface_cache::{SurfaceJob, SurfaceSource};
use crate::physics::physics_surface_mesh::{SurfaceMesh, SurfaceParams};
use crate::physics_items::PhysicsData;
use crate::physics_particles::ParticlePoints;
use crate::scene::{Item, Scene};
use crate::{Face, Mesh, Result};

/// A new surface's name, after its source's: "<source> Surface".
pub const SURFACE_SUFFIX: &str = "Surface";
/// The reach a new surface starts with (× the radius): twice the radius
/// joins particles up to a radius apart into one sheet.
pub const DEFAULT_REACH: f64 = 2.0;
/// Smoothing passes a new surface starts with.
pub const DEFAULT_SMOOTHING: u32 = 4;
/// A new surface's voxel, as a share of its radius: two voxels per
/// radius keep a lone particle round.
pub const VOXEL_PER_RADIUS: f64 = 0.5;
/// A liquid's particle radius as a share of its Resolution: FLIP seeds
/// 2×2×2 particles per voxel, so they sit half a voxel apart; a little
/// more than that closes the gaps between them.
pub const RADIUS_PER_RESOLUTION: f64 = 0.6;
/// A liquid surface's radius as a share of its Resolution: Point
/// Smoothing and stretched blobs pull a surface in by up to 0.8 radius, and
/// a free surface's particles lie unevenly, so a liquid needs a bigger
/// radius to close its pits; the surface then sits about a quarter voxel
/// past the outer particles, where the liquid ends (PHYS-Q52).
pub const LIQUID_RADIUS_PER_RESOLUTION: f64 = 0.9;
/// Metres, the smallest and largest radius and voxel size.
pub const SIZE_RANGE: (f64, f64) = (1.0e-4, 100.0);
pub const REACH_RANGE: (f64, f64) = (1.0, 8.0);
pub const SMOOTHING_LIMIT: u32 = 50;
/// Point Smoothing's range: none to all the way to the neighbours' mean.
pub const POINT_SMOOTHING_RANGE: (f64, f64) = (0.0, 1.0);
/// Stretch's range: round to eight times longer than wide.
pub const STRETCH_RANGE: (f64, f64) = (1.0, 8.0);
/// Stretch a surface starts with: Yu and Turk's ratio, enough for sheets
/// and threads without long single blobs sticking out.
pub const DEFAULT_STRETCH: f64 = 4.0;
/// Point Smoothing a new liquid surface starts with (Yu and Turk's 0.9):
/// liquid has no grain to keep.
pub const LIQUID_POINT_SMOOTHING: f64 = 0.9;

/// The shape of each particle's blob.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BlobShape {
    /// Round blobs, their surface the averaged-position one (as before
    /// native version 200).
    #[default]
    Round,
    /// Blobs shaped like how their neighbours spread: flat along sheets,
    /// long along threads (physics_surface_kernels.rs).
    Stretched,
}

impl BlobShape {
    pub const ALL: [BlobShape; 2] = [BlobShape::Round, BlobShape::Stretched];

    /// The command and file word.
    pub fn word(self) -> &'static str {
        match self {
            BlobShape::Round => "round",
            BlobShape::Stretched => "stretched",
        }
    }

    pub fn from_word(word: &str) -> Option<BlobShape> {
        match word {
            "round" => Some(BlobShape::Round),
            "stretched" => Some(BlobShape::Stretched),
            _ => None,
        }
    }
}

/// A Particle Surface's settings (`PhysicsData::ParticleSurface` on a
/// mesh item). SI units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ParticleSurface {
    /// The item whose particles (or points) it wraps.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<u64>,
    /// Switched off: the item shows its own mesh.
    pub enabled: bool,
    /// Metres: a lone particle's radius (× its size when Use Particle Size).
    pub radius: f64,
    /// Metres: the grid spacing. Smaller is finer and slower.
    pub voxel_size: f64,
    /// How far a particle reaches, × its radius.
    pub reach: f64,
    /// Smoothing passes.
    pub smoothing: u32,
    /// Particles' own sizes scale their radius.
    pub use_sizes: bool,
    /// The polygons' material.
    pub material: String,
    /// 0 to 1: how far each particle moves to its neighbours' mean before
    /// meshing (native version 200).
    #[serde(skip_serializing_if = "is_zero")]
    pub point_smoothing: f64,
    /// Round or stretched blobs (native version 200).
    #[serde(skip_serializing_if = "is_round")]
    pub blob_shape: BlobShape,
    /// Stretched blobs at most this many times longer than wide.
    #[serde(skip_serializing_if = "is_default_stretch")]
    pub stretch: f64,
    /// Only Where (point_filter.rs): wraps only the particles whose value
    /// of that name is in the range.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only: Option<crate::point_filter::PointFilter>,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

fn is_round(v: &BlobShape) -> bool {
    *v == BlobShape::Round
}

fn is_default_stretch(v: &f64) -> bool {
    *v == DEFAULT_STRETCH
}

impl Default for ParticleSurface {
    fn default() -> Self {
        let radius = 0.05;
        Self {
            source: None,
            enabled: true,
            radius,
            voxel_size: radius * VOXEL_PER_RADIUS,
            reach: DEFAULT_REACH,
            smoothing: DEFAULT_SMOOTHING,
            use_sizes: true,
            material: crate::material::DEFAULT_MATERIAL.into(),
            point_smoothing: 0.0,
            blob_shape: BlobShape::Round,
            stretch: DEFAULT_STRETCH,
            only: None,
        }
    }
}

impl ParticleSurface {
    /// A surface for `source`, sized to its particles.
    pub fn for_source(source: &Item) -> Self {
        let liquid = source.continuum().is_some_and(|c| c.kind.is_flip());
        let radius = match (source.particles(), source.continuum()) {
            (Some(p), _) => p.radius,
            (None, Some(c)) if liquid => c.resolution * LIQUID_RADIUS_PER_RESOLUTION,
            (None, Some(c)) => c.resolution * RADIUS_PER_RESOLUTION,
            _ => Self::default().radius,
        };
        Self {
            source: Some(source.id),
            radius,
            voxel_size: radius * VOXEL_PER_RADIUS,
            material: most_used_material(&source.mesh),
            // A liquid's particles are only where it is: smoothed,
            // stretched blobs make its sheets and threads smooth.
            point_smoothing: if liquid { LIQUID_POINT_SMOOTHING } else { 0.0 },
            blob_shape: if liquid {
                BlobShape::Stretched
            } else {
                BlobShape::Round
            },
            ..Self::default()
        }
    }
    pub(crate) fn params(&self) -> SurfaceParams {
        SurfaceParams {
            radius: self.radius,
            voxel_size: self.voxel_size,
            reach: self.reach,
            smoothing: self.smoothing,
            point_smoothing: self.point_smoothing,
            stretch: (self.blob_shape == BlobShape::Stretched).then_some(self.stretch),
        }
    }
}

fn most_used_material(mesh: &Mesh) -> String {
    let mut count: FxHashMap<&str, usize> = FxHashMap::default();
    for f in mesh.faces.iter() {
        *count.entry(f.material.as_str()).or_default() += 1;
    }
    count
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0)))
        .map(|(m, _)| m.to_owned())
        .unwrap_or_else(|| crate::material::DEFAULT_MATERIAL.into())
}

/// One edit of a surface's settings.
#[derive(Clone, Debug, PartialEq)]
pub enum SurfaceEdit {
    Source(u64),
    Enabled(bool),
    Radius(f64),
    VoxelSize(f64),
    Reach(f64),
    Smoothing(u32),
    UseSizes(bool),
    Material(String),
    PointSmoothing(f64),
    BlobShape(BlobShape),
    Stretch(f64),
    /// Only Where's value name (`None` wraps every particle), From, To.
    OnlyValue(Option<String>),
    OnlyFrom(f64),
    OnlyTo(f64),
}

fn between(name: &str, v: f64, (lo, hi): (f64, f64)) -> Result<()> {
    if v.is_finite() && (lo..=hi).contains(&v) {
        Ok(())
    } else {
        Err(format!("{name} must be between {lo} and {hi}"))
    }
}

impl SurfaceEdit {
    /// The undo step's name.
    pub fn label(&self) -> &'static str {
        match self {
            SurfaceEdit::Source(_) => "Surface Source",
            SurfaceEdit::Enabled(_) => "Enable Surface",
            SurfaceEdit::Radius(_) => "Particle Radius",
            SurfaceEdit::VoxelSize(_) => "Voxel Size",
            SurfaceEdit::Reach(_) => "Reach",
            SurfaceEdit::Smoothing(_) => "Smoothing",
            SurfaceEdit::UseSizes(_) => "Use Particle Size",
            SurfaceEdit::Material(_) => "Surface Material",
            SurfaceEdit::PointSmoothing(_) => "Point Smoothing",
            SurfaceEdit::BlobShape(_) => "Blob Shape",
            SurfaceEdit::Stretch(_) => "Stretch",
            SurfaceEdit::OnlyValue(_) => "Only Where",
            SurfaceEdit::OnlyFrom(_) => "Only Where From",
            SurfaceEdit::OnlyTo(_) => "Only Where To",
        }
    }
    /// Refuses a value out of range, with what is allowed.
    pub fn check(&self) -> Result<()> {
        match self {
            SurfaceEdit::Radius(v) => between("Particle Radius", *v, SIZE_RANGE),
            SurfaceEdit::VoxelSize(v) => between("Voxel Size", *v, SIZE_RANGE),
            SurfaceEdit::Reach(v) => between("Reach", *v, REACH_RANGE),
            SurfaceEdit::PointSmoothing(v) => between("Point Smoothing", *v, POINT_SMOOTHING_RANGE),
            SurfaceEdit::Stretch(v) => between("Stretch", *v, STRETCH_RANGE),
            SurfaceEdit::Smoothing(v) if *v > SMOOTHING_LIMIT => {
                Err(format!("Smoothing must be at most {SMOOTHING_LIMIT}"))
            }
            SurfaceEdit::Material(m) if m.trim().is_empty() => {
                Err("The material needs a name".into())
            }
            SurfaceEdit::OnlyFrom(v) | SurfaceEdit::OnlyTo(v) if !v.is_finite() => {
                Err("Only Where's From and To must be numbers".into())
            }
            SurfaceEdit::OnlyValue(Some(name)) if name.trim().is_empty() => {
                Err("Only Where needs a value's name".into())
            }
            _ => Ok(()),
        }
    }
    pub fn apply(&self, s: &mut ParticleSurface) {
        match self {
            SurfaceEdit::Source(v) => s.source = Some(*v),
            SurfaceEdit::Enabled(v) => s.enabled = *v,
            SurfaceEdit::Radius(v) => s.radius = *v,
            SurfaceEdit::VoxelSize(v) => s.voxel_size = *v,
            SurfaceEdit::Reach(v) => s.reach = *v,
            SurfaceEdit::Smoothing(v) => s.smoothing = *v,
            SurfaceEdit::UseSizes(v) => s.use_sizes = *v,
            SurfaceEdit::Material(v) => s.material = v.trim().to_owned(),
            SurfaceEdit::PointSmoothing(v) => s.point_smoothing = *v,
            SurfaceEdit::BlobShape(v) => s.blob_shape = *v,
            SurfaceEdit::Stretch(v) => s.stretch = *v,
            SurfaceEdit::OnlyValue(None) => s.only = None,
            SurfaceEdit::OnlyValue(Some(name)) => {
                s.only.get_or_insert_with(Default::default).value = name.trim().to_owned();
            }
            SurfaceEdit::OnlyFrom(v) => crate::point_filter::set_from(&mut s.only, *v),
            SurfaceEdit::OnlyTo(v) => crate::point_filter::set_to(&mut s.only, *v),
        }
    }
}

impl Item {
    /// Its surface settings, when it is a Particle Surface (a mesh item).
    pub fn particle_surface(&self) -> Option<&ParticleSurface> {
        if !self.is_mesh() {
            return None;
        }
        match self.common.physics.as_deref() {
            Some(PhysicsData::ParticleSurface(s)) => Some(s),
            _ => None,
        }
    }
    pub fn particle_surface_mut(&mut self) -> Option<&mut ParticleSurface> {
        if !self.is_mesh() {
            return None;
        }
        match self.common.physics.as_deref_mut() {
            Some(PhysicsData::ParticleSurface(s)) => Some(s),
            _ => None,
        }
    }
    pub fn is_particle_surface(&self) -> bool {
        self.particle_surface().is_some()
    }
    /// Whether a Particle Surface can wrap it: anything with points.
    pub fn can_be_surface_source(&self) -> bool {
        self.is_mesh() && !self.is_particle_surface()
    }
}

impl Scene {
    /// The Particle Surfaces, in item order.
    pub fn particle_surfaces(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| i.is_particle_surface())
    }

    /// Adds a Particle Surface wrapping `source`, at the origin, named
    /// after it. The selection is left alone.
    pub fn add_particle_surface(&mut self, source: u64) -> Result<u64> {
        let src = self.item(source).ok_or("There is no source item")?;
        let settings = ParticleSurface::for_source(src);
        let name = self.free_name(&format!("{} {SURFACE_SUFFIX}", src.name));
        self.new_mesh_named(Some(name))?;
        let item = self.items.last_mut().expect("just added");
        item.common.physics = Some(Box::new(PhysicsData::ParticleSurface(settings)));
        Ok(item.id)
    }

    /// The source's particles: the simulated ones in `shown` when there
    /// are any, with their values, else its points. While its solver
    /// hasn't started, those of its start frame, so the surface is full
    /// on the first frame of a shot (#2517).
    fn surface_points(&self, s: &ParticleSurface, shown: &ParticlePoints) -> Option<SurfaceSource> {
        let id = s.source?;
        if let Some(shown) = shown.held(id).or_else(|| shown.get(id)) {
            let sizes = if s.use_sizes {
                shown.data.sizes.clone()
            } else {
                Vec::new()
            };
            let source = SurfaceSource {
                points: shown.data.positions.clone(),
                sizes,
                values: shown.data.values.clone(),
            };
            return Some(match &s.only {
                Some(only) => source.only_where(only),
                None => source,
            });
        }
        let item = self.item(id)?;
        // A simulated item away from its simulated frames has no particles
        // (its own mesh is only where they start).
        if item.shows_simulated_points() {
            return Some(SurfaceSource::default());
        }
        let world = self.world_matrix(id).ok()?;
        let points = item
            .mesh
            .vertices
            .iter()
            .map(|p| world.transform_point3(*p));
        Some(SurfaceSource {
            points: points.collect(),
            ..SurfaceSource::default()
        })
    }

    /// Surface `id`'s job for the particles in `shown`; `None` when it
    /// isn't an enabled surface with a source.
    pub(crate) fn particle_surface_job(
        &self,
        id: u64,
        shown: &ParticlePoints,
    ) -> Option<Result<SurfaceJob>> {
        let item = self.item(id)?;
        let s = item.particle_surface().filter(|s| s.enabled)?;
        let source = self.surface_points(s, shown)?;
        Some(
            self.world_matrix(id)
                .map(|world| SurfaceJob::new(source, s, world)),
        )
    }

    /// The surface item `id` shows now, in its own space; `None` when it
    /// isn't an enabled surface with a source.
    pub fn particle_surface_mesh(&self, id: u64) -> Option<Result<Mesh>> {
        let slot = self.particle_surface_slot(id)?;
        Some(slot.map(|s| Mesh::clone(&s)))
    }

    /// Why surface `id` can't be built now, if it can't (its panel shows
    /// it). Built once and cached like any shown frame.
    pub fn particle_surface_problem(&self, id: u64) -> Option<String> {
        self.particle_surface_slot(id)?.err()
    }

    /// [`Scene::particle_surface_mesh`] as the cached slot (the same slot
    /// each time the same frame is shown).
    fn particle_surface_slot(&self, id: u64) -> Option<Result<MeshSlot>> {
        if let Some(moved) = self.physics_motion.moved() {
            return crate::physics::physics_surface_motion::moved_slot(self, id, moved);
        }
        let job = self.particle_surface_job(id, &self.particle_points)?;
        Some(job.and_then(|j| j.run()))
    }
}

/// The scene with every Particle Surface showing its surface; `None` when
/// the scene has none (`meshops/evaluate.rs`). A surface that can't be
/// built (Voxel Size too fine) keeps its own mesh. For the viewport
/// (`display`), a surface hidden there isn't built at all.
pub fn with_particle_surfaces(scene: &Scene, display: bool) -> Option<Scene> {
    let ids: Vec<u64> = scene
        .particle_surfaces()
        .filter(|i| !display || (scene.shows(i) && !scene.is_display_hidden(i.id)))
        .map(|i| i.id)
        .collect();
    let built: Vec<(u64, MeshSlot)> = ids
        .into_iter()
        .filter_map(|id| Some((id, scene.particle_surface_slot(id)?.ok()?)))
        .collect();
    if built.is_empty() {
        return None;
    }
    let mut out = scene.clone();
    for (id, slot) in built {
        if let Some(item) = out.item_mut(id) {
            item.mesh = slot;
        }
    }
    Some(out)
}

/// The finished surface in the item's space (`world` is its world matrix).
pub(crate) fn surface_to_mesh(m: &SurfaceMesh, world: DMat4, s: &ParticleSurface) -> Result<Mesh> {
    if let Some(why) = crate::mesh::mesh_too_big(m.points.len(), m.quads.len()) {
        return Err(why);
    }
    let local = world.inverse();
    let faces: Vec<Face> = m
        .quads
        .iter()
        .map(|q| Face {
            vertices: q.to_vec(),
            uv: None,
            material: s.material.as_str().into(),
            smooth: true,
            part: None,
            material_label: None,
        })
        .collect();
    Ok(Mesh {
        attributes: Default::default(),
        vertices: m
            .points
            .iter()
            .map(|p| local.transform_point3(*p))
            .collect(),
        faces: faces.into(),
        uv_maps: Default::default(),
    })
}
