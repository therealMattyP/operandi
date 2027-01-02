//! Keys from scripts and the Command History (input-map spec IM-30 and
//! IM-38, gaps G3 and G6; UIC-160, UIC-230; Jason 2026-12-04 "build it
//! now").
//!
//! - **Map Command to Key** (a History, Results or Commands row's menu)
//!   opens the Input Map's Add Key form for that line, scoped Anywhere.
//! - `operandi.key.bind`, `operandi.key.unbind` and `operandi.key.query`
//!   let scripts and the test bridge add, remove and read keys. Any command
//!   line can have a key (G3), not only the Input Map's actions. They change
//!   the global map and save it at once, like the Input Map's Save; a
//!   clash warns and keeps both (IM-35).
use crate::input_devices::hold_keys;
use crate::input_devices::keymap::{Binding, KeyMap, Panel};
use crate::input_devices::keymap_file;
use crate::settings::input_map_editor::{self, Recording};
use crate::settings::input_map_extra_keys::{NewKey, ToolState, already_does, scope_words};
use crate::{Operandi, input};
use operandi_core::{command_args, command_line};

/// The selection modes as `modes:` spells them, in `keymap::MODES` order.
const MODE_WORDS: [&str; 4] = ["vertex", "edge", "polygon", "item"];

/// The `modes:` list as switches in `keymap::MODES` order.
fn parse_modes(text: &str) -> Result<[bool; 4], String> {
    let mut modes = [false; 4];
    for word in text.split(',').map(str::trim).filter(|w| !w.is_empty()) {
        let Some(i) = MODE_WORDS.iter().position(|m| m.eq_ignore_ascii_case(word)) else {
            return Err(format!(
                "{word} isn't a mode (vertex, edge, polygon or item)"
            ));
        };
        modes[i] = true;
    }
    Ok(modes)
}

/// A typed key in the map's spelling, or why it isn't one.
fn parse_key(text: &str) -> Result<String, String> {
    let key = text.trim();
    if input::chord(key).is_none() {
        return Err(format!("{key} isn't a key"));
    }
    Ok(key.to_owned())
}

/// The key `operandi.key.bind` makes from its arguments.
fn bind_args(args: &[Option<String>]) -> Result<Binding, String> {
    let key = scoped_key(args)?;
    if input::reserved_file_chord(&key.command, &key.chord) {
        return Err(format!("{} is reserved for the File menu", key.chord));
    }
    Ok(key)
}

/// The key for `operandi.key.bind`'s arguments (key, command, panel,
/// modes, tool, activeTool), whatever else its chord does.
pub(crate) fn scoped_key(args: &[Option<String>]) -> Result<Binding, String> {
    let chord = parse_key(args[0].as_deref().unwrap_or_default())?;
    let command = args[1].as_deref().unwrap_or_default().trim().to_owned();
    if command.is_empty() {
        return Err("needs command:".into());
    }
    let mut form = NewKey::new(&command);
    // "Hold+W" is a hold of W; some commands are holds only.
    form.hold |= hold_keys::held_key(&chord).is_some();
    form.chord = chord;
    form.panel = match args[2].as_deref().unwrap_or("anywhere") {
        "view" => Panel::View,
        "itemsList" => Panel::ItemsList,
        "meshStack" => Panel::MeshStack,
        "channelsList" => Panel::ChannelsList,
        _ => Panel::Any,
    };
    if let Some(modes) = args[3].as_deref() {
        form.modes = parse_modes(modes)?;
    }
    form.tool = match args[4].as_deref().unwrap_or("any") {
        "idle" => ToolState::Idle,
        "live" => ToolState::Live,
        _ => ToolState::Any,
    };
    // G11 / IM-04: a key for one tool (it implies tool:live).
    if let Some(name) = args[5].as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        let Some(tool) = operandi_core::Tool::ALL
            .iter()
            .find(|t| t.label().eq_ignore_ascii_case(name))
        else {
            return Err(format!("{name} isn't a tool"));
        };
        form.tool = ToolState::Live;
        form.active_tool = Some(tool.label().to_owned());
    }
    let key = form.binding();
    if key.scope.when.0 == 0 {
        return Err(format!("{command} doesn't work in those modes"));
    }
    Ok(key)
}

impl Operandi {
    /// Map Command to Key (UIC-230): the Input Map's Add Key form for
    /// `line`, waiting for the key.
    pub(crate) fn map_command_to_key(&mut self, line: &str) {
        let line = line.trim();
        if line.is_empty() {
            return;
        }
        self.open_input_map();
        self.input_map_ui.scope = input_map_editor::Scope::Global;
        self.input_map_ui.clash = None;
        self.input_map_ui.adding = Some(NewKey::new(line));
        self.input_map_ui.recording = Some(Recording::NewKey);
    }

