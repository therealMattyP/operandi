//! Smoke and fire (stage 9): plain-data descriptions of a smoke domain and
//! its sources, and the per-frame voxels that come back.
//!
//! A smoke domain is a box of air cut into cubic voxels. Sources put
//! density (smoke), heat, fuel and a push into the voxels they cover; hot
//! air rises and dense smoke sinks (buoyancy), the air swirls (vorticity
//! confinement), forces blow it, rigid bodies block it, and fuel above its
//! ignition temperature burns into flame, heat and more smoke. The solver
//! (`smoke_world.rs`) is an Eulerian grid after Stam 1999 ("Stable
//! Fluids") and Fedkiw, Stam and Jensen 2001 ("Visual Simulation of
//! Smoke"), with the burning step of the usual fuel and temperature model
//! (after Nguyen, Fedkiw and Jensen 2002).
//!
//! Units: metres and seconds. Density and fuel are amounts per voxel
//! without a unit (1 is thick smoke); temperature is kelvin above the
//! ambient air. Names and defaults are provisional.

use serde::{Deserialize, Serialize};

use crate::cloth::ClothId;
use crate::error::{PhysicsError, Result};
use crate::flip::FlipId;
use crate::mpm::MpmId;
use crate::particles::ParticleSystemId;
use crate::setup::{BodyId, Pose, Vec3};

/// A smoke domain's identity: core derives it from the item, in the same
/// number space as bodies, particle systems and cloth (a force's body list
/// can name it).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct SmokeId(pub u64);

/// The most voxels the solver works on at once: 16 777 216 (256³). A
/// dense channel of that many is 64 MB, and the solver keeps about twenty
/// of them (velocity, scratch, the pressure solve in f64), so this is
/// about as far as a desktop goes. It bounds the boxes the solver keeps
/// round the smoke (`smoke_islands.rs`) together, and a whole domain
/// whose boxes don't follow the smoke (CFL Number 0).
pub const MAX_VOXELS: u64 = 1 << 24;
/// The most voxels a domain may have when its boxes follow the smoke
/// (CFL Number above 0): 2048³. Only the boxes round the smoke cost
/// memory and time, so a domain can be fine and wide as long as the smoke
/// in it stays within [`MAX_VOXELS`]; a frame that spreads too wide for
/// one dense box is kept in tiles ([`SmokeFrame::tiles`]).
pub const MAX_DOMAIN_VOXELS: u64 = 1 << 33;
/// Voxels along a side of a [`SmokeFrame`]'s tiles (OpenVDB's leaf).
pub const FRAME_TILE: u32 = 8;
/// Voxels in one tile.
pub const FRAME_TILE_VOXELS: usize = (FRAME_TILE * FRAME_TILE * FRAME_TILE) as usize;
/// The most steps the solver may take for one frame.
pub const MAX_SUBSTEPS: u32 = 64;
/// The most pressure iterations a step may ask for.
pub const MAX_PRESSURE_ITERATIONS: u32 = 10_000;

/// What a description that names no step cap means: any number of steps
/// up to the solver's limit, as before the cap.
fn most_substeps() -> u32 {
    MAX_SUBSTEPS
}

fn is_most_substeps(v: &u32) -> bool {
    *v == MAX_SUBSTEPS
}

/// Where a source puts smoke, in its frame's space.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type")]
#[non_exhaustive]
pub enum SmokeShape {
    /// The voxels whose centres are inside this sphere.
    Sphere { radius: f32 },
    /// The voxels whose centres are inside this box (half sizes).
    Box { half_extents: Vec3 },
    /// The voxels whose centres are within `thickness` of these triangles
    /// (a mesh's surface): a shell, not the inside.
    Surface {
        triangles: Vec<[Vec3; 3]>,
        thickness: f32,
    },
    /// The voxels whose centres are within `radius` of any of these points.
    Points { points: Vec<Vec3>, radius: f32 },
}

