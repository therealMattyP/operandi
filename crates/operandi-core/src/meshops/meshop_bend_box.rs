//! DForm as a Mesh Stack deformer (`deform.bendBox.item`, Operandi's own
//! id; Jason, 2026-12-30): the tool's bend (`deformers/bend_box.rs`) with
//! its box, rings and handles, in the mesh's own space.
//!
//! The rings are saved as one value (`rings`). The rows show the current
//! one's numbers (`ringSize`, `ringTurn`, ...), and [`rings_follow`] keeps
//! the two alike: setting a row changes that ring, picking another ring
//! shows its numbers. So that keys stay with a ring whichever one is
//! current, each ring's numbers are channels of their own, named after its
//! id: `op3.ring2Turn` ([`ring_channel`]).
//!
//! Strength is the angle the box turns, as in the tool; to bend part of the
//! way use an Influence or a falloff.
use crate::deformers::bend_box::{BendBoxOptions, BendMode, BendOrigin};
use crate::deformers::bend_rings::{BendRing, BendRings, MOST_RINGS, RingBlend};
use crate::deformers::deform_box::DeformBox;
use crate::mesh_stack_builtin::{check, choice, count, distance};
use crate::mesh_stack_editor::OpRef;
use crate::mesh_stack_selection::StackLevel;
use crate::meshop_deformer_common::{FOLDER, deform};
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, Typed, TypedOp};
use crate::{Editor, Mesh, Result};
use glam::{DMat3, DQuat, DVec3};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::sync::Arc;

pub const BEND_BOX_ID: &str = "deform.bendBox.item";

const MODES: [BendMode; 3] = [BendMode::Limited, BendMode::WithinBox, BendMode::Unlimited];
const ORIGINS: [BendOrigin; 4] = [
    BendOrigin::Bottom,
    BendOrigin::Top,
    BendOrigin::CenterC,
    BendOrigin::CenterS,
];
/// Top's place in [`ORIGINS`].
const TOP: u64 = 1;
const BLENDS: [RingBlend; 2] = [RingBlend::Smooth, RingBlend::Straight];

const RINGS: &str = "rings";
const COUNT: &str = "ringCount";
const CURRENT: &str = "ringCurrent";
const BLEND: &str = "ringBlend";

