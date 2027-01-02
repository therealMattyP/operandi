//! Curve ops in the Mesh Stack (modelling-parity specs, CURVE-COMMANDS-2D-SHAPES v1
//! CC-70..75; CURVE-EXTRUDE-PEN-CLONE v1; Mesh Stack TYPE-IDS):
//!
//! - The six 2D curve shapes (Create/Curves): Circle, Ellipse,
//!   Rectangle, Diamond, N-Sided and Star, each one closed curve in a
//!   plane, with the reference's channels and defaults.
//! - The path tools as ops: Curve Extrude, Curve Clone and Pen Clone, with
//!   their path kept as the op's own points, or (Path Item, EC-02/EC-30)
//!   read live from a curve of another mesh item, so editing that curve
//!   re-runs the op.
//!
//! Every shape offers the "Curve" previous-op group (CC-75); the path ops
//! offer the Sweep's and Clone's groups.
use crate::curves::{CurveKind, bezier_points};
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, OpNote, Typed, TypedOp};
use crate::meshops::meshop_clone_effector::{EffectorRows, PivotRow, SCALE_PIVOTS};
use crate::path_tools::{self, PathKind, PathStretch, PathTool, ScalePivot};
use crate::{Face, Mesh, PolygonRepresentation, Result};
use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::sync::Arc;

/// The Bezier circle constant: handles at this fraction of the radius make
/// a quarter-circle span (0.5 × 0.5523 = 0.2761, CC-72).
pub const KAPPA: f64 = 0.552_284_749_830_793_4;

/// Points of a Spline circle (CC-74).
pub const SPLINE_CIRCLE_POINTS: usize = 16;

/// The shapes' Type choices (the full list, CC-74).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShapeType {
    #[default]
    Bezier,
    BSpline,
    Polyline,
    Spline,
}
impl ShapeType {
    pub const NAMES: [&'static str; 4] = ["Bezier", "B-Spline", "Polyline", "Spline"];
    fn from_index(i: u32) -> Self {
        match i {
            1 => Self::BSpline,
            2 => Self::Polyline,
            3 => Self::Spline,
            _ => Self::Bezier,
        }
    }
}

/// Which shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Circle,
    Ellipse,
    Rectangle,
    Diamond,
    NSided(u32),
    /// Sides, and the inner points' radius as a fraction of the outer.
    Star(u32, f64),
}
impl Shape {
    fn round(self) -> bool {
        matches!(self, Shape::Circle | Shape::Ellipse)
    }
}

/// The 2D plane of `axis` (its normal; 0 X, 1 Y, 2 Z): world directions
/// of the shape's u (Position X) and v (Position Y). Y is observed (the
/// shape in XZ, v along +Z); X and Z are provisional (CC-Q5).
pub fn plane_axes(axis: u32) -> (DVec3, DVec3) {
    match axis {
        0 => (DVec3::Y, DVec3::Z),
        2 => (DVec3::X, DVec3::Y),
        _ => (DVec3::X, DVec3::Z),
    }
}

/// The shape's corner (knot) points in 2D, centred on the origin: they
/// start at +v and turn toward +u (CC-73).
fn knots(shape: Shape, half: DVec2) -> Vec<DVec2> {
    let on =
        |angle: f64, scale: f64| DVec2::new(angle.sin() * half.x, angle.cos() * half.y) * scale;
    let tau = std::f64::consts::TAU;
    match shape {
        Shape::Circle | Shape::Ellipse | Shape::Diamond => {
            (0..4).map(|k| on(tau * k as f64 / 4., 1.)).collect()
        }
        // Corners from top-left, turning toward +u (provisional start).
        Shape::Rectangle => vec![
            DVec2::new(-half.x, half.y),
            DVec2::new(half.x, half.y),
            DVec2::new(half.x, -half.y),
            DVec2::new(-half.x, -half.y),
        ],
        Shape::NSided(n) => (0..n).map(|k| on(tau * k as f64 / n as f64, 1.)).collect(),
        Shape::Star(n, scale) => (0..2 * n)
            .map(|k| {
                let r = if k % 2 == 0 { 1. } else { scale };
                on(tau * k as f64 / (2 * n) as f64, r)
            })
            .collect(),
    }
}

