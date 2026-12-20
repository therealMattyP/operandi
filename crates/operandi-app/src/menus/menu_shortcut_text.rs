//! #88: how a menu entry shows its shortcut. On a Mac, the way Apple's
//! menu guidelines write it (⌃⌥⇧⌘ then the key, no "+", no brackets);
//! elsewhere the input map's own text ("Ctrl+Shift+S"). Menu titles carry
//! it after a tab ("Undo\t⌘Z"): the native menu right-aligns it in the
//! secondary label colour, the in-window menu as a button's shortcut text
//! (UIC-22: a shortcut sits at the entry's right end). The platform
//! choice and the input map's text live in `menu_chord_text`
//! (input_devices), so menus don't reach up into input.

/// The separator between an entry's label and its shortcut in a title.
pub(crate) const SEPARATOR: char = '\t';

/// `title`'s label and shortcut ("" when it has none).
pub(crate) fn split(title: &str) -> (&str, &str) {
    title.split_once(SEPARATOR).unwrap_or((title, ""))
}

/// Input-map binding `binding` as a Mac menu writes it ("" when empty).
pub(crate) fn mac_chord_text(binding: &str) -> String {
    let binding = binding.trim();
    if binding.is_empty() {
        return String::new();
    }
    let mut parts: Vec<&str> = binding.split('+').collect();
    // "Shift++" style bindings name the plus key itself.
    let key = if binding.ends_with("++") {
        parts.truncate(parts.len().saturating_sub(2));
        "+"
    } else {
        parts.pop().unwrap_or_default()
    };
    let has = |names: &[&str]| {
        parts
            .iter()
            .any(|p| names.iter().any(|n| p.eq_ignore_ascii_case(n)))
    };
    // Custom modifier keys (G13) come first, by name: "D+⇧W".
    const STANDARD: [&str; 8] = [
        "Ctrl", "Control", "Alt", "Option", "Opt", "Shift", "Cmd", "Command",
    ];
    let mut out: String = parts
        .iter()
        .filter(|p| !p.is_empty() && !STANDARD.iter().any(|n| p.eq_ignore_ascii_case(n)))
        .map(|p| format!("{p}+"))
        .collect();
    // Apple's order: Control, Option, Shift, Command.
    if has(&["Ctrl", "Control"]) {
        out.push('⌃');
    }
    if has(&["Alt", "Option", "Opt"]) {
        out.push('⌥');
    }
    if has(&["Shift"]) {
        out.push('⇧');
    }
    if has(&["Cmd", "Command"]) {
        out.push('⌘');
    }
    out.push_str(&mac_key(key));
    out
}

/// A key's name as a Mac menu writes it.
fn mac_key(key: &str) -> String {
    let named = match key.to_ascii_lowercase().as_str() {
        "tab" => "⇥",
        "enter" | "return" => "↩",
        "escape" | "esc" => "⎋",
        "backspace" => "⌫",
        "delete" => "⌦",
        "space" => "Space",
        "arrowup" | "up" => "↑",
        "arrowdown" | "down" => "↓",
        "arrowleft" | "left" => "←",
        "arrowright" | "right" => "→",
        "home" => "↖",
        "end" => "↘",
        "pageup" => "⇞",
        "pagedown" => "⇟",
        _ => "",
    };
    if !named.is_empty() {
        return named.to_owned();
    }
    if let Some(rest) = key.strip_prefix("Numpad") {
        return format!("Keypad {rest}");
    }
    if key.chars().count() == 1 {
        return key.to_uppercase();
    }
    key.to_owned()
}

/// A native key equivalent (`keyEquivalent` "s", "S" for Shift+Cmd+S)
/// as an input-map binding, or "" when it isn't one key.
pub(crate) fn key_equivalent_binding(key: &str) -> String {
    let mut chars = key.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else {
        return String::new();
    };
    let shift = c.is_uppercase();
    format!(
        "{}Cmd+{}",
        if shift { "Shift+" } else { "" },
        c.to_ascii_uppercase()
    )
}

/// The modifier keys of a native key equivalent ([`mac_key_equivalent`]).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct MacModifiers {
    pub control: bool,
    pub option: bool,
    pub shift: bool,
    pub command: bool,
}

/// First private-use code AppKit gives the function keys
/// (`NSUpArrowFunctionKey`, 0xF700); F1 is 0xF704.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const MAC_FUNCTION_KEYS: u32 = 0xF700;
/// `NSF1FunctionKey` - `NSUpArrowFunctionKey`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const MAC_F1_OFFSET: u32 = 4;
/// AppKit's function keys stop at F35.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const MAC_LAST_F_KEY: u32 = 35;

