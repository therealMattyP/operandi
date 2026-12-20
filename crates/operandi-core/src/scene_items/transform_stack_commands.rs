//! Commands that edit an item's transform stack (#1074, ITS-30..33): add an
//! entry, delete it, move a row, reset it, rename it and set its value.
//! Each is one undo step and goes through `Editor::edit_transform_stack`
//! (editor/transform_stack_edit.rs); the scripts are
//! `operandi.transform.addEntry` and friends (their parsing sits with the
//! registry entries, command_registry/commands/transform_stack.rs).
//!
//! Entries are named by their stable `id` (never reused), so a script
//! keeps working when rows move. Rows are counted from the top, 0 first.
//! Provisional: the primary Position / Rotation / Scale rows can be moved
//! but never deleted or renamed (ITS-32).
use crate::scene_items::scene::Scene;
use crate::scene_items::transform_stack::{StackKind, StackSlot, TransformStack};

type Result<T> = std::result::Result<T, String>;
use glam::DVec3;

/// One edit of an item's transform stack.
#[derive(Clone, Debug, PartialEq)]
pub enum StackEdit {
    /// A new entry at `row` (0 = top). `name` of `None` is `<Kind> (<item>)`.
    Add {
        kind: StackKind,
        row: usize,
        name: Option<String>,
    },
    Delete {
        entry: u32,
    },
    /// Row `from` goes to row `to`; nothing compensates (ITS-33).
    Move {
        from: usize,
        to: usize,
    },
    Reset {
        entry: u32,
    },
    Rename {
        entry: u32,
        name: String,
    },
    /// Rotation values are radians, like `Transform::rotation`.
    SetValue {
        entry: u32,
        value: DVec3,
    },
}

impl StackEdit {
    pub(crate) fn label(&self) -> &'static str {
        match self {
            StackEdit::Add { .. } => "Add Transform Entry",
            StackEdit::Delete { .. } => "Delete Transform Entry",
            StackEdit::Move { .. } => "Move Transform Entry",
            StackEdit::Reset { .. } => "Reset Transform Entry",
            StackEdit::Rename { .. } => "Rename Transform Entry",
            StackEdit::SetValue { .. } => "Set Transform Entry",
        }
    }
}

/// The row an added entry sits at.
fn row_of(stack: &TransformStack, entry: u32) -> Result<usize> {
    stack
        .slots
        .iter()
        .position(|s| matches!(s, StackSlot::Extra(x) if x.id == entry))
        .ok_or_else(|| format!("This item has no transform entry {entry}"))
}

impl Scene {
    /// Applies `edit` to item `id`'s stack. A stack that ends up plain
    /// Position / Rotation / Scale is dropped, so the item stores nothing.
    pub(crate) fn apply_stack_edit(&mut self, id: u64, edit: &StackEdit) -> Result<()> {
        let item = self.item_mut(id).ok_or("Missing item")?;
        if item.is_locked() {
            return Err("The item is locked (Assembly > Lock)".into());
        }
        let mut stack = item.transform_stack.take().map(|b| *b).unwrap_or_default();
        let outcome = match edit {
            StackEdit::Add { kind, row, name } => {
                let name = name
                    .clone()
                    .filter(|n| !n.trim().is_empty())
                    .unwrap_or_else(|| format!("{} ({})", kind.label(), item.name));
                stack.insert(*row, *kind, name)
            }
            StackEdit::Delete { entry } => {
                row_of(&stack, *entry).and_then(|r| stack.remove(r).map(|_| ()))
            }
            StackEdit::Move { from, to } => stack.move_row(*from, *to),
            StackEdit::Reset { entry } => row_of(&stack, *entry).and_then(|r| stack.reset(r)),
            StackEdit::Rename { entry, name } => match name.trim() {
                "" => Err("Enter a name for the entry".into()),
                trimmed => row_of(&stack, *entry).map(|r| {
                    if let Some(x) = stack.extra_mut(r) {
                        x.name = trimmed.to_owned();
                    }
                }),
            },
            StackEdit::SetValue { entry, value } => row_of(&stack, *entry).map(|r| {
                if let Some(x) = stack.extra_mut(r) {
                    x.value = *value;
                }
            }),
        };
        let item = self.item_mut(id).ok_or("Missing item")?;
        outcome?;
        item.transform_stack = (!stack.is_default()).then(|| Box::new(stack));
        Ok(())
    }
}