/// What a source follows through the simulation instead of standing at
/// its own frame: something the same solver steps before the smoke, read
/// as it is in the frame being stepped (`smoke_live.rs`). What isn't in
/// that frame emits nothing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type")]
#[non_exhaustive]
pub enum SmokeFrom {
    /// Every particle of a system: a ball of `radius` times the particle's
    /// own scale around it.
    Particles {
        system: ParticleSystemId,
        radius: f32,
    },
    /// Every point of a material body (sand, snow, soil, slurry): a ball
    /// of `radius` around it.
    Material { mpm: MpmId, radius: f32 },
    /// Every particle of a liquid: a ball of `radius` around it.
    Liquid { flip: FlipId, radius: f32 },
    /// Every particle of a whitewater (spray, foam and bubbles): a ball
    /// of `radius` around it. With `by_value` only the ones a rule marks
    /// emit, so spray can turn into mist.
    Whitewater {
        whitewater: crate::whitewater::WhitewaterId,
        radius: f32,
    },
    /// A cloth as it hangs in that frame: a shell `thickness` around its
    /// triangles.
    Cloth { cloth: ClothId, thickness: f32 },
    /// A rigid body: the source's own `shape` rides it, where its `frame`
    /// is on the body at the start (from the body's start pose).
    Body { body: BodyId },
}

/// One source of smoke, heat and fuel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmokeSource {
    pub shape: SmokeShape,
    /// The source's frame in world space at the start frame.
    pub frame: Pose,
    /// Its frame per whole frame from `track_first_frame`, when animated;
    /// steps blend between frames.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub track: Vec<Pose>,
    #[serde(default)]
    pub track_first_frame: i32,
    /// Density added per second to each voxel it covers.
    pub density: f32,
    /// Kelvin above ambient: the voxels it covers are heated to at least
    /// this.
    pub temperature: f32,
    /// Fuel added per second to each voxel it covers.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub fuel: f32,
    /// m/s in the frame's space that the source blows the air at, inside
    /// it; zero leaves the air alone.
    #[serde(default, skip_serializing_if = "is_zero_vec")]
    pub velocity: Vec3,
    /// It emits during the steps into frames `start..=end`.
    pub start: i32,
    pub end: i32,
    /// What it follows; `None` stands at `frame` or moves along `track`.
    /// On a body, `track` isn't read; with anything else `shape`, `frame`
    /// and `track` aren't, and `velocity` is in world space.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<SmokeFrom>,
    /// How much of the motion of what it follows the air it covers takes
    /// over a frame, 0 to 1; 0 leaves the air alone.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub inherit: f32,
    /// With `from`: a value of what it follows (values.rs) that says how
    /// much each element emits, 0 to 1 (a cloth triangle takes the mean of
    /// its corners). `None` emits from every element alike.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by_value: Option<String>,
}

impl SmokeSource {
    /// A source of this shape at `frame`: 1 density a second, 300 K hot,
    /// no fuel, emitting into every frame.
    pub fn new(shape: SmokeShape, frame: Pose) -> SmokeSource {
        SmokeSource {
            shape,
            frame,
            track: Vec::new(),
            track_first_frame: 0,
            density: 1.0,
            temperature: 300.0,
            fuel: 0.0,
            velocity: [0.0; 3],
            start: i32::MIN,
            end: i32::MAX,
            from: None,
            inherit: 0.0,
            by_value: None,
        }
    }
}

/// The most gas a unit of fuel may make: past it a step's swelling
/// outruns the pressure solve on any grid.
pub const MAX_EXPANSION: f32 = 50.0;

/// The longest a fire's flame may last, in seconds: past a few seconds it
/// is no longer a flame but glowing smoke.
pub const MAX_FLAME_LIFE: f32 = 10.0;

/// The fastest a flame may creep into the fuel next to it, in m/s: past a
/// few metres a second a front is a blast, not a flame, and above one
/// voxel a step it can't go faster anyway.
pub const MAX_FLAME_SPEED: f32 = 20.0;

