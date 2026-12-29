//! Tells kits what changed (`operandi.on`, docs/KITS.md "Hearing about
//! changes").
//!
//! While a kit listens, the app looks for changes between scripts, once a
//! frame ([`Operandi::kits_look`]; the comparing is operandi-core's
//! `kits/scene_changes.rs`). What a kit asked for waits in its list and
//! one job hands it over, so a slow kit gets several changes at once
//! instead of a growing queue. A look on either side of a kit's own job
//! tells its edits from the person's.
use super::kit_state_changes::STATE_KINDS;
use crate::Operandi;
use operandi_core::kits::scene_changes::{Cause, Change, KINDS, Watcher};
use operandi_python::kit_jobs;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Changes waiting for one kit before they become a single "resync".
const MOST_WAITING: usize = 256;

#[derive(Default)]
pub(crate) struct KitChanges {
    /// Which kinds each kit hears about.
    kits: BTreeMap<String, BTreeSet<String>>,
    /// What each kit has yet to hear, oldest first.
    waiting: BTreeMap<String, Vec<Value>>,
    /// The document as last looked at; `None` while no kit listens.
    seen: Option<Watcher>,
    /// Whether a render was running, and how many had finished.
    rendering: bool,
    renders: u64,
    /// Told by the app itself since the last look.
    told: Vec<Change>,
    /// The settings that changed since the last look, by kit.
    settings: BTreeMap<String, BTreeSet<String>>,
    /// The listened state of `kit_state_changes.rs` as last looked at.
    pub(crate) states: BTreeMap<&'static str, Value>,
}

impl KitChanges {
    /// The scene was saved to `path`.
    pub(crate) fn saved(&mut self, path: &Path) {
        if !self.kits.is_empty() {
            self.told.push(Change {
                kind: "scene_saved",
                data: json!({"path": path}),
            });
        }
    }

    /// The setting `key` of `kit` has another value now. Only `kit` hears.
    pub(crate) fn setting_changed(&mut self, kit: &str, key: &str) {
        if self.kits.contains_key(kit) {
            let keys = self.settings.entry(kit.to_owned()).or_default();
            keys.insert(key.to_owned());
        }
    }

    /// Which kinds any kit listens for.
    pub(crate) fn listened(&self) -> BTreeSet<String> {
        super::kit_state_changes::union(self.kits.values())
    }

    /// `kit` was turned off: it hears nothing more.
    pub(crate) fn forget(&mut self, kit: &str) {
        self.kits.remove(kit);
        self.settings.remove(kit);
        self.waiting.remove(kit);
        if self.kits.is_empty() {
            *self = Self::default();
        }
    }

    #[cfg(test)]
    pub(crate) fn listens(&self, kit: &str) -> bool {
        self.kits.contains_key(kit)
    }

    /// What waits for `kit`; it counts as heard.
    pub(crate) fn take(&mut self, kit: &str) -> Vec<Value> {
        self.waiting.remove(kit).unwrap_or_default()
    }

    /// Puts `changes` on the list of every kit that asked for them.
    fn hand_out(&mut self, cause: &str, changes: &[Change]) {
        for kit in self.kits.keys().cloned().collect::<Vec<_>>() {
            self.hand_to(&kit, cause, changes);
        }
    }

    /// Puts `changes` on `kit`'s list, those it asked for.
    fn hand_to(&mut self, kit: &str, cause: &str, changes: &[Change]) {
        if let Some(kinds) = self.kits.get(kit) {
            let waiting = self.waiting.entry(kit.to_owned()).or_default();
            for change in changes.iter().filter(|c| kinds.contains(c.kind)) {
                let mut event = change.data.clone();
                event["kind"] = change.kind.into();
                event["cause"] = cause.into();
                add(waiting, event);
            }
            if waiting.is_empty() {
                self.waiting.remove(kit);
            } else if !kit_jobs::changes_waiting(kit) {
                kit_jobs::push(kit_jobs::changes_job(kit));
            }
        }
    }
}

/// Adds `event`. One that says where things are now replaces the same one
/// waiting before it; past [`MOST_WAITING`] they all become a "resync".
fn add(waiting: &mut Vec<Value>, event: Value) {
    const LATEST_ONLY: &[&str] = &["selection_changed", "time_changed", "tool_values"];
    let latest_only = |kind: &str| LATEST_ONLY.contains(&kind) || STATE_KINDS.contains(&kind);
    if let Some(last) = waiting.last_mut() {
        if last["kind"] == "resync" {
            return;
        }
        let same = last["kind"] == event["kind"] && last["cause"] == event["cause"];
        if same && event["kind"].as_str().is_some_and(latest_only) {
            *last = event;
            return;
        }
    }
    if waiting.len() == MOST_WAITING {
        *waiting = vec![json!({"kind": "resync", "cause": "edit"})];
    } else {
        waiting.push(event);
    }
}

