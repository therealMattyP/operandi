//! LXO import of actors and their actions (spec actors-actions-2026-12-28,
//! AF-01..08) into Operandi's (`anim/actors/`).
//!
//! - An actor is a `group` item tagged `GTYP=actor`. Its members are its
//!   item links and, for single channels, its `chanGroups` channel links
//!   (as channel sets, LCS-04); its actions are the `actionclip` items it
//!   links to (AF-01).
//! - An action's values are the scene-kind layer its clip's `ACPA` tag
//!   names (AF-02), but for the placeholders it lists (AF-05).
//! - The action that plays is the one the edit layer builds on before the
//!   scene layer (AF-03). The current actor is the scene item's
//!   `currentGroups` link (AF-01).
//! - Item records hold what played when the file was saved, so the values
//!   under the actions come from the setup layer (AF-09).
//! - Straight or stepped is marked on each channel's record, over ordinary
//!   keys (AF-07). When every keyed channel of an action has the same mark
//!   it becomes the action's Interpolation and the keys stay as they are;
//!   when they differ, each marked channel's keys are made straight or
//!   stepped.
//! - A pose is an `actionpose` item; its values are the setup-kind layer its
//!   `ACPA` tag names (AF-02, AF-11). The file doesn't say which was
//!   active, so the last one is.
//! - An action's layers are the scene-kind layers its `ACTL` names; what
//!   each is like is in its `ALYR`, and its mask is one more layer, which
//!   lists the masked channels (AF-04).
//! - A driven action's clip has a `state` channel and its drivers as
//!   percentage user channels, keyed in the scene layer (AF-06).
//! - Onion skinning is `osk*` channels on the actor's group (AF-12), and the
//!   markers it can use are the group's and its clips' `TMRK` (AF-13).
use super::Report;
use super::actions::{Layer, Record};
use super::anim_import::{keyable, layer_number, target};
use super::envelope::{self, Interpolation};
use super::morph_influence_import::{self, MorphOps};
use super::phase1::{Extras, RawItem, Value, scene_kind};
use super::render_pass_import::{PASS_KIND, linked_items, pass_layers};
use super::rig_import::Pieces;
use super::user_channels::user_type;
use crate::Scene;
use crate::actors::{self, Action, Actor, Driven, Held, MAX_NAME, Mask, Pose};
use crate::anim::actors::onion::{MOST_STEPS, OnionSkin, SkinItems, SkinMode};
use crate::anim::curve_mix::LayerKind;
use crate::anim_curve::{Curve, PlayAs};
use crate::animation::{self, AnimChannel, ChannelKey, Marker};
use crate::rig::{UserChannel, UserType};
use crate::time_tick::Tick;
use std::collections::{BTreeMap, BTreeSet};

/// The group tag value that marks an actor.
const ACTOR_TYPE: &str = "actor";
/// The item type of a pose.
const POSE_KIND: &str = "actionpose";
/// The graph a group's single channels are linked on (LCS-04).
const CHANNEL_GRAPH: &str = "chanGroups";
/// The graph a group's items are linked on (LCS-11).
const ITEM_GRAPH: &str = "itemGroups";
/// The scene item's link to the current group of each kind (LCS-12).
const CURRENT_GRAPH: &str = "currentGroups";
/// AF-05: in a record's type word, a channel the action doesn't hold.
const PLACEHOLDER: u16 = 0x20;
/// AF-04: what a layer's flags say; bit 1 is always set.
const ACTIVE: u32 = 2;
const LOCK: u32 = 4;
const MUTE: u32 = 8;
const SOLO: u32 = 16;
/// The tag naming an action's layer (AF-02).
const LAYER_TAG: &str = "ACPA";
/// The channel only a driven action's clip has (AF-06).
const DRIVEN_STATE: &str = "state";
/// AF-06: what its value says; it adds up.
const DRIVEN_ON: u32 = 1;
const ALL_DISABLED: u32 = 2;

/// AF-12: the channel every group with onion skinning has.
const ONION_MODE: &str = "oskMode";

/// AF-01: a `group` item whose `GTYP` tag is `actor`.
pub(super) fn is_actor(i: &RawItem) -> bool {
    i.kind == "group" && i.tags.get("GTYP").map(String::as_str) == Some(ACTOR_TYPE)
}

/// What the file has that the scene doesn't get, for the report.
#[derive(Default)]
struct Left {
    /// Members and values with no Operandi channel.
    channels: usize,
    /// Members that aren't items Operandi has.
    items: usize,
    without_values: usize,
    /// Layers an action names that the file doesn't have.
    layers: usize,
}

