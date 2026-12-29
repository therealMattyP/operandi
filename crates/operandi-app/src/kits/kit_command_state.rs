//! How kits' commands show on buttons and in menus (kit platform design
//! 2.5, UIC-223). A command is grey while something it declares in `needs`
//! is missing, which the host reads from the scene, or while its kit says so
//! with `operandi.command_state`. The kit's word is kept here, so drawing a
//! button never asks the kit. A grey command doesn't run either, whoever
//! asks, and gives the same reason.
use super::kit_commands::KitPythons;
use crate::*;
use operandi_core::command_runtime::CommandState;
use operandi_core::kits::kit_command_needs::Needs;
use operandi_core::kits::kit_commands::{Effect, KitCommand};
use operandi_kit_host::Shown;
use operandi_python::CommandChange;

impl KitPythons {
    fn shown(&self, kit: &str) -> Option<&Shown> {
        let running = self.running.get(kit).map(|kit| &kit.shown);
        running.or_else(|| self.workers.shown(kit))
    }

    fn shown_mut(&mut self, kit: &str) -> Option<&mut Shown> {
        match self.running.get_mut(kit) {
            Some(kit) => Some(&mut kit.shown),
            None => self.workers.shown_mut(kit),
        }
    }
}

impl Operandi {
    /// Kit `kit`'s command `name`: grey and why, and lit.
    pub(super) fn kit_command_shown(&self, kit: &str, name: &str, needs: &Needs) -> CommandState {
        let look = self
            .kit_pythons
            .shown(kit)
            .and_then(|shown| shown.get(name));
        CommandState {
            unavailable: look
                .and_then(|look| look.off.clone())
                .or_else(|| needs.unmet(&self.editor.scene)),
            on: look.is_some_and(|look| look.lit),
            title: None,
        }
    }

    /// The same for a line that names a running kit's `[[python.command]]`,
    /// which the registry doesn't list; `None` for every other line.
    pub(crate) fn kit_python_state(&self, line: &str) -> Option<CommandState> {
        let head = line.split_whitespace().next()?;
        let (kit, name) = head.split_once('.')?;
        let running = self.kit_pythons.running.get(kit)?;
        let decl = running.commands.iter().find(|c| c.name == name)?;
        Some(self.kit_command_shown(kit, head, &decl.needs))
    }

    /// How a kit's own button that runs `line` shows, when the line is a
    /// kit's command. Buttons that run Operandi's commands stay as they
    /// always were: a kit that doesn't change sees no change.
    pub(crate) fn kit_button_state(&self, line: &str) -> Option<CommandState> {
        let head = line.split_whitespace().next()?;
        match self.kit_command_named(head) {
            Some(_) => self.line_state(line),
            None => self.kit_python_state(line),
        }
    }

    /// Whether `line` names a kit command declared `effect = "query"`.
    pub(crate) fn is_kit_query(&self, line: &str) -> bool {
        let Some(head) = line.split_whitespace().next() else {
            return false;
        };
        if let Some(kit) = self.kit_command_named(head) {
            return kit.decl.callback.is_some() && kit.decl.effect() == Effect::Query;
        }
        head.split_once('.').is_some_and(|(kit, name)| {
            let running = self.kit_pythons.running.get(kit);
            running.is_some_and(|k| k.commands.iter().any(|c| c.name == name && c.is_query()))
        })
    }

    /// Refuses a command whose button is grey, with the same reason.
    pub(super) fn allow_kit_command(&self, kit: &KitCommand) -> Result<()> {
        let name = &kit.decl.name;
        match self
            .kit_command_shown(&kit.kit_id, name, &kit.decl.needs)
            .unavailable
        {
            Some(why) => Err(format!("{name}: {why}")),
            None => Ok(()),
        }
    }

    /// `operandi.command_state`. `kit` is the caller, which may only change
    /// its own commands and may leave its id out of their names.
    pub(crate) fn set_kit_command_state(
        &mut self,
        kit: Option<&str>,
        change: CommandChange,
    ) -> Result<()> {
        let given = change.command.trim();
        let own = kit.map(|kit| format!("{kit}.{given}"));
        let found = self
            .kit_command_owner(given)
            .or_else(|| self.kit_command_owner(&own?));
        let Some((owner, name)) = found else {
            // A kit that was turned off tidies up in stop(): its buttons
            // are gone already.
            return match kit {
                Some(kit) if self.kit_pythons.shown(kit).is_none() => Ok(()),
                _ => Err(format!("No kit has a command {given}")),
            };
        };
        if let Some(kit) = kit.filter(|kit| *kit != owner) {
            return Err(format!("{name} is kit {owner}'s command, not {kit}'s"));
        }
        let Some(shown) = self.kit_pythons.shown_mut(&owner) else {
            return Err(format!(
                "Kit {owner} runs no Python, so it can't change how {name} shows"
            ));
        };
        shown.change(name, change);
        Ok(())
    }

    /// The kit that has command `name`, and the name as it spells it.
    fn kit_command_owner(&self, name: &str) -> Option<(String, String)> {
        if let Some(kit) = self.kit_command_named(name) {
            return Some((kit.kit_id.clone(), kit.decl.name.clone()));
        }
        self.kit_python_state(name)?;
        let (kit, _) = name.split_once('.')?;
        Some((kit.to_owned(), name.to_owned()))
    }
}