/// One shape as a closed curve in 2D: its points and how they are drawn
/// (CC-72..74). A Type the shape doesn't offer falls back to Bezier.
pub fn shape_points(shape: Shape, kind: ShapeType, half: DVec2) -> (Vec<DVec2>, CurveKind) {
    let kind = match (shape.round(), kind) {
        (true, ShapeType::Spline) => ShapeType::Spline,
        (false, ShapeType::Polyline) => ShapeType::Polyline,
        _ => ShapeType::Bezier,
    };
    match kind {
        ShapeType::Spline => {
            let n = SPLINE_CIRCLE_POINTS;
            let points = (0..n)
                .map(|k| {
                    let a = std::f64::consts::TAU * k as f64 / n as f64;
                    DVec2::new(a.sin() * half.x, a.cos() * half.y)
                })
                .collect();
            (
                points,
                CurveKind::Curve {
                    start_control: false,
                    end_control: false,
                },
            )
        }
        ShapeType::Polyline => (knots(shape, half), CurveKind::Line),
        _ => {
            let k = knots(shape, half);
            let n = k.len();
            let anchors: Vec<[DVec3; 3]> = (0..n)
                .map(|i| {
                    let (prev, here, next) = (k[(i + n - 1) % n], k[i], k[(i + 1) % n]);
                    let (inn, out) = if shape.round() {
                        // Handles along the tangent (perpendicular to the
                        // radius), κ of the radius on that axis.
                        let t = DVec2::new(here.y / half.y * half.x, -here.x / half.x * half.y);
                        (here - t * KAPPA, here + t * KAPPA)
                    } else {
                        // Straight sides: both handles at the side's middle.
                        ((prev + here) / 2., (here + next) / 2.)
                    };
                    let p = |q: DVec2| DVec3::new(q.x, q.y, 0.);
                    [p(inn), p(here), p(out)]
                })
                .collect();
            let points = bezier_points(&anchors, true)
                .into_iter()
                .map(|q| DVec2::new(q.x, q.y))
                .collect();
            (points, CurveKind::Bezier)
        }
    }
}

/// The shape as a mesh: one closed curve polygon at `centre` (Position X/Y)
/// in the plane of `axis`.
pub fn shape_mesh(shape: Shape, kind: ShapeType, centre: DVec2, half: DVec2, axis: u32) -> Mesh {
    let (points, curve) = shape_points(shape, kind, half);
    let (u, v) = plane_axes(axis);
    let mut m = Mesh {
        vertices: points
            .iter()
            .map(|q| u * (q.x + centre.x) + v * (q.y + centre.y))
            .collect(),
        ..Default::default()
    };
    m.faces.push(Face {
        vertices: (0..points.len() as u32).collect(),
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    });
    m.attributes.representations = vec![PolygonRepresentation::Polyline {
        closed: true,
        curve,
    }];
    m
}

/// The new geometry appended to the op's input, tagged "Curve" (CC-75).
pub(crate) fn appended(ctx: &OpContext, g: Mesh) -> Result<Mesh> {
    let mut out = ctx.input.clone();
    let first = out.faces.len() as u32;
    crate::append_mesh(&mut out, g)?;
    let n = out.faces.len() as u32;
    ctx.tag(&mut out, "curve", first..n);
    Ok(out)
}

fn positive(v: f64, what: &str) -> Result<f64> {
    if v.is_finite() && v > 0. {
        Ok(v)
    } else {
        Err(format!("{what} must be more than 0"))
    }
}

macro_rules! shape_op {
    ($name:ident { $($field:ident : $ty:ty = $default:expr, $key:literal;)* } => |$s:ident| $shape:expr, $half:expr) => {
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            /// 0 Bezier, 1 B-Spline, 2 Polyline, 3 Spline (CC-74).
            #[serde(rename = "type")]
            pub kind: u32,
            #[serde(rename = "pos.X")]
            pub pos_x: f64,
            #[serde(rename = "pos.Y")]
            pub pos_y: f64,
            $(#[serde(rename = $key)] pub $field: $ty,)*
            /// The plane's normal: 0 X, 1 Y, 2 Z.
            pub axis: u32,
        }
        impl Default for $name {
            fn default() -> Self {
                Self { kind: 0, pos_x: 0., pos_y: 0., $($field: $default,)* axis: 1 }
            }
        }
        impl TypedOp for $name {
            fn run(&self, ctx: &OpContext) -> Result<Mesh> {
                let $s = self;
                crate::mesh_stack_builtin::finite(&[$s.pos_x, $s.pos_y], "Position")?;
                if $s.axis > 2 {
                    return Err("Axis must be 0 (X), 1 (Y) or 2 (Z)".into());
                }
                let shape: Shape = $shape;
                let half: DVec2 = $half;
                appended(
                    ctx,
                    shape_mesh(shape, ShapeType::from_index($s.kind), DVec2::new($s.pos_x, $s.pos_y), half, $s.axis),
                )
            }
        }
    };
}

shape_op!(CircleOp { radius: f64 = 0.5, "radius"; } => |s| Shape::Circle,
    DVec2::splat(positive(s.radius, "Radius")?));
shape_op!(EllipseOp { size_x: f64 = 1., "size.X"; size_y: f64 = 0.5, "size.Y"; } => |s| Shape::Ellipse,
    DVec2::new(positive(s.size_x, "Size X")?, positive(s.size_y, "Size Y")?) / 2.);
shape_op!(RectangleOp { size_x: f64 = 1., "size.X"; size_y: f64 = 1., "size.Y"; } => |s| Shape::Rectangle,
    DVec2::new(positive(s.size_x, "Size X")?, positive(s.size_y, "Size Y")?) / 2.);
