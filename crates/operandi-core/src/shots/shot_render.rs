//! Rendering the shot list: one batch run per shot (per combination when
//! it picks several passes in a group), named by the output template.
//! The app's pass batch runner renders them (render_passes.rs
//! `PassRun::shot`): it enters each shot, then renders its frames.
use super::shot_activate::{pass_pick, shot};
use super::shot_args::*;
use super::shot_list::{MAX_MATRIX, Shot};
use crate::render_passes::{PassBatch, PassRequest, PassRun, safe_file_part};
use crate::{Editor, Result, Scene};
use std::collections::BTreeSet;

/// The template used when the scene sets none.
pub const DEFAULT_TEMPLATE: &str = "{code}_{passes}";
/// Longest shot a render covers, frames.
const MAX_RENDER_FRAMES: i64 = 100_000;

/// Every combination a shot renders: one pass per multi-pick group (in
/// column order) as (group, pass), skipped ones left out. A shot with no
/// multi-pick group gives one empty combination.
pub fn combinations(scene: &Scene, sh: &Shot) -> Vec<Vec<(u64, u64)>> {
    let groups = sh.multi_groups(&scene.shots.groups);
    let mut out: Vec<Vec<(u64, u64)>> = vec![Vec::new()];
    for g in &groups {
        let picks = &sh.passes[g];
        let mut next = Vec::with_capacity(out.len().saturating_mul(picks.len()).min(MAX_MATRIX));
        for c in &out {
            for p in picks {
                let mut c = c.clone();
                c.push((*g, *p));
                next.push(c);
            }
            if next.len() > MAX_MATRIX {
                break;
            }
        }
        out = next;
    }
    out.retain(|c| {
        let ids: Vec<u64> = c.iter().map(|(_, p)| *p).collect();
        !sh.skip.contains(&ids)
    });
    out.truncate(MAX_MATRIX);
    out
}

/// The pass name shot `id` shows in group `g` with `combo` applied.
fn pass_name(scene: &Scene, id: u64, combo: &[(u64, u64)], g: u64) -> String {
    let pick = combo
        .iter()
        .find(|(x, _)| *x == g)
        .map(|(_, p)| *p)
        .or_else(|| pass_pick(scene, id, g));
    pick.and_then(|p| scene.pass_group(g)?.pass(p).map(|p| p.name.clone()))
        .unwrap_or_default()
}

/// The output name of shot `id` with combination `combo`.
pub fn output_name(scene: &Scene, id: u64, combo: &[(u64, u64)]) -> String {
    let Some(sh) = shot(scene, id) else {
        return String::new();
    };
    let template = match scene.shots.template.trim() {
        "" => DEFAULT_TEMPLATE,
        t => t,
    };
    let passes: Vec<String> = scene
        .shots
        .groups
        .iter()
        .map(|g| pass_name(scene, id, combo, *g))
        .filter(|n| !n.is_empty())
        .collect();
    let token = |name: &str| -> Option<String> {
        let fixed = match name.to_ascii_lowercase().as_str() {
            "code" => Some(sh.code.clone()),
            "name" => Some(sh.name.clone()),
            "status" => Some(sh.status.clone()),
            "passes" => Some(passes.join("_")),
            _ => None,
        };
        fixed
            .or_else(|| {
                scene.shots.groups.iter().find_map(|g| {
                    let grp = scene.pass_group(*g)?;
                    grp.name
                        .eq_ignore_ascii_case(name)
                        .then(|| pass_name(scene, id, combo, *g))
                })
            })
            .or_else(|| {
                let shown = scene.shots.actors.iter();
                let mut actors = shown.filter_map(|id| scene.animation.actors.actor(*id));
                let actor = actors.find(|a| a.name.eq_ignore_ascii_case(name))?;
                let pick = sh.actions.get(&actor.id).copied().flatten();
                let action = pick.and_then(|p| actor.action(p));
                Some(action.map_or(String::new(), |a| a.name.clone()))
            })
            .or_else(|| {
                sh.extra
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(name))
                    .map(|(_, v)| v.clone())
            })
    };
    tidy(&fill(template, token))
}