/// How fuel burns (Nguyen, Fedkiw and Jensen 2002, simplified): in a voxel
/// at or above the ignition temperature, fuel burns at `burn_rate` (as
/// [`BurnMode`] says); each unit burned heats the voxel by `heat` and
/// leaves `smoke` density. The
/// flame channel is the fuel burning per second. Burning gas expands
/// (Nguyen, Fedkiw and Jensen's flame front): each unit of fuel burned a
/// second makes `expansion` m³ of gas per m³ of the voxel a second, which
/// the pressure projection pushes outward, so a fireball swells and its
/// edge folds. Burning takes air: with a `rich_limit`, fuel that thick
/// has none left and burns only where the air mixes into it, so the flame
/// is a thin sheet around the fuel, as in a real flame. With a
/// `flame_life` the flame outlasts the burning: the air carries it on and
/// it fades over that many seconds, so a thin burning sheet shows as the
/// tongues and folds of a flame. With a `flame_speed` the flame creeps into
/// cold fuel next to it at that speed (`smoke_flame_speed.rs`), so a flame
/// lit at one end of a layer of gas runs along it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FireSettings {
    /// Kelvin above ambient.
    pub ignition_temperature: f32,
    /// Fuel burned per second in a voxel hot enough.
    pub burn_rate: f32,
    /// Kelvin gained per unit of fuel burned.
    pub heat: f32,
    /// Density made per unit of fuel burned.
    pub smoke: f32,
    /// Gas made per unit of fuel burned (1/s of divergence per unit of
    /// fuel burning a second); 0 burns without swelling.
    #[serde(default)]
    pub expansion: f32,
    /// What `burn_rate` means. Unset in setups from before it: fixed.
    #[serde(default, skip_serializing_if = "BurnMode::is_fixed")]
    pub burn: BurnMode,
    /// Fuel this thick has no air left to burn with; the air left falls
    /// in a straight line from all of it at no fuel. 0: fuel burns
    /// wherever it is hot enough, as in setups from before it.
    #[serde(default, skip_serializing_if = "no_rich_limit")]
    pub rich_limit: f32,
    /// Seconds the flame lasts once made: the air carries it on and it
    /// fades to a third (1/e) in that time. 0: the flame is only where
    /// fuel burns in the step, as in setups from before it.
    #[serde(default, skip_serializing_if = "no_rich_limit")]
    pub flame_life: f32,
    /// How fast the flame creeps into cold fuel next to it, m/s (0 to
    /// [`MAX_FLAME_SPEED`]). 0: fuel catches only where the air carries
    /// heat to it, as in setups from before it.
    #[serde(default, skip_serializing_if = "no_rich_limit")]
    pub flame_speed: f32,
}

/// Whether a setting is off (0), so it isn't written and older setups
/// read and hash unchanged.
fn no_rich_limit(v: &f32) -> bool {
    *v == 0.0
}

impl FireSettings {
    /// How much of the flame is left after `h` seconds, when the flame
    /// lasts (`flame_life`); `None` when it is only the step's burning.
    pub(crate) fn flame_kept(&self, h: f32) -> Option<f32> {
        (self.flame_life > 0.0).then(|| (-h / self.flame_life).exp())
    }

    /// The share of a voxel's burning that its air allows, 0 to 1.
    pub(crate) fn air(&self, fuel: f32) -> f32 {
        if self.rich_limit > 0.0 {
            (1.0 - fuel / self.rich_limit).max(0.0)
        } else {
            1.0
        }
    }
}

/// What a fire's `burn_rate` means.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BurnMode {
    /// `burn_rate` units of fuel a second until none is left, however much
    /// there is. A source that adds less fuel than that burns all of it
    /// where it starts, so the fire is a glowing ball.
    #[default]
    Fixed,
    /// `burn_rate` is the share of a voxel's fuel that burns a second:
    /// rich fuel burns hard, and what is left fades as the air carries it
    /// on, so the flame trails off its source and dims towards its tip.
    Proportional,
}

impl BurnMode {
    pub fn is_fixed(&self) -> bool {
        *self == BurnMode::Fixed
    }

    /// The fuel burned in `h` seconds from `fuel` at `rate`.
    pub(crate) fn burned(self, fuel: f32, rate: f32, h: f32) -> f32 {
        match self {
            BurnMode::Fixed => fuel.min(rate * h),
            // Exact over the step, however long: e^(-rate·h) of it is left.
            BurnMode::Proportional => fuel * -(-rate * h).exp_m1(),
        }
    }
}