/// The file as the actors read it.
struct File<'a> {
    items: &'a BTreeMap<u32, RawItem>,
    extras: &'a Extras,
    pieces: &'a Pieces,
    morphs: &'a MorphOps,
    layers: Vec<(&'a str, &'a Layer)>,
}

impl File<'_> {
    /// The layer numbered `id`, and its name.
    fn numbered(&self, id: u32) -> Option<(&str, &Layer)> {
        self.layers.iter().find(|(_, l)| l.id == id).copied()
    }

    /// The Operandi channel `name` of file item `item` is, if it has one.
    fn channel(&self, scene: &Scene, item: u32, name: &str) -> Option<ChannelKey> {
        morph_influence_import::channel(self.morphs, item, name)
            .or_else(|| target(self.items, Some(self.pieces), item, name))
            .filter(|k| animation::read(scene, k).is_some() && keyable(scene, k))
    }

    /// What `key`, the file's `name` of `item`, is with no action playing:
    /// the scene layer's own value, else the setup value, else its default
    /// (AF-09).
    fn base(&self, scene: &Scene, item: u32, name: &str, key: &ChannelKey) -> f64 {
        let a = &self.extras.actions;
        let at_scene = a.scene.records.get(&item).and_then(|m| m.get(name));
        let own = at_scene.is_some_and(|r| r.envelope.is_none() && r.ty & PLACEHOLDER == 0);
        let scene_value = own.then(|| layer_number(&a.scene, item, name)).flatten();
        scene_value
            .or_else(|| layer_number(&a.setup, item, name))
            .unwrap_or_else(|| animation::default_value(scene, key))
    }
}

/// `name` cut to [`MAX_NAME`] bytes on a character boundary, with a stand-in
/// for an empty one.
fn shown_name(raw: &RawItem, empty: &str) -> String {
    let label = raw.label();
    if label.trim().is_empty() {
        return empty.to_owned();
    }
    label[..label.floor_char_boundary(MAX_NAME)].to_owned()
}

/// AF-05: whether the action holds the record's channel.
fn holds(r: &Record) -> bool {
    r.envelope.is_some() || r.ty & PLACEHOLDER == 0
}

/// The one mark every keyed record of `layer` has (AF-07); `None` when they
/// differ.
fn common_mark(layer: &Layer) -> Option<PlayAs> {
    let records = layer.records.values().flat_map(|m| m.values());
    let mut marks = records
        .filter(|r| r.envelope.is_some())
        .map(|r| Interpolation::of_type(r.ty));
    let first = marks.next().unwrap_or_default();
    marks.all(|m| m == first).then_some(match first {
        Interpolation::Curve => PlayAs::Curve,
        Interpolation::Linear => PlayAs::Linear,
        Interpolation::Stepped => PlayAs::Stepped,
    })
}

/// The file's actors, in file order, and the setup values of the channels
/// their actions hold.
struct Read {
    actors: Vec<Actor>,
    /// Actor ids by group item.
    ids: BTreeMap<u32, u64>,
    base: BTreeMap<ChannelKey, f64>,
    /// The driven actions' drivers and their keys.
    drivers: Vec<(UserChannel, Option<Curve>)>,
    /// The actors' and actions' time markers: whose, start and end.
    markers: Vec<(u64, [f64; 2])>,
}

/// One action's values (AF-05, AF-07).
fn values(
    scene: &Scene,
    file: &File<'_>,
    actor: &Actor,
    layer: &Layer,
    out: &mut Read,
    left: &mut Left,
) -> (PlayAs, BTreeMap<ChannelKey, Held>) {
    // A layer of an action has no Interpolation (AL-22): a mark on it goes
    // into the keys.
    let common = common_mark(layer).filter(|_| layer.over.is_none());
    let mut held = BTreeMap::new();
    for (&item, records) in &layer.records {
        for (name, r) in records.iter().filter(|(_, r)| holds(r)) {
            let key = file.channel(scene, item, name).filter(|k| actor.has(k));
            let value = match (r.envelope, &r.value) {
                (Some(e), _) => {
                    let mark = match common {
                        Some(_) => Interpolation::Curve,
                        None => Interpolation::of_type(r.ty),
                    };
                    let env = file.extras.envelopes.get(&e);
                    env.map(|env| Held::Keys(envelope::to_curve(env, mark, scene.time.rate).0))
                }
                (None, Some(Value::Number(n))) => Some(Held::Plain(*n)),
                (None, _) => None,
            };
            let (Some(key), Some(value)) = (key, value) else {
                left.channels += 1;
                continue;
            };
            let base = file.base(scene, item, name, &key);
            out.base.insert(key.clone(), base);
            held.insert(key, value);
        }
    }
    (common.unwrap_or_default(), held)
}

