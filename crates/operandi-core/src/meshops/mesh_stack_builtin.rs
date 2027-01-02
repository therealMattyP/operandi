//! Operandi's own MeshOp types (Mesh Stack v1, SCOPE Stage 0 first batch):
//! their values and how they run. Each is a [`TypedOp`] with a table entry
//! in [`builtin`]; the stack itself lives in `mesh_stack.rs`.
//!
//! The ops call the direct tools' kernels (`bevel_geometry_applied`,
//! `smooth_shift_geometry`, `copy_faces` ...), never their live sessions.
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, Typed, TypedOp};
use crate::meshops::meshop_clone_effector::{EffectorRows, Original, PivotRow};
use crate::{Mesh, Result};
use glam::{DMat4, DVec3};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub(crate) fn finite(values: &[f64], what: &str) -> Result<()> {
    if values.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(format!("{what} must be a finite number"))
    }
}

/// Bevel-like results: `front` = the moved polygons, `sides` = the new
/// polygons around them (provisional, MOQ-22: new polygons past the
/// input's count that aren't fronts).
pub(crate) fn front_and_sides(ctx: &OpContext, mut mesh: Mesh, front: &[u32]) -> Mesh {
    let n = ctx.input.faces.len() as u32;
    // A flag per polygon: scanning `front` for each new polygon is
    // quadratic on a dense mesh.
    let mut is_front = vec![false; mesh.faces.len()];
    for &f in front {
        if let Some(flag) = is_front.get_mut(f as usize) {
            *flag = true;
        }
    }
    let sides: Vec<u32> = (n..mesh.faces.len() as u32)
        .filter(|&f| !is_front[f as usize])
        .collect();
    ctx.tag(&mut mesh, "front", front.iter().copied());
    ctx.tag(&mut mesh, "sides", sides);
    mesh
}
/// Clone ops' groups (PG table): `clone` = every copy, `clone1`.. = each
/// copy in order; the original is not a clone.
fn clones(ctx: &OpContext, mut mesh: Mesh, new_faces: usize, per_copy: usize) -> Mesh {
    let copies = new_faces.checked_div(per_copy).unwrap_or(0);
    let end = mesh.faces.len() as u32;
    // Copies land after the input's polygons; anything else (merged
    // away) gets no groups rather than wrong ones.
    let Some(start) = end.checked_sub(new_faces as u32) else {
        return mesh;
    };
    ctx.tag(&mut mesh, "clone", start..end);
    if copies > 0 && new_faces.is_multiple_of(copies) {
        let per = (new_faces / copies) as u32;
        for k in 0..copies as u32 {
            let a = start + k * per;
            ctx.tag(&mut mesh, &format!("clone{}", k + 1), a..a + per);
        }
    }
    mesh
}

// Op values use the reference tools' attribute names (registry thread,
// MESHOPS-NAMES 2026-11-11), so `item.channel <name> <value> item:<op>`
// ports. Distances in metres, angles in radians, percents as fractions
// (1.0 = 100%). Only the attributes Operandi builds are stored; an
// unknown name is refused.

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SmoothShiftOp {
    pub shift: f64,
    /// 1.0 = 100%.
    pub scale: f64,
    /// Max. Smoothing Angle, radians.
    pub max_angle: f64,
    pub thicken: bool,
    pub sharp: bool,
    pub angle_weight: bool,
    pub both_sides: bool,
}
impl Default for SmoothShiftOp {
    fn default() -> Self {
        let p = crate::SmoothShiftParameters::default();
        Self {
            shift: p.offset,
            scale: p.scale,
            max_angle: p.angle.to_radians(),
            thicken: p.thicken,
            sharp: p.sharp,
            angle_weight: p.angle_weight,
            both_sides: p.both_sides,
        }
    }
}

