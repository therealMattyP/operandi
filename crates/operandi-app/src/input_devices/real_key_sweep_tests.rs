//! The list the nightly real-key sweep presses on the Mac
//! (`scripts/real-keys-sweep.json`), and what each press must run.
//!
//! `shortcut_spec_tests.rs` checks every specified shortcut inside the app's
//! key rules. That never meets the Mac menu bar, which once took Cmd+D for
//! itself (#1990). So the nightly presses the same shortcuts as real keys
//! in a real copy of the app (`scripts/real-keys.py --sweep`) and compares
//! the command records each press leaves (source "key") with this list.
//!
//! The expected lines come from pressing the key here, through the whole
//! frame (`draw`), with the same setup the Mac run makes: a 2 m box, the
//! row's selection mode, Select All, and the Move tool for rows marked `t`.
//! Left out, each for a reason the report can't fix:
//! - keys the Key Tester helper can't type yet (function keys, backtick,
//!   = and -, Home, the keypad ...). Adding them changes the helper, and a
//!   rebuilt helper needs the Mac permission again;
//! - presses that open a dialog or window (they would stop the run);
//! - presses whose result depends on where the pointer is: the real
//!   pointer is wherever the person left it, so a row is kept only when it
//!   runs the same with the pointer over the 3D view and outside the window.
//!
//! The list is checked in so the nightly needs no Rust. When a shortcut or
//! its command changes, rewrite it:
//! `OPERANDI_WRITE_REAL_KEYS=1 cargo test -p operandi-app real_key_sweep`.
use super::shortcut_spec_tests::{SPEC, on_each_row};
use crate::input_devices::input;
use crate::tests::{box_app, draw_held};
use crate::*;
use operandi_core::Source;
use serde_json::{Value, json};

const SIZE: Vec2 = vec2(1440., 900.);
const LIST: &str = "../../scripts/real-keys-sweep.json";

/// One press for the Mac run.
struct Press {
    spec: String,
    mode: char,
    tool: bool,
    keys: String,
    expect: Vec<String>,
}

/// The helper's name for `key` (tools/real-keys/KeyTester.swift), if it
/// can type it.
fn helper_key(key: &str) -> Option<String> {
    let named = match key {
        "Tab" => "tab",
        "Space" => "space",
        "Escape" => "escape",
        "Enter" | "Return" => "return",
        "Backspace" => "delete",
        "ArrowUp" => "up",
        "ArrowDown" => "down",
        "ArrowLeft" => "left",
        "ArrowRight" => "right",
        _ => "",
    };
    if !named.is_empty() {
        return Some(named.into());
    }
    let mut chars = key.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_alphanumeric() => Some(c.to_ascii_lowercase().to_string()),
        _ => None,
    }
}

/// A spec chord ("Cmd+Shift+Z", "Ctrl+D") as the helper's keys
/// ("cmd+shift+z", "ctrl+d"): Cmd is the Mac's Command key, Ctrl the real
/// Control key.
fn helper_chord(chord: &str) -> Option<String> {
    let parts: Vec<&str> = chord.split('+').collect();
    let (key, mods) = parts.split_last()?;
    let mut out = vec![];
    for m in mods {
        out.push(match *m {
            "Cmd" => "cmd",
            "Ctrl" => "ctrl",
            "Shift" => "shift",
            "Alt" => "alt",
            _ => return None,
        });
    }
    let key = helper_key(key)?;
    out.push(&key);
    Some(out.join("+"))
}

fn mode_of(c: char) -> Mode {
    match c {
        'V' => Mode::Vertex,
        'E' => Mode::Edge,
        'P' => Mode::Polygon,
        _ => Mode::Item,
    }
}