/// `template` with each `{token}` replaced (unknown tokens stay as typed).
pub fn fill(template: &str, token: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) => {
                let name = &after[..close];
                match token(name.trim()) {
                    Some(v) => out.push_str(&v),
                    None => {
                        out.push('{');
                        out.push_str(name);
                        out.push('}');
                    }
                }
                rest = &after[close + 1..];
            }
            None => {
                out.push_str(&rest[open..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// Empty tokens leave no doubled or dangling separators.
fn tidy(name: &str) -> String {
    let sep = |c: char| matches!(c, '_' | '-' | '.' | ' ');
    let mut out = String::new();
    for c in name.chars() {
        if sep(c) && out.chars().last().is_some_and(sep) {
            continue;
        }
        out.push(c);
    }
    safe_file_part(out.trim_matches(sep))
}

/// The batch runs for `ids` (every shot when `None`; with `marked`, only
/// ticked ones).
pub fn runs(scene: &Scene, ids: Option<&[u64]>, marked: bool) -> Result<Vec<PassRun>> {
    let mut runs = Vec::new();
    let mut names = BTreeSet::new();
    for sh in &scene.shots.shots {
        if ids.is_some_and(|ids| !ids.contains(&sh.id)) || (marked && !sh.render) {
            continue;
        }
        let frames: Vec<i64> = match sh.frames {
            Some((a, b)) if b - a <= MAX_RENDER_FRAMES => (a..=b).collect(),
            Some(_) => return Err(format!("Shot {} is too long to render", sh.code)),
            // No frames: one picture at the current time.
            None => {
                vec![crate::animation::frames(scene.time.rate, scene.time.current).round() as i64]
            }
        };
        for combo in combinations(scene, sh) {
            let label = output_name(scene, sh.id, &combo);
            if !names.insert(label.clone()) {
                return Err(format!(
                    "Two renders would be called {label}: add {{code}} or a pass group to the name template"
                ));
            }
            runs.push(PassRun {
                label,
                activate: combo,
                shot: Some(sh.id),
                frames: Some(frames.clone()),
            });
        }
    }
    Ok(runs)
}

/// `operandi.shot.render`: queues the batch (the app renders it).
pub fn render(e: &mut Editor, a: &Args) -> Result<()> {
    if opt_bool(a, "cancel")?.unwrap_or(false) {
        e.anim.pass_requests.push(PassRequest::Cancel);
        return Ok(());
    }
    let ids = match opt_text(a, "shots") {
        Some(t) => Some(
            t.split([',', crate::shots::shot_commands::LIST_SEPARATOR])
                .filter(|x| !x.trim().is_empty())
                .map(|x| find_shot(&e.scene, x).ok_or_else(|| format!("No shot {x}")))
                .collect::<Result<Vec<u64>>>()?,
        ),
        None => None,
    };
    let marked = opt_bool(a, "marked")?.unwrap_or(ids.is_none());
    let runs = runs(&e.scene, ids.as_deref(), marked)?;
    if runs.is_empty() {
        return Err("Nothing to render: tick Render on a shot".into());
    }
    let format = opt_text(a, "format")
        .unwrap_or_else(|| "png".into())
        .to_ascii_lowercase();
    if !["png", "exr"].contains(&format.as_str()) {
        return Err(format!("format is png or exr, not {format}"));
    }
    let whole = |k: &str| -> Result<Option<u32>> {
        match opt_text(a, k) {
            None => Ok(None),
            Some(t) => t
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .map(|v| Some(v.round().clamp(1., 1e6) as u32))
                .ok_or_else(|| format!("{k} is a number")),
        }
    };
    let size = match (whole("width")?, whole("height")?) {
        (Some(w), Some(h)) => Some([w, h]),
        (None, None) => None,
        _ => return Err("Give both width and height, or neither".into()),
    };
    e.anim.pass_requests.push(PassRequest::Render(PassBatch {
        runs,
        folder: opt_text(a, "folder"),
        name: "Shots".into(),
        format,
        samples: whole("samples")?,
        size,
        camera: None,
        frames: Vec::new(),
    }));
    Ok(())
}
