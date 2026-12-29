//! What plays: puts the active actions' values into the scene, and moves
//! edits of what plays back into the action they belong to (actors/mod.rs).
use super::{Action, Actor, Actors, Held};
use crate::anim::curve_mix::{Closed, Mix};
use crate::anim_curve::{Curve, PlayAs, Slope};
use crate::animation::{self, AnimChannel, Animation, ChannelKey};
use crate::{Result, Scene, Shared};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// One channel an active action has a say in.
#[derive(Clone, PartialEq)]
pub(super) struct Playing {
    pub action: u64,
    /// The layer being edited, when layers are on.
    pub layer: Option<u64>,
    /// How `held` is read.
    pub interpolation: PlayAs,
    /// What the action, or the layer being edited, holds. Always there
    /// without a layer.
    pub held: Option<Held>,
    /// What plays around the layer being edited.
    pub mix: Option<Arc<Mix>>,
}

impl Playing {
    fn closed(&self) -> Option<Closed> {
        self.mix.as_ref()?.closed
    }
}

/// Every channel an active action has a say in. The actor made first wins
/// (AA-09).
/// `setup` gives a channel's setup value.
fn playing_over(
    animation: &Animation,
    setup: impl Fn(&ChannelKey) -> f64,
) -> BTreeMap<ChannelKey, Playing> {
    let actors = &animation.actors;
    let mut out = BTreeMap::new();
    for actor in &actors.list {
        let mut ours = BTreeMap::new();
        if let Some(action) = actor.active_action() {
            active(animation, actor, action, &setup, &mut ours);
        }
        animation.drive(actor, &mut ours, &setup);
        for (key, playing) in ours {
            out.entry(key).or_insert(playing);
        }
    }
    out
}

/// What `action`, the active one of `actor`, plays.
fn active(
    animation: &Animation,
    actor: &Actor,
    action: &Action,
    setup: &impl Fn(&ChannelKey) -> f64,
    out: &mut BTreeMap<ChannelKey, Playing>,
) {
    // AL-04: a playing override also hides the scene level's keys.
    let overrides = action.edited_layer().is_some();
    let hidden = animation
        .channels
        .keys()
        .filter(|k| overrides && actor.has(k));
    for key in action.values.keys().chain(hidden) {
        if out.contains_key(key) {
            continue;
        }
        if let Some(playing) = action.plays(key, setup(key)) {
            out.insert(key.clone(), playing);
        }
    }
}

fn playing(scene: &Scene) -> BTreeMap<ChannelKey, Playing> {
    playing_over(&scene.animation, |key| {
        let live = scene.animation.channels.get(key).map(|c| c.rest);
        live.or_else(|| animation::read(scene, key)).unwrap_or(0.)
    })
}

impl Actors {
    /// The action a first edit of `key` goes into: the active one of its
    /// own actor (AA-12), the current actor when it is in several (AA-09).
    /// `None`: the scene level.
    fn destination(&self, key: &ChannelKey) -> Option<u64> {
        let current = self.current_actor().into_iter();
        let mut actors = current.chain(&self.list);
        actors.find(|a| a.has(key))?.active
    }
}

/// The plain values active actions hold (AA-24), by channel: posing writes
/// them beside the keyed channels.
pub(crate) fn plain_values(animation: &Shared<Animation>) -> Arc<Vec<(ChannelKey, f64)>> {
    struct PlainValues(Arc<Vec<(ChannelKey, f64)>>);
    animation
        .derived(|a| {
            // A channel with layers always poses through its curve.
            let plain = |(key, p): (ChannelKey, Playing)| match (p.held, p.mix) {
                (Some(Held::Plain(v)), None) => Some((key, v)),
                _ => None,
            };
            PlainValues(Arc::new(
                playing_over(a, |_| 0.)
                    .into_iter()
                    .filter_map(plain)
                    .collect(),
            ))
        })
        .0
        .clone()
}