/// AF-04: the layers of the action read from `raw`, the lowest first.
fn layers(
    scene: &Scene,
    file: &File<'_>,
    actor: &Actor,
    (raw, action): (&Layer, &mut Action),
    take_id: &mut impl FnMut() -> u64,
    (out, left): (&mut Read, &mut Left),
) {
    let Some(laid) = &raw.laid else {
        return;
    };
    action.layers_off = !laid.on;
    for &number in laid.layers.iter().rev() {
        let found = file.numbered(number);
        let Some((name, layer, over)) = found.and_then(|(n, l)| Some((n, l, l.over?))) else {
            left.layers += 1;
            continue;
        };
        let id = take_id();
        let mask = over.mask.map(|number| Mask {
            items: BTreeSet::new(),
            channels: file.numbered(number).map_or_else(BTreeSet::new, |(_, l)| {
                let listed = l.listed.iter();
                listed
                    .filter_map(|(item, name)| file.channel(scene, *item, name))
                    .filter(|k| actor.has(k))
                    .collect()
            }),
        });
        action.layers.push(actors::Layer {
            id,
            name: match name.trim() {
                "" => "Layer".to_owned(),
                _ => name[..name.floor_char_boundary(MAX_NAME)].to_owned(),
            },
            kind: match over.replaces {
                true => LayerKind::Override,
                false => LayerKind::Additive,
            },
            muted: over.flags & MUTE != 0,
            locked: over.flags & LOCK != 0,
            mask,
            values: values(scene, file, actor, layer, out, left).1,
        });
        if over.flags & ACTIVE != 0 {
            action.active_layer = Some(id);
        }
        if over.flags & SOLO != 0 {
            action.solo = Some(id);
        }
    }
    let lowest = action.layers.first().map(|l| l.id);
    action.active_layer = action.active_layer.or(lowest);
}

/// One pose's values (AF-11). Text channels aren't animation.
fn pose_values(
    scene: &Scene,
    file: &File<'_>,
    actor: &Actor,
    raw: &RawItem,
    left: &mut Left,
) -> BTreeMap<ChannelKey, f64> {
    let named = raw.tags.get(LAYER_TAG);
    let mut poses = file.extras.actions.poses.iter();
    let Some(pose) = poses.find(|p| Some(&p.name) == named) else {
        left.without_values += 1;
        return BTreeMap::new();
    };
    let mut out = BTreeMap::new();
    for (&item, records) in &pose.layer.records {
        for (name, r) in records {
            let Some(Value::Number(v)) = r.value else {
                continue;
            };
            let key = file.channel(scene, item, name);
            match key.filter(|k| actor.has(k)) {
                Some(k) => {
                    out.insert(k, v);
                }
                None => left.channels += 1,
            }
        }
    }
    out
}

/// The actor's members (AF-01).
fn members(scene: &Scene, file: &File<'_>, raw: &RawItem, actor: &mut Actor, left: &mut Left) {
    for (_, to, _) in raw.links.iter().filter(|(g, _, _)| g == ITEM_GRAPH) {
        let Some(member) = file.items.get(to) else {
            continue;
        };
        let id = match file.pieces.get(to).and_then(|l| l.first()) {
            Some((id, _)) => *id,
            None => u64::from(*to) + 1,
        };
        let ours = scene_kind(&member.kind) || file.pieces.contains_key(to);
        if ours && scene.owns_channels(id) {
            actor.items.insert(id);
        } else if member.kind != PASS_KIND && member.kind != POSE_KIND {
            left.items += 1;
        }
    }
    let links = file.extras.clinks.iter();
    for l in links.filter(|l| l.from == raw.id && l.graph == CHANNEL_GRAPH) {
        match file.channel(scene, l.to, &l.to_channel) {
            Some(k) => {
                actor.channels.insert(k);
            }
            None => left.channels += 1,
        }
    }
}

