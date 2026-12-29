//! The `operandi.shot.*` commands: every edit is one undo step; picking
//! the selected row is view state.
use super::shot_activate::{self, shot};
use super::shot_args::*;
use super::shot_list::{MAX_NOTE, MAX_ROWS, Shot};
use crate::{Command, Editor, Result, Scene};

/// Separates several passes in one cell or argument (`Oak|Walnut`). Not a
/// comma, so a comma-separated CSV row never splits inside a cell.
pub const LIST_SEPARATOR: char = '|';

/// Runs a shot list command; `Err` names an unknown one.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    let handled = row_commands(e, name, a)?
        || state_commands(e, name, a)?
        || column_commands(e, name, a)?
        || super::shot_csv::run(e, name, a)?;
    if !handled {
        return Err(format!("Unknown command {name}"));
    }
    Ok(None)
}

fn shot_mut(s: &mut Scene, id: u64) -> Result<&mut Shot> {
    s.shots.shot_mut(id).ok_or_else(|| format!("No shot {id}"))
}

/// Leaves the entered shot first when it is `id`.
fn leave_if_entered(e: &mut Editor, id: u64) -> Result<()> {
    if e.scene.shots.active.as_ref().is_some_and(|x| x.shot == id) {
        shot_activate::leave(e)?;
    }
    Ok(())
}

