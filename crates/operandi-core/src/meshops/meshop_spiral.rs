//! Spiral as a Mesh Stack step (`curve.spiral.item`, Operandi's own id;
//! Jason, 2027-01-01): the curve the Spiral tool draws
//! (`curve_tools/spiral.rs`), in the mesh's own space. The tool makes one
//! of these steps, so the spiral can be changed for as long as it is there;
//! freezing the stack leaves an ordinary curve.
//!
//! As DForm does, it saves its rings as one value (`rings`) and its rows
//! show the current one's numbers (`ringRadius`, `ringTurns`, ...). See
//! `step_rings.rs` for the channels.
//!
//! Set Work Plane doesn't place it: its points are where they were put.
use crate::curve_edit::curve_mesh;
use crate::curve_ops::{CURVE_GROUP, CURVES, appended};
use crate::curves::CurveKind;
use crate::mesh_stack_builtin::{check, choice, count, distance};
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, OpNote, Typed, TypedOp};
use crate::spiral::{
    EVEN_COILS, FEWEST_RINGS, LAST_RING_TURNS, LEAST_POINTS_PER_TURN, LEAST_SPACING,
    MOST_POINTS_PER_TURN, MOST_RINGS, SPACING_DECIDES, SpiralOptions, SpiralRing,
};
use crate::{Mesh, Result};
use glam::{DQuat, DVec3};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::sync::Arc;

pub const SPIRAL_ID: &str = "curve.spiral.item";
/// Said where the coils run into each other. It doesn't stop anything.
pub const COLLIDES: &str = "The coils run into each other where the line bends: make the radius smaller there or the bend wider";

const RINGS: &str = "rings";
const COUNT: &str = "ringCount";
const CURRENT: &str = "ringCurrent";
const FLAT: &str = "flat";
const ROUND_START: &str = "roundStart";
const WIND_BY: &str = "windBy";
/// What `windBy` says for Spacing; 0 is Turns.
const BY_SPACING: u32 = 1;
const TURNS: &str = "ringTurns";
const SPACING: &str = "ringSpacing";

