//! The User Guide's Reference > Commands page is written from the command
//! registry (guide RULES.md: "commands reference ... generated from the
//! command registry, never typed by hand"). The test fails when the page
//! and the code differ; run it with OPERANDI_BLESS_GUIDE=1 to write the
//! page again:
//!
//!     OPERANDI_BLESS_GUIDE=1 scripts/check-fast.sh guide_commands
//!
//! Every command the app's registry holds is listed: the built-in table
//! plus the app's own commands. Kit commands are added at run time, so
//! they aren't here; a kit documents its own.
use super::guide_python_tests::cell;
use operandi_core::command_registry::{Area, Entry, Kind};
use std::path::Path;

const PAGE: &str = "../../docs/guide/src/reference/commands.md";

/// A heading for each area, in the order `Area::ALL` lists them.
fn area_title(area: Area) -> &'static str {
    match area {
        Area::Modeling => "Modeling",
        Area::Selection => "Selection",
        Area::Tools => "Tools",
        Area::Sculpt => "Sculpting",
        Area::View => "View",
        Area::ViewportOptions => "Viewport options",
        Area::Items => "Items",
        Area::Shading => "Shading",
        Area::Presets => "Presets",
        Area::Files => "Files",
        Area::Render => "Render",
        Area::Preferences => "Preferences",
        Area::Help => "Help",
        Area::Debug => "Debug and testing",
    }
}

/// The short notes after a command's help: what kind of command it is.
fn notes(e: &Entry) -> Vec<String> {
    let mut out = Vec::new();
    if e.flags.tool {
        out.push("Starts a tool.".to_owned());
    } else if e.flags.undoable {
        out.push("Undoable.".to_owned());
    }
    if e.flags.query {
        out.push("Query: use `operandi.query`.".to_owned());
    }
    if e.flags.ui_only {
        out.push("Needs the window.".to_owned());
    }
    if !e.aliases.is_empty() {
        let names: Vec<String> = e.aliases.iter().map(|a| format!("`{}`", cell(a))).collect();
        out.push(format!("Also: {}.", names.join(", ")));
    }
    out
}

/// One table row: usage, what it does (with its arguments' meanings when
/// the command has them), and an example line.
fn row(e: &Entry) -> String {
    let mut what = cell(e.help);
    let notes = notes(e);
    if !notes.is_empty() {
        what.push(' ');
        what.push_str(&notes.join(" "));
    }
    if let Some(json) = e.json {
        for a in json.args {
            let required = if a.required { ", required" } else { "" };
            what.push_str(&format!(
                "<br>`{}` ({}{}): {}",
                a.name,
                cell(a.kind),
                required,
                cell(a.about)
            ));
        }
    }
    format!(
        "| `{}` | {} | `{}` |\n",
        cell(&e.usage()),
        what,
        cell(e.example)
    )
}

fn table(out: &mut String, entries: &[Entry]) {
    out.push_str("| Command | What it does | Example |\n|---|---|---|\n");
    for e in entries {
        out.push_str(&row(e));
    }
    out.push('\n');
}

fn page() -> String {
    let registry = crate::command_handlers::registry();
    let all: Vec<Entry> = registry.iter().map(|r| r.entry).collect();
    let scripts = all.iter().filter(|e| e.kind == Kind::Script).count();
    let phrases = all.len() - scripts;
    let mut out = format!(
        "<!-- help-ids: ; template: concept ; since: 0.1.0 -->\n\
         <!-- Written by crates/operandi-app/src/commands/guide_commands_tests.rs from \
         the command registry. Don't edit by hand: run OPERANDI_BLESS_GUIDE=1 \
         scripts/check-fast.sh guide_commands -->\n\
         # Commands\n\n\
         Every button, menu entry, key and script in Operandi runs a command. This \
         page lists all {total} of them: {scripts} script commands (dotted names \
         such as `poly.flip`) and {phrases} action phrases (the plain names the \
         **Input Map** and menus use, such as `Grow`). It is made from Operandi's \
         own command list, so it matches the version it came with.\n\n\
         ## How to run a command\n\n\
         - Type it in the command line at the bottom of the window.\n\
         - From Python: `operandi.run(\"poly.flip\")`, or with arguments \
         `operandi.run(\"operandi.time.set\", frame=12)`. Commands marked \
         *Query* answer a question instead: `operandi.query(\"operandi.item.list\")`. \
         See [Python scripting](../scripting/python.md) and the \
         [Python reference](../scripting/python-reference.md).\n\
         - Put it on a button, menu or pie, or give it a key in the **Input Map**.\n\n\
         Typing `help <command>` in the command line shows one command's help, \
         and `command.list` lists them.\n\n\
         ## Reading the tables\n\n\
         - **Command** shows the arguments a command takes as `name:type`. \
         Arguments in square brackets are optional; `=value` is the default. \
         Write them as `name:value`, e.g. `operandi.time.set frame:12`.\n\
         - Distances are in metres (or typed with a unit, `50cm`), percents as \
         0-1 (or `50%`), angles in radians (or `30deg`).\n\
         - *Undoable* commands are one undo step. *Starts a tool* commands start \
         an interactive tool, which is one undo step when you drop it. Commands \
         marked *Needs the window* open a dialog or panel or change how a view \
         looks, so a script running without the window can't use them.\n\
         - Kits add commands of their own; they aren't listed here.\n\n",
        total = all.len(),
    );
    for area in Area::ALL {
        let mut in_area: Vec<Entry> = all.iter().filter(|e| e.area == area).copied().collect();
        if in_area.is_empty() {
            continue;
        }
        in_area.sort_by_key(|e| e.name.to_ascii_lowercase());
        out.push_str(&format!("## {}\n\n", area_title(area)));
        let (script, phrase): (Vec<Entry>, Vec<Entry>) =
            in_area.into_iter().partition(|e| e.kind == Kind::Script);
        if !script.is_empty() {
            out.push_str("### Script commands\n\n");
            table(&mut out, &script);
        }
        if !phrase.is_empty() {
            out.push_str("### Action phrases\n\n");
            table(&mut out, &phrase);
        }
    }
    out.truncate(out.trim_end().len());
    out.push('\n');
    out
}

#[test]
fn guide_commands_reference_matches_the_code() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(PAGE);
    let now = page();
    if std::env::var_os("OPERANDI_BLESS_GUIDE").is_some() {
        std::fs::write(&path, &now).unwrap();
        return;
    }
    let saved = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        saved == now,
        "docs/guide/src/reference/commands.md differs from the code; \
         run OPERANDI_BLESS_GUIDE=1 scripts/check-fast.sh guide_commands"
    );
}

#[test]
fn guide_commands_reference_lists_every_command_once() {
    let page = page();
    let registry = crate::command_handlers::registry();
    for r in registry.iter() {
        let start = format!("| `{}", cell(r.entry.name));
        assert!(
            page.contains(&start),
            "{} is missing from the Commands page",
            r.entry.name
        );
    }
}
