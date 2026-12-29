//! `operandi.primitive.newItem shape:<shape>`: the ordinary draggable
//! primitive tool, building in a new item (Jason, 2026-12-24). The Dynamic
//! Toolbox's Items tools use it (`assets/forms/toolbox.items.json`); the
//! work is core's (`primitives/new_item_primitive.rs`).
use crate::commands::command_handlers::{Commands, on_words};
use crate::*;
use operandi_core::NewItemPrimitive;
use operandi_core::command_runtime::CommandState;

pub(crate) const COMMAND: &str = "operandi.primitive.newItem";

/// The shape a line's words name: `shape:cube`, or just `cube`.
fn shape_of(rest: &str) -> Option<NewItemPrimitive> {
    let rest = rest.trim();
    NewItemPrimitive::parse(rest.strip_prefix("shape:").unwrap_or(rest))
}

pub(crate) fn register(r: &mut Commands) {
    // The registry checks the shape is one of its choices.
    on_words(r, &[COMMAND], |a, c| {
        if let Some(shape) = shape_of(c.rest) {
            a.draw_new_item(shape);
        }
    });
    r.answer(COMMAND, |a, c| {
        CommandState::lit(shape_of(c.rest).is_some_and(|s| a.editor.draws_in_new_item(s)))
    })
    .unwrap_or_else(|e| panic!("{e}"));
}

impl Operandi {
    fn draw_new_item(&mut self, shape: NewItemPrimitive) {
        // The click tools the app keeps itself end first, as for any tool.
        if self.edge_click.is_some() || self.vertex_weld {
            self.run(Command::Drop);
        }
        if self.run_ok(Command::PrimitiveInNewItem(shape)) {
            self.clear_fields();
        }
    }
}
