//! The Slice cutter's values (`effector.cutter.item`, TYPE-IDS.md), shared
//! by the path slice ops of Mesh Stack batch 5: Curve Slice, Pen Slice and
//! Primitive Slice. Each op makes its paths and cuts them in with the
//! direct tools' engine (`path_slice::path_cut`, PS-10..17), in the mesh's
//! own space. Union, Intersect, Subtract and Add use the outline as a solid
//! from Negative to Positive Depth (`slice_solid`, SSF-01). Preview is kept
//! but not shown (SB-Q7).
//!
//! Provisional (MOQ-63): Select Sliced Edges adds the cut's new edges to
//! the edge selection set named Edge Selection Set.
use crate::mesh_stack_builtin::{check, choice, distance};
use crate::meshop_types::{Field, FieldKind, OpContext};
use crate::path_slice::{CutPath, PathCutter, SliceAxis, SliceOperation, path_cut};
use crate::slice_solid::{ENCLOSES_NOTHING, Sweep, slice_solid};
use crate::{Mesh, Result};
use glam::{DMat4, DVec3};

/// The cutter's Axis choices, by position.
pub(crate) const AXES: [&str; 5] = ["X", "Y", "Z", "Custom", "Action Axis"];
/// Position of Action Axis in [`AXES`].
pub(crate) const ACTION_AXIS: u32 = 4;
/// The Operation choices, by position in [`SliceOperation::ALL`].
pub(crate) const OPERATIONS: [&str; 8] = [
    "Core",
    "Tunnel",
    "Stencil",
    "Slice",
    "Union",
    "Intersect",
    "Subtract",
    "Add",
];

