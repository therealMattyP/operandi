//! Offset Cut as a Mesh Stack op (GitHub #928), through the tool's engine
//! ([`crate::offset_cut`]). Our own step, like its tool. With no Selection
//! it cuts along the seam of the Boolean below it, so the strip follows
//! when the Boolean's cutter moves.
use crate::mesh_stack_builtin::{check, choice, count, distance};
use crate::mesh_stack_tools::chosen_edges;
use crate::meshop_selection::SelKind;
use crate::meshop_types::{OpContext, OpDef, OpNote, SelElement, Typed, TypedOp};
use crate::offset_cut::{MAX_ROWS, OffsetCutSettings, OffsetCutSides, offset_cut, seam_of};
use crate::slicing::boolean_seam::set_boolean_seam;
use crate::{Mesh, Result, Scene};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const OFFSET_CUT_ID: &str = "edge.offsetCut.item";
const ONE_SIDE: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct OffsetCutOp {
    pub width: f64,
    /// 0 Both Sides, 1 One Side.
    pub sides: u32,
    pub flip: bool,
    pub even_points: bool,
    pub rows: u32,
}
impl Default for OffsetCutOp {
    fn default() -> Self {
        let tool = OffsetCutSettings::default();
        Self {
            width: tool.width,
            sides: 0,
            flip: tool.flip,
            even_points: tool.even_points,
            rows: tool.rows,
        }
    }
}
impl TypedOp for OffsetCutOp {
    fn validate(&self) -> Result<()> {
        if self.sides > ONE_SIDE {
            return Err("Offset Cut Sides must be 0 (Both Sides) or 1 (One Side)".into());
        }
        if !(1..=MAX_ROWS).contains(&self.rows) {
            return Err(format!("Offset Cut Rows must be 1 to {MAX_ROWS}"));
        }
        Ok(())
    }
    fn field_unavailable(key: &str, values: &serde_json::Value) -> Option<String> {
        let one = values["sides"] == ONE_SIDE;
        match key {
            "flip" if !one => Some("Only with One Side".into()),
            "evenPoints" if one => Some("Only with Both Sides".into()),
            _ => None,
        }
    }
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let edges = match ctx.selection {
            None => seam_of(ctx.input, &[])?,
            Some(_) => chosen_edges(ctx),
        };
        let settings = OffsetCutSettings {
            width: self.width,
            sides: if self.sides == ONE_SIDE {
                OffsetCutSides::One
            } else {
                OffsetCutSides::Both
            },
            flip: self.flip,
            even_points: self.even_points,
            rows: self.rows,
        };
        let mut out = offset_cut(ctx.input, &edges, &settings)?;
        if let Some(narrowest) = out.narrowed(self.width) {
            ctx.note(OpNote {
                item: 0,
                text: format!(
                    "The strip is only {:.1}% of its Width where there was no room for more",
                    100. * narrowest / self.width
                ),
                problem: false,
            });
        }
        // A step above finds this seam with Select by Boolean Seam, whichever
        // edges the strip went along.
        set_boolean_seam(&mut out.mesh, out.seam.into_iter().collect());
        ctx.tag(&mut out.mesh, "new", out.strip);
        Ok(out.mesh)
    }
}

/// Whether a scene has an Offset Cut step, or a step that picks a Boolean's
/// seam.
pub(crate) fn has_offset_cut_steps(scene: &Scene) -> bool {
    let mut ops = (scene.items.iter())
        .filter_map(|item| item.mesh_stack.as_ref())
        .flat_map(|stack| &stack.ops);
    let mut picks = scene.selection_items.items.iter();
    ops.any(|op| op.kind.type_id() == OFFSET_CUT_ID)
        || picks.any(|pick| matches!(pick.kind, SelKind::BooleanSeam {}))
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    let fields = vec![
        distance("width", "Width"),
        choice("sides", "Sides", &["Both Sides", "One Side"]),
        check("flip", "Flip"),
        check("evenPoints", "Even Points"),
        count("rows", "Rows", 1, MAX_ROWS),
    ];
    let op = Typed::<OffsetCutOp>::new(OFFSET_CUT_ID, "Offset Cut", "Edge", true, fields)
        .with_groups(&[("new", "New Polygon")]);
    crate::meshop_types::with_element(vec![Arc::new(op)], SelElement::Edge)
}