impl Default for FireSettings {
    fn default() -> Self {
        FireSettings {
            ignition_temperature: 150.0,
            burn_rate: 2.0,
            heat: 400.0,
            smoke: 0.5,
            expansion: 0.0,
            burn: BurnMode::Fixed,
            rich_limit: 0.0,
            flame_life: 0.0,
            flame_speed: 0.0,
        }
    }
}

/// How the air's velocity is carried along each step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SmokeAdvection {
    /// MacCormack advection, then the pressure projection.
    #[default]
    MacCormack,
    /// Advection-reflection (Zehnder, Narain and Thomaszewski 2018): half
    /// a step, a projection, the velocity reflected about the projected
    /// one, the second half and a second projection. Keeps much more of
    /// the swirling motion for a second pressure solve per step.
    Reflection,
}

/// One smoke domain: an axis-aligned box of voxels in world space.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmokeDesc {
    pub id: SmokeId,
    /// The domain's corners in world space. The far corner is moved out to
    /// a whole number of voxels.
    pub domain_min: Vec3,
    pub domain_max: Vec3,
    /// Metres along each voxel's side.
    pub voxel_size: f32,
    pub sources: Vec<SmokeSource>,
    /// m/s² per unit of density that smoke sinks (against "up", which is
    /// against gravity, or +Y without gravity). Smoke itself has no weight
    /// otherwise.
    pub density_weight: f32,
    /// m/s² per kelvin that hot air rises.
    pub heat_lift: f32,
    /// Share of density and of heat lost per second (0: kept).
    pub density_dissipation: f32,
    pub temperature_dissipation: f32,
    /// Vorticity confinement (Fedkiw et al. 2001): how much small swirls
    /// lost to the grid are put back, 0 for none.
    pub vorticity: f32,
    /// Fuel burns when this is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fire: Option<FireSettings>,
    /// Rigid bodies, cloth, particles, material points and liquid block
    /// and push the air (`smoke_matter.rs`; one way: smoke doesn't push
    /// them).
    pub collide: bool,
    /// The domain has no far end: past its open sides the smoke goes on and
    /// the boxes the solver works in follow it (`smoke_islands.rs`); closed
    /// walls stay where they are. It stops growing where the boxes round
    /// the smoke would together pass [`MAX_VOXELS`].
    #[serde(default, skip_serializing_if = "is_false")]
    pub grow: bool,
    /// Which domain walls are closed (air can't pass), in the order −X,
    /// +X, −Y, +Y, −Z, +Z; the others are open (smoke leaves through them).
    #[serde(default, skip_serializing_if = "all_open")]
    pub closed_walls: [bool; 6],
    /// The fewest steps per frame.
    pub substeps: u32,
    /// More steps when the air moves fast: a step moves nothing further
    /// than this many voxels (the CFL number); 0 keeps `substeps`.
    pub cfl: f32,
    /// The most steps `cfl` may ask for in a frame, so fast air costs at
    /// most this many pressure solves; past it a step moves further than
    /// `cfl` voxels.
    #[serde(default = "most_substeps", skip_serializing_if = "is_most_substeps")]
    pub max_substeps: u32,
    /// The pressure solve stops after this many iterations, or once its
    /// residual is below `pressure_tolerance` of where it started.
    pub pressure_iterations: u32,
    pub pressure_tolerance: f32,
    /// Also hand back the air's velocity per voxel.
    #[serde(default, skip_serializing_if = "is_false")]
    pub output_velocity: bool,
    /// MacCormack (the default) or advection-reflection.
    #[serde(default, skip_serializing_if = "is_maccormack")]
    pub advection: SmokeAdvection,
}

impl SmokeDesc {
    /// A domain from `min` to `max` with voxels of `voxel_size` and the
    /// provisional defaults: rising hot smoke that fades slowly, a little
    /// swirl, open walls, colliding with bodies.
    pub fn new(id: SmokeId, min: Vec3, max: Vec3, voxel_size: f32) -> SmokeDesc {
        SmokeDesc {
            id,
            domain_min: min,
            domain_max: max,
            voxel_size,
            sources: Vec::new(),
            density_weight: 0.5,
            heat_lift: 0.034,
            density_dissipation: 0.0,
            temperature_dissipation: 0.5,
            vorticity: 0.3,
            fire: None,
            collide: true,
            grow: false,
            closed_walls: [false; 6],
            substeps: 1,
            cfl: 2.0,
            max_substeps: MAX_SUBSTEPS,
            pressure_iterations: 200,
            pressure_tolerance: 1.0e-4,
            output_velocity: false,
            advection: SmokeAdvection::MacCormack,
        }
    }

