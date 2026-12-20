//! Locator items (GL-01..GL-08, LS-01): transform-only items with no
//! geometry. The Group Locator is an empty item used as a parent to move,
//! rotate and scale other items together; the plain Locator (#148) is a
//! guide drawn as an axis cross or a custom shape (locator_shape.rs). Parenting and
//! `Scene::world_matrix` already make children follow; this module adds
//! the item kind, Add Item support and "Parent to Group Locator".
//!
//! Provisional (GL-Q1..GL-Q3 in docs/SPECIFICATION_QUESTIONS.md): where
//! a new locator goes, its script key, and its shortcut.
use crate::Result;
use crate::scene::{Scene, Transform};
use serde::{Deserialize, Serialize};

/// Which kind of locator an item is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LocatorKind {
    /// An empty parent for grouping items (GL-01).
    Group,
    /// A skeleton joint (SK-10..19, skeleton.rs): drawn as a sphere with a
    /// bone to its first child.
    Joint,
    /// An IK goal (IK-02, ik.rs): drawn as a solid box.
    IkGoal,
    /// A character rig's guide (ACS-30, character_rig.rs): a marker moved
    /// to fit the rig to a character. Native version 63.
    Guide,
    /// A character rig's animation controller (acs3_controllers.rs): a
    /// shape the animator moves; joints follow it. Native version 76.
    Controller,
    /// A plain Locator (LS-01, issue #148): a transform-only guide drawn
    /// as an axis cross or a custom shape (locator_shape.rs). Native
    /// version 90.
    Plain,
    /// A Dynamics Solver (physics_items.rs): runs the rigid-body
    /// simulation of the bodies that belong to it; its settings are in
    /// `ItemCommon::dynamics_solver`. Not drawn. Native version 96.
    DynamicsSolver,
    /// A Dynamics Constraint (physics_constraints.rs): a joint between two
    /// bodies, or a body and the world, whose frame is the item's place
    /// and turn; its settings are in `PhysicsData::Constraint`.
    /// Drawn as an axis cross with lines to its bodies. Native version 97.
    DynamicsConstraint,
    /// A Dynamics Force (physics_forces.rs): a force field that pushes
    /// dynamic bodies; its frame is the item's place and turn, its axis
    /// the item's Y axis. Drawn as an arrow or rings by kind, with its
    /// falloff. Native version 98.
    DynamicsForce,
    /// A Particle Emitter (physics_particles.rs): where new particles of a
    /// Particles item start and which way they leave (its Y axis); its
    /// settings are in `ItemCommon::physics`. Native version 100.
    ParticleEmitter,
}

/// The new item's name, and the Add Item entry (GL-02).
pub const GROUP_LOCATOR_NAME: &str = "Group Locator";
/// A plain Locator's name and Add Item entry (LS-01).
pub const LOCATOR_NAME: &str = "Locator";
/// The undo step and menu entry for GL-04.
pub const PARENT_TO_GROUP_LOCATOR: &str = "Parent to Group Locator";

impl crate::ItemData {
    /// A Group Locator item (no mesh, transform only).
    pub fn is_group_locator(&self) -> bool {
        self.locator == Some(LocatorKind::Group)
    }
    /// A plain Locator item (LS-01).
    pub fn is_plain_locator(&self) -> bool {
        self.locator == Some(LocatorKind::Plain)
    }
    /// A Group Locator or plain Locator: an empty transform the user made,
    /// which exporters write as an empty node. Rig locators aren't.
    pub fn is_transform_locator(&self) -> bool {
        self.is_group_locator() || self.is_plain_locator()
    }
}