/// One number of a ring: its row's key, the ending of its channel's name,
/// and how to read and set it as the row keeps it.
struct RingNumber {
    key: &'static str,
    ending: &'static str,
    get: fn(&SpiralRing) -> f64,
    set: fn(&mut SpiralRing, f64),
}
const RING_NUMBERS: [RingNumber; 7] = [
    RingNumber {
        key: "ringX",
        ending: "X",
        get: |r| r.at.x,
        set: |r, v| r.at.x = v,
    },
    RingNumber {
        key: "ringY",
        ending: "Y",
        get: |r| r.at.y,
        set: |r, v| r.at.y = v,
    },
    RingNumber {
        key: "ringZ",
        ending: "Z",
        get: |r| r.at.z,
        set: |r, v| r.at.z = v,
    },
    RingNumber {
        key: "ringRadius",
        ending: "Radius",
        get: |r| r.radius,
        set: |r, v| r.radius = v.max(0.),
    },
    RingNumber {
        key: TURNS,
        ending: "Turns",
        get: |r| r.turns,
        set: |r, v| r.turns = v.max(0.),
    },
    RingNumber {
        key: "ringBias",
        ending: "Bias",
        get: |r| r.bias,
        set: |r, v| r.bias = v.clamp(-1., 1.),
    },
    RingNumber {
        key: SPACING,
        ending: "Spacing",
        get: |r| r.spacing,
        set: |r, v| r.spacing = v.max(LEAST_SPACING),
    },
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SpiralOp {
    /// From 1, as the tool counts points.
    pub ring_current: u32,
    pub ring_count: u32,
    pub ring_x: f64,
    pub ring_y: f64,
    pub ring_z: f64,
    pub ring_radius: f64,
    pub ring_turns: f64,
    pub ring_bias: f64,
    #[serde(default)]
    pub ring_spacing: f64,
    /// 0 the rings' Turns, 1 their Spacing.
    #[serde(default)]
    pub wind_by: u32,
    pub easing: f64,
    /// 0 counterclockwise, 1 clockwise.
    pub direction: u32,
    /// Radians.
    pub start_angle: f64,
    pub flat: bool,
    pub points_per_turn: u32,
    pub rings: Vec<SpiralRing>,
    pub frame: DQuat,
    pub round_start: Option<f64>,
}
impl Default for SpiralOp {
    fn default() -> Self {
        // On the first ring, whose Turns go somewhere.
        Self::from(&SpiralOptions {
            current: 0,
            ..SpiralOptions::default()
        })
    }
}
impl From<&SpiralOptions> for SpiralOp {
    fn from(o: &SpiralOptions) -> Self {
        let mut o = o.clone();
        o.settle();
        let [
            ring_x,
            ring_y,
            ring_z,
            ring_radius,
            ring_turns,
            ring_bias,
            ring_spacing,
        ] = RING_NUMBERS.map(|n| (n.get)(o.picked()));
        Self {
            ring_current: o.current as u32 + 1,
            ring_count: o.rings.len() as u32,
            ring_x,
            ring_y,
            ring_z,
            ring_radius,
            ring_turns,
            ring_bias,
            ring_spacing,
            wind_by: if o.by_spacing { BY_SPACING } else { 0 },
            easing: o.easing,
            direction: u32::from(o.clockwise),
            start_angle: o.start_angle.to_radians(),
            flat: o.flat,
            points_per_turn: o.points_per_turn,
            rings: o.rings.clone(),
            frame: o.frame,
            round_start: o.round_start,
        }
    }
}
impl SpiralOp {
    /// The step's settings as the tool has them, in the mesh's own space.
    pub fn options(&self) -> Result<SpiralOptions> {
        if self.direction > 1 {
            return Err("Direction must be 0 (Counterclockwise) or 1 (Clockwise)".into());
        }
        if self.wind_by > BY_SPACING {
            return Err("Wind By must be 0 (Turns) or 1 (Spacing)".into());
        }
        let mut o = SpiralOptions {
            rings: self.rings.clone(),
            current: (self.ring_current as usize)
                .saturating_sub(1)
                .min(self.rings.len().saturating_sub(1)),
            easing: self.easing,
            by_spacing: self.wind_by == BY_SPACING,
            clockwise: self.direction == 1,
            start_angle: self.start_angle.to_degrees(),
            flat: self.flat,
            points_per_turn: self.points_per_turn,
            frame: self.frame,
            round_start: self.round_start,
        };
        o.settle();
        o.validate()?;
        Ok(o)
    }
}
impl TypedOp for SpiralOp {
    fn validate(&self) -> Result<()> {
        self.options().map(|_| ())
    }
    fn field_unavailable(key: &str, values: &Value) -> Option<String> {
        let o = options_of(values).ok()?;
        if [TURNS, SPACING].contains(&key) && o.current == o.last() {
            return Some(LAST_RING_TURNS.into());
        }
        match key {
            TURNS if o.by_spacing => Some(SPACING_DECIDES.into()),
            "easing" | "ringBias" if o.by_spacing => Some(EVEN_COILS.into()),
            _ => None,
        }
    }
    /// Wind By turns the Turns row into a Spacing one (Jason, 2027-01-01).
    fn field_replaced(key: &str, values: &Value) -> bool {
        let by_spacing = values.get(WIND_BY).and_then(Value::as_u64) == Some(BY_SPACING.into());
        (key == TURNS && by_spacing) || (key == SPACING && !by_spacing)
    }
    /// The rows show the current ring, whatever a file or script says.
    fn upgrade(_version: u32, values: &mut Value) {
        if let (Ok(o), Some(map)) = (options_of(values), values.as_object_mut()) {
            show_rings(&o, map);
        }
    }
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let shape = self.options()?.shape()?;
        let straight = CurveKind::Curve {
            start_control: false,
            end_control: false,
        };
        let (points, ways): (Vec<DVec3>, Vec<DVec3>) = shape.points_outward()?.into_iter().unzip();
        let mut curve = curve_mesh(points, false, straight);
        crate::outward::write(&mut curve, 0, &ways);
        if shape.coils_collide() {
            ctx.note(OpNote {
                item: 0,
                text: COLLIDES.into(),
                problem: false,
            });
        }
        appended(ctx, curve)
    }
}