shape_op!(DiamondOp { size_x: f64 = 1., "size.X"; size_y: f64 = 0.5, "size.Y"; } => |s| Shape::Diamond,
    DVec2::new(positive(s.size_x, "Size X")?, positive(s.size_y, "Size Y")?) / 2.);
shape_op!(NSidedOp { size_x: f64 = 1., "size.X"; size_y: f64 = 1., "size.Y"; sides: u32 = 8, "sides"; } => |s| {
        if !(3..=1000).contains(&s.sides) {
            return Err("Sides must be 3 to 1000".into());
        }
        Shape::NSided(s.sides)
    },
    DVec2::new(positive(s.size_x, "Size X")?, positive(s.size_y, "Size Y")?) / 2.);
shape_op!(StarOp { size_x: f64 = 1., "size.X"; size_y: f64 = 1., "size.Y"; scale: f64 = 0.5, "scale"; sides: u32 = 5, "sides"; } => |s| {
        if !(2..=1000).contains(&s.sides) {
            return Err("Sides must be 2 to 1000".into());
        }
        Shape::Star(s.sides, positive(s.scale, "Scale")?)
    },
    DVec2::new(positive(s.size_x, "Size X")?, positive(s.size_y, "Size Y")?) / 2.);

// ---- the path tools as ops ----

/// Curve Extrude / Curve Clone / Pen Clone as an op: the tool's values,
/// with its path in the mesh's own space.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PathOp {
    /// 0 Curve, 1 Bezier, 2 B-Spline, 3 Pen.
    #[serde(rename = "type")]
    pub kind: u32,
    /// The path's points (Hidden: set by the tool).
    pub points: Vec<[f64; 3]>,
    pub closed: bool,
    pub number: u32,
    pub auto: bool,
    /// Radians.
    pub smooth: f64,
    pub align: bool,
    pub local: bool,
    #[serde(rename = "byLength")]
    pub by_length: bool,
    /// Degrees.
    pub bank: f64,
    pub twist: f64,
    /// Sweep: Invert, Cap Start, Cap End; Clone: Invert Polygons.
    pub flip: bool,
    pub cap0: bool,
    pub cap1: bool,
    pub replace: bool,
    pub merge: bool,
    pub dist: f64,
    pub size: f64,
    /// The mesh item whose curve is the path (EC-02); 0 = the op's own
    /// points. Scenes saved before it read as 0.
    #[serde(default, rename = "curveItem")]
    pub curve_item: u64,
    /// Which of the Path Item's curves, counting from 0 (EC-02). Saved as
    /// the reference's `index` (clone-family settings list, research
    /// efb9744); scenes saved before read `curveIndex`.
    #[serde(default, rename = "index", alias = "curveIndex")]
    pub curve_index: u32,
    /// Start, End and Slide (EC-21): the stretch of the path used, as
    /// fractions of its length. Scenes saved before them read as the
    /// whole path (0, 1, 0).
    #[serde(default)]
    pub start: f64,
    #[serde(default = "whole_path_end")]
    pub end: f64,
    #[serde(default)]
    pub slide: f64,
    /// Align to Normal (EC-24). Scenes saved before it read as off. Saved
    /// as the reference's `orient`; older scenes read `alignNormal`.
    #[serde(default, rename = "orient", alias = "alignNormal")]
    pub align_normal: bool,
    /// Which of the Path Item's curves (EC-26): empty or "..." = all of
    /// them, else a comma list of indices and ranges ("1", "0,2", "0-1").
    #[serde(default)]
    pub curves: String,
    /// The clone effector's rows (Curve Clone, Pen Clone; clone-family
    /// settings list, research efb9744), as on the other clone ops
    /// (`meshop_clone_effector`). Scenes saved before them read as they
    /// were built: polygons, Bottom.
    #[serde(default, rename = "vertexOnly")]
    pub vertex_only: bool,
    /// Index into [`ScalePivot::ALL`].
    #[serde(default = "bottom_pivot", rename = "scalePivot")]
    pub scale_pivot: u32,
    /// Corner Scale (Pen paths, measured): on, a corner section or copy
    /// stretches across the bend so the width holds (miter); off, it
    /// keeps its own size (pinches). Older scenes read on, as built.
    #[serde(default = "on")]
    pub corner: bool,
    /// Curve Extrude's Sweep UVs: 0 None, 1 U, 2 V (measured). Older
    /// scenes read None, as built; new steps start at U.
    #[serde(default)]
    pub uvs: u32,
    /// Curve Extrude's Angle, radians: the profile turns about the path
    /// (measured).
    #[serde(default)]
    pub angle: f64,
    /// Curve Extrude's Curve Cage (ESR-08): a swept B-Spline or Bezier
    /// curve sweeps the lines between its points. Older scenes read off.
    #[serde(default)]
    pub cage: bool,
    /// The clone ops' Sources, as on the other clone ops.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<u64>,
    /// What becomes of Curve Extrude's source: 0 Extruded (the sweep starts
    /// on it, as built and in older scenes), [`KEEP`] or [`REMOVE`]. With
    /// those two the sweep has points of its own (LMO-147, 150).
    #[serde(default, skip_serializing_if = "is_first")]
    pub source: u32,
    /// Curve Extrude's Pivot: what sits on the path, an index into
    /// [`path_tools::SWEEP_PIVOTS`] (CES-41). Older scenes read Center.
    #[serde(default, skip_serializing_if = "is_first")]
    pub pivot: u32,
}
/// Whether a scene has a Curve Extrude step with a Pivot other than Center.
pub(crate) fn has_pivots(scene: &crate::Scene) -> bool {
    has_setting(scene, "pivot")
}
/// Whether a scene has a Curve Extrude step with a Source choice.
pub(crate) fn has_source_choices(scene: &crate::Scene) -> bool {
    has_setting(scene, "source")
}
/// Whether a Curve Extrude step saves `key`, which it only does when it isn't
/// at its first choice.
fn has_setting(scene: &crate::Scene, key: &str) -> bool {
    (scene.items.iter())
        .filter_map(|item| item.mesh_stack.as_ref())
        .flat_map(|stack| &stack.ops)
        .any(|op| op.kind.type_id() == CURVE_EXTRUDE && op.kind.values().get(key).is_some())
}
const CURVE_EXTRUDE: &str = "curve.extrude.item";
/// A sweep step's Source choices beside the one as built.
pub(crate) const KEEP: u32 = 1;
pub(crate) const REMOVE: u32 = 2;
fn is_first(choice: &u32) -> bool {
    *choice == 0
}
fn on() -> bool {
    true
}
/// Sweep UVs' choices (saved as the index).
const SWEEP_UVS: [path_tools::SweepUvs; 3] = [
    path_tools::SweepUvs::None,
    path_tools::SweepUvs::U,
    path_tools::SweepUvs::V,
];
/// Path Type's index for Pen.
const PEN_TYPE: u64 = 3;
/// A new Curve Extrude's Sweep UVs: U (the reference's default).
const NEW_SWEEP_UVS: u32 = 1;

