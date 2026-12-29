//! The `operandi.on` kinds that say "ask again": state the scene watcher
//! (operandi-core's `kits/scene_changes.rs`) doesn't compare, much of it
//! only the window's. Each kind is the answer its read function gives,
//! kept from the last look; it is worked out only while a kit listens for
//! it, so nothing here costs a frame otherwise.
use crate::Operandi;
use operandi_core::kits::scene_changes::Change;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// The kinds compared here, sorted.
pub(crate) const STATE_KINDS: &[&str] = &[
    "action_center_changed",
    "channel_selection_changed",
    "falloff_changed",
    "history_changed",
    "item_groups_changed",
    "layout_changed",
    "node_selection_changed",
    "paint_changed",
    "preferences_changed",
    "shader_selection_changed",
    "snapping_changed",
    "symmetry_changed",
    "vertex_maps_changed",
    "view_changed",
    "work_plane_changed",
];

impl Operandi {
    /// What `kind` compares.
    fn compared_state(&self, kind: &str) -> Value {
        let e = &self.editor;
        match kind {
            // The setting, not where it lands: resolving the centre of a
            // large selection every frame would cost too much.
            "action_center_changed" => {
                let context = e.action_context;
                json!([context.centre_name(), context.axis_name()])
            }
            "channel_selection_changed" => {
                let channels: Vec<_> = e.anim.selected_channels.iter().map(|k| k.text()).collect();
                let keys: Vec<_> = (e.anim.selected_keys.iter())
                    .map(|(k, t)| format!("{}@{t:?}", k.text()))
                    .collect();
                json!([channels, keys])
            }
            "falloff_changed" => {
                json!([e.spatial_falloff, e.spatial_falloff_mix, e.added_falloffs])
            }
            "history_changed" => json!([e.history_mark(), e.undo_step_mark()]),
            "item_groups_changed" => self.item_groups_answer(),
            "layout_changed" => self.layout_answer(),
            "node_selection_changed" => self.node_selection_answer(),
            "paint_changed" => self.paint_answer(),
            "preferences_changed" => self.every_pref(),
            "shader_selection_changed" => self.shader_selection_answer(),
            "snapping_changed" => self.snapping_answer(),
            "symmetry_changed" => self.core_answer("operandi.symmetry.query"),
            "vertex_maps_changed" => self.core_answer("operandi.vertexMap.query"),
            "view_changed" => self.view_list(),
            "work_plane_changed" => self.core_answer("operandi.workPlane.query"),
            _ => Value::Null,
        }
    }

    /// A state query of the core's, as scripts get it.
    fn core_answer(&self, name: &str) -> Value {
        let answer = operandi_core::command_registry::state_query::answer(
            &self.editor,
            name,
            &Default::default(),
        );
        answer.and_then(Result::ok).map_or(Value::Null, Value::from)
    }

    /// Brings what is kept in line with what kits listen for: a kind heard
    /// for the first time starts from how things are now.
    pub(crate) fn kit_states_follow(&mut self) {
        let listened = self.kit_pythons.changes.listened();
        let states = &mut self.kit_pythons.changes.states;
        states.retain(|kind, _| listened.contains(*kind));
        for kind in STATE_KINDS {
            if listened.contains(*kind) && !self.kit_pythons.changes.states.contains_key(kind) {
                let now = self.compared_state(kind);
                self.kit_pythons.changes.states.insert(kind, now);
            }
        }
    }

    /// Adds a change for each kind whose state differs from the last look.
    pub(crate) fn state_changes(&mut self, found: &mut Vec<Change>) {
        let kept = std::mem::take(&mut self.kit_pythons.changes.states);
        let mut states = BTreeMap::new();
        for (kind, before) in kept {
            let now = self.compared_state(kind);
            if now != before {
                found.push(Change {
                    kind,
                    data: json!({}),
                });
            }
            states.insert(kind, now);
        }
        self.kit_pythons.changes.states = states;
    }
}

/// Which kinds any kit listens for.
pub(crate) fn union<'a>(kits: impl Iterator<Item = &'a BTreeSet<String>>) -> BTreeSet<String> {
    kits.flatten().cloned().collect()
}
