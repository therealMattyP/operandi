//! The constraint commands (physics stage 2, core side): adding a
//! Dynamics Constraint between the selected bodies, editing one, and
//! Glue, which joins every pair of selected bodies that touch with a fixed
//! constraint. They run as `operandi.physics.constraint.*` and
//! `operandi.physics.glue` lines, like the other physics commands.
//!
//! The names are Operandi's own placeholders (docs/COMMAND_NAMES.md);
//! placement and defaults are *provisional* (PHYS-Q11).
use glam::{DMat4, DVec3};
use serde_json::{Map, Value};

use crate::physics_commands::{PhysicsCommand, boolean, id_arg, number, text, vector};
use crate::physics_constraint_axes::{AXIS_WORDS, AxisEdit, axis_index};
use crate::physics_constraints::{
    CONSTRAINT_NAME, ConstraintEdit, ConstraintType, DEFAULT_GLUE_DISTANCE, PhysicsConstraint,
};
use crate::physics_items::PhysicsData;
use crate::{Command, Editor, Result, Scene};

type Args = Map<String, Value>;

/// Glue reaches at most this far, metres.
pub const MAX_GLUE_DISTANCE: f64 = 1000.0;
/// A new glue constraint's name base.
pub const GLUE_NAME: &str = "Glue";

/// An undoable constraint edit (`PhysicsCommand::Constraint`).
#[derive(Clone, Debug, PartialEq)]
pub enum ConstraintCommand {
    /// Adds a constraint of `kind` joining body `a` to `b` (the world when
    /// `None`), between the two bodies, and selects it.
    Add {
        kind: ConstraintType,
        a: u64,
        b: Option<u64>,
    },
    Edit {
        items: Vec<u64>,
        edit: ConstraintEdit,
    },
    /// Joins every pair of `items` (bodies) whose bounding boxes are at
    /// most `distance` apart with a fixed constraint.
    Glue { items: Vec<u64>, distance: f64 },
    /// Scales the break limits of the bonds among or under `items` by
    /// `factor`, weighted by the active falloff (physics_bond_strength.rs).
    Strength { items: Vec<u64>, factor: f64 },
}

const NOT_A_CONSTRAINT: &str = "Select Dynamics Constraints";

impl Editor {
    pub(crate) fn physics_constraint(&mut self, cmd: ConstraintCommand) -> Result<()> {
        match cmd {
            ConstraintCommand::Add { kind, a, b } => {
                check_bodies(&self.scene, a, b)?;
                let centre_a = body_centre(&self.scene, a)?;
                let centre_b = b.map(|b| body_centre(&self.scene, b)).transpose()?;
                // Between the two bodies; a spring runs from A's centre to
                // B's (or straight up from A to the world).
                let (at, end) = match (kind, centre_b) {
                    (ConstraintType::Spring, Some(cb)) => (centre_a, cb),
                    (ConstraintType::Spring, None) => (centre_a, centre_a + DVec3::Y),
                    (_, Some(cb)) => ((centre_a + cb) * 0.5, (centre_a + cb) * 0.5),
                    (_, None) => (centre_a, centre_a),
                };
                let before = self.scene.clone();
                let id = self
                    .scene
                    .add_physics_constraint(kind, a, b, at, CONSTRAINT_NAME)?;
                if let Some(c) = self.constraint_mut(id) {
                    c.spring_end = end;
                }
                self.scene.select_item(Some(id));
                self.record(format!("Add {} Constraint", kind.label()), before);
                Ok(())
            }
            ConstraintCommand::Edit { items, edit } => {
                edit.check()?;
                match edit {
                    ConstraintEdit::BodyA(None) => {
                        return Err("Body A has to be a physics body".into());
                    }
                    ConstraintEdit::BodyA(Some(id)) | ConstraintEdit::BodyB(Some(id))
                        if self.scene.item(id).and_then(|i| i.physics_body()).is_none() =>
                    {
                        return Err(format!("Item {id} isn't a physics body"));
                    }
                    ConstraintEdit::Follow(Some(id))
                        if self
                            .scene
                            .item(id)
                            .and_then(|i| i.physics_constraint())
                            .is_none() =>
                    {
                        return Err(format!("Item {id} isn't a Dynamics Constraint"));
                    }
                    ConstraintEdit::Follow(Some(id)) if items.contains(&id) => {
                        return Err("A constraint can't follow itself".into());
                    }
                    _ => {}
                }
                let items: Vec<u64> = items
                    .into_iter()
                    .filter(|&id| {
                        self.scene
                            .item(id)
                            .is_some_and(|i| i.is_physics_constraint())
                    })
                    .collect();
                if items.is_empty() {
                    return Err(NOT_A_CONSTRAINT.into());
                }
                let before = self.scene.clone();
                for id in items {
                    if let Some(c) = self.constraint_mut(id) {
                        edit.apply(c);
                        if c.body_a.is_some() && c.body_a == c.body_b {
                            self.scene = before;
                            return Err("Body A and Body B can't be the same item".into());
                        }
                    }
                }
                self.record(edit.label().into(), before);
                Ok(())
            }
            ConstraintCommand::Glue { items, distance } => self.physics_glue(&items, distance),
            ConstraintCommand::Strength { items, factor } => {
                self.physics_bond_strength(&items, factor)
            }
        }
    }

