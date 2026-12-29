//! The shot list as CSV (one row per shot), both ways, so a production's
//! own spreadsheet can name and fill the list.
//!
//! Columns (any order, any case): `code` (the key rows are matched by),
//! `name`, `frames` (`1-120` or one frame), `camera`, `status`, `note`,
//! `render`, and one column per pass group, named like the group
//! (`Material`). A pass group cell holds a pass name, or several split by
//! `|` (`Oak|Walnut`) for one render per combination. An actor's column is
//! `action:Robot`; its cell holds an action's name, `none` for the scene
//! level, or nothing for no pick. Fields are
//! separated by `,` or `;` (what a spreadsheet set to German saves); the
//! list separator is `|` in both, so a list never splits a row. Any other
//! column is kept on the shot for name templates (`{client}`); `#` lines
//! are comments.
use super::shot_args::*;
use super::shot_commands::{LIST_SEPARATOR, add_shot};
use super::shot_list::Shot;
use crate::render_passes::{csv_rows_by, csv_separator};
use crate::{Editor, Result, Scene};
use std::collections::BTreeMap;

/// The columns with a fixed meaning.
const FIXED: [&str; 7] = [
    "code", "name", "frames", "camera", "status", "note", "render",
];
/// Header prefix that makes a missing pass group on import with create.
const NEW_GROUP_PREFIX: &str = "group:";

/// Header prefix of an actor's column: its cells pick actions.
const ACTION_PREFIX: &str = "action:";

/// Returns whether `name` was a CSV or render command.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<bool> {
    match name {
        "operandi.shot.exportCsv" => {
            let path = req_text(a, "path")?;
            let semicolon = opt_bool(a, "semicolon")?.unwrap_or(false);
            let text = export(&e.scene, semicolon);
            std::fs::write(&path, text).map_err(|err| format!("{path}: {err}"))?;
            e.anim.note = Some(format!("Exported the shot list to {path}"));
        }
        "operandi.shot.importCsv" => {
            let text = match opt_text(a, "text") {
                Some(t) => t,
                None => {
                    let path = req_text(a, "path")?;
                    std::fs::read_to_string(&path).map_err(|err| format!("{path}: {err}"))?
                }
            };
            let create = opt_bool(a, "create")?.unwrap_or(false);
            let dry = opt_bool(a, "dryRun")?.unwrap_or(false);
            let report = import(e, &text, create, dry)?;
            e.anim.note = Some(report);
        }
        "operandi.shot.render" => super::shot_render::render(e, a)?,
        _ => return Ok(false),
    }
    Ok(true)
}