/// An op's value struct with the cutter's channels after its own. Every
/// op keeps `deny_unknown_fields`, so the cutter's values are written out
/// in each struct rather than flattened.
macro_rules! cutter_op {
    (
        $(#[$meta:meta])*
        pub struct $name:ident {
            $( $(#[$fmeta:meta])* $field:ident : $ty:ty = $default:expr, )*
        }
        axis = $axis:expr;
    ) => {
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
        #[serde(deny_unknown_fields, rename_all = "camelCase")]
        pub struct $name {
            $( $(#[$fmeta])* pub $field: $ty, )*
            /// The cutter's Axis, by position in `AXES`.
            pub axis: u32,
            pub vector_x: f64,
            pub vector_y: f64,
            pub vector_z: f64,
            pub select_edges: bool,
            pub selection_set_name: String,
            /// Operation, by position in `OPERATIONS`.
            pub mode: u32,
            pub material: String,
            pub front_only: bool,
            /// Negative and Positive Depth, for the solid operations.
            pub depth0: f64,
            pub depth1: f64,
            /// Kept, not shown.
            pub preview: bool,
        }
        impl Default for $name {
            fn default() -> Self {
                Self {
                    $( $field: $default, )*
                    axis: $axis,
                    vector_x: 0.,
                    vector_y: 1.,
                    vector_z: 0.,
                    select_edges: false,
                    selection_set_name: "Sliced Edges".into(),
                    mode: 3,
                    material: "Default".into(),
                    front_only: false,
                    depth0: 0.,
                    depth1: 1.,
                    preview: true,
                }
            }
        }
        impl $name {
            /// The cutter these values describe.
            fn cutter(&self) -> $crate::Result<$crate::meshop_cutter_common::Cutter> {
                $crate::meshop_cutter_common::Cutter::new(
                    self.axis,
                    [self.vector_x, self.vector_y, self.vector_z],
                    self.mode,
                    &self.material,
                    self.front_only,
                    self.select_edges,
                    &self.selection_set_name,
                )
                .map(|c| c.with_depths(self.depth0, self.depth1))
            }
        }
    };
}
pub(crate) use cutter_op;

/// The cutter, checked, plus where its sliced edges go.
pub(crate) struct Cutter {
    pub cutter: PathCutter,
    /// `Some(set name)` when Select Sliced Edges is on.
    pub edge_set: Option<String>,
}
impl Cutter {
    pub(crate) fn new(
        axis: u32,
        vector: [f64; 3],
        mode: u32,
        material: &str,
        front_only: bool,
        select_edges: bool,
        set_name: &str,
    ) -> Result<Self> {
        crate::mesh_stack_builtin::finite(&vector, "Vector")?;
        let axis = *SliceAxis::ALL
            .get(axis as usize)
            .ok_or("Axis must be 0 (X) to 4 (Action Axis)")?;
        let operation = *SliceOperation::ALL
            .get(mode as usize)
            .ok_or("Operation must be 0 (Core) to 7 (Add)")?;
        let set_name = set_name.trim();
        if select_edges && set_name.is_empty() {
            return Err("Select Sliced Edges needs an Edge Selection Set name".into());
        }
        Ok(Self {
            cutter: PathCutter {
                operation,
                axis,
                vector: DVec3::from_array(vector),
                front_face_only: front_only,
                material: material.into(),
                select_sliced_edges: select_edges,
                edge_set: set_name.into(),
                ..PathCutter::default()
            },
            edge_set: select_edges.then(|| set_name.to_string()),
        })
    }

    /// The solid operations' Negative and Positive Depth.
    pub(crate) fn with_depths(mut self, negative: f64, positive: f64) -> Self {
        self.cutter.negative_depth = negative;
        self.cutter.positive_depth = positive;
        self
    }

    /// Cuts `paths` into the op's input along the cutter's direction
    /// (`action` is the op's own Action Axis). The chosen polygons are cut,
    /// or every polygon with no Selection; curves are never cut.
    pub(crate) fn cut(&self, ctx: &OpContext, paths: &[CutPath], action: DVec3) -> Result<Mesh> {
        if paths.iter().all(|p| p.points.len() < 2) {
            return Ok(ctx.input.clone());
        }
        let direction = self
            .cutter
            .direction(action)
            .ok_or("The slice axis has no direction (Custom needs a Vector)")?;
        let chosen = ctx.chosen()?;
        let r = if self.cutter.operation.is_boolean() {
            let sweep = Sweep {
                paths: paths.to_vec(),
                direction,
            };
            let solid = slice_solid(ctx.input, DMat4::IDENTITY, &[sweep], &self.cutter, &chosen)?;
            if solid.note == Some(ENCLOSES_NOTHING) {
                return Err(ENCLOSES_NOTHING.into());
            }
            solid.result
        } else {
            path_cut(
                ctx.input,
                DMat4::IDENTITY,
                paths,
                direction,
                &self.cutter,
                &chosen,
            )?
        };
        let mut mesh = r.mesh;
        if let Some(name) = &self.edge_set {
            mesh.attributes
                .edge_sets
                .entry(name.clone())
                .or_default()
                .extend(r.new_edges);
        }
        Ok(mesh)
    }
}

/// Why the cutter's value `key` does nothing with these values (UIC-117).
pub(crate) fn cutter_field_unavailable(key: &str, values: &serde_json::Value) -> Option<String> {
    let mode = values.get("mode").and_then(serde_json::Value::as_u64)?;
    let operation = SliceOperation::ALL.get(mode as usize)?;
    match key {
        "depth0" | "depth1" if !operation.is_boolean() => {
            Some("Used by Union, Intersect, Subtract and Add".into())
        }
        "material" if !operation.is_boolean() && *operation != SliceOperation::Stencil => {
            Some("Used by Stencil, Union, Intersect, Subtract and Add".into())
        }
        "frontOnly" if operation.is_boolean() => {
            Some("Used by Core, Tunnel, Stencil and Slice".into())
        }
        _ => None,
    }
}

/// The cutter's fields, after the op's own.
pub(crate) fn cutter_fields() -> Vec<Field> {
    let hidden = |key: &'static str| Field::new(key, key, FieldKind::Hidden);
    vec![
        choice("axis", "Axis", &AXES),
        distance("vectorX", "Vector X"),
        distance("vectorY", "Vector Y"),
        distance("vectorZ", "Vector Z"),
        choice("mode", "Operation", &OPERATIONS),
        Field::new("material", "Material", FieldKind::Text),
        check("frontOnly", "Front Face Only"),
        check("selectEdges", "Select Sliced Edges"),
        Field::new("selectionSetName", "Edge Selection Set", FieldKind::Text),
        distance("depth0", "Negative Depth"),
        distance("depth1", "Positive Depth"),
        hidden("preview"),
    ]
}
