//! Rig pieces (BEHAVIOR-RIG-PHASE4, RG-xx): constraints and dynamic
//! parents, as scene data.
//!
//! A piece controls one item (`item`) and reads others (`targets`). A
//! modifier can be added before it has an item to control. A piece's
//! settings are channels (AR-07): numbers in `values` under names such as
//! `influence`, `weight.0` or `offset.pos.X`, keyable like any channel
//! (`ChannelKey { item: piece.id, channel }`; piece ids come from the
//! scene's item id counter, so they never collide with items). Nothing a
//! piece computes is stored here or on the item: the evaluated result
//! lives in the engine (rig_eval.rs, eval_state.rs) and the item keeps its
//! own channels (ACS-API-31).
//!
//! A piece of a kind this build doesn't know loads as "missing": it is kept
//! and saved back untouched, and evaluates as if disabled (§8 Files).
//!
//! Item pivots (RG-14) are rows of the item's transform stack
//! (scene_items/item_pivot.rs); this file reads and writes their channels.
pub use crate::scene_items::item_pivot::{Pivot, PivotRow};
use glam::{DMat4, DQuat, DVec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The scene's rig: pieces in evaluation order per item.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rig {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pieces: Vec<Piece>,
    /// Item pivots as files before native version 180 hold them, by item;
    /// opening one moves them to the items (`Scene::adopt_rig_pivots`).
    #[serde(
        default,
        rename = "pivots",
        skip_serializing,
        deserialize_with = "old_pivot_list"
    )]
    pub(crate) old_pivots: BTreeMap<u64, Pivot>,
    /// Joints' IK settings and limits (ik_joint.rs, IK-24/40), by joint.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub joint_ik: Vec<crate::ik_joint::JointIk>,
    /// Full-body IK tasks (ik_body.rs, IK-22/25).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ik_tasks: Vec<crate::ik_body::Task>,
    /// IK-33 Disable IK: no IK solver runs (saved).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ik_disabled: bool,
    /// User channels (RG-53), in the order added.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub user: Vec<UserChannel>,
    /// Character rigs (character_rig.rs, ACS-10; saved, native v63).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub characters: Vec<crate::character_rig::CharacterRig>,
    /// Schematic workspaces (schematic_pages.rs, SC-91; native v67).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workspaces: Vec<crate::schematic_pages::Workspace>,
    /// Item nodes' mapped channels (rig_node_maps.rs, NG-17a; native v134).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub node_maps: Vec<crate::rigging::rig_node_maps::NodeMap>,
    /// Nodegraph ports (graph_ports.rs, NG-64; native v135).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub graph_ports: Vec<crate::rigging::graph_ports::GraphPort>,
    /// Groups (graph_groups.rs, NG-53; native v136).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub graph_groups: Vec<crate::rigging::graph_groups::GraphGroup>,
    /// On an evaluated copy (rig_eval::apply): the document scene it was
    /// made from, for exports that evaluate other times. Never saved.
    #[serde(skip)]
    pub source: Option<std::sync::Arc<crate::Scene>>,
    /// On an evaluated copy: the setup-pose local matrix of every item
    /// the rig moved, from before it moved them (skin.rs bind pose).
    #[serde(skip)]
    pub setup_locals: BTreeMap<u64, glam::DMat4>,
    /// On an evaluated copy: the rest (Base) mesh of each item shown by
    /// its skin, for exports that write the skin rather than its result
    /// (UsdSkel, §7).
    #[serde(skip)]
    pub skin_bases: BTreeMap<u64, crate::MeshSlot>,
    /// On a copy being evaluated or evaluated: what each modifier's
    /// [`OUT`] holds, by piece. Never saved.
    #[serde(skip)]
    pub outputs: BTreeMap<u64, f64>,
    /// On an evaluated copy: the items whose Visible a link or modifier
    /// set. Never saved.
    #[serde(skip)]
    pub driven_visible: BTreeSet<u64>,
}

/// A user channel's value type (RG-53).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UserType {
    #[default]
    Float,
    Distance,
    Angle,
    Percentage,
    Time,
    Integer,
    Boolean,
    Choice,
    String,
    Divider,
}

impl UserType {
    pub fn parse(s: &str) -> Option<UserType> {
        Some(match s.to_ascii_lowercase().as_str() {
            "float" => UserType::Float,
            "distance" => UserType::Distance,
            "angle" => UserType::Angle,
            "percentage" | "percent" => UserType::Percentage,
            "time" => UserType::Time,
            "integer" | "int" => UserType::Integer,
            "boolean" | "bool" => UserType::Boolean,
            "choice" => UserType::Choice,
            "string" | "text" => UserType::String,
            "divider" => UserType::Divider,
            _ => return None,
        })
    }
    /// Holds a number (keyable, linkable).
    pub fn numeric(self) -> bool {
        !matches!(self, UserType::String | UserType::Divider)
    }
    pub fn name(self) -> &'static str {
        match self {
            UserType::Float => "float",
            UserType::Distance => "distance",
            UserType::Angle => "angle",
            UserType::Percentage => "percentage",
            UserType::Time => "time",
            UserType::Integer => "integer",
            UserType::Boolean => "boolean",
            UserType::Choice => "choice",
            UserType::String => "string",
            UserType::Divider => "divider",
        }
    }
}