fn row_commands(e: &mut Editor, name: &str, a: &Args) -> Result<bool> {
    match name {
        "operandi.shot.add" => {
            let code = short_text(a, "code")?.unwrap_or_default();
            let mut edit = ShotEdit::read(&e.scene, a)?;
            edit.code = None;
            step(e, "Add Shot", |s| {
                let after = s.shots.current;
                let id = add_shot(s, &code, after)?;
                edit.apply(s, id)?;
                s.shots.current = Some(id);
                Ok(())
            })?;
        }
        "operandi.shot.delete" => {
            let id = shot_arg(&e.scene, a)?;
            leave_if_entered(e, id)?;
            step(e, "Delete Shot", |s| {
                s.shots.shots.retain(|x| x.id != id);
                if s.shots.current == Some(id) {
                    s.shots.current = None;
                }
                Ok(())
            })?;
        }
        "operandi.shot.duplicate" => {
            let id = shot_arg(&e.scene, a)?;
            step(e, "Duplicate Shot", |s| duplicate_shot(s, id))?;
        }
        "operandi.shot.move" => {
            let id = shot_arg(&e.scene, a)?;
            let index = req_text(a, "index")?
                .trim()
                .parse::<usize>()
                .map_err(|_| "index is a row number from 0")?;
            step(e, "Move Shot", |s| {
                let i = s
                    .shots
                    .shots
                    .iter()
                    .position(|x| x.id == id)
                    .ok_or("shot gone")?;
                let row = s.shots.shots.remove(i);
                let at = index.min(s.shots.shots.len());
                s.shots.shots.insert(at, row);
                Ok(())
            })?;
        }
        "operandi.shot.set" => {
            let id = shot_arg(&e.scene, a)?;
            let edit = ShotEdit::read(&e.scene, a)?;
            step(e, "Edit Shot", |s| edit.apply(s, id))?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// A new shot after row `after` (at the end without one); `code` empty
/// takes the next free SH010, SH020, ...
pub(crate) fn add_shot(s: &mut Scene, code: &str, after: Option<u64>) -> Result<u64> {
    if s.shots.shots.len() >= MAX_ROWS {
        return Err("Too many shots".into());
    }
    let code = if code.is_empty() {
        next_code(s)
    } else if find_shot(s, code).is_some() {
        return Err(format!("There is already a shot {code}"));
    } else {
        code.to_owned()
    };
    let id = new_id(s)?;
    let at = after
        .and_then(|a| s.shots.shots.iter().position(|x| x.id == a))
        .map_or(s.shots.shots.len(), |i| i + 1);
    s.shots.shots.insert(at, Shot::new(id, code));
    Ok(id)
}

/// SH010, SH020, ... : the next free code in steps of 10.
fn next_code(s: &Scene) -> String {
    let mut n = 10;
    while find_shot(s, &format!("SH{n:03}")).is_some() {
        n += 10;
    }
    format!("SH{n:03}")
}

fn duplicate_shot(s: &mut Scene, id: u64) -> Result<()> {
    if s.shots.shots.len() >= MAX_ROWS {
        return Err("Too many shots".into());
    }
    let i = s
        .shots
        .shots
        .iter()
        .position(|x| x.id == id)
        .ok_or("shot gone")?;
    let mut copy = s.shots.shots[i].clone();
    copy.id = new_id(s)?;
    copy.code = crate::user_defaults::free_name(&copy.code, |n| find_shot(s, n).is_some());
    let new = copy.id;
    s.shots.shots.insert(i + 1, copy);
    s.shots.current = Some(new);
    Ok(())
}

/// The fields `operandi.shot.set` (and `add`) may change, read before
/// the step.
struct ShotEdit {
    code: Option<String>,
    name: Option<String>,
    frames: Option<Option<(i64, i64)>>,
    camera: Option<Option<u64>>,
    note: Option<String>,
    status: Option<String>,
    render: Option<bool>,
    passes: Option<(u64, Vec<u64>)>,
    /// An actor and its pick (`None` clears it).
    action: Option<(u64, Option<Option<u64>>)>,
    extra: Option<(String, String)>,
}

impl ShotEdit {
    fn read(scene: &Scene, a: &Args) -> Result<ShotEdit> {
        let note = opt_text(a, "note");
        if note.as_ref().is_some_and(|n| n.len() > MAX_NOTE) {
            return Err("The note is too long".into());
        }
        let passes = match opt_text(a, "group") {
            None => None,
            Some(_) => {
                let g = group_arg(scene, a)?;
                Some((
                    g,
                    pass_list(scene, g, &opt_text(a, "passes").unwrap_or_default())?,
                ))
            }
        };
        let action = match opt_text(a, "actor") {
            None => None,
            Some(_) => {
                let actor = actor_arg(scene, a)?;
                Some((actor, action_pick(scene, actor, &req_text(a, "action")?)?))
            }
        };
        let extra = match (short_text(a, "column")?, short_text(a, "value")?) {
            (Some(c), Some(v)) if !c.is_empty() => Some((c, v)),
            _ => None,
        };
        Ok(ShotEdit {
            code: short_text(a, "code")?,
            name: short_text(a, "name")?,
            frames: frames_arg(a, "frames")?,
            camera: camera_arg(scene, a)?,
            note,
            status: short_text(a, "status")?,
            render: opt_bool(a, "render")?,
            passes,
            action,
            extra,
        })
    }

    fn apply(self, s: &mut Scene, id: u64) -> Result<()> {
        // A pick only counts in a column, so picking one shows it.
        if let Some((actor, Some(_))) = self.action
            && !s.shots.actors.contains(&actor)
        {
            s.shots.actors.push(actor);
        }
        if let Some(c) = &self.code {
            if c.is_empty() {
                return Err("A shot needs a code".into());
            }
            if find_shot(s, c).is_some_and(|other| other != id) {
                return Err(format!("There is already a shot {c}"));
            }
        }
        let sh = shot_mut(s, id)?;
        let set = |dst: &mut String, v: Option<String>| {
            if let Some(v) = v {
                *dst = v;
            }
        };
        set(&mut sh.code, self.code);
        set(&mut sh.name, self.name);
        set(&mut sh.note, self.note);
        set(&mut sh.status, self.status);
        if let Some(v) = self.frames {
            sh.frames = v;
        }
        if let Some(v) = self.camera {
            sh.camera = v;
        }
        if let Some(v) = self.render {
            sh.render = v;
        }
        if let Some((g, picks)) = self.passes {
            if picks.is_empty() {
                sh.passes.remove(&g);
            } else {
                sh.passes.insert(g, picks);
            }
            sh.skip.clear();
        }
        match self.action {
            Some((actor, Some(pick))) => {
                sh.actions.insert(actor, pick);
            }
            Some((actor, None)) => {
                sh.actions.remove(&actor);
            }
            None => {}
        }
        if let Some((c, v)) = self.extra {
            if v.is_empty() {
                sh.extra.remove(&c);
            } else {
                sh.extra.insert(c, v);
            }
        }
        Ok(())
    }
}

/// `action:` for an actor: an id or name, `none` for the scene level, empty
/// for no pick.
fn action_pick(scene: &Scene, actor: u64, t: &str) -> Result<Option<Option<u64>>> {
    if t.trim().is_empty() {
        return Ok(None);
    }
    let found = find_shot_action(scene, actor, t).ok_or_else(|| {
        let name = actor_text(scene, actor);
        format!("{name} has no action {}", t.trim())
    })?;
    Ok(Some(found))
}

/// `Oak|Walnut` (ids or names) in group `g`; empty or `none` picks none.
pub fn pass_list(scene: &Scene, g: u64, text: &str) -> Result<Vec<u64>> {
    let mut out = Vec::new();
    for t in text.split(LIST_SEPARATOR).map(str::trim) {
        if t.is_empty() || t.eq_ignore_ascii_case("none") {
            continue;
        }
        let p = find_pass(scene, g, t).ok_or_else(|| {
            let group = scene.pass_group(g).map_or("the group", |x| x.name.as_str());
            format!("{group} has no pass {t}")
        })?;
        if !out.contains(&p) {
            out.push(p);
        }
    }
    Ok(out)
}

fn state_commands(e: &mut Editor, name: &str, a: &Args) -> Result<bool> {
    match name {
        "operandi.shot.current" => {
            let id = match opt_text(a, "shot") {
                Some(t) if t.trim().is_empty() || t.trim() == "none" => None,
                _ => Some(shot_arg(&e.scene, a)?),
            };
            // View state: not an undo step.
            e.scene.shots.current = id;
        }
        "operandi.shot.enter" => {
            let id = shot_arg(&e.scene, a)?;
            shot_activate::enter(e, id, &[])?;
        }
        "operandi.shot.leave" => shot_activate::leave(e)?,
        "operandi.shot.skip" => {
            let id = shot_arg(&e.scene, a)?;
            let combo = combo_arg(&e.scene, a, id)?;
            let skip = opt_bool(a, "skip")?.unwrap_or(true);
            step(e, "Skip Combination", |s| {
                let sh = shot_mut(s, id)?;
                sh.skip.retain(|c| *c != combo);
                if skip {
                    sh.skip.push(combo);
                }
                Ok(())
            })?;
        }
        "operandi.shot.template" => {
            let t = short_text(a, "template")?.unwrap_or_default();
            step(e, "Shot Name Template", |s| {
                s.shots.template = t;
                Ok(())
            })?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// `combo:"Oak|Studio"`: one pass for each group the shot picks several
/// passes in, in column order.
fn combo_arg(scene: &Scene, a: &Args, id: u64) -> Result<Vec<u64>> {
    let sh = shot(scene, id).ok_or("shot gone")?;
    let groups = sh.multi_groups(&scene.shots.groups);
    let text = req_text(a, "combo")?;
    let parts: Vec<&str> = text.split(LIST_SEPARATOR).map(str::trim).collect();
    if parts.len() != groups.len() {
        return Err(format!(
            "combo names one pass for each of the {} groups the shot picks several passes in",
            groups.len()
        ));
    }
    groups
        .iter()
        .zip(parts)
        .map(|(g, p)| find_pass(scene, *g, p).ok_or_else(|| format!("No pass {p}")))
        .collect()
}

/// `index:` as a column number, when given.
fn column_index(a: &Args) -> Result<Option<usize>> {
    let bad = |_| "index is a column number from 0".to_owned();
    opt_text(a, "index")
        .map(|t| t.trim().parse::<usize>().map_err(bad))
        .transpose()
}

/// `id` at column `at` of `columns` (the end without one).
fn show_column(columns: &mut Vec<u64>, id: u64, at: Option<usize>) {
    columns.retain(|x| *x != id);
    let at = at.unwrap_or(columns.len()).min(columns.len());
    columns.insert(at, id);
}

fn column_commands(e: &mut Editor, name: &str, a: &Args) -> Result<bool> {
    match name {
        "operandi.shot.showGroup" => {
            let g = group_arg(&e.scene, a)?;
            let at = column_index(a)?;
            step(e, "Show Pass Group in Shots", |s| {
                show_column(&mut s.shots.groups, g, at);
                Ok(())
            })?;
        }
        "operandi.shot.showActor" => {
            let actor = actor_arg(&e.scene, a)?;
            let at = column_index(a)?;
            step(e, "Show Actor in Shots", |s| {
                show_column(&mut s.shots.actors, actor, at);
                Ok(())
            })?;
        }
        "operandi.shot.hideActor" => {
            let actor = actor_arg(&e.scene, a)?;
            step(e, "Hide Actor in Shots", |s| {
                s.shots.actors.retain(|x| *x != actor);
                Ok(())
            })?;
        }
        "operandi.shot.hideGroup" => {
            let g = group_arg(&e.scene, a)?;
            step(e, "Hide Pass Group in Shots", |s| {
                s.shots.groups.retain(|x| *x != g);
                Ok(())
            })?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}