/// Mirror's values. The effector rows are flattened in, so unknown names
/// aren't refused on load (serde can't do both); edits still refuse them
/// (`OpKind::with_values`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MirrorOp {
    /// 0 X, 1 Y, 2 Z: the plane's normal.
    pub axis: u32,
    #[serde(rename = "cenX")]
    pub cen_x: f64,
    #[serde(rename = "cenY")]
    pub cen_y: f64,
    #[serde(rename = "cenZ")]
    pub cen_z: f64,
    /// Merge Vertices on the plane, within `dist`.
    pub merge: bool,
    pub dist: f64,
    /// Mode (`frot`): 0 Axis, 1 Free Rotation (the Mirror tool's MR-23),
    /// 2 Three Points (measured, research cf_rot_mirror_all.json).
    #[serde(default)]
    pub frot: u32,
    /// Radians the plane turns about its hinge (MR-21).
    #[serde(default)]
    pub angle: f64,
    /// Free Rotation: the plane's Left and Up directions (MR-23); Three
    /// Points: the Left and Up positions, taken as points on the plane.
    /// Not shown, as in the reference.
    #[serde(rename = "leftX", default)]
    pub left_x: f64,
    #[serde(rename = "leftY", default = "one")]
    pub left_y: f64,
    #[serde(rename = "leftZ", default)]
    pub left_z: f64,
    #[serde(rename = "upX", default)]
    pub up_x: f64,
    #[serde(rename = "upY", default)]
    pub up_y: f64,
    #[serde(rename = "upZ", default = "one")]
    pub up_z: f64,
    /// Slice at Plane (#1701): cut the polygons along the plane first and
    /// drop their far part. Written only when on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub slice: bool,
    /// Keep Side: 0 Positive (where the plane faces), 1 Negative.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub side: u32,
    #[serde(default)]
    pub replace: bool,
    #[serde(default)]
    pub flip: bool,
    #[serde(flatten)]
    pub effector: EffectorRows,
}
fn is_zero(n: &u32) -> bool {
    *n == 0
}
fn one() -> f64 {
    1.
}
impl Default for MirrorOp {
    fn default() -> Self {
        let tool = crate::duplicate::Mirror::default();
        Self {
            axis: 0,
            cen_x: 0.,
            cen_y: 0.,
            cen_z: 0.,
            merge: tool.copies.merge,
            dist: tool.copies.distance,
            frot: 0,
            angle: 0.,
            left_x: 0.,
            left_y: 1.,
            left_z: 0.,
            up_x: 0.,
            up_y: 0.,
            up_z: 1.,
            slice: false,
            side: 0,
            replace: false,
            flip: false,
            effector: EffectorRows::default(),
        }
    }
}
impl MirrorOp {
    /// The tool's plane from Mode, Angle, Left and Up.
    fn plane(&self, center: DVec3) -> Result<crate::duplicate::Mirror> {
        use crate::duplicate::MirrorMode;
        let left = DVec3::new(self.left_x, self.left_y, self.left_z);
        let up = DVec3::new(self.up_x, self.up_y, self.up_z);
        finite(&[left.to_array(), up.to_array()].concat(), "Left and Up")?;
        finite(&[self.angle], "Angle")?;
        let (mode, left, up) = match self.frot {
            0 => {
                let (l, u) = crate::duplicate::Mirror::axis_frame(self.axis as usize);
                (MirrorMode::Axis, l, u)
            }
            1 => (MirrorMode::FreeRotation, left, up),
            // The plane through Center, Left and Up as points.
            2 => (MirrorMode::FreeRotation, left - center, up - center),
            _ => {
                return Err(
                    "Mirror Mode must be 0 (Axis), 1 (Free Rotation) or 2 (Three Points)".into(),
                );
            }
        };
        Ok(crate::duplicate::Mirror {
            axis: self.axis as usize,
            // Free Rotation ignores Angle (measured, research
            // cf_mir_frot_*.json); Angle only turns an Axis plane.
            angle: if self.frot == 0 {
                self.angle.to_degrees()
            } else {
                0.
            },
            mode,
            center,
            left,
            up,
            slice: self.slice,
            side: match self.side {
                0 => crate::SymmetrizeSide::Positive,
                1 => crate::SymmetrizeSide::Negative,
                _ => return Err("Mirror Keep Side must be 0 (Positive) or 1 (Negative)".into()),
            },
            ..Default::default()
        })
    }
}

