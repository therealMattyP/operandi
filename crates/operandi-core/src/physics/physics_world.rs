//! World items (core side): the one scene item every solver kind on the
//! common interface (`operandi-physics` solver_world.rs) is set up with.
//!
//! A World item is a mesh item whose settings (`PhysicsData::World`) name
//! its kind, its Dynamics Solver, the items it reads (`links`) and the
//! kind's own settings as JSON. Core knows each kind only by a line in
//! physics_world_kinds.rs; the adapter (physics_world_adapter.rs) hands
//! every enabled World item to its solver as a `WorldDesc`, and where a
//! frame is simulated the item shows what its world gives
//! (physics_runtime.rs): points in place of its mesh, or a mesh, or
//! values on a linked item's mesh as weight maps.
//!
//! Scene data only, like `physics_whitewater.rs`. Every name here is
//! Operandi's own and provisional.
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Result;
use crate::physics::physics_world_kinds::{self, WorldKind};
use crate::physics_items::PhysicsData;
use crate::scene::{Item, Scene};

/// A World item's settings (`PhysicsData::World` on a mesh item).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WorldItem {
    /// Its kind's name (`WorldKind::kind`).
    pub kind: String,
    /// Switched off: nothing is simulated, the item shows its own mesh.
    pub enabled: bool,
    /// Its Dynamics Solver; `None` for the scene's first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub solver: Option<u64>,
    /// The items it reads, in order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<u64>,
    /// The kind's own settings, as the kind's solver reads them.
    pub settings: Value,
}

impl Default for WorldItem {
    fn default() -> Self {
        Self {
            kind: String::new(),
            enabled: true,
            solver: None,
            links: Vec::new(),
            settings: Value::Object(Default::default()),
        }
    }
}

/// Whether a scene has a World item (`scene-features/world_items.feature`).
pub(crate) fn has_world_items(scene: &Scene) -> bool {
    scene.items.iter().any(Item::is_world)
}

impl Item {
    /// Its World settings, when it is a World item.
    pub fn world_item(&self) -> Option<&WorldItem> {
        if !self.is_mesh() {
            return None;
        }
        match self.common.physics.as_deref() {
            Some(PhysicsData::World(w)) => Some(w),
            _ => None,
        }
    }
    pub fn world_item_mut(&mut self) -> Option<&mut WorldItem> {
        if !self.is_mesh() {
            return None;
        }
        match self.common.physics.as_deref_mut() {
            Some(PhysicsData::World(w)) => Some(w),
            _ => None,
        }
    }
    pub fn is_world(&self) -> bool {
        self.world_item().is_some()
    }
}

impl Scene {
    /// The World items, in item order.
    pub fn world_items(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| i.is_world())
    }

    /// Adds a World item of `kind` at the origin, named after the kind,
    /// reading `links`. The selection is left alone.
    pub fn add_world(&mut self, kind: &str, links: Vec<u64>) -> Result<u64> {
        let found = physics_world_kinds::kind(kind)
            .ok_or_else(|| format!("There is no kind of simulation called {kind}"))?;
        if let Some(missing) = links.iter().find(|&&id| self.item(id).is_none()) {
            return Err(format!("There is no item {missing}"));
        }
        let name = self.free_name(found.label);
        self.new_mesh_named(Some(name))?;
        let item = self.items.last_mut().expect("just added");
        if let Some(start) = found.start_mesh {
            item.mesh = start().into();
        }
        item.common.physics = Some(Box::new(PhysicsData::World(WorldItem {
            kind: kind.to_owned(),
            links,
            settings: (found.defaults)(),
            ..WorldItem::default()
        })));
        Ok(item.id)
    }

    /// The Dynamics Solver World item `item` runs in.
    pub fn solver_of_world(&self, item: &Item) -> Option<u64> {
        let w = item.world_item()?;
        if let Some(id) = w.solver
            && self.item(id).is_some_and(|s| s.dynamics_solver().is_some())
        {
            return Some(id);
        }
        self.dynamics_solvers().next().map(|s| s.id)
    }

    /// The kind of World item `item`, when it is an enabled one of a kind
    /// this build has: what its solver simulates.
    pub fn world_kind(&self, item: &Item) -> Option<&'static WorldKind> {
        let w = item.world_item().filter(|w| w.enabled)?;
        physics_world_kinds::kind(&w.kind)
    }

    /// Why World item `id` simulates nothing, if it can't (its panel
    /// shows it); `None` when it can, is switched off or isn't one.
    pub fn world_problem(&self, id: u64) -> Option<String> {
        let item = self.item(id)?;
        let w = item.world_item().filter(|w| w.enabled)?;
        if physics_world_kinds::kind(&w.kind).is_none() {
            return Some(format!("This build has no {} simulation", w.kind));
        }
        if let Some(missing) = w.links.iter().find(|&&l| self.item(l).is_none()) {
            return Some(format!("Item {missing} it reads is gone"));
        }
        if self.solver_of_world(item).is_none() {
            return Some(format!("{} has no Dynamics Solver", item.name));
        }
        None
    }
}

/// One edit of a World item.
#[derive(Clone, Debug, PartialEq)]
pub enum WorldEdit {
    Enabled(bool),
    Solver(Option<u64>),
    Links(Vec<u64>),
    /// One key of the kind's settings; `Value::Null` removes it, so the
    /// kind's default holds again.
    Setting(String, Value),
}

impl WorldEdit {
    /// The undo step's name.
    pub fn label(&self) -> String {
        match self {
            WorldEdit::Enabled(_) => "Enable Simulation".into(),
            WorldEdit::Solver(_) => "Simulation Solver".into(),
            WorldEdit::Links(_) => "Simulation Links".into(),
            WorldEdit::Setting(key, _) => format!("Simulation {key}"),
        }
    }

    pub fn apply(&self, w: &mut WorldItem) {
        match self {
            WorldEdit::Enabled(v) => w.enabled = *v,
            WorldEdit::Solver(v) => w.solver = *v,
            WorldEdit::Links(v) => w.links = v.clone(),
            WorldEdit::Setting(key, value) => {
                if !w.settings.is_object() {
                    w.settings = Value::Object(Default::default());
                }
                let map = w.settings.as_object_mut().expect("just made");
                match value {
                    Value::Null => map.remove(key),
                    v => map.insert(key.clone(), v.clone()),
                };
            }
        }
    }
}
