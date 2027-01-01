//! The kinds of World item (physics_world.rs) this build has: one line
//! per kind, beside the kind's line in `operandi-physics`
//! solver_registry.rs, which has the same name.
use serde_json::Value;

use crate::Result;
use crate::scene::{Item, Scene};

/// One kind of World item.
pub struct WorldKind {
    /// The solver kind's name in `operandi-physics` (solver_registry.rs).
    pub kind: &'static str,
    /// What a new item is called, and the panel says.
    pub label: &'static str,
    /// Whether its solver gets the item's own mesh (`ItemDesc::mesh`).
    pub takes_mesh: bool,
    /// A new item's settings.
    pub defaults: fn() -> Value,
    /// What else of the scene its solver reads at the start frame
    /// (`ItemDesc::extra`), such as a Mesh Stack step's settings.
    pub extra: Option<fn(&Scene, &Item) -> Result<Value>>,
    /// The mesh a new item starts with, when the kind needs one (a solver
    /// whose domain is the item's bounds); `None` starts it empty.
    pub start_mesh: Option<fn() -> crate::Mesh>,
    /// How a panel shows its settings, in order; a key not listed shows
    /// after them under its own name.
    pub fields: &'static [WorldField],
}

/// How a panel shows one key of a kind's settings. What it draws follows
/// the key's value: a number field, a check box, a check box per part of
/// an object of `parts`, or a list of items for a list of item ids.
pub struct WorldField {
    pub key: &'static str,
    pub label: &'static str,
    pub tip: &'static str,
    /// The section it shows in.
    pub section: &'static str,
    /// What follows a number, how much a drag changes it, and its range.
    pub unit: &'static str,
    pub step: f64,
    pub range: [f64; 2],
    /// An object's keys with their labels. The key "links" stands for
    /// the item's links, not a setting.
    pub parts: &'static [(&'static str, &'static str)],
}

impl WorldField {
    /// A number row.
    pub const fn number(
        key: &'static str,
        label: &'static str,
        tip: &'static str,
        (section, unit): (&'static str, &'static str),
        (step, range): (f64, [f64; 2]),
    ) -> Self {
        WorldField {
            key,
            label,
            tip,
            section,
            unit,
            step,
            range,
            parts: &[],
        }
    }

    /// Any other row: a check box, parts or an item list.
    pub const fn other(
        key: &'static str,
        label: &'static str,
        tip: &'static str,
        section: &'static str,
        parts: &'static [(&'static str, &'static str)],
    ) -> Self {
        WorldField {
            key,
            label,
            tip,
            section,
            unit: "",
            step: 0.0,
            range: [0.0, 0.0],
            parts,
        }
    }
}

/// Every kind. One line per kind.
pub static KINDS: &[WorldKind] = &[
    #[cfg(test)]
    WorldKind {
        kind: TEST_KIND,
        label: "Test Drip",
        takes_mesh: true,
        defaults: || serde_json::json!({ "drop": 0.1 }),
        extra: Some(|_, item| Ok(serde_json::json!({ "name": item.name }))),
        start_mesh: None,
        fields: &[],
    },
    #[cfg(feature = "physics")]
    WorldKind {
        kind: operandi_physics::shallow_solver::KIND,
        label: "Shallow Water",
        takes_mesh: false,
        defaults: crate::physics::physics_shallow::defaults,
        extra: None,
        start_mesh: Some(crate::physics::physics_shallow::start_mesh),
        fields: crate::physics::physics_shallow::FIELDS,
    },
];

/// A kind that exists only in tests, in both crates (`operandi-physics`
/// test_worlds.rs, feature `test-worlds`).
#[cfg(test)]
pub(crate) const TEST_KIND: &str = "test_drip";

/// The kind named `name`.
pub fn kind(name: &str) -> Option<&'static WorldKind> {
    KINDS.iter().find(|k| k.kind == name)
}
