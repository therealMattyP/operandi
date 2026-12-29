//! Entering and leaving a shot.
//!
//! Entering a shot (one undo step) activates the pass it picks in each
//! pass group column, plays the action it picks for each actor column,
//! makes its camera the render camera and its frames the scene range.
//! Nothing else changes: a shot only picks. Leaving puts the range, render
//! camera and actions back; the passes stay as they are, as after any pass
//! switch.
use super::shot_list::{Active, Before, Shot};
use crate::animation::ChannelKey;
use crate::render_passes::PassGroup;
use crate::time_tick::Tick;
use crate::{Editor, Result, Scene};
use std::collections::{BTreeMap, BTreeSet};

/// Runs `work` as one undo step called `label`; an error puts everything
/// back. Steps `work` records (pass switches) are folded into it.
pub(crate) fn as_one_step(
    e: &mut Editor,
    label: &str,
    work: impl FnOnce(&mut Editor) -> Result<()>,
) -> Result<()> {
    let before = e.scene.clone();
    let mark = e.history_mark();
    let quiet = e.anim.quiet;
    // Switching shots is not an edit to key (Auto Key stays out of it).
    e.anim.quiet = true;
    let run = work(e);
    e.anim.quiet = quiet;
    let n = e.steps_since(mark);
    let len = e.history.undo.len();
    e.history.undo.truncate(len - n);
    if let Err(err) = run {
        e.scene = before;
        return Err(err);
    }
    if e.scene != before {
        e.record(label.into(), before);
    }
    Ok(())
}

pub fn shot(scene: &Scene, id: u64) -> Option<&Shot> {
    scene.shots.shot(id)
}

/// The pass shot `id` picks in group `g` (its first pick), if any.
pub fn pass_pick(scene: &Scene, id: u64, g: u64) -> Option<u64> {
    shot(scene, id)?.passes.get(&g)?.first().copied()
}

/// Enters shot `id`, with `combo` (group → pass) overriding its picks:
/// one undo step.
pub fn enter(e: &mut Editor, id: u64, combo: &[(u64, u64)]) -> Result<()> {
    let sh = shot(&e.scene, id).ok_or_else(|| format!("No shot {id}"))?;
    let label = format!("Enter Shot {}", sh.code);
    as_one_step(e, &label, |e| enter_now(e, id, combo))
}

fn enter_now(e: &mut Editor, id: u64, combo: &[(u64, u64)]) -> Result<()> {
    let sh = shot(&e.scene, id).ok_or("shot gone")?;
    let (camera, frames) = (sh.camera, sh.frames);
    // Switching from shot to shot keeps what the first one replaced.
    let kept = e.scene.shots.active.take().and_then(|a| a.before);
    let mut before = kept.unwrap_or(Before {
        start: e.scene.time.start,
        end: e.scene.time.end,
        camera: e.scene.render_camera(),
        actions: BTreeMap::new(),
    });
    let actions = take_over_actions(&e.scene, id, &mut before);
    let rate = e.scene.time.rate;
    let now = e.scene.time.current;
    let (range, time) = match frames {
        Some((a, b)) => {
            let (first, last) = (rate.tick_of(a), rate.tick_of(b.max(a)));
            let inside = now >= first && now <= last;
            ((first, last), if inside { now } else { first })
        }
        None => before.range_and_time(now),
    };
    let passes = pass_picks(&e.scene, id, combo);
    play(e, &actions, range, time, &passes)?;
    restore_camera(&mut e.scene, &before)?;
    if let Some(cam) = camera {
        e.scene.set_render_camera(cam)?;
    }
    e.scene.shots.active = Some(Active {
        shot: id,
        before: Some(before),
    });
    e.scene.shots.current = Some(id);
    Ok(())
}

/// The pass shot `id` picks in each shown group that has it, with `combo`
/// overriding its picks.
fn pass_picks(scene: &Scene, id: u64, combo: &[(u64, u64)]) -> Vec<(u64, u64)> {
    let pick = |g: u64| {
        let chosen = combo.iter().find(|(x, _)| *x == g).map(|(_, p)| *p);
        let p = chosen.or_else(|| pass_pick(scene, id, g))?;
        scene.pass_group(g)?.pass(p).map(|_| (g, p))
    };
    scene.shots.groups.iter().filter_map(|g| pick(*g)).collect()
}

/// The action each actor plays in shot `id`: its pick in a shown column,
/// or what it played before for an actor only the last shot picked for.
/// `before` then holds what the picked actors played.
fn take_over_actions(scene: &Scene, id: u64, before: &mut Before) -> BTreeMap<u64, Option<u64>> {
    let was = std::mem::take(&mut before.actions);
    let mut plays = was.clone();
    for actor in &scene.shots.actors {
        let pick = shot(scene, id).and_then(|sh| sh.actions.get(actor));
        let (Some(pick), Some(row)) = (pick, scene.animation.actors.actor(*actor)) else {
            continue;
        };
        let old = was.get(actor).copied().unwrap_or(row.active);
        before.actions.insert(*actor, old);
        plays.insert(*actor, *pick);
    }
    plays
}