/// A user channel's components (RG-53 Mode).
pub fn mode_components(mode: &str) -> Option<&'static [&'static str]> {
    Some(match mode.to_ascii_lowercase().as_str() {
        "scalar" | "" => &[""],
        "xy" | "vectorxy" => &["X", "Y"],
        "xyz" | "vectorxyz" => &["X", "Y", "Z"],
        "rgb" => &["R", "G", "B"],
        "rgba" => &["R", "G", "B", "A"],
        "uv" => &["U", "V"],
        "uvw" => &["U", "V", "W"],
        _ => return None,
    })
}

/// A user channel on an item (RG-53).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UserChannel {
    pub item: u64,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub display: String,
    #[serde(default)]
    pub ty: UserType,
    /// scalar, xy, xyz, rgb, rgba, uv or uvw.
    #[serde(default = "scalar", skip_serializing_if = "is_scalar")]
    pub mode: String,
    #[serde(default)]
    pub default: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    /// Choice names (Choice type).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
    /// Values by component ("" for a scalar); missing = the default.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, f64>,
    /// A String channel's text.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
}

fn scalar() -> String {
    "scalar".into()
}
fn is_scalar(m: &str) -> bool {
    m == "scalar"
}

impl UserChannel {
    /// The channel names it makes: `name` for a scalar, `name.X`... for
    /// the vector modes; none for a divider or a string.
    pub fn channel_names(&self) -> Vec<String> {
        if !self.ty.numeric() {
            return Vec::new();
        }
        mode_components(&self.mode)
            .unwrap_or(&[""])
            .iter()
            .map(|c| {
                if c.is_empty() {
                    self.name.clone()
                } else {
                    format!("{}.{c}", self.name)
                }
            })
            .collect()
    }
    /// Whether `channel` names this channel (or one of its components).
    pub fn has(&self, channel: &str) -> bool {
        self.component(channel).is_some() || (!self.ty.numeric() && channel == self.name)
    }
    fn component(&self, channel: &str) -> Option<String> {
        let comps = mode_components(&self.mode).unwrap_or(&[""]);
        if channel == self.name {
            return (comps == [""]).then(String::new);
        }
        let rest = channel.strip_prefix(&self.name)?.strip_prefix('.')?;
        comps.contains(&rest).then(|| rest.to_owned())
    }
    pub fn get(&self, channel: &str) -> Option<f64> {
        let c = self.component(channel)?;
        self.ty
            .numeric()
            .then(|| self.values.get(&c).copied().unwrap_or(self.default))
    }
    pub fn set(&mut self, channel: &str, value: f64) -> Result<(), String> {
        if !self.ty.numeric() {
            return Err(format!("{} holds text, not a number", self.name));
        }
        let c = self.component(channel).ok_or("No such user channel")?;
        let mut v = value;
        if let Some(lo) = self.min {
            v = v.max(lo);
        }
        if let Some(hi) = self.max {
            v = v.min(hi);
        }
        v = match self.ty {
            UserType::Integer | UserType::Choice => v.round(),
            UserType::Boolean => {
                if v >= 0.5 {
                    1.
                } else {
                    0.
                }
            }
            _ => v,
        };
        if v == self.default {
            self.values.remove(&c);
        } else {
            self.values.insert(c, v);
        }
        Ok(())
    }
}

impl Rig {
    /// The user channel holding `channel` on `item`.
    pub fn user_channel(&self, item: u64, channel: &str) -> Option<&UserChannel> {
        self.user.iter().find(|u| u.item == item && u.has(channel))
    }
    pub fn user_channel_mut(&mut self, item: u64, channel: &str) -> Option<&mut UserChannel> {
        self.user
            .iter_mut()
            .find(|u| u.item == item && u.has(channel))
    }
}

impl Rig {
    pub fn is_default(&self) -> bool {
        self.pieces.is_empty()
            && self.old_pivots.is_empty()
            && self.user.is_empty()
            && self.joint_ik.is_empty()
            && !self.ik_disabled
            && self.ik_tasks.is_empty()
            && self.characters.is_empty()
            && self.workspaces.is_empty()
            && self.node_maps.is_empty()
            && self.graph_ports.is_empty()
            && self.graph_groups.is_empty()
    }
    pub fn piece(&self, id: u64) -> Option<&Piece> {
        self.pieces.iter().find(|p| p.id == id)
    }
    pub fn piece_mut(&mut self, id: u64) -> Option<&mut Piece> {
        self.pieces.iter_mut().find(|p| p.id == id)
    }
    /// The pieces on `item`, in evaluation order.
    pub fn on(&self, item: u64) -> impl Iterator<Item = &Piece> {
        self.pieces.iter().filter(move |p| p.item == item)
    }
}

