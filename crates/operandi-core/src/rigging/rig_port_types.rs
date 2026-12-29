//! Types for the rig Schematic's ports (docs/design/node-graph, NG-21,
//! NG-27; Q1, Q1b; issue #1393, plan item 2.1).
//!
//! Every port has one type from the shared node graph model
//! (`nodes::graph_model::PortType`); there are no untyped rig ports. An
//! item's transform groups `pos`, `rot`, `scl` are `vector3` (rotation is
//! Euler angles in the item's rotation order, Q1) and their channels
//! (`pos.X`) `number`s; its `world` is a `matrix`, which splits only into
//! translation, rotation and scale (Q1b, NG-27); toggles are `boolean`, choices
//! `integer`, strings `text`, everything else a `number`. Rig pieces read
//! and write numbers, except constraints, which read their targets' world
//! and write their item's world (`matrix`).
//!
//! Plain lookups on the scene: nothing here changes the rig.

use crate::Scene;
use crate::anim::channels::{self, ChannelType, Target};
use crate::eval_state::drivers::ValueKind;
use crate::nodes::graph_model::{Direction, PortType};
use crate::rig::{Piece, UserType};

use super::rig_schematic::WORLD;

/// The item transform groups shown as one `vector3` port, and their
/// channel prefixes (`pos.X`…). Rotation is Euler angles in the item's
/// rotation order (Q1).
pub const TRANSFORM_GROUPS: [&str; 3] = ["pos", "rot", "scl"];

/// The type of a port on an item node: the channel it stands for.
pub fn item_channel_type(scene: &Scene, item: u64, channel: &str) -> PortType {
    if channel.eq_ignore_ascii_case(WORLD) {
        return PortType::Matrix;
    }
    if TRANSFORM_GROUPS
        .iter()
        .any(|g| g.eq_ignore_ascii_case(channel))
    {
        return PortType::Vector3;
    }
    if let Some(user) = scene.animation.rig.user_channel(item, channel) {
        return user_type(user.ty);
    }
    match channels::find(scene, Target::Item(item), channel).map(|c| c.ty) {
        Some(ty) => channel_type(ty),
        // Transform components, pivots, the read-only world.* parts and
        // piece channels: one floating-point value each.
        None => PortType::Number,
    }
}

/// The type of a rig piece's port. Constraints and dynamic parents read
/// their targets' (and refs') world and write their item's world; links
/// and modifiers read and write numbers.
pub fn piece_port_type(piece: &Piece, port: &str, direction: Direction) -> PortType {
    let reads_world = !crate::rig_eval::channel_piece(piece);
    match direction {
        Direction::Output if reads_world => PortType::Matrix,
        Direction::Input if reads_world && port != "out" => PortType::Matrix,
        _ => PortType::Number,
    }
}

/// The port type of a kit driver's declared port kind. An item reference
/// is carried as the item's id (*provisional*: the type list has no item
/// type yet).
pub fn value_kind_type(kind: ValueKind) -> PortType {
    match kind {
        ValueKind::Bool => PortType::Boolean,
        ValueKind::Integer | ValueKind::Item => PortType::Integer,
        ValueKind::Number => PortType::Number,
        ValueKind::Text => PortType::Text,
    }
}

fn user_type(ty: UserType) -> PortType {
    match ty {
        UserType::Boolean => PortType::Boolean,
        UserType::Integer | UserType::Choice => PortType::Integer,
        UserType::String => PortType::Text,
        UserType::Float
        | UserType::Distance
        | UserType::Angle
        | UserType::Percentage
        | UserType::Time
        | UserType::Divider => PortType::Number,
    }
}

fn channel_type(ty: ChannelType) -> PortType {
    match ty {
        ChannelType::Bool => PortType::Boolean,
        ChannelType::Int | ChannelType::Enum(_) => PortType::Integer,
        ChannelType::Text => PortType::Text,
        ChannelType::Colour => PortType::Color3,
        // Carried as the item's id (provisional, as for kit drivers).
        ChannelType::ItemRef => PortType::Integer,
        ChannelType::Float | ChannelType::Distance | ChannelType::Percent | ChannelType::Angle => {
            PortType::Number
        }
    }
}