/// One number of a ring: its row's key, the ending of its channel's name,
/// and how to read and set it as the row keeps it (angles in radians).
struct RingNumber {
    key: &'static str,
    ending: &'static str,
    get: fn(&BendRing) -> f64,
    set: fn(&mut BendRings, f64),
}
const RING_NUMBERS: [RingNumber; 6] = [
    RingNumber {
        key: "ringPosition",
        ending: "Position",
        get: |r| r.at,
        set: |rings, v| rings.slide(rings.current, v),
    },
    RingNumber {
        key: "ringSize",
        ending: "Size",
        get: |r| r.size,
        set: |rings, v| rings.picked_mut().size = v.max(0.),
    },
    RingNumber {
        key: "ringBend",
        ending: "Bend",
        get: |r| r.bend,
        set: |rings, v| rings.picked_mut().bend = v.max(0.),
    },
    RingNumber {
        key: "ringTurn",
        ending: "Turn",
        get: |r| r.turn.to_radians(),
        set: |rings, v| rings.picked_mut().turn = v.to_degrees(),
    },
    RingNumber {
        key: "ringTwist",
        ending: "Twist",
        get: |r| r.twist.to_radians(),
        set: |rings, v| rings.picked_mut().twist = v.to_degrees(),
    },
    RingNumber {
        key: "ringFalloff",
        ending: "Falloff",
        get: |r| r.falloff,
        set: |rings, v| rings.picked_mut().falloff = v.clamp(0., 1.),
    },
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct BendBoxOp {
    pub strength: f64,
    pub direction: f64,
    pub mode: u32,
    pub origin: u32,
    pub axis: u32,
    pub show_box: bool,
    pub rings: BendRings,
    pub ring_count: u32,
    pub ring_current: u32,
    pub ring_position: f64,
    pub ring_size: f64,
    pub ring_bend: f64,
    pub ring_turn: f64,
    pub ring_twist: f64,
    pub ring_falloff: f64,
    pub ring_blend: u32,
    pub box_size_x: f64,
    pub box_size_y: f64,
    pub box_size_z: f64,
    pub box_center_x: f64,
    pub box_center_y: f64,
    pub box_center_z: f64,
    pub box_rotation: DQuat,
}
impl Default for BendBoxOp {
    fn default() -> Self {
        Self::from(&BendBoxOptions::default())
    }
}
impl From<&BendBoxOptions> for BendBoxOp {
    fn from(o: &BendBoxOptions) -> Self {
        let place = |found: Option<usize>| found.unwrap_or(0) as u32;
        let ring = o.rings.picked();
        let [
            ring_position,
            ring_size,
            ring_bend,
            ring_turn,
            ring_twist,
            ring_falloff,
        ] = RING_NUMBERS.map(|n| (n.get)(&ring));
        Self {
            strength: o.strength.to_radians(),
            direction: o.direction.to_radians(),
            mode: place(MODES.iter().position(|&m| m == o.mode)),
            origin: place(ORIGINS.iter().position(|&m| m == o.origin)),
            axis: o.area.axis as u32,
            show_box: o.show_box,
            ring_count: o.rings.list.len() as u32,
            ring_current: o.rings.current as u32,
            ring_position,
            ring_size,
            ring_bend,
            ring_turn,
            ring_twist,
            ring_falloff,
            ring_blend: place(BLENDS.iter().position(|&b| b == o.rings.blend)),
            rings: o.rings.clone(),
            box_size_x: o.area.size.x,
            box_size_y: o.area.size.y,
            box_size_z: o.area.size.z,
            box_center_x: o.area.center.x,
            box_center_y: o.area.center.y,
            box_center_z: o.area.center.z,
            box_rotation: o.area.rotation,
        }
    }
}

impl BendBoxOp {
    /// The step's settings as the tool has them, in the mesh's own space.
    pub fn options(&self) -> Result<BendBoxOptions> {
        let pick = "DForm has no such choice";
        let o = BendBoxOptions {
            area: DeformBox {
                center: DVec3::new(self.box_center_x, self.box_center_y, self.box_center_z),
                rotation: self.box_rotation,
                size: DVec3::new(self.box_size_x, self.box_size_y, self.box_size_z),
                axis: self.axis as usize,
            },
            strength: self.strength.to_degrees(),
            direction: self.direction.to_degrees(),
            mode: *MODES.get(self.mode as usize).ok_or(pick)?,
            origin: *ORIGINS.get(self.origin as usize).ok_or(pick)?,
            rings: self.rings.clone(),
            show_box: self.show_box,
        };
        o.validate()?;
        Ok(o)
    }
}
impl TypedOp for BendBoxOp {
    fn validate(&self) -> Result<()> {
        self.options().map(|_| ())
    }
    fn field_unavailable(key: &str, values: &Value) -> Option<String> {
        use crate::deformers::bend_rings::{
            END_RING_STAYS, END_RING_TURN, FAR_RING_BEND, MIDDLE_FALLOFF,
        };
        let rings = rings_of(values)?;
        let far = if values.get("origin").and_then(Value::as_u64) == Some(TOP) {
            0
        } else {
            rings.list.len() - 1
        };
        let end = rings.is_end(rings.current);
        match key {
            "ringPosition" if end => Some(END_RING_STAYS.into()),
            "ringBend" if rings.current == far => Some(FAR_RING_BEND.into()),
            "ringTurn" if end => Some(END_RING_TURN.into()),
            "ringFalloff" if !end => Some(MIDDLE_FALLOFF.into()),
            _ => None,
        }
    }
    /// The rows show the current ring, whatever a file or script says.
    fn upgrade(_version: u32, values: &mut Value) {
        if let (Some(rings), Some(map)) = (rings_of(values), values.as_object_mut()) {
            show_rings(&rings, map);
        }
    }
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let o = self.options()?;
        let placer = o.placer();
        deform(ctx, 1., |p| placer.place(p))
    }
}

/// The rings in a step's `values`, when they are sound.
fn rings_of(values: &Value) -> Option<BendRings> {
    let rings: BendRings = serde_json::from_value(values.get(RINGS)?.clone()).ok()?;
    rings.validate().ok()?;
    Some(rings)
}

/// Writes `rings` and the rows that follow them.
fn show_rings(rings: &BendRings, map: &mut Map<String, Value>) {
    let ring = rings.picked();
    map.insert(COUNT.into(), rings.list.len().into());
    map.insert(CURRENT.into(), rings.current.into());
    let blend = BLENDS.iter().position(|&b| b == rings.blend);
    map.insert(BLEND.into(), blend.unwrap_or(0).into());
    for n in &RING_NUMBERS {
        map.insert(n.key.into(), (n.get)(&ring).into());
    }
    if let Ok(value) = serde_json::to_value(rings) {
        map.insert(RINGS.into(), value);
    }
}