impl Operandi {
    /// `kit` hears about `kinds` from now on; none ends it.
    pub(crate) fn kit_listens(&mut self, kit: &str, kinds: &[String]) -> Result<(), String> {
        if kinds.is_empty() {
            self.kit_pythons.changes.forget(kit);
            self.kit_states_follow();
            return Ok(());
        }
        if !self.kit_is_on(kit) {
            return Err(format!("Kit {kit} isn't running"));
        }
        if let Some(kind) = kinds.iter().find(|k| !KINDS.contains(&k.as_str())) {
            return Err(format!("{kind} isn't a kind of change"));
        }
        let first = self.kit_pythons.changes.seen.is_none();
        if first {
            let seen = Watcher::new(&mut self.editor);
            let changes = &mut self.kit_pythons.changes;
            changes.seen = Some(seen);
            changes.rendering = self.render.job.is_some();
            changes.renders = self.render.finished;
        }
        let kinds = kinds.iter().cloned().collect();
        self.kit_pythons.changes.kits.insert(kit.into(), kinds);
        self.kit_states_follow();
        Ok(())
    }

    /// Whether `kit` can hear: it runs here, or in a process of its own.
    fn kit_is_on(&self, kit: &str) -> bool {
        let kits = &self.kit_pythons;
        kits.running.contains_key(kit) || kits.workers.jobs(kit).is_ok()
    }

    /// Looks for changes since the last look and hands them out. `by` is
    /// the kit whose job just ran; `settled` is false during a drag.
    pub(crate) fn kits_look(&mut self, by: Option<&str>, settled: bool) {
        self.forget_stopped_kits();
        let Some(mut seen) = self.kit_pythons.changes.seen.take() else {
            return;
        };
        let (cause, mut found) = seen.look(&mut self.editor, settled);
        for change in &mut found {
            if change.kind == "scene_loaded" {
                change.data = json!({"path": self.path});
            }
        }
        self.render_changes(&mut found);
        // Like tool values, these wait for a drag to end.
        if settled {
            self.state_changes(&mut found);
        }
        let changes = &mut self.kit_pythons.changes;
        changes.seen = Some(seen);
        found.append(&mut changes.told);
        let by = by.map(|kit| format!("kit:{kit}"));
        for (kit, keys) in std::mem::take(&mut changes.settings) {
            // Nothing in the scene: not an undo, whatever else happened.
            let cause = by.as_deref().unwrap_or(Cause::Edit.name());
            let data = json!({"keys": keys});
            let kind = "settings_changed";
            changes.hand_to(&kit, cause, &[Change { kind, data }]);
        }
        if !found.is_empty() {
            changes.hand_out(by.as_deref().unwrap_or(cause.name()), &found);
        }
    }

    /// A kit's own process can end at any time, and a reload starts another.
    fn forget_stopped_kits(&mut self) {
        let listening = self.kit_pythons.changes.kits.keys();
        let gone: Vec<String> = listening
            .filter(|kit| !self.kit_is_on(kit))
            .cloned()
            .collect();
        for kit in gone {
            self.kit_pythons.changes.forget(&kit);
        }
    }

    fn render_changes(&mut self, found: &mut Vec<Change>) {
        let render = &self.render;
        let changes = &mut self.kit_pythons.changes;
        if render.finished != changes.renders {
            let data = match &render.last {
                Some(Ok(done)) => {
                    json!({"path": done.path, "error": null, "seconds": done.seconds})
                }
                Some(Err(error)) => json!({"path": null, "error": error, "seconds": null}),
                None => json!({"path": null, "error": null, "seconds": null}),
            };
            found.push(Change {
                kind: "render_finished",
                data,
            });
        }
        let next = render.finished != changes.renders || !changes.rendering;
        if render.job.is_some() && next {
            found.push(Change {
                kind: "render_started",
                data: json!({"path": render.rendering_to}),
            });
        }
        changes.rendering = render.job.is_some();
        changes.renders = render.finished;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_kit_whose_setting_changed_hears_of_it() {
        let mut changes = KitChanges::default();
        changes.setting_changed("deaf", "size");
        assert!(changes.settings.is_empty());
        for kit in ["one", "two"] {
            let kinds = BTreeSet::from(["settings_changed".to_owned()]);
            changes.kits.insert(kit.into(), kinds);
        }
        changes.setting_changed("one", "size");
        assert_eq!(changes.settings.keys().collect::<Vec<_>>(), ["one"]);
        changes.forget("one");
        assert!(changes.settings.is_empty());
    }

    #[test]
    fn waiting_changes_stay_few_and_end_in_a_resync() {
        let mut waiting = Vec::new();
        let time = |frame: usize| json!({"kind": "time_changed", "cause": "time", "frame": frame});
        add(&mut waiting, time(1));
        add(&mut waiting, time(2));
        assert_eq!(waiting, [time(2)]);
        let item = |id: usize| json!({"kind": "item_added", "cause": "edit", "items": [id]});
        for id in 1..MOST_WAITING {
            add(&mut waiting, item(id));
        }
        assert_eq!(waiting.len(), MOST_WAITING);
        add(&mut waiting, item(0));
        assert_eq!(waiting, [json!({"kind": "resync", "cause": "edit"})]);
        add(&mut waiting, item(1));
        assert_eq!(waiting.len(), 1);
    }
}