/// One rig piece.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    pub id: u64,
    /// `position`, `rotation`, `scale`, `transform`, `direction`,
    /// `distance`, `path`, `pathPosition`, `pathNormal`, `dynamicParent`,
    /// or a kind this build doesn't know (kept as missing).
    pub kind: String,
    /// The controlled item, or `UNBOUND_MODIFIER_ITEM` for a modifier
    /// created without one.
    pub item: u64,
    /// Items it reads, in order (targets; parents for a dynamic parent,
    /// where index 0 is World and target `i` is parent index `i + 1`;
    /// curves for a path).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<u64>,
    /// Channel values that differ from the kind's defaults.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, f64>,
    /// Item references other than targets (`upItem`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub refs: BTreeMap<String, u64>,
    /// Channel names a piece reads or writes (`driven`, `driver` for a
    /// link) and text settings (`mode`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub names: BTreeMap<String, String>,
    /// A relationship link's curve (RG-52): the driver's value on the
    /// horizontal axis (as seconds), the driven value on the vertical.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<crate::anim_curve::Curve>,
    /// Fields a newer build wrote, saved back untouched.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// The kinds this build evaluates.
pub const KINDS: &[&str] = &[
    "position",
    "rotation",
    "scale",
    "transform",
    "direction",
    "distance",
    "path",
    "pathPosition",
    "pathNormal",
    "dynamicParent",
    "link",
    "mod.expression",
    "mod.blend",
    "mod.math",
    "mod.mathMulti",
    "mod.logic",
    "mod.clamp",
    "mod.switch",
    "mod.measureDistance",
    "mod.random",
    // The Auto Rig's aim stretch (acs3_aim.rs); not in the menus.
    "aimStretch",
    // The Auto Rig's Isolate Orientation (acs3_isolate.rs); not in the menus.
    "orientSpace",
    // The Auto Rig's twist spreading (acs3_twist.rs); not in the menus.
    "twist",
    // The Auto Rig's retarget skeleton drive (acs3_retarget_skeleton.rs); not in the menus.
    "retargetDrive",
    super::acs3_eyelids::CONSTRAINT,
    super::acs3_root_motion::KIND,
    super::acs3_muscle_joint::CONSTRAINT,
    crate::rigging::acs3_car::KIND,
    crate::rigging::acs3_car::BODY_PIVOT,
];

/// Item IDs are nonzero. An unwired modifier can use this value until
/// its output is connected to an item.
pub const UNBOUND_MODIFIER_ITEM: u64 = 0;

/// What a modifier kind's name starts with: the rig stores the shared value
/// node `math` as `mod.math` (NG-253).
pub const MOD: &str = "mod.";

/// A modifier's own output channel (`<piece>:out`): what other modifiers
/// and links read, so nodes chain without an item's channel in between.
pub const OUT: &str = "out";

/// Whether `key` is a modifier's own output.
pub fn is_modifier_output(scene: &crate::Scene, key: &crate::animation::ChannelKey) -> bool {
    key.channel == OUT
        && scene
            .animation
            .rig
            .piece(key.item)
            .is_some_and(|p| modifier(&p.kind).is_some())
}

/// Whether a scene uses what came with chained nodes: a modifier's or
/// link's input wired to a modifier's output, a fixed value in an unwired
/// input, or one of the kinds added with them.
pub(crate) fn has_node_chains(scene: &crate::Scene) -> bool {
    const KINDS: [&str; 4] = [
        "mod.mathMulti",
        "mod.logic",
        "mod.measureDistance",
        "mod.random",
    ];
    scene.animation.rig.pieces.iter().any(|p| {
        KINDS.contains(&p.kind.as_str())
            || (modifier(&p.kind).is_some()
                && (p.values.keys().any(|v| v == "a" || v == "b")
                    || modifier_inputs(p)
                        .iter()
                        .any(|(_, k)| is_modifier_output(scene, k))))
            || (p.kind == "link"
                && p.targets
                    .first()
                    .zip(p.names.get("driver"))
                    .is_some_and(|(&i, c)| {
                        is_modifier_output(scene, &crate::animation::ChannelKey::new(i, c))
                    }))
    })
}

/// The setting that holds input `port`'s fixed value while it's unwired
/// (`A` holds `a`); `None` for an input that has none.
pub fn fixed_input(p: &Piece, port: &str) -> Option<&'static str> {
    let inputs = modifier(&p.kind)?.inputs;
    inputs.iter().find(|i| i.name == port)?.setting
}

/// The shared value node a modifier kind stores (NG-253).
pub fn modifier(kind: &str) -> Option<&'static crate::nodes::value_nodes::ValueNode> {
    crate::nodes::value_nodes::get(kind.strip_prefix(MOD)?)
}

