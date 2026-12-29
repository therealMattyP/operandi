//! Element Move's Tool States (EMV-46..50): named sets of its settings,
//! kept with the tools' memory across restarts and documents.
use crate::transforms::transform_options::{MorphMode, NormalMaps};
use crate::{Command, Editor, Live, Parameters, Result, Tool, TweakOptions};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The longest state name, in bytes.
const NAME_LIMIT: usize = 256;

/// The saved states.
pub enum ElementMoveStates {}
impl crate::PresetKey for ElementMoveStates {
    const NAME: &str = "ElementMoveStates";
    type Value = TweakStates;
}

/// The saved states by name, and the one the open tool shows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TweakStates {
    pub saved: BTreeMap<String, TweakState>,
    /// `None` is the list's (none). One use of the tool only (EMV-50).
    #[serde(skip)]
    pub picked: Option<String>,
}

/// One state's settings. Position is left out: an offset belongs to a grab
/// (EMV-47).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TweakState {
    pub options: TweakOptions,
    pub slip_uvs: bool,
    pub morph: MorphMode,
    pub normal_maps: NormalMaps,
}

impl TweakState {
    fn of(p: &Parameters) -> Self {
        Self {
            options: p.tweak_options,
            slip_uvs: p.slip_uvs,
            morph: p.hands_on.morph,
            normal_maps: p.hands_on.normal_maps,
        }
    }
    fn put(self, p: &mut Parameters) {
        p.tweak_options = self.options;
        p.slip_uvs = self.slip_uvs;
        p.hands_on.morph = self.morph;
        p.hands_on.normal_maps = self.normal_maps;
    }
}

/// `name` without spaces around it, or why it can't name a state.
fn state_name(name: &str) -> Result<String> {
    let name = name.trim();
    let bad = name.is_empty() || name.len() > NAME_LIMIT || name.chars().any(char::is_control);
    if bad {
        return Err(format!("Use a Tool State name of 1 to {NAME_LIMIT} bytes"));
    }
    Ok(name.into())
}

impl Editor {
    /// Element Move's states.
    pub fn tweak_states(&self) -> &TweakStates {
        self.presets.get::<ElementMoveStates>()
    }

    /// Element Move while it is live. Topology Pen and Drag Snap, which run
    /// on the same tool, have no states.
    pub fn element_move_with_states(&self) -> Option<&Live> {
        let live = self.session.live.as_ref()?;
        (live.tool == Tool::Tweak && self.takes_falloff(Tool::Tweak)).then_some(live)
    }

    /// Back to (none): the tool was picked or dropped (EMV-50).
    pub(crate) fn unpick_tweak_state(&mut self) {
        if self.tweak_states().picked.is_some() {
            self.presets.get_mut::<ElementMoveStates>().picked = None;
        }
    }

    pub(crate) fn dispatch_tweak_state(&mut self, cmd: Command) -> Result<()> {
        let live = self
            .element_move_with_states()
            .ok_or("Pick Element Move first")?;
        let now = TweakState::of(&live.params);
        let mut states = self.tweak_states().clone();
        match cmd {
            Command::TweakStateSave(name) => {
                let name = state_name(&name)?;
                states.saved.insert(name.clone(), now);
                states.picked = Some(name);
            }
            // EMV-48: (none) changes no setting.
            Command::TweakStateRecall(None) => states.picked = None,
            Command::TweakStateRecall(Some(name)) => {
                let state = *states.saved.get(&name).ok_or("No such Tool State")?;
                states.picked = Some(name);
                self.put_tweak_state(state);
            }
            Command::TweakStateRename(name) => {
                let name = state_name(&name)?;
                let old = states.picked.take().ok_or("Choose a saved state first")?;
                if name != old && states.saved.contains_key(&name) {
                    return Err(format!("There is already a Tool State named {name}"));
                }
                let state = states.saved.remove(&old).ok_or("No such Tool State")?;
                states.saved.insert(name.clone(), state);
                states.picked = Some(name);
            }
            // EMV-50: the settings stay.
            Command::TweakStateDelete => {
                let name = states.picked.take().ok_or("Choose a saved state first")?;
                states.saved.remove(&name);
            }
            _ => return Err("Expected a Tool State command".into()),
        }
        *self.presets.get_mut::<ElementMoveStates>() = states;
        Ok(())
    }

    /// EMV-49: Reset goes back to the picked state's saved values. `false`
    /// with (none) picked, where the starting values are wanted.
    pub(crate) fn reset_to_tweak_state(&mut self) -> bool {
        if self.element_move_with_states().is_none() {
            return false;
        }
        let states = self.tweak_states();
        let picked = states.picked.as_ref().and_then(|n| states.saved.get(n));
        let Some(state) = picked.copied() else {
            return false;
        };
        self.put_tweak_state(state);
        true
    }

