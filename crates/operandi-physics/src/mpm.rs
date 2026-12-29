//! Granular and continuum materials (stage 8): plain-data descriptions
//! of sand, snow, soil and liquid bodies simulated with the Material Point
//! Method, and the per-frame state that comes back.
//!
//! A material body is a cloud of material points (filled into a closed
//! mesh, or given point by point) that carry mass, velocity and how they
//! have been deformed. Each substep they hand their momentum and stress to
//! a grid over the body's domain box, the grid moves (gravity, forces,
//! walls, the rigid bodies) and the points read their new velocity back
//! (`src/mpm_world.rs`). Names and defaults are provisional.
//!
//! The method and the material laws are from published papers, written
//! from their equations:
//! - Hu, Fang, Ge, Qu, Zhu, Pradhana and Jiang 2018, "A Moving Least
//!   Squares Material Point Method with Displacement Discontinuity and
//!   Two-Way Rigid Body Coupling" (MLS-MPM with APIC transfers);
//! - Stomakhin, Schroeder, Chai, Teran and Selle 2013, "A Material Point
//!   Method for Snow Simulation" (fixed corotated elasticity, the critical
//!   compression and stretch, hardening);
//! - Klár, Gast, Pradhana, Fu, Schroeder, Jiang and Teran 2016,
//!   "Drucker-Prager Elastoplasticity for Sand Animation" (Hencky strain
//!   and the return mapping); soil adds a cohesion to it;
//! - a weakly compressible liquid: pressure from the volume ratio through a
//!   bulk modulus (an equation of state), plus a Newtonian viscosity.

use serde::{Deserialize, Serialize};

use crate::error::{PhysicsError, Result};
use crate::mpm_melt::MpmMelting;
use crate::rest::RestLayers;
use crate::setup::Vec3;
use crate::smoke::GROW_REACH;
use crate::values::Values;

/// A material body's identity: core derives it from the item, in the same
/// number space as bodies, particle systems and cloth (a force's body list
/// can name it).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct MpmId(pub u64);

/// What the material is, with the settings only it has. Stiffness
/// (Young's modulus, Poisson's ratio) and density are on [`MpmDesc`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[non_exhaustive]
pub enum MpmMaterial {
    /// Dry sand: no cohesion; it piles at about its friction angle.
    Sand {
        /// Degrees, 0 to 89.
        friction_angle: f32,
    },
    /// Snow: elastic until squeezed past `critical_compression` or pulled
    /// past `critical_stretch` (shares of 1), then it gives for good and
    /// gets harder where it was packed (`hardening`, about 10).
    Snow {
        critical_compression: f32,
        critical_stretch: f32,
        hardening: f32,
    },
    /// Damp soil: sand that also holds together up to `cohesion` (Pa), so
    /// it keeps clumps and steeper banks. Provisional: the cohesion shifts
    /// the Drucker-Prager cone into tension.
    Soil { friction_angle: f32, cohesion: f32 },
    /// A liquid: weakly compressible (its bulk modulus sets how hard it
    /// resists being squeezed, Pa; far below water's real one, so steps
    /// stay affordable) with a viscosity, Pa·s.
    Liquid { bulk_modulus: f32, viscosity: f32 },
    /// A purely elastic solid (jelly, rubber, fruit flesh): it springs
    /// back to its shape however far it is pushed, and never gives for
    /// good. Its softness is Young's modulus; Poisson's ratio near 0.5
    /// keeps its volume.
    Elastic,
}

impl MpmMaterial {
    /// Sand at 30°.
    pub fn sand() -> MpmMaterial {
        MpmMaterial::Sand {
            friction_angle: 30.0,
        }
    }

    /// The snow of Stomakhin et al.'s reference settings.
    pub fn snow() -> MpmMaterial {
        MpmMaterial::Snow {
            critical_compression: 2.5e-2,
            critical_stretch: 7.5e-3,
            hardening: 10.0,
        }
    }

    /// Soil at 35° holding 2 kPa.
    pub fn soil() -> MpmMaterial {
        MpmMaterial::Soil {
            friction_angle: 35.0,
            cohesion: 2000.0,
        }
    }

    /// A water-like liquid (200 kPa bulk modulus, water's viscosity).
    pub fn liquid() -> MpmMaterial {
        MpmMaterial::Liquid {
            bulk_modulus: 2.0e5,
            viscosity: 1.0e-3,
        }
    }

    /// A jelly-like elastic solid.
    pub fn elastic() -> MpmMaterial {
        MpmMaterial::Elastic
    }

