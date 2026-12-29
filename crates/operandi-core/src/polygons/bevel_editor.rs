//! Bevel configuration and recipes own parameters, never geometry or history.
use crate::{BevelOptions, Command, Editor, Parameters, Result, Tool};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BevelRecipe {
    pub shift: f64,
    pub inset: f64,
    pub grouped: bool,
    pub options: BevelOptions,
}
impl BevelRecipe {
    pub fn parameters(&self, mut p: Parameters) -> Parameters {
        p.shift = self.shift;
        p.inset = self.inset;
        p.group_polygons = self.grouped;
        p.bevel = self.options.clone();
        p
    }
    pub fn validate(&self) -> Result<()> {
        if [
            self.shift,
            self.inset,
            self.options.shift_range,
            self.options.inset_range,
            self.options.max_angle,
            self.options.weld_range,
        ]
        .iter()
        .any(|x| !x.is_finite())
            || self.options.weld_range < 0.
            || self.options.max_angle < 0.
            || !(1..=4096).contains(&self.options.segments)
            || self.options.material.len() > 1_048_576
        {
            return Err("Invalid Bevel recipe parameters".into());
        }
        Ok(())
    }
}
impl From<&Parameters> for BevelRecipe {
    fn from(p: &Parameters) -> Self {
        Self {
            shift: p.shift,
            inset: p.inset,
            grouped: p.group_polygons,
            options: p.bevel.clone(),
        }
    }
}
fn name_valid(name: &str) -> Result<()> {
    if name.trim().is_empty() || name.len() > 256 || name.chars().any(char::is_control) {
        Err("Choose a nonempty tool-state name (up to 256 bytes)".into())
    } else {
        Ok(())
    }
}
impl Editor {
    pub(crate) fn dispatch_bevel(&mut self, cmd: Command) -> Result<()> {
        let l = self
            .session
            .live
            .as_ref()
            .filter(|l| l.tool == Tool::Bevel)
            .ok_or("Arm Bevel first")?;
        match cmd {
            Command::ConfigureBevel(p) => {
                BevelRecipe::from(&p).validate()?;
                if p.bevel.weld_range != l.params.bevel.weld_range && !p.bevel.auto_weld {
                    return Err("Enable Auto Weld before changing Weld Range".into());
                }
                // TA-01/TA-02 (tool-activation v1): a panel edit is live from
                // the moment the tool turns on and keeps adjusting the same
                // bevel. An "edit" that changes nothing (the panel re-sending
                // the current values) stays a store, so switching on alone
                // changes nothing (TA-03).
                if l.applied || p != l.params {
                    self.dispatch(Command::Preview(p))?;
                } else {
                    let l = self.session.live.as_mut().unwrap();
                    l.params = p;
                    l.preview_error = None;
                }
            }
            Command::ResetBevel => {
                let mut p = l.params.clone();
                p.shift = 0.;
                p.inset = 0.;
                p.group_polygons = true;
                p.bevel = Default::default();
                // Reset may restore a disabled retained value atomically.
                if l.applied {
                    self.dispatch(Command::Preview(p))?;
                } else {
                    let l = self.session.live.as_mut().unwrap();
                    l.params = p;
                    l.preview_error = None;
                }
            }
            Command::BevelProfile(profile) => {
                let mut next = self.clone();
                next.bevel_profile = profile;
                if l.applied {
                    next.dispatch(Command::Preview(l.params.clone()))?;
                }
                *self = next;
            }
            Command::BevelStateSave(name) => {
                name_valid(&name)?;
                let recipe = BevelRecipe::from(&l.params);
                recipe.validate()?;
                self.bevel_states.insert(name.clone(), recipe);
                self.bevel_state = Some(name);
            }
            Command::BevelStateRecall(None) => self.bevel_state = None,
            Command::BevelStateRecall(Some(name)) => {
                let recipe = self.bevel_states.get(&name).ok_or("Unknown Bevel state")?;
                let p = recipe.parameters(l.params.clone());
                // Recall is atomic, including disabled retained attributes.
                recipe.validate()?;
                if l.applied {
                    self.dispatch(Command::Preview(p))?;
                } else {
                    let l = self.session.live.as_mut().unwrap();
                    l.params = p;
                    l.preview_error = None;
                }
                self.bevel_state = Some(name);
            }
            Command::ResetBevelState => {
                if let Some(name) = self.bevel_state.clone() {
                    self.dispatch_bevel(Command::BevelStateRecall(Some(name)))?;
                }
            }
            Command::BevelStateRename(name) => {
                name_valid(&name)?;
                let old = self.bevel_state.clone().ok_or("Select a Bevel state")?;
                if old != name && self.bevel_states.contains_key(&name) {
                    return Err("A Bevel state already has that name".into());
                }
                let recipe = self
                    .bevel_states
                    .remove(&old)
                    .ok_or("Unknown Bevel state")?;
                self.bevel_states.insert(name.clone(), recipe);
                self.bevel_state = Some(name);
            }
            Command::BevelStateDelete => {
                if let Some(name) = self.bevel_state.take() {
                    self.bevel_states.remove(&name);
                }
            }
            _ => unreachable!(),
        }
        Ok(())
    }
}
