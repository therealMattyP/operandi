//! Freeze as a Mesh Stack op (`freeze.meshop.item`, meshops full pass
//! 2026-12-16, CATALOGUE "Freeze", GAPS C-high): turns subdivision
//! polygons, curves and live patches into plain polygons part way up the
//! stack, so the ops above it work on the frozen shape. It runs the same
//! Freeze as the direct command (transforms/freeze.rs, FRZ-01..10), at
//! the mesh item's own subdivision settings. Only where it cuts curves is
//! the step's own (`curve_tools/curve_walk.rs`, FZC-01..12).
//!
//! - Selection input (polygons, MFP-11): only the picked polygons freeze;
//!   none picked freezes the whole mesh.
//! - One check per kind (Subdivs, Catmull-Clark, Curves, Bezier, B-Spline,
//!   Spline Patch), all on: a kind that's off is left as it is.
//! - Nothing to freeze is not an error here: the mesh passes on unchanged.
//!
//! Provisional (MFP-Q9 in docs/SPECIFICATION_QUESTIONS.md): Polyline, Text
//! and Curve Fill are stored but greyed (Operandi's lines are already
//! straight; its Text and Curve Fill ops already make polygons); the two
//! unlabelled reference values `drill` and `axis` are not kept.
use crate::freeze::{
    CurveCuts, FreezeCurves, FreezeOptions, FreezeScope, MAX_REFINEMENT_DEGREES,
    MIN_REFINEMENT_DEGREES, NOTHING_TO_FREEZE,
};
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, Typed, TypedOp};
use crate::subdivision::{BoundaryRule, SubdivisionSettings};
use crate::{Mesh, PolygonRepresentation, Result};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// The saved type id (reference name map).
pub const FREEZE_OP_ID: &str = "freeze.meshop.item";
/// Curve Refinement Angle default, radians (5 degrees, CATALOGUE).
const DEFAULT_REFINEMENT: f64 = 0.087266;

/// Freeze's values, under the reference's keys (CATALOGUE "Freeze").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct FreezeOp {
    /// Subdivision polygons.
    pub subdiv: bool,
    /// Catmull-Clark polygons.
    pub psubdiv: bool,
    /// Curves (Operandi's Curve kind).
    pub curve: bool,
    pub bezier: bool,
    #[serde(rename = "BSpline")]
    pub bspline: bool,
    /// Live patches.
    pub spatch: bool,
    /// Stored only (greyed, see the module notes).
    pub line: bool,
    pub text: bool,
    #[serde(rename = "curveFill")]
    pub curve_fill: bool,
    /// Curves freeze as 0 Faces or 1 Polylines.
    pub face: u32,
    /// Fixed Spans: every span gets the same number of steps, half a turn
    /// divided by the angle (FZC-01).
    pub fixed: bool,
    /// Curve Refinement Angle, radians.
    pub cangle: f64,
}
impl Default for FreezeOp {
    fn default() -> Self {
        Self {
            subdiv: true,
            psubdiv: true,
            curve: true,
            bezier: true,
            bspline: true,
            spatch: true,
            line: true,
            text: true,
            curve_fill: true,
            face: 0,
            fixed: false,
            cangle: DEFAULT_REFINEMENT,
        }
    }
}

impl FreezeOp {
    /// Whether polygon `f` of `mesh` is of a kind this op freezes.
    fn freezes(&self, mesh: &Mesh, f: usize) -> bool {
        use crate::curves::CurveKind;
        match mesh.attributes.representations.get(f) {
            Some(PolygonRepresentation::Subdivs) => self.subdiv,
            Some(PolygonRepresentation::CatmullClark) => self.psubdiv,
            Some(PolygonRepresentation::Patch) => self.spatch,
            Some(PolygonRepresentation::Polyline { curve, .. }) => match curve {
                CurveKind::Curve { .. } => self.curve,
                CurveKind::Bezier => self.bezier,
                CurveKind::BSpline => self.bspline,
                CurveKind::Line => false,
            },
            _ => false,
        }
    }
    fn options(&self) -> Result<FreezeOptions> {
        let curves_as = match self.face {
            0 => FreezeCurves::Faces,
            1 => FreezeCurves::Polylines,
            _ => return Err("Freeze Curves As must be 0 (Faces) or 1 (Polylines)".into()),
        };
        if !self.cangle.is_finite() {
            return Err("Freeze needs a finite Curve Refinement Angle".into());
        }
        Ok(FreezeOptions {
            curves_as,
            tessellation: true,
            fixed_spans: self.fixed,
            refinement_degrees: self
                .cangle
                .to_degrees()
                .clamp(MIN_REFINEMENT_DEGREES, MAX_REFINEMENT_DEGREES),
        })
    }
}

impl TypedOp for FreezeOp {
    fn field_unavailable(key: &str, _values: &serde_json::Value) -> Option<String> {
        match key {
            "line" => Some("Polylines are already straight: nothing to freeze".into()),
            "text" | "curveFill" => {
                Some("Operandi's Text and Curve Fill ops already make polygons".into())
            }
            _ => None,
        }
    }
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        // The item's subdivision settings come through `ctx.reads`.
        self.freeze(ctx, &settings_from(ctx.reads))
    }
}