/// The curve `key` has outside every action, whatever plays now.
pub(super) fn scene_level<'a>(scene: &'a Scene, key: &ChannelKey) -> Option<&'a Curve> {
    let animation = &scene.animation;
    if let Some(parked) = animation.actors.parked.get(key) {
        return Some(parked);
    }
    let mut active = animation
        .actors
        .list
        .iter()
        .filter_map(Actor::active_action);
    if active.any(|a| a.values.contains_key(key)) {
        return None;
    }
    let live = animation.channels.get(key).map(|c| &c.curve);
    // An override layer plays on channels its action doesn't hold (AL-04).
    live.filter(|c| c.mix.is_none())
}

/// Runs `edit` on the actors and swaps what plays to match. Only channels
/// whose source changed are touched, so an unkeyed edit elsewhere stays.
pub(crate) fn change<R>(
    scene: &mut Scene,
    edit: impl FnOnce(&mut Actors) -> Result<R>,
) -> Result<R> {
    change_scene(scene, |s| edit(&mut s.animation.actors))
}

/// [`change`], for an edit that also touches drivers.
pub(super) fn change_scene<R>(
    scene: &mut Scene,
    edit: impl FnOnce(&mut Scene) -> Result<R>,
) -> Result<R> {
    let before = playing(scene);
    let result = edit(scene)?;
    swap(scene, &before);
    Ok(result)
}

/// Swaps what plays, `before` until now, to match the actors and drivers.
fn swap(scene: &mut Scene, before: &BTreeMap<ChannelKey, Playing>) {
    let after = playing(scene);
    let keys: BTreeSet<&ChannelKey> = before.keys().chain(after.keys()).collect();
    for key in keys {
        match (before.get(key), after.get(key)) {
            (Some(a), Some(b)) if a == b => {}
            (was, Some(now)) => put(scene, key, was.is_some(), now),
            (_, None) => take_out(scene, key),
        }
    }
}

/// Keys of a driver changed without the actors changing, by the graph editor
/// say: what it plays follows. Channels the step already swapped stay.
fn follow_drivers(scene: &mut Scene, before: &Scene) {
    if scene.animation.driver_curves() == before.animation.driver_curves() {
        return;
    }
    let was = playing(before);
    let now = playing(scene);
    let live = |scene: &Scene, key: &ChannelKey| {
        let channel = scene.animation.channels.get(key);
        channel.and_then(|c| c.curve.mix.as_ref()?.driven.clone())
    };
    for key in was.keys().chain(now.keys()).collect::<BTreeSet<_>>() {
        let next = now.get(key);
        if live(scene, key) == next.and_then(|p| p.mix.as_ref()?.driven.clone()) {
            continue;
        }
        match next {
            Some(next) => put(scene, key, was.contains_key(key), next),
            None => take_out(scene, key),
        }
    }
}

/// Adds actors read from another program's file and plays their active
/// actions.
pub(crate) fn bring_in(scene: &mut Scene, actors: Vec<Actor>, current: Option<u64>) {
    let added = change(scene, |now| {
        now.list.extend(actors);
        now.current = current;
        Ok(())
    });
    debug_assert!(added.is_ok(), "adding actors can't fail");
}

/// Takes `key` out of the action that plays it, or out of the layer being
/// edited; false when no action does.
pub(crate) fn let_go(scene: &mut Scene, key: &ChannelKey) -> Result<bool> {
    let playing = playing(scene);
    let Some(playing) = playing.get(key) else {
        return Ok(false);
    };
    if let Some(closed) = playing.closed() {
        return Err(closed.reason().into());
    }
    change(scene, |actors| {
        let action = actors.action_mut(playing.action)?;
        match playing.layer {
            Some(id) => action.layer_mut(id)?.values.remove(key),
            None => action.values.remove(key),
        };
        Ok(true)
    })
}

