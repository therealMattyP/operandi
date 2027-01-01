//! Owned input and drawing data shared by tool and widget fixtures.
use crate::identity::{Element, HandleId, ItemId};
use crate::value::Value;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Modifiers {
    pub shift: bool,
    pub control: bool,
    pub alt: bool,
    pub command: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Button {
    Primary,
    Secondary,
    Middle,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WheelUnit {
    Point,
    Line,
    Page,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Input {
    Evaluate {
        arguments: serde_json::Value,
    },
    Events {
        batch: crate::event::EventBatch,
    },
    PickedPress {
        point: [f64; 2],
        button: Button,
        pick: Pick,
    },
    Press {
        point: [f64; 2],
        button: Button,
    },
    Motion {
        point: [f64; 2],
    },
    Release {
        point: [f64; 2],
        button: Button,
    },
    Wheel {
        point: [f64; 2],
        delta: [f64; 2],
        unit: WheelUnit,
    },
    Key {
        key: String,
        pressed: bool,
    },
    Text {
        text: String,
    },
    Property {
        key: String,
        value: Value,
    },
    FocusLost,
    CaptureLost,
    Cancel,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Space {
    WorldMetres,
    LogicalPoints,
    /// The drawing item's own space, in metres. The host places it with the
    /// item's world matrix each paint, so moving the item never calls the kit.
    ItemMetres,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Depth {
    Tested,
    Overlay,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Primitive {
    Line {
        start: [f64; 3],
        end: [f64; 3],
    },
    Ring {
        center: [f64; 3],
        normal: [f64; 3],
        radius: f64,
    },
    Point {
        position: [f64; 3],
    },
    Label {
        position: [f64; 3],
        text: String,
    },
    /// Connected points as one primitive: a curve, a ring of any shape or a
    /// cutter outline. `closed` joins the last point to the first.
    Polyline {
        points: Vec<[f64; 3]>,
        #[serde(default)]
        closed: bool,
        #[serde(default)]
        dashed: bool,
    },
    /// A shaded preview surface, for kit item drawings only: triangles
    /// over `points` (corner numbers, counter-clockwise from the front),
    /// with one sRGB colour (0-1) per point or none. It is drawn
    /// depth-tested like a mesh but is no mesh: it can't be edited and
    /// isn't rendered or exported.
    Mesh {
        points: Vec<[f64; 3]>,
        triangles: Vec<[u32; 3]>,
        #[serde(default)]
        colors: Vec<[f32; 3]>,
    },
    /// A ray marched surface, for kit item drawings only: WGSL that says
    /// how far a point is from the surface, which the view sphere traces
    /// inside `bounds` (the item's own space). The kit's code defines
    /// `kit_map(p) -> vec4<f32>` (distance, then linear red, green, blue)
    /// and `kit_dist(p) -> f32`, reading its numbers as
    /// `kit_params: array<vec4<f32>>`. Operandi owns the camera, the
    /// marching, the shading and the depth.
    Sdf {
        /// The kit's name for this shader text. A drawing may leave
        /// `shader` out to reuse the text it gave under this id before
        /// (the draw arguments list the ids Operandi holds), so a drag
        /// sends numbers only.
        shader_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shader: Option<String>,
        /// The numbers (a multiple of 4), inline.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        params: Vec<f32>,
        /// The numbers in the reply's bulk data instead: the first byte
        /// and how many little-endian `f32`s. The host reads them into
        /// `params` before it checks the list.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        params_packet: Option<[u64; 2]>,
        /// The box that is marched, `[min, max]`.
        bounds: [[f64; 3]; 2],
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeRole {
    Guide,
    Handle,
    Active,
    Text,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrawPrimitive {
    pub space: Space,
    pub depth: Depth,
    pub role: ThemeRole,
    pub handle: Option<HandleId>,
    pub primitive: Primitive,
    /// The kit's own sRGB colour (0-1), for kit item drawings only
    /// (UIC-331): without one the role's theme colour is used, and a
    /// selected item draws in the selection colour either way. For a
    /// preview mesh it is the colour of points without one of their own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[f32; 3]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Pick {
    Miss,
    Pending,
    Hit {
        position: [f64; 3],
        normal: [f64; 3],
        distance: f64,
        item: ItemId,
        element: Option<Element>,
        source: Option<Element>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum FormControl {
    Label {
        text: String,
    },
    Button {
        id: HandleId,
        label: String,
    },
    Field {
        id: HandleId,
        label: String,
        value: Value,
    },
    HitRegion {
        id: HandleId,
        label: String,
        bounds: [f64; 4],
    },
}
