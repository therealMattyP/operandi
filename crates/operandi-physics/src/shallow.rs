//! Shallow water: a height field of water over any ground, for puddles,
//! ponds, rivers, floods, ripples and wakes. Water flows downhill, pools,
//! runs dry and floods again; bodies push it aside and float on it.
//!
//! The water is a depth per cell of a grid seen from above (Y up) with a
//! velocity on every cell face, stepped with the shallow water equations
//! on that staggered grid. The scheme follows Stelling and Duinmeijer
//! 2003 ("A staggered conservative scheme for every Froude number in
//! rapidly varied shallow water flows"), as Jeschke and Wojtan 2023
//! ("Generalizing Shallow Water Simulations with Dispersive Surface
//! Waves", SIGGRAPH) use it for graphics: depths move by upwind fluxes
//! that never take more water out of a cell than it holds, so cells run
//! dry and wet again without losing or making water, and the surface
//! gradient moves the faces. Written fresh from the papers
//! (`shallow_grid.rs`).
//!
//! The ground is whatever the setup's static bodies are (a terrain mesh,
//! boxes, a bowl): straight down from the top of the domain, the first
//! collider met is the bed (`shallow_bed.rs`). Kinematic and dynamic
//! bodies stand in the water: what of them is under the surface pushes it
//! up, so a moving body makes waves and a wake; with `push_bodies` the
//! water lifts, drags and turns the dynamic ones back
//! (`shallow_bodies.rs`).
//!
//! Not there yet: the dispersive surface waves of Jeschke and Wojtan (the
//! fine ripples that the depth-averaged equations can't carry), ground
//! that moves, overhangs (a bridge over the water is solid down to the
//! bed), particles and FLIP liquid falling into the water, and the
//! graphics card. All names are provisional.

use serde::{Deserialize, Serialize};

use crate::setup::{BodyId, Vec3};

/// Names one shallow water domain of a setup.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct ShallowId(pub u64);

/// The most cells a domain may have (2048 × 2048).
pub const MAX_SHALLOW_CELLS: u64 = 1 << 22;

/// Water put in at the start: everywhere in the rectangle (X and Z, world
/// metres) where the ground is below `level`, up to `level`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShallowFill {
    pub min: [f32; 2],
    pub max: [f32; 2],
    /// The water's surface height, metres.
    pub level: f32,
    /// Its starting velocity along X and Z, m/s.
    #[serde(default)]
    pub velocity: [f32; 2],
}

/// Water coming in (or, with a negative rate, going out) over a disc seen
/// from above: a hose, a spring, a drain.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShallowSource {
    /// Its centre; only X and Z count.
    pub position: Vec3,
    pub radius: f32,
    /// m³ a second. A drain takes no more than is there.
    pub rate: f32,
    /// The velocity the water it brings in has, along X and Z, m/s.
    #[serde(default)]
    pub velocity: [f32; 2],
    /// The frames it runs in, both included; always without.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frames: Option<[i32; 2]>,
    /// Its centre per frame from `track_first` on, when it moves (core
    /// evaluates it); held at either end.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub track: Vec<Vec3>,
    #[serde(default)]
    pub track_first: i32,
    /// The body it rides on, with its centre in the body's frame
    /// (`offset`): it then pours wherever the body is, and `track` is
    /// left unread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<BodyId>,
    #[serde(default)]
    pub offset: Vec3,
}

impl ShallowSource {
    /// Its centre in `frame`.
    pub fn centre_at(&self, frame: i32) -> Vec3 {
        let Some(last) = self.track.len().checked_sub(1) else {
            return self.position;
        };
        let i = (i64::from(frame) - i64::from(self.track_first)).clamp(0, last as i64);
        self.track[i as usize]
    }

    /// Whether it runs in `frame`.
    pub fn runs_in(&self, frame: i32) -> bool {
        self.frames.is_none_or(|[a, b]| (a..=b).contains(&frame))
    }
}