/// Array's values; the effector rows are flattened in (see [`MirrorOp`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArrayOp {
    /// Cells along X, Y, Z, the original included.
    #[serde(rename = "numX")]
    pub num_x: u32,
    #[serde(rename = "numY")]
    pub num_y: u32,
    #[serde(rename = "numZ")]
    pub num_z: u32,
    #[serde(rename = "offX")]
    pub off_x: f64,
    #[serde(rename = "offY")]
    pub off_y: f64,
    #[serde(rename = "offZ")]
    pub off_z: f64,
    /// Merge Vertices, within `dist` (Clone Effector channels).
    pub merge: bool,
    /// Missing from v1 files, which saved Array flat (`array.clone.item`).
    #[serde(default)]
    pub dist: f64,
    /// Jitter, Rotate and Scale: saved, not shown, as in the reference.
    /// Rotate X (`angP`) waits for measured research (MFP-Q9b).
    #[serde(rename = "jitX", default)]
    pub jit_x: f64,
    #[serde(rename = "jitY", default)]
    pub jit_y: f64,
    #[serde(rename = "jitZ", default)]
    pub jit_z: f64,
    /// Rotate Y and Z, radians (measured, research cf_rot_mirror_all.json).
    #[serde(rename = "angH", default)]
    pub ang_h: f64,
    #[serde(rename = "angB", default)]
    pub ang_b: f64,
    /// 1 = 100%.
    #[serde(rename = "sclX", default = "one")]
    pub scl_x: f64,
    #[serde(rename = "sclY", default = "one")]
    pub scl_y: f64,
    #[serde(rename = "sclZ", default = "one")]
    pub scl_z: f64,
    #[serde(default)]
    pub between: bool,
    #[serde(default)]
    pub replace: bool,
    #[serde(default)]
    pub flip: bool,
    #[serde(flatten)]
    pub effector: EffectorRows,
    #[serde(flatten)]
    pub pivot: PivotRow,
}
impl Default for ArrayOp {
    fn default() -> Self {
        let tool = crate::duplicate::Array::default();
        Self {
            num_x: tool.count[0],
            num_y: tool.count[1],
            num_z: tool.count[2],
            off_x: tool.offset.x,
            off_y: tool.offset.y,
            off_z: tool.offset.z,
            merge: tool.copies.merge,
            dist: tool.copies.distance,
            jit_x: 0.,
            jit_y: 0.,
            jit_z: 0.,
            ang_h: 0.,
            ang_b: 0.,
            scl_x: 1.,
            scl_y: 1.,
            scl_z: 1.,
            between: false,
            replace: false,
            flip: false,
            effector: EffectorRows::default(),
            pivot: PivotRow::default(),
        }
    }
}

