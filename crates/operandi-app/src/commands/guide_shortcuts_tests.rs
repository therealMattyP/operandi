//! The User Guide's Reference > Keyboard shortcuts page is written from the
//! factory key map (`input::ACTIONS`), never by hand (guide RULES.md). This
//! test fails when the page and the key map differ; run it with
//! OPERANDI_BLESS_GUIDE=1 to write the page again:
//!
//!   OPERANDI_BLESS_GUIDE=1 scripts/check-fast.sh guide_shortcuts
use crate::input;

const PAGE: &str = "../../docs/guide/src/reference/keyboard-shortcuts.md";

/// A saved chord as the guide writes it. The guide writes **Ctrl** for the
/// key a Mac calls **Cmd** (Getting started), so a saved "Cmd" reads
/// "Ctrl"; a saved "Ctrl" is the real Control key on every system and
/// reads "Control".
pub(crate) fn guide_chord(chord: &str) -> String {
    if let Some(key) = crate::input_devices::hold_keys::held_key(chord) {
        return format!("Hold {}", guide_chord(key));
    }
    chord
        .split('+')
        .map(|part| match part {
            "Cmd" | "Command" => "Ctrl".to_owned(),
            "Ctrl" | "Control" => "Control".to_owned(),
            "ArrowUp" => "Up Arrow".to_owned(),
            "ArrowDown" => "Down Arrow".to_owned(),
            "ArrowLeft" => "Left Arrow".to_owned(),
            "ArrowRight" => "Right Arrow".to_owned(),
            "NumpadDecimal" => "Numpad .".to_owned(),
            "NumpadMultiply" => "Numpad \\*".to_owned(),
            "NumpadDivide" => "Numpad /".to_owned(),
            "NumpadMinus" => "Numpad -".to_owned(),
            "NumpadPlus" => "Numpad +".to_owned(),
            "NumpadEquals" => "Numpad =".to_owned(),
            p if p.starts_with("Numpad") && p.len() > 6 => format!("Numpad {}", &p[6..]),
            "`" => "` (backtick)".to_owned(),
            "|" => "\\|".to_owned(),
            p => p.to_owned(),
        })
        .collect::<Vec<_>>()
        .join("+")
}

fn page() -> String {
    let mut out = String::from(
        "<!-- help-ids: operandi.inputMap ; template: concept ; since: 0.1.0 -->\n\
         <!-- Written by crates/operandi-app/src/commands/guide_shortcuts_tests.rs from the \
         factory key map. Don't edit by hand: run \
         OPERANDI_BLESS_GUIDE=1 scripts/check-fast.sh guide_shortcuts -->\n\
         # Keyboard shortcuts\n\n\
         These are the keys Operandi starts with. You can change any of them in \
         the **Input Map** (**System > Input Map…**, or **Input Map…** under \
         **Input** in **Preferences**); the list there also shows \
         every action without a key.\n\n\
         - **Ctrl** is the **Cmd** key on a Mac, as everywhere in this guide.\n\
         - **Control** is the Control key on every system, a Mac's too.\n\
         - **Alt** is the **Option** key on a Mac keyboard.\n\
         - Some keys appear on more than one row. They do different things \
         depending on the selection mode, the tool or the panel under the \
         pointer: **B** is **Bevel** in Polygon mode, **Edge Bevel** in Edge \
         mode and **Vertex Bevel** in Vertex mode, and **L** adds a Locator \
         over the Items list. Where two keys could apply, the more specific \
         one wins: a key for one tool beats a key for a panel, which beats a \
         key for some selection modes, which beats a key that works \
         everywhere.\n\n\
         | Action | Key |\n|---|---|\n",
    );
    for (action, chord) in input::ACTIONS {
        if chord.is_empty() {
            continue;
        }
        // A key that differs on Windows and Linux (#430) says so.
        let other = input::NON_MAC_DEFAULTS
            .iter()
            .find(|(a, _)| a == action)
            .map(|(_, c)| format!(" on a Mac, **{}** on Windows and Linux", guide_chord(c)))
            .unwrap_or_default();
        out.push_str(&format!(
            "| {} | **{}**{other} |\n",
            // A pie's line reads as its name ("Pie: View Direction").
            crate::pie_menu::shipped_title(action)
                .unwrap_or(action)
                .replace('|', "\\|"),
            guide_chord(chord)
        ));
    }
    // Keys beyond an action's own (IM-32), each with where it works.
    out.push_str(
        "\n## Panel and extra keys\n\n\
         These keys work only where the second column says, and there they \
         win over the same key's job in the table above.\n\n\
         | Action | Where | Key |\n|---|---|---|\n",
    );
    for key in crate::input_devices::keymap::default_extra_keys() {
        out.push_str(&format!(
            "| {} | {} | **{}** |\n",
            key.command,
            crate::settings::input_map_extra_keys::scope_words(&key.scope),
            guide_chord(&key.chord)
        ));
    }
    out
}

#[test]
fn guide_shortcuts_page_matches_the_key_map() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(PAGE);
    let now = page();
    if std::env::var_os("OPERANDI_BLESS_GUIDE").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &now).unwrap();
        return;
    }
    let saved = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        saved == now,
        "docs/guide/src/reference/keyboard-shortcuts.md differs from the key map; \
         run OPERANDI_BLESS_GUIDE=1 scripts/check-fast.sh guide_shortcuts"
    );
}

#[test]
fn guide_chords_read_as_the_guide_writes_them() {
    assert_eq!(guide_chord("Shift+Cmd+Z"), "Shift+Ctrl+Z");
    assert_eq!(guide_chord("Ctrl+Backspace"), "Control+Backspace");
    assert_eq!(guide_chord("Numpad1"), "Numpad 1");
    assert_eq!(guide_chord("NumpadDecimal"), "Numpad .");
}
