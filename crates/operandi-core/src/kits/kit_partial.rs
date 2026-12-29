//! Reading an installed kit that has a mistake in one of its parts.
//!
//! The manifest is strict (`kit_manifest.rs`): a typo is reported, never
//! ignored. For an installed kit a mistake in one command, menu entry,
//! panel, view, Properties section, form or key leaves out that part and
//! the parts that run it, and the kit lists each as a problem; the rest
//! loads. A part is left out whole: a command never runs with an argument
//! Operandi couldn't read.
//!
//! Everything else still stops the kit: what it is (`[kit]`), what it
//! reaches (`[permissions]`), its programs, and what a scene can hold
//! (items, materials, mesh operations). Installing and packing a kit stay
//! strict throughout, so its author hears first.
use super::kit_manifest::KitManifest;
use crate::Result;
use serde::de::DeserializeOwned;
use std::collections::BTreeSet;
use toml::{Table, Value};

/// A kit's manifest and what was left out of it, a sentence each.
#[derive(Clone, Debug)]
pub struct Partial {
    pub manifest: KitManifest,
    pub problems: Vec<String>,
}

/// The tables a mistake can be left out of, and what messages call a row.
/// Commands come first: the others name them.
const PARTS: [(&str, &str); 7] = [
    ("command", COMMAND),
    ("menu", "Menu entry"),
    ("panel", "Panel"),
    ("view", "View"),
    ("properties", "Properties section"),
    ("form", "Form"),
    ("keymap", "Key"),
];

/// What messages call a `[[command]]`.
const COMMAND: &str = "Command";
/// What messages call a `[[python.command]]`.
const PYTHON_COMMAND: &str = "Python command";

/// What names a row, the first it has.
const NAMES: [&str; 6] = ["name", "path", "id", "label", "file", "chord"];

/// Reads `table` with `read` (which checks everything); when that fails,
/// leaves out the parts with a mistake. An error is one no part can take
/// with it.
pub(super) fn read(table: Table, read: impl Fn(Table) -> Result<KitManifest>) -> Result<Partial> {
    if let Ok(manifest) = read(table.clone()) {
        return Ok(Partial {
            manifest,
            problems: Vec::new(),
        });
    }
    let mut rest = table;
    let python = rest
        .get_mut("python")
        .and_then(Value::as_table_mut)
        .map(|python| take_rows(python, "command"))
        .unwrap_or_default();
    let parts = PARTS.map(|(key, what)| (key, what, take_rows(&mut rest, key)));
    let mut reader = Reader {
        manifest: read(rest)?,
        gone: BTreeSet::new(),
        problems: Vec::new(),
    };
    reader.add(python, PYTHON_COMMAND, |m| {
        // These rows came out of `[python]`, so the manifest has one.
        &mut m.python.get_or_insert_with(no_python).commands
    });
    for (key, what, rows) in parts {
        match key {
            "command" => {
                reader.add(rows, what, |m| &mut m.commands);
                reader.drop_callers();
            }
            "menu" => reader.add(rows, what, |m| &mut m.menus),
            "panel" => reader.add(rows, what, |m| &mut m.panels),
            "view" => reader.add(rows, what, |m| &mut m.views),
            "properties" => reader.add(rows, what, |m| &mut m.properties),
            "form" => reader.add(rows, what, |m| &mut m.forms),
            _ => reader.add(rows, what, |m| &mut m.keymaps),
        }
    }
    Ok(Partial {
        manifest: reader.manifest,
        problems: reader.problems,
    })
}

fn no_python() -> super::kit_manifest::PythonDecl {
    super::kit_manifest::PythonDecl {
        path: String::new(),
        commands: Vec::new(),
    }
}

/// Takes the rows of `[[key]]` out of `table`. Something else under that
/// name stays, for the strict reader to refuse.
fn take_rows(table: &mut Table, key: &str) -> Vec<Table> {
    let all_rows = table
        .get(key)
        .and_then(Value::as_array)
        .is_some_and(|rows| rows.iter().all(Value::is_table));
    if !all_rows {
        return Vec::new();
    }
    let Some(Value::Array(rows)) = table.remove(key) else {
        return Vec::new();
    };
    rows.into_iter()
        .filter_map(|row| match row {
            Value::Table(row) => Some(row),
            _ => None,
        })
        .collect()
}

fn text<'a>(row: &'a Table, key: &str) -> Option<&'a str> {
    row.get(key).and_then(Value::as_str)
}