/// Which sides of the domain let water out. Closed sides are walls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShallowSides {
    #[serde(default)]
    pub min_x: bool,
    #[serde(default)]
    pub max_x: bool,
    #[serde(default)]
    pub min_z: bool,
    #[serde(default)]
    pub max_z: bool,
}

/// One shallow water domain.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShallowDesc {
    pub id: ShallowId,
    /// The domain: a box in world space. Its X and Z span the grid; the
    /// ground is looked for from its top down, and where there is none
    /// its bottom is the bed.
    pub min: Vec3,
    pub max: Vec3,
    /// The side of a cell, metres.
    pub cell_size: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fills: Vec<ShallowFill>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<ShallowSource>,
    /// Rain over the whole domain, metres of water a second.
    #[serde(default)]
    pub rain: f32,
    /// Water the ground soaks up or that dries off, metres a second, from
    /// every wet cell.
    #[serde(default)]
    pub soak: f32,
    #[serde(default)]
    pub open_sides: ShallowSides,
    /// Manning's roughness of the ground, s/m^(1/3): about 0.01 for
    /// glass or concrete, 0.03 for earth, 0.1 for brush. It slows thin
    /// water much more than deep water.
    pub roughness: f32,
    /// Times the setup's gravity.
    pub gravity_scale: f32,
    /// kg/m³, for what the water does to bodies.
    pub density: f32,
    /// The static bodies that make the ground; empty: all of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ground: Vec<BodyId>,
    /// Whether kinematic, dynamic and non-ground static bodies push the
    /// water aside.
    pub displace: bool,
    /// Whether the water lifts, drags and turns the dynamic bodies back.
    pub push_bodies: bool,
    /// How strongly water and a body in it pull each other's velocity
    /// together, per second (1 / time to match).
    pub drag: f32,
    /// The longest step as a share of the time a wave takes to cross a
    /// cell; below 1 the scheme is stable.
    pub cfl: f32,
    /// The most steps a frame may take.
    pub max_substeps: u32,
    /// How foam fades (`foam_field.rs`). Foam is made where the water
    /// runs faster than its waves (Froude number above 1: rapids, jumps,
    /// the spill of a weir) and rides on the surface.
    #[serde(default)]
    pub foam: crate::foam_field::FoamSettings,
}

impl ShallowDesc {
    /// A domain over `min`..`max` in cells of `cell_size`, with the usual
    /// settings and no water.
    pub fn new(id: ShallowId, min: Vec3, max: Vec3, cell_size: f32) -> ShallowDesc {
        ShallowDesc {
            id,
            min,
            max,
            cell_size,
            fills: Vec::new(),
            sources: Vec::new(),
            rain: 0.0,
            soak: 0.0,
            open_sides: ShallowSides::default(),
            roughness: 0.02,
            gravity_scale: 1.0,
            density: 1000.0,
            ground: Vec::new(),
            displace: true,
            push_bodies: true,
            drag: 5.0,
            cfl: 0.5,
            max_substeps: 64,
            foam: crate::foam_field::FoamSettings::default(),
        }
    }

    /// The grid's cells along X and Z.
    pub fn cells(&self) -> (usize, usize) {
        let along = |a: usize| {
            ((self.max[a] - self.min[a]) / self.cell_size)
                .round()
                .max(1.0)
        };
        (along(0) as usize, along(2) as usize)
    }

