//! Lattice as a Mesh Stack deformer (`deform.lattice.item`, Operandi's own
//! id): a box cage of Divisions X x Y x Z control points that bends the
//! points inside it smoothly as the control points move (a Bernstein
//! free-form deformation: the cage as it was moves nothing).
//!
//! Version 2 (MFP-05): the cage is a Lattice Effector item, the unit box
//! around it as it rests (its scale sizes the box), and each control point
//! is a plain locator under it ("Lattice Point"), moved with the ordinary
//! item tools. Moving the effector carries the points with it. Version 1
//! steps had Min/Max rows and per-point offsets; they open with an
//! effector filling their box and points placed where the offsets put
//! them ([`from_v1`]).
//!
//! Provisional (MOQ-68, EFI-Q7): Divisions count control points per axis
//! (Operandi's own; 3 x 3 x 3 by default); changing them makes the points
//! over, at rest. Points outside the resting box don't move. A control
//! point whose locator is gone stays where it rests.
use crate::mesh_stack_builtin::count;
use crate::meshop_deformer_common::{FOLDER, deform, strength};
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, Typed, TypedOp};
use crate::meshops::meshop_effector::{EffectorFrame, Placement};
use crate::meshops::meshop_effector_controls::{CONTROLS_KEY, controls_from_reads};
use crate::{Mesh, Result, Scene};
use glam::{DMat4, DVec3};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const LATTICE_ID: &str = "deform.lattice.item";
/// The name each control locator is given.
const POINT_NAME: &str = "Lattice Point";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct LatticeOp {
    pub div_x: u32,
    pub div_y: u32,
    pub div_z: u32,
    /// The control locators, X fastest, then Y, then Z.
    pub controls: Vec<u64>,
    /// Version 1's offsets (mesh space), kept only until the step's
    /// control locators are made from them at open.
    pub offsets: Vec<[f64; 3]>,
    pub strength: f64,
}
impl Default for LatticeOp {
    fn default() -> Self {
        Self {
            div_x: 3,
            div_y: 3,
            div_z: 3,
            controls: Vec::new(),
            offsets: Vec::new(),
            strength: 1.,
        }
    }
}

/// Bernstein basis value `i` of degree `n` at `t`.
fn bernstein(n: usize, i: usize, t: f64) -> f64 {
    let mut c = 1f64;
    for k in 0..i {
        c = c * (n - k) as f64 / (k + 1) as f64;
    }
    c * t.powi(i as i32) * (1. - t).powi((n - i) as i32)
}

impl LatticeOp {
    pub fn divisions(&self) -> Result<[usize; 3]> {
        let d = [self.div_x, self.div_y, self.div_z];
        if d.iter().any(|&n| !(2..=16).contains(&n)) {
            return Err("Lattice Divisions must be 2 to 16".into());
        }
        Ok(d.map(|n| n as usize))
    }
    /// Control point `(i, j, k)`'s number.
    pub fn index(&self, i: usize, j: usize, k: usize) -> usize {
        i + self.div_x as usize * (j + self.div_y as usize * k)
    }
    /// Every control point's resting place in the effector's space (the
    /// unit box around it), in index order.
    pub fn grid(&self) -> Result<Vec<DVec3>> {
        let [a, b, c] = self.divisions()?;
        let mut out = Vec::with_capacity(a * b * c);
        for k in 0..c {
            for j in 0..b {
                for i in 0..a {
                    let t = DVec3::new(
                        i as f64 / (a - 1) as f64,
                        j as f64 / (b - 1) as f64,
                        k as f64 / (c - 1) as f64,
                    );
                    out.push(t - DVec3::splat(0.5));
                }
            }
        }
        Ok(out)
    }
    /// Version 1's offsets, one per point (zero when unset).
    fn old_moves(&self, n: usize) -> Result<Vec<DVec3>> {
        if self.offsets.len() != n {
            return Ok(vec![DVec3::ZERO; n]);
        }
        let out: Vec<DVec3> = self.offsets.iter().map(|&o| DVec3::from(o)).collect();
        if !out.iter().all(|o| o.is_finite()) {
            return Err("Lattice offsets must be numbers".into());
        }
        Ok(out)
    }
    /// How far each control point has moved from rest, in the mesh's
    /// space: from its locator's place (`places`, in the effector's space)
    /// or, before the locators exist, from version 1's offsets.
    fn moves(&self, frame: &EffectorFrame, places: &[Option<DVec3>]) -> Result<Vec<DVec3>> {
        let grid = self.grid()?;
        let old = self.old_moves(grid.len())?;
        Ok(grid
            .iter()
            .enumerate()
            .map(|(n, &g)| {
                let rest = frame.rest.transform_point3(g);
                let now = match places.get(n).copied().flatten() {
                    Some(p) => frame.current.transform_point3(p),
                    None if self.controls.is_empty() => frame.current.transform_point3(g) + old[n],
                    // EFI-Q7: a gone locator stays where it rests.
                    None => frame.current.transform_point3(g),
                };
                now - rest
            })
            .collect())
    }
}

impl TypedOp for LatticeOp {
    const VERSION: u32 = 2;
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let [a, b, c] = self.divisions()?;
        let frame = ctx.effector.ok_or("The Lattice needs its effector")?;
        let into = frame.rest.inverse();
        if !into.is_finite() {
            return Err("The Lattice Effector is squashed flat".into());
        }
        let moves = self.moves(&frame, &controls_from_reads(ctx.reads))?;
        if moves.iter().all(|m| m.length_squared() < 1e-24) {
            return Ok(ctx.input.clone());
        }
        deform(ctx, self.strength, |p| {
            let t = into.transform_point3(p) + DVec3::splat(0.5);
            if t.min_element() < 0. || t.max_element() > 1. {
                return p;
            }
            let mut moved = DVec3::ZERO;
            for k in 0..c {
                let wk = bernstein(c - 1, k, t.z);
                for j in 0..b {
                    let wj = wk * bernstein(b - 1, j, t.y);
                    for i in 0..a {
                        let m = moves[self.index(i, j, k)];
                        if m != DVec3::ZERO {
                            moved += m * wj * bernstein(a - 1, i, t.x);
                        }
                    }
                }
            }
            p + moved
        })
    }
}

