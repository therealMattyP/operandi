//! #88: a menu entry's shortcut text on this platform. On a Mac, Apple's
//! way (`menu_shortcut_text::mac_chord_text`); elsewhere the input map's
//! own text (`input::display_chord`, "Ctrl+Shift+S"). Kept in
//! input_devices so the menus area doesn't reach up into input.
use crate::input;
use crate::menu_shortcut_text::{SEPARATOR, key_equivalent_binding, mac_chord_text};

/// The shortcut text for input-map binding `binding` on this platform,
/// or "" for an empty binding.
pub(crate) fn chord_text(binding: &str) -> String {
    #[cfg(test)]
    let mac = cfg!(target_os = "macos") && !OTHER_SYSTEM_TEXT.with(|o| o.get());
    #[cfg(not(test))]
    let mac = cfg!(target_os = "macos");
    chord_text_on(binding, mac)
}

#[cfg(test)]
thread_local! {
    /// Tests: write shortcuts as other systems do on this thread, so menu
    /// snapshots read the same on every platform.
    pub(crate) static OTHER_SYSTEM_TEXT: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
}

/// `chord_text` for a Mac (`mac`) or another system.
pub(crate) fn chord_text_on(binding: &str, mac: bool) -> String {
    let binding = binding.trim();
    if binding.is_empty() {
        String::new()
    } else if mac {
        mac_chord_text(binding)
    } else {
        input::display_chord(binding)
    }
}

impl crate::Operandi {
    /// UIC-04 / UIC-315: Duplicate's controls use the command names,
    /// while their editable keys have the Items-prefixed action names.
    /// A line with no key there shows the one a kit gives it, if any.
    pub(crate) fn shortcut_binding(&self, name: &str) -> Option<&String> {
        self.mapped_binding(name)
            .filter(|chord| !chord.is_empty())
            .or_else(|| self.kit_chord(name))
    }

    fn mapped_binding(&self, name: &str) -> Option<&String> {
        self.bindings.get(name).or_else(|| {
            let action = match name {
                "Duplicate Item" => "Items: Duplicate",
                "Duplicate Hierarchy" => "Items: Duplicate Hierarchy",
                _ => return None,
            };
            self.bindings.get(action)
        })
    }

    /// What a menu title adds for input-map action `name`: the separator
    /// and its shortcut text, or "" when it has no binding.
    pub(crate) fn menu_shortcut(&self, name: &str) -> String {
        match self.shortcut_binding(name).map(|b| chord_text(b)) {
            Some(text) if !text.is_empty() => format!("{SEPARATOR}{text}"),
            _ => String::new(),
        }
    }

    /// A native key equivalent's shortcut text, for the in-window menus,
    /// where AppKit doesn't draw it.
    pub(crate) fn key_equivalent_shortcut(&self, key: &str) -> String {
        chord_text(&key_equivalent_binding(key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_systems_keep_the_input_maps_text_without_brackets() {
        let text = chord_text_on("Shift+Cmd+Z", false);
        assert!(!text.contains('[') && !text.contains(']'), "{text}");
        assert!(text.contains('Z'));
        assert_eq!(chord_text_on("Shift+Cmd+Z", true), "⇧⌘Z");
    }
}