/// AA-26: an actor is about to leave its action, so the edits it holds
/// that aren't keyed yet become keys at the current time, in the action
/// they were made in.
pub(crate) fn keep_edits(scene: &mut Scene, actor: u64) {
    if scene.animation.setup {
        return;
    }
    let Some(actor) = scene.animation.actors.actor(actor) else {
        return;
    };
    let ours = |k: &ChannelKey| {
        // What a link or an active pass sets is not an edit.
        actor.has(k)
            && crate::rig::driven_by(scene, k.item, &k.channel).is_none()
            && !in_active_pass(scene, k)
    };
    let edited: Vec<(ChannelKey, f64)> = animation::pending(scene)
        .into_iter()
        .filter(ours)
        .filter_map(|k| animation::read(scene, &k).map(|v| (k, v)))
        .collect();
    if edited.is_empty() {
        return;
    }
    let before = scene.clone();
    let now = scene.time.current;
    for (key, value) in edited {
        if let Some(c) = scene.animation.channels.get_mut(&key) {
            c.curve.set(now, value);
        }
    }
    settle(scene, &before);
}

/// Each actor in `wanted` plays its action there (`None`: the scene
/// level). An actor whose action changes keeps its edits first (AA-26);
/// one that is gone is skipped.
pub(crate) fn play_actions(scene: &mut Scene, wanted: &BTreeMap<u64, Option<u64>>) -> Result<()> {
    let actors = &scene.animation.actors;
    let changes: Vec<(u64, Option<u64>)> = wanted
        .iter()
        .filter(|(id, to)| actors.actor(**id).is_some_and(|a| a.active != **to))
        .map(|(id, to)| (*id, *to))
        .collect();
    if changes.is_empty() {
        return Ok(());
    }
    for (actor, _) in &changes {
        keep_edits(scene, *actor);
    }
    change(scene, |actors| {
        for (actor, to) in changes {
            actors.actor_mut(actor)?.active = to;
        }
        Ok(())
    })
}

/// `now` plays on `key`; the scene level's keys are parked unless another
/// action already hid them.
fn put(scene: &mut Scene, key: &ChannelKey, was_playing: bool, now: &Playing) {
    let shown = animation::read(scene, key);
    let live = scene.animation.channels.get(key);
    let rest = live.map(|c| c.rest).or(shown).unwrap_or(0.);
    if !was_playing && let Some(curve) = live.map(|c| c.curve.clone()) {
        scene.animation.actors.parked.insert(key.clone(), curve);
    }
    let channel = live_channel(scene, key, now, rest);
    scene.animation.channels.insert(key.clone(), channel);
    show_playing(scene, key, now);
}

/// The channel that plays for `now`, whose setup value is `rest`. Its curve
/// has no keys for a plain value.
pub(super) fn live_channel(
    scene: &Scene,
    key: &ChannelKey,
    now: &Playing,
    rest: f64,
) -> AnimChannel {
    let keyed = now.held.as_ref().and_then(Held::curve).cloned();
    let mut curve = keyed.unwrap_or_else(|| Curve {
        stepped: animation::is_stepped(scene, key),
        ..Default::default()
    });
    curve.play_as = now.interpolation;
    curve.mix = now.mix.clone();
    AnimChannel { curve, rest }
}

fn show_playing(scene: &mut Scene, key: &ChannelKey, now: &Playing) {
    match (&now.held, &now.mix) {
        (Some(held), None) => show(scene, key, &held.clone()),
        _ => {
            let Some(c) = scene.animation.channels.get(key) else {
                return;
            };
            let value = match scene.animation.setup {
                true => c.rest,
                false => c.curve.value_at(scene.time.current),
            };
            // A channel whose item went away has no field to write.
            let _ = animation::write(scene, key, value);
        }
    }
}

/// No action holds `key` any more: the scene level shows again (AA-25).
fn take_out(scene: &mut Scene, key: &ChannelKey) {
    let Some(live) = scene.animation.channels.remove(key) else {
        return;
    };
    let rest = live.rest;
    let held = match scene.animation.actors.parked.remove(key) {
        Some(curve) => {
            let held = match curve.is_empty() {
                true => Held::Plain(rest),
                false => Held::Keys(curve.clone()),
            };
            let channel = AnimChannel { curve, rest };
            scene.animation.channels.insert(key.clone(), channel);
            held
        }
        None => Held::Plain(rest),
    };
    show(scene, key, &held);
}