impl FreezeOp {
    fn freeze(&self, ctx: &OpContext, settings: &SubdivisionSettings) -> Result<Mesh> {
        let input = ctx.input;
        let options = self.options()?;
        let candidates: Vec<u32> = match ctx.selection {
            Some(picked) => picked.to_vec(),
            None => (0..input.faces.len() as u32).collect(),
        };
        let chosen: Vec<u32> = candidates
            .into_iter()
            .filter(|&f| self.freezes(input, f as usize))
            .collect();
        if chosen.is_empty() {
            return Ok(input.clone());
        }
        let cuts = CurveCuts::Step {
            angle: options.refinement_degrees.to_radians(),
        };
        let scope = FreezeScope::Polygons(chosen);
        match crate::freeze::freeze_with(input, settings, &options, &scope, cuts) {
            Ok(out) => Ok(out),
            // A stack re-runs: nothing to freeze just passes the mesh on.
            Err(why) if why.starts_with(NOTHING_TO_FREEZE) => Ok(input.clone()),
            Err(why) => Err(why),
        }
    }
}

/// How many numbers [`settings_reads`] gives.
const SETTINGS_READS: usize = 6;

/// The mesh item's subdivision settings as numbers for `ctx.reads`.
fn settings_reads(settings: &SubdivisionSettings) -> Vec<f64> {
    let rule = |r: BoundaryRule| match r {
        BoundaryRule::Crease => 0.,
        BoundaryRule::Smooth => 1.,
        BoundaryRule::CreaseEdges => 2.,
    };
    vec![
        f64::from(settings.subdivision_level),
        f64::from(settings.catmull_clark_level),
        rule(settings.boundary_rule),
        rule(settings.uv_boundary_rule),
        if settings.linear_uvs { 1. } else { 0. },
        f64::from(settings.patch_subdivisions),
    ]
}

/// [`settings_reads`] read back; a new mesh's settings when missing.
fn settings_from(reads: &[f64]) -> SubdivisionSettings {
    let mut s = SubdivisionSettings::default();
    if reads.len() < SETTINGS_READS {
        return s;
    }
    let rule = |v: f64| match v as u32 {
        1 => BoundaryRule::Smooth,
        2 => BoundaryRule::CreaseEdges,
        _ => BoundaryRule::Crease,
    };
    s.subdivision_level = reads[0] as u8;
    s.catmull_clark_level = reads[1] as u8;
    s.boundary_rule = rule(reads[2]);
    s.uv_boundary_rule = rule(reads[3]);
    s.linear_uvs = reads[4] != 0.;
    s.patch_subdivisions = reads[5] as u32;
    s
}

/// Freeze's table entry: the typed op plus the scene read of the item's
/// subdivision settings.
struct FreezeDef(Typed<FreezeOp>);
impl OpDef for FreezeDef {
    fn id(&self) -> &str {
        self.0.id()
    }
    fn label(&self) -> &str {
        self.0.label()
    }
    fn folder(&self) -> &str {
        self.0.folder()
    }
    fn takes_selection(&self) -> bool {
        true
    }
    fn fields(&self) -> &[Field] {
        self.0.fields()
    }
    fn defaults(&self) -> serde_json::Value {
        self.0.defaults()
    }
    fn read(&self, version: u32, values: &serde_json::Value) -> Result<serde_json::Value> {
        self.0.read(version, values)
    }
    fn field_unavailable(&self, key: &str, values: &serde_json::Value) -> Option<String> {
        self.0.field_unavailable(key, values)
    }
    fn scene_reads(
        &self,
        _values: &serde_json::Value,
        scene: &crate::Scene,
        item: u64,
    ) -> Vec<f64> {
        let settings = scene
            .item(item)
            .and_then(|i| i.subdivision.clone())
            .unwrap_or_default();
        settings_reads(&settings)
    }
    fn run(&self, ctx: &OpContext, values: &serde_json::Value) -> Result<Mesh> {
        self.0.run(ctx, values)
    }
}

fn fields() -> Vec<Field> {
    let check = |key, label| Field::new(key, label, FieldKind::Check);
    vec![
        check("subdiv", "Subdivs"),
        check("psubdiv", "Catmull-Clark"),
        check("curve", "Curves"),
        check("bezier", "Bezier"),
        check("BSpline", "B-Spline"),
        check("spatch", "Spline Patch"),
        check("line", "Polyline"),
        check("text", "Text"),
        check("curveFill", "Curve Fill"),
        Field::new(
            "face",
            "Freeze Curves As",
            FieldKind::Choice(vec!["Faces".into(), "Polylines".into()]),
        ),
        check("fixed", "Fixed Spans"),
        Field::new("cangle", "Curve Refinement Angle", FieldKind::Angle),
    ]
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    vec![Arc::new(FreezeDef(Typed::new(
        FREEZE_OP_ID,
        "Freeze",
        "Edit",
        true,
        fields(),
    )))]
}