/// AF-06: the drivers of `clip`, action `id`, go to `out`. Returns its
/// state; `None` when it isn't a driven action.
fn driving(scene: &Scene, file: &File<'_>, clip: &RawItem, id: u64, out: &mut Read) -> Option<u32> {
    let state = match clip.channels.get(DRIVEN_STATE)? {
        Value::Number(n) => *n as u32,
        _ => DRIVEN_ON,
    };
    let keyed = file.extras.actions.scene.records.get(&clip.id);
    let drivers = clip.user.iter();
    for def in drivers.filter(|d| user_type(&d.ty) == Some(UserType::Percentage)) {
        let record = keyed.and_then(|m| m.get(&def.name));
        let envelope = record.and_then(|r| {
            let env = file.extras.envelopes.get(&r.envelope?)?;
            Some((env, Interpolation::of_type(r.ty)))
        });
        let curve = envelope.map(|(env, mark)| envelope::to_curve(env, mark, scene.time.rate).0);
        out.drivers
            .push((actors::driver(id, def.name.clone()), curve));
    }
    Some(state)
}

/// AF-12: the group's onion skinning; `None` when it has none. What the
/// file leaves out, or has out of range, is as in a new one.
fn onion(raw: &RawItem) -> Option<OnionSkin> {
    let mode = word(raw, ONION_MODE)?;
    let start = OnionSkin::default();
    let number = |name: &str| match raw.channels.get(name) {
        Some(Value::Number(n)) if n.is_finite() => Some(*n),
        _ => None,
    };
    let flag = |name, start| number(name).map_or(start, |n| n != 0.);
    let share = |name: &str, start| number(name).map_or(start, |n| n.clamp(0., 1.));
    let steps = |name, start| {
        let most = f64::from(MOST_STEPS);
        number(name).map_or(start, |n| n.round().clamp(0., most) as u32)
    };
    let color = |name: &str, start: [f64; 3]| {
        let [r, g, b] = start;
        let part = |part, start| share(&format!("{name}.{part}"), start);
        [part("R", r), part("G", g), part("B", b)]
    };
    let items = |name, start| match word(raw, name) {
        Some("sel") => SkinItems::Selected,
        Some("all") => SkinItems::All,
        // The one choice that is left.
        Some(_) => SkinItems::None,
        None => start,
    };
    let modes = SkinMode::NAMES.iter().find(|n| n.0 == mode);
    let step = number("oskStep").map(|n| n.round().clamp(1., f64::from(u32::MAX)) as u32);
    Some(OnionSkin {
        enabled: flag("oskEnable", start.enabled),
        mode: modes.map_or(start.mode, |n| n.1),
        before: steps("oskPre", start.before),
        after: steps("oskPost", start.after),
        frame_step: step.unwrap_or(start.frame_step),
        color_before: color("oskColorPre", start.color_before),
        color_after: color("oskColorPost", start.color_after),
        alpha: share("oskAlpha", start.alpha),
        alpha_step: share("oskAlphaStep", start.alpha_step),
        grey_step: share("oskDesatStep", start.grey_step),
        meshes: items("oskModeMeshes", start.meshes),
        locators: items("oskModeLocators", start.locators),
        lazy: flag("oskLazyUpdate", start.lazy),
    })
}

/// The text channel `name` of `raw`.
fn word<'a>(raw: &'a RawItem, name: &str) -> Option<&'a str> {
    match raw.channels.get(name)? {
        Value::Text(t) => Some(t),
        Value::Number(_) => None,
    }
}

/// AF-13: the markers read, on the frames nearest to them.
fn add_markers(scene: &mut Scene, markers: Vec<(u64, [f64; 2])>) {
    let rate = scene.time.rate;
    let list = &mut scene.animation.markers;
    let mut id = list.iter().map(|m| m.id).max().unwrap_or(0);
    for (owner, times) in markers {
        let [from, to] = times.map(|t| animation::nearest_frame(rate, Tick::from_seconds(t)));
        id += 1;
        let mut marker = Marker::plain(id, from, Some(owner));
        marker.length = (to - from).max(Tick::ZERO);
        list.push(marker);
    }
}