/// Writes what `held` gives now into the channel's field.
fn show(scene: &mut Scene, key: &ChannelKey, held: &Held) {
    let live = scene.animation.channels.get(key);
    let value = match (held, live) {
        (_, Some(c)) if scene.animation.setup => c.rest,
        (Held::Keys(_), Some(c)) => c.curve.value_at(scene.time.current),
        (Held::Keys(c), None) => c.value_at(scene.time.current),
        (Held::Plain(v), _) => *v,
    };
    // A channel whose item went away has no field to write.
    let _ = animation::write(scene, key, value);
}

/// A scene just read from a file: what plays follows the actions.
pub(crate) fn refresh(scene: &mut Scene) {
    if scene.animation.actors.list.is_empty() {
        return;
    }
    for (key, now) in playing(scene) {
        let live = scene.animation.channels.get(&key).map(|c| c.rest);
        if let Some(rest) = live.or_else(|| animation::read(scene, &key)) {
            let channel = live_channel(scene, &key, &now, rest);
            scene.animation.channels.insert(key, channel);
        }
    }
}

/// After every undo step: edits of what plays go into their action or its
/// active layer, items that are gone leave their actors, and selecting an
/// actor's item makes that actor current. Returns why an edit was put back,
/// when a layer couldn't take one.
pub(crate) fn settle(scene: &mut Scene, before: &Scene) -> Option<Closed> {
    if scene.animation.actors.list.is_empty() {
        return None;
    }
    // A step that changed the actors has already swapped what plays.
    let switched = scene.animation.actors != before.animation.actors;
    forget_gone(scene);
    follow_selection(scene, &before.selected_items());
    if !switched {
        follow_drivers(scene, before);
    }
    let playing = playing(scene);
    let mut refused = None;
    for (key, was) in &playing {
        let settled = match &was.mix {
            Some(mix) => settle_layered(scene, before, key, was, mix),
            None => {
                settle_held(scene, before, key, was);
                None
            }
        };
        refused = refused.or(settled);
    }
    if !switched {
        for (key, held) in first_edits(scene, before, &playing) {
            if in_layer(scene, &key) {
                // AL-03: it would be lost on the next time change.
                put_back(scene, before, &key);
                refused = refused.or(Some(Closed::NotInAction));
            } else {
                take_in(scene, before, key, held);
            }
        }
    }
    refused
}

/// Whether an edit of `key` would go into a layer.
fn in_layer(scene: &Scene, key: &ChannelKey) -> bool {
    let actors = &scene.animation.actors;
    let action = actors
        .destination(key)
        .and_then(|id| actors.find_action(id));
    action.is_some_and(|(_, a)| a.edited_layer().is_some())
}

/// Channel `key` as it was before the step.
fn put_back(scene: &mut Scene, before: &Scene, key: &ChannelKey) {
    match before.animation.channels.get(key) {
        Some(c) => scene.animation.channels.insert(key.clone(), c.clone()),
        None => scene.animation.channels.remove(key),
    };
    if let Some(value) = animation::read(before, key) {
        // It was there a moment ago, so it takes its own value back.
        let _ = animation::write(scene, key, value);
    }
}

/// Items that no longer exist leave their actors, with their values.
fn forget_gone(scene: &mut Scene) {
    let actors = &scene.animation.actors;
    let members = actors.list.iter().flat_map(|a| {
        let maps = a.actions.iter().flat_map(|x| x.maps());
        let held = maps.flat_map(|m| m.keys());
        let posed = a.poses.iter().flat_map(|p| p.values.keys());
        let single = a.channels.iter().chain(held).chain(posed).map(|k| k.item);
        a.items.iter().copied().chain(single)
    });
    let gone: BTreeSet<u64> = members
        .collect::<BTreeSet<u64>>()
        .into_iter()
        .filter(|id| !scene.owns_channels(*id))
        .collect();
    if gone.is_empty() {
        return;
    }
    let actors = &mut scene.animation.actors;
    actors.forget(|k| gone.contains(&k.item));
    for actor in &mut actors.list {
        actor.items.retain(|id| !gone.contains(id));
    }
}

