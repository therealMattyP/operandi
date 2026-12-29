//! The transform tools' Duplicate Mode (issue #184; IT-PHY-04): what a
//! Ctrl+Shift drag on a Move / Rotate / Scale / Transform handle makes in
//! Items mode before it drags. **Duplicate** copies every selected item;
//! **Instance** makes a Mesh Instance of every selected mesh item (other
//! items, which can't be instanced, are copied). The copies take the
//! selection, so the drag that follows moves them and the originals stay
//! where they were.
//!
//! Provisional readings (no spec beyond IT-PHY-04; recorded in
//! docs/SPECIFICATION_QUESTIONS.md, TDM-Q01..Q03):
//! - each copy keeps its source's parent and lands at the end of the
//!   item list, as the Item menu's Duplicate does;
//! - a copy of an instance is another instance of the same source (as
//!   Duplicate makes it today);
//! - the mode is remembered for the session, shared by the four tools.
use crate::duplicate_items::{copy_name, shown_mesh_source};
use crate::{Result, Scene};
use std::collections::BTreeSet;

/// What a Ctrl+Shift handle drag copies the selected items as.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TransformDuplicate {
    /// Ordinary copies.
    #[default]
    Duplicate,
    /// Mesh Instances of the mesh items.
    Instance,
}

impl TransformDuplicate {
    pub const ALL: [TransformDuplicate; 2] =
        [TransformDuplicate::Duplicate, TransformDuplicate::Instance];
    pub fn label(self) -> &'static str {
        match self {
            TransformDuplicate::Duplicate => "Duplicate",
            TransformDuplicate::Instance => "Instance",
        }
    }
}

/// The session's last Duplicate Mode (UIC-95), read when a transform tool
/// starts.
pub enum TransformDuplicatePreset {}
impl crate::PresetKey for TransformDuplicatePreset {
    const NAME: &str = "TransformDuplicatePreset";
    type Value = TransformDuplicate;
}

/// Copies every selected item in place as `mode` says, and selects the
/// copies (the primary item's copy primary). Returns the copies' ids.
/// On an error the caller's
/// copy of the scene is thrown away (commands run on a staged editor).
pub fn duplicate_for_drag(
    scene: &mut Scene,
    next_item_id: u64,
    mode: TransformDuplicate,
) -> Result<Vec<u64>> {
    let sources = scene.selected_items();
    if sources.is_empty() {
        return Err("Select an item to duplicate".into());
    }
    if scene.items.len() + sources.len() > crate::MAX_SCENE_ITEMS {
        return Err(format!("Too many items to duplicate ({})", sources.len()));
    }
    let mut next = scene.next_id.max(next_item_id);
    let mut taken: BTreeSet<String> = scene.items.iter().map(|i| i.name.clone()).collect();
    let mut made = Vec::with_capacity(sources.len());
    let mut instanced = false;
    for id in sources {
        if next >= u64::MAX - 1 {
            return Err("Scene item/identity budget exhausted".into());
        }
        let source = scene.item(id).ok_or("Select an item to duplicate")?;
        let mut copy = source.clone();
        copy.id = next;
        copy.name = copy_name(&source.name, &mut taken);
        copy.source_id = None;
        copy.usd_origin = None;
        copy.source_display_name = None;
        if mode == TransformDuplicate::Instance && source.is_mesh() {
            copy.instance_of = Some(shown_mesh_source(scene, id));
            crate::instance_stacks::leave_stack_to_source(&mut copy, source);
            instanced = true;
        }
        // ENV §6: a copied environment gets its own layer ids.
        if let Some(env) = copy.environment.as_mut() {
            scene.renumber_environment(env)?;
        }
        // Added one by one, so the next copy's environment ids see it.
        scene.items.push(copy);
        if mode != TransformDuplicate::Instance {
            scene.join_actors_of(id, next)?;
        }
        made.push(next);
        next += 1;
    }
    scene.next_id = next;
    if instanced {
        scene.sync_instances(None);
    }
    scene.select_item(made.first().copied());
    scene.selection.also = made.iter().skip(1).copied().collect();
    Ok(made)
}