/// A version 1 step: its Min..Max box becomes the effector (placed at the
/// box's centre, scaled to its size); Divisions, offsets and Strength stay.
pub(crate) fn from_v1(v: &serde_json::Value) -> Result<(Placement, serde_json::Value)> {
    let n = |k: &str, d: f64| crate::meshops::meshop_effector::old_number(v, k, d);
    let lo = DVec3::new(n("minX", -0.5)?, n("minY", -0.5)?, n("minZ", -0.5)?);
    let hi = DVec3::new(n("maxX", 0.5)?, n("maxY", 0.5)?, n("maxZ", 0.5)?);
    if (hi - lo).min_element() <= 1e-9 {
        return Err("Lattice Max must be past Min on every axis".into());
    }
    let at =
        DMat4::from_scale_rotation_translation(hi - lo, glam::DQuat::IDENTITY, (lo + hi) * 0.5);
    let old = ["minX", "minY", "minZ", "maxX", "maxY", "maxZ"];
    let values = crate::meshops::meshop_effector::without(v, &old);
    Ok((Placement::new(at, at), values))
}

/// The Lattice's own values out of a step's whole values (which also
/// hold its influence and effector rows).
pub fn own_values(values: &serde_json::Value) -> Result<LatticeOp> {
    let own = crate::meshops::meshop_deformer_influence::own_values(values);
    serde_json::from_value(own).map_err(|e| e.to_string())
}

/// Makes step `op`'s control locators under its new `effector`, at rest
/// or where version 1's offsets put them, and lists them on the step.
pub(crate) fn make_controls(
    scene: &mut Scene,
    values: &serde_json::Value,
    effector: u64,
    frame: &EffectorFrame,
) -> Result<serde_json::Value> {
    let mut op = own_values(values)?;
    let grid = op.grid()?;
    let old = op.old_moves(grid.len())?;
    let into = frame.rest.inverse();
    let places: Vec<DVec3> = grid
        .iter()
        .zip(&old)
        .map(|(&g, &m)| g + into.transform_vector3(m))
        .collect();
    op.controls = scene.add_control_locators(effector, POINT_NAME, &places)?;
    op.offsets.clear();
    serde_json::to_value(op).map_err(|e| e.to_string())
}

/// After step `op` of mesh `item` changed from `was`: when its Divisions
/// changed, its old control locators go and new ones are made at rest
/// (EFI-Q7). Other steps and other changes are left alone.
pub(crate) fn refit_controls(
    scene: &mut Scene,
    item: u64,
    op: u64,
    was: &crate::mesh_stack::OpKind,
) -> Result<()> {
    let Some(kind) = scene
        .item(item)
        .and_then(|i| i.mesh_stack.as_ref())
        .and_then(|s| s.ops.iter().find(|o| o.id == op))
        .map(|o| o.kind.clone())
    else {
        return Ok(());
    };
    if kind.type_id() != LATTICE_ID {
        return Ok(());
    }
    let (now, before) = (own_values(&kind.values())?, own_values(&was.values())?);
    let divisions = |o: &LatticeOp| [o.div_x, o.div_y, o.div_z];
    // Out-of-range Divisions keep the old points: the step fails until
    // they are fixed, as any value out of range.
    if divisions(&now) == divisions(&before) || now.divisions().is_err() {
        return Ok(());
    }
    let Some(effector) = crate::meshops::meshop_effector::effector_of(&kind) else {
        return Ok(());
    };
    let gone: Vec<u64> = now
        .controls
        .iter()
        .copied()
        .filter(|&c| scene.item(c).is_some())
        .collect();
    if !gone.is_empty() {
        let selection = scene.selection.clone();
        scene.delete_items(&gone, crate::item_delete::ChildrenOnDelete::MoveToRoot)?;
        scene.selection = selection;
    }
    let fresh = LatticeOp {
        controls: Vec::new(),
        offsets: Vec::new(),
        ..now
    };
    let values = serde_json::to_value(fresh).map_err(|e| e.to_string())?;
    let own = make_controls(
        scene,
        &values,
        effector,
        &EffectorFrame::at_rest(DMat4::IDENTITY),
    )?;
    let mut changes = serde_json::Map::new();
    changes.insert(CONTROLS_KEY.into(), own[CONTROLS_KEY].clone());
    let next = kind.with_values(&changes)?;
    if let Some(o) = scene
        .item_mut(item)
        .and_then(|i| i.mesh_stack.as_mut())
        .and_then(|s| s.ops.iter_mut().find(|o| o.id == op))
    {
        o.kind = next;
    }
    Ok(())
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    crate::meshops::meshop_deformer_influence::deformers(vec![Arc::new(Typed::<LatticeOp>::new(
        LATTICE_ID,
        "Lattice",
        FOLDER,
        true,
        vec![
            count("divX", "Divisions X", 2, 16),
            count("divY", "Divisions Y", 2, 16),
            count("divZ", "Divisions Z", 2, 16),
            // Its control locators and version 1's offsets: not typed.
            Field::new(CONTROLS_KEY, "Controls", FieldKind::Hidden),
            Field::new("offsets", "Offsets", FieldKind::Hidden),
            strength(),
        ],
    ))])
}