/// Modifier kinds (RG-60..62), in menu order: the shared value nodes
/// (`nodes::value_nodes::SET`), stored as `mod.<id>`.
pub const MODIFIERS: &[&str] = &[
    "mod.expression",
    "mod.blend",
    "mod.math",
    "mod.mathMulti",
    "mod.logic",
    "mod.clamp",
    "mod.switch",
    "mod.measureDistance",
    "mod.random",
];

/// A Math modifier's operation: its `op` name, `add` when it has none
/// (NG-253: the shared value nodes' operations).
pub fn math_op(p: &Piece) -> &'static str {
    crate::nodes::value_nodes::math_op(p.names.get("op").map(String::as_str)).name
}

/// The operation a modifier runs, for the kinds that have a choice of
/// them (Math, Math Multi, Logic).
pub fn operation(p: &Piece) -> Option<&'static crate::nodes::value_nodes::MathOp> {
    let op = p.names.get("op").map(String::as_str);
    crate::nodes::value_nodes::operation(modifier(&p.kind)?.id, op)
}

/// What a Math operation computes, written with its inputs (#1193): the
/// Schematic shows it under the node's name and in its menu.
pub fn math_formula(op: &str) -> &'static str {
    crate::nodes::value_nodes::math_op(Some(op)).formula
}

/// Constraint kinds (RG-26..46), in menu order.
pub const CONSTRAINTS: &[&str] = &[
    "position",
    "rotation",
    "scale",
    "transform",
    "direction",
    "distance",
    "path",
    "pathPosition",
    "pathNormal",
];

/// The kind's display name.
pub fn label(kind: &str) -> String {
    match kind {
        "position" => "Position Constraint".into(),
        "rotation" => "Rotation Constraint".into(),
        "scale" => "Scale Constraint".into(),
        "transform" => "Transform Constraint".into(),
        "direction" => "Direction Constraint".into(),
        "distance" => "Distance Constraint".into(),
        "path" => "Path Constraint".into(),
        "pathPosition" => "Path Position Constraint".into(),
        "pathNormal" => "Path Normal Constraint".into(),
        "dynamicParent" => "Dynamic Parent".into(),
        "link" => "Channel Link".into(),
        k if modifier(k).is_some() => modifier(k).map_or("", |n| n.name).into(),
        "orientSpace" => "Orientation Space".into(),
        "aimStretch" => "Aim Stretch".into(),
        "twist" => "Twist Constraint".into(),
        "retargetDrive" => "Retarget Drive".into(),
        super::acs3_eyelids::CONSTRAINT => "Eyelid Pitch".into(),
        super::acs3_muscle_joint::CONSTRAINT => "Muscle Span".into(),
        crate::rigging::acs3_car::KIND => "Car Path".into(),
        crate::rigging::acs3_car::BODY_PIVOT => "Car Body Pivot".into(),
        other => match crate::ik::label(other) {
            Some(l) => l.into(),
            None => format!("{other} (missing)"),
        },
    }
}

const XYZ: [&str; 3] = ["X", "Y", "Z"];

/// A channel's default; `None` for a name the kind doesn't have. Weights
/// (`weight.<n>`) default to 1 for every target.
pub fn default_value(kind: &str, name: &str) -> Option<f64> {
    if kind == crate::rigging::acs3_isolate::KIND {
        // Influence starts at 0 (the parent's turn), and there's no Affect.
        return (name == "enable")
            .then_some(1.)
            .or_else(|| crate::rigging::acs3_isolate::default_value(name));
    }
    let common = match name {
        "enable" | "influence" => Some(1.),
        "usePivots" => Some(0.),
        _ => None,
    };
    if common.is_some() {
        return common;
    }
    if crate::ik::is_ik(kind) {
        return crate::ik::default_value(kind, name);
    }
    if kind == crate::rigging::acs3_aim::KIND {
        return crate::rigging::acs3_aim::default_value(name);
    }
    if kind == super::acs3_eyelids::CONSTRAINT {
        return super::acs3_eyelids::default_value(name);
    }
    if kind == super::acs3_muscle_joint::CONSTRAINT {
        return super::acs3_muscle_joint::default_value(name);
    }
    if kind == crate::rigging::acs3_twist::KIND {
        return crate::rigging::acs3_twist::default_value(name);
    }
    if kind == crate::rigging::acs3_retarget_skeleton::KIND {
        return crate::rigging::acs3_retarget_skeleton::default_value(name);
    }
    if let Some(axis) = name.strip_prefix("affect.") {
        return XYZ.contains(&axis).then_some(1.);
    }
    if let Some(i) = name.strip_prefix("weight.") {
        return i.parse::<usize>().ok().map(|_| 1.);
    }
    for (group, default) in [
        ("offset.pos.", 0.),
        ("offset.rot.", 0.),
        ("offset.scl.", 1.),
    ] {
        if let Some(axis) = name.strip_prefix(group) {
            return XYZ.contains(&axis).then_some(default);
        }
    }
    let up = |axis: &str| match axis {
        "Y" => Some(1.),
        "X" | "Z" => Some(0.),
        _ => None,
    };
    match (kind, name) {
        ("direction" | "path" | "pathNormal", "axis") => Some(2.),
        ("direction" | "path" | "pathNormal", "negative" | "roll") => Some(0.),
        ("direction" | "path" | "pathNormal", n) if n.starts_with("up.") => {
            n.strip_prefix("up.").and_then(up)
        }
        ("direction", "upAxis") => Some(-1.),
        ("distance", "distance") => Some(1.),
        ("distance", "clamp") => Some(0.),
        ("path" | "pathPosition" | "pathNormal", "percent" | "pathOffset" | "wrap") => Some(0.),
        ("path" | "pathNormal", "localUp") => Some(0.),
        ("dynamicParent", "parent") => Some(0.),
        (k, n) if modifier(k).is_some() => {
            crate::nodes::value_nodes::default_setting(&k[MOD.len()..], n)
        }
        _ => None,
    }
}