    /// The adhesion (Pa) that suits it: snow sticks to what it hits
    /// (provisional: tuned on a snowball thrown at a wall, so it leaves
    /// a patch on a wall and the rest breaks away).
    pub fn adhesion(&self) -> f32 {
        match self {
            MpmMaterial::Snow { .. } => SNOW_ADHESION,
            _ => 0.0,
        }
    }

    /// Young's modulus (Pa), Poisson's ratio and density (kg/m³) that suit
    /// it.
    pub fn defaults(&self) -> (f32, f32, f32) {
        match self {
            MpmMaterial::Sand { .. } => (3.5e5, 0.3, 1600.0),
            MpmMaterial::Snow { .. } => (1.4e5, 0.2, 400.0),
            MpmMaterial::Soil { .. } => (5.0e5, 0.3, 1800.0),
            MpmMaterial::Liquid { .. } => (0.0, 0.0, 1000.0),
            // Firm jelly: soft enough that a drop wobbles, stiff enough
            // that it keeps its shape under its own weight.
            MpmMaterial::Elastic => (5.0e4, 0.4, 1050.0),
        }
    }
}

/// Snow's default adhesion, Pa.
const SNOW_ADHESION: f32 = 5000.0;

/// Where the material points start.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[non_exhaustive]
pub enum MpmSource {
    /// These points, world space; each stands for a cube of `spacing`.
    Points { points: Vec<Vec3> },
    /// A closed triangle mesh in world space, filled with points `spacing`
    /// apart, jittered with the setup's seed.
    Mesh {
        points: Vec<Vec3>,
        triangles: Vec<[u32; 3]>,
    },
}

/// One body of granular or continuum material.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MpmDesc {
    pub id: MpmId,
    pub material: MpmMaterial,
    /// Pa; not used by liquids.
    pub youngs_modulus: f32,
    /// 0 to just under 0.5; not used by liquids.
    pub poisson_ratio: f32,
    /// kg/m³.
    pub density: f32,
    pub source: MpmSource,
    /// Metres between material points (each point stands for a cube this
    /// size).
    pub spacing: f32,
    /// Metres per grid cell; about twice `spacing` (8 points a cell).
    pub cell_size: f32,
    /// How far filled points stray from their lattice place, a share of
    /// `spacing` (0: a regular lattice).
    #[serde(default = "default_jitter", skip_serializing_if = "is_default_jitter")]
    pub jitter: f32,
    /// Substeps per frame; 0 picks them each frame from `cfl`.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub substeps: u32,
    /// With automatic substeps, the share of a cell the fastest wave (sound
    /// in the material plus the fastest point) may cross in one substep.
    #[serde(default = "default_cfl", skip_serializing_if = "is_default_cfl")]
    pub cfl: f32,
    /// m/s, every point at the start.
    #[serde(default, skip_serializing_if = "is_zero_vec")]
    pub initial_velocity: Vec3,
    /// The box the material lives in, world space. The grid covers it, so
    /// it bounds memory and cost; its faces are walls (the material keeps
    /// about two cells inside them).
    pub domain_min: Vec3,
    pub domain_max: Vec3,
    /// Which of the box's faces aren't walls, in the order −X, +X, −Y, +Y,
    /// −Z, +Z: past an open one the material goes on and the grid follows
    /// it (`mpm_axes.rs`).
    #[serde(default, skip_serializing_if = "no_side")]
    pub open_sides: [bool; 6],
    pub gravity_scale: f32,
    /// Collide with the rigid bodies: they push the material.
    pub collide: bool,
    /// And the material pushes the dynamic ones back
    /// (`mpm_couple.rs`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub push_bodies: bool,
    /// Coulomb friction against walls and bodies (`new` gives liquids 0).
    pub friction: f32,
    /// Pa: the pull the material's surface holds bodies with once it
    /// touches them, so it sticks to a wall it was thrown at until its own
    /// weight or motion tears it off (`new` gives snow some, the rest 0).
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub adhesion: f32,
    /// Rest positions for textures that stay on the material
    /// (`rest.rs`); none when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rest: Option<RestLayers>,
    /// How each substep is solved.
    #[serde(default, skip_serializing_if = "MpmSolver::is_default")]
    pub solver: MpmSolver,
    /// Simulation values every point starts with (values.rs); the rest
    /// start at their defaults.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<(String, f32)>,
    /// A solid that melts when hot and sets when it cools
    /// (`mpm_melt.rs`); MLS only. The points' start temperature is their
    /// `temperature` value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub melting: Option<MpmMelting>,
}