/// One actor with its actions.
fn actor(
    scene: &Scene,
    file: &File<'_>,
    raw: &RawItem,
    take_id: &mut impl FnMut() -> u64,
    out: &mut Read,
    left: &mut Left,
) -> Actor {
    let mut actor = Actor {
        id: take_id(),
        name: shown_name(raw, "Actor"),
        items: BTreeSet::new(),
        channels: BTreeSet::new(),
        actions: Vec::new(),
        active: None,
        poses: Vec::new(),
        active_pose: None,
        driving_off: false,
        onion: onion(raw),
    };
    out.markers
        .extend(raw.markers.iter().map(|m| (actor.id, *m)));
    members(scene, file, raw, &mut actor, left);
    let edit = &file.extras.actions.edit;
    let scene_layer = file.extras.actions.scene.id;
    let playing: Vec<u32> = edit
        .parents
        .iter()
        .copied()
        .take_while(|id| *id != scene_layer)
        .collect();
    for clip in linked_items(file.items, raw, PASS_KIND) {
        let id = take_id();
        let mut action = Action::new(id, shown_name(clip, "Action"));
        let named = clip.tags.get(LAYER_TAG);
        let layer = file
            .layers
            .iter()
            .find(|(n, _)| Some(*n) == named.map(String::as_str));
        match layer {
            Some((_, layer)) => {
                (action.interpolation, action.values) =
                    values(scene, file, &actor, layer, out, left);
                layers(
                    scene,
                    file,
                    &actor,
                    (layer, &mut action),
                    take_id,
                    (out, left),
                );
                if playing.contains(&layer.id) && actor.active.is_none() {
                    actor.active = Some(id);
                }
            }
            None => left.without_values += 1,
        }
        out.markers.extend(clip.markers.iter().map(|m| (id, *m)));
        if let Some(state) = driving(scene, file, clip, id, out) {
            action.driven = Some(Driven {
                off: state & DRIVEN_ON == 0,
            });
            actor.driving_off |= state & ALL_DISABLED != 0;
        }
        actor.actions.push(action);
    }
    for pose in linked_items(file.items, raw, POSE_KIND) {
        let id = take_id();
        let values = pose_values(scene, file, &actor, pose, left);
        let name = shown_name(pose, "Pose");
        actor.poses.push(Pose { id, name, values });
        actor.active_pose = Some(id);
    }
    actor
}

/// Reads the file's actors into `scene.animation.actors`, playing what the
/// file played. The scene level's keys are already in.
pub(super) fn apply(
    scene: &mut Scene,
    items: &BTreeMap<u32, RawItem>,
    extras: &Extras,
    pieces: &Pieces,
    morphs: &MorphOps,
    report: &mut Report,
) {
    let mut found: Vec<&RawItem> = items.values().filter(|i| is_actor(i)).collect();
    if found.is_empty() {
        return;
    }
    found.sort_by_key(|i| i.order);
    let file = File {
        items,
        extras,
        pieces,
        morphs,
        layers: pass_layers(extras),
    };
    let mut left = Left::default();
    let mut read = Read {
        actors: Vec::new(),
        ids: BTreeMap::new(),
        base: BTreeMap::new(),
        drivers: Vec::new(),
        markers: Vec::new(),
    };
    let mut next = scene.next_id;
    let mut take_id = || {
        next += 1;
        next - 1
    };
    for raw in found {
        let made = actor(scene, &file, raw, &mut take_id, &mut read, &mut left);
        read.ids.insert(raw.id, made.id);
        read.actors.push(made);
    }
    scene.next_id = next;
    // The item records can hold what the active action shows; without it
    // the channel goes back to its base value.
    for (key, value) in read.base {
        if !scene.animation.channels.contains_key(&key) {
            // Checked readable when it was read.
            let _ = animation::write(scene, &key, value);
        }
    }
    let (count, actions) = (
        read.actors.len(),
        read.actors.iter().map(|a| a.actions.len()).sum::<usize>(),
    );
    let current = items.values().find(|i| i.kind == "scene").and_then(|s| {
        let links = s.links.iter().filter(|(g, _, _)| g == CURRENT_GRAPH);
        links
            .filter_map(|(_, t, _)| read.ids.get(t).copied())
            .next()
    });
    for (driver, curve) in read.drivers {
        if let Some(curve) = curve {
            let key = ChannelKey::new(driver.item, &driver.name);
            let channel = AnimChannel { curve, rest: 0. };
            scene.animation.channels.insert(key, channel);
        }
        scene.animation.rig.user.push(driver);
    }
    actors::bring_in(scene, read.actors, current);
    add_markers(scene, read.markers);
    report
        .notes
        .push(format!("{count} actors imported with {actions} actions"));
    for (what, n) in [
        (
            "actor members and action values with no Operandi channel not imported",
            left.channels,
        ),
        (
            "actor members that aren't scene items not imported",
            left.items,
        ),
        (
            "actions and poses with no stored values (imported empty)",
            left.without_values,
        ),
        ("action layers not in the file", left.layers),
    ] {
        if n > 0 {
            report.omissions.insert(what.into(), n);
        }
    }
}
