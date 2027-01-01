//! `[[tool]]`: a full tool from a kit, as its manifest describes it (kit
//! platform design 4.2, tier 1).
//!
//! The kit says what the tool takes, which shared layers it uses, its
//! values, its drags and its handles, and names one function,
//! `evaluate(mesh, values, context)`. Operandi does the rest: picking the
//! tool, the drags, Tool Properties, undo, Apply, Drop and Cancel
//! (`kit_tools.rs`, `editor/preview_kit.rs`).
//!
//! With `events` in place of `evaluate` the function hears the presses,
//! drags and keys itself (tier 2, `kit_tool_events.rs`).
use super::kit_fields::default_value;
use super::kit_manifest::{MeshOpDecl, MeshOpField, check_fields, check_inside, id_shaped};
use super::kit_meshop_bulk::{WorkerMeshOp, is_callback_name};
use crate::Result;
use crate::haul::{Axis, Button, Pair, Row};
use crate::tool_card::{Modes, Takes};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::BTreeSet;

/// The kinds a `[[tool.field]]` may be: a step's, without the links to
/// other items, which a tool's function doesn't get.
pub(super) const TOOL_FIELD_KINDS: [&str; 8] = [
    "distance", "angle", "percent", "number", "count", "choice", "check", "text",
];

/// The keys an event tool may ask for. None of them is a letter or a
/// number, so a kit can't take a shortcut away while its tool is on.
pub const EVENT_KEYS: [&str; 7] = [
    "enter",
    "backspace",
    "delete",
    "up",
    "down",
    "left",
    "right",
];

/// The most characters a label has; it stands on a button.
const MAX_LABEL: usize = 64;