/// The reference's Scale Pivot for the path clone ops, and how they were
/// built before it was a row: Bottom.
const BOTTOM_PIVOT: u32 = 2;
fn bottom_pivot() -> u32 {
    BOTTOM_PIVOT
}

/// End's value for the whole path (EC-21), for scenes saved before it.
fn whole_path_end() -> f64 {
    PathStretch::default().end
}
impl PathOp {
    fn defaults(kind: PathKind) -> Self {
        let t = PathTool::default();
        Self {
            kind: PathKind::ALL.iter().position(|&k| k == kind).unwrap_or(0) as u32,
            points: Vec::new(),
            closed: false,
            number: t.steps.number,
            auto: t.steps.automatic,
            smooth: t.steps.smoothing_angle.to_radians(),
            align: t.steps.align_to_path,
            // The live ops' own starting values (EC table, answered
            // 2026-12-05): Start at Source off, Cap Start on, Invert off,
            // unlike the extrude buttons (CX-01).
            local: false,
            by_length: false,
            bank: 0.,
            twist: 0.,
            flip: false,
            cap0: true,
            cap1: true,
            replace: false,
            merge: false,
            dist: 0.,
            size: 1.,
            curve_item: 0,
            curve_index: 0,
            start: t.curve.stretch.start,
            end: t.curve.stretch.end,
            slide: t.curve.stretch.slide,
            // The live op's observed starting value (EC table).
            align_normal: true,
            curves: String::new(),
            vertex_only: false,
            scale_pivot: BOTTOM_PIVOT,
            corner: true,
            uvs: NEW_SWEEP_UVS,
            angle: 0.,
            cage: false,
            sources: vec![],
            source: 0,
            pivot: 0,
        }
    }
    /// Vertex Only, applied as the other clone ops do.
    fn effector(&self) -> EffectorRows {
        EffectorRows {
            vertex_only: self.vertex_only,
            sources: self.sources.clone(),
            world: false,
        }
    }
    /// Refuses a Scale Pivot no choice names.
    fn check(&self) -> Result<()> {
        PivotRow {
            scale_pivot: self.scale_pivot,
        }
        .check()?;
        if self.uvs as usize >= SWEEP_UVS.len() {
            return Err("Sweep UVs must be 0 (None), 1 (U) or 2 (V)".into());
        }
        if self.source > REMOVE {
            return Err("Source must be 0 (Extruded), 1 (Keep) or 2 (Remove)".into());
        }
        if self.pivot as usize >= path_tools::SWEEP_PIVOTS.len() {
            return Err("Pivot must be 0 (Center) to 9 (Origin)".into());
        }
        crate::mesh_stack_builtin::finite(&[self.angle], "Angle")
    }
    /// The tool settings these values describe.
    pub fn tool(&self) -> PathTool {
        let mut t = PathTool::default();
        t.curve.kind = PathKind::ALL
            .get(self.kind as usize)
            .copied()
            .unwrap_or_default();
        t.curve.points = self.points.iter().map(|&p| DVec3::from_array(p)).collect();
        t.curve.closed = self.closed;
        t.curve.by_length = self.by_length;
        t.curve.live = true;
        t.curve.bank = self.bank;
        t.curve.twist = self.twist;
        t.curve.stretch = PathStretch {
            start: self.start,
            end: self.end,
            slide: self.slide,
        };
        t.steps.number = self.number;
        t.steps.automatic = self.auto;
        t.steps.smoothing_angle = self.smooth.to_degrees();
        t.steps.align_to_path = self.align;
        t.pen_align = self.align;
        t.steps.start_at_source = self.local;
        t.steps.align_to_normal = self.align_normal;
        t.sweep.invert = self.flip;
        t.sweep.cap_start = self.cap0;
        t.sweep.cap_end = self.cap1;
        t.sweep.size = self.size;
        t.sweep.uvs = SWEEP_UVS
            .get(self.uvs as usize)
            .copied()
            .unwrap_or_default();
        t.sweep.angle = self.angle.to_degrees();
        t.sweep.pivot = path_tools::SWEEP_PIVOTS
            .get(self.pivot as usize)
            .map_or_else(Default::default, |&(_, pivot)| pivot);
        t.sweep.cage = self.cage;
        t.corner_scale = self.corner;
        // The live op's Invert doesn't depend on the source's facing
        // (EC-30b).
        t.sweep.facing_free = true;
        t.clone.copies.replace_source = self.replace;
        t.clone.copies.flip = self.flip;
        t.clone.copies.merge = self.merge;
        t.clone.copies.distance = self.dist;
        t.clone.size = self.size;
        t.clone.all_on_path = true;
        t.clone.pivot = ScalePivot::ALL
            .get(self.scale_pivot as usize)
            .copied()
            .unwrap_or_default();
        t
    }
    /// The tool settings for each path to follow: the op's own path, or
    /// the Path Item's curves picked by Curves (EC-02, EC-26, EC-30: live,
    /// in this mesh's space). Empty passes the mesh through: the item is
    /// gone, isn't a mesh, has no curves, or Curves picks none (with a
    /// note on the step's row, SAFE-08). Curve Index has no effect
    /// (EC-26).
    pub fn tools_in(&self, ctx: &OpContext) -> Result<Vec<PathTool>> {
        self.check()?;
        let mut t = self.tool();
        if self.curve_item == 0 {
            return Ok(vec![t]);
        }
        // The live op is always spaced by length (EC-21).
        t.curve.by_length = true;
        let note = |text: String| {
            ctx.note(OpNote {
                item: self.curve_item,
                text,
                problem: true,
            });
            Ok(Vec::new())
        };
        let Some(link) = ctx.links.iter().find(|l| l.item == self.curve_item) else {
            return note("Path Item: the item is gone".into());
        };
        let source = match &link.source {
            Ok(s) => s,
            Err(why) => return note(format!("Path Item: {why}")),
        };
        let curves = crate::path_tools::from_curve::curves_in(&source.local_mesh());
        if curves.is_empty() {
            return note(format!("Path Item: {} has no curves", source.name));
        }
        let picks = match crate::mesh_stack_items::index_picks(&self.curves, curves.len()) {
            Ok(p) if p.is_empty() => {
                return note(format!(
                    "Curves “{}”: {} has curves 0 to {}",
                    self.curves,
                    source.name,
                    curves.len() - 1
                ));
            }
            Ok(p) => p,
            Err(why) => return note(format!("Curves: {why}")),
        };
        picks
            .into_iter()
            .map(|i| {
                let mut one = t.clone();
                crate::path_tools::from_curve::copy_shape(&mut one.curve, &curves[i].1)?;
                Ok(one)
            })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CurveExtrudeOp(pub PathOp);
impl Default for CurveExtrudeOp {
    fn default() -> Self {
        Self(PathOp::defaults(PathKind::Curve))
    }
}
impl TypedOp for CurveExtrudeOp {
    /// UIC-117: Corner Scale only applies to Pen paths (type 3); Sweep UVs
    /// not with an Angle.
    fn field_unavailable(key: &str, values: &serde_json::Value) -> Option<String> {
        let pen = values.get("type").and_then(|t| t.as_u64()) == Some(PEN_TYPE);
        let turned = values.get("angle").and_then(|a| a.as_f64()).unwrap_or(0.) != 0.;
        match key {
            "corner" if !pen => Some("Only Pen paths have corners".into()),
            // MFP-Q9e: UVs on a turned profile aren't measured to a rule.
            "uvs" if turned => {
                Some("Sweep UVs aren't written while Angle turns the profile".into())
            }
            _ => None,
        }
    }
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let tools: Vec<PathTool> = self
            .0
            .tools_in(ctx)?
            .into_iter()
            .filter(PathTool::has_path)
            .collect();
        let Some((first, mut copied)) = tools.split_first() else {
            return Ok(ctx.input.clone());
        };
        let faces = ctx.chosen_or_all()?;
        let mut out = ctx.input.clone();
        let mut swept = Cow::Borrowed(ctx.input);
        let (mut caps, mut sides) = (Vec::new(), Vec::new());
        if self.0.source == KEEP {
            copied = &tools;
            // A curve goes, but its points stay, and only the lines
            // between them are swept (LMO-151, 152).
            swept = Cow::Owned(lines_of_curves(ctx.input));
            let curves = faces.iter().map(|&f| f as usize);
            out.remove_faces(&curves.filter(|&f| ctx.input.is_polyline(f)).collect())?;
        } else if self.0.source == REMOVE {
            copied = &tools;
            out.remove_faces(&faces.iter().map(|&f| f as usize).collect())?;
            out = without_freed_points(ctx.input, out)?;
        } else {
            let r = crate::path_tools::sweep_geometry(ctx.input, &faces, first)?;
            out = r.mesh;
            caps.extend(&r.end_caps);
            sides.extend(
                (r.first_new..out.faces.len() as u32)
                    .filter(|f| !r.end_caps.contains(f))
                    .filter(|&f| !out.is_polyline(f as usize)),
            );
        }
        // Every further curve sweeps its own copy of the source (EC-26).
        for t in copied {
            let (copy, copy_faces) = source_copy(&swept, &faces)?;
            let r = crate::path_tools::sweep_geometry(&copy, &copy_faces, t)?;
            let base = out.faces.len() as u32;
            let made = r.mesh.faces.len() as u32;
            sides.extend(
                (0..made)
                    .filter(|f| !r.end_caps.contains(f))
                    .map(|f| f + base),
            );
            caps.extend(r.end_caps.iter().map(|f| f + base));
            crate::mesh_attributes::append_mesh(&mut out, r.mesh)?;
        }
        ctx.tag(&mut out, "capEnd", caps.iter().copied());
        ctx.tag(&mut out, "caps", caps.iter().copied());
        ctx.tag(&mut out, "sides", sides);
        Ok(out)
    }
}

/// `mesh`, made from `before` by taking polygons away, without the points
/// that only those used. Its first points must still be `before`'s.
pub(crate) fn without_freed_points(before: &Mesh, mesh: Mesh) -> Result<Mesh> {
    let (then, now) = (before.used_points(), mesh.used_points());
    let stays = |&v: &usize| now[v] || !then.get(v).copied().unwrap_or(true);
    let kept: Vec<usize> = (0..mesh.vertices.len()).filter(stays).collect();
    if kept.len() == mesh.vertices.len() {
        return Ok(mesh);
    }
    crate::mesh_cleanup::remap_points(&mesh, &kept)
}

/// `mesh` with its smooth curves as the lines between their points.
pub(crate) fn lines_of_curves(mesh: &Mesh) -> Mesh {
    let mut lines = mesh.clone();
    for kind in &mut lines.attributes.representations {
        if let PolygonRepresentation::Polyline { curve, .. } = kind {
            *curve = CurveKind::Line;
        }
    }
    lines
}

/// A mesh of just `faces` of `mesh` (their polygons, or their curves when
/// there are only curves), and its polygon numbers: a free-standing copy of
/// the source to sweep along a further curve.
fn source_copy(mesh: &Mesh, faces: &[u32]) -> Result<(Mesh, Vec<u32>)> {
    use crate::clipboard::KeptFace;
    let is_polygon = |f: usize| f < mesh.faces.len() && !mesh.is_polyline(f);
    let only_curves = !faces.iter().any(|&f| is_polygon(f as usize));
    let kept: Vec<KeptFace> = faces
        .iter()
        .map(|&f| f as usize)
        .filter(|&f| only_curves || is_polygon(f))
        .map(|f| KeptFace {
            source: f,
            corners: (0..mesh.faces[f].vertices.len()).collect(),
        })
        .collect();
    let (copy, _) = crate::clipboard::subset(mesh, &kept, &Default::default())?;
    let all = (0..copy.faces.len() as u32).collect();
    Ok((copy, all))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CurveCloneOp(pub PathOp);
impl Default for CurveCloneOp {
    fn default() -> Self {
        Self(PathOp::defaults(PathKind::Curve))
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PenCloneOp(pub PathOp);
impl Default for PenCloneOp {
    fn default() -> Self {
        Self(PathOp::defaults(PathKind::Pen))
    }
}
fn clone_run(op: &PathOp, ctx: &OpContext, pen: bool) -> Result<Mesh> {
    let mut tools = op.tools_in(ctx)?;
    if pen {
        // Pen Clone: one copy per point, whatever the Path Item's curve.
        for t in &mut tools {
            t.curve.kind = PathKind::Pen;
        }
    }
    tools.retain(PathTool::has_path);
    if tools.is_empty() {
        return Ok(ctx.input.clone());
    }
    let source = op.effector().original(ctx)?;
    // Copies of a Source hang on the point this mesh's own would, always at
    // its bottom (LMO-132).
    let mut placed_like = source.faces.clone();
    if source.from_sources {
        placed_like = (0..ctx.input.faces.len()).collect();
        for t in &mut tools {
            t.clone.pivot = ScalePivot::Bottom;
        }
    }
    let Some(t) = tools.first() else {
        return Ok(ctx.input.clone());
    };
    // One set of copies per curve, all from the same source (EC-26).
    let mut placed = Vec::new();
    for one in &tools {
        placed.extend(crate::path_tools::clone_transforms(
            ctx.input,
            &placed_like,
            one,
        )?);
    }
    let r = crate::duplicate::copy_faces(
        &source.mesh,
        &source.faces,
        &placed,
        &source.copies(&t.clone.copies),
        crate::duplicate::WeldAt::Original,
        t.clone.copies.distance,
    )?;
    if op.vertex_only {
        return op.effector().points_only(r.mesh, r.new_faces);
    }
    let mut out = r.mesh;
    let end = out.faces.len() as u32;
    let start = end.saturating_sub(r.new_faces as u32);
    ctx.tag(&mut out, "clone", start..end);
    Ok(out)
}
impl TypedOp for CurveCloneOp {
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        clone_run(&self.0, ctx, false)
    }
}
impl TypedOp for PenCloneOp {
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        clone_run(&self.0, ctx, true)
    }
}

fn field(key: &'static str, label: &'static str, kind: FieldKind) -> Field {
    Field::new(key, label, kind)
}

fn shape_fields(extra: Vec<Field>) -> Vec<Field> {
    let mut f = vec![
        field(
            "type",
            "Type",
            FieldKind::Choice(ShapeType::NAMES.iter().map(|n| (*n).into()).collect()),
        ),
        field("pos.X", "Position X", FieldKind::Distance),
        field("pos.Y", "Position Y", FieldKind::Distance),
    ];
    f.extend(extra);
    f.push(field(
        "axis",
        "Axis",
        FieldKind::Choice(vec!["X".into(), "Y".into(), "Z".into()]),
    ));
    f
}

fn path_fields(sweep: bool, pen: bool) -> Vec<Field> {
    // Values a kind doesn't use are kept but not shown (Hidden), so every
    // saved value has a field.
    let shown = |on: bool, f: Field| {
        if on {
            f
        } else {
            Field {
                kind: FieldKind::Hidden,
                ..f
            }
        }
    };
    vec![
        shown(
            !pen,
            field(
                "type",
                "Path Type",
                FieldKind::Choice(PathKind::ALL.iter().map(|k| k.label().into()).collect()),
            ),
        ),
        field("curveItem", "Path Item", FieldKind::Item),
        // EC-26: Curves picks the Path Item's curves; Curve Index is kept
        // for saved scenes but has no effect.
        field("curves", "Curves", FieldKind::Text),
        field("index", "Curve Index", FieldKind::Hidden),
        // EC-21: the order the Curve Slice step shows them in.
        field("slide", "Slide", FieldKind::Percent),
        field("start", "Start", FieldKind::Percent),
        field("end", "End", FieldKind::Percent),
        field("points", "Path", FieldKind::Hidden),
        field("closed", "Closed", FieldKind::Check),
        shown(
            !pen,
            field(
                "number",
                "Steps",
                FieldKind::Count {
                    min: 1,
                    max: 10_000,
                },
            ),
        ),
        shown(!pen, field("auto", "Automatic", FieldKind::Check)),
        shown(!pen, field("smooth", "Smoothing Angle", FieldKind::Angle)),
        shown(!pen, field("byLength", "By Length", FieldKind::Check)),
        shown(!pen, field("local", "Start at Source", FieldKind::Check)),
        field(
            "align",
            if pen { "Align" } else { "Align to Path" },
            FieldKind::Check,
        ),
        field("orient", "Align to Normal", FieldKind::Check),
        field("bank", "Bank", FieldKind::Number),
        field("twist", "Twist", FieldKind::Number),
        field(
            "flip",
            if sweep { "Invert" } else { "Invert Polygons" },
            FieldKind::Check,
        ),
        shown(sweep, field("cap0", "Cap Start", FieldKind::Check)),
        shown(sweep, field("cap1", "Cap End", FieldKind::Check)),
        shown(!sweep, field("replace", "Replace Source", FieldKind::Check)),
        shown(!sweep, field("merge", "Merge Vertices", FieldKind::Check)),
        shown(!sweep, field("dist", "Distance", FieldKind::Distance)),
        field("size", "Size", FieldKind::Percent),
        shown(
            sweep,
            field(
                "uvs",
                "Sweep UVs",
                FieldKind::Choice(vec!["None".into(), "U".into(), "V".into()]),
            ),
        ),
        shown(
            sweep,
            field(
                "pivot",
                "Pivot",
                FieldKind::Choice(
                    (path_tools::SWEEP_PIVOTS.iter())
                        .map(|(name, _)| (*name).into())
                        .collect(),
                ),
            ),
        ),
        shown(sweep, field("angle", "Angle", FieldKind::Angle)),
        shown(sweep, field("cage", "Curve Cage", FieldKind::Check)),
        shown(
            sweep,
            field(
                "source",
                "Source",
                FieldKind::Choice(["Extruded", "Keep", "Remove"].map(Into::into).to_vec()),
            ),
        ),
        // Corner Scale: Pen Clone, and Curve Extrude on a Pen path.
        shown(
            sweep || pen,
            field("corner", "Corner Scale", FieldKind::Check),
        ),
        // The clone effector's rows (MFP settings list), on the clone ops.
        shown(!sweep, field("sources", "Sources", FieldKind::Items)),
        shown(!sweep, field("vertexOnly", "Vertex Only", FieldKind::Check)),
        shown(
            !sweep,
            field(
                "scalePivot",
                "Scale Pivot",
                FieldKind::Choice(SCALE_PIVOTS.iter().map(|n| (*n).into()).collect()),
            ),
        ),
    ]
}

pub(crate) const CURVE_GROUP: &[(&str, &str)] = &[("curve", "Curve")];
const SWEEP_GROUPS: &[(&str, &str)] =
    &[("caps", "Caps"), ("capEnd", "Cap End"), ("sides", "Sides")];
const CLONE_GROUP: &[(&str, &str)] = &[("clone", "Cloned Polygons")];

/// The curve ops, for the MeshOp type table.
/// The Add Operator folder of the curve steps.
pub(crate) const CURVES: &str = "Create/Curves";

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    let size = |_: f64| {
        vec![
            field("size.X", "Size X", FieldKind::Distance),
            field("size.Y", "Size Y", FieldKind::Distance),
        ]
    };
    let mut nsided = size(1.);
    nsided.push(field(
        "sides",
        "Sides",
        FieldKind::Count { min: 3, max: 1000 },
    ));
    let mut star = size(1.);
    star.push(field("scale", "Scale", FieldKind::Percent));
    star.push(field(
        "sides",
        "Sides",
        FieldKind::Count { min: 2, max: 1000 },
    ));
    vec![
        Arc::new(
            Typed::<CircleOp>::new(
                "curve.circle.item",
                "Circle",
                CURVES,
                false,
                shape_fields(vec![field("radius", "Radius", FieldKind::Distance)]),
            )
            .with_groups(CURVE_GROUP),
        ),
        Arc::new(
            Typed::<EllipseOp>::new(
                "curve.ellipse.item",
                "Ellipse",
                CURVES,
                false,
                shape_fields(size(0.5)),
            )
            .with_groups(CURVE_GROUP),
        ),
        Arc::new(
            Typed::<RectangleOp>::new(
                "curve.rectangle.item",
                "Rectangle",
                CURVES,
                false,
                shape_fields(size(1.)),
            )
            .with_groups(CURVE_GROUP),
        ),
        Arc::new(
            Typed::<DiamondOp>::new(
                "curve.diamond.item",
                "Diamond",
                CURVES,
                false,
                shape_fields(size(0.5)),
            )
            .with_groups(CURVE_GROUP),
        ),
        Arc::new(
            Typed::<NSidedOp>::new(
                "curve.nsided.item",
                "N-Sided",
                CURVES,
                false,
                shape_fields(nsided),
            )
            .with_groups(CURVE_GROUP),
        ),
        Arc::new(
            Typed::<StarOp>::new("curve.star.item", "Star", CURVES, false, shape_fields(star))
                .with_groups(CURVE_GROUP),
        ),
        Arc::new(
            Typed::<CurveExtrudeOp>::new(
                CURVE_EXTRUDE,
                "Curve Extrude",
                "Duplicate",
                true,
                path_fields(true, false),
            )
            .with_groups(SWEEP_GROUPS),
        ),
        Arc::new(
            Typed::<CurveCloneOp>::new(
                "curve.clone.item",
                "Curve Clone",
                "Duplicate",
                true,
                path_fields(false, false),
            )
            .with_groups(CLONE_GROUP),
        ),
        Arc::new(
            Typed::<PenCloneOp>::new(
                "pen.clone.item",
                "Pen Clone",
                "Duplicate",
                true,
                path_fields(false, true),
            )
            .with_groups(CLONE_GROUP),
        ),
    ]
}
