//! Liquid of more than one density and viscosity in one domain (B5 of the
//! node plan): oil on water, milk sinking into coffee, the wax of a lava
//! lamp, honey in water. Each particle may carry a `density` value
//! (values.rs [`DENSITY`]) and a `viscosity` value ([`VISCOSITY`]); one
//! without, or with 0 or less, has the liquid's own.
//!
//! The pressure is solved with the liquid's own density folded in
//! (`flip_pressure.rs`). Where the liquid is heavier or lighter, a face's
//! weight in the pressure system and the push its pressure difference
//! gives are both scaled by the liquid's density over the face's
//! ("lightness"), the variable-density Poisson equation of Bridson's
//! "Fluid Simulation for Computer Graphics" (2nd ed., multiphase
//! chapter). Gravity acts the same on every voxel; the pressure then
//! lifts the light liquid through the heavy one. A face's density is the
//! mean of the voxels on its two sides that hold liquid; a voxel's is the
//! mean over its particles (`flip_step_values.rs`).
//!
//! The pressure keeps the liquid's own density folded in, so a body the
//! liquid pushes and the surface tension act on it as before. The
//! viscous step (`flip_viscosity.rs`) weighs each face's mass by its
//! density and each stress sample by its viscosity, both against the
//! liquid's own, so honey stays thick inside water. A force in newtons
//! pushes a voxel's worth of liquid at its own density. The graphics
//! card solves the pressure too: the lightness is in the rows it takes
//! (`flip_gpu_pressure.rs`). *Provisional*, our own design (PHYS-Q66).
//!
//! [`DENSITY`]: crate::values::DENSITY
//! [`VISCOSITY`]: crate::values::VISCOSITY

use crate::flip::{FlipDesc, FlipFrame};
use crate::flip_grid::{Faces, cell_of};
use crate::flip_step_values::StepValues;
use crate::smoke_advect::Dims;
use crate::values::{DENSITY, VISCOSITY};

/// What a liquid's voxels are made of where its particles differ: per
/// voxel the mean density and viscosity of its particles (the liquid's own
/// where a voxel has none). `None` where every particle has the liquid's
/// own.
#[derive(Default)]
pub(crate) struct CellMatter {
    pub density: Option<Vec<f32>>,
    pub viscosity: Option<Vec<f32>>,
    /// Per particle, its density, where parts of different density meet
    /// with a tension between them or separate (`flip_interface.rs`);
    /// `None` without either or at one density.
    pub particles: Option<Vec<f32>>,
}

/// How the viscous step weighs the voxels (`flip_viscosity.rs`): per
/// voxel its density and its viscosity over the step's.
pub(crate) struct ViscousScale {
    pub density: Vec<f32>,
    pub viscosity: Vec<f32>,
}

impl CellMatter {
    /// The voxels of `d` as `particles` (with `values`) fill them.
    pub fn of(
        d: &Dims,
        particles: &FlipFrame,
        values: Option<&StepValues>,
        desc: &FlipDesc,
    ) -> Self {
        let Some(values) = values else {
            return CellMatter::default();
        };
        let mean = |name: &str, own: f32| {
            values
                .has(name)
                .then(|| per_cell(d, particles, values, name, own))?
        };
        let density = mean(DENSITY, desc.density);
        let apart = desc.interface_tension > 0.0 || desc.separation > 0.0;
        CellMatter {
            particles: (apart && density.is_some())
                .then(|| particle_densities(particles, values, desc.density)),
            density,
            viscosity: mean(VISCOSITY, desc.viscosity),
        }
    }

    /// Per face, the liquid's density over the face's; `None` at one
    /// density. A face's density is the mean of its `liquid` voxels.
    pub fn lightness(&self, d: &Dims, liquid: &[bool], own: f32) -> Option<Faces> {
        let rho = self.density.as_ref()?;
        Some([0, 1, 2].map(|axis| face_lightness(d, (rho, liquid), own, axis)))
    }

    /// The viscosity the viscous step solves with (m²/s, over the
    /// liquid's own density) and how it weighs the voxels; `None` when no
    /// part of the liquid is viscous.
    pub fn viscous(&self, desc: &FlipDesc) -> Option<(f32, Option<ViscousScale>)> {
        let most = (self.viscosity.iter().flatten()).fold(desc.viscosity, |m, &v| m.max(v));
        if most.is_nan() || most <= 0.0 {
            return None;
        }
        let nu = most / desc.density;
        if self.density.is_none() && self.viscosity.is_none() {
            return Some((nu, None));
        }
        let cells = (self.density.as_ref().or(self.viscosity.as_ref())).map_or(0, Vec::len);
        let scale = ViscousScale {
            density: match &self.density {
                Some(rho) => rho.iter().map(|r| r / desc.density).collect(),
                None => vec![1.0; cells],
            },
            viscosity: match &self.viscosity {
                Some(mu) => mu.iter().map(|m| m / most).collect(),
                None => vec![desc.viscosity / most; cells],
            },
        };
        Some((nu, Some(scale)))
    }
}

/// Per voxel, the mean of `name` over its particles, a value of 0 or less
/// (or none) counting as `own`; `own` in a voxel without particles. `None`
/// when every voxel is `own`.
fn per_cell(
    d: &Dims,
    particles: &FlipFrame,
    values: &StepValues,
    name: &str,
    own: f32,
) -> Option<Vec<f32>> {
    let mut sum = vec![0.0f32; d.cells()];
    let mut count = vec![0u32; d.cells()];
    for (p, id) in particles.positions.iter().zip(&particles.ids) {
        let c = cell_of(d, *p);
        let v = values.value(name, *id, &particles.kin);
        sum[c] += if v > 0.0 && v.is_finite() { v } else { own };
        count[c] += 1;
    }
    let mean: Vec<f32> = (sum.iter().zip(&count))
        .map(|(s, &n)| if n == 0 { own } else { s / n as f32 })
        .collect();
    mean.iter().any(|&v| v != own).then_some(mean)
}

/// Per particle, its density (the liquid's own without a value).
fn particle_densities(particles: &FlipFrame, values: &StepValues, own: f32) -> Vec<f32> {
    (particles.ids.iter())
        .map(|id| {
            let v = values.value(DENSITY, *id, &particles.kin);
            if v > 0.0 && v.is_finite() { v } else { own }
        })
        .collect()
}

/// One axis's faces: the liquid's density over the mean of the `liquid`
/// voxels on either side; 1 where neither holds liquid.
fn face_lightness(d: &Dims, (rho, liquid): (&[f32], &[bool]), own: f32, axis: usize) -> Vec<f32> {
    let size = d.face_size(axis);
    let n = d.n;
    let mut out = vec![1.0f32; size.iter().product()];
    for (face, light) in out.iter_mut().enumerate() {
        let ijk = [
            face % size[0],
            (face / size[0]) % size[1],
            face / (size[0] * size[1]),
        ];
        let (mut sum, mut count) = (0.0f32, 0.0f32);
        let mut add = |c: [usize; 3]| {
            let i = d.cell(c[0], c[1], c[2]);
            if liquid[i] {
                sum += rho[i];
                count += 1.0;
            }
        };
        if ijk[axis] < n[axis] {
            add(ijk);
        }
        if ijk[axis] > 0 {
            let mut lo = ijk;
            lo[axis] -= 1;
            add(lo);
        }
        if count > 0.0 {
            *light = own / (sum / count);
        }
    }
    out
}
