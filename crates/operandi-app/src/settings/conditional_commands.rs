//! Conditional commands (input-map spec 2026-12-04, G12; IM-10): one key
//! that runs a different command line by selection mode and by how many
//! elements are selected.
//!
//! A conditional command has a name and a list of cases, tried in order;
//! the first whose modes and selection count match runs its command line.
//! A key runs one with `operandi.key.conditional name:<name>`, so it is
//! bound like any other command line (Map Command to Key, Add Key,
//! `operandi.key.bind`).
//!
//! A case is one line: `[modes] [count] => command`, e.g.
//! `polygon 1+ => Flip` or `any => Frame Selection`. Modes are a comma
//! list of vertex, edge, polygon, item (or `any`, the default); the count
//! is `0`, `3`, `1+` or `2-5` (any when left out): the selected vertices,
//! edges or polygons in a component mode, the selected items in Items
//! mode, across every active mesh.
//!
//! They live in conditional-commands.json beside input-map.json, edited in
//! the Input Map's Conditional Commands section and saved with Save Input
//! Map. Key map files don't carry them yet (*provisional*).
use crate::input_devices::keymap::MODES;
use crate::settings::input_map_editor::Recording;
use crate::settings::input_map_extra_keys::NewKey;
use crate::{Operandi, theme};
use eframe::egui::{self, RichText};
use operandi_core::{Mode, command_args, command_line};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The file, beside input-map.json.
const FILE: &str = "conditional-commands.json";

/// The selection modes as cases spell them, in `keymap::MODES` order.
const MODE_WORDS: [&str; 4] = ["vertex", "edge", "polygon", "item"];

/// The case editor's height in lines.
const CASE_LINES: usize = 4;

/// One conditional command: its name and its cases, one per line.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conditional {
    pub name: String,
    pub cases: String,
}

/// One parsed case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Case {
    /// Which selection modes, in `MODES` order.
    pub modes: [bool; 4],
    pub min: usize,
    pub max: Option<usize>,
    pub command: String,
}

impl Case {
    /// Whether the case runs in `mode` with `count` elements selected.
    pub fn matches(&self, mode: Mode, count: usize) -> bool {
        let in_mode = MODES.iter().zip(self.modes).any(|(m, on)| on && *m == mode);
        in_mode && count >= self.min && self.max.is_none_or(|max| count <= max)
    }
}

/// A count like `0`, `1+` or `2-5`.
fn parse_count(word: &str) -> Option<(usize, Option<usize>)> {
    if let Some(min) = word.strip_suffix('+') {
        return Some((min.parse().ok()?, None));
    }
    if let Some((min, max)) = word.split_once('-') {
        let (min, max) = (min.parse().ok()?, max.parse().ok()?);
        return (min <= max).then_some((min, Some(max)));
    }
    let n = word.parse().ok()?;
    Some((n, Some(n)))
}

/// A mode list like `polygon,edge` or `any`.
fn parse_modes(word: &str) -> Option<[bool; 4]> {
    if word.eq_ignore_ascii_case("any") {
        return Some([true; 4]);
    }
    let mut modes = [false; 4];
    for part in word.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let i = MODE_WORDS
            .iter()
            .position(|m| m.eq_ignore_ascii_case(part))?;
        modes[i] = true;
    }
    modes.iter().any(|m| *m).then_some(modes)
}

/// One case line, or why it can't be read.
pub fn parse_case(line: &str) -> Result<Case, String> {
    let (conditions, command) = line
        .split_once("=>")
        .ok_or_else(|| format!("{line}: needs => before the command"))?;
    let command = command.trim();
    if command.is_empty() {
        return Err(format!("{line}: no command after =>"));
    }
    let mut case = Case {
        modes: [true; 4],
        min: 0,
        max: None,
        command: command.to_owned(),
    };
    for word in conditions.split_whitespace() {
        if let Some((min, max)) = parse_count(word) {
            (case.min, case.max) = (min, max);
        } else if let Some(modes) = parse_modes(word) {
            case.modes = modes;
        } else {
            return Err(format!(
                "{word} isn't a mode list (vertex, edge, polygon, item, any) or a count (0, 1+, 2-5)"
            ));
        }
    }
    Ok(case)
}

/// Every case of `text`, one per non-empty line (`#` starts a comment).
pub fn parse_cases(text: &str) -> Result<Vec<Case>, String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(parse_case)
        .collect()
}

/// The command line the first matching case runs, if any.
pub fn pick(cases: &[Case], mode: Mode, count: usize) -> Option<&str> {
    cases
        .iter()
        .find(|c| c.matches(mode, count))
        .map(|c| c.command.as_str())
}

