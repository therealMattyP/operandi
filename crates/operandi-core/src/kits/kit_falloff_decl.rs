//! `[[falloff]]`: a falloff from a kit, as its manifest describes it (kit
//! platform design 4.3).
//!
//! The kit says which values the falloff has, which of them stand for
//! places the person can drag, and names one function,
//! `weights(mesh, values, context)`, that gives every point its weight in
//! one call. Operandi does the rest: the Falloff menu, Tool Properties, the
//! handles, stacking and Mix Mode, undo, and saving (`kit_falloffs.rs`).
use super::kit_manifest::{MeshOpField, check_fields, id_shaped};
use super::kit_meshop_bulk::is_callback_name;
use super::kit_tool_decl::{check_label, words};
use crate::Result;
use serde::Deserialize;
use std::collections::BTreeSet;

/// The kinds a `[[falloff.field]]` may be: the ones a number stands for.
const FIELD_KINDS: [&str; 7] = [
    "distance", "angle", "percent", "number", "count", "choice", "check",
];

/// The most values a falloff has. A falloff keeps them inline so that it
/// stays `Copy`, like a falloff curve's keys (`falloff_curve.rs`): tools
/// copy the stack for every point they weigh.
pub const MAX_FALLOFF_FIELDS: usize = 16;

/// Arguments every falloff takes in a command beside its own values
/// (`commands/kit_falloff_line.rs`).
const COMMON_ARGUMENTS: [&str; 3] = ["type", "mix", "world"];

/// One `[[falloff]]` table.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FalloffDecl {
    /// Lower-case letters, digits and `_`. The falloff's command name is
    /// `falloff.kit.<kit id>.<id>`.
    pub id: String,
    pub label: String,
    /// A sentence of help, shown as the menu entry's tooltip.
    #[serde(default)]
    pub hint: Option<String>,
    /// The kit's function that weighs the points.
    pub weights: String,
    #[serde(default)]
    pub space: FalloffSpace,
    /// Weights may go below 0, down to -1, which moves points the other way.
    #[serde(default)]
    pub signed: bool,
    #[serde(default, rename = "field", deserialize_with = "fields")]
    pub fields: Vec<MeshOpField>,
    #[serde(default, rename = "handle")]
    pub handles: Vec<FalloffHandleDecl>,
}

/// Where the falloff's positions are, and so the points it gets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FalloffSpace {
    /// The mesh's own axes and scale, at the item's place: how Operandi's
    /// falloffs start, with Use World Transforms off (FO-35).
    #[default]
    Item,
    /// The world: Use World Transforms on.
    World,
    /// The weights don't depend on where points are, so there is no such
    /// switch and moving an item changes nothing.
    None,
}