    /// What is wrong with it, if anything.
    pub(crate) fn problem(&self) -> Option<String> {
        let finite = |v: &[f32]| v.iter().all(|x| x.is_finite());
        if !finite(&self.min) || !finite(&self.max) || (0..3).any(|a| self.max[a] <= self.min[a]) {
            return Some("the domain must be a box with some size on every axis".to_owned());
        }
        if !(self.cell_size.is_finite() && self.cell_size > 0.0) {
            return Some("the cell size must be more than 0".to_owned());
        }
        let (nx, nz) = self.cells();
        if (nx as u64) * (nz as u64) > MAX_SHALLOW_CELLS {
            return Some(format!(
                "{nx} × {nz} cells is more than the {MAX_SHALLOW_CELLS} a domain may have"
            ));
        }
        let at_least = |name: &str, v: f32, low: f32| {
            (!(v.is_finite() && v >= low)).then(|| format!("{name} must be {low} or more"))
        };
        at_least("the rain", self.rain, 0.0)
            .or_else(|| at_least("the soak", self.soak, 0.0))
            .or_else(|| at_least("the roughness", self.roughness, 0.0))
            .or_else(|| at_least("the drag", self.drag, 0.0))
            .or_else(|| {
                (!(self.density.is_finite() && self.density > 0.0))
                    .then(|| "the density must be more than 0".to_owned())
            })
            .or_else(|| {
                (!self.gravity_scale.is_finite())
                    .then(|| "the gravity scale must be a number".to_owned())
            })
            .or_else(|| {
                (!(self.cfl.is_finite() && self.cfl > 0.0 && self.cfl <= 1.0))
                    .then(|| "the CFL number must be more than 0 and at most 1".to_owned())
            })
            .or_else(|| (self.max_substeps == 0).then(|| "at least one step a frame".to_owned()))
            .or_else(|| self.fills.iter().find_map(fill_problem))
            .or_else(|| self.sources.iter().find_map(source_problem))
    }
}

fn fill_problem(f: &ShallowFill) -> Option<String> {
    let fine = f
        .min
        .iter()
        .chain(&f.max)
        .chain(&f.velocity)
        .all(|v| v.is_finite())
        && f.level.is_finite();
    (!fine).then(|| "a fill must have numbers for its rectangle, level and velocity".to_owned())
}

fn source_problem(s: &ShallowSource) -> Option<String> {
    let fine = s.position.iter().chain(&s.velocity).all(|v| v.is_finite())
        && s.track.iter().flatten().all(|v| v.is_finite())
        && s.rate.is_finite()
        && s.radius.is_finite()
        && s.radius > 0.0;
    (!fine).then(|| "a source must have a radius above 0 and numbers for the rest".to_owned())
}

/// A domain's water at the end of a frame: its whole state (the next frame
/// is stepped from it, the bodies and the ground) and what is shown.
///
/// Cell `(i, j)` is at `i + j * nx`; its centre is at X `min_x + (i + ½)
/// cell`, Z likewise. X face `i` (between cells `i - 1` and `i`) of row
/// `j` is at `i + j * (nx + 1)`, Z face `j` of column `i` at `i + j * nx`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ShallowFrame {
    pub id: ShallowId,
    pub nx: u32,
    pub nz: u32,
    /// The X and Z of the grid's corner, and the side of a cell.
    pub corner: [f32; 2],
    pub cell: f32,
    /// Water depth per cell, metres.
    pub depth: Vec<f32>,
    /// The water's surface height per cell: ground plus depth plus what
    /// bodies in it push up. Over dry ground it is the ground.
    pub surface: Vec<f32>,
    /// Velocity along X on the X faces and along Z on the Z faces, m/s.
    pub u: Vec<f32>,
    pub w: Vec<f32>,
    /// Foam per cell, 0 to 1.
    #[serde(default)]
    pub foam: Vec<f32>,
    /// How far bodies push the surface up per cell (part of `surface`):
    /// above 0 where a body sits in the water. Empty: nowhere.
    #[serde(default)]
    pub lift: Vec<f32>,
}

impl ShallowFrame {
    /// All the water there is, m³.
    pub fn volume(&self) -> f64 {
        let area = f64::from(self.cell) * f64::from(self.cell);
        self.depth.iter().map(|&h| f64::from(h)).sum::<f64>() * area
    }

    /// The cell `(x, z)` is over, if it is in the grid.
    pub fn cell_at(&self, x: f32, z: f32) -> Option<usize> {
        let i = ((x - self.corner[0]) / self.cell).floor();
        let j = ((z - self.corner[1]) / self.cell).floor();
        let inside = i >= 0.0 && j >= 0.0 && i < self.nx as f32 && j < self.nz as f32;
        inside.then(|| i as usize + j as usize * self.nx as usize)
    }

