//! Switching a USD variant (USD roadmap step 6, #230): the items standing
//! for a prim that has variant sets, and everything below it, are swapped
//! for what the file composes with another selection. One undo step.
//!
//! The app reads the file again with the new selections
//! (`operandi_usd::variants_live`) and hands the scene it imported to
//! [`Command::UsdVariant`](crate::Command::UsdVariant); this keeps only
//! the part at or below the prim, brings in the materials it needs the
//! way an Assembly preset does, and hangs it where the old items hung.
//!
//! - The item standing for the prim itself (when it has one) keeps its
//!   name, transform and visibility: the switch changes what is under it,
//!   not where it is.
//! - Items made in Operandi under the old items stay, moved to the top in
//!   place (Delete's "move children to the root").
//! - Every item from the file then holds the new selections
//!   (`UsdOrigin::selections`), saved with the scene (native v85).
use crate::Result;
use crate::Scene;
use crate::scene_items::item_delete::ChildrenOnDelete;
use crate::usd_origin::VariantSelections;
use std::collections::{BTreeSet, HashMap};

/// The undo step for a variant.
pub const SWITCH_VARIANT: &str = "Switch Variant";
/// The undo steps for payloads.
pub const LOAD_PAYLOAD: &str = "Load Payload";
pub const UNLOAD_PAYLOAD: &str = "Unload Payload";

/// A variant switch or payload load or unload (`Command::UsdVariant`):
/// the file composed again, swapped in at `prims`.
#[derive(Clone, Debug)]
pub struct VariantSwitch {
    /// The USD file (as items' origins name it).
    pub file: String,
    /// The prims whose variant or load state changed.
    pub prims: Vec<String>,
    /// Every selection now made for the file.
    pub selections: VariantSelections,
    /// The file imported with `selections` and its payloads as they now
    /// are.
    pub imported: Scene,
    /// The undo step's name.
    pub label: String,
    /// For prims just unloaded: the box what they held filled, in their
    /// item's space.
    pub bounds: std::collections::BTreeMap<String, [glam::DVec3; 2]>,
}

impl crate::Editor {
    /// `Command::UsdVariant`.
    pub(crate) fn switch_variant(&mut self, switch: VariantSwitch) -> Result<()> {
        self.require_idle()?;
        let VariantSwitch {
            file,
            prims,
            selections,
            imported,
            label,
            bounds,
        } = switch;
        let below = |o: &crate::usd_origin::UsdOrigin| prims.iter().any(|p| o.at_or_below(p));
        let from_file = |i: &crate::Item| i.usd_origin.as_deref().is_some_and(|o| o.file == file);
        let under = |i: &crate::Item| from_file(i) && i.usd_origin.as_deref().is_some_and(below);
        let old: Vec<u64> = self
            .scene
            .items
            .iter()
            .filter(|i| under(i))
            .map(|i| i.id)
            .collect();
        if old.is_empty() {
            return Err(format!(
                "Nothing in the scene came from {}",
                prims.join(", ")
            ));
        }
        // Each old prim item's own place carries over to its new one.
        let kept: HashMap<String, (String, crate::scene::Transform, bool, bool)> = self
            .scene
            .items
            .iter()
            .filter(|i| from_file(i))
            .filter_map(|i| {
                let o = i.usd_origin.as_deref()?;
                prims.contains(&o.prim).then(|| {
                    (
                        o.prim.clone(),
                        (
                            i.name.clone(),
                            i.transform.clone(),
                            i.visible,
                            i.hides_children,
                        ),
                    )
                })
            })
            .collect();
        // Where the old top items hung: the item for each one's parent
        // prim.
        let mut source = imported;
        let new_ids: BTreeSet<u64> = source
            .items
            .iter()
            .filter(|i| i.usd_origin.as_deref().is_some_and(below))
            .map(|i| i.id)
            .collect();
        if new_ids.is_empty() {
            return Err(format!("The file shows nothing at {}", prims.join(", ")));
        }
        let hang: HashMap<String, String> = source
            .items
            .iter()
            .filter(|i| new_ids.contains(&i.id))
            .filter_map(|i| {
                let parent = i.parent?;
                if new_ids.contains(&parent) {
                    return None;
                }
                let parent_prim = source.item(parent)?.usd_origin.as_deref()?.prim.clone();
                Some((i.usd_origin.as_deref()?.prim.clone(), parent_prim))
            })
            .collect();
        let tags: BTreeSet<String> = source
            .items
            .iter()
            .filter(|i| new_ids.contains(&i.id))
            .flat_map(|i| i.mesh.faces.iter().map(|f| f.material.to_string()))
            .collect();
        let missing_material = tags.iter().any(|t| {
            self.scene
                .render_shader_tree()
                .material_for_tag(t)
                .is_none()
        });
        // Texture items only come along with materials that do.
        source
            .items
            .retain(|i| new_ids.contains(&i.id) || (missing_material && i.is_texture_item()));
        for item in &mut source.items {
            if item.parent.is_some_and(|p| !new_ids.contains(&p)) {
                item.parent = None;
            }
            if let Some(origin) = item.usd_origin.as_deref_mut() {
                origin.file = file.clone();
                origin.selections = selections.clone();
            }
            let Some(origin) = item.usd_origin.as_deref_mut() else {
                continue;
            };
            if let Some(b) = bounds.get(&origin.prim)
                && origin.unloaded.is_some()
            {
                origin.unloaded = Some(*b);
            }
            if let Some((name, transform, visible, hides)) = kept.get(&origin.prim) {
                item.name = name.clone();
                item.transform = transform.clone();
                item.visible = *visible;
                item.hides_children = *hides;
            }
        }
        let mut base = self.scene.clone();
        base.delete_items(&old, ChildrenOnDelete::MoveToRoot)?;
        let mut candidate = self.scene_joined(base, source)?;
        // Hang the new top items under the items for their parent prims.
        let by_prim: HashMap<String, u64> = candidate
            .items
            .iter()
            .filter_map(|i| {
                let o = i.usd_origin.as_deref()?;
                (o.file == file).then(|| (o.prim.clone(), i.id))
            })
            .collect();
        for item in candidate.items.iter_mut() {
            // Read first: borrowing an item's data to change it gives a
            // shared item data of its own (`Item`).
            if item.usd_origin.is_none() {
                continue;
            }
            let item: &mut crate::ItemData = item;
            let Some(origin) = item.usd_origin.as_deref_mut() else {
                continue;
            };
            if origin.file != file {
                continue;
            }
            origin.selections = selections.clone();
            if item.parent.is_none()
                && let Some(parent) = hang.get(&origin.prim).and_then(|p| by_prim.get(p))
            {
                item.parent = Some(*parent);
            }
        }
        candidate.validate()?;
        self.next_item_id = self.next_item_id.max(candidate.next_id);
        let before = std::mem::replace(&mut self.scene, candidate);
        self.record(label, before);
        Ok(())
    }
}