    /// `operandi.key.bind` / `unbind` / `query`.
    pub(crate) fn key_command(&mut self, name: &str, rest: &str) {
        let result = command_line::tokens(rest)
            .map_err(str::to_owned)
            .and_then(|args| {
                let bind = |names: &[&str]| {
                    command_args::bind(name, &args, names)
                        .map(|b| {
                            b.into_iter()
                                .map(|v| v.map(str::to_owned))
                                .collect::<Vec<_>>()
                        })
                        .map_err(|e| e.to_string())
                };
                match name {
                    "operandi.key.bind" => {
                        let b = bind(&["key", "command", "panel", "modes", "tool", "activeTool"])?;
                        self.bind_key(bind_args(&b)?)
                    }
                    "operandi.key.unbind" => {
                        let b = bind(&["key", "command"])?;
                        let key = parse_key(b[0].as_deref().unwrap_or_default())?;
                        self.unbind_key(&key, b[1].as_deref().map(str::trim))
                    }
                    _ => {
                        let b = bind(&["key"])?;
                        let key = parse_key(b[0].as_deref().unwrap_or_default())?;
                        self.status = self.key_report(&key);
                        Ok(())
                    }
                }
            });
        if let Err(e) = result {
            self.refuse(&format!("{name}: {e}"));
        }
    }

    /// Adds `key` to the global extra keys and saves.
    fn bind_key(&mut self, key: Binding) -> Result<(), String> {
        if self.global_keys.extras.contains(&key) {
            self.status = format!("{} already runs {} there", key.chord, key.command);
            return Ok(());
        }
        let notes = already_does(&self.global_keys.actions, &self.global_keys.extras, &key);
        let mut keys = self.global_keys.clone();
        keys.extras.push(key.clone());
        self.save_global_keys(keys)?;
        self.status = format!(
            "{} runs {} ({})",
            input::display_chord(&key.chord),
            key.command,
            scope_words(&key.scope)
        );
        if !notes.is_empty() {
            self.status
                .push_str(&format!(". Already does {}", notes.join("; ")));
        }
        Ok(())
    }

    /// Takes `chord` away from `command` (or from everything) and saves.
    fn unbind_key(&mut self, chord: &str, command: Option<&str>) -> Result<(), String> {
        let wanted = |c: &str| command.is_none_or(|w| w.eq_ignore_ascii_case(c));
        let mut keys = self.global_keys.clone();
        let before = (keys.actions.clone(), keys.extras.len());
        keys.extras
            .retain(|b| !(input_map_editor::same_chord(&b.chord, chord) && wanted(&b.command)));
        for (action, bound) in keys.actions.iter_mut() {
            if input_map_editor::same_chord(bound, chord) && wanted(action) {
                bound.clear();
            }
        }
        if (keys.actions.clone(), keys.extras.len()) == before {
            return Err(format!(
                "{chord} isn't bound{}",
                match command {
                    Some(c) => format!(" to {c}"),
                    None => String::new(),
                }
            ));
        }
        self.save_global_keys(keys)?;
        self.status = format!("{} unbound", input::display_chord(chord));
        Ok(())
    }

    /// Everything `chord` runs, and where (IM-38's query).
    fn key_report(&self, chord: &str) -> String {
        let lines: Vec<String> = KeyMap::new(&self.global_keys.actions, &self.global_keys.extras)
            .bindings
            .into_iter()
            .filter(|b| input_map_editor::same_chord(&b.chord, chord))
            .map(|b| format!("{} ({})", b.command, scope_words(&b.scope)))
            .chain(self.kit_key_words(chord))
            .collect();
        if lines.is_empty() {
            format!("{} runs nothing", input::display_chord(chord))
        } else {
            format!("{} runs {}", input::display_chord(chord), lines.join("; "))
        }
    }

    /// Makes `keys` the global map: writes input-map.json (only what
    /// differs from the factory keys) and puts them live.
    pub(crate) fn save_global_keys(&mut self, keys: keymap_file::Keys) -> Result<(), String> {
        if !input::chords_valid(&keys.actions) {
            return Err("some keys can't be used".into());
        }
        let path = self.environment.paths().input_map();
        let temp = path.with_extension("json.tmp");
        input::keymap_json(&path, &keys).and_then(|bytes| {
            std::fs::write(&temp, bytes)
                .and_then(|()| std::fs::rename(&temp, &path))
                .map_err(|e| e.to_string())
        })?;
        self.global_keys = keys;
        self.refresh_bindings();
        // An open Input Map shows the new keys.
        if self.show_bindings {
            self.input_map_ui.bindings_draft = self.global_keys.actions.clone();
            self.input_map_ui.extra_keys_draft = self.global_keys.extras.clone();
            self.input_map_ui.modifiers_draft = self.global_keys.modifiers.clone();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_read_as_words() {
        assert_eq!(
            parse_modes("edge, Polygon").unwrap(),
            [false, true, true, false]
        );
        assert!(parse_modes("faces").is_err());
        assert_eq!(crate::input_devices::keymap::MODES.len(), MODE_WORDS.len());
    }
}