    /// The water's velocity at the centre of cell `c` (X, Z).
    pub fn velocity_at(&self, c: usize) -> [f32; 2] {
        let nx = self.nx as usize;
        let (i, j) = (c % nx, c / nx);
        let u = 0.5 * (self.u[i + j * (nx + 1)] + self.u[i + 1 + j * (nx + 1)]);
        let w = 0.5 * (self.w[i + j * nx] + self.w[i + (j + 1) * nx]);
        [u, w]
    }

    /// The water at `(x, z)`, read between the cell centres: surface
    /// height, depth and velocity (X, Z). Outside the grid there is none.
    pub fn sample(&self, x: f32, z: f32) -> Option<WaterAt> {
        self.cell_at(x, z)?;
        let (nx, nz) = (self.nx as usize, self.nz as usize);
        let fx = ((x - self.corner[0]) / self.cell - 0.5).clamp(0.0, (nx - 1) as f32);
        let fz = ((z - self.corner[1]) / self.cell - 0.5).clamp(0.0, (nz - 1) as f32);
        let (i0, j0) = (fx.floor() as usize, fz.floor() as usize);
        let (i1, j1) = ((i0 + 1).min(nx - 1), (j0 + 1).min(nz - 1));
        let (tx, tz) = (fx - i0 as f32, fz - j0 as f32);
        let corners = [(i0, j0), (i1, j0), (i0, j1), (i1, j1)];
        let weights = [
            (1.0 - tx) * (1.0 - tz),
            tx * (1.0 - tz),
            (1.0 - tx) * tz,
            tx * tz,
        ];
        let mut at = WaterAt::default();
        for (&(i, j), wt) in corners.iter().zip(weights) {
            let c = i + j * nx;
            at.height += wt * self.surface[c];
            at.depth += wt * self.depth[c];
            let v = self.velocity_at(c);
            at.velocity[0] += wt * v[0];
            at.velocity[1] += wt * v[1];
        }
        // Slopes from the surface's neighbours, for the normal.
        let c = self.cell_at(x, z)?;
        let (i, j) = (c % nx, c / nx);
        let at_cell = |i: usize, j: usize| self.surface[i + j * nx];
        let dx = (at_cell((i + 1).min(nx - 1), j) - at_cell(i.saturating_sub(1), j))
            / (self.cell * ((i + 1).min(nx - 1) - i.saturating_sub(1)).max(1) as f32);
        let dz = (at_cell(i, (j + 1).min(nz - 1)) - at_cell(i, j.saturating_sub(1)))
            / (self.cell * ((j + 1).min(nz - 1) - j.saturating_sub(1)).max(1) as f32);
        let n = [-dx, 1.0, -dz];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        at.normal = n.map(|v| v / len);
        Some(at)
    }
}

impl crate::water_surface::WaterSurface for ShallowFrame {
    /// The water at `(x, z)`; none outside the grid or over dry ground.
    fn sample(&self, x: f32, z: f32) -> Option<crate::water_surface::WaterSample> {
        let at = ShallowFrame::sample(self, x, z)?;
        if at.depth <= crate::shallow_grid::DRY {
            return None;
        }
        let foam = self
            .cell_at(x, z)
            .and_then(|c| self.foam.get(c).copied())
            .unwrap_or(0.0);
        Some(crate::water_surface::WaterSample {
            height: at.height,
            depth: at.depth,
            normal: at.normal,
            velocity: [at.velocity[0], 0.0, at.velocity[1]],
            foam,
        })
    }
}

/// The water at one place seen from above.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WaterAt {
    /// The surface's height, metres.
    pub height: f32,
    /// Water depth over the ground, metres; 0 over dry ground.
    pub depth: f32,
    /// Along X and Z, m/s.
    pub velocity: [f32; 2],
    /// The surface's normal, Y up.
    pub normal: Vec3,
}
