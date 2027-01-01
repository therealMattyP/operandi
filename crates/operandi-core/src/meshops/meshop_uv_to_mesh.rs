//! Convert UV to Mesh as a Mesh Stack op (`uvconvert.meshop.item`,
//! TYPE-IDS.md): adds the mesh's UV layout in the map UV Name, as Convert
//! UVs to Mesh makes it (UVT-120): a flat copy with U along X and V along
//! Y, a polygon per mapped polygon, keeping the map.
//!
//! Keep Mesh leaves the mesh in front of its flat copy, as measured
//! (LXO-MESH-OPERATIONS `p4-uv`); a new step has it on. Steps saved before
//! there was a choice have no such value and still give the copy alone, so
//! those scenes look as they did.
//!
//! Provisional (MOQ-55): with a Selection only the chosen polygons are laid
//! out. A map the mesh doesn't have passes the mesh through.
use crate::mesh_stack_builtin::check;
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, Typed, TypedOp};
use crate::uv_export::LayoutPoints;
use crate::{Mesh, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::sync::Arc;

/// Saved type id.
const UV_TO_MESH_OP: &str = "uvconvert.meshop.item";
/// Keep Mesh's saved name.
const KEEP_MESH: &str = "keepMesh";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct UvToMeshOp {
    pub uv_name: String,
    /// Keep Mesh: the mesh stays and its flat copy is added. Off: only the
    /// flat copy. Written only when on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_mesh: bool,
}
impl Default for UvToMeshOp {
    fn default() -> Self {
        Self {
            uv_name: "Texture".into(),
            keep_mesh: true,
        }
    }
}
/// Whether a Convert UV to Mesh step in `scene` keeps its mesh.
pub(crate) fn has_kept_meshes(scene: &crate::Scene) -> bool {
    let mut ops = (scene.items.iter())
        .filter_map(|i| i.mesh_stack.as_ref())
        .flat_map(|s| s.ops.iter());
    ops.any(|o| o.kind.type_id() == UV_TO_MESH_OP && o.kind.values()[KEEP_MESH] == true)
}

impl TypedOp for UvToMeshOp {
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        if !ctx.input.uv_maps.contains_key(&self.uv_name) {
            return Ok(ctx.input.clone());
        }
        let source = match ctx.selection {
            None => ctx.input.clone(),
            Some(chosen) => {
                let on: BTreeSet<u32> = chosen.iter().copied().collect();
                let gone = (0..ctx.input.faces.len())
                    .filter(|f| !on.contains(&(*f as u32)))
                    .collect();
                crate::meshop_curve_common::drop_faces(ctx.input, &gone)?
            }
        };
        if !self.keep_mesh {
            return crate::uv_export::uvs_to_mesh(&source, &self.uv_name);
        }
        let flat = crate::uv_export::uv_mesh(&source, &self.uv_name, LayoutPoints::BySource)?;
        let mut out = ctx.input.clone();
        crate::append_mesh(&mut out, flat)?;
        out.validate()?;
        Ok(out)
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    vec![Arc::new(Typed::<UvToMeshOp>::new(
        UV_TO_MESH_OP,
        "Convert UV to Mesh",
        "UV",
        true,
        vec![
            Field::new("uvName", "UV Map", FieldKind::Text),
            check(KEEP_MESH, "Keep Mesh"),
        ],
    ))]
}
