//! What a running kit says about its commands with
//! `operandi.command_state`: grey and why, and lit. It is kept with the kit's
//! program, so a kit that starts again starts clean.
use operandi_core::Scene;
use operandi_core::kits::kit_commands::KitCommand;
use operandi_python::CommandChange;
use std::collections::BTreeMap;

/// The kit's commands it said something about, by full name.
#[derive(Clone, Default)]
pub struct Shown(BTreeMap<String, Look>);

#[derive(Clone, Default)]
pub struct Look {
    /// Why it is grey.
    pub off: Option<String>,
    pub lit: bool,
}

/// The tooltip of a command greyed without a reason.
const NO_REASON: &str = "Not available now";

impl Shown {
    pub fn get(&self, name: &str) -> Option<&Look> {
        self.0.get(name)
    }

    pub fn change(&mut self, name: String, change: CommandChange) {
        let look = self.0.entry(name).or_default();
        match change.enabled {
            Some(true) => look.off = None,
            Some(false) => {
                let reason = change.reason.filter(|r| !r.trim().is_empty());
                look.off = Some(reason.unwrap_or_else(|| NO_REASON.into()));
            }
            None => {}
        }
        if let Some(lit) = change.lit {
            look.lit = lit;
        }
    }

    /// Refuses a command that is grey, with the same reason: the kit's word,
    /// or something in `needs` that `scene` lacks.
    pub(crate) fn allow(&self, kit: &KitCommand, scene: &Scene) -> crate::Result<()> {
        let name = &kit.decl.name;
        let said = self.get(name).and_then(|look| look.off.clone());
        match said.or_else(|| kit.decl.needs.unmet(scene)) {
            Some(why) => Err(format!("{name}: {why}")),
            None => Ok(()),
        }
    }
}
