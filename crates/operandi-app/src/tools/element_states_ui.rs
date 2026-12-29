//! Element Move's Tool States section and its dialogs (EMV-46..50).
use crate::tool_form::{self as tf, MenuEntry, ToolForm};
use crate::*;

const PICK_FIRST: &str = "Choose a saved state first";
/// The name dialogs' one row.
const NAME: &str = "name";

/// What an open Tool State dialog does on OK.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum StateAsk {
    Save,
    Rename,
    Delete,
}

impl StateAsk {
    fn title(self) -> &'static str {
        match self {
            Self::Save => "Save Tool State",
            Self::Rename => "Rename Tool State",
            Self::Delete => "Delete Tool State",
        }
    }
}

pub(crate) struct ElementStateDialog {
    ask: StateAsk,
    form: form::Dialog,
}

/// The section, for Element Move alone.
pub(crate) fn element_states<P: 'static>(app: &Operandi, f: &mut ToolForm<P>) {
    if app.editor.element_move_with_states().is_none() {
        return;
    }
    let states = app.editor.tweak_states();
    let picked = states.picked.clone();
    let recall = |name: Option<String>| {
        move |app: &mut Operandi| {
            if app.confirm_fields() {
                app.run(Command::TweakStateRecall(name.clone()));
                app.clear_fields();
            }
        }
    };
    let mut entries = vec![MenuEntry::new("(none)", picked.is_none(), recall(None))];
    entries.extend(states.saved.keys().map(|name| {
        let selected = picked.as_ref() == Some(name);
        MenuEntry::new(name, selected, recall(Some(name.clone())))
    }));
    let ask = |ask| move |app: &mut Operandi| app.open_element_state(ask);
    let some = picked.is_some();
    f.section(
        "Tool States",
        true,
        vec![
            tf::Item::Menu {
                key: "element_states".into(),
                label: "Tool State".into(),
                shown: picked.unwrap_or_else(|| "(none)".into()),
                entries,
                disabled: None,
            },
            tf::Item::Buttons(vec![
                tf::Button::run("Save", ask(StateAsk::Save))
                    .tip("Keep these settings under a name"),
                tf::Button::run("Delete", ask(StateAsk::Delete)).enabled_if(some, PICK_FIRST),
                tf::Button::run("Rename", ask(StateAsk::Rename)).enabled_if(some, PICK_FIRST),
                tf::Button::run("Reset", |app| {
                    app.run(Command::ResetToolAttributes);
                    app.clear_fields();
                })
                .tip("Back to the chosen state's values, or to the starting ones"),
            ]),
        ],
    );
}

impl Operandi {
    pub(crate) fn open_element_state(&mut self, ask: StateAsk) {
        if self.has_modal() {
            self.status = format!("Close the open dialog before {}", ask.title());
            return;
        }
        if !self.confirm_fields() {
            return;
        }
        let picked = self.editor.tweak_states().picked.clone();
        let form = match ask {
            StateAsk::Delete => {
                let name = picked.unwrap_or_default();
                form::Dialog::confirm(ask.title(), &format!("Delete the Tool State {name}?"))
            }
            StateAsk::Save | StateAsk::Rename => {
                // EMV-46: Save starts from the tool's name.
                let start = picked
                    .filter(|_| ask == StateAsk::Rename)
                    .unwrap_or_else(|| Tool::Tweak.label().into());
                let row = form::Row::text(NAME, "Name", &start)
                    .fresh()
                    .tip("The name shown in the Tool State list");
                self.form_dialog(ask.title(), vec![row]).focus(NAME)
            }
        };
        self.element_state = Some(ElementStateDialog { ask, form });
    }

    pub(crate) fn element_state_dialog(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.element_state.take() else {
            return;
        };
        match self.show_form(ctx, &mut dialog.form) {
            form::Outcome::Cancel => self.status = format!("{} canceled", dialog.ask.title()),
            form::Outcome::Ok => {
                let name = || dialog.form.values.text(NAME).to_string();
                let command = match dialog.ask {
                    StateAsk::Save => Command::TweakStateSave(name()),
                    StateAsk::Rename => Command::TweakStateRename(name()),
                    StateAsk::Delete => Command::TweakStateDelete,
                };
                if !self.run_ok(command) {
                    dialog.form.error = Some(self.status.clone());
                    self.element_state = Some(dialog);
                }
            }
            _ => self.element_state = Some(dialog),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{draw, key};

    /// EMV-46, EMV-50: Save asks with the tool's name filled in, Delete
    /// asks if you are sure, Escape changes nothing.
    #[test]
    fn save_and_delete_ask_first() {
        let mut a = Operandi::empty();
        a.run(Command::NewMesh);
        a.editor.scene.active_mut().unwrap().mesh = operandi_core::Mesh {
            vertices: vec![DVec3::ZERO, DVec3::X, DVec3::Y],
            ..Default::default()
        }
        .into();
        a.run(Command::Activate(Tool::Tweak));
        let ctx = Context::default();
        let size = vec2(900., 700.);
        let answer = |a: &mut Operandi, pressed: Key| {
            for _ in 0..2 {
                draw(a, &ctx, size, vec![]);
            }
            draw(a, &ctx, size, vec![key(pressed)]);
            draw(a, &ctx, size, vec![]);
            assert!(a.element_state.is_none(), "{}", a.status);
        };
        a.open_element_state(StateAsk::Save);
        answer(&mut a, Key::Escape);
        assert!(a.editor.tweak_states().saved.is_empty());
        a.open_element_state(StateAsk::Save);
        answer(&mut a, Key::Enter);
        let name = Tool::Tweak.label();
        assert_eq!(a.editor.tweak_states().picked.as_deref(), Some(name));
        a.open_element_state(StateAsk::Delete);
        answer(&mut a, Key::Escape);
        assert!(a.editor.tweak_states().saved.contains_key(name));
        a.open_element_state(StateAsk::Delete);
        answer(&mut a, Key::Enter);
        assert!(a.editor.tweak_states().saved.is_empty());
        assert!(a.editor.element_move_with_states().is_some());
    }
}