    /// The lattice the solver counts voxels on: the domain's own, or for a
    /// domain that grows one that reaches [`GROW_REACH`] voxels further on
    /// every open side (the domain's voxels stay where they are). Nothing
    /// is kept for the voxels, so its size costs nothing.
    pub(crate) fn lattice(&self) -> Option<crate::smoke_advect::Dims> {
        let dims = self.dims()?;
        Some(reaching(
            crate::smoke_advect::Dims {
                n: dims,
                dx: self.voxel_size,
                origin: self.domain_min,
            },
            self.closed_walls,
            if self.grow { GROW_REACH } else { 0 },
        ))
    }

    /// The most voxels this domain may have: [`MAX_DOMAIN_VOXELS`] when its
    /// boxes follow the smoke, else [`MAX_VOXELS`].
    pub fn max_voxels(&self) -> u64 {
        if self.cfl > 0.0 {
            MAX_DOMAIN_VOXELS
        } else {
            MAX_VOXELS
        }
    }

    /// Voxels along x, y and z, or `None` when the domain is empty, the
    /// voxel size isn't positive, or the grid is past [`Self::max_voxels`].
    pub fn dims(&self) -> Option<[usize; 3]> {
        let size = self.voxel_size;
        if !(size > 0.0 && size.is_finite()) {
            return None;
        }
        let mut dims = [0usize; 3];
        let mut total: u64 = 1;
        for (a, dim) in dims.iter_mut().enumerate() {
            let span = self.domain_max[a] - self.domain_min[a];
            if !(span > 0.0 && span.is_finite()) || !self.domain_min[a].is_finite() {
                return None;
            }
            let n = (span / size).ceil().max(1.0);
            if n > self.max_voxels() as f32 {
                return None;
            }
            *dim = n as usize;
            total = total.checked_mul(n as u64)?;
        }
        (total <= self.max_voxels()).then_some(dims)
    }
}

/// How many voxels past an open side a growing domain may reach: far
/// enough not to matter (over 100 m at 5 cm), near enough that positions
/// counted from the far corner stay exact to a thousandth of a voxel.
pub(crate) const GROW_REACH: usize = 2048;

/// Grid `d` with `reach` more voxels on every side that isn't `closed`.
pub(crate) fn reaching(
    d: crate::smoke_advect::Dims,
    closed: [bool; 6],
    reach: usize,
) -> crate::smoke_advect::Dims {
    let mut out = d;
    for a in 0..3 {
        if !closed[2 * a] {
            out.n[a] += reach;
            out.origin[a] -= reach as f32 * d.dx;
        }
        if !closed[2 * a + 1] {
            out.n[a] += reach;
        }
    }
    out
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

fn is_zero_vec(v: &Vec3) -> bool {
    *v == [0.0; 3]
}

fn is_maccormack(v: &SmokeAdvection) -> bool {
    *v == SmokeAdvection::MacCormack
}

fn is_false(v: &bool) -> bool {
    !*v
}

fn all_open(walls: &[bool; 6]) -> bool {
    walls.iter().all(|w| !w)
}

/// A channel of a [`SmokeFrame`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SmokeChannel {
    Density,
    Temperature,
    Fuel,
    Flame,
}