/// The conditional commands saved at `path` (none when missing or
/// damaged).
pub fn load(path: &Path) -> Vec<Conditional> {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// The line that runs the conditional command `name`.
pub fn line_for(name: &str) -> String {
    format!("operandi.key.conditional name:{{{name}}}")
}

impl Operandi {
    /// Where the conditional commands are saved.
    pub(crate) fn conditional_commands_path(&self) -> PathBuf {
        self.environment.paths().input_map().with_file_name(FILE)
    }

    /// How many elements the selection mode has selected, over every
    /// active mesh (items in Items mode).
    pub(crate) fn selected_count(&self) -> usize {
        let selection = &self.editor.scene.selection;
        match selection.mode {
            Mode::Item | Mode::Center | Mode::Pivot => {
                usize::from(selection.item.is_some()) + selection.also.len()
            }
            mode => {
                let primary = match mode {
                    Mode::Vertex => selection.vertices.len(),
                    Mode::Edge => selection.edges.len(),
                    _ => selection.faces.len(),
                };
                primary
                    + selection
                        .others
                        .values()
                        .map(|c| c.count(mode))
                        .sum::<usize>()
            }
        }
    }

    /// `operandi.key.conditional name:` runs the first matching case.
    pub(crate) fn conditional_command(&mut self, name: &str, rest: &str) {
        let result = command_line::tokens(rest)
            .map_err(str::to_owned)
            .and_then(|args| {
                let bound =
                    command_args::bind(name, &args, &["name"]).map_err(|e| e.to_string())?;
                let wanted = bound[0].map(str::trim).unwrap_or_default().to_owned();
                self.run_conditional(&wanted)
            });
        if let Err(e) = result {
            self.status = format!("{name}: {e}");
        }
    }

    fn run_conditional(&mut self, wanted: &str) -> Result<(), String> {
        let all = load(&self.conditional_commands_path());
        let conditional = all
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(wanted))
            .ok_or_else(|| format!("no conditional command named {wanted}"))?;
        let cases = parse_cases(&conditional.cases)?;
        let mode = self.editor.scene.selection.mode;
        let count = self.selected_count();
        match pick(&cases, mode, count) {
            Some(line) => {
                let line = line.to_owned();
                self.execute(&line);
                Ok(())
            }
            None => Err(format!(
                "{wanted} has no case for {mode:?} mode with {count} selected"
            )),
        }
    }

    /// The Input Map's Conditional Commands section: a name and its cases
    /// per command, a Key button, Add and Remove. Saved by Save Input Map.
    pub(crate) fn input_map_conditionals(&mut self, ui: &mut egui::Ui) {
        if self.input_map_ui.conditionals_draft.is_none() {
            self.input_map_ui.conditionals_draft = Some(load(&self.conditional_commands_path()));
        }
        let mut key_for = None;
        let mut remove = None;
        let mut text_ids = vec![];
        egui::CollapsingHeader::new("Conditional Commands")
            .id_salt("input-map-conditionals")
            .show(ui, |ui| {
                ui.label(
                    RichText::new(
                        "One key, a different command by mode and selection count. One case per \
                         line, first match runs: [modes] [count] => command, e.g. \
                         \"polygon 1+ => Flip\", \"any => Frame Selection\".",
                    )
                    .small()
                    .color(theme::weak_text()),
                );
                let Some(draft) = self.input_map_ui.conditionals_draft.as_mut() else {
                    return;
                };
                for (index, conditional) in draft.iter_mut().enumerate() {
                    let ids = conditional_row(ui, index, conditional, &mut key_for, &mut remove);
                    text_ids.extend(ids);
                }
                if ui.button("Add Conditional Command").clicked() {
                    draft.push(Conditional {
                        name: format!("Conditional {}", draft.len() + 1),
                        cases: "any => Frame Selection".into(),
                    });
                }
            });
        if let (Some(index), Some(draft)) = (remove, self.input_map_ui.conditionals_draft.as_mut())
        {
            draft.remove(index);
        }
        if let Some(name) = key_for {
            // The Add Key form over the drafts as they are (Map Command to
            // Key would reload them from disk).
            self.input_map_ui.scope = crate::settings::input_map_editor::Scope::Global;
            self.input_map_ui.clash = None;
            self.input_map_ui.adding = Some(NewKey::new(&line_for(&name)));
            self.input_map_ui.recording = Some(Recording::NewKey);
        }
        for id in text_ids {
            self.text_editors.insert(id);
        }
    }

    /// Writes the conditional commands draft, if the editor made one.
    pub(crate) fn save_conditional_commands(&mut self) -> Result<(), String> {
        let Some(draft) = self.input_map_ui.conditionals_draft.take() else {
            return Ok(());
        };
        for conditional in &draft {
            parse_cases(&conditional.cases).map_err(|e| format!("{}: {e}", conditional.name))?;
        }
        let bytes = serde_json::to_vec_pretty(&draft).map_err(|e| e.to_string())?;
        std::fs::write(self.conditional_commands_path(), bytes).map_err(|e| e.to_string())
    }
}

/// One conditional command's name, cases and buttons.
fn conditional_row(
    ui: &mut egui::Ui,
    index: usize,
    conditional: &mut Conditional,
    key_for: &mut Option<String>,
    remove: &mut Option<usize>,
) -> [egui::Id; 2] {
    ui.separator();
    let name = ui.horizontal(|ui| {
        ui.label("Name");
        let name = ui.add(crate::controls::field_edit::singleline(
            &mut conditional.name,
        ));
        crate::numeric_tab::register(ui, &name, Some(&conditional.name));
        let name = name.id;
        if ui
            .button("Key…")
            .on_hover_text("Give it a key (the Add Key form opens)")
            .clicked()
        {
            *key_for = Some(conditional.name.clone());
        }
        if ui.button("Remove").clicked() {
            *remove = Some(index);
        }
        name
    });
    let cases = ui.add(
        crate::controls::field_edit::multiline(&mut conditional.cases)
            .desired_rows(CASE_LINES)
            .desired_width(f32::INFINITY)
            .code_editor(),
    );
    crate::numeric_tab::register(ui, &cases, None);
    let cases = cases.id;
    if let Err(e) = parse_cases(&conditional.cases) {
        ui.colored_label(theme::error(), e);
    }
    [name.inner, cases]
}
