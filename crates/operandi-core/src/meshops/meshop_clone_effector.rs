//! The clone effector's shared rows on the clone ops (Array, Clone,
//! Mirror, Radial Array, Scatter Clone, Curve Clone, Pen Clone): MPA-12
//! keeps each clone op as one op, so the effector's rows sit on the op
//! itself. Saved names and defaults from the clone-family settings list
//! (research efb9744, 2026-12-16); meanings from the properties audit
//! (MPA GAP-TABLE).
//!
//! - **Vertex Only** (every clone op) clones the points only, no polygons.
//! - **Scale Pivot** (only the ops that scale their copies: Array, Clone,
//!   Scatter Clone and the path clones) is the point of the source's
//!   bounding box the copies are scaled about (new ops: Bottom). Files
//!   saved before it existed read Center, which is how they were built.
//!   Measured (research cf_scalepivot_all.json): the pivot keeps that
//!   face of each copy's unscaled box fixed; Front = −Z, Back = +Z.
//!
//! The reference's other effector rows (Source, Source Index and the
//! curve-source rows) aren't kept: nothing in Operandi backs them yet
//! (no unbacked settings, Jason 2026-12-12).
use crate::meshop_types::{Field, FieldKind};
use crate::{Mesh, Result};
use glam::{DMat4, DVec3};
use serde::{Deserialize, Serialize};

/// Scale Pivot's choices, in the reference's order (saved as the index).
pub(crate) const SCALE_PIVOTS: [&str; 7] =
    ["Center", "Top", "Bottom", "Left", "Right", "Front", "Back"];
const PIVOT_CENTER: u32 = 0;
/// The reference's default for a new op.
const PIVOT_BOTTOM: u32 = 2;

/// Vertex Only, which every clone op saves.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EffectorRows {
    #[serde(rename = "vertexOnly", default)]
    pub vertex_only: bool,
}
/// Scale Pivot, on the clone ops that scale their copies.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PivotRow {
    /// Index into [`SCALE_PIVOTS`].
    #[serde(rename = "scalePivot", default = "pivot_before_it_existed")]
    pub scale_pivot: u32,
}
impl Default for PivotRow {
    fn default() -> Self {
        Self {
            scale_pivot: PIVOT_BOTTOM,
        }
    }
}
fn pivot_before_it_existed() -> u32 {
    PIVOT_CENTER
}

impl PivotRow {
    /// Refuses a pivot no choice names.
    pub fn check(&self) -> Result<()> {
        if self.scale_pivot as usize >= SCALE_PIVOTS.len() {
            return Err("Scale Pivot must be 0 to 6 (Center ... Back)".into());
        }
        Ok(())
    }
    /// The point of `faces`' bounding box the copies scale about.
    pub fn pivot(&self, mesh: &Mesh, faces: &[usize]) -> DVec3 {
        let Some((lo, hi)) = bounds(mesh, faces) else {
            return DVec3::ZERO;
        };
        let mut p = (lo + hi) / 2.;
        match self.scale_pivot {
            1 => p.y = hi.y,
            2 => p.y = lo.y,
            3 => p.x = lo.x,
            4 => p.x = hi.x,
            5 => p.z = lo.z,
            6 => p.z = hi.z,
            _ => {}
        }
        p
    }
}
impl EffectorRows {
    /// `mesh` (a copy op's result whose last `new_faces` polygons are
    /// the copies) with Vertex Only applied: the copies' polygons go and
    /// their points stay. Unchanged when Vertex Only is off.
    pub fn points_only(&self, mesh: Mesh, new_faces: usize) -> Result<Mesh> {
        if !self.vertex_only || new_faces == 0 {
            return Ok(mesh);
        }
        let keep = mesh.faces.len().saturating_sub(new_faces);
        let kept = crate::clipboard::whole_faces(&mesh, |f| f < keep);
        let every: std::collections::BTreeSet<u32> = (0..mesh.vertices.len() as u32).collect();
        Ok(crate::clipboard::subset(&mesh, &kept, &every)?.0)
    }
}

/// `m` scaling about `pivot`: `m` with `pivot` held still.
pub(crate) fn about(pivot: DVec3, m: DMat4) -> DMat4 {
    DMat4::from_translation(pivot) * m * DMat4::from_translation(-pivot)
}

fn bounds(mesh: &Mesh, faces: &[usize]) -> Option<(DVec3, DVec3)> {
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for &f in faces {
        for &v in &mesh.faces.get(f)?.vertices {
            let p = mesh.vertices[v as usize];
            lo = lo.min(p);
            hi = hi.max(p);
        }
    }
    (lo.is_finite() && hi.is_finite()).then_some((lo, hi))
}

/// Vertex Only's field.
pub(crate) fn vertex_only_field() -> Field {
    Field::new("vertexOnly", "Vertex Only", FieldKind::Check)
}
/// Scale Pivot's field.
pub(crate) fn pivot_field() -> Field {
    Field::new(
        "scalePivot",
        "Scale Pivot",
        FieldKind::Choice(SCALE_PIVOTS.iter().map(|n| (*n).into()).collect()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit_cube() -> Mesh {
        crate::cube_geometry(DVec3::ZERO, DVec3::ONE).unwrap()
    }

    #[test]
    fn old_files_read_center_and_new_ops_start_at_bottom() {
        let old: PivotRow = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(old.scale_pivot, PIVOT_CENTER);
        assert_eq!(PivotRow::default().scale_pivot, PIVOT_BOTTOM);
    }

    #[test]
    fn pivots_sit_on_the_bounding_box() {
        let m = unit_cube();
        let faces: Vec<usize> = (0..m.faces.len()).collect();
        let at = |i| PivotRow { scale_pivot: i }.pivot(&m, &faces);
        assert_eq!(at(0), DVec3::ZERO);
        assert_eq!(at(1), DVec3::new(0., 0.5, 0.));
        assert_eq!(at(2), DVec3::new(0., -0.5, 0.));
        assert_eq!(at(3), DVec3::new(-0.5, 0., 0.));
        assert_eq!(at(4), DVec3::new(0.5, 0., 0.));
        assert_eq!(at(5), DVec3::new(0., 0., -0.5), "Front = -Z");
        assert_eq!(at(6), DVec3::new(0., 0., 0.5), "Back = +Z");
    }
}