/// AA-04, AA-10: the item selected last brings its actor, unless it is in
/// the current one. An item in no actor leaves the current actor alone.
pub(crate) fn follow_selection(scene: &mut Scene, was: &[u64]) {
    let actors = &scene.animation.actors;
    let Some(id) = scene.selection.item.filter(|id| !was.contains(id)) else {
        return;
    };
    let has = |a: &&Actor| a.items.contains(&id) || a.channels.iter().any(|k| k.item == id);
    let mut holding = actors.current_actor().into_iter().chain(&actors.list);
    let next = holding.find(has).map(|a| a.id);
    if next.is_some() && next != actors.current {
        scene.animation.actors.current = next;
    }
}

fn same_curve(a: &Curve, b: &Curve) -> bool {
    a.without_mix() == b.without_mix()
}

/// Whether an active render pass sets `key`: its value is the pass's.
fn in_active_pass(scene: &Scene, key: &ChannelKey) -> bool {
    let text = key.text();
    let groups = &scene.render_passes.groups;
    let mut active = groups.iter().filter(|g| g.active.is_some());
    active.any(|g| g.channels.iter().any(|c| c.text() == text))
}

/// Whether what `key` shows is not an edit: a link, an active pass or Setup
/// mode sets it.
fn set_elsewhere(scene: &Scene, key: &ChannelKey) -> bool {
    scene.animation.setup
        || in_active_pass(scene, key)
        || crate::rig::driven_by(scene, key.item, &key.channel).is_some()
}

/// An edit of a channel with layers goes into the layer being edited, or
/// back to what it was when that layer can't take it.
fn settle_layered(
    scene: &mut Scene,
    before: &Scene,
    key: &ChannelKey,
    was: &Playing,
    mix: &Mix,
) -> Option<Closed> {
    let rest = setup_value(scene, before, key);
    if mix.setup != rest {
        // The step dropped the channel, so `was` took another value for it.
        let found = scene.animation.actors.find_action(was.action);
        let again = found.and_then(|(_, a)| a.plays(key, rest))?;
        let mix = again.mix.clone()?;
        return settle_layered(scene, before, key, &again, &mix);
    }
    let live = scene.animation.channels.get(key);
    let expected = live_channel(scene, key, was, rest);
    let curve = live.map(|c| &c.curve);
    let unkeyed = !curve.is_some_and(Curve::has_keys);
    let held = match curve.filter(|c| c.has_keys()) {
        Some(c) if c.mix.is_some() => match &was.held {
            Some(Held::Keys(old)) if same_curve(c, old) => was.held.clone(),
            _ => Some(Held::Keys(c.without_mix())),
        },
        // Other code put a whole new curve there: what it wants to see.
        Some(c) => Some(Held::Keys(share(c, &expected.curve, mix))),
        None => {
            let now = scene.time.current;
            let emptied = curve.and_then(|c| c.mix.as_ref()).and_then(|m| m.plain);
            let shows = curve.filter(|c| c.mix.is_some()).unwrap_or(&expected.curve);
            let shown = animation::read(scene, key).filter(|_| !set_elsewhere(scene, key));
            match shown {
                Some(v) if animation::differs(v, shows.value_at(now)) => {
                    Some(Held::Plain(shows.own_value(now, v)))
                }
                _ => emptied.map(Held::Plain),
            }
        }
    };
    if held == was.held {
        // Typed over keys with Auto Key off: it would wait for a key that
        // can't come.
        let shown = animation::read(scene, key).filter(|v| {
            let plays = expected.curve.value_at(scene.time.current);
            !unkeyed
                && !set_elsewhere(scene, key)
                && animation::differs(*v, plays)
                && animation::read(before, key).is_none_or(|was| animation::differs(*v, was))
        });
        let typed = was.closed().filter(|_| shown.is_some());
        if live != Some(&expected) {
            scene.animation.channels.insert(key.clone(), expected);
        }
        if typed.is_some() {
            show_playing(scene, key, was);
        }
        return typed;
    }
    if was.closed().is_some() {
        if !before.animation.channels.contains_key(key) {
            // The refused key was the channel's first.
            put_back(scene, before, key);
            return was.closed();
        }
        scene.animation.channels.insert(key.clone(), expected);
        show_playing(scene, key, was);
        return was.closed();
    }
    let mut mix = mix.clone();
    mix.plain = match held {
        Some(Held::Plain(v)) => Some(v),
        _ => None,
    };
    let now = Playing {
        held: held.clone(),
        mix: Some(Arc::new(mix)),
        ..was.clone()
    };
    let channel = live_channel(scene, key, &now, rest);
    scene.animation.channels.insert(key.clone(), channel);
    if let (Some(id), Ok(action)) = (was.layer, scene.animation.actors.action_mut(was.action))
        && let Ok(layer) = action.layer_mut(id)
    {
        match held {
            Some(held) => layer.values.insert(key.clone(), held),
            None => layer.values.remove(key),
        };
    }
    // Its last key going can change what shows elsewhere in time.
    if unkeyed && !set_elsewhere(scene, key) {
        show_playing(scene, key, &now);
    }
    None
}