    pub(super) fn constraint_mut(&mut self, id: u64) -> Option<&mut PhysicsConstraint> {
        let item = self.scene.item_mut(id)?;
        if !item.is_physics_constraint() {
            return None;
        }
        match item.common.physics.as_deref_mut() {
            Some(PhysicsData::Constraint(c)) => Some(c),
            _ => None,
        }
    }

    fn physics_glue(&mut self, items: &[u64], distance: f64) -> Result<()> {
        if !(distance.is_finite() && (0.0..=MAX_GLUE_DISTANCE).contains(&distance)) {
            return Err(format!(
                "The glue distance must be between 0 and {MAX_GLUE_DISTANCE} m"
            ));
        }
        let bodies: Vec<u64> = items
            .iter()
            .copied()
            .filter(|&id| self.scene.item(id).and_then(|i| i.physics_body()).is_some())
            .collect();
        if bodies.len() < 2 {
            return Err("Select at least two physics bodies to glue".into());
        }
        let boxes = bodies
            .iter()
            .map(|&id| Ok((id, world_box(&self.scene, id)?)))
            .collect::<Result<Vec<_>>>()?;
        let pairs = touching_pairs(&boxes, distance)?;
        let glued = |a: u64, b: u64| {
            self.scene.physics_constraints().any(|i| {
                let c = i.physics_constraint().expect("filtered");
                matches!(c.kind, ConstraintType::Fixed | ConstraintType::Bond)
                    && ((c.body_a == Some(a) && c.body_b == Some(b))
                        || (c.body_a == Some(b) && c.body_b == Some(a)))
            })
        };
        let new: Vec<[u64; 2]> = pairs.into_iter().filter(|&[a, b]| !glued(a, b)).collect();
        if new.is_empty() {
            return Err("None of the selected bodies touch, or they are glued already".into());
        }
        let before = self.scene.clone();
        let mut last = None;
        for [a, b] in new {
            let (lo_a, hi_a) = boxes.iter().find(|x| x.0 == a).expect("paired").1;
            let (lo_b, hi_b) = boxes.iter().find(|x| x.0 == b).expect("paired").1;
            // The middle of where the two boxes meet (or nearly meet).
            let at = (lo_a.max(lo_b) + hi_a.min(hi_b)) * 0.5;
            let id = self.scene.add_physics_constraint(
                ConstraintType::Fixed,
                a,
                Some(b),
                at,
                GLUE_NAME,
            )?;
            last = Some(id);
        }
        self.scene.select_item(last);
        self.record("Glue".into(), before);
        Ok(())
    }
}

/// Refuses a constraint between items that aren't bodies, or a body and
/// itself.
fn check_bodies(scene: &Scene, a: u64, b: Option<u64>) -> Result<()> {
    for id in std::iter::once(a).chain(b) {
        if scene.item(id).and_then(|i| i.physics_body()).is_none() {
            return Err(format!(
                "Item {id} isn't a physics body: make it dynamic, kinematic or a collider first"
            ));
        }
    }
    if b == Some(a) {
        return Err("A constraint joins two different bodies".into());
    }
    Ok(())
}

/// The world-space bounding box of a body: its mesh's points, or a
/// locator's collider size around its centre.
fn world_box(scene: &Scene, id: u64) -> Result<(DVec3, DVec3)> {
    let item = scene
        .item(id)
        .ok_or_else(|| format!("There is no item {id}"))?;
    let world: DMat4 = scene.world_matrix(id)?;
    let local: Vec<DVec3> = if item.mesh.vertices.is_empty() {
        let half = item
            .physics_body()
            .map_or(DVec3::splat(0.5), |b| DVec3::splat(b.size * 0.5));
        (0..8)
            .map(|i| {
                let sign = |bit: usize| if i & bit == 0 { -1.0 } else { 1.0 };
                DVec3::new(sign(1), sign(2), sign(4)) * half
            })
            .collect()
    } else {
        item.mesh.vertices.clone()
    };
    Ok(local.iter().fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), p| {
            let p = world.transform_point3(*p);
            (lo.min(p), hi.max(p))
        },
    ))
}