/// The channel names a piece shows, in order: its own settings first,
/// then a weight per target (RG-27: weights at the end).
pub fn channel_names(piece: &Piece) -> Vec<String> {
    let mut out: Vec<String> = vec!["enable".into()];
    fn axes(group: &str) -> Vec<String> {
        XYZ.iter().map(|a| format!("{group}{a}")).collect()
    }
    match piece.kind.as_str() {
        "dynamicParent" => {
            out.push("parent".into());
            out.extend(axes("offset.pos."));
            out.extend(axes("offset.rot."));
            out.extend(axes("offset.scl."));
            return out;
        }
        "link" => return out,
        k if modifier(k).is_some() => {
            let settings = modifier(k).map_or(&[][..], |node| node.settings);
            out.extend(settings.iter().map(|s| s.name.to_owned()));
            return out;
        }
        "orientSpace" => {
            out.extend(crate::rigging::acs3_isolate::CHANNELS.map(String::from));
            return out;
        }
        "aimStretch" => {
            out.extend(crate::rigging::acs3_aim::CHANNELS.map(String::from));
            return out;
        }
        super::acs3_eyelids::CONSTRAINT => {
            out.extend(super::acs3_eyelids::CHANNELS.map(|(name, _)| name.into()));
            return out;
        }
        super::acs3_muscle_joint::CONSTRAINT => {
            out.extend(super::acs3_muscle_joint::CHANNELS.map(|(name, _)| name.into()));
            return out;
        }
        "twist" => {
            out.extend(crate::rigging::acs3_twist::CHANNELS.map(String::from));
            return out;
        }
        "retargetDrive" => {
            out.extend(crate::rigging::acs3_retarget_skeleton::CHANNELS.map(String::from));
            return out;
        }
        k if crate::ik::is_ik(k) => {
            out.extend(crate::ik::channel_names(k));
            return out;
        }
        k if !KINDS.contains(&k) => return Vec::new(),
        _ => {}
    }
    out.push("influence".into());
    out.extend(axes("affect."));
    out.push("usePivots".into());
    match piece.kind.as_str() {
        "position" | "distance" | "pathPosition" => out.extend(axes("offset.pos.")),
        "rotation" | "direction" | "pathNormal" => out.extend(axes("offset.rot.")),
        "scale" => out.extend(axes("offset.scl.")),
        "transform" | "path" => {
            out.extend(axes("offset.pos."));
            out.extend(axes("offset.rot."));
            out.extend(axes("offset.scl."));
        }
        _ => {}
    }
    match piece.kind.as_str() {
        "direction" => {
            out.extend(["axis", "negative", "roll"].map(String::from));
            out.extend(axes("up."));
            out.push("upAxis".into());
        }
        "distance" => out.extend(["distance", "clamp"].map(String::from)),
        "path" | "pathNormal" | "pathPosition" => {
            out.extend(["percent", "pathOffset", "wrap"].map(String::from));
            if piece.kind != "pathPosition" {
                out.extend(["axis", "negative", "roll"].map(String::from));
                out.extend(axes("up."));
                out.push("localUp".into());
            }
        }
        _ => {}
    }
    out.extend((0..piece.targets.len()).map(|i| format!("weight.{i}")));
    out
}

