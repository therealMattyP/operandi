//! App entry points for the Center and Pivot command family.
use super::command_handlers::{Commands, on, on_words};
use crate::{Command, Mode};
use operandi_core::command_runtime::CommandState;
const POSITION: &str = "operandi.transform.setPosition";
const ROTATION: &str = "operandi.transform.setRotation";

pub(crate) fn register(commands: &mut Commands) {
    on(commands, &["Center"], |a, _| {
        a.run(Command::Mode(Mode::Center))
    });
    on(commands, &["Pivot"], |a, _| {
        a.run(Command::Mode(Mode::Pivot))
    });
    on_words(commands, &[POSITION], |a, c| {
        a.set_frame_command(false, c.line, c.rest)
    });
    on_words(commands, &[ROTATION], |a, c| {
        a.set_frame_command(true, c.line, c.rest)
    });
    on_words(commands, &["item.drop"], |app, call| {
        if app.editor.scene.selection.mode.edits_item_frame() {
            app.run_frame_edit_line(call.line);
        } else {
            app.headless_command(call.line);
        }
    });
    for name in [POSITION, ROTATION] {
        commands
            .answer(name, |app, _| {
                CommandState::unless(
                    (!app.editor.scene.selection.mode.is_item_selection()
                        || app.editor.scene.active().is_none())
                    .then_some("Select an item in Item, Center or Pivot mode"),
                )
            })
            .unwrap_or_else(|error| panic!("{error}"));
    }
    commands
        .answer("operandi.center.toPivot", |app, _| {
            CommandState::unless(
                (app.editor.scene.selection.mode != Mode::Item
                    || app.editor.scene.active().is_none())
                .then_some("Select an item in Item mode"),
            )
        })
        .unwrap_or_else(|error| panic!("{error}"));
    for name in [
        "operandi.center.toBounds",
        "operandi.pivot.toBounds",
        "operandi.center.toPivot",
    ] {
        on_words(commands, &[name], |a, c| a.move_center_or_pivot(c.line));
    }
}