/// One `[[tool]]` table.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolDecl {
    /// Lower-case letters, digits and `_`. The tool's command name is
    /// `kit.<kit id>.<id>`.
    pub id: String,
    pub label: String,
    /// A sentence of help, shown as the button's tooltip.
    #[serde(default)]
    pub hint: Option<String>,
    /// A square picture in the kit's folder for the buttons that start it.
    #[serde(default)]
    pub icon: Option<String>,
    /// The selection modes it starts in; every component mode when left out.
    #[serde(default)]
    pub modes: Vec<ToolMode>,
    /// What it acts on, so that it also starts from the other component
    /// modes (`selection_inference.rs`).
    #[serde(default)]
    pub takes: Option<ToolTakes>,
    #[serde(default)]
    pub start: ToolStart,
    /// The shared layers it uses; it refuses or ignores the others.
    #[serde(default)]
    pub layers: Vec<ToolLayer>,
    /// The kit's function that makes the mesh; empty for an event tool.
    #[serde(default)]
    pub evaluate: String,
    /// The kit's function that hears events, in place of `evaluate`.
    #[serde(default)]
    pub events: Option<String>,
    /// An event tool also hears the pointer move with no button down.
    #[serde(default)]
    pub hover: bool,
    /// The keys an event tool hears ([`EVENT_KEYS`]).
    #[serde(default)]
    pub keys: Vec<String>,
    /// An event tool gets the active mesh and may change it.
    #[serde(default)]
    pub mesh: bool,
    /// The result depends on the scene time.
    #[serde(default)]
    pub time: bool,
    /// Offer the same function as a Mesh Stack step.
    #[serde(default)]
    pub meshop: bool,
    /// The step's Add Operator folder.
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default, rename = "field")]
    pub fields: Vec<ToolField>,
    #[serde(default, rename = "handle")]
    pub handles: Vec<ToolHandle>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolMode {
    Vertex,
    Edge,
    Polygon,
    Item,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolTakes {
    Points,
    Edges,
    Polygons,
}

/// UIC-77: a tool that only uses the selection starts live; one that needs
/// a spot in the view waits for a click.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolStart {
    #[default]
    Live,
    Click,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolLayer {
    ActionCenter,
    Falloff,
    Symmetry,
    Snapping,
}

/// One value: a `[[meshop.field]]` with the drag that sets it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(from = "RawField")]
pub struct ToolField {
    pub field: MeshOpField,
    /// `left-x`: the mouse button and the direction (UIC-76).
    pub haul: Option<Haul>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Haul {
    pub button: Button,
    pub axis: Axis,
}

/// The table as written. Serde can't refuse unknown keys through a
/// flattened field, so the shared keys are listed again.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawField {
    key: String,
    #[serde(default)]
    label: Option<String>,
    kind: String,
    #[serde(default)]
    default: Option<toml::Value>,
    #[serde(default)]
    min: Option<u32>,
    #[serde(default)]
    max: Option<u32>,
    #[serde(default)]
    choices: Vec<String>,
    #[serde(default)]
    hint: Option<String>,
    #[serde(default)]
    haul: Option<Haul>,
}

impl From<RawField> for ToolField {
    fn from(raw: RawField) -> Self {
        Self {
            field: MeshOpField {
                label: raw.label.unwrap_or_else(|| words(&raw.key)),
                key: raw.key,
                kind: raw.kind,
                default: raw.default,
                min: raw.min,
                max: raw.max,
                choices: raw.choices,
                hint: raw.hint,
                port: None,
                after: None,
            },
            haul: raw.haul,
        }
    }
}

/// `corner_radius` as "Corner Radius".
pub(super) fn words(key: &str) -> String {
    key.split('_')
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut letters = word.chars();
            letters.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(letters).collect()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

impl<'de> Deserialize<'de> for Haul {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        let parts = text.split_once('-').and_then(|(button, axis)| {
            Some(Haul {
                button: match button {
                    "left" => Button::Left,
                    "middle" => Button::Middle,
                    "right" => Button::Right,
                    _ => return None,
                },
                axis: match axis {
                    "x" => Axis::Sideways,
                    "y" => Axis::Up,
                    _ => return None,
                },
            })
        });
        parts.ok_or_else(|| {
            serde::de::Error::custom(format!(
                "haul \"{text}\" must be left, middle or right, then -x or -y (left-x)"
            ))
        })
    }
}

/// A handle in the 3D view that sets one or more values.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolHandle {
    pub kind: HandleShape,
    /// The value it sets; `fields` for one that sets several.
    #[serde(default)]
    pub field: Option<String>,
    #[serde(default)]
    pub fields: Vec<String>,
    #[serde(default)]
    pub anchor: ToolAnchor,
    #[serde(default)]
    pub axis: ToolAxis,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandleShape {
    /// Three distances from the anchor, along its axes.
    Point,
    /// A distance along the axis.
    Arrow,
    /// An angle about the axis.
    Ring,
    /// Two distances across the axis.
    Plane,
    /// A distance along the axis, drawn as a measured line.
    Distance,
}

impl HandleShape {
    /// How many values it sets.
    pub const fn values(self) -> usize {
        match self {
            Self::Point => 3,
            Self::Plane => 2,
            Self::Arrow | Self::Ring | Self::Distance => 1,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Point => "point",
            Self::Arrow => "arrow",
            Self::Ring => "ring",
            Self::Plane => "plane",
            Self::Distance => "distance",
        }
    }

    /// The kinds of value it can set.
    const fn kinds(self) -> &'static [&'static str] {
        match self {
            Self::Ring => &["angle"],
            _ => &["distance"],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolAnchor {
    /// The action centre and its axes.
    #[default]
    ActionCenter,
    /// The middle of what the tool works on, whatever the action centre is.
    Selection,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolAxis {
    X,
    Y,
    Z,
    /// Out of the selection.
    #[default]
    Normal,
}

impl ToolHandle {
    /// The values it sets, in order.
    pub fn sets(&self) -> impl Iterator<Item = &str> {
        self.field.iter().chain(&self.fields).map(String::as_str)
    }
}

impl ToolDecl {
    /// The layers list has `layer`.
    pub fn uses(&self, layer: ToolLayer) -> bool {
        self.layers.contains(&layer)
    }

    pub fn field(&self, key: &str) -> Option<&MeshOpField> {
        self.fields
            .iter()
            .map(|f| &f.field)
            .find(|field| field.key == key)
    }

    /// The modes for its card. `takes` adds the ones selection inference
    /// converts from.
    pub(super) fn card_modes(&self) -> Modes {
        let named = self.modes.iter().map(|mode| match mode {
            ToolMode::Vertex => Modes::VERTEX,
            ToolMode::Edge => Modes::EDGE,
            ToolMode::Polygon => Modes::POLYGON,
            ToolMode::Item => Modes::ITEM,
        });
        named.reduce(Modes::or).unwrap_or(match self.takes {
            Some(ToolTakes::Points) => Modes::VERTEX,
            Some(ToolTakes::Edges) => Modes::EDGE,
            Some(ToolTakes::Polygons) => Modes::POLYGON,
            // It needs no selection.
            None if self.events.is_some() => Modes::ALL,
            None => Modes::COMPONENTS,
        })
    }

    pub(super) fn card_takes(&self) -> Takes {
        match self.takes {
            Some(ToolTakes::Points) => Takes::Points,
            Some(ToolTakes::Edges) => Takes::Edges,
            Some(ToolTakes::Polygons) => Takes::Polygons,
            None => Takes::Native,
        }
    }

    /// The values a drag or a handle sets. Like a built-in tool's amounts
    /// they start at the manifest's default on every pick (TLM3-02..05);
    /// the other values stay as last used.
    pub fn amounts(&self) -> BTreeSet<&str> {
        let hauled = self
            .fields
            .iter()
            .filter(|f| f.haul.is_some())
            .map(|f| f.field.key.as_str());
        hauled
            .chain(self.handles.iter().flat_map(ToolHandle::sets))
            .collect()
    }

    /// Every value at its default.
    pub fn defaults(&self) -> Map<String, Value> {
        self.fields
            .iter()
            .map(|f| {
                // Checked when the manifest was read.
                let value = default_value(&f.field).unwrap_or(Value::Null);
                (f.field.key.clone(), value)
            })
            .collect()
    }

    /// The drags as a row of the haul table (`tools/haul.rs`).
    pub(super) fn haul_row(&self, name: &str) -> Option<Row> {
        let pair = |button| {
            let key = |axis| {
                self.fields
                    .iter()
                    .find(|f| f.haul == Some(Haul { button, axis }))
                    .map(|f| f.field.key.clone())
                    .into_iter()
                    .collect()
            };
            Pair {
                sideways: key(Axis::Sideways),
                up: key(Axis::Up),
            }
        };
        let row = Row {
            tool: name.to_owned(),
            left: pair(Button::Left),
            middle: pair(Button::Middle),
            right: pair(Button::Right),
        };
        self.fields.iter().any(|f| f.haul.is_some()).then_some(row)
    }

    /// The Mesh Stack step `meshop = true` asks for.
    fn step(&self) -> WorkerMeshOp {
        WorkerMeshOp::whole_mesh(
            MeshOpDecl {
                name: self.id.clone(),
                label: self.label.clone(),
                folder: self.folder.clone().unwrap_or_else(|| "Kits".into()),
                function: None,
                selection: self.card_takes() == Takes::Polygons,
                time: self.time,
                data: None,
                fields: self.fields.iter().map(|f| f.field.clone()).collect(),
            },
            self.evaluate.clone(),
        )
    }

    fn check(&self) -> Result<()> {
        if !id_shaped(&self.id) {
            return Err(format!(
                "Tool id \"{}\" must be lower-case letters, digits or _, starting with a letter",
                self.id
            ));
        }
        let owner = format!("Tool {}", self.id);
        check_label(&owner, &self.label)?;
        if let Some(icon) = &self.icon {
            check_inside(icon).map_err(|why| format!("{owner}: icon {why}"))?;
        }
        match &self.events {
            Some(events) => self.check_events(&owner, events)?,
            None => self.check_evaluate(&owner)?,
        }
        if self.folder.is_some() && !self.meshop {
            return Err(format!("{owner}: folder is for meshop = true"));
        }
        check_fields(
            &owner,
            self.fields.iter().map(|f| &f.field),
            &TOOL_FIELD_KINDS,
        )?;
        self.check_hauls(&owner)?;
        self.handles
            .iter()
            .try_for_each(|handle| self.check_handle(&owner, handle))
    }

    fn check_evaluate(&self, owner: &str) -> Result<()> {
        if self.hover || self.mesh || !self.keys.is_empty() {
            return Err(format!(
                "{owner}: hover, keys and mesh are for a tool with events"
            ));
        }
        if !is_callback_name(&self.evaluate) {
            return Err(format!(
                "{owner}: evaluate (or events) must name a worker callback"
            ));
        }
        Ok(())
    }

    /// An event tool has the pointer to itself and works on the scene, so
    /// what belongs to a drag or to a Mesh Stack step has no meaning.
    fn check_events(&self, owner: &str, events: &str) -> Result<()> {
        if !is_callback_name(events) {
            return Err(format!("{owner}: events must name a worker callback"));
        }
        let hauls = self.fields.iter().any(|f| f.haul.is_some());
        let mixed = [
            (!self.evaluate.is_empty(), "evaluate"),
            (self.meshop, "meshop"),
            (self.start != ToolStart::default(), "start"),
            (hauls, "haul"),
            (!self.handles.is_empty(), "handle"),
        ];
        if let Some((_, name)) = mixed.iter().find(|(used, _)| *used) {
            return Err(format!("{owner}: a tool with events can't have {name}"));
        }
        if self.uses(ToolLayer::Falloff) && !self.mesh {
            return Err(format!(
                "{owner}: the falloff layer weighs the points of a mesh, so it needs mesh = true"
            ));
        }
        for (n, key) in self.keys.iter().enumerate() {
            if !EVENT_KEYS.contains(&key.as_str()) {
                return Err(format!(
                    "{owner}: \"{key}\" isn't a key a tool can have; they are {}",
                    EVENT_KEYS.join(", ")
                ));
            }
            if self.keys[..n].contains(key) {
                return Err(format!("{owner}: the key {key} is listed twice"));
            }
        }
        Ok(())
    }

    fn check_hauls(&self, owner: &str) -> Result<()> {
        let mut taken: Vec<Haul> = Vec::new();
        for ToolField { field, haul } in &self.fields {
            let Some(haul) = *haul else { continue };
            if !is_number(&field.kind) {
                return Err(format!(
                    "{owner}: a drag can't set {}, a {}",
                    field.key, field.kind
                ));
            }
            if taken.contains(&haul) {
                return Err(format!(
                    "{owner}: two values have the drag of {}",
                    field.key
                ));
            }
            taken.push(haul);
        }
        Ok(())
    }

    fn check_handle(&self, owner: &str, handle: &ToolHandle) -> Result<()> {
        let shape = handle.kind;
        if handle.sets().count() != shape.values() {
            return Err(format!(
                "{owner}: a {} handle sets {} of the tool's values",
                shape.name(),
                shape.values()
            ));
        }
        for key in handle.sets() {
            let field = self
                .field(key)
                .ok_or_else(|| format!("{owner}: a handle sets {key}, which isn't a value"))?;
            if !shape.kinds().contains(&field.kind.as_str()) {
                return Err(format!(
                    "{owner}: a {} handle sets a {}, and {key} is a {}",
                    shape.name(),
                    shape.kinds().join(" or "),
                    field.kind
                ));
            }
        }
        if handle.anchor == ToolAnchor::ActionCenter && !self.uses(ToolLayer::ActionCenter) {
            return Err(format!(
                "{owner}: a handle at the action centre needs layers = [\"action_center\"], \
                 or anchor = \"selection\""
            ));
        }
        Ok(())
    }
}

/// Refuses a label that couldn't stand on a button.
pub(super) fn check_label(owner: &str, label: &str) -> Result<()> {
    let label = label.trim();
    if label.is_empty() || label.chars().count() > MAX_LABEL || label.chars().any(char::is_control)
    {
        return Err(format!(
            "{owner} needs a label of 1 to {MAX_LABEL} characters"
        ));
    }
    Ok(())
}

/// Whether a drag can change a value of `kind`.
fn is_number(kind: &str) -> bool {
    matches!(kind, "distance" | "angle" | "percent" | "number" | "count")
}

/// The tools a whole `kit.toml` declares, whatever else is in it.
pub fn declared(manifest: &str) -> Result<Vec<ToolDecl>> {
    #[derive(Deserialize)]
    struct Tools {
        #[serde(default, rename = "tool")]
        tools: Vec<toml::Table>,
    }
    let Tools { tools } = toml::from_str(manifest).map_err(|e| e.message().to_owned())?;
    parse(tools).map(|(tools, _)| tools)
}

/// Reads the `[[tool]]` tables, and the Mesh Stack steps they ask for.
pub(super) fn parse(tables: Vec<toml::Table>) -> Result<(Vec<ToolDecl>, Vec<WorkerMeshOp>)> {
    let mut ids = BTreeSet::new();
    let tools = tables
        .into_iter()
        .map(|table| {
            let id = table
                .get("id")
                .and_then(toml::Value::as_str)
                .unwrap_or("without an id")
                .to_owned();
            let tool: ToolDecl = toml::Value::Table(table)
                .try_into()
                .map_err(|e: toml::de::Error| format!("Tool {id}: {}", e.message()))?;
            tool.check()?;
            if !ids.insert(tool.id.clone()) {
                return Err(format!("Tool {id} is listed twice"));
            }
            Ok(tool)
        })
        .collect::<Result<Vec<_>>>()?;
    let steps = tools.iter().filter(|t| t.meshop).map(ToolDecl::step);
    let steps = steps.collect();
    Ok((tools, steps))
}