impl Piece {
    pub fn new(id: u64, kind: &str, item: u64, targets: Vec<u64>) -> Piece {
        Piece {
            id,
            kind: kind.into(),
            item,
            targets,
            values: BTreeMap::new(),
            refs: BTreeMap::new(),
            names: BTreeMap::new(),
            curve: None,
            extra: serde_json::Map::new(),
        }
    }
    /// A kind this build doesn't know (§8 Files).
    pub fn is_missing(&self) -> bool {
        !KINDS.contains(&self.kind.as_str()) && !crate::ik::is_ik(&self.kind)
    }
    /// A channel's value (its default when not set); `None` for a name
    /// the piece doesn't have.
    pub fn get(&self, name: &str) -> Option<f64> {
        if let Some(v) = self.values.get(name) {
            return Some(*v);
        }
        if let Some(i) = name.strip_prefix("weight.") {
            return i
                .parse::<usize>()
                .ok()
                .filter(|i| *i < self.targets.len())
                .map(|_| 1.);
        }
        default_value(&self.kind, name)
    }
    /// The value or 0 (for names known to exist).
    pub fn num(&self, name: &str) -> f64 {
        self.get(name).unwrap_or(0.)
    }
    pub fn flag(&self, name: &str) -> bool {
        self.num(name) >= 0.5
    }
    pub fn vec3(&self, group: &str) -> DVec3 {
        DVec3::new(
            self.num(&format!("{group}X")),
            self.num(&format!("{group}Y")),
            self.num(&format!("{group}Z")),
        )
    }
    /// Sets a channel, refusing names the piece doesn't have and values
    /// out of range. A value equal to the default is dropped from
    /// `values`, so files only carry what changed.
    pub fn set(&mut self, name: &str, value: f64) -> Result<(), String> {
        if !value.is_finite() {
            return Err("Not a number".into());
        }
        if !channel_names(self).iter().any(|n| n == name) {
            return Err(format!("{} has no channel {name}", label(&self.kind)));
        }
        let ik = crate::ik::is_ik(&self.kind);
        let value = match name {
            n if ik && n != "enable" => crate::ik::clamp(n, value),
            "enable" | "usePivots" | "negative" | "wrap" | "localUp" => {
                if value >= 0.5 {
                    1.
                } else {
                    0.
                }
            }
            n if n.starts_with("affect.") => {
                if value >= 0.5 {
                    1.
                } else {
                    0.
                }
            }
            "influence" => value.clamp(0., 1.),
            "axis" => (value.round()).clamp(0., 2.),
            "clamp" => (value.round()).clamp(0., 2.),
            "upAxis" => (value.round()).clamp(-1., 2.),
            "parent" => (value.round()).clamp(0., self.targets.len() as f64),
            n if n.starts_with("weight.") => value.max(0.),
            "distance" => value.max(0.),
            _ => value,
        };
        if default_value(&self.kind, name) == Some(value)
            || (name.starts_with("weight.") && value == 1.)
        {
            self.values.remove(name);
        } else {
            self.values.insert(name.into(), value);
        }
        Ok(())
    }
    /// The piece's offset as a matrix (position, rotation XYZ radians,
    /// scale).
    pub fn offset_matrix(&self) -> DMat4 {
        let r = self.vec3("offset.rot.");
        DMat4::from_scale_rotation_translation(
            self.vec3("offset.scl."),
            DQuat::from_euler(glam::EulerRot::XYZ, r.x, r.y, r.z),
            self.vec3("offset.pos."),
        )
    }
    /// Sets the offset channels from a matrix (compensation).
    pub fn set_offset_matrix(&mut self, m: DMat4) {
        let (s, q, t) = m.to_scale_rotation_translation();
        let (rx, ry, rz) = q.to_euler(glam::EulerRot::XYZ);
        for (i, a) in XYZ.iter().enumerate() {
            let _ = self.set(&format!("offset.pos.{a}"), clean(t[i]));
            let _ = self.set(&format!("offset.rot.{a}"), clean([rx, ry, rz][i]));
            let _ = self.set(&format!("offset.scl.{a}"), clean(s[i]));
        }
    }
}

/// Rounds away float noise from a decomposition (1e-12).
pub fn clean(v: f64) -> f64 {
    let r = (v * 1e9).round() / 1e9;
    if (r - v).abs() < 1e-12 { r } else { v }
}

/// Channel reads and writes for piece and pivot channels (animation.rs
/// routes `ChannelKey`s here first). `None`: not a rig channel.
pub fn read(scene: &crate::Scene, item: u64, name: &str) -> Option<Option<f64>> {
    // Mesh Stack op values (`op<id>.<name>`, meshop_channels.rs).
    if let Some(v) = crate::meshops::meshop_channels::read(scene, item, name) {
        return Some(v);
    }
    if name == OUT
        && let Some(v) = scene.animation.rig.outputs.get(&item)
    {
        return Some(Some(*v));
    }
    if let Some(piece) = scene.animation.rig.piece(item) {
        // Nothing evaluated it here (the document): 0, as when it's off.
        if name == OUT && modifier(&piece.kind).is_some() {
            return Some(Some(0.));
        }
        return Some(piece.get(name));
    }
    if let Some(u) = scene.animation.rig.user_channel(item, name) {
        return Some(u.get(name));
    }
    if name.starts_with("world.") || name.starts_with("local.") {
        return Some(matrix_channel(scene, item, name));
    }
    let (row, axis) = pivot_part(name)?;
    scene.item(item)?;
    let p = scene.pivot_of(item).unwrap_or_default();
    Some(p.value(row).map(|v| v[axis]))
}