fn field(s: &str, sep: char) -> String {
    if s.contains([sep, '"', '\n', '\r']) || s.starts_with(' ') || s.ends_with(' ') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

/// The shot list as CSV text.
pub fn export(scene: &Scene, semicolon: bool) -> String {
    let sep = if semicolon { ';' } else { ',' };
    let groups: Vec<(u64, String)> = scene
        .shots
        .groups
        .iter()
        .filter_map(|g| scene.pass_group(*g).map(|grp| (*g, grp.name.clone())))
        .collect();
    let mut extra: Vec<String> = Vec::new();
    for sh in &scene.shots.shots {
        for k in sh.extra.keys() {
            if !extra.contains(k) {
                extra.push(k.clone());
            }
        }
    }
    let mut head: Vec<String> = FIXED.iter().map(|s| s.to_string()).collect();
    head.extend(groups.iter().map(|(_, n)| n.clone()));
    let actors = &scene.shots.actors;
    head.extend(
        actors
            .iter()
            .map(|a| format!("{ACTION_PREFIX}{}", actor_text(scene, *a))),
    );
    head.extend(extra.iter().cloned());
    let mut out = String::new();
    let line = |cells: Vec<String>, out: &mut String| {
        let row: Vec<String> = cells.iter().map(|c| field(c, sep)).collect();
        out.push_str(&row.join(&sep.to_string()));
        out.push('\n');
    };
    line(head, &mut out);
    for sh in &scene.shots.shots {
        let mut cells = fixed_cells(scene, sh);
        for (g, _) in &groups {
            let names: Vec<String> = sh
                .passes
                .get(g)
                .into_iter()
                .flatten()
                .filter_map(|p| scene.pass_group(*g)?.pass(*p).map(|p| p.name.clone()))
                .collect();
            cells.push(names.join(&LIST_SEPARATOR.to_string()));
        }
        for actor in actors {
            let pick = sh.actions.get(actor);
            cells.push(pick.map_or(String::new(), |x| action_text(scene, *actor, *x)));
        }
        for k in &extra {
            cells.push(sh.extra.get(k).cloned().unwrap_or_default());
        }
        line(cells, &mut out);
    }
    out
}

/// One shot's cells for the FIXED columns, in their order.
fn fixed_cells(scene: &Scene, sh: &Shot) -> Vec<String> {
    let camera = sh
        .camera
        .and_then(|c| scene.item(c))
        .map(|i| i.name.clone())
        .unwrap_or_default();
    vec![
        sh.code.clone(),
        sh.name.clone(),
        frames_text(sh.frames),
        camera,
        sh.status.clone(),
        sh.note.clone(),
        if sh.render { "yes".into() } else { "no".into() },
    ]
}

/// What one column means.
#[derive(Clone, Debug, PartialEq)]
enum Column {
    Fixed(&'static str),
    Group(u64),
    /// A `group:` column whose pass group doesn't exist yet (`create`
    /// makes it).
    NewGroup(String),
    /// A `group:` column whose pass group doesn't exist, without create:
    /// reported and left out.
    MissingGroup(String),
    /// An actor's column.
    Action(u64),
    /// An `action:` column whose actor doesn't exist: reported and left out.
    MissingActor(String),
    Extra(String),
}

fn columns(scene: &Scene, head: &[String], create: bool) -> Vec<Column> {
    head.iter()
        .map(|h| {
            let t = h.trim();
            if let Some(f) = FIXED.iter().find(|f| f.eq_ignore_ascii_case(t)) {
                return Column::Fixed(f);
            }
            if let Some(name) = t.strip_prefix(ACTION_PREFIX).map(str::trim) {
                return match find_actor(scene, name) {
                    Some(id) => Column::Action(id),
                    None => Column::MissingActor(name.to_owned()),
                };
            }
            let named = t.strip_prefix(NEW_GROUP_PREFIX).map(str::trim);
            let name = named.unwrap_or(t);
            match scene
                .render_passes
                .groups
                .iter()
                .find(|g| g.name.eq_ignore_ascii_case(name))
            {
                Some(g) => Column::Group(g.id),
                None if named.is_some() && create => Column::NewGroup(name.to_owned()),
                None if named.is_some() => Column::MissingGroup(name.to_owned()),
                None => Column::Extra(t.to_owned()),
            }
        })
        .collect()
}

/// Reads `text` into the shot list as one undo step (or only reports
/// with `dry`). Rows are matched by code; new codes make new shots. With
/// `create`, missing passes and `group:` columns are made.
pub fn import(e: &mut Editor, text: &str, create: bool, dry: bool) -> Result<String> {
    let sep = csv_separator(text);
    let rows: Vec<Vec<String>> = csv_rows_by(text, sep)
        .into_iter()
        .filter(|r| !r.iter().all(|c| c.trim().is_empty()))
        .filter(|r| !r.first().is_some_and(|c| c.trim_start().starts_with('#')))
        .collect();
    let Some((head, body)) = rows.split_first() else {
        return Err("The CSV has no header row".into());
    };
    if !head.iter().any(|h| h.trim().eq_ignore_ascii_case("code")) {
        return Err("The CSV needs a code column (the key each shot is matched by)".into());
    }
    let mut scene = e.scene.clone();
    let mut report = Report::default();
    let cols = columns(&scene, head, create);
    for col in &cols {
        match col {
            Column::NewGroup(n) => report.created.push(format!("pass group {n}")),
            Column::MissingActor(n) => report.missing.push(format!("actor {n}")),
            Column::MissingGroup(n) => report.unknown.push(format!("pass group {n}")),
            _ => {}
        }
    }
    make_new_groups(&mut scene, &cols)?;
    let cols = columns(&scene, head, create);
    for row in body {
        import_row(&mut scene, &cols, row, create, &mut report)?;
    }
    let text = report.text(dry);
    if dry {
        return Ok(text);
    }
    step(e, "Import Shot List", move |s| {
        *s = scene;
        Ok(())
    })?;
    Ok(text)
}

fn make_new_groups(scene: &mut Scene, cols: &[Column]) -> Result<()> {
    for c in cols {
        let Column::NewGroup(n) = c else {
            continue;
        };
        if scene.render_passes.groups.len() >= crate::render_passes::MAX_GROUPS {
            return Err("Too many pass groups".into());
        }
        let id = new_id(scene)?;
        scene
            .render_passes
            .groups
            .push(crate::render_passes::PassGroup {
                id,
                name: n.clone(),
                channels: Vec::new(),
                items: Vec::new(),
                passes: Vec::new(),
                active: None,
                base: BTreeMap::new(),
                output: false,
            });
    }
    Ok(())
}

#[derive(Default)]
struct Report {
    added: usize,
    changed: usize,
    created: Vec<String>,
    unknown: Vec<String>,
    /// Not found, and an import never makes them: actors and actions.
    missing: Vec<String>,
}

impl Report {
    fn text(&self, dry: bool) -> String {
        let verb = if dry { "Would add" } else { "Added" };
        let mut t = format!("{verb} {} shots, updated {}", self.added, self.changed);
        if !self.created.is_empty() {
            t.push_str(&format!("; made {}", self.created.join(", ")));
        }
        if !self.unknown.is_empty() {
            t.push_str(&format!(
                "; not found (import with create to make them): {}",
                self.unknown.join(", ")
            ));
        }
        if !self.missing.is_empty() {
            t.push_str(&format!("; not in the scene: {}", self.missing.join(", ")));
        }
        t
    }
}

fn cell<'a>(cols: &[Column], row: &'a [String], name: &str) -> Option<&'a str> {
    cols.iter()
        .position(|c| matches!(c, Column::Fixed(f) if *f == name))
        .and_then(|i| row.get(i))
        .map(|s| s.trim())
}