/// The layer's share of `curve`, a curve of values to be seen: each key
/// less what plays around the layer then.
fn share(curve: &Curve, expected: &Curve, mix: &Mix) -> Curve {
    let mut out = curve.without_mix();
    for key in out.keys.iter_mut() {
        key.value = expected.own_value(key.time, key.value);
        let around = mix.slope_around(key.time);
        if key.slope_in == Slope::Manual {
            key.manual_in -= around;
        }
        if key.slope_out == Slope::Manual {
            key.manual_out -= around;
        }
    }
    out
}

/// The setup value of `key` after a step. It outlives the keys: an edit
/// that removed them, or made the first one, doesn't change it.
fn setup_value(scene: &Scene, before: &Scene, key: &ChannelKey) -> f64 {
    let known = before.animation.channels.get(key).map(|c| c.rest);
    let live = scene.animation.channels.get(key).map(|c| c.rest);
    let rest = match scene.animation.setup {
        true => live.or(known),
        false => known.or(live),
    };
    rest.or_else(|| animation::read(before, key)).unwrap_or(0.)
}

/// An edit of a channel an active action already holds goes into it.
fn settle_held(scene: &mut Scene, before: &Scene, key: &ChannelKey, was: &Playing) {
    let live = scene.animation.channels.get(key);
    let keyed = live.filter(|c| c.curve.has_keys());
    let Some(old) = &was.held else {
        return;
    };
    let held = match (keyed, old) {
        (Some(c), Held::Keys(old)) if same_curve(&c.curve, old) => return,
        (Some(c), _) => Held::Keys(c.curve.without_mix()),
        (None, Held::Plain(old)) => {
            // Setup mode shows and edits the setup value only (AA-28).
            let not_ours = scene.animation.setup || in_active_pass(scene, key);
            let shown = animation::read(scene, key).filter(|_| !not_ours);
            let value = shown.unwrap_or(*old);
            if value == *old && live.is_some() {
                return;
            }
            Held::Plain(value)
        }
        // Its last key went: the value it shows stays, as at scene level.
        (None, Held::Keys(_)) => match animation::read(scene, key) {
            Some(v) => Held::Plain(v),
            None => return,
        },
    };
    take_in_to(
        scene,
        before,
        key.clone(),
        held,
        was.action,
        was.interpolation,
    );
}

