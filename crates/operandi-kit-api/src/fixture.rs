//! Versioned, owned recordings for testing without a live worker or viewport.
use crate::identity::{HandleId, RequestStamp, SnapshotBasis, ToolSession, ViewInstance, WidgetId};
use crate::interaction::{DrawPrimitive, FormControl, Input, Modifiers, Pick};
use crate::value::{ChannelAddress, Value};
use serde::{Deserialize, Deserializer, Serialize};

pub const SCHEMA: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recording {
    #[serde(deserialize_with = "schema_v1")]
    pub schema: u32,
    pub exchanges: Vec<Exchange>,
}

fn schema_v1<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    let schema = u32::deserialize(deserializer)?;
    if schema != SCHEMA {
        return Err(serde::de::Error::custom(format!(
            "unsupported fixture schema {schema}"
        )));
    }
    Ok(schema)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exchange {
    pub request: Request,
    pub reply: Response,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub stamp: RequestStamp,
    pub basis: SnapshotBasis,
    pub target: Target,
    pub modifiers: Modifiers,
    pub input: Input,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Target {
    Echo,
    Observe,
    Evaluate {
        callback: String,
        #[serde(rename = "evaluation")]
        kind: EvaluationKind,
    },
    Tool {
        session: ToolSession,
        view: ViewInstance,
        handle: Option<HandleId>,
    },
    Widget {
        view: ViewInstance,
        widget: WidgetId,
    },
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvaluationKind {
    MeshPositions,
    ChannelDriver,
    /// A kit item's viewport drawing. The reply is [`Reply::Drawn`].
    ItemDraw,
    /// A Mesh Stack step that returns a whole mesh. The packets both ways
    /// are [`crate::mesh_packet`]s.
    Mesh,
    /// A press, drag or key for an event tool. Everything is in the packets,
    /// both ways ([`crate::tool_event::pack`]).
    ToolEvent,
    /// What a kit's falloff weighs. The packet there is a
    /// [`crate::mesh_packet`], the one back a little-endian `f64` for every
    /// point.
    Falloff,
    /// A Mesh Stack selection step. A whole mesh goes out, with what is
    /// selected so far, and its selection comes back.
    Selection,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Response {
    pub stamp: RequestStamp,
    pub body: Reply,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Reply {
    Observed,
    Evaluated {
        basis: SnapshotBasis,
        values: Vec<Value>,
    },
    /// The reply to an [`EvaluationKind::ItemDraw`] request: the item's
    /// whole drawing. The host validates it before drawing any of it.
    Drawn {
        basis: SnapshotBasis,
        draw: Vec<DrawPrimitive>,
    },
    Echo {
        value: Request,
    },
    Tool {
        pick: Pick,
        draw: Vec<DrawPrimitive>,
        edit: Option<ChannelEdit>,
    },
    Widget {
        form: Vec<FormControl>,
        draw: Vec<DrawPrimitive>,
        edit: Option<ChannelEdit>,
    },
}

/// One typed edit in the fixture vocabulary. The editor owns validation and publication.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChannelEdit {
    pub basis: SnapshotBasis,
    pub channel: ChannelAddress,
    pub value: Value,
}