fn import_row(
    s: &mut Scene,
    cols: &[Column],
    row: &[String],
    create: bool,
    report: &mut Report,
) -> Result<()> {
    let Some(code) = cell(cols, row, "code").filter(|c| !c.is_empty()) else {
        return Ok(());
    };
    let id = match find_shot(s, code) {
        Some(id) => {
            report.changed += 1;
            id
        }
        None => {
            report.added += 1;
            add_shot(s, code, None)?
        }
    };
    for (i, col) in cols.iter().enumerate() {
        let value = row.get(i).map(|v| v.trim()).unwrap_or("");
        match col {
            Column::Fixed(f) => fixed_cell(s, id, f, value, report)?,
            Column::Group(g) => group_cell(s, id, *g, value, create, report)?,
            Column::Action(actor) => action_cell(s, id, *actor, value, report)?,
            Column::Extra(k) => {
                if k.len() > super::shot_list::MAX_TEXT || value.len() > super::shot_list::MAX_TEXT
                {
                    return Err(format!("Column {k} is too long"));
                }
                let sh = shot_mut(s, id)?;
                if value.is_empty() {
                    sh.extra.remove(k);
                } else {
                    sh.extra.insert(k.clone(), value.to_owned());
                }
            }
            Column::NewGroup(_) | Column::MissingGroup(_) | Column::MissingActor(_) => {}
        }
    }
    Ok(())
}

