//! Themed monkey sessions (QA plan, provisional): the same random user as
//! `monkey_tests.rs`, held to one area's commands, so a run spends its
//! steps where bugs in that area come from (sequences of modeling, UV,
//! rigging or scene-item commands) instead of spreading them over every
//! command in the registry. Every step still checks the same things: no
//! panic, valid meshes, saves and reopens to the same bytes, and undoing
//! everything gives back the start.
//!
//! Opt-in, for scheduled runs:
//! `OPERANDI_MONKEY_THEME=<modeling|uv|rigging|scene> OPERANDI_MONKEY_SEEDS=<n> cargo test --locked -p operandi-app monkey_theme -- --ignored`
//! A failure prints its seed, theme and steps; replay it with the same
//! variables and `OPERANDI_MONKEY_FIRST=<seed> OPERANDI_MONKEY_SEEDS=1`.
use super::monkey_tests::{lines, session_in};
use crate::command_contract_tests::Setup;

/// Steps in one session, as in the ordinary monkey run.
const STEPS: usize = 40;
/// Seeds per theme when `OPERANDI_MONKEY_SEEDS` isn't set.
const DEFAULT_SEEDS: u64 = 200;
/// Themed seeds start here, apart from the ordinary runs' 1..2,999, so a
/// printed seed says which run found it.
const FIRST_SEED: u64 = 100_000;

/// Command-name prefixes for each theme. A line belongs to a theme when
/// its command starts with one of them; plain-word commands ("Fill Quads")
/// belong to modeling.
const THEMES: &[(&str, &[&str])] = &[
    (
        "modeling",
        &[
            "poly.",
            "edge.",
            "edges.",
            "vert.",
            "mesh.",
            "operandi.mesh.",
            "select.",
            "lock.",
            "hide.",
        ],
    ),
    (
        "rigging",
        &[
            "operandi.acs.",
            "operandi.rig.",
            "operandi.skel.",
            "operandi.skin.",
            "operandi.ik.",
            "item.parent",
            "operandi.key.",
        ],
    ),
    (
        "scene",
        &[
            "item.",
            "operandi.pass.",
            "operandi.channelSet.",
            "operandi.transform.",
            "poly.setMaterial",
            "reference.",
            "operandi.key.",
        ],
    ),
    ("uv", &["operandi.uv.", "operandi.uvMap.", "uv.", "select."]),
];

/// The monkey's lines that belong to `theme`.
fn theme_lines(theme: &str) -> Vec<String> {
    let prefixes = THEMES
        .iter()
        .find(|(name, _)| *name == theme)
        .unwrap_or_else(|| {
            panic!(
                "theme is one of {:?}",
                THEMES.iter().map(|t| t.0).collect::<Vec<_>>()
            )
        })
        .1;
    let plain_word = |line: &str| line.split(' ').next().is_some_and(|w| !w.contains('.'));
    lines()
        .into_iter()
        .filter(|l| {
            prefixes.iter().any(|p| l.starts_with(p)) || (theme == "modeling" && plain_word(l))
        })
        .collect()
}

fn env_u64(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

#[test]
fn every_theme_has_commands_to_pick_from() {
    for (theme, _) in THEMES {
        let n = theme_lines(theme).len();
        assert!(n >= 10, "{theme}: only {n} commands");
    }
}

#[test]
#[ignore = "themed long run: OPERANDI_MONKEY_THEME=modeling OPERANDI_MONKEY_SEEDS=200 cargo test --locked -p operandi-app monkey_theme -- --ignored"]
fn monkey_theme_long_run() {
    let theme = std::env::var("OPERANDI_MONKEY_THEME").unwrap_or_else(|_| "modeling".into());
    let lines = theme_lines(&theme);
    let first = env_u64("OPERANDI_MONKEY_FIRST", FIRST_SEED);
    let count = env_u64("OPERANDI_MONKEY_SEEDS", DEFAULT_SEEDS);
    // Rigging sessions start from a box with nothing selected, as a rig
    // does; the others let the seed pick, as the ordinary run does.
    let fixed = (theme == "rigging").then_some(Setup::Nothing);
    let failures: Vec<String> = (first..first + count)
        .filter_map(|seed| session_in(fixed, seed, STEPS, &lines).err())
        .map(|f| format!("theme {theme}, {f}"))
        .collect();
    println!(
        "MONKEY_THEME {theme}: {count} sessions, {} failed, {} commands",
        failures.len(),
        lines.len()
    );
    assert!(
        failures.is_empty(),
        "\n{} of {count} {theme} sessions failed:\n\n{}\n",
        failures.len(),
        failures.join("\n\n")
    );
}
