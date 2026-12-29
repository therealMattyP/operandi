//! Falloffs from kits (`kits/kit_falloffs.rs`) on Mesh Stack operations.
//!
//! A falloff item whose [`FalloffItem::kit`] is set weighs the points of
//! the op's input with the kit's function. The kit gets the points in the
//! falloff item's own space, so moving, turning or scaling the item places
//! it like Operandi's own (FLS-02). Enable, Invert and Blend are the op
//! row's, as for every falloff (F-2).
//!
//! The kit is asked once per evaluation, before the op runs
//! ([`ToolChain::with_kit_weights`]); the rows then read points by number,
//! like a Weight Map row, and are offered on the same ops. While the kit is
//! off its row is left out, and the op says so.
use crate::kits::kit_falloff_weights::{generation, step_weights};
use crate::kits::kit_falloffs::{KitFalloff, KitFalloffKind};
use crate::mesh_stack_editor::OpRef;
use crate::meshop_tool_chain::{ChainFalloff, FalloffItem, FalloffKind, ToolChain, new_row};
use crate::meshop_types::OpNote;
use crate::meshops::meshop_weight_map_falloff::takes_weight_map_falloff;
use crate::{Editor, Mesh, Result, Scene, ShapeWeights};
use serde_json::{Map, Value};
use std::borrow::Cow;
use std::sync::Arc;

/// A row whose falloff is a kit's.
#[derive(Clone, Debug)]
pub struct KitRow {
    pub falloff: KitFalloff,
    /// Which run of the kit it is weighed by; 0 while the kit is off. A
    /// cached result is out of date once the kit restarts.
    generation: u64,
    /// One weight per point of the op's input, once the kit gave them.
    weights: Option<Arc<Vec<f64>>>,
}

/// Two rows are the same when they ask the same kit the same.
impl PartialEq for KitRow {
    fn eq(&self, other: &Self) -> bool {
        self.falloff == other.falloff && self.generation == other.generation
    }
}

impl KitRow {
    pub(super) fn new(falloff: KitFalloff) -> Self {
        let falloff = falloff.resolved();
        Self {
            falloff,
            generation: generation(falloff),
            weights: None,
        }
    }

    pub(super) fn weights(&self) -> &[f64] {
        self.weights.as_deref().map_or(&[], Vec::as_slice)
    }

    /// Whether its weights go below 0, so that blending must not clamp.
    pub(super) fn signed(&self) -> bool {
        self.falloff.info().decl.signed
    }
}

/// Whether an op of type `type_id` can take a falloff from a kit: the ops
/// that weigh points by number.
pub fn takes_kit_falloff(type_id: &str) -> bool {
    takes_weight_map_falloff(type_id)
}

impl ChainFalloff {
    fn has_kit(&self) -> bool {
        self.kit.is_some() || self.group.iter().any(Self::has_kit)
    }
}

impl ToolChain {
    /// The chain with what its kits' falloffs weigh on `mesh`, the op's
    /// input. Rows whose kit is off are gone, each with a line for the op.
    /// Waits for the kits.
    pub(crate) fn with_kit_weights(&self, mesh: &Mesh) -> Result<(Cow<'_, Self>, Vec<OpNote>)> {
        let mut notes = Vec::new();
        if !self.falloffs.iter().any(ChainFalloff::has_kit) {
            return Ok((Cow::Borrowed(self), notes));
        }
        let falloffs = weighed(&self.falloffs, mesh, &mut notes)?;
        let chain = Self {
            falloffs,
            missing: self.missing,
        };
        Ok((Cow::Owned(chain), notes))
    }
}

fn weighed(
    rows: &[ChainFalloff],
    mesh: &Mesh,
    notes: &mut Vec<OpNote>,
) -> Result<Vec<ChainFalloff>> {
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let mut row = row.clone();
        if let Some(kit) = &mut row.kit {
            let Some(weights) = step_weights(kit.falloff, row.item, mesh, row.to_falloff)? else {
                notes.push(kit_off(&kit.falloff));
                continue;
            };
            kit.weights = Some(Arc::new(weights));
        } else if !row.group.is_empty() {
            row.group = weighed(&row.group, mesh, notes)?;
            if row.group.is_empty() {
                continue;
            }
        }
        out.push(row);
    }
    Ok(out)
}

fn kit_off(falloff: &KitFalloff) -> OpNote {
    let info = falloff.info();
    OpNote {
        item: 0,
        text: format!(
            "Its {} isn't used: the kit {} is off",
            info.title, info.kit_name
        ),
        problem: true,
    }
}

/// Whether a scene has a falloff from a kit: on a Mesh Stack, or in the
/// tool stack it keeps for a Curve falloff.
pub(crate) fn has_kit_falloffs(scene: &Scene) -> bool {
    let in_stack = |item: &crate::Item| item.falloff.as_ref().is_some_and(|f| f.kit.is_some());
    scene.items.iter().any(in_stack)
        || scene
            .tool_curve_stack
            .as_ref()
            .is_some_and(|stack| stack.has_kit_falloff())
}

impl Editor {
    /// FalloffEdit::AddKit: a new falloff item of kind `kind`, at its
    /// defaults, as a new row on top of `op`'s Falloffs. One undo step.
    pub(crate) fn meshop_add_kit_falloff(&mut self, op: OpRef, kind: KitFalloffKind) -> Result<()> {
        self.require_idle()?;
        self.chain_mut(op)?;
        let type_id = self
            .scene
            .item(op.item)
            .and_then(|i| i.mesh_stack.as_ref())
            .and_then(|s| s.ops.iter().find(|o| o.id == op.op))
            .map(|o| o.kind.type_id().to_owned())
            .unwrap_or_default();
        let title = &kind.info().title;
        if !takes_kit_falloff(&type_id) {
            return Err(format!(
                "A {title} weighs points by number; this operation weighs positions"
            ));
        }
        let before = self.scene.clone();
        // Its layers are unused, but every falloff item has some.
        let layers = ShapeWeights::new(FalloffKind::Linear.fitted(&Value::Null), Vec::new())?;
        let id = self.scene.add_falloff_item(Some(op.item), layers)?;
        let name = self.scene.free_name(title);
        if let Some(item) = self.scene.item_mut(id) {
            item.name = name;
            item.falloff = Some(Box::new(FalloffItem {
                kit: Some(kind.falloff()),
                ..*item.falloff.take().expect("a new falloff item")
            }));
        }
        let chain = self.chain_mut(op)?;
        chain.push(new_row(chain, id));
        self.record(format!("Add {title}"), before);
        Ok(())
    }

    /// FalloffEdit::SetKit: some values of a kit's falloff item. One undo
    /// step; nothing when nothing changes.
    pub(crate) fn meshop_set_kit_falloff(
        &mut self,
        falloff: u64,
        values: &Map<String, Value>,
    ) -> Result<()> {
        self.require_idle()?;
        let item = self.scene.item(falloff).ok_or("That item doesn't exist")?;
        let was = item
            .falloff
            .as_ref()
            .and_then(|f| f.kit)
            .ok_or("That item isn't a kit's falloff")?;
        let mut next = was.resolved();
        for (key, value) in values {
            next.set(key, value)?;
        }
        if next == was {
            return Ok(());
        }
        let label = format!("{} Values", item.name);
        let before = self.scene.clone();
        let item = self.scene.item_mut(falloff).expect("checked");
        item.falloff.as_mut().expect("checked").kit = Some(next);
        self.record(label, before);
        Ok(())
    }
}
