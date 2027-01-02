//! Bridge parity (docs/KITS.md "Kit sight"): what an MCP client can do, a
//! script or kit can do too, or the list below says why not.
//!
//! Every tool `Bridge::tool_definitions` lists needs an `operandi` function
//! of the same name, or a row here: the function or command that stands in,
//! or what is missing. A row goes stale, and fails, once its tool is gone
//! or a function of that name exists.
use operandi_mcp::bridge::Bridge;
use operandi_mcp::script_host::CALLS;
use std::collections::BTreeSet;

enum Instead {
    /// Another `operandi` function does it.
    Function(&'static str),
    /// `operandi.run` or `operandi.query` of this command does it.
    Command(&'static str),
    /// A script can't do all of it: what is missing.
    Gap(&'static str),
    /// There is nothing for a script to do: why.
    NotNeeded(&'static str),
}
use Instead::*;

/// Sorted by tool name.
const OTHER: &[(&str, Instead)] = &[
    ("app_command", Function("run")),
    ("command_run", Function("run")),
    ("graph_can_connect", Command("operandi.graph.canConnect")),
    ("graph_kinds", Command("operandi.graph.kinds")),
    ("graph_query", Command("operandi.graph.query")),
    ("graph_types", Command("operandi.graph.types")),
    ("help_point", Command("operandi.help.showWhere")),
    (
        "lesson",
        Gap(
            "`operandi.help.lessons` starts a built-in lesson, but a script can't hand one over or read how far it got",
        ),
    ),
    (
        "online_library",
        Gap("searching the online libraries and reading what a search found"),
    ),
    ("panel_show", Command("operandi.panel.show")),
    (
        "pointer_stroke",
        NotNeeded("drives the mouse to test the app; a kit calls the tool itself with tool_run"),
    ),
    (
        "pymeshop_help",
        NotNeeded("notes for an agent writing a Python Mesh Op"),
    ),
    (
        "pymeshop_presets",
        NotNeeded("example scripts for an agent to start from"),
    ),
    ("python_run", NotNeeded("a script is already Python")),
    (
        "render",
        Gap(
            "`render` can be run, but not with a size, samples or output file, and nothing waits for the picture",
        ),
    ),
    ("scene_import", Function("import_file")),
    ("scene_load", Command("scene.open")),
    ("scene_new", Command("scene.new")),
    (
        "scene_revert",
        Gap("throwing away unsaved changes and reopening the file"),
    ),
    ("scene_save", Command("scene.saveAs")),
    (
        "view_set",
        Gap(
            "`view3d.shadingStyle` sets the style; looking through a camera and the display options can't be set",
        ),
    ),
    (
        "viewport_capture",
        Gap("a picture of a viewport as the person sees it"),
    ),
];

const OPERANDI_PY: &str = include_str!("../../operandi-python/src/operandi.py");

fn functions() -> BTreeSet<&'static str> {
    OPERANDI_PY
        .lines()
        .filter_map(|l| l.strip_prefix("def ")?.split('(').next())
        .filter(|name| !name.starts_with('_'))
        .collect()
}

fn tools() -> BTreeSet<String> {
    Bridge::tool_definitions()
        .iter()
        .map(|t| t["name"].as_str().expect("a tool has a name").to_owned())
        .collect()
}

#[test]
fn every_bridge_tool_has_a_script_way_or_a_reason() {
    let functions = functions();
    let without: Vec<String> = tools()
        .into_iter()
        .filter(|t| !functions.contains(t.as_str()))
        .filter(|t| !OTHER.iter().any(|(name, _)| name == t))
        .collect();
    assert!(
        without.is_empty(),
        "MCP tools with no operandi function: {without:?}. Add the function to operandi.py \
         (and script_host::CALLS), or say in OTHER what a script does instead or can't do"
    );
}

#[test]
fn every_row_is_current() {
    let (functions, tools) = (functions(), tools());
    assert!(
        OTHER.windows(2).all(|w| w[0].0 < w[1].0),
        "keep OTHER sorted"
    );
    for (name, instead) in OTHER {
        assert!(tools.contains(*name), "{name} isn't an MCP tool any more");
        assert!(
            !functions.contains(name),
            "operandi.{name} exists now: drop its row"
        );
        match instead {
            Function(f) => assert!(functions.contains(f), "{name}: no operandi.{f}"),
            Command(c) => assert!(
                operandi_core::command_registry::COMMANDS
                    .iter()
                    .any(|entry| entry.name == *c)
                    || APP_COMMANDS.contains(c),
                "{name}: no command {c}"
            ),
            Gap(why) | NotNeeded(why) => assert!(!why.is_empty(), "{name}: say why"),
        }
    }
}

/// The window's own commands, which the core's registry doesn't list.
const APP_COMMANDS: &[&str] = &["operandi.panel.show"];

/// A function that runs a bridge call must name one scripts may make.
#[test]
fn every_bridge_call_a_function_makes_is_allowed() {
    for call in OPERANDI_PY.split("_bridge(\"").skip(1) {
        let name = call.split('"').next().unwrap_or_default();
        assert!(
            CALLS.contains(&name),
            "operandi.py calls _bridge(\"{name}\"), which script_host::CALLS doesn't allow"
        );
    }
}
