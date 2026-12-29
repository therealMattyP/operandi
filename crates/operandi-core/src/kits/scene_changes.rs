//! What changed since the last look, for kits that ask to be told
//! (`operandi.on`, docs/KITS.md "Hearing about changes").
//!
//! The app looks once a frame, and only while a kit listens. A look
//! compares the document with the one the last look kept, so however many
//! edits lie between two looks, they make one set of events. Copies of a
//! scene share their items (huge-scene D2b), so a look after no change
//! costs a few pointer compares, and one after an edit compares the items
//! that edit touched.
use crate::{Editor, Item, Mode, Scene};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Every kind `operandi.on` takes, sorted.
pub const KINDS: &[&str] = &[
    "action_center_changed",
    "channel_selection_changed",
    "falloff_changed",
    "history_changed",
    "item_added",
    "item_changed",
    "item_groups_changed",
    "item_removed",
    "layout_changed",
    "material_changed",
    "mode_changed",
    "node_selection_changed",
    "paint_changed",
    "playback",
    "preferences_changed",
    "render_finished",
    "render_started",
    "scene_loaded",
    "scene_saved",
    "selection_changed",
    "settings_changed",
    "shader_selection_changed",
    "snapping_changed",
    "symmetry_changed",
    "time_changed",
    "tool_changed",
    "tool_values",
    "vertex_maps_changed",
    "view_changed",
    "work_plane_changed",
];

/// What made the changes a look found, unless the caller knows better.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Edit,
    Undo,
    Redo,
    Load,
    Time,
}

impl Cause {
    pub fn name(self) -> &'static str {
        match self {
            Cause::Edit => "edit",
            Cause::Undo => "undo",
            Cause::Redo => "redo",
            Cause::Load => "load",
            Cause::Time => "time",
        }
    }
}

/// One change: its kind and what it carries.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub kind: &'static str,
    pub data: Value,
}

fn change(kind: &'static str, data: Value) -> Change {
    Change { kind, data }
}

/// The document as the last look found it.
pub struct Watcher {
    document: u64,
    scene: Scene,
    /// `Editor::history_mark` and the marks of the newest undo step.
    recorded: u64,
    step: Option<u64>,
    tool: Option<String>,
    values: Value,
    playing: bool,
}

/// The document's identity; two scenes never share one.
fn document(e: &mut Editor) -> u64 {
    if e.identities.epoch == 0 {
        // Without identities the scene still gets its other events.
        let _ = e.synchronize_identities();
    }
    e.identities.epoch
}

fn tool_and_values(e: &Editor) -> (Option<String>, Value) {
    let tool = crate::command_registry::state_query::tool_and_values(e);
    tool.map_or((None, Value::Null), |(name, values)| (Some(name), values))
}

impl Watcher {
    /// Starts from the document as it is: nothing in it is news.
    pub fn new(e: &mut Editor) -> Self {
        let (tool, values) = tool_and_values(e);
        Self {
            document: document(e),
            scene: e.scene.clone(),
            recorded: e.history_mark(),
            step: e.undo_step_mark(),
            tool,
            values,
            playing: e.anim.playing.is_some(),
        }
    }

    /// The changes since the last look, and what made them. `settled` is
    /// false while the person is dragging: a tool's values then wait, so
    /// one drag is one event.
    pub fn look(&mut self, e: &mut Editor, settled: bool) -> (Cause, Vec<Change>) {
        if document(e) != self.document {
            *self = Self::new(e);
            return (Cause::Load, vec![change("scene_loaded", json!({}))]);
        }
        let mut changes = Vec::new();
        let cause = self.scene_changes(e, &mut changes);
        self.tool_changes(e, settled, &mut changes);
        let playing = e.anim.playing.is_some();
        if playing != self.playing {
            self.playing = playing;
            changes.push(change("playback", json!({"playing": playing})));
        }
        (cause, changes)
    }

    fn tool_changes(&mut self, e: &Editor, settled: bool, changes: &mut Vec<Change>) {
        if e.session.active_task().is_none() && self.tool.is_none() {
            return;
        }
        let (tool, values) = tool_and_values(e);
        if tool != self.tool {
            changes.push(change(
                "tool_changed",
                json!({"tool": tool, "was": self.tool}),
            ));
            self.tool = tool;
            self.values = values;
        } else if settled && values != self.values {
            changes.push(change(
                "tool_values",
                json!({"tool": tool, "values": values}),
            ));
            self.values = values;
        }
    }