impl Scene {
    /// Add a Group Locator at the end of the item list, at the origin with
    /// an identity transform. The selection is left alone.
    pub fn add_group_locator(&mut self) -> Result<u64> {
        self.add_group_locator_named(None)
    }
    /// `add_group_locator`, named `name` as it is (see `new_mesh_named`).
    pub fn add_group_locator_named(&mut self, name: Option<String>) -> Result<u64> {
        self.add_locator_item(LocatorKind::Group, name)
    }
    /// LS-01: add a plain Locator at the end of the item list, at the
    /// origin with an identity transform. The selection is left alone.
    pub fn add_locator(&mut self) -> Result<u64> {
        self.add_locator_item(LocatorKind::Plain, None)
    }
    /// A Group Locator or plain Locator (`kind`), named `name` as it is or
    /// its kind's free name.
    fn add_locator_item(&mut self, kind: LocatorKind, name: Option<String>) -> Result<u64> {
        let base = if kind == LocatorKind::Plain {
            LOCATOR_NAME
        } else {
            GROUP_LOCATOR_NAME
        };
        let name = name.unwrap_or_else(|| self.free_name(base));
        self.push_locator_kind(kind, name)
    }
    /// A locator of `kind` named after `base` (made free), at the end of
    /// the item list with an identity transform.
    pub(crate) fn add_locator_kind(&mut self, kind: LocatorKind, base: &str) -> Result<u64> {
        let name = self.free_name(base);
        self.push_locator_kind(kind, name)
    }
    fn push_locator_kind(&mut self, kind: LocatorKind, name: String) -> Result<u64> {
        if self.next_id >= u64::MAX - 1 || self.items.len() >= crate::MAX_SCENE_ITEMS {
            return Err("Scene item/identity budget exhausted".into());
        }
        let id = self.next_id;
        self.next_id += 1;
        self.items.push(crate::Item::from(crate::ItemData {
            id,
            name,
            visible: true,
            transform: Transform::default(),
            transform_stack: None,
            mesh: crate::Mesh::default().into(),
            parent: None,
            source_id: None,
            source_display_name: None,
            subdivision: None,
            backdrop: None,
            camera: None,
            light: None,
            texture: None,
            locator: Some(kind),
            environment: None,
            common: Default::default(),
            elements: Default::default(),
            hides_children: false,
            mesh_stack: None,
            kit: None,
            volume: None,
            splats: None,
            instance_of: None,
            replicator: None,
            falloff: None,
            multires: None,
            usd_origin: None,
            reference: None,
            generator: None,
            push_apart: None,
        }));
        Ok(id)
    }

    /// GL-04 Parent to Group Locator. The selected items (texture items
    /// skipped) go under one new Group Locator, which ends up the only
    /// selected item. Returns the locator's id.
    ///
    /// - All share one parent: the locator goes under that parent with an
    ///   identity transform, and every child keeps its local transform.
    /// - Mixed parents: the locator is top level at the world origin and
    ///   every child is re-parented in place (same world placement; a
    ///   lean goes into its shear, item_shear.rs).
    ///
    /// The locator takes the list place of the first selected item.
    /// Errors leave the scene unchanged (the caller works on a copy).
    pub fn parent_to_group_locator(&mut self) -> Result<u64> {
        let mut scene = self.clone();
        let locator = scene.parent_to_group_locator_in_place()?;
        *self = scene;
        Ok(locator)
    }

    fn parent_to_group_locator_in_place(&mut self) -> Result<u64> {
        // Pick order: the locator takes the first picked item's place.
        let selected: Vec<u64> = self
            .picked_items()
            .into_iter()
            .filter(|id| self.item(*id).is_some_and(|i| !i.is_texture_item()))
            .collect();
        let Some(&first) = selected.first() else {
            return Err("Select one or more items to parent to a Group Locator".into());
        };
        // Each selected item's parent before anything moves.
        let parents: Vec<Option<u64>> = selected
            .iter()
            .map(|&id| self.item(id).and_then(|i| i.parent))
            .collect();
        let shared_parent = parents[0];
        let shared = parents.iter().all(|p| *p == shared_parent);
        let anchor = self.item_index(first).ok_or("Missing item")?;
        let locator = self.add_group_locator()?;
        let mut item = self.items.pop().ok_or("Missing new Group Locator")?;
        item.parent = if shared { shared_parent } else { None };
        self.items.insert(anchor, item);
        for (&id, parent) in selected.iter().zip(&parents) {
            // Shared parent: the locator sits where the parent's origin is
            // with an identity transform, so local transforms stay exactly.
            // Mixed parents: the locator is the world origin, so a top-level
            // item keeps its transform as it is and a parented one is
            // re-parented in place (SEL-IT-03 keep position).
            let keep_position = !shared && parent.is_some();
            self.set_parent(id, Some(locator), keep_position)
                .map_err(|e| {
                    let name = self.item(id).map(|i| i.name.clone()).unwrap_or_default();
                    format!("{name}: {e}")
                })?;
        }
        self.select_item(Some(locator));
        self.selection.also.clear();
        Ok(locator)
    }
}