/// The first edit of channels no active action holds yet (AA-23, AA-24).
fn first_edits(
    scene: &Scene,
    before: &Scene,
    playing: &BTreeMap<ChannelKey, Playing>,
) -> Vec<(ChannelKey, Held)> {
    let actors = &scene.animation.actors;
    let active = || actors.list.iter().filter(|a| a.active.is_some());
    if active().next().is_none() {
        return Vec::new();
    }
    let wanted = |k: &ChannelKey| actors.destination(k).is_some() && !playing.contains_key(k);
    let mut out = keyed_edits(scene, before, wanted);
    if scene.animation.setup {
        return out;
    }
    let changed: BTreeSet<u64> = if rig_same(scene, before) {
        scene
            .items_changed_from(before)
            .map(|(_, i, _)| i.id)
            .collect()
    } else {
        active().flat_map(|a| a.items.iter().copied()).collect()
    };
    let members: BTreeSet<u64> = active().flat_map(|a| a.items.iter().copied()).collect();
    let whole = members.intersection(&changed).flat_map(|&id| {
        let names = animation::keyable_channels(scene, id);
        names.into_iter().map(move |n| ChannelKey::new(id, &n))
    });
    let done: BTreeSet<ChannelKey> = out.iter().map(|(k, _)| k.clone()).collect();
    let keys: BTreeSet<ChannelKey> = whole
        .chain(active().flat_map(|a| a.channels.iter().cloned()))
        .collect();
    for key in keys {
        let skip = !wanted(&key) || done.contains(&key) || scene.animation.is_animated(&key);
        if skip {
            continue;
        }
        if let (Some(was), Some(now)) =
            (animation::read(before, &key), animation::read(scene, &key))
            && was != now
            && !in_active_pass(scene, &key)
        {
            out.push((key, Held::Plain(now)));
        }
    }
    out
}

/// Whether the rig (user channels, pieces) is untouched since `before`.
fn rig_same(scene: &Scene, before: &Scene) -> bool {
    Shared::same(&scene.animation, &before.animation) || scene.animation.rig == before.animation.rig
}

/// The channels `wanted` names whose keys this step changed.
fn keyed_edits(
    scene: &Scene,
    before: &Scene,
    wanted: impl Fn(&ChannelKey) -> bool,
) -> Vec<(ChannelKey, Held)> {
    if Shared::same(&scene.animation, &before.animation) {
        return Vec::new();
    }
    let none = Curve::default();
    let (now, was) = (&scene.animation.channels, &before.animation.channels);
    let keys: BTreeSet<&ChannelKey> = now.keys().chain(was.keys()).filter(|k| wanted(k)).collect();
    let mut out = Vec::new();
    for key in keys {
        let new = now.get(key).map_or(&none, |c| &c.curve);
        let old = was.get(key).map_or(&none, |c| &c.curve);
        // A channel that is new in this step (an import, a new user
        // channel) wasn't edited: it stays at scene level.
        if same_curve(new, old) || animation::read(before, key).is_none() {
            continue;
        }
        if !new.is_empty() {
            out.push((key.clone(), Held::Keys(new.clone())));
        } else if let Some(v) = animation::read(scene, key) {
            out.push((key.clone(), Held::Plain(v)));
        }
    }
    out
}

/// A channel's first edit in an action: the scene level keeps what it had.
fn take_in(scene: &mut Scene, before: &Scene, key: ChannelKey, held: Held) {
    let actors = &scene.animation.actors;
    let Some(id) = actors.destination(&key) else {
        return;
    };
    let interpolation = actors
        .find_action(id)
        .map_or(PlayAs::Curve, |(_, a)| a.interpolation);
    if let Some(c) = before.animation.channels.get(&key) {
        let curve = c.curve.clone();
        scene.animation.actors.parked.insert(key.clone(), curve);
    }
    take_in_to(scene, before, key, held, id, interpolation);
}

/// Stores `held` in action `id` and leaves it playing.
fn take_in_to(
    scene: &mut Scene,
    before: &Scene,
    key: ChannelKey,
    held: Held,
    id: u64,
    interpolation: PlayAs,
) {
    let rest = setup_value(scene, before, &key);
    let now = Playing {
        action: id,
        layer: None,
        interpolation,
        held: Some(held.clone()),
        mix: None,
    };
    let channel = live_channel(scene, &key, &now, rest);
    scene.animation.channels.insert(key.clone(), channel);
    if let Ok(action) = scene.animation.actors.action_mut(id) {
        action.values.insert(key, held);
    }
}