    fn scene_changes(&mut self, e: &Editor, changes: &mut Vec<Change>) -> Cause {
        let moved_in_time = e.scene.time.current != self.scene.time.current;
        if moved_in_time {
            let frame = e.scene.time.rate.frame_at(e.scene.time.current);
            changes.push(change("time_changed", json!({"frame": frame})));
            self.scene.time.current = e.scene.time.current;
        }
        let step = e.undo_step_mark();
        let recorded = e.history_mark();
        let cause = if recorded != self.recorded || step == self.step {
            Cause::Edit
        } else if step > self.step {
            Cause::Redo
        } else {
            Cause::Undo
        };
        let stepped = (recorded, step) != (self.recorded, self.step);
        // While a drag or a tool is open its preview isn't the document's
        // yet; the steps it has recorded are.
        let now = if e.kit_gesture_open() {
            match e.history.undo.last() {
                Some(last) if stepped => &last.after,
                _ => return if moved_in_time { Cause::Time } else { cause },
            }
        } else {
            &e.scene
        };
        (self.recorded, self.step) = (recorded, step);
        if moved_in_time && !stepped {
            // Everything animated moved with it, which isn't an edit.
            self.scene = now.clone();
            return Cause::Time;
        }
        differences(&self.scene, now, changes);
        self.scene = now.clone();
        self.scene.time.current = e.scene.time.current;
        cause
    }
}

fn differences(before: &Scene, after: &Scene, changes: &mut Vec<Change>) {
    let (old, new) = (&before.selection, &after.selection);
    if old.mode != new.mode {
        let name = |m: Mode| crate::command_registry::selection_query::mode_name(m);
        changes.push(change(
            "mode_changed",
            json!({"mode": name(new.mode), "was": name(old.mode)}),
        ));
    }
    if old != new {
        changes.push(change("selection_changed", json!({})));
    }
    item_differences(before, after, changes);
    material_differences(before, after, changes);
}

fn in_step<'a>(mut pairs: impl Iterator<Item = (&'a Item, &'a Item)>) -> bool {
    pairs.all(|(old, new)| old.id == new.id)
}

/// The items one command touched, before and after it, so that a look at
/// a small edit of a huge scene costs what the edit does. `None` when the
/// lists don't know, or items came, went or moved: compare them all.
fn touched_items<'a>(before: &'a Scene, after: &'a Scene) -> Option<Vec<(&'a Item, &'a Item)>> {
    let touched = after.items.may_differ(&before.items)?;
    if before.items.len() != after.items.len() {
        return None;
    }
    let pairs: Option<Vec<_>> = touched
        .iter()
        .map(|&i| Some((before.items.get(i as usize)?, after.items.get(i as usize)?)))
        .collect();
    pairs.filter(|pairs| in_step(pairs.iter().copied()))
}

fn item_differences(before: &Scene, after: &Scene, changes: &mut Vec<Change>) {
    let mut changed: BTreeMap<u64, BTreeSet<&'static str>> = BTreeMap::new();
    let mut added = Vec::new();
    let mut removed = Vec::new();
    if before.items.stamp() != after.items.stamp() {
        let mut compare = |old: &Item, new: &Item| {
            let parts = changed_parts(old, new);
            if !parts.is_empty() {
                changed.entry(new.id).or_default().extend(parts);
            }
        };
        if let Some(pairs) = touched_items(before, after) {
            for (old, new) in pairs {
                compare(old, new);
            }
        } else if in_step(before.items.iter().zip(after.items.iter()))
            && before.items.len() == after.items.len()
        {
            for (old, new) in before.items.iter().zip(after.items.iter()) {
                compare(old, new);
            }
        } else {
            let mut left: HashMap<u64, &Item> = before.items.iter().map(|i| (i.id, i)).collect();
            for new in after.items.iter() {
                match left.remove(&new.id) {
                    Some(old) => compare(old, new),
                    None => added.push(new.id),
                }
            }
            removed.extend(left.into_keys());
            removed.sort_unstable();
        }
    }
    for item in items_with_other_keys(before, after) {
        if after.item(item).is_some() && !added.contains(&item) {
            changed.entry(item).or_default().insert("keys");
        }
    }
    if !removed.is_empty() {
        changes.push(change("item_removed", json!({"items": removed})));
    }
    if !added.is_empty() {
        changes.push(change("item_added", json!({"items": added})));
    }
    if !changed.is_empty() {
        let items: Vec<Value> = changed
            .iter()
            .map(|(id, what)| json!({"id": id, "what": what}))
            .collect();
        changes.push(change("item_changed", json!({"items": items})));
    }
}

