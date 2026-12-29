//! Section Cut items: a box that cuts a piece out of the scene's surfaces
//! when it renders and fills the cut, to show a building or a machine from
//! the inside. The meshes stay as they are: the cut is made on the way to
//! the renderer (`operandi-cycles/src/section_cut.rs`).
//!
//! The item holds only the settings; its place, turn and size are its
//! transform, so it animates as any item does.
use crate::Result;
use crate::scene::Scene;
use serde::{Deserialize, Serialize};

/// The new item's name and the Add Item entry.
pub const SECTION_CUT_NAME: &str = "Section Cut";

/// A Section Cut item's settings. Every field has a default, so a scene
/// keeps opening when one is added.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SectionCut {
    /// The box's size before the item's own scale, in metres (measured
    /// start value; never negative).
    pub radius: f64,
    /// The cut faces take the material the cutter has; off, each takes
    /// the material of the surface that was cut.
    pub own_material: bool,
    /// Draw the box in the 3D view.
    pub show_box: bool,
}

impl Default for SectionCut {
    fn default() -> Self {
        Self {
            radius: 0.5,
            own_material: true,
            show_box: true,
        }
    }
}

impl SectionCut {
    /// From the box's centre to its sides, in the item's space.
    pub fn half_side(&self) -> f64 {
        self.radius
    }

    pub fn validate(&self) -> Result<()> {
        if !self.radius.is_finite() || self.radius < 0.0 {
            return Err("A Section Cut's Radius can't be negative".into());
        }
        Ok(())
    }
}

/// Whether the scene holds one (scene-features/section_cut.feature).
pub(crate) fn has_section_cuts(scene: &Scene) -> bool {
    scene.items.iter().any(|i| i.section_cut.is_some())
}

impl Scene {
    /// A new Section Cut at the origin, last in the list. Returns its id.
    pub fn add_section_cut(&mut self) -> Result<u64> {
        if self.next_id >= u64::MAX - 1 || self.items.len() >= crate::MAX_SCENE_ITEMS {
            return Err("Scene item/identity budget exhausted".into());
        }
        let name = self.free_name(SECTION_CUT_NAME);
        let id = self.next_id;
        self.next_id += 1;
        self.items.push(crate::Item::from(crate::ItemData {
            id,
            name,
            section_cut: Some(Box::default()),
            ..Default::default()
        }));
        Ok(id)
    }

    /// Replaces `item`'s settings. A negative Radius becomes 0.
    pub(crate) fn set_section_cut(&mut self, item: u64, mut cut: SectionCut) -> Result<()> {
        cut.radius = cut.radius.max(0.0);
        cut.validate()?;
        let slot = self
            .item_mut(item)
            .and_then(|i| i.section_cut.as_mut())
            .ok_or("Select a Section Cut")?;
        if **slot == cut {
            return Err("The Section Cut has these settings already".into());
        }
        **slot = cut;
        Ok(())
    }
}