/// `changes` to the rows of a DForm step's rings, carried out on the rings
/// in `map`; the rows then show them. Any other step is left as it is.
pub(crate) fn rings_follow(
    type_id: &str,
    changes: &Map<String, Value>,
    map: &mut Map<String, Value>,
) -> Result<()> {
    let about_rings = |k: &str| [RINGS, BLEND].contains(&k) || follows_ring(k);
    if type_id != BEND_BOX_ID || !changes.keys().any(|k| about_rings(k)) {
        return Ok(());
    }
    let given = |key: &str| -> Result<Option<f64>> {
        let number = |v: &Value| v.as_f64().ok_or_else(|| format!("{key} must be a number"));
        changes.get(key).map(number).transpose()
    };
    let mut rings: BendRings = serde_json::from_value(map.get(RINGS).cloned().unwrap_or_default())
        .map_err(|e| e.to_string())?;
    rings.validate()?;
    if let Some(n) = given(COUNT)? {
        // New rings carry on the bend they land in, which Origin decides.
        let origin = map.get("origin").and_then(Value::as_u64);
        let mut o = BendBoxOptions {
            origin: *ORIGINS
                .get(origin.unwrap_or(0) as usize)
                .ok_or("DForm has no such choice")?,
            rings,
            ..Default::default()
        };
        o.set_ring_count(n.max(0.) as usize)?;
        rings = o.rings;
    }
    if let Some(n) = given(BLEND)? {
        let blend = BLENDS.get(n.max(0.) as usize);
        rings.blend = *blend.ok_or("DForm has no such choice")?;
    }
    if let Some(n) = given(CURRENT)? {
        rings.current = (n.max(0.) as usize).min(rings.list.len() - 1);
    }
    for n in &RING_NUMBERS {
        if let Some(v) = given(n.key)? {
            (n.set)(&mut rings, v);
        }
    }
    show_rings(&rings, map);
    Ok(())
}

/// Whether value `key` of a DForm step shows whichever ring is current.
pub(crate) fn follows_ring(key: &str) -> bool {
    [COUNT, CURRENT].contains(&key) || RING_NUMBERS.iter().any(|n| n.key == key)
}

/// `ring2Turn`: the ring with id 2 and its Turn.
fn parse(channel: &str) -> Option<(u32, &'static RingNumber)> {
    let rest = channel.strip_prefix("ring")?;
    let digits = rest.find(|c: char| !c.is_ascii_digit())?;
    let number = RING_NUMBERS.iter().find(|n| n.ending == &rest[digits..])?;
    Some((rest[..digits].parse().ok()?, number))
}

/// The row a ring's channel shows on while that ring is current.
pub fn ring_field(channel: &str) -> Option<&'static str> {
    parse(channel).map(|(_, n)| n.key)
}

/// The channel behind row `key` of a step of type `type_id`: the current
/// ring's own for a ring's number, else the key itself.
pub fn ring_channel(type_id: &str, values: &Value, key: &str) -> String {
    let own = || {
        let n = RING_NUMBERS.iter().find(|n| n.key == key)?;
        Some(format!("ring{}{}", rings_of(values)?.picked().id, n.ending))
    };
    (type_id == BEND_BOX_ID)
        .then(own)
        .flatten()
        .unwrap_or_else(|| key.into())
}

/// Every ring's channels, bottom to top.
pub(crate) fn ring_channels(values: &Value) -> Vec<String> {
    let rings = rings_of(values).map_or(Vec::new(), |r| r.list);
    let of = |r: &BendRing| RING_NUMBERS.map(|n| format!("ring{}{}", r.id, n.ending));
    rings.iter().flat_map(of).collect()
}

/// What a ring's channel holds; `None` when that ring is gone.
pub(crate) fn ring_value(values: &Value, channel: &str) -> Option<f64> {
    let (id, n) = parse(channel)?;
    rings_of(values)?
        .list
        .iter()
        .find(|r| r.id == id)
        .map(n.get)
}

/// The change to the step's values that sets a ring's channel; the ring
/// that is current stays so.
pub(crate) fn ring_changes(
    values: &Value,
    channel: &str,
    value: f64,
) -> Option<Map<String, Value>> {
    let (id, n) = parse(channel)?;
    let mut rings = rings_of(values)?;
    let current = rings.current;
    rings.current = rings.list.iter().position(|r| r.id == id)?;
    (n.set)(&mut rings, value);
    rings.current = current;
    Some(
        [(RINGS.to_owned(), serde_json::to_value(rings).ok()?)]
            .into_iter()
            .collect(),
    )
}