/// Which parts of an item differ. "channels" is every setting that has no
/// word of its own.
fn changed_parts(old: &Item, new: &Item) -> Vec<&'static str> {
    if Item::same(old, new) {
        return Vec::new();
    }
    let mut parts = Vec::new();
    if old.name != new.name {
        parts.push("name");
    }
    if (old.visible, old.hides_children) != (new.visible, new.hides_children) {
        parts.push("visibility");
    }
    if old.transform != new.transform || old.transform_stack != new.transform_stack {
        parts.push("transform");
    }
    if old.parent != new.parent {
        parts.push("hierarchy");
    }
    if old.mesh != new.mesh {
        parts.push("mesh");
    }
    // The old item with every part named above taken from the new one:
    // what still differs is a setting, also one added after this was
    // written.
    let mut rest = old.clone();
    rest.name.clone_from(&new.name);
    rest.visible = new.visible;
    rest.hides_children = new.hides_children;
    rest.transform = new.transform.clone();
    rest.transform_stack.clone_from(&new.transform_stack);
    rest.parent = new.parent;
    rest.mesh = new.mesh.clone();
    if rest != *new {
        parts.push("channels");
    }
    parts
}

/// The items whose keyframes or other channel animation differ.
fn items_with_other_keys(before: &Scene, after: &Scene) -> BTreeSet<u64> {
    if before.animation == after.animation {
        return BTreeSet::new();
    }
    let (old, new) = (&before.animation.channels, &after.animation.channels);
    let gone = old.keys().filter(|key| !new.contains_key(key));
    new.iter()
        .filter(|(key, channel)| old.get(key) != Some(channel))
        .map(|(key, _)| key)
        .chain(gone)
        .map(|key| key.item)
        .collect()
}

