//! Loop Slice as a Mesh Stack op (`poly.loopSlice.item`, TYPE-IDS.md):
//! slices loops across the rings of the op's edges, through the direct
//! tool's engine (`loop_slice_cut`).
//!
//! Each chosen edge names one ring; a ring is cut once however many of
//! its edges are chosen. With no Selection every ring is cut (the edge
//! ops' "nothing chosen = whole mesh" rule). With Count above 1 the
//! slices are spaced evenly and Position is set aside, as when the tool's
//! Count changes (provisional, MOQ-35). Positions, when not empty, are the
//! slices' own places and set Count, Position and Mode aside (LMO-112). Mode
//! is stored by position
//! (0 Free, 1 Uniform, 2 Symmetry; MOQ-25). The slider-bar and profile
//! channels are saved and kept, not used.
use crate::mesh_stack_builtin::{check, choice, count, distance, finite};
use crate::mesh_stack_tools::{chosen_edges, hidden};
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, SelElement, Typed, TypedOp};
use crate::{LoopSlice, LoopSliceMode, Mesh, Result, Scene};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub(crate) const LOOP_SLICE: &str = "poly.loopSlice.item";
/// The most slices of one step.
const MOST_SLICES: u32 = 100;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct LoopSliceOp {
    pub count: u32,
    /// Where a single slice sits across its ring (1.0 = 100%).
    pub pos: f64,
    /// 0 Free, 1 Uniform, 2 Symmetry.
    pub mode: u32,
    /// Positions: each slice's place across its ring in percent, separated
    /// by spaces; empty leaves them to Count, Position and Mode.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub array: String,
    /// Slice Selected.
    pub select: bool,
    /// Keep Quads.
    pub quad: bool,
    /// Slice N-gon.
    pub ngon: bool,
    /// Inset.
    pub depth: f64,
    /// Preserve Curvature.
    pub curvature: bool,
    pub tension: f64,
    pub split: bool,
    pub caps: bool,
    pub gap: f64,
    // Saved and kept, not used.
    pub edit: u32,
    pub curr: u32,
    pub sx: u32,
    pub sy: u32,
    pub sw: u32,
    pub reversex: bool,
    pub reversey: bool,
    pub aspect: bool,
    pub new_sel: bool,
    pub draw_sliced: bool,
}
impl Default for LoopSliceOp {
    fn default() -> Self {
        let t = LoopSlice::default();
        Self {
            count: t.count() as u32,
            pos: t.positions[0],
            mode: 0,
            array: String::new(),
            select: t.slice_selected,
            quad: t.keep_quads,
            ngon: t.slice_ngon,
            depth: t.inset,
            curvature: t.preserve_curvature,
            tension: t.tension,
            split: t.split,
            caps: t.cap_sections,
            gap: t.gap,
            edit: 0,
            curr: 0,
            sx: t.slider_x as u32,
            sy: t.slider_y as u32,
            sw: t.length as u32,
            reversex: false,
            reversey: false,
            aspect: true,
            new_sel: t.select_new,
            draw_sliced: true,
        }
    }
}

/// Whether a scene has a Loop Slice step with Positions.
pub(crate) fn has_positions(scene: &Scene) -> bool {
    (scene.items.iter())
        .filter_map(|item| item.mesh_stack.as_ref())
        .flat_map(|stack| &stack.ops)
        .any(|op| op.kind.type_id() == LOOP_SLICE && op.kind.values().get("array").is_some())
}

/// The slices `text` names, as fractions.
fn positions(text: &str) -> Result<Vec<f64>> {
    let place = |word: &str| -> Result<f64> {
        let number = word.trim_end_matches('%').parse::<f64>().ok();
        number
            .filter(|p| *p > 0. && *p < 100.)
            .map(|p| p / 100.)
            .ok_or_else(|| {
                format!("Loop Slice Positions need percentages between 0 and 100, not “{word}”")
            })
    };
    let words = text.split([' ', ',', ';']).filter(|w| !w.is_empty());
    let places = words.map(place).collect::<Result<Vec<_>>>()?;
    if places.len() > MOST_SLICES as usize {
        return Err("Loop Slice takes up to 100 Positions".into());
    }
    Ok(places)
}

impl TypedOp for LoopSliceOp {
    fn field_unavailable(key: &str, values: &serde_json::Value) -> Option<String> {
        let own = values.get("array").and_then(|a| a.as_str());
        let set_aside = matches!(key, "count" | "pos" | "mode")
            && own.is_some_and(|text| !text.trim().is_empty());
        set_aside.then(|| "Clear Positions first".into())
    }

    fn validate(&self) -> Result<()> {
        positions(&self.array).map(|_| ())
    }

    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        finite(
            &[self.pos, self.depth, self.tension, self.gap],
            "Loop Slice values",
        )?;
        if !(1..=MOST_SLICES).contains(&self.count) {
            return Err("Loop Slice Count must be 1 to 100".into());
        }
        let mode = match self.mode {
            0 => LoopSliceMode::Free,
            1 => LoopSliceMode::Uniform,
            2 => LoopSliceMode::Symmetry,
            _ => {
                return Err("Loop Slice Mode must be 0 (Free), 1 (Uniform) or 2 (Symmetry)".into());
            }
        };
        let mut t = LoopSlice {
            mode,
            positions: vec![self.pos],
            slice_selected: self.select,
            keep_quads: self.quad,
            slice_ngon: self.ngon,
            preserve_curvature: self.curvature,
            tension: self.tension,
            inset: self.depth,
            split: self.split,
            cap_sections: self.caps,
            gap: self.gap,
            rings: chosen_edges(ctx),
            ..LoopSlice::default()
        };
        let own = positions(&self.array)?;
        if own.is_empty() {
            t.set_count(self.count as usize);
        } else {
            t.mode = LoopSliceMode::Free;
            t.positions = own;
        }
        t.normalize(0);
        if t.rings.is_empty() {
            return Ok(ctx.input.clone());
        }
        let reach = if ctx.selection.is_some() && ctx.element == SelElement::Edge {
            crate::slice::RingReach::SelectedEdges
        } else {
            crate::slice::RingReach::Picked
        };
        Ok(crate::slice::loop_slice_cut(ctx.input, &t, &[], reach)?.mesh)
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    let mut fields = vec![
        count("count", "Count", 1, MOST_SLICES),
        Field::new("pos", "Position", FieldKind::Percent),
        choice("mode", "Mode", &["Free", "Uniform", "Symmetry"]),
        Field::new("array", "Positions", FieldKind::Text),
        check("select", "Slice Selected"),
        check("quad", "Keep Quads"),
        check("ngon", "Slice N-gon"),
        distance("depth", "Inset"),
        check("curvature", "Preserve Curvature"),
        Field::new("tension", "Tension", FieldKind::Percent),
        check("split", "Split"),
        check("caps", "Cap Sections"),
        distance("gap", "Gap"),
    ];
    fields.extend(
        [
            "edit",
            "curr",
            "sx",
            "sy",
            "sw",
            "reversex",
            "reversey",
            "aspect",
            "newSel",
            "drawSliced",
        ]
        .map(hidden),
    );
    crate::meshop_types::with_element(
        vec![Arc::new(Typed::<LoopSliceOp>::new(
            LOOP_SLICE,
            "Loop Slice",
            "Edit",
            true,
            fields,
        ))],
        SelElement::Edge,
    )
}