/// The middle of a body's world bounding box.
fn body_centre(scene: &Scene, id: u64) -> Result<DVec3> {
    let (lo, hi) = world_box(scene, id)?;
    Ok((lo + hi) * 0.5)
}

#[cfg(feature = "physics")]
fn touching_pairs(boxes: &[(u64, (DVec3, DVec3))], distance: f64) -> Result<Vec<[u64; 2]>> {
    use operandi_physics as op;
    let boxes: Vec<(op::BodyId, op::Vec3, op::Vec3)> = boxes
        .iter()
        .map(|(id, (lo, hi))| {
            (
                op::BodyId(*id),
                lo.as_vec3().to_array(),
                hi.as_vec3().to_array(),
            )
        })
        .collect();
    // Half the distance on each box: their gap closes at `distance`.
    Ok(op::touching_pairs(&boxes, (distance * 0.5) as f32)
        .into_iter()
        .map(|[a, b]| [a.0, b.0])
        .collect())
}

#[cfg(not(feature = "physics"))]
fn touching_pairs(_boxes: &[(u64, (DVec3, DVec3))], _distance: f64) -> Result<Vec<[u64; 2]>> {
    Err("This build of Operandi has no physics".into())
}

/// The constraints `item` names, or the selected ones.
fn constraints_arg(e: &Editor, a: &Args) -> Result<Vec<u64>> {
    match id_arg(a, "item")? {
        Some(id) if e.scene.item(id).is_some() => Ok(vec![id]),
        Some(id) => Err(format!("There is no item {id}")),
        None => Ok(e.scene.picked_items()),
    }
}

/// A body argument: an item id, or 0 / none / world for none.
fn optional_id(a: &Args) -> Result<Option<u64>> {
    if let Ok(t) = text(a)
        && ["none", "world", "off", ""].contains(&t.to_ascii_lowercase().as_str())
    {
        return Ok(None);
    }
    let v = number(a)?;
    if v.fract() != 0.0 || v < 0.0 {
        return Err("value is an item id".into());
    }
    Ok((v != 0.0).then_some(v as u64))
}

/// A number, or none / off / 0 for no value (break force and torque).
fn optional_number(a: &Args, zero_is_none: bool) -> Result<Option<f64>> {
    if let Ok(t) = text(a)
        && ["none", "off", "auto", "never"].contains(&t.to_ascii_lowercase().as_str())
    {
        return Ok(None);
    }
    let v = number(a)?;
    Ok((!(zero_is_none && v == 0.0)).then_some(v))
}

/// What a bad constraint type is told.
const TYPE_WORDS_HINT: &str = "type is fixed, ball, hinge, slider, spring, bond or custom";

/// `operandi.physics.constraint.set attr:<name> value:<v>`'s edit; an
/// axis of a Custom constraint is `attr:<axis>.<field>`, such as
/// `attr:turnX.mode value:limited`.
fn constraint_edit(a: &Args) -> Result<ConstraintEdit> {
    let attr = a
        .get("attr")
        .and_then(Value::as_str)
        .ok_or("attr names the setting")?;
    if let Some((axis, field)) = attr.split_once('.') {
        let k = axis_index(axis)
            .ok_or_else(|| format!("Unknown axis {axis}: use one of {}", AXIS_WORDS.join(", ")))?;
        return Ok(ConstraintEdit::Axis(
            k,
            AxisEdit::parse(field, || text(a), || number(a))?,
        ));
    }
    Ok(match attr {
        "type" => {
            ConstraintEdit::Kind(ConstraintType::from_word(&text(a)?).ok_or(TYPE_WORDS_HINT)?)
        }
        "bodyA" => ConstraintEdit::BodyA(optional_id(a)?),
        "bodyB" => ConstraintEdit::BodyB(optional_id(a)?),
        "limits" => ConstraintEdit::Limited(boolean(a)?),
        "lower" => ConstraintEdit::Lower(number(a)?),
        "upper" => ConstraintEdit::Upper(number(a)?),
        "motor" => ConstraintEdit::Motor(boolean(a)?),
        "motorSpeed" => ConstraintEdit::MotorSpeed(number(a)?),
        "motorStrength" => ConstraintEdit::MotorForce(number(a)?),
        "springEnd" => ConstraintEdit::SpringEnd(vector(a)?),
        "restLength" => ConstraintEdit::RestLength(optional_number(a, false)?),
        "stiffness" => ConstraintEdit::Stiffness(number(a)?),
        "damping" => ConstraintEdit::Damping(number(a)?),
        "breakForce" => ConstraintEdit::BreakForce(optional_number(a, true)?),
        "breakTorque" => ConstraintEdit::BreakTorque(optional_number(a, true)?),
        "collide" => ConstraintEdit::Collide(boolean(a)?),
        "enabled" => ConstraintEdit::Enabled(boolean(a)?),
        "follow" => ConstraintEdit::Follow(optional_id(a)?),
        "followRatio" => ConstraintEdit::FollowRatio(number(a)?),
        other => return Err(format!("Unknown constraint setting {other}")),
    })
}

