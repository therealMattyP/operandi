//! The typed `operandi.onionSkin.*` commands (spec OS-01..14).
use super::commands::{Args, actor_id, flag, text};
use super::onion::{SkinActors, SkinItems, SkinMode};
use crate::{Command, Editor, Result};
use serde_json::Value;

/// `name:` as a number, when given.
fn number(a: &Args, name: &str) -> Result<Option<f64>> {
    match a.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_f64()
            .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
            .map(Some)
            .ok_or_else(|| format!("{name} is a number, not {v}")),
    }
}

/// `name:` as a whole number, when given.
fn whole(a: &Args, name: &str) -> Result<Option<u32>> {
    let Some(v) = number(a, name)? else {
        return Ok(None);
    };
    if v < 0. || v.fract() != 0. || v > f64::from(u32::MAX) {
        return Err(format!("{name} is a whole number, not {v}"));
    }
    Ok(Some(v as u32))
}

/// `name:` as one of `names`, when given.
fn choice<T: Copy>(a: &Args, name: &str, names: &[(&str, T, &str)]) -> Result<Option<T>> {
    let Some(given) = text(a, name) else {
        return Ok(None);
    };
    let found = names.iter().find(|n| n.0.eq_ignore_ascii_case(given));
    let words = || names.iter().map(|n| n.0).collect::<Vec<_>>().join(", ");
    match found {
        Some(n) => Ok(Some(n.1)),
        None => Err(format!("{name} is one of {}, not {given}", words())),
    }
}

/// `name:0.5,1,0.5`, when given.
fn color(a: &Args, name: &str) -> Result<Option<[f64; 3]>> {
    let bad = || format!("{name} is three numbers from 0 to 1, like 0.5,1,0.5");
    let parts: Vec<f64> = match a.get(name) {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Array(list)) => list.iter().filter_map(Value::as_f64).collect(),
        Some(v) => {
            let given = v.as_str().ok_or_else(bad)?;
            let parts = given.split(',').map(|p| p.trim().parse());
            parts
                .collect::<std::result::Result<_, _>>()
                .map_err(|_| bad())?
        }
    };
    parts.try_into().map(Some).map_err(|_| bad())
}

/// Puts `value` in `slot` when given.
fn put<T>(slot: &mut T, value: Option<T>) {
    if let Some(v) = value {
        *slot = v;
    }
}

/// The handler of every `operandi.onionSkin.*` line.
pub fn run_onion(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    match name {
        "operandi.onionSkin.add" => e.assign_onion(actor_id(e, a)?)?,
        "operandi.onionSkin.remove" => e.remove_onion(actor_id(e, a)?)?,
        "operandi.onionSkin.set" => {
            let actor = actor_id(e, a)?;
            e.edit_onion(actor, |o| {
                put(&mut o.enabled, flag(a, "on")?);
                put(&mut o.mode, choice(a, "mode", &SkinMode::NAMES)?);
                put(&mut o.before, whole(a, "before")?);
                put(&mut o.after, whole(a, "after")?);
                put(&mut o.frame_step, whole(a, "frameStep")?);
                put(&mut o.color_before, color(a, "colorBefore")?);
                put(&mut o.color_after, color(a, "colorAfter")?);
                put(&mut o.alpha, number(a, "alpha")?);
                put(&mut o.alpha_step, number(a, "alphaStep")?);
                put(&mut o.grey_step, number(a, "greyStep")?);
                put(&mut o.meshes, choice(a, "meshes", &SkinItems::NAMES)?);
                put(&mut o.locators, choice(a, "locators", &SkinItems::NAMES)?);
                put(&mut o.lazy, flag(a, "lazy")?);
                Ok(())
            })?;
        }
        "operandi.onionSkin.show" => {
            let actors = choice(a, "actors", &SkinActors::NAMES)?;
            let every_view = flag(a, "everyView")?;
            put(&mut e.onion_view.actors, actors);
            put(&mut e.onion_view.every_view, every_view);
        }
        "operandi.onionSkin.addMarker" => {
            let actor = e.scene.actor_or_current(Some(actor_id(e, a)?))?;
            let owner = match text(a, "to").unwrap_or("actor") {
                "actor" => actor.id,
                "action" => actor.active.ok_or("The actor has no active action")?,
                other => return Err(format!("to is actor or action, not {other}")),
            };
            let now = e.scene.time.current;
            let id = e.add_marker_of(now, Some(owner))?;
            e.anim.selected_markers = [id].into();
        }
        _ => return Err(format!("Unknown onion skin command {name}")),
    }
    Ok(None)
}
