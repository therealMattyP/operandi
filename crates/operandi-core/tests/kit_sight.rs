//! Kit sight (docs/KITS.md "Kit sight"): for each kind of state the
//! interface shows, how a kit reads it, how it hears it changed and what
//! changes it, so a kit can see what a person sees.
//!
//! The list below and the doc's table must agree. A row may leave a place
//! empty only with a reason, every function, query and event it names must
//! exist, every event `operandi.on` offers must be in some row, and every
//! row's code anchor must still be there. New state on screen needs a row
//! here and in the doc; the pull request template asks for it.
use std::collections::BTreeSet;
use std::path::Path;

struct Sight {
    /// The state, as the doc's first column says it.
    state: &'static str,
    /// How a kit reads it: an `operandi` function ("selection()") or a
    /// query command. "" when it can't.
    read: &'static str,
    /// The `operandi.on` kinds that say it changed.
    hear: &'static [&'static str],
    /// An `operandi` function or a command that changes it, or "".
    change: &'static str,
    /// What is missing, and why. Required when a place above is empty.
    gap: &'static str,
    /// Where the state lives: a file from the repository root and a piece
    /// of text in it.
    anchor: (&'static str, &'static str),
}

include!("kit_sight/rows.rs");

fn read(path: &str) -> String {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(repo.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn operandi_py() -> String {
    read("crates/operandi-python/src/operandi.py")
}

/// The kinds `operandi.on` takes.
fn change_kinds(py: &str) -> BTreeSet<String> {
    let start = py.find("_CHANGE_KINDS = (").expect("_CHANGE_KINDS");
    let tuple = &py[start..start + py[start..].find(')').expect("end of _CHANGE_KINDS")];
    tuple
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

/// Whether `operandi.py` has this function; "settings.get" is a method.
fn has_function(py: &str, name: &str) -> bool {
    match name.split_once('.') {
        None => py.contains(&format!("\ndef {name}(")),
        Some((class, method)) => {
            let Some(start) = py.find(&format!("\nclass {class}:")) else {
                return false;
            };
            let body = &py[start + 1..];
            let body = &body[..body.find("\nclass ").unwrap_or(body.len())];
            body.contains(&format!("    def {method}("))
        }
    }
}

fn has_command(name: &str) -> bool {
    operandi_core::command_registry::COMMANDS
        .iter()
        .any(|c| c.name == name)
}

/// The window's own commands, which the core's registry doesn't list.
const APP_COMMANDS: &[(&str, &str)] = &[(
    "operandi.paint.set",
    "crates/operandi-app/src/painting_ui/painting_brush.rs",
)];

fn exists(py: &str, way: &str) -> bool {
    if let Some(function) = way.strip_suffix("()") {
        return has_function(py, function);
    }
    has_command(way)
        || APP_COMMANDS
            .iter()
            .any(|(name, file)| *name == way && read(file).contains(&format!("\"{name}\"")))
}

/// A cell of the doc's table: "-" when empty.
fn cell(text: &str) -> String {
    if text.is_empty() {
        "-".to_owned()
    } else {
        text.to_owned()
    }
}

#[test]
fn the_doc_table_matches_the_list() {
    let doc = read("docs/KITS.md");
    let start = doc
        .find("\n## Kit sight\n")
        .expect("docs/KITS.md has a \"## Kit sight\" section");
    let section = &doc[start + 1..];
    let section = &section[..section[3..].find("\n## ").map_or(section.len(), |e| e + 3)];
    let got: Vec<Vec<String>> = section
        .lines()
        .filter(|l| l.starts_with('|'))
        .skip(2) // header and |---|
        .map(|l| {
            l.trim_matches('|')
                .split('|')
                .map(|c| c.trim().replace('`', ""))
                .collect()
        })
        .collect();
    let want: Vec<Vec<String>> = SIGHT
        .iter()
        .map(|s| {
            vec![
                s.state.to_owned(),
                cell(s.read),
                cell(&s.hear.join(", ")),
                cell(s.change),
                cell(s.gap),
            ]
        })
        .collect();
    for (got, want) in got.iter().zip(&want) {
        assert_eq!(
            got, want,
            "docs/KITS.md \"Kit sight\" and kit_sight/rows.rs"
        );
    }
    assert_eq!(got.len(), want.len(), "a row is in one list only");
}

#[test]
fn an_empty_place_has_a_reason() {
    for s in SIGHT {
        let missing = s.read.is_empty() || s.hear.is_empty() || s.change.is_empty();
        assert!(
            !missing || !s.gap.is_empty(),
            "\"{}\" can't be read, heard or changed: say what is missing and why",
            s.state
        );
    }
}

#[test]
fn every_way_a_row_names_exists() {
    let py = operandi_py();
    let kinds = change_kinds(&py);
    for s in SIGHT {
        for way in [s.read, s.change] {
            assert!(
                way.is_empty() || exists(&py, way),
                "\"{}\": there is no {way}",
                s.state
            );
        }
        for kind in s.hear {
            assert!(
                kinds.contains(*kind),
                "\"{}\": operandi.on has no {kind}",
                s.state
            );
        }
    }
}

#[test]
fn every_kind_of_change_is_in_a_row() {
    for kind in change_kinds(&operandi_py()) {
        assert!(
            SIGHT.iter().any(|s| s.hear.contains(&kind.as_str())),
            "operandi.on takes \"{kind}\", but no Kit sight row names it: add it to one"
        );
    }
}

#[test]
fn every_row_points_at_code_that_exists() {
    for s in SIGHT {
        let (file, text) = s.anchor;
        assert!(
            read(file).contains(text),
            "\"{}\": {file} no longer has `{text}`. Point the row at where that state lives now",
            s.state
        );
    }
}
