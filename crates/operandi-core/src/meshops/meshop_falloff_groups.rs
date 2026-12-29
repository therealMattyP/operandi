//! Falloff groups (BEHAVIOR-MESHOP-SELECTIONS MSS-80..82): a falloff item
//! whose [`FalloffItem::group`] holds its own rows.
//!
//! A group's rows carry Enable / Invert / Blend like an op's Falloffs
//! rows. They blend bottom first by the same rules (MSF F-3/F-4,
//! [`blend_rows`](crate::meshop_tool_chain::blend_rows)) into one weight,
//! which then blends into the op's rows with the group row's own settings
//! (meshop_tool_chain.rs `resolve_rows`). A group with no row on is left
//! out. Groups nest and share like any falloff; a link that would make a
//! group hold itself is refused (MSS-81). Deleting a falloff drops its
//! rows from groups too.
use crate::Result;
use crate::mesh_stack_editor::OpRef;
use crate::meshop_tool_chain::{ChainLink, FalloffEdit, FalloffItem, new_row};
use std::collections::BTreeSet;

/// Group edits name the group itself, never a group inside it.
pub(crate) const NESTED_EDIT: &str = "A falloff group's rows are edited through that group";
/// Why a group can't take a row (MSS-81).
pub(crate) const LOOP: &str =
    "A falloff group can't hold itself, directly or through another group";
/// A new group's name.
pub const FALLOFF_GROUP_LABEL: &str = "Falloff Group";
const NOT_A_GROUP: &str = "That item isn't a falloff group";
const NOT_IN_GROUP: &str = "That falloff isn't in this group";

impl FalloffItem {
    /// Whether this is a falloff group.
    pub fn is_group(&self) -> bool {
        self.group.is_some()
    }
}

impl crate::Scene {
    /// Falloff group `id`'s rows, when it is one.
    pub fn falloff_group(&self, id: u64) -> Option<&[ChainLink]> {
        self.item(id)?.falloff.as_ref()?.group.as_deref()
    }
    /// `id` and every falloff inside it when it is a group, at any depth.
    pub fn falloff_reach(&self, id: u64, out: &mut BTreeSet<u64>) {
        if !out.insert(id) {
            return;
        }
        for l in self.falloff_group(id).unwrap_or_default() {
            self.falloff_reach(l.falloff, out);
        }
    }
    /// Whether linking `falloff` into group `group` would make it hold
    /// itself (MSS-81).
    pub fn falloff_would_loop(&self, group: u64, falloff: u64) -> bool {
        let mut seen = BTreeSet::new();
        self.falloff_reach(falloff, &mut seen);
        seen.contains(&group)
    }
}

impl crate::Editor {
    /// FalloffEdit::AddGroup: a new, empty group placed at the mesh, as a
    /// new row on top of `op`'s Falloffs. One undo step.
    pub(crate) fn meshop_add_falloff_group(&mut self, op: OpRef) -> Result<()> {
        self.require_idle()?;
        self.chain_mut(op)?;
        let before = self.scene.clone();
        let id = self.new_falloff_group(op)?;
        let chain = self.chain_mut(op)?;
        chain.push(new_row(chain, id));
        self.record(format!("Add {FALLOFF_GROUP_LABEL}"), before);
        Ok(())
    }

    /// A new, empty falloff group item placed at `op`'s mesh, linked
    /// nowhere yet. Returns its id.
    pub(crate) fn new_falloff_group(&mut self, op: OpRef) -> Result<u64> {
        let layers = crate::ShapeWeights::new(
            crate::meshop_tool_chain::FalloffKind::Linear.fitted(&Default::default()),
            Vec::new(),
        )?;
        let id = self.scene.add_falloff_item(Some(op.item), layers)?;
        if let Some(item) = self.scene.item_mut(id) {
            item.name = String::new();
            if let Some(f) = item.falloff.as_mut() {
                f.group = Some(Vec::new());
            }
        }
        let name = self.scene.free_name(FALLOFF_GROUP_LABEL);
        if let Some(item) = self.scene.item_mut(id) {
            item.name = name;
        }
        Ok(id)
    }

    /// FalloffEdit::InGroup: `edit` on group `group`'s rows, through op
    /// `op`. One undo step.
    pub(crate) fn meshop_falloff_in_group(
        &mut self,
        op: OpRef,
        group: u64,
        edit: FalloffEdit,
    ) -> Result<()> {
        self.require_idle()?;
        self.chain_mut(op)?;
        let mut rows = self.scene.falloff_group(group).ok_or(NOT_A_GROUP)?.to_vec();
        let before = self.scene.clone();
        let position = |rows: &[ChainLink], f: u64| {
            rows.iter().position(|l| l.falloff == f).ok_or(NOT_IN_GROUP)
        };
        let label = match edit {
            FalloffEdit::Add { kind, .. } => {
                let values = Default::default();
                let layers = crate::ShapeWeights::new(kind.fitted(&values), Vec::new())?;
                let id = self.scene.add_falloff_item(Some(op.item), layers)?;
                rows.push(new_row(&rows, id));
                format!("Add {} Falloff", kind.label())
            }
            FalloffEdit::Link { falloff, .. } => {
                if !self.scene.item(falloff).is_some_and(|i| i.is_falloff()) {
                    return Err("That item isn't a falloff".into());
                }
                if rows.iter().any(|l| l.falloff == falloff) {
                    return Err("That falloff is already in this group".into());
                }
                if self.scene.falloff_would_loop(group, falloff) {
                    return Err(LOOP.into());
                }
                rows.push(new_row(&rows, falloff));
                "Link Falloff".into()
            }
            FalloffEdit::Unlink { falloff, .. } => {
                rows.remove(position(&rows, falloff)?);
                "Remove Falloff".into()
            }
            FalloffEdit::SetRow {
                falloff,
                enable,
                invert,
                blend,
                ..
            } => {
                let at = position(&rows, falloff)?;
                let row = &mut rows[at];
                let was = *row;
                row.enable = enable.unwrap_or(row.enable);
                row.invert = invert.unwrap_or(row.invert);
                row.blend = blend.unwrap_or(row.blend);
                if *row == was {
                    return Ok(());
                }
                "Falloff Row Settings".into()
            }
            FalloffEdit::Move {
                falloff,
                position: to,
                ..
            } => {
                let from = position(&rows, falloff)?;
                if to >= rows.len() {
                    return Err(format!(
                        "position must be 0 to {} (0 is the bottom row)",
                        rows.len() - 1
                    ));
                }
                if to == from {
                    return Ok(());
                }
                let row = rows.remove(from);
                rows.insert(to, row);
                "Move Falloff".into()
            }
            FalloffEdit::AddGroup { .. } => {
                let id = self.new_falloff_group(op)?;
                rows.push(new_row(&rows, id));
                format!("Add {FALLOFF_GROUP_LABEL}")
            }
            FalloffEdit::Set { .. }
            | FalloffEdit::AddWeightMap { .. }
            | FalloffEdit::SetWeightMap { .. }
            | FalloffEdit::AddKit { .. }
            | FalloffEdit::SetKit { .. }
            | FalloffEdit::InGroup { .. }
            | FalloffEdit::Group { .. }
            | FalloffEdit::Ungroup { .. }
            | FalloffEdit::Transfer { .. } => {
                return Err(NESTED_EDIT.into());
            }
        };
        if let Some(stored) = self
            .scene
            .item_mut(group)
            .and_then(|i| i.falloff.as_mut())
            .and_then(|f| f.group.as_mut())
        {
            *stored = rows;
        }
        self.record(label, before);
        Ok(())
    }
}