/// Shader Tree layers by id, and materials by their polygon tag.
fn material_differences(before: &Scene, after: &Scene, changes: &mut Vec<Change>) {
    let mut layers = BTreeSet::new();
    let (old, new) = (&before.shader_tree, &after.shader_tree);
    let tree_changed = old != new;
    if tree_changed {
        let left: HashMap<_, _> = old.nodes.iter().map(|n| (n.id, n)).collect();
        let kept: BTreeSet<_> = new.nodes.iter().map(|n| n.id).collect();
        layers.extend(
            new.nodes
                .iter()
                .filter(|n| left.get(&n.id) != Some(n))
                .map(|n| n.id),
        );
        layers.extend(left.into_keys().filter(|id| !kept.contains(id)));
        layers.extend(
            new.outputs
                .iter()
                .filter(|(id, output)| old.outputs.get(id) != Some(output))
                .map(|(id, _)| *id),
        );
    }
    let mut materials = BTreeSet::new();
    let (old, new) = (&before.materials, &after.materials);
    if old != new {
        materials.extend(
            new.iter()
                .filter(|(k, v)| old.get(*k) != Some(v))
                .map(|(k, _)| k),
        );
        materials.extend(old.keys().filter(|k| !new.contains_key(*k)));
    }
    if tree_changed || !materials.is_empty() {
        changes.push(change(
            "material_changed",
            json!({"layers": layers, "materials": materials}),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, time_tick::Tick};

    fn kinds(found: &(Cause, Vec<Change>)) -> Vec<&'static str> {
        found.1.iter().map(|c| c.kind).collect()
    }

    fn find<'a>(found: &'a (Cause, Vec<Change>), kind: &str) -> &'a Value {
        let all = &found.1;
        &all.iter()
            .find(|c| c.kind == kind)
            .unwrap_or_else(|| panic!("no {kind}: {all:?}"))
            .data
    }

    #[test]
    fn an_added_item_its_undo_and_redo_each_name_their_cause() {
        let mut e = Editor::default();
        let mut w = Watcher::new(&mut e);
        assert_eq!(w.look(&mut e, true), (Cause::Edit, vec![]));
        e.dispatch(Command::NewMesh).unwrap();
        let id = e.scene.active().unwrap().id;
        let found = w.look(&mut e, true);
        assert_eq!(found.0, Cause::Edit);
        assert_eq!(find(&found, "item_added"), &json!({"items": [id]}));
        assert!(w.look(&mut e, true).1.is_empty(), "told once");
        e.dispatch(Command::Undo).unwrap();
        let found = w.look(&mut e, true);
        assert_eq!(found.0, Cause::Undo);
        assert_eq!(find(&found, "item_removed"), &json!({"items": [id]}));
        e.dispatch(Command::Redo).unwrap();
        let found = w.look(&mut e, true);
        assert_eq!(found.0, Cause::Redo);
        assert_eq!(find(&found, "item_added"), &json!({"items": [id]}));
    }

    #[test]
    fn a_changed_item_says_which_part_changed() {
        let mut e = Editor::default();
        e.dispatch(Command::NewMesh).unwrap();
        e.dispatch(Command::NewMesh).unwrap();
        let first = e.scene.items[0].id;
        type Edit = fn(&mut Item);
        let cases: [(&str, Edit); 6] = [
            ("name", |i| i.name = "Renamed".into()),
            ("visibility", |i| i.visible = false),
            ("transform", |i| i.transform.translation.x = 2.0),
            ("hierarchy", |i| i.parent = Some(i.id + 1)),
            ("mesh", |i| i.mesh.vertices.push(glam::DVec3::ONE)),
            ("channels", |i| {
                i.common.assembly.lock = crate::item_common::Choice::Yes
            }),
        ];
        for (what, edit) in cases {
            let mut w = Watcher::new(&mut e);
            edit(&mut e.scene.items[0]);
            let found = w.look(&mut e, true);
            assert_eq!(kinds(&found), ["item_changed"], "{what}");
            let expected = json!({"items": [{"id": first, "what": [what]}]});
            assert_eq!(find(&found, "item_changed"), &expected);
        }
    }

    /// One command names the items it touched; two between looks, or an
    /// item added, removed or moved in the list, compare them all. The
    /// answer is the same.
    #[test]
    fn a_look_from_the_touched_items_finds_what_a_full_one_does() {
        let mut e = Editor::default();
        for _ in 0..4 {
            e.dispatch(Command::NewMesh).unwrap();
        }
        let ids: Vec<u64> = e.scene.items.iter().map(|i| i.id).collect();
        let mv = |e: &mut Editor, item: u64, x: f64| {
            let mut transform = e.scene.item(item).unwrap().transform.clone();
            transform.translation.x = x;
            e.dispatch(Command::ItemTransform { item, transform })
                .unwrap();
        };
        let moved = |id: u64| json!({"id": id, "what": ["transform"]});
        let mut w = Watcher::new(&mut e);
        let before = e.scene.clone();
        mv(&mut e, ids[1], 2.);
        let touched = touched_items(&before, &e.scene).expect("the command left a trail");
        assert!(touched.len() < ids.len());
        let found = w.look(&mut e, true);
        assert_eq!(
            find(&found, "item_changed"),
            &json!({"items": [moved(ids[1])]})
        );
        e.dispatch(Command::Undo).unwrap();
        let found = w.look(&mut e, true);
        assert_eq!(
            find(&found, "item_changed"),
            &json!({"items": [moved(ids[1])]})
        );
        let before = e.scene.clone();
        mv(&mut e, ids[2], 3.);
        mv(&mut e, ids[0], 4.);
        assert!(touched_items(&before, &e.scene).is_none());
        let found = w.look(&mut e, true);
        assert_eq!(
            find(&found, "item_changed"),
            &json!({"items": [moved(ids[0]), moved(ids[2])]})
        );
        let before = e.scene.clone();
        e.scene.items.rebase();
        e.scene.items[0] = before.items[1].clone();
        e.scene.items[1] = before.items[0].clone();
        assert!(
            touched_items(&before, &e.scene).is_none(),
            "moved in the list"
        );
    }

    #[test]
    fn moving_in_time_is_not_an_edit_of_what_is_animated() {
        let mut e = Editor::default();
        e.dispatch(Command::NewMesh).unwrap();
        let mut w = Watcher::new(&mut e);
        e.set_current_time(Tick::from_seconds(1.0), false).unwrap();
        // What posing an animated item does.
        e.scene.items[0].transform.translation.x = 3.0;
        let found = w.look(&mut e, true);
        assert_eq!(
            (found.0, kinds(&found)),
            (Cause::Time, vec!["time_changed"])
        );
        assert!(w.look(&mut e, true).1.is_empty());
    }

    #[test]
    fn another_scene_is_one_event_and_a_fresh_start() {
        let mut e = Editor::default();
        e.dispatch(Command::NewMesh).unwrap();
        let mut w = Watcher::new(&mut e);
        e = Editor::default();
        let found = w.look(&mut e, true);
        assert_eq!(
            (found.0, kinds(&found)),
            (Cause::Load, vec!["scene_loaded"])
        );
        assert!(w.look(&mut e, true).1.is_empty());
    }

    #[test]
    fn a_tool_reports_opening_its_settled_values_and_closing() {
        let mut e = Editor::default();
        crate::command_line::run_line(&mut e, "mesh.new")
            .unwrap()
            .unwrap();
        let mut w = Watcher::new(&mut e);
        e.dispatch(Command::ArmCone).unwrap();
        let found = w.look(&mut e, true);
        assert_eq!(
            find(&found, "tool_changed"),
            &json!({"tool": "Cone", "was": null})
        );
        let mut p = e.session.cone.as_ref().unwrap().requested.clone();
        p.sides += 3;
        let sides = p.sides;
        e.dispatch(Command::ConfigureCone(p)).unwrap();
        assert!(!kinds(&w.look(&mut e, false)).contains(&"tool_values"));
        let found = w.look(&mut e, true);
        assert_eq!(find(&found, "tool_values")["values"]["sides"], json!(sides));
        // The preview is not in the document until the tool is dropped.
        assert!(!kinds(&found).contains(&"item_changed"));
        e.dispatch(Command::Drop).unwrap();
        let found = w.look(&mut e, true);
        assert_eq!(
            find(&found, "tool_changed"),
            &json!({"tool": null, "was": "Cone"})
        );
        assert!(kinds(&found).contains(&"item_changed"), "{found:?}");
    }

    #[test]
    fn materials_and_the_selection_mode_have_their_own_events() {
        let mut e = Editor::default();
        let mut w = Watcher::new(&mut e);
        e.scene.materials.insert("Paint".into(), Default::default());
        let found = w.look(&mut e, true);
        assert_eq!(
            find(&found, "material_changed")["materials"],
            json!(["Paint"])
        );
        e.scene.selection.mode = Mode::Edge;
        let found = w.look(&mut e, true);
        assert_eq!(find(&found, "mode_changed")["mode"], json!("edge"));
        assert!(kinds(&found).contains(&"selection_changed"));
    }

    #[test]
    fn the_kinds_are_sorted() {
        assert!(KINDS.is_sorted());
    }

    /// What a listening kit costs a frame in a scene of 100,000 items:
    /// `cargo test --release -p operandi-core --lib -- --ignored --nocapture look_speed_probe`
    #[test]
    #[ignore = "speed probe"]
    fn look_speed_probe() {
        const ITEMS: u64 = 100_000;
        const LOOKS: usize = 101;
        let mut e = Editor::default();
        e.dispatch(Command::NewMesh).unwrap();
        let first = e.scene.active().unwrap().clone();
        let next = e.scene.next_id;
        for id in next..next + ITEMS - 1 {
            let mut item = first.clone();
            item.id = id;
            e.scene.items.push(item);
        }
        e.scene.next_id = next + ITEMS;
        e.dispatch(Command::Mode(Mode::Item)).unwrap();
        let mut w = Watcher::new(&mut e);
        let mut middle = |what: &str, step: &mut dyn FnMut(&mut Editor, usize)| {
            let mut times: Vec<f64> = (0..LOOKS)
                .map(|i| {
                    step(&mut e, i);
                    let at = std::time::Instant::now();
                    std::hint::black_box(w.look(&mut e, true));
                    at.elapsed().as_secs_f64() * 1000.
                })
                .collect();
            times.sort_by(f64::total_cmp);
            let (mid, most) = (times[LOOKS / 2], times[LOOKS - 1]);
            println!("LOOK {what}: middle {mid:.4} ms, most {most:.4} ms");
        };
        middle("idle", &mut |_, _| {});
        middle("after moving one item", &mut |e, i| {
            let mut transform = first.transform.clone();
            transform.translation.x = i as f64 + 1.;
            let item = first.id;
            e.dispatch(Command::ItemTransform { item, transform })
                .unwrap();
        });
        middle("after undoing it", &mut |e, _| {
            e.dispatch(Command::Undo).unwrap();
        });
        middle("while dragging an item with Move", &mut |e, i| {
            if i == 0 {
                e.dispatch(Command::Activate(crate::Tool::Move)).unwrap();
            }
            let mut p = e.session.live.as_ref().unwrap().params.clone();
            p.delta.x = i as f64 + 1.;
            e.dispatch(Command::Preview(p)).unwrap();
        });
    }
}