/// How a material body's substeps are solved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[non_exhaustive]
pub enum MpmSolver {
    /// MLS-MPM: stress from the material law, substeps short enough for
    /// the material's sound speed.
    #[default]
    Mls,
    /// Position-based MPM (Lewin 2024): the material's shape is a
    /// constraint, relaxed `iterations` times a substep, so substeps only
    /// need to be short enough for the material's motion. Stiffness and
    /// bulk modulus are left aside: the material is as stiff as the
    /// iterations make it.
    PositionBased { iterations: u32 },
}

/// Grid solves per substep for position-based MPM unless set.
pub const DEFAULT_PB_ITERATIONS: u32 = 4;
/// At most this many grid solves per substep.
pub const MAX_PB_ITERATIONS: u32 = 64;

impl MpmSolver {
    /// Position-based with the default iterations.
    pub const POSITION_BASED: MpmSolver = MpmSolver::PositionBased {
        iterations: DEFAULT_PB_ITERATIONS,
    };

    fn is_default(&self) -> bool {
        *self == MpmSolver::Mls
    }
}

impl MpmDesc {
    /// A material body with the material's suggested stiffness and density
    /// and points `spacing` apart in a grid of twice that, inside the given
    /// domain box.
    pub fn new(
        id: MpmId,
        material: MpmMaterial,
        source: MpmSource,
        spacing: f32,
        domain_min: Vec3,
        domain_max: Vec3,
    ) -> MpmDesc {
        let (youngs_modulus, poisson_ratio, density) = material.defaults();
        MpmDesc {
            id,
            material,
            youngs_modulus,
            poisson_ratio,
            density,
            source,
            spacing,
            cell_size: 2.0 * spacing,
            jitter: default_jitter(),
            substeps: 0,
            cfl: default_cfl(),
            initial_velocity: [0.0; 3],
            domain_min,
            domain_max,
            open_sides: [false; 6],
            gravity_scale: 1.0,
            collide: true,
            push_bodies: false,
            // Liquids slip along walls and bodies.
            friction: if matches!(material, MpmMaterial::Liquid { .. }) {
                0.0
            } else {
                0.5
            },
            adhesion: material.adhesion(),
            rest: None,
            solver: MpmSolver::Mls,
            values: Vec::new(),
            melting: None,
        }
    }

    /// Grid nodes along each axis of the domain box, with
    /// [`WALL_PAD_CELLS`] more past each closed side.
    pub(crate) fn grid_dims(&self) -> [usize; 3] {
        std::array::from_fn(|a| {
            let n = ((self.domain_max[a] - self.domain_min[a]) / self.cell_size).ceil() as usize;
            n + 1 + self.wall_pad(2 * a) + self.wall_pad(2 * a + 1)
        })
    }

    /// The grid's first node: the domain's corner, moved out by
    /// [`WALL_PAD_CELLS`] past each closed side.
    pub(crate) fn grid_corner(&self) -> Vec3 {
        std::array::from_fn(|a| self.domain_min[a] - (self.wall_pad(2 * a) as f32) * self.cell_size)
    }

    fn wall_pad(&self, side: usize) -> usize {
        if self.open_sides[side] {
            0
        } else {
            WALL_PAD_CELLS
        }
    }
}

/// Cells the grid reaches past a closed side of the domain box. Points
/// stay a cell inside the grid and the nodes nearest its ends are walls,
/// so with this the material stops at the box's face (on a ground plane
/// at the bottom of the box) instead of a cell above it.
pub(crate) const WALL_PAD_CELLS: usize = 1;

fn is_false(v: &bool) -> bool {
    !v
}

fn no_side(open: &[bool; 6]) -> bool {
    open.iter().all(|o| !o)
}

fn default_jitter() -> f32 {
    0.5
}

fn is_default_jitter(v: &f32) -> bool {
    *v == default_jitter()
}

fn default_cfl() -> f32 {
    0.4
}

fn is_default_cfl(v: &f32) -> bool {
    *v == default_cfl()
}

fn is_zero_f32(v: &f32) -> bool {
    *v == 0.0
}

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

fn is_zero_vec(v: &Vec3) -> bool {
    *v == [0.0; 3]
}