/// subdivide.tool attributes (registry rev 2).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubdivideOp {
    /// 0 Faceted, 1 Smooth, 2 SDS Subdivide, 3 Catmull-Clark (dialog
    /// order; the reference default is 3, the rest unpublished, SUBT-Q01).
    #[serde(rename = "type")]
    pub method: u32,
    /// Max. Smoothing Angle, radians.
    pub angle: f64,
    #[serde(rename = "linearUV")]
    pub linear_uv: bool,
    /// 0 Smooth All, 1 Crease All, 2 Crease Edges.
    pub boundary: u32,
    #[serde(rename = "noEdgeWeight")]
    pub no_edge_weight: bool,
}
impl Default for SubdivideOp {
    fn default() -> Self {
        let o = crate::SubdivideOptions::default();
        Self {
            method: crate::SubdivideMethod::ALL
                .iter()
                .position(|m| *m == o.method)
                .unwrap_or(3) as u32,
            angle: o.max_angle_degrees.to_radians(),
            linear_uv: o.linear_uvs,
            boundary: 0,
            no_edge_weight: o.ignore_edge_weights,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TriangulateOp {}

// ---- running ----

impl TypedOp for SmoothShiftOp {
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let o = self;
        finite(&[o.max_angle], "Max. Smoothing Angle")?;
        let p = crate::SmoothShiftParameters {
            offset: o.shift,
            scale: o.scale,
            angle: o.max_angle.to_degrees(),
            thicken: o.thicken,
            sharp: o.sharp,
            angle_weight: o.angle_weight,
            both_sides: o.both_sides,
        };
        // #43: the Falloff below weighs the shift, as the tool's.
        let weights = ctx.point_weights();
        let r = crate::smooth_shift_geometry(ctx.input, &ctx.chosen()?, p, weights.as_deref())?;
        Ok(front_and_sides(ctx, r.mesh, &r.selected))
    }
}
impl TypedOp for MirrorOp {
    fn field_unavailable(key: &str, values: &serde_json::Value) -> Option<String> {
        EffectorRows::unavailable(key, values)
    }
    fn unsaved() -> Vec<(&'static str, serde_json::Value)> {
        EffectorRows::unsaved()
    }
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let o = self;
        let center = DVec3::new(o.cen_x, o.cen_y, o.cen_z);
        finite(&center.to_array(), "Center")?;
        finite(&[o.dist], "Distance")?;
        if o.axis > 2 {
            return Err("Mirror Axis must be 0 (X), 1 (Y) or 2 (Z)".into());
        }
        if o.dist < 0. {
            return Err("Mirror Distance can't be negative".into());
        }
        let tool = o.plane(center)?;
        let copies = crate::duplicate::Copies {
            replace_source: o.replace,
            flip: o.flip,
            merge: o.merge,
            distance: o.dist,
            ..tool.copies
        };
        let mut source = o.effector.original(ctx)?;
        // Slice at Plane cuts what is mirrored, which a Source isn't.
        if let Some(plane) = tool.slice_plane(DMat4::IDENTITY)?
            && !source.from_sources
        {
            let faces = &source.faces;
            let s = crate::duplication::mirror_slice::slice_source(ctx.input, faces, plane)?;
            source.faces = s.source;
            source.mesh = std::borrow::Cow::Owned(s.mesh);
        }
        let r = crate::duplicate::copy_faces(
            &source.mesh,
            &source.faces,
            &[tool.transform()?],
            &source.copies(&copies),
            crate::duplicate::WeldAt::Mean,
            copies.distance,
        )?;
        effected(ctx, &o.effector, r, source.faces.len())
    }
}
impl TypedOp for ArrayOp {
    fn field_unavailable(key: &str, values: &serde_json::Value) -> Option<String> {
        EffectorRows::unavailable(key, values)
    }
    fn unsaved() -> Vec<(&'static str, serde_json::Value)> {
        EffectorRows::unsaved()
    }
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let o = self;
        let offset = DVec3::new(o.off_x, o.off_y, o.off_z);
        finite(&offset.to_array(), "Offset")?;
        let count = [o.num_x, o.num_y, o.num_z];
        if count.contains(&0) {
            return Err("Array needs at least 1 cell on every axis".into());
        }
        let source = o.effector.original(ctx)?;
        let transforms = o.cells(&source)?;
        let tool = o.tool();
        let r = crate::duplicate::copy_faces(
            &source.mesh,
            &source.faces,
            &transforms,
            &source.copies(&tool.copies),
            crate::duplicate::WeldAt::Original,
            tool.copies.distance,
        )?;
        effected(ctx, &o.effector, r, source.faces.len())
    }
}
impl ArrayOp {
    /// The direct tool's Array with these counts, offsets, jitter and
    /// effector rows; scale and turn are added per cell by [`Self::cells`].
    fn tool(&self) -> crate::duplicate::Array {
        let mut tool = crate::duplicate::Array {
            count: [self.num_x, self.num_y, self.num_z],
            offset: DVec3::new(self.off_x, self.off_y, self.off_z),
            jitter: DVec3::new(self.jit_x, self.jit_y, self.jit_z),
            between: self.between,
            ..Default::default()
        };
        tool.copies.replace_source = self.replace;
        tool.copies.flip = self.flip;
        tool.copies.merge = self.merge;
        tool.copies.distance = self.dist;
        tool
    }
    /// One transform per cell: the tool's cell spot (offset, jitter),
    /// then every copy scaled by Scale (AR-14) and turned by Rotate, both
    /// about the Scale Pivot point. Measured (research
    /// cf_rot_mirror_all.json): every copy gets the same turn, the source
    /// none; Rotate Y turns about Y, Rotate Z about Z.
    fn cells(&self, source: &Original) -> Result<Vec<DMat4>> {
        let scale = DVec3::new(self.scl_x, self.scl_y, self.scl_z);
        finite(
            &[self.scl_x, self.scl_y, self.scl_z, self.ang_h, self.ang_b],
            "Scale and Rotate",
        )?;
        finite(&[self.dist], "Distance")?;
        if self.dist < 0. {
            return Err("Array Distance can't be negative".into());
        }
        if scale.abs().min_element() < MIN_ARRAY_SCALE {
            return Err("Array Scale can't be 0 %".into());
        }
        self.pivot.check()?;
        let centre = source.about(faces_centre);
        let pivot = source.about(|mesh, faces| self.pivot.pivot(mesh, faces));
        let turn =
            glam::DQuat::from_rotation_z(self.ang_b) * glam::DQuat::from_rotation_y(self.ang_h);
        let each = crate::meshops::meshop_clone_effector::about(
            pivot,
            DMat4::from_quat(turn) * DMat4::from_scale(scale),
        );
        let cells = crate::duplicate::array_transforms(&self.tool(), centre)?;
        let cells = cells.into_iter().map(|cell| cell * each).collect();
        Ok(source.offset(cells))
    }
}
/// The smallest Scale an Array copy may have (AR-14: never 0 %).
const MIN_ARRAY_SCALE: f64 = 1e-6;

