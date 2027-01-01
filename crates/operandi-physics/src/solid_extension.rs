//! The solid soft body as a cloth extension (`cloth_extension.rs`): a
//! closed cloth listing an extension of kind [`KIND`] with a
//! [`SolidDesc`] is filled with tetrahedra (`solid_fill.rs`) whose
//! elasticity (`solid_tets.rs`) takes the place of its stretch and bend
//! springs. Everything else is the cloth's own: substeps, pins,
//! attachments, collisions, liquid, sand and other cloth.
//!
//! What the solid gives the cloth world:
//! - `prepare`: the interior points (or a cage's corners) after the mesh's
//!   points, and a cage's pins round the mesh's pinned points;
//! - `masses`: each point's share of its tetrahedra's volume times the
//!   density, in place of the skin's area mass;
//! - `extra_edges`: the tetrahedra's edges, for the strain limit,
//!   tethers and self-contact;
//! - VBD: the elastic energy per point (`vbd_point`), its reach and its
//!   rotations followed as points move, with Chebyshev acceleration;
//!   XPBD: the tetrahedra as constraints after the cloth's own;
//! - `driven`: the cloth's `stiffness` and `restScale` values soften or
//!   swell the tetrahedra;
//! - `carried`: a cage's mesh points ride in their tetrahedra, and only
//!   they touch bodies (`touches_bodies`);
//! - `displaced`: each point's share of the body's volume, so the solid
//!   floats by its volume (`solid_float.rs`).
//!
//! Operandi's own code.

use std::sync::Arc;

use parry3d::math::{Matrix, Rotation};
use rapier3d::math::Vector;

use crate::cloth::{ClothDesc, ClothSolver};
use crate::cloth_extension::{
    Carried, ClothExtension, ClothExtensionDesc, ClothExtensionFrame, ClothSubstep,
};
use crate::error::Result;
use crate::solid::SolidDesc;
use crate::solid_tets::SolidTets;

/// The kind name a cloth lists a solid by. Never changes once a file can
/// hold it.
pub const KIND: &str = "solid";

impl SolidDesc {
    /// This solid as an entry of `ClothDesc::extensions`.
    pub fn extension(&self) -> ClothExtensionDesc {
        ClothExtensionDesc::new(KIND, self)
    }
}

/// Makes a solid from its settings (`cloth_extension::KINDS`).
pub(crate) fn make(desc: &ClothExtensionDesc) -> Result<Box<dyn ClothExtension>> {
    Ok(Box::new(Solid {
        desc: desc.read()?,
        tets: None,
        xpbd: false,
    }))
}

/// A cloth's solid: its settings and, once prepared, its tetrahedra.
struct Solid {
    desc: SolidDesc,
    tets: Option<Arc<SolidTets>>,
    /// Solved by XPBD constraints (else VBD's sweeps).
    xpbd: bool,
}

impl Solid {
    fn tets(&self) -> &SolidTets {
        self.tets
            .as_deref()
            .expect("a solid is prepared before it steps")
    }

    fn with(&self, tets: SolidTets) -> Arc<dyn ClothExtension> {
        Arc::new(Solid {
            desc: self.desc.clone(),
            tets: Some(Arc::new(tets)),
            xpbd: self.xpbd,
        })
    }
}

impl ClothExtension for Solid {
    fn prepare(&mut self, cloth: &mut ClothDesc) -> Result<()> {
        let size = crate::solid::size_of(&cloth.points);
        crate::solid::validate(cloth.id.0, &self.desc, cloth.points.len(), size)?;
        crate::solid_fill::fill_cloth(cloth, &mut self.desc)?;
        let rest: Vec<Vector> = cloth.points.iter().map(|&p| p.into()).collect();
        self.tets = Some(Arc::new(SolidTets::new(
            &rest,
            &cloth.triangles,
            &self.desc,
        )));
        self.xpbd = matches!(cloth.solver, ClothSolver::Xpbd);
        Ok(())
    }

    fn replaces_springs(&self) -> bool {
        true
    }

    fn masses(&self, cloth: &ClothDesc, mass: &mut [f32]) {
        // A solid weighs by its volume; its skin weighs nothing more.
        let volumes = self.tets().point_volumes(cloth.points.len());
        for (m, v) in mass.iter_mut().zip(volumes) {
            *m = v * self.desc.density;
        }
    }

    fn extra_edges(&self) -> Vec<[u32; 2]> {
        let tets = self.tets();
        tets.edge_pairs().map(|(i, j)| [i, j]).collect()
    }

    fn cut(&self, gone: &dyn Fn(u32) -> bool) -> Option<Arc<dyn ClothExtension>> {
        let tets = self.tets();
        if !tets.touches(gone) {
            return None;
        }
        Some(self.with(tets.without(gone)))
    }

    fn driven(
        &self,
        stiffness: Option<&[f32]>,
        rest_scale: Option<&[f32]>,
    ) -> Option<Arc<dyn ClothExtension>> {
        if stiffness.is_none() && rest_scale.is_none() {
            return None;
        }
        Some(self.with(self.tets().driven(stiffness, rest_scale)))
    }

    fn carried(&self) -> Vec<Carried> {
        (self.tets().riders())
            .map(|(point, by, weights)| Carried {
                point: point as u32,
                by: by.map(|v| v as u32),
                weights,
            })
            .collect()
    }

    fn touches_bodies(&self, i: usize) -> bool {
        !self.tets().cage_point(i)
    }

    fn displaced(&self) -> Option<Vec<f32>> {
        Some(self.tets().displaced().to_vec())
    }

    fn chebyshev(&self) -> Option<f32> {
        (!self.xpbd).then_some(crate::solid_tets::CHEBYSHEV_RHO)
    }

    fn frame(&self, x: &[Vector]) -> Box<dyn ClothExtensionFrame + '_> {
        let solid = self.tets();
        Box::new(SolidFrame {
            solid,
            rot: solid.rotations(x),
            xpbd: self.xpbd,
        })
    }
}

/// One frame of a solid: its tetrahedra's rotations, found from none at
/// the frame's start and followed as the points move.
struct SolidFrame<'a> {
    solid: &'a SolidTets,
    rot: Vec<Rotation>,
    xpbd: bool,
}

impl ClothExtensionFrame for SolidFrame<'_> {
    fn vbd_point(&mut self, i: usize, at: Vector, x: &[Vector]) -> Option<(Vector, Matrix, f32)> {
        if self.xpbd || !self.solid.has_point(i) {
            return None;
        }
        Some(self.solid.block(&self.rot, i, x, at))
    }

    fn reach(&self, i: usize) -> Option<f32> {
        (!self.xpbd && self.solid.has_point(i)).then(|| self.solid.reach_of(i))
    }

    fn moved(&mut self, i: usize, x: &[Vector]) {
        if !self.xpbd {
            self.solid.turned(&mut self.rot, i, x);
        }
    }

    fn after_constraints(&mut self, s: &mut ClothSubstep) {
        if self.xpbd {
            self.solid.project(&mut self.rot, s.inv_mass, s.h, s.x);
        }
    }
}