struct Reader {
    manifest: KitManifest,
    /// Commands left out, as lines name them, in lower case.
    gone: BTreeSet<String>,
    problems: Vec<String>,
}

impl Reader {
    /// Puts `rows` in the list `list` picks, one at a time, leaving out each
    /// that doesn't read or that the manifest's checks refuse.
    fn add<T: DeserializeOwned>(
        &mut self,
        rows: Vec<Table>,
        what: &str,
        list: impl Fn(&mut KitManifest) -> &mut Vec<T>,
    ) {
        for (i, mut row) in rows.into_iter().enumerate() {
            let own_name = NAMES.iter().find_map(|key| text(&row, key));
            let name = match own_name {
                Some(name) => format!("{what} \"{name}\""),
                None => format!("{what} {}", i + 1),
            };
            // How lines name it, when it is a command.
            let command = match (what, text(&row, "name")) {
                (COMMAND, Some(name)) => Some(name.to_owned()),
                (PYTHON_COMMAND, Some(name)) => Some(format!("{}.{name}", self.manifest.kit.id)),
                _ => None,
            };
            let added = self.without_gone(&name, &mut row).and_then(|()| {
                let part: T = Value::Table(row)
                    .try_into()
                    .map_err(|e: toml::de::Error| e.message().to_owned())?;
                list(&mut self.manifest).push(part);
                self.manifest.check().inspect_err(|_| {
                    list(&mut self.manifest).pop();
                })
            });
            if let Err(why) = added {
                self.problems.push(format!("{name} is left out: {why}"));
                if let Some(command) = command {
                    self.leave_out_command(&command);
                }
            }
        }
    }

    /// Remember a command that was left out, unless the kit has another of
    /// that name (the first of two is kept).
    fn leave_out_command(&mut self, name: &str) {
        let name = name.to_ascii_lowercase();
        let id = &self.manifest.kit.id;
        let mut python = self.manifest.python.iter().flat_map(|p| &p.commands);
        let kept = self
            .manifest
            .commands
            .iter()
            .any(|c| c.name.eq_ignore_ascii_case(&name))
            || python.any(|c| format!("{id}.{}", c.name).eq_ignore_ascii_case(&name));
        if !kept {
            self.gone.insert(name);
        }
    }

    /// The command `line` runs, if it was left out.
    fn gone_in<'a>(&self, line: &'a str) -> Option<&'a str> {
        let command = line.split_whitespace().next()?;
        self.gone
            .contains(&command.to_ascii_lowercase())
            .then_some(command)
    }

    /// Takes what runs a left-out command out of `row`: its buttons and
    /// choices, a view's region. An error when `row` itself is one.
    fn without_gone(&mut self, name: &str, row: &mut Table) -> Result<()> {
        for key in ["command", "line"] {
            if let Some(gone) = text(row, key).and_then(|line| self.gone_in(line)) {
                return Err(format!("{gone} is left out"));
            }
        }
        let mut problems = Vec::new();
        for (key, what) in [("button", "button"), ("choice", "choice")] {
            let Some(rows) = row.get_mut(key).and_then(Value::as_array_mut) else {
                continue;
            };
            rows.retain(|part| {
                let part = part.as_table();
                let line = part.and_then(|part| text(part, "command"));
                let Some(gone) = line.and_then(|line| self.gone_in(line)) else {
                    return true;
                };
                let label = part.and_then(|part| text(part, "label"));
                let label = label.unwrap_or_default();
                problems.push(format!(
                    "{name}: {what} \"{label}\" is left out: {gone} is left out"
                ));
                false
            });
        }
        if let Some(gone) = text(row, "region").and_then(|line| self.gone_in(line)) {
            problems.push(format!("{name}: region is left out: {gone} is left out"));
            row.remove("region");
        }
        self.problems.extend(problems);
        Ok(())
    }

    /// Leaves out the commands that run a left-out one, and those that run
    /// them: a command does all of its lines or isn't there.
    fn drop_callers(&mut self) {
        loop {
            let caller = self
                .manifest
                .commands
                .iter()
                .enumerate()
                .find_map(|(i, c)| {
                    let gone = c.run.iter().find_map(|line| self.gone_in(line))?;
                    Some((i, gone.to_owned()))
                });
            let Some((i, gone)) = caller else {
                return;
            };
            let name = self.manifest.commands.remove(i).name;
            self.problems.push(format!(
                "Command \"{name}\" is left out: it runs {gone}, which is left out"
            ));
            self.leave_out_command(&name);
        }
    }
}