/// A copy op's result with the effector rows applied (Vertex Only), then
/// its clone groups.
fn effected(
    ctx: &OpContext,
    rows: &EffectorRows,
    r: crate::duplicate::CopyOutcome,
    per_copy: usize,
) -> Result<Mesh> {
    if rows.vertex_only {
        return rows.points_only(r.mesh, r.new_faces);
    }
    Ok(clones(ctx, r.mesh, r.new_faces, per_copy))
}
impl TypedOp for SubdivideOp {
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let o = self;
        finite(&[o.angle], "Max. Smoothing Angle")?;
        let method = *crate::SubdivideMethod::ALL
            .get(o.method as usize)
            .ok_or("Subdivide type must be 0 to 4")?;
        let boundary = *crate::polygon_subdivide::SubdivideBoundary::ALL
            .get(o.boundary as usize)
            .ok_or("Subdivide boundary must be 0 to 2")?;
        let options = crate::SubdivideOptions {
            method,
            max_angle_degrees: o.angle.to_degrees(),
            linear_uvs: o.linear_uv,
            boundary,
            ignore_edge_weights: o.no_edge_weight,
            ..Default::default()
        };
        // Fractal isn't an op value; a fixed seed keeps it repeatable
        // (SAFE-11).
        Ok(
            crate::polygon_subdivide::subdivide_polygons(ctx.input, &ctx.chosen()?, &options, 1)?
                .mesh,
        )
    }
}
impl TypedOp for TriangulateOp {
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let input = ctx.input;
        let faces: Vec<u32> = ctx
            .chosen_or_all()?
            .into_iter()
            .filter(|&f| {
                !input.is_polyline(f as usize) && !input.attributes.degenerate_faces.contains(&f)
            })
            .collect();
        if faces.is_empty() {
            return Ok(input.clone());
        }
        Ok(match crate::triple_faces(input, &faces)? {
            Some(outcome) => outcome.mesh,
            None => input.clone(),
        })
    }
}

pub(crate) fn faces_centre(mesh: &Mesh, faces: &[usize]) -> DVec3 {
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for &f in faces {
        for &v in &mesh.faces[f].vertices {
            let p = mesh.vertices[v as usize];
            lo = lo.min(p);
            hi = hi.max(p);
        }
    }
    if lo.is_finite() && hi.is_finite() {
        (lo + hi) / 2.
    } else {
        DVec3::ZERO
    }
}