/// See [`read`]; `None` when not a rig channel.
pub fn write(
    scene: &mut crate::Scene,
    item: u64,
    name: &str,
    value: f64,
) -> Option<Result<(), String>> {
    if let Some(r) = crate::meshops::meshop_channels::write(scene, item, name, value) {
        return Some(r);
    }
    if let Some(piece) = scene.animation.rig.piece_mut(item) {
        return Some(piece.set(name, value));
    }
    if let Some(u) = scene.animation.rig.user_channel_mut(item, name) {
        return Some(u.set(name, value));
    }
    if name.starts_with("world.") || name.starts_with("local.") {
        return Some(Err(format!("{name} is read-only (an output, RG-63)")));
    }
    let (row, axis) = pivot_part(name)?;
    scene.item(item)?;
    let mut p = scene.pivot_of(item).unwrap_or_default();
    p.value_mut(row)?[axis] = value;
    Some(scene.set_pivot_of(item, p))
}

/// The Mesh Stack op channels of item `id` (meshop_channels.rs), so they
/// list, key and link like the item's own.
pub fn op_channel_names(scene: &crate::Scene, id: u64) -> Vec<String> {
    crate::meshops::meshop_channels::names(scene, id)
}

/// `pivot.pos.X` → (Position row, 0).
pub fn pivot_part(name: &str) -> Option<(PivotRow, usize)> {
    let (group, axis) = name.rsplit_once('.')?;
    let row = [
        PivotRow::Position,
        PivotRow::Rotation,
        PivotRow::PositionCompensation,
        PivotRow::RotationCompensation,
    ]
    .into_iter()
    .find(|row| row.channel_group() == Some(group))?;
    Some((row, XYZ.iter().position(|a| *a == axis)?))
}

/// The pivot channels every item has (RG-14), and what keeps the item still
/// when its pivot moves (ITS-23).
pub const PIVOT_CHANNELS: [&str; 12] = [
    "pivot.pos.X",
    "pivot.pos.Y",
    "pivot.pos.Z",
    "pivot.rot.X",
    "pivot.rot.Y",
    "pivot.rot.Z",
    "pivot.posComp.X",
    "pivot.posComp.Y",
    "pivot.posComp.Z",
    "pivot.rotComp.X",
    "pivot.rotComp.Y",
    "pivot.rotComp.Z",
];

/// Whether channel `name` is a Mesh Stack step's own on/off switch
/// (step_switch.rs).
pub(crate) fn is_step_switch(scene: &crate::Scene, item: u64, name: &str) -> bool {
    crate::meshops::step_switch::is_switch(scene, item, name)
}

/// Whether `name` on the item is driven by one of its enabled pieces
/// (RG-04), and by which. A modifier that's off still drives: it gives 0.
pub fn driven_by<'a>(scene: &'a crate::Scene, item: u64, name: &str) -> Option<&'a Piece> {
    // A channel link or modifier output on exactly this channel (RG-51).
    if let Some(p) = scene
        .animation
        .rig
        .on(item)
        .filter(|p| p.flag("enable") || modifier(&p.kind).is_some())
        .find(|p| p.names.get("driven").is_some_and(|d| d == name))
    {
        return Some(p);
    }
    let (group, axis) = crate::animation::transform_part(name)?;
    scene.animation.rig.on(item).find(|p| {
        !p.is_missing()
            && p.flag("enable")
            && match p.kind.as_str() {
                "dynamicParent" | "transform" | "path" => true,
                "position" | "distance" | "pathPosition" => group == "pos",
                "rotation" | "direction" | "pathNormal" => group == "rot",
                "scale" => group == "scl",
                _ => false,
            }
            && (p.kind == "dynamicParent" || p.flag(&format!("affect.{}", XYZ[axis])))
    })
}

/// Whether `item` feeds a piece (the driver light, RG-04).
pub fn drives(scene: &crate::Scene, item: u64) -> bool {
    scene
        .animation
        .rig
        .pieces
        .iter()
        .any(|p| p.targets.contains(&item) || p.refs.values().any(|r| *r == item))
}

/// Whether `item`'s channel `name` feeds a link (the driver light, RG-04).
pub fn drives_channel(scene: &crate::Scene, item: u64, name: &str) -> bool {
    scene.animation.rig.pieces.iter().any(|p| {
        p.kind == "link"
            && p.targets.first() == Some(&item)
            && p.names.get("driver").is_some_and(|d| d == name)
    })
}

fn old_pivot_list<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<BTreeMap<u64, Pivot>, D::Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Entry {
        item: u64,
        #[serde(default)]
        position: DVec3,
        #[serde(default)]
        rotation: DVec3,
    }
    let pivot = |e: &Entry| Pivot {
        position: e.position,
        rotation: e.rotation,
        order: crate::RotationOrder::Zyx,
        ..Default::default()
    };
    Ok(Vec::<Entry>::deserialize(d)?
        .iter()
        .map(|e| (e.item, pivot(e)))
        .collect())
}

