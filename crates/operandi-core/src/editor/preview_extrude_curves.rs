//! Polygon Extrude on curves (#1868, CM-05): the preview's curve pass.

use super::*;

impl Editor {
    /// The curves among the polygons Extrude works on that it sweeps.
    /// With a falloff or Symmetry on (not measured with curves) a picked
    /// curve is refused and, with nothing picked, curves stay as they
    /// were; so do closed curves when nothing is picked (CM-Q8).
    pub(super) fn extrude_curves_of(
        &self,
        mesh: &crate::Mesh,
        picked: &[u32],
        nothing_picked: bool,
        falloff: bool,
    ) -> Result<Vec<u32>> {
        let curves = mesh.curves_in(picked);
        if curves.is_empty() {
            return Ok(curves);
        }
        if falloff || self.active_symmetry().axis.is_some() {
            if nothing_picked {
                return Ok(Vec::new());
            }
            return Err(
                "Extrude can't sweep a curve with a falloff or Symmetry on yet. \
                 Nothing changed"
                    .into(),
            );
        }
        if nothing_picked {
            return Ok(curves
                .into_iter()
                .filter(|&c| crate::extrude_curve_ribbon::check_ribbon_curves(mesh, &[c]).is_ok())
                .collect());
        }
        crate::extrude_curve_ribbon::check_ribbon_curves(mesh, &curves)?;
        Ok(curves)
    }

    /// The mesh Extrude's faces start from (CM-05): with curves to sweep,
    /// the curves replaced by strips moved by `offset` (local), with fresh
    /// identities, and `selected` renumbered to it.
    pub(super) fn extrude_base(
        &self,
        mesh: &crate::MeshSlot,
        item: u64,
        curves: &[u32],
        selected: Vec<u32>,
        offset: DVec3,
        p: &Parameters,
    ) -> Result<ExtrudeBase> {
        let unchanged = |selected| ExtrudeBase {
            mesh: mesh.clone(),
            ids: None,
            selected,
            strips: Vec::new(),
        };
        if curves.is_empty() {
            return Ok(unchanged(selected));
        }
        let r = crate::extrude_curve_ribbon::extrude_curves(mesh, curves, offset, p.extrude_sides)?;
        if r.strips.is_empty() {
            return Ok(unchanged(selected));
        }
        let selected = selected
            .iter()
            .filter_map(|&f| r.faces.get(f as usize).copied().flatten())
            .collect();
        let slot: crate::MeshSlot = r.mesh.into();
        Ok(ExtrudeBase {
            ids: Some(self.identities.fresh_for(&slot, item)?),
            mesh: slot,
            selected,
            strips: r.strips,
        })
    }
}

/// Where Extrude's faces start from: the item's mesh, or (curves swept)
/// that mesh with strips in place of the curves.
pub(super) struct ExtrudeBase {
    pub mesh: crate::MeshSlot,
    /// Fresh identities for `mesh` when the curves were swept.
    pub ids: Option<crate::LazyIdentity>,
    pub selected: Vec<u32>,
    pub strips: Vec<u32>,
}