/// #1128: shortcut `text`, as [`mac_chord_text`] writes it, as an AppKit
/// key equivalent (the key, lower case, and its modifiers), so the native
/// menu draws it in its own shortcut column in its own style, like File's
/// ⌘S. `None` when AppKit can't show it (custom modifier keys, keypad
/// keys); the menu then keeps it in the title (#88).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn mac_key_equivalent(text: &str) -> Option<(String, MacModifiers)> {
    let mut mods = MacModifiers::default();
    let mut rest = text;
    loop {
        let mut chars = rest.chars();
        let flag = match chars.next()? {
            '⌃' => &mut mods.control,
            '⌥' => &mut mods.option,
            '⇧' => &mut mods.shift,
            '⌘' => &mut mods.command,
            _ => break,
        };
        *flag = true;
        rest = chars.as_str();
    }
    let function = |n: u32| char::from_u32(MAC_FUNCTION_KEYS + n).map(String::from);
    let key = match rest {
        "⇥" => Some("\t".to_owned()),
        "↩" => Some("\r".to_owned()),
        "⎋" => Some("\u{1b}".to_owned()),
        "⌫" => Some("\u{8}".to_owned()),
        "Space" => Some(" ".to_owned()),
        "↑" => function(0),
        "↓" => function(1),
        "←" => function(2),
        "→" => function(3),
        // NSDeleteFunctionKey, NSHomeFunctionKey, NSEndFunctionKey,
        // NSPageUpFunctionKey, NSPageDownFunctionKey.
        "⌦" => function(0x28),
        "↖" => function(0x29),
        "↘" => function(0x2B),
        "⇞" => function(0x2C),
        "⇟" => function(0x2D),
        _ => match rest.strip_prefix('F').map(str::parse::<u32>) {
            Some(Ok(n)) if (1..=MAC_LAST_F_KEY).contains(&n) => function(MAC_F1_OFFSET + n - 1),
            _ => {
                let mut chars = rest.chars();
                match (chars.next(), chars.next()) {
                    // "+" alone is a key; any other "+" is a custom modifier.
                    (Some(c), None) => Some(c.to_lowercase().collect()),
                    _ => None,
                }
            }
        },
    }?;
    Some((key, mods))
}

/// The key equivalent a menu entry may show in AppKit's column (#1128):
/// only one with ⌘ or ⌃. AppKit also fires a plain, ⇧ or ⌥ key equivalent
/// for the same key pressed with ⌃, before the window sees the key down:
/// with Vertices showing "1", Ctrl+1 picked Vertices from the menu instead
/// of opening the Viewport Toggles pie (Jason's Mac, 2026-12-14; key log
/// showed only the key up reaching the app). Those shortcuts stay in the
/// title text (#88), where AppKit doesn't treat them as keys.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn mac_display_equivalent(text: &str) -> Option<(String, MacModifiers)> {
    mac_key_equivalent(text).filter(|(_, mods)| mods.command || mods.control)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_shortcuts_read_as_apple_writes_them() {
        let mac = mac_chord_text;
        assert_eq!(mac("Cmd+Z"), "⌘Z");
        assert_eq!(mac("Shift+Cmd+Z"), "⇧⌘Z");
        assert_eq!(mac("Cmd+Shift+S"), "⇧⌘S");
        assert_eq!(mac("Alt+Shift+E"), "⌥⇧E");
        assert_eq!(mac("Ctrl+E"), "⌃E");
        assert_eq!(mac("Cmd+,"), "⌘,");
        assert_eq!(mac("W"), "W");
        assert_eq!(mac("Shift+Tab"), "⇧⇥");
        assert_eq!(mac("F6"), "F6");
        assert_eq!(mac("Numpad1"), "Keypad 1");
        assert_eq!(mac("Alt+Shift+Space"), "⌥⇧Space");
        assert_eq!(mac(""), "");
    }

    #[test]
    fn key_equivalents_read_as_bindings() {
        assert_eq!(key_equivalent_binding("s"), "Cmd+S");
        assert_eq!(key_equivalent_binding("S"), "Shift+Cmd+S");
        assert_eq!(key_equivalent_binding(""), "");
    }

    #[test]
    fn titles_split_at_the_tab() {
        assert_eq!(split("Undo\t⌘Z"), ("Undo", "⌘Z"));
        assert_eq!(split("Save"), ("Save", ""));
    }

    #[test]
    fn mac_shortcuts_become_native_key_equivalents() {
        // #1128.
        let cmd = MacModifiers {
            command: true,
            ..Default::default()
        };
        let key = mac_key_equivalent;
        assert_eq!(key("⌘Z"), Some(("z".into(), cmd)));
        assert_eq!(
            key("⇧⌘Z"),
            Some(("z".into(), MacModifiers { shift: true, ..cmd }))
        );
        assert_eq!(key("J"), Some(("j".into(), MacModifiers::default())));
        assert_eq!(key("⌘,"), Some((",".into(), cmd)));
        assert_eq!(key("+"), Some(("+".into(), MacModifiers::default())));
        assert_eq!(key("⇥").map(|k| k.0), Some("\t".into()));
        assert_eq!(key("Space").map(|k| k.0), Some(" ".into()));
        assert_eq!(key("↑").map(|k| k.0), Some("\u{F700}".into()));
        assert_eq!(key("F1").map(|k| k.0), Some("\u{F704}".into()));
        assert_eq!(key("F6").map(|k| k.0), Some("\u{F709}".into()));
        assert_eq!(key("⌦").map(|k| k.0), Some("\u{F728}".into()));
        // What AppKit can't show stays in the title.
        assert_eq!(key("D+⇧W"), None);
        assert_eq!(key("Keypad 1"), None);
        assert_eq!(key("F36"), None);
        assert_eq!(key(""), None);
        // Every binding the Mac text writes round-trips where it can.
        assert_eq!(
            key(&mac_chord_text("Alt+Shift+E")).map(|k| k.0),
            Some("e".into())
        );
    }

    /// Plain, Shift and Option shortcuts never become AppKit key
    /// equivalents: AppKit would take the same key with Ctrl (Ctrl+1 ran
    /// Vertices instead of opening a pie).
    #[test]
    fn only_command_or_control_shortcuts_go_in_the_mac_column() {
        let show = mac_display_equivalent;
        assert_eq!(show("1"), None);
        assert_eq!(show("`"), None);
        assert_eq!(show("⇧`"), None);
        assert_eq!(show("⌥Q"), None);
        assert_eq!(show("F1"), None);
        assert_eq!(show("⌘Z").map(|k| k.0), Some("z".into()));
        assert_eq!(show("⌃1").map(|k| k.0), Some("1".into()));
        assert_eq!(show("⌃⌥E").map(|k| k.0), Some("e".into()));
    }
}