    fn put_tweak_state(&mut self, state: TweakState) {
        if let Some(live) = self.session.live.as_mut() {
            state.put(&mut live.params);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TweakMode;
    use crate::tool_memory::ToolMemory;

    fn element_move() -> Editor {
        let mut e = Editor::default();
        e.dispatch(Command::NewMesh).unwrap();
        e.scene.active_mut().unwrap().mesh = crate::Mesh {
            vertices: vec![glam::DVec3::ZERO, glam::DVec3::X, glam::DVec3::Y],
            ..Default::default()
        }
        .into();
        e.dispatch(Command::Activate(Tool::Tweak)).unwrap();
        e
    }

    fn set(e: &mut Editor, change: impl Fn(&mut Parameters)) {
        change(&mut e.session.live.as_mut().unwrap().params);
    }

    fn params(e: &Editor) -> &Parameters {
        &e.session.live.as_ref().unwrap().params
    }

    /// EMV-46..49: a state brings back every setting, Mode included, and
    /// not Position; Reset goes to the state, or to the start with (none).
    #[test]
    fn emv47_a_state_brings_its_settings_back() {
        let mut e = element_move();
        set(&mut e, |p| {
            p.tweak_options.range = 0.5;
            p.tweak_options.mode = TweakMode::Edge;
            p.slip_uvs = true;
        });
        e.dispatch(Command::TweakStateSave("Soft".into())).unwrap();
        assert_eq!(e.tweak_states().picked.as_deref(), Some("Soft"));
        let change = |p: &mut Parameters| {
            p.tweak_options = TweakOptions::default();
            p.slip_uvs = false;
            p.delta = glam::DVec3::X;
        };
        let soft = |e: &Editor| {
            let p = params(e);
            (p.tweak_options.range, p.tweak_options.mode, p.slip_uvs)
        };
        set(&mut e, change);
        assert_eq!(e.tweak_states().picked.as_deref(), Some("Soft"));
        e.dispatch(Command::TweakStateRecall(Some("Soft".into())))
            .unwrap();
        assert_eq!(soft(&e), (0.5, TweakMode::Edge, true));
        assert_eq!(params(&e).delta, glam::DVec3::X);
        set(&mut e, change);
        e.dispatch(Command::ResetToolAttributes).unwrap();
        assert_eq!(soft(&e), (0.5, TweakMode::Edge, true));
        e.dispatch(Command::TweakStateRecall(None)).unwrap();
        assert_eq!(soft(&e), (0.5, TweakMode::Edge, true));
        e.dispatch(Command::ResetToolAttributes).unwrap();
        assert_eq!(params(&e).tweak_options, TweakOptions::default());
        assert!(e.tweak_states().saved.contains_key("Soft"));
    }

    /// EMV-50: Rename, Delete, and (none) again after a drop.
    #[test]
    fn emv50_rename_delete_and_drop() {
        let mut e = element_move();
        assert!(e.dispatch(Command::TweakStateDelete).is_err());
        assert!(e.dispatch(Command::TweakStateSave("  ".into())).is_err());
        set(&mut e, |p| p.tweak_options.range = 0.5);
        for name in ["A", "B"] {
            e.dispatch(Command::TweakStateSave(name.into())).unwrap();
        }
        assert!(e.dispatch(Command::TweakStateRename("A".into())).is_err());
        assert_eq!(e.tweak_states().picked.as_deref(), Some("B"));
        e.dispatch(Command::TweakStateRename("C".into())).unwrap();
        assert_eq!(e.tweak_states().picked.as_deref(), Some("C"));
        e.dispatch(Command::TweakStateDelete).unwrap();
        assert_eq!(e.tweak_states().picked, None);
        assert_eq!(params(&e).tweak_options.range, 0.5);
        e.dispatch(Command::TweakStateRecall(Some("A".into())))
            .unwrap();
        e.dispatch(Command::Drop).unwrap();
        e.dispatch(Command::Activate(Tool::Tweak)).unwrap();
        assert_eq!(e.tweak_states().picked, None);
        assert_eq!(params(&e).tweak_options.range, 0.5);
        let names: Vec<_> = e.tweak_states().saved.keys().collect();
        assert_eq!(names, ["A"]);
    }

    /// The states are saved with the tools' memory, and Reset All Tool
    /// Settings keeps them.
    #[test]
    fn states_survive_a_restart_and_a_settings_reset() {
        let mut e = element_move();
        set(&mut e, |p| p.tweak_options.range = 0.5);
        e.dispatch(Command::TweakStateSave("Soft".into())).unwrap();
        let read = |memory: &ToolMemory| {
            let mut next = Editor::default();
            memory.put(&mut next);
            let states = next.tweak_states().clone();
            (states.saved.get("Soft").copied(), states.picked)
        };
        let saved = e.tweak_states().saved.get("Soft").copied();
        assert!(saved.is_some());
        let json = ToolMemory::of(&e).to_json();
        assert_eq!(read(&ToolMemory::from_json(&json)), (saved, None));
        assert_eq!(read(&ToolMemory::reset(&e)).0, saved);
    }
}