fn shot_mut(s: &mut Scene, id: u64) -> Result<&mut Shot> {
    s.shots.shot_mut(id).ok_or_else(|| format!("No shot {id}"))
}

fn fixed_cell(s: &mut Scene, id: u64, f: &str, value: &str, report: &mut Report) -> Result<()> {
    let code = s.shots.shot(id).map(|x| x.code.clone()).unwrap_or_default();
    let long = value.len() > super::shot_list::MAX_TEXT && f != "note";
    if long || value.len() > super::shot_list::MAX_NOTE {
        return Err(format!("Shot {code}: {f} is too long"));
    }
    match f {
        "name" => shot_mut(s, id)?.name = value.to_owned(),
        "status" => shot_mut(s, id)?.status = value.to_owned(),
        "note" => shot_mut(s, id)?.note = value.to_owned(),
        "frames" => {
            shot_mut(s, id)?.frames =
                parse_frames(value).map_err(|err| format!("Shot {code}: {err}"))?;
        }
        "render" => {
            shot_mut(s, id)?.render = !matches!(
                value.to_ascii_lowercase().as_str(),
                "no" | "0" | "false" | "off" | "nein"
            );
        }
        "camera" => {
            let cam = find_camera(s, value).ok().flatten();
            if cam.is_none() && !value.is_empty() {
                report.unknown.push(format!("camera {value}"));
            }
            shot_mut(s, id)?.camera = cam;
        }
        _ => {}
    }
    Ok(())
}

fn group_cell(
    s: &mut Scene,
    id: u64,
    g: u64,
    value: &str,
    create: bool,
    report: &mut Report,
) -> Result<()> {
    if !s.shots.groups.contains(&g) {
        s.shots.groups.push(g);
    }
    let group = s.pass_group(g).map(|x| x.name.clone()).unwrap_or_default();
    let mut picks = Vec::new();
    for name in value
        .split(LIST_SEPARATOR)
        .map(str::trim)
        .filter(|n| !n.is_empty())
    {
        let p = match find_pass(s, g, name) {
            Some(p) => p,
            None if create => {
                report.created.push(format!("{group} {name}"));
                new_pass(s, g, name)?
            }
            None => {
                report.unknown.push(format!("{group} {name}"));
                continue;
            }
        };
        if !picks.contains(&p) {
            picks.push(p);
        }
    }
    let sh = shot_mut(s, id)?;
    let old = sh.passes.get(&g).cloned().unwrap_or_default();
    if picks.is_empty() {
        sh.passes.remove(&g);
    } else {
        sh.passes.insert(g, picks.clone());
    }
    if old != picks {
        sh.skip.clear();
    }
    Ok(())
}

/// The action shot `id` picks for `actor`, from its CSV cell.
fn action_cell(s: &mut Scene, id: u64, actor: u64, value: &str, report: &mut Report) -> Result<()> {
    if !s.shots.actors.contains(&actor) {
        s.shots.actors.push(actor);
    }
    let pick = match value {
        "" => None,
        _ => find_shot_action(s, actor, value),
    };
    if pick.is_none() && !value.is_empty() {
        let missing = format!("action {} {value}", actor_text(s, actor));
        report.missing.push(missing);
    }
    let sh = shot_mut(s, id)?;
    match pick {
        Some(p) => sh.actions.insert(actor, p),
        None => sh.actions.remove(&actor),
    };
    Ok(())
}

/// An empty pass called `name` in group `g` (it changes no value yet).
fn new_pass(s: &mut Scene, g: u64, name: &str) -> Result<u64> {
    let id = new_id(s)?;
    let grp = s
        .render_passes
        .groups
        .iter_mut()
        .find(|x| x.id == g)
        .ok_or("pass group gone")?;
    if grp.passes.len() >= crate::render_passes::MAX_PASSES {
        return Err(format!("{} has too many passes", grp.name));
    }
    grp.passes.push(crate::render_passes::RenderPass {
        id,
        name: name.to_owned(),
        render: true,
        values: BTreeMap::new(),
    });
    Ok(id)
}