/// A material body at the end of one frame: its whole state (a cached
/// frame is also its checkpoint), one entry per point in id order.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MpmFrame {
    pub mpm: MpmId,
    /// Each point's id, its index when it was made (points are never made
    /// or removed during a run yet).
    pub ids: Vec<u32>,
    /// World space.
    pub positions: Vec<Vec3>,
    pub velocities: Vec<Vec3>,
    /// Solver state, needed to resume exactly: each point's velocity
    /// gradient (APIC's affine matrix, columns in order), ...
    pub affine: Vec<[f32; 9]>,
    /// ... its elastic deformation gradient (columns; empty for liquids,
    /// which only keep a volume ratio) ...
    pub deformation: Vec<[f32; 9]>,
    /// ... and one number: snow's plastic volume ratio, a liquid's volume
    /// ratio, 1 for sand, soil and elastic solids.
    pub plastic: Vec<f32>,
    /// With [`MpmDesc::rest`], each point's rest positions, one per layer,
    /// point by point; empty without.
    #[serde(default)]
    pub rest: Vec<Vec3>,
    /// Each rest layer's distortion since it was anchored, in the same
    /// order: [`crate::rest_weight`] turns it into the layer's weight.
    #[serde(default)]
    pub rest_distortion: Vec<f32>,
    /// Each point's simulation values (values.rs). Format 3 of the cache
    /// file's material point chunk.
    #[serde(default)]
    pub values: Values,
}

impl MpmFrame {
    /// Whether the lists agree in length.
    pub(crate) fn is_consistent(&self) -> bool {
        let n = self.ids.len();
        self.positions.len() == n
            && self.velocities.len() == n
            && self.affine.len() == n
            && (self.deformation.is_empty() || self.deformation.len() == n)
            && self.plastic.len() == n
            && self.rest.len() == self.rest_distortion.len()
            && (n == 0 || self.rest.len().is_multiple_of(n))
            && self.values.is_consistent(n)
    }

    /// Rest layers per point (0 without rest positions).
    pub fn rest_layers(&self) -> usize {
        self.rest.len() / self.ids.len().max(1)
    }
}

/// Most material points one body may have.
pub const MAX_MPM_POINTS: usize = 2_000_000;
/// Most grid nodes one body's domain may have: the grid holds 16 bytes a
/// node, so this caps it at 128 MB (allocated while a frame steps).
pub const MAX_MPM_GRID_NODES: usize = 8 * 1024 * 1024;
/// Most lattice places tried when filling a mesh (its bounding box over
/// `spacing`), so a huge mesh with a tiny spacing is refused up front.
pub const MAX_MPM_FILL_TRIES: usize = 4 * MAX_MPM_POINTS;
/// Most substeps a frame may take (fixed or automatic).
pub const MAX_MPM_SUBSTEPS: u32 = 4000;

fn bad<T>(id: u64, what: &str) -> Result<T> {
    Err(PhysicsError::InvalidSetup(format!(
        "material body {id}: {what}"
    )))
}

fn finite(values: &[f32]) -> bool {
    values.iter().all(|v| v.is_finite())
}

/// Checks a material body.
pub(crate) fn validate_mpm(m: &MpmDesc) -> Result<()> {
    let id = m.id.0;
    validate_material(m)?;
    crate::values::validate_given(&m.values, &format!("material body {id}"))?;
    if let Some(rest) = &m.rest {
        rest.validate(&format!("material body {id}"))?;
    }
    if let Some(melting) = &m.melting {
        melting.validate().or_else(|why| bad(id, why))?;
        if matches!(m.material, MpmMaterial::Liquid { .. }) {
            return bad(id, "a liquid can't melt; melting is for solid materials");
        }
        if m.solver != MpmSolver::Mls {
            return bad(id, "melting needs the MLS method");
        }
    }
    if !(finite(&[m.spacing, m.cell_size]) && m.spacing > 0.0 && m.cell_size > 0.0) {
        return bad(id, "spacing and cell size are above 0");
    }
    if m.spacing > m.cell_size {
        return bad(id, "spacing is at most the cell size (about half of it)");
    }
    if !(finite(&m.domain_min) && finite(&m.domain_max))
        || (0..3).any(|a| {
            let pads = (m.wall_pad(2 * a) + m.wall_pad(2 * a + 1)) as f32;
            m.domain_max[a] - m.domain_min[a] + pads * m.cell_size < 5.0 * m.cell_size
        })
    {
        return bad(id, "the domain box needs at least 3 cells along each axis");
    }
    let nodes = m
        .grid_dims()
        .iter()
        .try_fold(1usize, |acc, &n| acc.checked_mul(n));
    if nodes.is_none_or(|n| n > MAX_MPM_GRID_NODES) {
        return bad(
            id,
            &format!("the domain has more than {MAX_MPM_GRID_NODES} grid nodes; use larger cells"),
        );
    }
    if !(0.0..=1.0).contains(&m.jitter) || !(m.cfl > 0.0 && m.cfl <= 1.0) {
        return bad(id, "jitter is 0 to 1, CFL above 0 up to 1");
    }
    if let MpmSolver::PositionBased { iterations } = m.solver
        && !(1..=MAX_PB_ITERATIONS).contains(&iterations)
    {
        return bad(
            id,
            &format!("position-based iterations are 1 to {MAX_PB_ITERATIONS}"),
        );
    }
    if m.substeps > MAX_MPM_SUBSTEPS {
        return bad(
            id,
            &format!("substeps are 0 (automatic) to {MAX_MPM_SUBSTEPS}"),
        );
    }
    if !finite(&m.initial_velocity)
        || !m.gravity_scale.is_finite()
        || !(m.friction >= 0.0 && m.friction.is_finite())
        || !(m.adhesion >= 0.0 && m.adhesion.is_finite())
    {
        return bad(
            id,
            "a velocity, gravity scale, friction or adhesion is out of range",
        );
    }
    validate_source(m)
}