/// A smoke domain at the end of one frame. Only the box around the voxels
/// with anything in them is kept (`active_min..active_max`, voxel indices,
/// the far end excluded); the channels are dense over that box, x fastest,
/// then y, then z. Everything outside it is zero.
///
/// When that box would hold more than [`MAX_VOXELS`] (smoke spread wide in
/// a fine domain), the frame is kept in tiles instead: [`Self::tiles`]
/// lists the [`FRAME_TILE`]³ tiles with anything in them, and each channel
/// holds [`FRAME_TILE_VOXELS`] values per tile, tile after tile, x fastest
/// within one. The box is still the one around them all.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SmokeFrame {
    pub smoke: SmokeId,
    /// Voxels along x, y and z of the whole domain.
    pub dims: [u32; 3],
    /// The domain's near corner (the corner of voxel 0, 0, 0), world space.
    pub origin: Vec3,
    pub voxel_size: f32,
    pub active_min: [u32; 3],
    pub active_max: [u32; 3],
    pub density: Vec<f32>,
    /// Kelvin above ambient.
    pub temperature: Vec<f32>,
    pub fuel: Vec<f32>,
    /// Fuel burning per second (0 where nothing burns), or with a fire's
    /// `flame_life` the flame that lasts on after it.
    pub flame: Vec<f32>,
    /// The air's velocity at each voxel's centre, m/s; only when the
    /// domain asks for it (`SmokeDesc::output_velocity`). A tiled frame
    /// keeps it in its tiles only, where there is smoke.
    #[serde(default)]
    pub velocity: Vec<Vec3>,
    /// A tiled frame's tiles, each by its near voxel (a multiple of
    /// [`FRAME_TILE`] on every axis), in voxel order (z slowest); empty
    /// for a frame dense over its box.
    #[serde(default)]
    pub tiles: Vec<[u32; 3]>,
}

impl SmokeFrame {
    /// Whether the frame is kept in tiles, not dense over its box.
    pub fn is_tiled(&self) -> bool {
        !self.tiles.is_empty()
    }

    /// Voxels each channel holds: one per active voxel, or per tile voxel.
    fn stored_len(&self) -> usize {
        if self.is_tiled() {
            self.tiles.len() * FRAME_TILE_VOXELS
        } else {
            self.active_len()
        }
    }

    /// Voxels along each side of the active box.
    pub fn active_dims(&self) -> [u32; 3] {
        [0, 1, 2].map(|a| self.active_max[a].saturating_sub(self.active_min[a]))
    }

    /// How many voxels the active box holds.
    pub fn active_len(&self) -> usize {
        self.active_dims().iter().map(|&n| n as usize).product()
    }

    /// Whether every channel has one value per active (or tile) voxel,
    /// and the tiles are on the tile lattice, inside the box and in order.
    pub(crate) fn is_consistent(&self) -> bool {
        let n = self.stored_len();
        let tiles_fit = self.tiles.iter().all(|t| {
            (0..3).all(|a| {
                t[a] % FRAME_TILE == 0
                    && t[a] + FRAME_TILE > self.active_min[a]
                    && t[a] < self.active_max[a]
            })
        }) && self
            .tiles
            .windows(2)
            .all(|w| tile_order(w[0]) < tile_order(w[1]));
        [&self.density, &self.temperature, &self.fuel, &self.flame]
            .iter()
            .all(|c| c.len() == n)
            && (self.velocity.is_empty() || self.velocity.len() == n)
            && (0..3).all(|a| {
                self.active_min[a] <= self.active_max[a] && self.active_max[a] <= self.dims[a]
            })
            && tiles_fit
    }

    /// The values of one channel over the active box, or tile after tile
    /// for a tiled frame.
    pub fn channel(&self, channel: SmokeChannel) -> &[f32] {
        match channel {
            SmokeChannel::Density => &self.density,
            SmokeChannel::Temperature => &self.temperature,
            SmokeChannel::Fuel => &self.fuel,
            SmokeChannel::Flame => &self.flame,
        }
    }

    /// A voxel's value (zero outside the active box or the domain).
    pub fn value(&self, channel: SmokeChannel, voxel: [u32; 3]) -> f32 {
        self.active_index(voxel)
            .map_or(0.0, |i| self.channel(channel)[i])
    }

    /// A voxel's air velocity, m/s: zero outside the active box, the
    /// tiles or the domain, or when the frame has no velocities.
    pub fn velocity_at(&self, voxel: [u32; 3]) -> Vec3 {
        (self.active_index(voxel))
            .and_then(|i| self.velocity.get(i).copied())
            .unwrap_or_default()
    }