/// A modifier's wired inputs, by input name (`A`, `B`, `Blend`, an
/// expression's variable), in name order: `names` entries `in.<name>` =
/// `item:channel`.
pub fn modifier_inputs(p: &Piece) -> Vec<(String, crate::animation::ChannelKey)> {
    p.names
        .iter()
        .filter_map(|(k, v)| {
            let name = k.strip_prefix("in.")?;
            Some((
                name.to_owned(),
                crate::animation::ChannelKey::parse(v).ok()?,
            ))
        })
        .collect()
}

/// The setting a modifier's input reads while nothing is wired to it
/// (Clamp's `Min` reads `min`); `None` for an input that then reads 0.
pub fn input_setting(p: &Piece, input: &str) -> Option<&'static str> {
    let node = modifier(&p.kind)?;
    node.inputs.iter().find(|i| i.name == input)?.setting
}

/// A modifier's output (RG-60..62) from its inputs' values (`value(name)`,
/// `None` when unwired). Unwired inputs read their fixed value (the
/// setting of that name), or 0, as a syntax error does (RG-60: the output
/// holds 0).
pub fn modifier_value(
    p: &Piece,
    value: &dyn Fn(&str) -> Option<f64>,
    scene: &crate::Scene,
) -> Option<f64> {
    let node = modifier(&p.kind)?;
    let wired: Vec<String> = modifier_inputs(p).into_iter().map(|(n, _)| n).collect();
    crate::nodes::value_nodes::evaluate(
        node.id,
        &crate::nodes::value_nodes::Eval {
            input: value,
            setting: &|n| p.num(n),
            op: p.names.get("op").map(String::as_str),
            wired: &wired,
            expression: &|| expression_value(p, value, scene),
        },
    )
}

/// Names an expression reads without an input wire (RG-60).
pub const EXPRESSION_BUILT_INS: &[&str] = &["time", "frame"];

/// The inputs an Expression modifier's formula reads (#1194): its
/// variables other than the built-ins, sorted; none while it doesn't parse.
pub fn expression_inputs(p: &Piece) -> Vec<String> {
    p.names
        .get("expr")
        .and_then(|source| crate::rig_expression::Expr::parse(source).ok())
        .map(|expr| {
            expr.variables()
                .into_iter()
                .filter(|v| !EXPRESSION_BUILT_INS.contains(&v.as_str()))
                .collect()
        })
        .unwrap_or_default()
}

/// Whether a formula in the scene uses a function or operator added after
/// the first set.
pub(crate) fn has_added_functions(scene: &crate::Scene) -> bool {
    scene.animation.rig.pieces.iter().any(|p| {
        p.names
            .get("expr")
            .and_then(|source| crate::rig_expression::Expr::parse(source).ok())
            .is_some_and(|expr| expr.uses_added_functions())
    })
}

/// RG-60: the expression with its inputs, `time` (seconds) and `frame`
/// built in; a syntax error gives 0.
fn expression_value(p: &Piece, value: &dyn Fn(&str) -> Option<f64>, scene: &crate::Scene) -> f64 {
    let Some(source) = p.names.get("expr") else {
        return 0.;
    };
    let Ok(expr) = crate::rig_expression::Expr::parse(source) else {
        return 0.;
    };
    let t = scene.time.current;
    let frame = crate::animation::frames(scene.time.rate, t);
    expr.eval(&|n| match n {
        "time" => Some(t.seconds()),
        "frame" => Some(frame),
        other => value(other),
    })
}

/// RG-63: every item's world and local transform as read-only channels
/// (`world.pos.X`, `local.rot.Y`...), so a link or modifier can follow an
/// item without a script. Worlds are the document's (before the rig), so
/// reading them never makes a loop.
pub fn matrix_channel(scene: &crate::Scene, item: u64, name: &str) -> Option<f64> {
    let (space, rest) = name.split_once('.')?;
    let (group, axis) = rest.split_once('.')?;
    let axis = XYZ.iter().position(|a| *a == axis)?;
    let item_ref = scene.item(item)?;
    let m = match space {
        "world" => scene.world_matrix(item).ok()?,
        "local" => scene.local_matrix(item_ref),
        _ => return None,
    };
    let (s, q, t) = m.to_scale_rotation_translation();
    Some(match group {
        "pos" => t[axis],
        "rot" => {
            let (x, y, z) = q.to_euler(glam::EulerRot::XYZ);
            [x, y, z][axis]
        }
        "scl" => s[axis],
        _ => return None,
    })
}

/// The matrix output channels every item has (RG-63).
pub fn matrix_channel_names() -> Vec<String> {
    let mut out = Vec::new();
    for space in ["world", "local"] {
        for group in ["pos", "rot", "scl"] {
            for a in XYZ {
                out.push(format!("{space}.{group}.{a}"));
            }
        }
    }
    out
}
