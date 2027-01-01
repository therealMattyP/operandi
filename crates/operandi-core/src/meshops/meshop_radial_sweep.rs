//! Radial Sweep as a Mesh Stack op: the Radial Sweep (Lathe) tool's engine
//! (`duplicate_sweep.rs`, LT-xx) on the op's input. The profile is the
//! chosen edges, or with no Selection the whole mesh (lines and curves
//! sweep as lines and are used up, polygons sweep their outline, LT-10..13).
//! The reference saves it as a Sweep Effector (`effector.sweep.item`) with
//! a Helix generator (`pmodel.helix`) in its Tool Pipe; Operandi keeps the
//! two as one op with flat values, as Curve Extrude does (TYPE-IDS.md).
//!
//! Provisional (MOQ-47): the op's own id `radial.sweep.item`, and the
//! Sweep Effector channels Operandi's sweep doesn't use (Size, Curve
//! Subdivision Tolerance, Offset X/Y, Reverse X/Y, Pivot, Angle) aren't
//! kept. Square is kept, not shown, as on Radial Array. The sweep runs in
//! the mesh's own space.
use crate::curve_ops::{KEEP, REMOVE};
use crate::duplicate::{Circle, Lathe, Sweep, UvsAround, WeldAt};
use crate::mesh_stack_builtin::{check, choice, distance};
use crate::mesh_stack_tools::hidden;
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, OpNote, SelElement, Typed, TypedOp};
use crate::{Mesh, Mode, Result, Scene};
use glam::DVec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RadialSweepOp {
    /// 0 X, 1 Y, 2 Z.
    pub axis: u32,
    /// Count: steps round the axis.
    pub sides: u32,
    pub vec_x: f64,
    pub vec_y: f64,
    pub vec_z: f64,
    /// Radians.
    pub start: f64,
    pub end: f64,
    pub offset: f64,
    pub cen_x: f64,
    pub cen_y: f64,
    pub cen_z: f64,
    pub square: bool,
    /// Sweep UVs: 0 U, 1 V (which way round the axis U runs, LT-27).
    pub uvs: u32,
    pub flip: bool,
    pub cap0: bool,
    pub cap1: bool,
    /// What happens to the polygons swept: 0 Separate (they stay beside the
    /// sweep), 1 Keep, 2 Remove. With 1 and 2 the sweep starts on their
    /// points and its points in one place are one (LMO-147, 150). Older
    /// scenes read 0, as built.
    #[serde(default, skip_serializing_if = "is_separate")]
    pub source: u32,
}
const SEPARATE: u32 = 0;
const RADIAL_SWEEP: &str = "radial.sweep.item";
/// Points of a sweep this near are in one place.
const SAME_PLACE: f64 = 1e-6;
fn is_separate(source: &u32) -> bool {
    *source == SEPARATE
}
/// Whether a scene has a Radial Sweep step with a Source choice.
pub(crate) fn has_source_choices(scene: &Scene) -> bool {
    (scene.items.iter())
        .filter_map(|item| item.mesh_stack.as_ref())
        .flat_map(|stack| &stack.ops)
        .any(|op| op.kind.type_id() == RADIAL_SWEEP && op.kind.values().get("source").is_some())
}
impl Default for RadialSweepOp {
    fn default() -> Self {
        Self {
            axis: 1,
            sides: 8,
            vec_x: 0.,
            vec_y: 1.,
            vec_z: 0.,
            start: 0.,
            end: std::f64::consts::TAU,
            offset: 0.,
            cen_x: 0.,
            cen_y: 0.,
            cen_z: 0.,
            square: false,
            uvs: 0,
            flip: false,
            cap0: true,
            cap1: true,
            source: SEPARATE,
        }
    }
}
impl RadialSweepOp {
    /// The input polygons the sweep takes away: all, or those with every
    /// edge picked.
    fn swept_faces(ctx: &OpContext) -> Vec<usize> {
        let input = ctx.input;
        let picked: Option<BTreeSet<(u32, u32)>> = ctx.selection.map(|picked| {
            let all = input.edges();
            let edge = |&e: &u32| all.get(e as usize).map(|&(a, b)| (a.min(b), a.max(b)));
            picked.iter().filter_map(edge).collect()
        });
        let swept = |f: &usize| {
            let v = &input.faces[*f].vertices;
            let mut edges = (0..v.len()).map(|c| (v[c], v[(c + 1) % v.len()]));
            let all =
                |picked: &BTreeSet<_>| edges.all(|(a, b)| picked.contains(&(a.min(b), a.max(b))));
            !input.is_polyline(*f) && picked.as_ref().is_none_or(all)
        };
        (0..input.faces.len()).filter(swept).collect()
    }