/// A handle in the 3D view that sets one or more values.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FalloffHandleDecl {
    pub kind: FalloffHandleShape,
    /// The distance it sets; `fields` for one that sets several.
    #[serde(default)]
    pub field: Option<String>,
    #[serde(default)]
    pub fields: Vec<String>,
    /// The three distances of the place it is measured from, a `point`
    /// handle's. Left out, the falloff's own zero.
    #[serde(default)]
    pub from: Vec<String>,
    /// The way a `distance` goes.
    #[serde(default)]
    pub axis: HandleAxis,
    /// The outline a `size` handle draws.
    #[serde(default)]
    pub outline: Outline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FalloffHandleShape {
    /// A place: three distances from `from` along X, Y and Z.
    Point,
    /// One distance from `from` along `axis`.
    Distance,
    /// How far the falloff reaches from `from` along X, Y and Z.
    Size,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandleAxis {
    X,
    #[default]
    Y,
    Z,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outline {
    #[default]
    Box,
    Ellipsoid,
}

impl FalloffHandleShape {
    const fn values(self) -> usize {
        match self {
            Self::Point | Self::Size => 3,
            Self::Distance => 1,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Point => "point",
            Self::Distance => "distance",
            Self::Size => "size",
        }
    }
}

/// A `[[falloff.field]]` as written. The label may be left out, as in a
/// `[[tool.field]]`.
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
}

fn fields<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Vec<MeshOpField>, D::Error> {
    let raw = Vec::<RawField>::deserialize(deserializer)?;
    let field = |raw: RawField| MeshOpField {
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
    };
    Ok(raw.into_iter().map(field).collect())
}

impl FalloffHandleDecl {
    /// The values it sets, in order.
    pub fn sets(&self) -> impl Iterator<Item = &str> {
        self.field.iter().chain(&self.fields).map(String::as_str)
    }
}

impl FalloffDecl {
    /// The place of value `key` among the fields.
    pub fn index_of(&self, key: &str) -> Option<usize> {
        self.fields.iter().position(|field| field.key == key)
    }

    fn check(&self) -> Result<()> {
        if !id_shaped(&self.id) {
            return Err(format!(
                "Falloff id \"{}\" must be lower-case letters, digits or _, starting with a letter",
                self.id
            ));
        }
        let owner = format!("Falloff {}", self.id);
        check_label(&owner, &self.label)?;
        if !is_callback_name(&self.weights) {
            return Err(format!("{owner}: weights must name a worker callback"));
        }
        if self.fields.len() > MAX_FALLOFF_FIELDS {
            return Err(format!(
                "{owner} has {} values; a falloff can have {MAX_FALLOFF_FIELDS}",
                self.fields.len()
            ));
        }
        check_fields(&owner, &self.fields, &FIELD_KINDS)?;
        if let Some(taken) = self
            .fields
            .iter()
            .find(|field| COMMON_ARGUMENTS.contains(&field.key.as_str()))
        {
            return Err(format!(
                "{owner}: every falloff has its own {}; name the value something else",
                taken.key
            ));
        }
        self.handles
            .iter()
            .try_for_each(|handle| self.check_handle(&owner, handle))
    }

    fn check_handle(&self, owner: &str, handle: &FalloffHandleDecl) -> Result<()> {
        let shape = handle.kind;
        if self.space == FalloffSpace::None {
            return Err(format!(
                "{owner}: space = \"none\" has no places, so it can't have handles"
            ));
        }
        if handle.sets().count() != shape.values() {
            return Err(format!(
                "{owner}: a {} handle sets {} of the falloff's values",
                shape.name(),
                shape.values()
            ));
        }
        if !matches!(handle.from.len(), 0 | 3) {
            return Err(format!(
                "{owner}: a handle's from lists the X, Y and Z of a place"
            ));
        }
        for key in handle.sets().chain(handle.from.iter().map(String::as_str)) {
            let kind = self
                .fields
                .iter()
                .find(|field| field.key == key)
                .map(|field| field.kind.as_str())
                .ok_or_else(|| format!("{owner}: a handle names {key}, which isn't a value"))?;
            if kind != "distance" {
                return Err(format!(
                    "{owner}: a handle needs distances, and {key} is a {kind}"
                ));
            }
        }
        if handle
            .sets()
            .any(|key| handle.from.iter().any(|f| f == key))
        {
            return Err(format!(
                "{owner}: a handle can't be measured from the values it sets"
            ));
        }
        Ok(())
    }
}

/// The falloffs a whole `kit.toml` declares, whatever else is in it.
pub fn declared(manifest: &str) -> Result<Vec<FalloffDecl>> {
    #[derive(Deserialize)]
    struct Falloffs {
        #[serde(default, rename = "falloff")]
        falloffs: Vec<toml::Table>,
    }
    let Falloffs { falloffs } = toml::from_str(manifest).map_err(|e| e.message().to_owned())?;
    parse(falloffs)
}

/// Reads the `[[falloff]]` tables.
pub(super) fn parse(tables: Vec<toml::Table>) -> Result<Vec<FalloffDecl>> {
    let mut ids = BTreeSet::new();
    let read = |table: toml::Table| {
        let id = table
            .get("id")
            .and_then(toml::Value::as_str)
            .unwrap_or("without an id")
            .to_owned();
        let falloff: FalloffDecl = toml::Value::Table(table)
            .try_into()
            .map_err(|e: toml::de::Error| format!("Falloff {id}: {}", e.message()))?;
        falloff.check()?;
        if !ids.insert(falloff.id.clone()) {
            return Err(format!("Falloff {id} is listed twice"));
        }
        Ok(falloff)
    };
    tables.into_iter().map(read).collect()
}