/// What pressing `chord` records (source "key" or "menu"), after the Mac
/// run's setup; `None` when it opens a dialog. `over_view` puts the
/// pointer over the 3D view first; otherwise it is outside the window.
fn records_after(chord: &str, mode: char, tool: bool, over_view: bool) -> Option<Vec<String>> {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = box_app();
    a.run(Command::Mode(mode_of(mode)));
    a.execute_from(Source::Typed, "Select All");
    if tool {
        a.activate(Tool::Move);
    }
    let _ = draw_held(&mut a, &ctx, SIZE, vec![], Modifiers::NONE);
    if over_view {
        let at = a.viewport_rect.center();
        let _ = draw_held(
            &mut a,
            &ctx,
            SIZE,
            vec![Event::PointerMoved(at)],
            Modifiers::NONE,
        );
    } else {
        let _ = draw_held(
            &mut a,
            &ctx,
            SIZE,
            vec![Event::PointerGone],
            Modifiers::NONE,
        );
    }
    let before = a.history.log.records.len();
    let (modifiers, key) = input::chord(chord)?;
    let event = |pressed| Event::Key {
        key,
        physical_key: Some(key),
        pressed,
        repeat: false,
        modifiers,
    };
    let _ = draw_held(&mut a, &ctx, SIZE, vec![event(true)], modifiers);
    let _ = draw_held(&mut a, &ctx, SIZE, vec![event(false)], Modifiers::NONE);
    if a.open_dialog().is_some() {
        return None;
    }
    Some(
        a.history
            .log
            .records
            .iter()
            .skip(before)
            .filter(|r| matches!(r.source, Source::Key | Source::Menu))
            .map(|r| r.line.clone())
            .collect(),
    )
}

/// Every pressable row in every mode it names, in SPEC order.
fn presses() -> Vec<Press> {
    on_each_row(SPEC, |line| {
        let mut out = vec![];
        let parts: Vec<&str> = line.split(" | ").collect();
        let Some(keys) = helper_chord(parts[1]) else {
            return out;
        };
        let tool = parts[2].ends_with('t');
        for mode in parts[2].trim_end_matches('t').chars() {
            let over = records_after(parts[1], mode, tool, true);
            let away = records_after(parts[1], mode, tool, false);
            let (Some(over), Some(away)) = (over, away) else {
                continue;
            };
            if over != away {
                continue;
            }
            out.push(Press {
                spec: parts[0].into(),
                mode,
                tool,
                keys: keys.clone(),
                expect: away,
            });
        }
        out
    })
}

fn list(presses: &[Press]) -> Value {
    json!({
        "about": "Written by crates/operandi-app/src/input_devices/real_key_sweep_tests.rs; don't edit by hand. Each press: a fresh scene with a 2 m cube, the selection mode (V, E, P, I), Select All, the Move tool when tool is true, then the keys; expect lists the command lines the press must record with source \"key\", in order (empty: nothing runs).",
        "presses": presses.iter().map(|p| json!({
            "spec": p.spec,
            "mode": p.mode.to_string(),
            "tool": p.tool,
            "keys": p.keys,
            "expect": p.expect,
        })).collect::<Vec<_>>(),
    })
}

#[test]
fn real_key_sweep_list_is_current() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(LIST);
    let want = serde_json::to_string_pretty(&list(&presses())).unwrap() + "\n";
    if std::env::var_os("OPERANDI_WRITE_REAL_KEYS").is_some() {
        std::fs::write(&path, &want).unwrap();
    }
    let have = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        have == want,
        "scripts/real-keys-sweep.json is out of date; rewrite it with \
         OPERANDI_WRITE_REAL_KEYS=1 cargo test -p operandi-app real_key_sweep"
    );
}

#[test]
fn helper_names_cover_the_usual_keys() {
    assert_eq!(helper_chord("Cmd+Shift+Z").as_deref(), Some("cmd+shift+z"));
    assert_eq!(helper_chord("Ctrl+ArrowUp").as_deref(), Some("ctrl+up"));
    assert_eq!(helper_chord("Alt+R").as_deref(), Some("alt+r"));
    assert_eq!(helper_chord("F9"), None);
    assert_eq!(helper_chord("`"), None);
}