    /// Joins the sweep `mesh` to its source, and takes that away with
    /// Remove.
    fn joined(&self, ctx: &OpContext, mut mesh: Mesh) -> Result<Mesh> {
        if self.source == REMOVE {
            // Polygons keep their order; curves are already used up.
            let used_up = |f: usize| ctx.selection.is_none() && ctx.input.is_polyline(f);
            let left: Vec<usize> = (0..ctx.input.faces.len())
                .filter(|&f| !used_up(f))
                .collect();
            let swept: BTreeSet<usize> = Self::swept_faces(ctx).into_iter().collect();
            let place = |(at, f): (usize, &usize)| swept.contains(f).then_some(at);
            mesh.remove_faces(&left.iter().enumerate().filter_map(place).collect())?;
        }
        let same = mesh.vertices.iter().zip(&ctx.input.vertices);
        let own = same.take_while(|(a, b)| a == b).count();
        // Three polygons at one edge can't be joined: that sweep keeps
        // points of its own.
        match crate::duplicate::weld_new(&mesh, own, 1, SAME_PLACE, WeldAt::Original) {
            Ok((joined, ..)) => mesh = joined,
            Err(_) => ctx.note(OpNote {
                item: 0,
                text: "The sweep's points can't be joined to the source here".into(),
                problem: false,
            }),
        }
        if self.source == REMOVE {
            mesh = crate::curve_ops::without_freed_points(ctx.input, mesh)?;
        }
        Ok(mesh)
    }
}
impl TypedOp for RadialSweepOp {
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        if self.axis > 2 {
            return Err("Axis must be 0 (X), 1 (Y) or 2 (Z)".into());
        }
        if self.uvs > 1 {
            return Err("Sweep UVs must be 0 (U) or 1 (V)".into());
        }
        if self.source > REMOVE {
            return Err("Source must be 0 (Separate), 1 (Keep) or 2 (Remove)".into());
        }
        let lathe = Lathe {
            circle: Circle {
                count: self.sides,
                axis: self.axis as usize,
                center: DVec3::new(self.cen_x, self.cen_y, self.cen_z),
                direction: DVec3::new(self.vec_x, self.vec_y, self.vec_z),
                start: self.start.to_degrees(),
                end: self.end.to_degrees(),
                offset: self.offset,
            },
            sweep: Sweep {
                flip: self.flip,
                cap_start: self.cap0,
                cap_end: self.cap1,
                uvs_around: if self.uvs == 0 {
                    UvsAround::U
                } else {
                    UvsAround::V
                },
            },
        };
        // The tool works on a scene: one item at the origin holding the
        // input, with the op's elements selected.
        let input = if self.source == KEEP {
            crate::curve_ops::lines_of_curves(ctx.input)
        } else {
            ctx.input.clone()
        };
        let mut scene = Scene::default();
        scene.new_mesh()?;
        let id = scene.items.last().map(|i| i.id).ok_or("No mesh")?;
        scene.item_mut(id).ok_or("No mesh")?.mesh = input.into();
        scene.select_item(Some(id));
        let s = &mut scene.selection;
        s.mode = Mode::Polygon;
        if let Some(picked) = ctx.selection {
            if ctx.element == SelElement::Edge {
                let all = ctx.input.edges();
                s.mode = Mode::Edge;
                s.edges = picked
                    .iter()
                    .filter_map(|&e| all.get(e as usize).copied())
                    .collect();
            } else {
                s.faces = picked.to_vec().into();
            }
        }
        crate::duplicate_sweep::mesh_lathe(&mut scene, &lathe)?;
        let swept = (*scene.item(id).ok_or("No mesh")?.mesh).clone();
        if self.source == SEPARATE {
            Ok(swept)
        } else {
            self.joined(ctx, swept)
        }
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    let fields = vec![
        choice("axis", "Axis", &["X", "Y", "Z"]),
        Field::new(
            "sides",
            "Count",
            FieldKind::Count {
                min: 1,
                max: 100_000,
            },
        ),
        distance("vecX", "Axis X"),
        distance("vecY", "Axis Y"),
        distance("vecZ", "Axis Z"),
        Field::new("start", "Start Angle", FieldKind::Angle),
        Field::new("end", "End Angle", FieldKind::Angle),
        distance("offset", "Offset"),
        distance("cenX", "Center X"),
        distance("cenY", "Center Y"),
        distance("cenZ", "Center Z"),
        hidden("square"),
        choice("uvs", "Sweep UVs", &["U", "V"]),
        check("flip", "Invert Polygons"),
        check("cap0", "Cap Start"),
        check("cap1", "Cap End"),
        choice("source", "Source", &["Separate", "Keep", "Remove"]),
    ];
    crate::meshop_types::with_element(
        vec![Arc::new(Typed::<RadialSweepOp>::new(
            RADIAL_SWEEP,
            "Radial Sweep",
            "Duplicate",
            true,
            fields,
        ))],
        SelElement::Edge,
    )
}