// ---- the table entries ----

pub(crate) fn xyz(prefix: &'static str, label: &'static str, kind: FieldKind) -> [Field; 3] {
    // Keys like `cenX`; labels like `Position X`.
    let f = |a: &str| Field {
        key: format!("{prefix}{a}").into(),
        label: format!("{label} {a}").into(),
        kind: kind.clone(),
    };
    [f("X"), f("Y"), f("Z")]
}
pub(crate) fn distance(key: &'static str, label: &'static str) -> Field {
    Field::new(key, label, FieldKind::Distance)
}
pub(crate) fn check(key: &'static str, label: &'static str) -> Field {
    Field::new(key, label, FieldKind::Check)
}
pub(crate) fn count(key: &'static str, label: &'static str, min: u32, max: u32) -> Field {
    Field::new(key, label, FieldKind::Count { min, max })
}
pub(crate) fn choice(key: &'static str, label: &'static str, names: &[&'static str]) -> Field {
    Field::new(
        key,
        label,
        FieldKind::Choice(names.iter().map(|n| (*n).into()).collect()),
    )
}
pub(crate) const FRONT_SIDES: &[(&str, &str)] = &[("front", "Front"), ("sides", "Sides")];
const CLONE_GROUPS: &[(&str, &str)] = &[
    ("clone", "Cloned Polygons"),
    ("clone1", "Clone 1"),
    ("clone2", "Clone 2"),
    ("clone3", "Clone 3"),
    ("clone4", "Clone 4"),
    ("clone5", "Clone 5"),
    ("clone6", "Clone 6"),
    ("clone7", "Clone 7"),
    ("clone8", "Clone 8"),
];

/// Mirror's rows: the generator's, then the effector's (MPA-12).
fn mirror_fields() -> Vec<Field> {
    let mut mirror = vec![
        choice("axis", "Axis", &["X", "Y", "Z"]),
        choice("frot", "Mode", &["Axis", "Free Rotation", "Three Points"]),
        Field::new("angle", "Angle", FieldKind::Angle),
    ];
    mirror.extend(xyz("cen", "Position", FieldKind::Distance));
    let hidden = |key: &'static str| Field::new(key, key, FieldKind::Hidden);
    mirror.extend(["leftX", "leftY", "leftZ", "upX", "upY", "upZ"].map(hidden));
    mirror.push(check("slice", "Slice at Plane"));
    mirror.push(choice("side", "Keep Side", &["Positive", "Negative"]));
    mirror.extend(effector_fields());
    mirror
}
/// Array's rows: the generator's, then the effector's (MPA-12). Jitter,
/// Rotate Y/Z and Scale are saved but not shown, as in the reference.
fn array_fields() -> Vec<Field> {
    let mut array = Vec::new();
    array.extend(xyz(
        "num",
        "Count",
        FieldKind::Count {
            min: 1,
            max: 100_000,
        },
    ));
    array.extend(xyz("off", "Offset", FieldKind::Distance));
    array.push(check("between", "Between"));
    let hidden = |key: &'static str| Field::new(key, key, FieldKind::Hidden);
    array.extend(
        [
            "jitX", "jitY", "jitZ", "angH", "angB", "sclX", "sclY", "sclZ",
        ]
        .map(hidden),
    );
    array.extend(effector_fields());
    array.push(crate::meshops::meshop_clone_effector::pivot_field());
    array
}
/// The clone effector's rows, in the reference's order: Replace Source,
/// Invert Polygons, Merge Vertices, Vertex Only, Distance. An op that
/// scales its copies adds Scale Pivot after them.
pub(crate) fn effector_fields() -> Vec<Field> {
    let [sources, world] = crate::meshops::meshop_clone_effector::source_fields();
    vec![
        sources,
        world,
        check("replace", "Replace Source"),
        check("flip", "Invert Polygons"),
        check("merge", "Merge Vertices"),
        crate::meshops::meshop_clone_effector::vertex_only_field(),
        distance("dist", "Distance"),
    ]
}

/// Operandi's own op types, in Add Operator order. Ids are the reference
/// tool ids (registry thread, MESHOPS-NAMES rev 3): what files store and
/// `meshop.create` takes.
fn initial_entries() -> Vec<Arc<dyn OpDef>> {
    let (mirror, array) = (mirror_fields(), array_fields());
    let max_angle = |key| Field::new(key, "Max Smoothing Angle", FieldKind::Angle);
    // The primitives, each through its tool's one generator (primitive_ops.rs).
    let mut table: Vec<Arc<dyn OpDef>> = crate::primitive_ops::entries();
    table.extend::<Vec<Arc<dyn OpDef>>>(vec![
        crate::meshops::meshop_polygon_bevel::entry(),
        Arc::new(
            Typed::<SmoothShiftOp>::new(
                "poly.smshift.item",
                "Smooth Shift",
                "Polygon",
                true,
                vec![
                    distance("shift", "Shift"),
                    Field::new("scale", "Scale", FieldKind::Percent),
                    max_angle("maxAngle"),
                    check("thicken", "Thicken"),
                    check("sharp", "Sharp"),
                    check("angleWeight", "Angle Weight"),
                    check("bothSides", "Both Sides"),
                ],
            )
            .with_groups(FRONT_SIDES),
        ),
        Arc::new(Typed::<SubdivideOp>::new(
            "subdivide.tool.item",
            "Subdivide",
            "Polygon",
            true,
            vec![
                choice(
                    "type",
                    "Method",
                    &[
                        "Faceted",
                        "Smooth",
                        "SDS Subdivide",
                        "Catmull-Clark",
                        "Loop",
                    ],
                ),
                max_angle("angle"),
                check("linearUV", "Linear UVs"),
                choice(
                    "boundary",
                    "Boundary",
                    &["Smooth All", "Crease All", "Crease Edges"],
                ),
                check("noEdgeWeight", "Ignore Edge Weights"),
            ],
        )),
        Arc::new(Typed::<TriangulateOp>::new(
            "pmodel.triangulate.item",
            "Triangulate",
            "Polygon",
            true,
            Vec::new(),
        )),
        Arc::new(
            Typed::<MirrorOp>::new("mirror.clone.item", "Mirror", "Duplicate", true, mirror)
                .with_groups(CLONE_GROUPS),
        ),
        Arc::new(
            Typed::<ArrayOp>::new("array.clone.item", "Array", "Duplicate", true, array)
                .with_groups(CLONE_GROUPS),
        ),
    ]);
    table
}

pub(crate) fn builtin() -> Vec<Arc<dyn OpDef>> {
    let mut table = initial_entries();
    table.extend(crate::meshop_text::entries());
    table.extend(crate::typeop_op::entries());
    table.extend(crate::typeop_effect::entries());
    table.extend(crate::meshop_arc::entries());
    table.extend(crate::meshop_screw::entries());
    // Ops that read other items (Boolean, Merge Meshes).
    table.extend(crate::mesh_stack_items::entries());
    table.extend(crate::meshblend::op::entries());
    // Direct tools as ops, by group (mesh_stack_tools.rs).
    table.extend(crate::mesh_stack_tools::polygon_entries());
    table.extend(crate::meshop_thicken::entries());
    table.extend(crate::meshop_polygon_type::entries());
    table.extend(crate::meshop_part_tag::entries());
    table.extend(crate::meshop_stash::entries());
    table.extend(crate::meshop_strand_grow::entries());
    table.extend(crate::meshops::meshop_strand_tubes::entries());
    // Their Selection input picks edges and points (#19).
    table.extend(crate::meshop_types::with_element(
        crate::mesh_stack_tools::edge_entries(),
        crate::meshop_types::SelElement::Edge,
    ));
    table.extend(crate::meshop_bridge::entries());
    table.extend(crate::meshop_edge_slide::entries());
    table.extend(crate::meshops::meshop_offset_cut::entries());
    table.extend(crate::meshop_chamfer_edit::entries());
    table.extend(crate::meshop_types::with_element(
        crate::mesh_stack_tools::vertex_entries(),
        crate::meshop_types::SelElement::Point,
    ));
    table.extend(crate::mesh_stack_tools::duplicate_entries());
    table.extend(crate::meshop_radial_sweep::entries());
    table.extend(crate::mesh_stack_tools::edit_entries());
    table.extend(crate::meshop_loop_slice::entries());
    table.extend(crate::meshop_primitive_slice::entries());
    table.extend(crate::meshop_curve_slice::entries());
    table.extend(crate::meshop_pen_slice::entries());
    table.extend(crate::meshop_hard_edge::entries());
    table.extend(crate::meshops::meshop_freeze::entries());
    table.extend(crate::mesh_stack_tools::deform_entries());
    table.extend(crate::mesh_stack_tools::uv_entries());
    table.extend(crate::meshop_create_uv_map::entries());
    table.extend(crate::meshop_uv_relax::entries());
    table.extend(crate::meshop_uv_unwrap_relax::entries());
    table.extend(crate::meshop_uv_flip::entries());
    table.extend(crate::meshop_uv_to_mesh::entries());
    table.extend(crate::meshop_set_edge_weight::entries());
    table.extend(crate::meshop_create_vertex_map::entries());
    table.extend(crate::meshop_set_weight::entries());
    table.extend(crate::meshop_flood_weight::entries());
    table.extend(crate::meshop_set_rgb::entries());
    table.extend(crate::meshop_set_seam::entries());
    table.extend(crate::meshop_set_vertex_normals::entries());
    table.extend(crate::meshop_geodesic_weight::entries());
    table.extend(crate::meshops::meshop_weight_common::entries());
    table.extend(crate::meshop_assign_selection_set::entries());
    table.extend(crate::meshop_tool_pipe::entries());
    // The Deform finish tools' ops (mesh_stack_deform.rs).
    table.extend(crate::mesh_stack_deform::entries());
    table.extend(crate::meshop_bend::entries());
    table.extend(crate::meshops::meshop_bend_box::entries());
    table.extend(crate::meshop_twist::entries());
    table.extend(crate::meshop_transform_effector::entries());
    table.extend(crate::meshop_rotate_effector::entries());
    table.extend(crate::meshop_magnet::entries());
    table.extend(crate::meshop_push_influence::entries());
    table.extend(crate::meshop_morph_influence::entries());
    table.push(super::meshop_mdd::entry());
    table.push(super::meshop_point_cache::entry());
    #[cfg(feature = "physics")]
    table.extend(crate::physics::physics_ocean::entries());
    table.extend(crate::meshop_uv_transform::entries());
    table.extend(crate::meshop_wrap::entries());
    table.extend(crate::meshop_cage::entries());
    table.extend(crate::meshop_mesh_wrap::entries());
    table.extend(crate::meshop_lattice::entries());
    table.extend(crate::meshop_spline_deformer::entries());
    table.extend(crate::meshop_spline_nodes::entries());
    table.extend(crate::meshop_bezier_deformer::entries());
    table.extend(crate::meshop_curve_constraint::entries());
    table.extend(crate::curve_ops::entries());
    table.extend(crate::meshops::meshop_spiral::entries());
    table.extend(crate::meshops::meshop_curve_to_bezier::entries());
    table.extend(crate::meshop_curve_fill::entries());
    table.extend(crate::meshop_curve_rebuild::entries());
    table.extend(crate::meshop_curve_rebuild_spans::entries());
    table.extend(crate::meshop_curve_sweep::entries());
    table.extend(crate::meshop_cable_geometry::entries());
    table.extend(crate::meshop_cable_grow::entries());
    table.extend(crate::meshop_cable_sim::entries());
    table.extend(crate::meshop_lace::entries());
    table.extend(crate::meshop_edges_to_curves::entries());
    table.extend(crate::meshop_curve_boolean::entries());
    table.extend(crate::meshop_curve_convert::entries());
    table.extend(crate::meshop_curve_winding::entries());
    table.extend(crate::generator_ops::entries());
    table.extend(crate::skin::entries());
    table.extend(crate::muscle::entries());
    table.extend(crate::meshop_python::entries());
    table
}