/// The handler of `operandi.physics.constraint.*` and `operandi.physics.glue`.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    let cmd = match name {
        "operandi.physics.constraint.add" => {
            let kind = match a.get("type") {
                None | Some(Value::Null) => ConstraintType::Fixed,
                Some(v) => ConstraintType::from_word(v.as_str().unwrap_or_default())
                    .ok_or(TYPE_WORDS_HINT)?,
            };
            let picked: Vec<u64> = e
                .scene
                .picked_items()
                .into_iter()
                .filter(|&id| e.scene.item(id).and_then(|i| i.physics_body()).is_some())
                .collect();
            let given_a = id_arg(a, "bodyA")?;
            let given_b = id_arg(a, "bodyB")?;
            let (body_a, body_b) = match (given_a, given_b) {
                (Some(x), y) => (x, y),
                (None, Some(_)) => return Err("Give bodyA as well as bodyB".into()),
                (None, None) => match picked[..] {
                    [x] => (x, None),
                    [x, y] => (x, Some(y)),
                    [] => return Err("Select one physics body (held to the world) or two".into()),
                    _ => return Err("Select only one or two physics bodies".into()),
                },
            };
            ConstraintCommand::Add {
                kind,
                a: body_a,
                b: body_b,
            }
        }
        "operandi.physics.constraint.set" => ConstraintCommand::Edit {
            items: constraints_arg(e, a)?,
            edit: constraint_edit(a)?,
        },
        "operandi.physics.constraint.strength" => ConstraintCommand::Strength {
            items: constraints_arg(e, a)?,
            factor: {
                let mut only = Args::new();
                only.insert(
                    "value".into(),
                    a.get("factor").cloned().unwrap_or(Value::Null),
                );
                number(&only).map_err(|_| "factor is a number, such as 0.5 or 2")?
            },
        },
        "operandi.physics.glue" => ConstraintCommand::Glue {
            items: e.scene.picked_items(),
            distance: match a.get("distance") {
                None | Some(Value::Null) => DEFAULT_GLUE_DISTANCE,
                Some(_) => {
                    let mut only = Args::new();
                    only.insert("value".into(), a["distance"].clone());
                    number(&only)?
                }
            },
        },
        _ => return Err(format!("Unknown physics command {name}")),
    };
    Ok(Some(Command::Physics(PhysicsCommand::Constraint(cmd))))
}

/// The constraints for `operandi.physics.query`.
pub fn query(e: &Editor) -> Vec<Value> {
    let broken = e.physics_broken_constraints();
    e.scene
        .physics_constraints()
        .map(|item| {
            let c = item.physics_constraint().expect("filtered");
            let p = item.transform.translation;
            serde_json::json!({
                "item": item.id,
                "name": item.name,
                "type": c.kind.word(),
                "bodyA": c.body_a,
                "bodyB": c.body_b,
                "position": [p.x, p.y, p.z],
                "limits": c.limited,
                "lower": c.lower,
                "upper": c.upper,
                "motor": c.motor,
                "motorSpeed": c.motor_speed,
                "motorStrength": c.motor_force,
                "springEnd": [c.spring_end.x, c.spring_end.y, c.spring_end.z],
                "restLength": c.rest_length,
                "stiffness": c.stiffness,
                "damping": c.damping,
                "breakForce": c.break_force,
                "breakTorque": c.break_torque,
                "collide": c.collide,
                "enabled": c.enabled,
                "follow": c.follow,
                "followRatio": c.follow_ratio,
                "axes": axes_query(c),
                "broken": broken.contains(&item.id),
            })
        })
        .collect()
}

/// A Custom constraint's axes for `operandi.physics.query`, by axis word;
/// `null` for the other types.
fn axes_query(c: &PhysicsConstraint) -> Value {
    if c.kind != ConstraintType::Custom {
        return Value::Null;
    }
    let axes: Map<String, Value> = (AXIS_WORDS.iter().zip(&c.axes))
        .map(|(word, a)| {
            (
                (*word).to_string(),
                serde_json::to_value(a).unwrap_or(Value::Null),
            )
        })
        .collect();
    Value::Object(axes)
}