/// Plays `actions` at `time` in the scene range `range`, with `passes`
/// active.
fn play(
    e: &mut Editor,
    actions: &BTreeMap<u64, Option<u64>>,
    range: (Tick, Tick),
    time: Tick,
    passes: &[(u64, u64)],
) -> Result<()> {
    let list = &e.scene.animation.actors;
    let switches = actions
        .iter()
        .any(|(id, to)| list.actor(*id).is_some_and(|a| a.active != *to));
    let now = e.scene.time.current;
    // An active pass covers what the animation gives. It steps aside while
    // that changes, or the new values would go into the pass.
    let covering = if switches || time != now {
        covering_passes(&e.scene)
    } else {
        Vec::new()
    };
    for (g, _) in &covering {
        crate::render_passes::activate(e, *g, None)?;
    }
    // Before the time moves: unkeyed edits are kept at the time they were
    // made (AA-26).
    crate::anim::actors::play_actions(&mut e.scene, actions)?;
    (e.scene.time.start, e.scene.time.end) = range;
    if time != now {
        e.set_current_time(time, false)?;
    }
    for (g, p) in covering.iter().chain(passes) {
        crate::render_passes::activate(e, *g, Some(*p))?;
    }
    Ok(())
}

/// The active pass (group, pass) of each group with an animated channel.
fn covering_passes(scene: &Scene) -> Vec<(u64, u64)> {
    let anim = &scene.animation;
    let actions = anim.actors.list.iter().flat_map(|a| &a.actions);
    let animated: BTreeSet<String> = actions
        .flat_map(|a| a.values.keys())
        .chain(anim.channels.keys())
        .map(ChannelKey::text)
        .collect();
    let covers = |g: &&PassGroup| g.channels.iter().any(|c| animated.contains(&c.text()));
    let groups = scene.render_passes.groups.iter().filter(covers);
    groups.filter_map(|g| Some((g.id, g.active?))).collect()
}

/// Puts back the render camera `b` holds.
fn restore_camera(scene: &mut Scene, b: &Before) -> Result<()> {
    if let Some(cam) = b.camera
        && scene.item(cam).is_some_and(|i| i.camera.is_some())
    {
        scene.set_render_camera(cam)?;
    }
    Ok(())
}

/// Leaves the entered shot: one undo step.
pub fn leave(e: &mut Editor) -> Result<()> {
    if e.scene.shots.active.is_none() {
        return Ok(());
    }
    as_one_step(e, "Leave Shot", |e| {
        let Some(b) = e.scene.shots.active.take().and_then(|a| a.before) else {
            return Ok(());
        };
        let (range, time) = b.range_and_time(e.scene.time.current);
        play(e, &b.actions, range, time, &[])?;
        restore_camera(&mut e.scene, &b)
    })
}

/// Keeps the shot list in step with the scene; run after every undo step.
/// Drops references to deleted cameras, pass groups, passes, actors and
/// actions. Cheap when nothing is gone.
pub fn sync(scene: &mut Scene) {
    if scene.shots.is_default() {
        return;
    }
    let passes: BTreeMap<u64, Vec<u64>> = scene
        .render_passes
        .groups
        .iter()
        .map(|g| (g.id, g.passes.iter().map(|p| p.id).collect()))
        .collect();
    let cameras: Vec<u64> = scene
        .items
        .iter()
        .filter(|i| i.camera.is_some())
        .map(|i| i.id)
        .collect();
    let actions: BTreeMap<u64, Vec<u64>> = scene
        .animation
        .actors
        .list
        .iter()
        .map(|a| (a.id, a.actions.iter().map(|x| x.id).collect()))
        .collect();
    let has_action = |actor: &u64, x: u64| actions.get(actor).is_some_and(|v| v.contains(&x));
    let shots = &mut scene.shots;
    shots.actors.retain(|a| actions.contains_key(a));
    if let Some(b) = shots.active.as_mut().and_then(|a| a.before.as_mut()) {
        b.actions.retain(|a, _| actions.contains_key(a));
        // An actor whose action is deleted plays none (AA-29).
        for (actor, was) in &mut b.actions {
            *was = was.filter(|x| has_action(actor, *x));
        }
    }
    let active_gone = shots
        .active
        .as_ref()
        .is_some_and(|a| shots.shot(a.shot).is_none());
    if active_gone {
        shots.active = None;
    }
    if shots.current.is_some_and(|c| shots.shot(c).is_none()) {
        shots.current = None;
    }
    let pass_ok = |g: u64, p: u64| passes.get(&g).is_some_and(|v| v.contains(&p));
    shots.groups.retain(|g| passes.contains_key(g));
    for sh in &mut shots.shots {
        sh.camera = sh.camera.filter(|c| cameras.contains(c));
        for (g, v) in sh.passes.iter_mut() {
            v.retain(|p| pass_ok(*g, *p));
        }
        sh.passes.retain(|_, v| !v.is_empty());
        sh.actions.retain(|actor, x| {
            actions.contains_key(actor) && x.is_none_or(|x| has_action(actor, x))
        });
        let shown = sh.multi_groups(&shots.groups);
        sh.skip.retain(|c| {
            c.len() == shown.len() && c.iter().zip(&shown).all(|(p, g)| sh.passes[g].contains(p))
        });
    }
}