/// A DForm step's settings from its `values`, in the mesh's own space.
pub fn options_of(values: &Value) -> Result<BendBoxOptions> {
    let own = crate::meshops::meshop_deformer_influence::own_values(values);
    let op: BendBoxOp = serde_json::from_value(own).map_err(|e| e.to_string())?;
    op.options()
}

/// The values that give a DForm step the settings `o`.
pub fn changes_to(o: &BendBoxOptions) -> Map<String, Value> {
    match serde_json::to_value(BendBoxOp::from(o)) {
        Ok(Value::Object(mut map)) => {
            // The rings bring their rows along ([`rings_follow`]).
            map.retain(|k, _| !(follows_ring(k) || k == BLEND));
            map
        }
        _ => Map::new(),
    }
}

impl Editor {
    /// The values that put DForm step `r`'s box round what the step gets
    /// from the ones below it.
    pub fn bend_box_step_fitted(&self, r: OpRef) -> Result<Map<String, Value>> {
        let gone = "That mesh operation doesn't exist";
        let item = self.scene.item(r.item).ok_or(gone)?;
        let ops = &item.mesh_stack.as_ref().ok_or(gone)?.ops;
        let at = ops.iter().position(|o| o.id == r.op).ok_or(gone)?;
        let level = match at.checked_sub(1) {
            Some(below) => StackLevel::Op(ops[below].id),
            None => StackLevel::Base,
        };
        let below = self.stack_level_mesh(r.item, level).map(|(mesh, _)| mesh);
        let points = below.as_ref().map_or(&item.mesh.vertices, |m| &m.vertices);
        let mut o = options_of(&ops[at].kind.values())?;
        o.area = DeformBox::fitted_to(points, DMat3::IDENTITY, true)?;
        Ok(changes_to(&o))
    }

    /// A DForm step just added gets a box round its mesh; any other step,
    /// or a mesh without points, stays as it is.
    pub(crate) fn fit_new_bend_box(&mut self, r: OpRef) {
        let Ok(fitted) = self.bend_box_step_fitted(r) else {
            return;
        };
        let stack = self.scene.item_mut(r.item);
        let op = stack
            .and_then(|i| i.mesh_stack.as_mut())
            .and_then(|s| s.ops.iter_mut().find(|o| o.id == r.op));
        if let Some(op) = op
            && let Ok(kind) = op.kind.with_values(&fitted)
        {
            op.kind = kind;
        }
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    let angle = |key, label| Field::new(key, label, FieldKind::Angle);
    let percent = |key, label| Field::new(key, label, FieldKind::Percent);
    let most = MOST_RINGS as u32;
    crate::meshops::meshop_deformer_influence::deformers(vec![Arc::new(Typed::<BendBoxOp>::new(
        BEND_BOX_ID,
        "DForm",
        FOLDER,
        false,
        vec![
            angle("strength", "Strength"),
            angle("direction", "Direction"),
            choice("mode", "Mode", &["Limited", "Within Box", "Unlimited"]),
            choice(
                "origin",
                "Origin",
                &["Bottom", "Top", "Center C-Shape", "Center S-Shape"],
            ),
            choice("axis", "Axis", &["X", "Y", "Z"]),
            check("showBox", "Show Box"),
            count(COUNT, "Rings", 2, most),
            count(CURRENT, "Current Ring", 0, most - 1),
            percent("ringPosition", "Ring Position"),
            percent("ringSize", "Ring Size"),
            percent("ringBend", "Ring Bend"),
            angle("ringTurn", "Ring Turn"),
            angle("ringTwist", "Ring Twist"),
            percent("ringFalloff", "Ring Falloff"),
            choice(BLEND, "Ring Blend", &["Smooth", "Straight"]),
            distance("boxSizeX", "Box Size X"),
            distance("boxSizeY", "Box Size Y"),
            distance("boxSizeZ", "Box Size Z"),
            distance("boxCenterX", "Box Center X"),
            distance("boxCenterY", "Box Center Y"),
            distance("boxCenterZ", "Box Center Z"),
            Field::new(RINGS, "Rings", FieldKind::Hidden),
            Field::new("boxRotation", "Box Rotation", FieldKind::Hidden),
        ],
    ))])
}