/// A Spiral step's settings from its `values`, in the mesh's own space.
pub fn options_of(values: &Value) -> Result<SpiralOptions> {
    let op: SpiralOp = serde_json::from_value(values.clone()).map_err(|e| e.to_string())?;
    op.options()
}

/// The values that give a Spiral step the settings `o`.
pub fn changes_to(o: &SpiralOptions) -> Map<String, Value> {
    match serde_json::to_value(SpiralOp::from(o)) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

/// Writes the rings of `o` and the rows that follow them.
fn show_rings(o: &SpiralOptions, map: &mut Map<String, Value>) {
    let all = changes_to(o);
    let about_rings = |k: &str| [RINGS, FLAT, ROUND_START, WIND_BY].contains(&k) || follows_ring(k);
    map.extend(all.into_iter().filter(|(k, _)| about_rings(k)));
}

/// `changes` to the rows of a Spiral step's rings, carried out on the rings
/// in `map`; the rows then show them. Rings given whole are taken as they
/// are.
pub(crate) fn rings_follow(
    changes: &Map<String, Value>,
    map: &mut Map<String, Value>,
) -> Result<()> {
    let whole = changes.contains_key(RINGS);
    let about_rings = |k: &String| k == FLAT || k == WIND_BY || follows_ring(k);
    if !whole && !changes.keys().any(about_rings) {
        return Ok(());
    }
    let given = |key: &str| -> Result<Option<f64>> {
        let number = |v: &Value| v.as_f64().ok_or_else(|| format!("{key} must be a number"));
        changes.get(key).map(number).transpose()
    };
    let mut values = map.clone();
    // What these ask for is done below, so that it takes the rings along.
    let flat = (!whole)
        .then(|| changes.get(FLAT).and_then(Value::as_bool))
        .flatten();
    if let Some(flat) = flat {
        values.insert(FLAT.into(), (!flat).into());
    }
    let wind_by = (!whole)
        .then(|| changes.get(WIND_BY).and_then(Value::as_u64))
        .flatten()
        .filter(|&by| by <= BY_SPACING.into());
    if let Some(by) = wind_by {
        values.insert(WIND_BY.into(), (u64::from(BY_SPACING) - by).into());
    }
    values.insert(CURRENT.into(), 1.into());
    let op: SpiralOp = serde_json::from_value(Value::Object(values)).map_err(|e| e.to_string())?;
    let mut o = op.options()?;
    // `map` has the change in already.
    let current = map.get(CURRENT).and_then(Value::as_f64).unwrap_or(1.);
    o.current = ((current - 1.).max(0.) as usize).min(o.last());
    if let Some(flat) = flat {
        o.set_flat(flat);
    }
    if let Some(by) = wind_by {
        o.set_by_spacing(by == u64::from(BY_SPACING));
    }
    if !whole {
        if let Some(n) = given(COUNT)? {
            o.set_ring_count(n.max(0.) as usize)?;
        }
        let current = o.current;
        for n in &RING_NUMBERS {
            if let Some(v) = given(n.key)? {
                (n.set)(&mut o.rings[current], v);
            }
        }
    }
    show_rings(&o, map);
    Ok(())
}

/// Whether value `key` of a Spiral step shows whichever ring is current.
pub(crate) fn follows_ring(key: &str) -> bool {
    [COUNT, CURRENT].contains(&key) || RING_NUMBERS.iter().any(|n| n.key == key)
}

/// `ring2Turns`: the ring with id 2 and its Turns.
fn parse(channel: &str) -> Option<(u32, &'static RingNumber)> {
    let rest = channel.strip_prefix("ring")?;
    let digits = rest.find(|c: char| !c.is_ascii_digit())?;
    let number = RING_NUMBERS.iter().find(|n| n.ending == &rest[digits..])?;
    Some((rest[..digits].parse().ok()?, number))
}

/// See [`super::step_rings`] for these five.
pub(crate) fn ring_field(channel: &str) -> Option<&'static str> {
    parse(channel).map(|(_, n)| n.key)
}
pub(crate) fn ring_channel(values: &Value, key: &str) -> String {
    let own = || {
        let n = RING_NUMBERS.iter().find(|n| n.key == key)?;
        let id = options_of(values).ok()?.picked().id;
        Some(format!("ring{id}{}", n.ending))
    };
    own().unwrap_or_else(|| key.into())
}
pub(crate) fn hauled_channel(values: &Value, key: &str) -> Option<String> {
    let n = RING_NUMBERS
        .iter()
        .find(|n| n.key == key && [TURNS, SPACING].contains(&key))?;
    let o = options_of(values).ok()?;
    let from = o.wound_from();
    (from != o.current).then(|| format!("ring{}{}", o.rings[from].id, n.ending))
}
pub(crate) fn ring_channels(values: &Value) -> Vec<String> {
    let rings = options_of(values).map_or(Vec::new(), |o| o.rings);
    let of = |r: &SpiralRing| RING_NUMBERS.map(|n| format!("ring{}{}", r.id, n.ending));
    rings.iter().flat_map(of).collect()
}
pub(crate) fn ring_value(values: &Value, channel: &str) -> Option<f64> {
    let (id, n) = parse(channel)?;
    let o = options_of(values).ok()?;
    o.rings.iter().find(|r| r.id == id).map(n.get)
}
pub(crate) fn ring_changes(
    values: &Value,
    channel: &str,
    value: f64,
) -> Option<Map<String, Value>> {
    let (id, n) = parse(channel)?;
    let mut o = options_of(values).ok()?;
    (n.set)(o.rings.iter_mut().find(|r| r.id == id)?, value);
    let rings = serde_json::to_value(&o.rings).ok()?;
    Some([(RINGS.to_owned(), rings)].into_iter().collect())
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    let plain = |key, label, kind| Field::new(key, label, kind);
    let most = MOST_RINGS as u32;
    vec![Arc::new(
        Typed::<SpiralOp>::new(
            SPIRAL_ID,
            "Spiral",
            CURVES,
            false,
            vec![
                count(COUNT, "Rings", FEWEST_RINGS as u32, most),
                count(CURRENT, "Current Ring", 1, most),
                distance("ringX", "Position X"),
                distance("ringY", "Position Y"),
                distance("ringZ", "Position Z"),
                distance("ringRadius", "Radius"),
                choice(WIND_BY, "Wind By", &["Turns", "Spacing"]),
                plain(TURNS, "Turns", FieldKind::Number),
                distance(SPACING, "Spacing"),
                plain("ringBias", "Bias", FieldKind::Percent),
                plain("easing", "Easing", FieldKind::Percent),
                choice("direction", "Direction", &["Counterclockwise", "Clockwise"]),
                plain("startAngle", "Start Angle", FieldKind::Angle),
                check(FLAT, "Flat"),
                count(
                    "pointsPerTurn",
                    "Points per Turn",
                    LEAST_POINTS_PER_TURN,
                    MOST_POINTS_PER_TURN,
                ),
                plain(RINGS, "Ring Values", FieldKind::Hidden),
                plain("frame", "Start Frame", FieldKind::Hidden),
                plain(ROUND_START, "Round Start", FieldKind::Hidden),
            ],
        )
        .with_groups(CURVE_GROUP),
    )]
}