fn validate_material(m: &MpmDesc) -> Result<()> {
    let id = m.id.0;
    if !(m.density > 0.0 && m.density.is_finite()) {
        return bad(id, "density is above 0");
    }
    let solid = !matches!(m.material, MpmMaterial::Liquid { .. });
    if solid
        && !(m.youngs_modulus > 0.0
            && m.youngs_modulus.is_finite()
            && (0.0..0.5).contains(&m.poisson_ratio))
    {
        return bad(
            id,
            "Young's modulus is above 0, Poisson's ratio 0 to under 0.5",
        );
    }
    let angle_ok = |a: f32| (0.0..=89.0).contains(&a);
    let ok = match m.material {
        MpmMaterial::Sand { friction_angle } => angle_ok(friction_angle),
        MpmMaterial::Soil {
            friction_angle,
            cohesion,
        } => angle_ok(friction_angle) && cohesion >= 0.0 && cohesion.is_finite(),
        MpmMaterial::Snow {
            critical_compression,
            critical_stretch,
            hardening,
        } => {
            critical_compression > 0.0
                && critical_compression < 1.0
                && critical_stretch >= 0.0
                && critical_stretch.is_finite()
                && (0.0..=100.0).contains(&hardening)
        }
        MpmMaterial::Liquid {
            bulk_modulus,
            viscosity,
        } => {
            bulk_modulus > 0.0
                && bulk_modulus.is_finite()
                && viscosity >= 0.0
                && viscosity.is_finite()
        }
        MpmMaterial::Elastic => true,
    };
    if !ok {
        return bad(id, "a material setting is out of range");
    }
    Ok(())
}

fn validate_source(m: &MpmDesc) -> Result<()> {
    let id = m.id.0;
    // Past an open side points may start too, as far as the solver follows.
    let reach = |side: usize| match m.open_sides[side] {
        true => GROW_REACH as f32 * m.cell_size,
        false => 0.0,
    };
    let inside = |p: &Vec3| {
        (0..3).all(|a| {
            p[a] >= m.domain_min[a] - reach(2 * a) && p[a] <= m.domain_max[a] + reach(2 * a + 1)
        })
    };
    match &m.source {
        MpmSource::Points { points } => {
            if points.is_empty() {
                return bad(id, "the source has no points");
            }
            if points.len() > MAX_MPM_POINTS {
                return bad(id, &format!("more than {MAX_MPM_POINTS} points"));
            }
            if !points.iter().all(|p| finite(p) && inside(p)) {
                return bad(id, "a point is not a number or outside the domain box");
            }
        }
        MpmSource::Mesh { points, triangles } => {
            let n = points.len();
            if n < 4 || triangles.len() < 4 {
                return bad(
                    id,
                    "the source mesh needs at least 4 points and 4 triangles",
                );
            }
            if triangles.iter().any(|t| {
                t.iter().any(|&v| v as usize >= n) || t[0] == t[1] || t[1] == t[2] || t[0] == t[2]
            }) {
                return bad(id, "the source mesh has a bad triangle");
            }
            if !points.iter().all(|p| finite(p) && inside(p)) {
                return bad(id, "a mesh point is not a number or outside the domain box");
            }
            let tries = crate::mpm_fill::lattice_size(points, m.spacing);
            if tries.is_none_or(|t| t > MAX_MPM_FILL_TRIES) {
                return bad(
                    id,
                    &format!(
                        "filling the mesh would try more than {MAX_MPM_FILL_TRIES} places; use a larger spacing"
                    ),
                );
            }
        }
    }
    Ok(())
}
