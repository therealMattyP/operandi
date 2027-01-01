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
//! - **Sources** (every clone op) copies other meshes instead of this
//!   one's polygons, which stay (LMO-119, 124 to 132).
//!
//! The reference's other effector rows (Source, Source Index and the
//! curve-source rows) aren't kept: nothing in Operandi backs them yet
//! (no unbacked settings, Jason 2026-12-12).
use crate::duplicate::Copies;
use crate::meshop_types::{Field, FieldKind, OpContext};
use crate::{Mesh, Result, Scene};
use glam::{DMat4, DQuat, DVec3};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// Scale Pivot's choices, in the reference's order (saved as the index).
pub(crate) const SCALE_PIVOTS: [&str; 7] =
    ["Center", "Top", "Bottom", "Left", "Right", "Front", "Back"];
const PIVOT_CENTER: u32 = 0;
/// The reference's default for a new op.
const PIVOT_BOTTOM: u32 = 2;

/// Vertex Only, Sources and Use World Transform, which every clone op saves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EffectorRows {
    #[serde(rename = "vertexOnly", default)]
    pub vertex_only: bool,
    /// Sources: the mesh items whose finished meshes are copied instead of
    /// this mesh's own polygons (LMO-119, 124 to 132); empty = its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<u64>,
    /// With Sources: offsets run along the world's axes, also when this
    /// mesh is turned (LMO-125).
    #[serde(
        rename = "useWorldXfrm",
        default = "yes",
        skip_serializing_if = "is_yes"
    )]
    pub world: bool,
}
impl Default for EffectorRows {
    fn default() -> Self {
        Self {
            vertex_only: false,
            sources: vec![],
            world: true,
        }
    }
}
fn yes() -> bool {
    true
}
fn is_yes(on: &bool) -> bool {
    *on
}

/// Whether a scene has a clone step with Sources.
pub(crate) fn has_sources(scene: &Scene) -> bool {
    (scene.items.iter())
        .filter_map(|item| item.mesh_stack.as_ref())
        .flat_map(|stack| &stack.ops)
        .any(|op| {
            let has = |key| op.kind.values().get(key).is_some();
            crate::meshop_types::op_def(op.kind.type_id())
                .is_some_and(|def| def.fields().iter().any(|f| f.key == SOURCES))
                && (has(SOURCES) || has(WORLD))
        })
}

/// What a clone step copies.
pub(crate) struct Original<'a> {
    /// The step's input, with the Sources' polygons after its own.
    pub mesh: Cow<'a, Mesh>,
    /// The polygons to copy.
    pub faces: Vec<usize>,
    /// They are the Sources', which only stand in `mesh` to be copied.
    pub from_sources: bool,
    /// Turns an offset along the world's axes into this mesh's space.
    unturn: DQuat,
}
impl Original<'_> {
    /// The point the copies turn about: `own` for the mesh's own polygons,
    /// the mesh's zero point for a Source (LMO-126).
    pub fn about(&self, own: impl FnOnce(&Mesh, &[usize]) -> DVec3) -> DVec3 {
        if self.from_sources {
            DVec3::ZERO
        } else {
            own(&self.mesh, &self.faces)
        }
    }
    /// `places` with their offsets along the world's axes (LMO-125).
    pub fn offset(&self, mut places: Vec<DMat4>) -> Vec<DMat4> {
        for place in &mut places {
            place.w_axis = (self.unturn * place.w_axis.truncate()).extend(1.);
        }
        places
    }
    /// How to copy: this mesh's own polygons stay when Sources are copied,
    /// also with Replace Source, which only adds the first place (LMO-129).
    pub fn copies(&self, copies: &Copies) -> Copies {
        Copies {
            replace_source: copies.replace_source || self.from_sources,
            ..*copies
        }
    }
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
    /// What the step copies: the Sources' finished meshes, each placed by
    /// its item (LMO-124, 131), or its own chosen polygons. A selection
    /// doesn't matter with Sources (LMO-130).
    pub(crate) fn original<'a>(&self, ctx: &OpContext<'a>) -> Result<Original<'a>> {
        if self.sources.is_empty() {
            let faces = ctx.chosen_or_all()?;
            return Ok(Original {
                mesh: Cow::Borrowed(ctx.input),
                faces: faces.into_iter().map(|f| f as usize).collect(),
                from_sources: false,
                unturn: DQuat::IDENTITY,
            });
        }
        let mut mesh = ctx.input.clone();
        let own = mesh.faces.len();
        let mut unturn = DQuat::IDENTITY;
        let links = ctx.links.iter();
        for link in links.filter(|link| self.sources.contains(&link.item)) {
            let source = link.source.as_ref().map_err(Clone::clone)?;
            let placed = source.placed_mesh(source.world);
            // Its loose points would stay behind.
            let whole = crate::clipboard::whole_faces(&placed, |_| true);
            let (whole, _) = crate::clipboard::subset(&placed, &whole, &Default::default())?;
            crate::append_mesh(&mut mesh, whole)?;
            if self.world {
                let own_world = source.world * source.to_local.inverse();
                unturn = own_world.to_scale_rotation_translation().1.inverse();
            }
        }
        Ok(Original {
            faces: (own..mesh.faces.len()).collect(),
            mesh: Cow::Owned(mesh),
            from_sources: true,
            unturn,
        })
    }
    /// [`crate::meshop_types::TypedOp::unsaved`].
    pub fn unsaved() -> Vec<(&'static str, serde_json::Value)> {
        vec![(WORLD, true.into())]
    }
    /// UIC-117: why one of these rows doesn't apply.
    pub fn unavailable(key: &str, values: &serde_json::Value) -> Option<String> {
        let sources = values.get(SOURCES).and_then(|s| s.as_array());
        let none = sources.is_none_or(Vec::is_empty);
        (key == WORLD && none).then(|| "Add a mesh to Sources first".into())
    }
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

const SOURCES: &str = "sources";
const WORLD: &str = "useWorldXfrm";
/// Sources' and Use World Transform's fields.
pub(crate) fn source_fields() -> [Field; 2] {
    [
        Field::new(SOURCES, "Sources", FieldKind::Items),
        Field::new(WORLD, "Use World Transform", FieldKind::Check),
    ]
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