    fn active_index(&self, voxel: [u32; 3]) -> Option<usize> {
        let d = self.active_dims();
        let mut local = [0usize; 3];
        for a in 0..3 {
            if voxel[a] < self.active_min[a] || voxel[a] >= self.active_max[a] {
                return None;
            }
            local[a] = (voxel[a] - self.active_min[a]) as usize;
        }
        if self.is_tiled() {
            let near = voxel.map(|v| v - v % FRAME_TILE);
            let tile = (self.tiles)
                .binary_search_by_key(&tile_order(near), |t| tile_order(*t))
                .ok()?;
            return Some(tile * FRAME_TILE_VOXELS + in_tile(voxel));
        }
        Some(local[0] + d[0] as usize * (local[1] + d[1] as usize * local[2]))
    }

    /// The world position of a voxel's centre.
    pub fn voxel_centre(&self, voxel: [u32; 3]) -> Vec3 {
        [0, 1, 2].map(|a| self.origin[a] + (voxel[a] as f32 + 0.5) * self.voxel_size)
    }

    /// Every voxel of a channel that isn't zero, with its index in the
    /// whole domain: x fastest over the box, or tile after tile.
    pub fn voxels(&self, channel: SmokeChannel) -> impl Iterator<Item = ([u32; 3], f32)> + '_ {
        let d = self.active_dims();
        let min = self.active_min;
        self.channel(channel)
            .iter()
            .enumerate()
            .filter(|(_, v)| **v != 0.0)
            .map(move |(i, &v)| (self.voxel_at(i, d, min), v))
    }

    /// The voxel stored at `i` of a channel.
    fn voxel_at(&self, i: usize, d: [u32; 3], min: [u32; 3]) -> [u32; 3] {
        let (i, d, near) = if self.is_tiled() {
            let t = FRAME_TILE;
            (
                i % FRAME_TILE_VOXELS,
                [t; 3],
                self.tiles[i / FRAME_TILE_VOXELS],
            )
        } else {
            (i, d, min)
        };
        let i = i as u32;
        let x = i % d[0];
        let y = (i / d[0]) % d[1];
        let z = i / (d[0] * d[1]);
        [near[0] + x, near[1] + y, near[2] + z]
    }

    /// The sum of a channel over the domain.
    pub fn total(&self, channel: SmokeChannel) -> f64 {
        self.channel(channel).iter().map(|&v| f64::from(v)).sum()
    }
}

/// A tile's place in voxel order (z slowest, x fastest).
pub(crate) fn tile_order(near: [u32; 3]) -> [u32; 3] {
    [near[2], near[1], near[0]]
}

/// Where `voxel` sits in its tile's values, x fastest.
pub(crate) fn in_tile(voxel: [u32; 3]) -> usize {
    let [x, y, z] = voxel.map(|v| (v % FRAME_TILE) as usize);
    let t = FRAME_TILE as usize;
    x + t * (y + t * z)
}

fn bad<T>(message: String) -> Result<T> {
    Err(PhysicsError::InvalidSetup(message))
}

/// Checks a smoke domain.
pub(crate) fn validate_smoke(s: &SmokeDesc, pose_ok: impl Fn(&Pose) -> bool) -> Result<()> {
    let id = s.id.0;
    if !(s.voxel_size > 0.0 && s.voxel_size.is_finite()) {
        return bad(format!("smoke {id}: the voxel size must be above 0"));
    }
    let corners_ok = (0..3).all(|a| {
        s.domain_min[a].is_finite()
            && s.domain_max[a].is_finite()
            && s.domain_max[a] > s.domain_min[a]
    });
    if !corners_ok {
        return bad(format!("smoke {id}: the domain is empty or not finite"));
    }
    if s.dims().is_none() {
        return bad(format!(
            "smoke {id}: the domain has more than {} voxels; use bigger voxels",
            s.max_voxels()
        ));
    }
    let numbers = [
        s.density_weight,
        s.heat_lift,
        s.density_dissipation,
        s.temperature_dissipation,
        s.vorticity,
        s.cfl,
        s.pressure_tolerance,
    ];
    if !numbers.iter().all(|v| v.is_finite())
        || [
            s.density_dissipation,
            s.temperature_dissipation,
            s.vorticity,
            s.cfl,
        ]
        .iter()
        .any(|&v| v < 0.0)
        || s.pressure_tolerance <= 0.0
    {
        return bad(format!("smoke {id} has a setting out of range"));
    }
    if s.substeps == 0 || s.substeps > MAX_SUBSTEPS {
        return bad(format!("smoke {id}: substeps are 1 to {MAX_SUBSTEPS}"));
    }
    if s.max_substeps < s.substeps || s.max_substeps > MAX_SUBSTEPS {
        return bad(format!(
            "smoke {id}: max substeps are substeps to {MAX_SUBSTEPS}"
        ));
    }
    if s.pressure_iterations == 0 || s.pressure_iterations > MAX_PRESSURE_ITERATIONS {
        return bad(format!(
            "smoke {id}: pressure iterations are 1 to {MAX_PRESSURE_ITERATIONS}"
        ));
    }
    if let Some(f) = s.fire {
        let values = [
            f.ignition_temperature,
            f.burn_rate,
            f.heat,
            f.smoke,
            f.expansion,
            f.rich_limit,
            f.flame_life,
            f.flame_speed,
        ];
        if !values.iter().all(|v| v.is_finite())
            || f.burn_rate <= 0.0
            || f.heat < 0.0
            || f.smoke < 0.0
            || !(0.0..=MAX_EXPANSION).contains(&f.expansion)
            || f.rich_limit < 0.0
            || !(0.0..=MAX_FLAME_LIFE).contains(&f.flame_life)
            || !(0.0..=MAX_FLAME_SPEED).contains(&f.flame_speed)
        {
            return bad(format!("smoke {id} has a fire setting out of range"));
        }
    }
    for (n, source) in s.sources.iter().enumerate() {
        validate_source(id, n, source, &pose_ok)?;
    }
    Ok(())
}

fn validate_source(
    id: u64,
    n: usize,
    s: &SmokeSource,
    pose_ok: &impl Fn(&Pose) -> bool,
) -> Result<()> {
    let positive = |v: f32| v > 0.0 && v.is_finite();
    let size = match &s.from {
        None | Some(SmokeFrom::Body { .. }) => None,
        Some(SmokeFrom::Particles { radius, .. })
        | Some(SmokeFrom::Material { radius, .. })
        | Some(SmokeFrom::Liquid { radius, .. })
        | Some(SmokeFrom::Whitewater { radius, .. }) => Some(*radius),
        Some(SmokeFrom::Cloth { thickness, .. }) => Some(*thickness),
    };
    if size.is_some_and(|size| !positive(size)) {
        return bad(format!(
            "smoke {id}, source {n}: the size around what it follows is above 0"
        ));
    }
    if !(0.0..=1.0).contains(&s.inherit) {
        return bad(format!(
            "smoke {id}, source {n}: it takes 0 to 1 of the motion it follows"
        ));
    }
    // What it follows gives the shape; its own isn't read.
    let shape_ok = size.is_some()
        || match &s.shape {
            SmokeShape::Sphere { radius } => positive(*radius),
            SmokeShape::Box { half_extents } => half_extents.iter().all(|&h| positive(h)),
            SmokeShape::Surface {
                triangles,
                thickness,
            } => {
                !triangles.is_empty()
                    && positive(*thickness)
                    && triangles.iter().flatten().flatten().all(|v| v.is_finite())
            }
            SmokeShape::Points { points, radius } => {
                !points.is_empty()
                    && positive(*radius)
                    && points.iter().flatten().all(|v| v.is_finite())
            }
        };
    if !shape_ok {
        return bad(format!("smoke {id}, source {n}: its shape is empty or bad"));
    }
    if !pose_ok(&s.frame) || s.track.iter().any(|p| !pose_ok(p)) {
        return bad(format!("smoke {id}, source {n} has a bad frame"));
    }
    let amounts = [s.density, s.temperature, s.fuel];
    if !amounts.iter().chain(&s.velocity).all(|v| v.is_finite()) || s.density < 0.0 || s.fuel < 0.0
    {
        return bad(format!(
            "smoke {id}, source {n}: density and fuel are 0 or more, all finite"
        ));
    }
    if s.end < s.start {
        return bad(format!("smoke {id}, source {n} ends before it starts"));
    }
    Ok(())
}
