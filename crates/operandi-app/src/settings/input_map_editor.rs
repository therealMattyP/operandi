//! Input Map editor: view, search and rebind the shortcuts in the editable
//! input map (`input::ACTIONS` plus the user's saved overrides).
//!
//! The editor works on `bindings_draft`; nothing changes until Save Input
//! Map writes the draft to disk and makes it live. Shortcuts are assigned by
//! pressing them, not by typing their names. Actions share a key freely
//! when they never apply at the same time or one is more specific (IM-22).
//! Two equally specific keys that can fire together clash: the editor
//! warns and keeps both (Jason 2026-12-04, IM-35), and the user's own key
//! wins over the factory's. Only keys Operandi can't read block Save.
//!
//! A command can have more keys than its row's (IM-32): extra keys, each
//! with its own scope (`input_map_extra_keys.rs`).
//!
//! Layouts stage 5 (LAY-20, UIC-201): "Keys for" chooses the global map or
//! the current layout's own keys (`layout_keys_draft`). A layout key works
//! only in that layout; rows it sets or hides carry a marker whose tooltip
//! names the layout. Save writes both (layout_keys.rs).
use crate::input_devices::custom_modifiers;
use crate::input_devices::hold_keys;
use crate::input_devices::keymap::{Binding, KeyMap};
use crate::layout_keys::{self, Mark};
use crate::unavailable::Gate;
use crate::{Operandi, input, theme};
use eframe::egui::{
    self, Align, Context, Event, Id, Key, Layout, Modifiers, RichText, ScrollArea, Sense, vec2,
};
use operandi_core::Mode;
use std::collections::{BTreeMap, BTreeSet};

/// What a press of keys is being recorded for.
#[derive(Clone, Debug, PartialEq)]
pub enum Recording {
    /// Assign the next chord to this action.
    Action(String),
    /// Search for the next chord ("what does this key do?").
    Search,
    /// The key of the Add Key form.
    NewKey,
    /// A key to make a modifier (G13).
    Modifier,
}

/// Shown after an assignment that clashes with other actions (a warning:
/// both are kept unless the user removes one).
#[derive(Clone, Debug, PartialEq)]
pub struct Clash {
    pub action: String,
    pub chord: String,
    pub others: Vec<String>,
    /// The action's binding before the assignment, for Undo. `None`: the
    /// layout had no key of its own for it (it used the global one).
    pub previous: Option<String>,
}

/// Which key map the editor shows and changes (LAY-20).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    /// The global input map: every layout uses it where it sets nothing.
    #[default]
    Global,
    /// The current layout's own keys, over the global map.
    Layout,
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub search: String,
    /// Only actions that apply in this selection mode.
    pub mode: Option<Mode>,
    pub only_assigned: bool,
    pub recording: Option<Recording>,
    pub clash: Option<Clash>,
    /// Global map or this layout's keys.
    pub scope: Scope,
    /// In the layout scope, only the actions this layout sets.
    pub only_layout: bool,
    /// The global map being edited (saved by Save Input Map).
    pub bindings_draft: BTreeMap<String, String>,
    /// The draft of the current layout's keys.
    pub layout_keys_draft: BTreeMap<String, String>,
    /// The draft of the extra keys (IM-32; global only).
    pub extra_keys_draft: Vec<Binding>,
    /// The commands of the kits that are on (input_map_kits.rs).
    pub(crate) kit_lines: crate::settings::input_map_kits::KitLines,
    /// The Add Key form, while open.
    pub adding: Option<crate::settings::input_map_extra_keys::NewKey>,
    /// The last key map import's report (KF-42), until the editor closes.
    pub import_report: Option<String>,
    /// By Action or By Key (G10, IM-31).
    pub view: crate::settings::input_map_views::View,
    /// The modifier chips (IM-31).
    pub chips: crate::settings::input_map_views::Chips,
    /// By Key: also list the keys that run nothing.
    pub show_unmapped: bool,
    /// The conditional commands being edited (G12); loaded when the
    /// section first shows, saved by Save Input Map.
    pub conditionals_draft: Option<Vec<crate::settings::conditional_commands::Conditional>>,
    /// The custom modifier keys being edited (G13).
    pub modifiers_draft: Vec<String>,
    /// Waiting for a key to make a modifier.
    pub designating: bool,
    /// The modifier whose removal waits for "Remove Anyway" (IM-06).
    pub removing: Option<String>,
}

impl State {
    /// Forget per-session editing state when the editor closes.
    fn close(&mut self) {
        self.recording = None;
        self.clash = None;
        self.adding = None;
        self.import_report = None;
        self.conditionals_draft = None;
        self.designating = false;
        self.removing = None;
    }
}

/// What a frame's key events mean while recording.
#[derive(Clone, Debug, PartialEq)]
pub enum Captured {
    /// A chord, in the input map's text form.
    Chord(String),
    /// Plain Escape: stop recording without changing anything.
    Cancel,
}

/// The key's name in the input map's text form. Symbols stay symbols
/// (`[`, `,`), arrows keep the `Arrow` prefix used by the factory map.
pub fn key_text(key: Key) -> String {
    match key {
        input::KEYPAD_MULTIPLY => "NumpadMultiply".into(),
        input::KEYPAD_EQUALS => "NumpadEquals".into(),
        Key::ArrowUp => "ArrowUp".into(),
        Key::ArrowDown => "ArrowDown".into(),
        Key::ArrowLeft => "ArrowLeft".into(),
        Key::ArrowRight => "ArrowRight".into(),
        _ => {
            let symbol = key.symbol_or_name();
            // "+" separates chord parts, so Plus keeps its name.
            if symbol.len() == 1 && symbol.is_ascii() && symbol != "+" {
                symbol.into()
            } else {
                key.name().into()
            }
        }
    }
}

/// A chord in text form, modifiers in a fixed order (Ctrl, Alt, Shift, Cmd).
/// `keypad` names keypad digits and the keypad decimal point.
pub fn chord_text(mods: Modifiers, key: Key, keypad: bool) -> String {
    let mut parts: Vec<String> = vec![];
    if mods.ctrl {
        parts.push("Ctrl".into());
    }
    if mods.alt {
        parts.push("Alt".into());
    }
    if mods.shift {
        parts.push("Shift".into());
    }
    if mods.mac_cmd {
        parts.push("Cmd".into());
    }
    let name = key_text(key);
    parts.push(match (keypad, key) {
        (true, Key::Period) => "NumpadDecimal".into(),
        (true, Key::Slash) => "NumpadDivide".into(),
        (true, Key::Minus) => "NumpadMinus".into(),
        // Shift turns the keypad's + into its twin.
        (true, Key::Plus | Key::Equals) => "NumpadPlus".into(),
        (true, _) if name.len() == 1 && name.as_bytes()[0].is_ascii_digit() => {
            format!("Numpad{name}")
        }
        _ => name,
    });
    parts.join("+")
}

/// Turn the frame's key events into a captured chord. `numbers` tells the
/// main row's digits from the keypad's (the native layer reports which).
pub fn capture(events: &[Event], numbers: &[crate::native::NumberKey]) -> Option<Captured> {
    events.iter().find_map(|event| match event {
        Event::Key {
            key,
            pressed: true,
            repeat: false,
            modifiers,
            ..
        } => {
            if *key == Key::Escape && modifiers.is_none() {
                return Some(Captured::Cancel);
            }
            // G13: a custom modifier key is held, not recorded.
            if custom_modifiers::is_designated(input::unshifted(*key)) {
                return None;
            }
            // Shift+] arrives as "}": record the key under it, as the
            // factory bindings spell it ("Shift+]").
            let key = &if modifiers.shift {
                input::unshifted(*key)
            } else {
                *key
            };
            let digit = input::physical_digit(*key);
            let keypad = digit.is_some_and(|digit| {
                numbers
                    .iter()
                    .any(|n| n.digit == digit && n.pressed && n.keypad)
            });
            Some(Captured::Chord(format!(
                "{}{}",
                custom_modifiers::held_prefix(),
                chord_text(*modifiers, *key, keypad)
            )))
        }
        // The window turns Cmd+X/C/V into clipboard events, sometimes
        // instead of the key.
        Event::Cut => Some(Captured::Chord("Cmd+X".into())),
        Event::Copy => Some(Captured::Chord("Cmd+C".into())),
        Event::Paste(_) => Some(Captured::Chord("Cmd+V".into())),
        _ => None,
    })
}

/// Same chord, including the keypad/main-row distinction (it lives with
/// the input map, which needs it too).
pub(crate) use crate::input_devices::input::same_chord;

/// Other actions bound to `chord` that can apply at the same time as
/// `action`, as specifically (rows only).
pub fn clashes(bindings: &BTreeMap<String, String>, action: &str, chord: &str) -> Vec<String> {
    clashes_with(bindings, &[], &Binding::row(action, chord))
}

/// The commands of other keys (rows and extra keys) with `key`'s chord
/// that can fire on the same press, neither more specific (IM-22).
pub fn clashes_with(
    rows: &BTreeMap<String, String>,
    extras: &[Binding],
    key: &Binding,
) -> Vec<String> {
    if key.chord.is_empty() {
        return vec![];
    }
    let mut others: Vec<String> = KeyMap::new(rows, extras)
        .bindings
        .into_iter()
        .filter(|other| {
            other.command != key.command
                && same_chord(&other.chord, &key.chord)
                && other.scope.clashes(&key.scope)
        })
        .map(|other| other.command)
        .collect();
    others.dedup();
    others
}

/// Other actions sharing `chord` that never apply at the same time as
/// `action` (shown as information, not a problem).
pub fn shared(bindings: &BTreeMap<String, String>, action: &str, chord: &str) -> Vec<String> {
    if chord.is_empty() {
        return vec![];
    }
    bindings
        .iter()
        .filter(|(other, binding)| {
            other.as_str() != action
                && same_chord(binding, chord)
                && !input::keys_clash(action, other)
        })
        .map(|(other, _)| other.clone())
        .collect()
}

/// Actions whose key blocks Save: a chord that doesn't parse, or one the
/// File menu keeps.
pub fn problems(bindings: &BTreeMap<String, String>) -> BTreeSet<String> {
    bindings
        .iter()
        .filter(|(action, binding)| {
            !binding.is_empty()
                && (input::chord(binding).is_none() || input::reserved_file_chord(action, binding))
        })
        .map(|(action, _)| action.clone())
        .collect()
}

/// Actions whose key clashes with another (rows and extra keys), with the
/// others' commands: warned about, never blocking (IM-35).
pub fn warnings(
    rows: &BTreeMap<String, String>,
    extras: &[Binding],
) -> BTreeMap<String, Vec<String>> {
    rows.iter()
        .filter(|(_, chord)| !chord.is_empty())
        .filter_map(|(action, chord)| {
            let others = clashes_with(rows, extras, &Binding::row(action, chord));
            (!others.is_empty()).then(|| (action.clone(), others))
        })
        .collect()
}

/// Problems in `layout` over `global`: keys of the layout Save can't take.
pub fn problems_in_layout(
    global: &BTreeMap<String, String>,
    layout: &BTreeMap<String, String>,
) -> usize {
    if layout.is_empty() {
        return 0;
    }
    problems(&layout_keys::layered(global, layout))
        .iter()
        .filter(|a| layout.contains_key(*a))
        .count()
}

/// Room for the clash banner (two lines and a row of buttons).
const NOTICE_HEIGHT: f32 = 64.;

const MODES: [(Mode, &str); 4] = [
    (Mode::Vertex, "Vertices"),
    (Mode::Edge, "Edges"),
    (Mode::Polygon, "Polygons"),
    (Mode::Item, "Items"),
];

/// Where an action's shortcut works, in words.
pub fn context(action: &str) -> String {
    let modes: Vec<&str> = MODES
        .iter()
        .filter(|(mode, _)| {
            input::available(action, *mode, false) || input::available(action, *mode, true)
        })
        .map(|(_, name)| *name)
        .collect();
    let idle = MODES
        .iter()
        .any(|(mode, _)| input::available(action, *mode, false));
    let live = MODES
        .iter()
        .any(|(mode, _)| input::available(action, *mode, true));
    let mut text = if modes.len() == MODES.len() {
        "Any mode".to_owned()
    } else {
        modes.join(", ")
    };
    if !idle {
        text = if modes.len() == MODES.len() {
            "While a tool is active".into()
        } else {
            format!("{text}, while a tool is active")
        };
    } else if !live {
        text.push_str(", no active tool");
    }
    // Extra conditions the shortcut dispatcher checks.
    if crate::image_viewer_ui::is_viewer_action(action) {
        text = "Render window focused".into();
    } else if action.ends_with(" View") || crate::viewport_buttons::pointer_view_action(action) {
        text.push_str(", pointer over a viewport (acts on that one)");
    } else if crate::viewport_buttons::hovered_view_action(action) {
        text.push_str(", acts on the viewport under the pointer");
    } else if action.starts_with("Delete Item") {
        text.push_str(
            ", Items list focused (over a viewport: deletes the selected points, edges or polygons with the points left unused, or the items)",
        );
    } else if action == hold_keys::SUSPEND {
        text = "While you hold the key, with a tool on".into();
    } else if action == hold_keys::SHOW_TOOLBOX {
        text = "While you hold the key".into();
    } else if action == "Drop Cube" {
        text = "While the Cube tool is active".into();
    }
    text
}

/// Whether a row passes the editor's search and filters.
pub fn visible(state: &State, action: &str, binding: &str) -> bool {
    if state.only_assigned && binding.is_empty() {
        return false;
    }
    // G10: the modifier chips.
    if !state.chips.pass(binding) {
        return false;
    }
    if let Some(mode) = state.mode
        && !(input::available(action, mode, false) || input::available(action, mode, true))
    {
        return false;
    }
    let query = state.search.trim();
    if query.is_empty() {
        return true;
    }
    // A searched chord ("Shift+X", or one recorded with Find by Key) matches
    // that binding exactly; other text matches names.
    if input::chord(query).is_some() && (query.contains('+') || query.chars().count() == 1) {
        // A key finds what holding it does too.
        if same_chord(binding, query) || same_chord(hold_keys::plain(binding), query) {
            return true;
        }
        if query.contains('+') {
            return false;
        }
    }
    let query = query.to_lowercase();
    if query == "hold" && hold_keys::held_key(binding).is_some() {
        return true;
    }
    action.to_lowercase().contains(&query) || binding.to_lowercase() == query
}

/// How a row's key is marked: it blocks Save, or it clashes (the other
/// commands).
#[derive(Clone, Copy)]
struct RowMarks<'a> {
    problem: bool,
    warning: Option<&'a Vec<String>>,
}

pub(crate) fn shortcut_button(
    text: RichText,
    recording: bool,
    width: f32,
) -> egui::Button<'static> {
    let button = egui::Button::new(text).min_size(vec2(width, 0.));
    if recording {
        button.fill(theme::orange())
    } else {
        button
    }
}

impl Operandi {
    /// Called each frame while the Input Map is open (and no other modal is).
    pub(crate) fn input_map_window(&mut self, ctx: &Context) {
        let was_recording = self.input_map_ui.recording.is_some();
        if let Some(target) = self.input_map_ui.recording.clone() {
            let captured = ctx.input(|i| capture(&i.events, &self.native_numbers));
            match captured {
                Some(Captured::Cancel) => self.input_map_ui.recording = None,
                Some(Captured::Chord(chord)) => {
                    self.input_map_ui.recording = None;
                    match target {
                        Recording::Search => {
                            self.input_map_ui.search = chord;
                            self.input_map_ui.mode = None;
                            self.input_map_ui.only_assigned = false;
                        }
                        Recording::Action(action) => self.assign(&action, chord),
                        Recording::NewKey => {
                            if let Some(adding) = &mut self.input_map_ui.adding {
                                adding.chord = chord;
                            }
                        }
                        Recording::Modifier => self.designate_modifier(&chord),
                    }
                }
                None => {}
            }
            // Keep the keys away from text fields and focus travel.
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
        }
        let shown = self.input_map_shown();
        let problems = problems(&shown);
        let warnings = warnings(&shown, &self.input_map_ui.extra_keys_draft);
        // Save needs both maps clean, whichever one shows.
        let other_problems = match self.input_map_ui.scope {
            Scope::Global => problems_in_layout(
                &self.input_map_ui.bindings_draft,
                &self.input_map_ui.layout_keys_draft,
            ),
            Scope::Layout => self::problems(&self.input_map_ui.bindings_draft)
                .iter()
                .filter(|a| !problems.contains(*a))
                .count(),
        };
        let defaults = input::default_bindings();
        let layout_name = self.layouts.current.clone();
        let mut close = false;
        crate::dialog_place::modal(ctx, Id::new("Input Map")).show(ctx, |ui| {
            ui.set_width(700.);
            ui.heading("Input Map");
            self.input_map_filters(ui);
            self.input_map_view_filters(ui);
            ui.add_space(4.);
            // A fixed-height slot for the clash banner or the hint, so the
            // window doesn't resize (and move its buttons) when one appears.
            let width = ui.available_width();
            ui.allocate_ui(vec2(width, NOTICE_HEIGHT), |ui| {
                ui.set_min_size(vec2(width, NOTICE_HEIGHT));
                if !self.input_map_new_key_form(ui) && !self.input_map_clash(ui) {
                    let hint = match self.input_map_ui.scope {
                        Scope::Global => {
                            "Click a shortcut, then press the keys you want (Esc cancels); \
                             + adds another key with its own panel and modes. Actions that \
                             never apply at the same time share keys (B is Bevel in Polygons, \
                             Edge Bevel in Edges), and a panel's key wins over a global one."
                                .to_owned()
                        }
                        Scope::Layout => format!(
                            "Keys you set here work only in the {layout_name} layout; every other \
                             key comes from the global map. ◆ marks this layout's keys, ◇ a \
                             global key one of them hides here."
                        ),
                    };
                    ui.label(RichText::new(hint).color(theme::weak_text()));
                }
            });
            if self.input_map_ui.view == crate::settings::input_map_views::View::ByKey {
                self.input_map_key_rows(ui);
            } else {
                self.input_map_rows(ui, &shown, &defaults, &problems, &warnings);
            }
            ui.separator();
            egui::CollapsingHeader::new("Advanced")
                .id_salt("input-map-advanced")
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Cube segment detent (logical px, this session)");
                        ui.add(
                            crate::numeric_tab::DragValue::new(&mut self.segment_detent_pixels)
                                .range(1. ..=256.)
                                .speed(1.),
                        );
                    });
                });
            self.input_map_modifier_keys(ui);
            self.input_map_conditionals(ui);
            self.input_map_file_buttons(ui);
            close |=
                self.input_map_buttons(ui, &defaults, &problems, other_problems, was_recording);
            ui.label(&self.status);
        });
        if close {
            self.input_map_ui.close();
        }
    }

    /// The Input Map's list: a row per action the filters let through,
    /// each followed by its extra keys.
    fn input_map_rows(
        &mut self,
        ui: &mut egui::Ui,
        shown: &BTreeMap<String, String>,
        defaults: &BTreeMap<String, String>,
        problems: &BTreeSet<String>,
        warnings: &BTreeMap<String, Vec<String>>,
    ) {
        let state = &self.input_map_ui;
        let only_layout = state.scope == Scope::Layout && state.only_layout;
        let global = state.scope == Scope::Global;
        // A row shows when its own key or one of its extra keys matches.
        let extra_chords = |name: &str| -> Vec<&str> {
            state
                .extra_keys_draft
                .iter()
                .filter(|b| global && b.command == name)
                .map(|b| b.chord.as_str())
                .collect()
        };
        // UIC-311: every pie can be bound, a user's own too; its row is
        // the line that opens it, named "Pie: <name>". A kit command's row
        // is its line too, so a search finds either.
        let all = self.input_map_actions();
        let rows: Vec<String> = all
            .iter()
            .filter(|name| {
                let binding = shown.get(*name).map_or("", String::as_str);
                (visible(state, name, binding)
                    || extra_chords(name)
                        .into_iter()
                        .any(|chord| visible(state, name, chord))
                    || (**name != self.action_label(name)
                        && visible(state, &self.action_label(name), binding)))
                    && (!only_layout || self.input_map_ui.layout_keys_draft.contains_key(*name))
            })
            .cloned()
            .collect();
        let assigned = shown.values().filter(|b| !b.is_empty()).count();
        ui.label(
            RichText::new(format!(
                "Showing {} of {} actions · {assigned} with shortcuts",
                rows.len(),
                all.len()
            ))
            .small()
            .color(theme::weak_text()),
        );
        ui.separator();
        ScrollArea::vertical()
            // A fixed size keeps the window (and its buttons) still
            // while filters change the row count.
            .min_scrolled_height(420.)
            .max_height(420.)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new("input-map-rows")
                    .num_columns(4)
                    .striped(true)
                    .spacing(vec2(12., 4.))
                    .show(ui, |ui| {
                        ui.label(RichText::new("Action").strong());
                        ui.label(RichText::new("Works in").strong());
                        ui.label(RichText::new("Shortcut").strong());
                        ui.label("");
                        ui.end_row();
                        for name in &rows {
                            let marks = RowMarks {
                                problem: problems.contains(name),
                                warning: warnings.get(name),
                            };
                            self.input_map_row(ui, name, shown, defaults, marks);
                            ui.end_row();
                            if global {
                                self.input_map_extra_rows(ui, name);
                            }
                        }
                        if global {
                            self.input_map_line_rows(ui, &all);
                            self.input_map_kit_rows(ui);
                        }
                    });
                if rows.is_empty() {
                    ui.label(RichText::new("No actions match.").color(theme::weak_text()));
                }
            });
    }

    /// Reset, Clear this layout's keys, Save and Cancel; true when the
    /// window should close.
    fn input_map_buttons(
        &mut self,
        ui: &mut egui::Ui,
        defaults: &BTreeMap<String, String>,
        problems: &BTreeSet<String>,
        other_problems: usize,
        was_recording: bool,
    ) -> bool {
        let layout_name = self.layouts.current.clone();
        let mut close = false;
        ui.horizontal(|ui| {
            if self.input_map_ui.scope == Scope::Global {
                let default_extras = crate::input_devices::keymap::default_extra_keys();
                let changed = &self.input_map_ui.bindings_draft != defaults
                    || self.input_map_ui.extra_keys_draft != default_extras;
                if ui
                    .gated(crate::unavailable::unless(changed, "Every shortcut is already the default"), egui::Button::new("Reset All to Defaults"))
                    .on_hover_text("Puts every global shortcut and extra key back to the factory map, plus the key maps in the Key Maps folder. Layouts' own keys stay. Nothing is saved until Save Input Map.")
                    .clicked()
                {
                    // G9: the factory keys plus the Key Maps folder.
                    let base = crate::input_devices::key_map_files::base_beside(
                        &self.environment.paths().input_map(),
                    );
                    self.input_map_ui.bindings_draft = base.actions;
                    self.input_map_ui.extra_keys_draft = base.extras;
                    self.input_map_ui.clash = None;
                    self.input_map_ui.adding = None;
                    self.status = "All shortcuts reset to defaults (not saved yet)".into();
                }
            }
            if ui
                .gated(
                    crate::unavailable::unless(
                        !self.input_map_ui.layout_keys_draft.is_empty(),
                        &format!("The {layout_name} layout has no keys of its own"),
                    ),
                    egui::Button::new("Clear this layout's keys"),
                )
                .on_hover_text(format!(
                    "The {layout_name} layout goes back to the global keys. Nothing is saved until Save Input Map."
                ))
                .clicked()
            {
                self.input_map_ui.layout_keys_draft.clear();
                if self.input_map_ui.scope == Scope::Layout {
                    self.input_map_ui.clash = None;
                }
                self.status = format!("{layout_name} uses the global keys (not saved yet)");
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let other = match self.input_map_ui.scope {
                    Scope::Global => format!("Press new keys for the shortcuts marked in red under This layout ({layout_name}) first."),
                    Scope::Layout => "Press new keys for the shortcuts marked in red under Global first.".to_owned(),
                };
                let save = ui.gated(
                    if problems.is_empty() {
                        crate::unavailable::unless(other_problems == 0, &other)
                    } else {
                        crate::unavailable::unless(false, "Press new keys for the shortcuts marked in red first.")
                    },
                    egui::Button::new("Save Input Map"),
                );
                if save.clicked() {
                    self.save_input_map();
                    if !self.show_bindings {
                        close = true;
                    }
                }
                if ui.button("Cancel").clicked()
                    || (!was_recording && ui.input(|i| i.key_pressed(Key::Escape)))
                {
                    self.show_bindings = false;
                    close = true;
                }
                let count = problems.len() + other_problems;
                if count > 0 {
                    ui.colored_label(
                        theme::error(),
                        format!(
                            "{} shortcut{} to fix",
                            count,
                            if count == 1 { "" } else { "s" }
                        ),
                    );
                }
            });
        });
        close
    }

    fn input_map_filters(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            // LAY-20 / UIC-201: which key map the rows show and change.
            ui.label("Keys for");
            let layout = format!("This layout ({})", self.layouts.current);
            let before = self.input_map_ui.scope;
            crate::controls::dropdown::ComboBox::from_id_salt("input-map-scope")
                .selected_text(match before {
                    Scope::Global => "Global".to_owned(),
                    Scope::Layout => layout.clone(),
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.input_map_ui.scope, Scope::Global, "Global")
                        .on_hover_text("The keys every layout uses unless it sets its own");
                    ui.selectable_value(&mut self.input_map_ui.scope, Scope::Layout, layout)
                        .on_hover_text("Keys only this layout uses; the rest come from Global");
                });
            if self.input_map_ui.scope != before {
                self.input_map_ui.recording = None;
                self.input_map_ui.clash = None;
                self.input_map_ui.adding = None;
            }
            if self.input_map_ui.scope == Scope::Layout {
                ui.checkbox(
                    &mut self.input_map_ui.only_layout,
                    "Only this layout's keys",
                );
            }
        });
        ui.horizontal(|ui| {
            let search = ui.add(
                crate::controls::field_edit::singleline(&mut self.input_map_ui.search)
                    .hint_text("Search actions or keys (e.g. Shift+X)")
                    .desired_width(260.),
            );
            self.text_editors.insert(search.id);
            crate::numeric_tab::register(ui, &search, Some(&self.input_map_ui.search));
            let finding = self.input_map_ui.recording == Some(Recording::Search);
            if ui
                .add(shortcut_button(
                    RichText::new(if finding {
                        "Press keys…"
                    } else {
                        "Find by Key"
                    }),
                    finding,
                    0.,
                ))
                .on_hover_text("Press a shortcut to see which actions use it")
                .clicked()
            {
                self.input_map_ui.recording = (!finding).then_some(Recording::Search);
            }
            if !self.input_map_ui.search.is_empty()
                && ui.small_button("✕").on_hover_text("Clear search").clicked()
            {
                self.input_map_ui.search.clear();
            }
            let label = MODES
                .iter()
                .find(|(m, _)| Some(*m) == self.input_map_ui.mode)
                .map_or("All modes", |(_, name)| name);
            crate::controls::dropdown::ComboBox::from_id_salt("input-map-mode")
                .selected_text(label)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.input_map_ui.mode, None, "All modes");
                    for (mode, name) in MODES {
                        ui.selectable_value(&mut self.input_map_ui.mode, Some(mode), name);
                    }
                });
            ui.checkbox(&mut self.input_map_ui.only_assigned, "Only with shortcuts");
        });
    }

    /// The clash warning after an assignment (IM-35): both keys stay
    /// unless the user removes one; false when there's nothing to show.
    fn input_map_clash(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(clash) = self.input_map_ui.clash.clone() else {
            return false;
        };
        // The banner goes away once the clash is resolved some other way.
        let shown = self.input_map_shown();
        let key = Binding::row(&clash.action, &clash.chord);
        if shown.get(&clash.action) != Some(&clash.chord)
            || clashes_with(&shown, &self.input_map_ui.extra_keys_draft, &key).is_empty()
        {
            self.input_map_ui.clash = None;
            return false;
        }
        // Rows' names, not their lines ("Pie: View Direction").
        let others: Vec<String> = clash.others.iter().map(|o| self.action_label(o)).collect();
        let action = self.action_label(&clash.action);
        egui::Frame::group(ui.style())
            .stroke(egui::Stroke::new(1.0_f32, theme::orange()))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(format!(
                    "{} already does {} wherever {} works. Both are kept; where both \
                     apply, your own key runs instead of a factory one.",
                    input::display_chord(&clash.chord),
                    others.join(", "),
                    action
                ));
                ui.horizontal(|ui| {
                    let label = if others.len() == 1 {
                        format!("Remove it from {}", others[0])
                    } else {
                        "Remove it from the others".into()
                    };
                    if ui.button(label).clicked() {
                        for other in &clash.others {
                            self.input_map_draft_mut()
                                .insert(other.clone(), String::new());
                        }
                        self.input_map_ui.clash = None;
                        self.status =
                            format!("{} now runs {}", input::display_chord(&clash.chord), action);
                    }
                    if ui
                        .button("Keep Both")
                        .on_hover_text("Close this warning; the row stays marked")
                        .clicked()
                    {
                        self.input_map_ui.clash = None;
                    }
                    if ui
                        .button(format!("Undo (keep {} as it was)", action))
                        .clicked()
                    {
                        let draft = self.input_map_draft_mut();
                        match &clash.previous {
                            Some(previous) => {
                                draft.insert(clash.action.clone(), previous.clone());
                            }
                            None => {
                                draft.remove(&clash.action);
                            }
                        }
                        self.input_map_ui.clash = None;
                        self.status.clear();
                    }
                });
            });
        true
    }

    fn input_map_row(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        shown: &BTreeMap<String, String>,
        defaults: &BTreeMap<String, String>,
        marks: RowMarks<'_>,
    ) {
        let scope = self.input_map_ui.scope;
        let binding = shown.get(name).cloned().unwrap_or_default();
        // In the layout scope "the default" is the global key.
        let default = match scope {
            Scope::Global => defaults.get(name).cloned().unwrap_or_default(),
            Scope::Layout => self
                .input_map_ui
                .bindings_draft
                .get(name)
                .cloned()
                .unwrap_or_default(),
        };
        let modified = match scope {
            Scope::Global => binding != default,
            Scope::Layout => self.input_map_ui.layout_keys_draft.contains_key(name),
        };
        let title = self.action_label(name);
        // A kit command's hover also gives the line it runs.
        let runs = match self.input_map_ui.kit_lines.contains_key(name) {
            true => format!("\nRuns {name}"),
            false => String::new(),
        };
        let mut label = RichText::new(title);
        if modified {
            label = label.color(theme::orange());
        }
        let layout = self.layouts.current.clone();
        let mark = layout_keys::mark(
            &self.input_map_ui.bindings_draft,
            &self.input_map_ui.layout_keys_draft,
            name,
        );
        ui.horizontal(|ui| {
            let from = match (scope, modified) {
                (Scope::Global, true) => format!(
                    "Changed. Default: {}",
                    if default.is_empty() { "none" } else { &default }
                ),
                (Scope::Global, false) => "Default shortcut".into(),
                (Scope::Layout, true) => format!("Set for the {layout} layout"),
                (Scope::Layout, false) => "Uses the global key".into(),
            };
            ui.label(label).on_hover_text(from + &runs);
            // A kit button's name can say little without its tab ("1 cm"),
            // so one with arguments shows its line.
            if !runs.is_empty() && name.contains(' ') {
                ui.label(RichText::new(name).small().color(theme::weak_text()));
            }
            // UIC-201: a key the current layout sets or hides is marked,
            // and the tooltip names the layout.
            match &mark {
                Some(Mark::Set { global }) => {
                    let mine = self.input_map_ui.layout_keys_draft.get(name).cloned().unwrap_or_default();
                    ui.label(RichText::new("◆").color(theme::cyan()))
                        .on_hover_text(format!(
                            "The {layout} layout sets this key: {} there (global key: {})",
                            if mine.is_empty() { "none".to_owned() } else { input::display_chord(&mine) },
                            if global.is_empty() { "none".to_owned() } else { input::display_chord(global) },
                        ));
                }
                Some(Mark::Hidden { by }) => {
                    ui.label(RichText::new("◇").color(theme::cyan()))
                        .on_hover_text(format!(
                            "In the {layout} layout this key runs {by} instead (the layout's own key)"
                        ));
                }
                None => {}
            }
        });
        ui.label(
            RichText::new(self.input_map_works_in(name))
                .small()
                .color(theme::weak_text()),
        );
        self.input_map_shortcut_button(ui, name, &binding, shown, marks);
        ui.horizontal(|ui| {
            if ui
                .gated(
                    crate::unavailable::unless(!binding.is_empty(), "No shortcut to clear"),
                    egui::Button::new("Clear").small(),
                )
                .on_hover_text(match scope {
                    Scope::Global => "Remove this shortcut".to_owned(),
                    Scope::Layout => format!("No key for this action in the {layout} layout"),
                })
                .clicked()
            {
                self.input_map_draft_mut()
                    .insert(name.into(), String::new());
            }
            match scope {
                Scope::Global => {
                    if ui
                        .gated(
                            crate::unavailable::unless(modified, "Already the default shortcut"),
                            egui::Button::new("Reset").small(),
                        )
                        .on_hover_text(format!(
                            "Back to the default: {}",
                            if default.is_empty() { "none" } else { &default }
                        ))
                        .clicked()
                    {
                        self.assign(name, default.clone());
                    }
                    self.input_map_add_key_button(ui, name);
                }
                Scope::Layout => {
                    if ui
                        .gated(
                            crate::unavailable::unless(modified, "Already uses the global key"),
                            egui::Button::new("Use Global").small(),
                        )
                        .on_hover_text(format!(
                            "Back to the global key: {}",
                            if default.is_empty() { "none" } else { &default }
                        ))
                        .clicked()
                    {
                        self.input_map_ui.layout_keys_draft.remove(name);
                        self.input_map_ui.clash = None;
                    }
                }
            }
            // Keep row heights steady when buttons are disabled.
            ui.allocate_exact_size(vec2(0., 0.), Sense::hover());
        });
    }

    /// A row's shortcut: click it, then press the new keys.
    fn input_map_shortcut_button(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        binding: &str,
        shown: &BTreeMap<String, String>,
        marks: RowMarks<'_>,
    ) {
        let recording =
            self.input_map_ui.recording.as_ref() == Some(&Recording::Action(name.to_owned()));
        let text = if recording {
            RichText::new("Press keys…").color(theme::on_orange())
        } else if binding.is_empty() {
            RichText::new("—").color(theme::weak_text())
        } else if marks.problem {
            RichText::new(input::display_chord(binding)).color(theme::error())
        } else if marks.warning.is_some() {
            RichText::new(format!("⚠ {}", input::display_chord(binding))).color(theme::orange())
        } else {
            RichText::new(input::display_chord(binding))
        };
        let mut button = ui.add(shortcut_button(text, recording, 130.));
        button = match (marks.problem, marks.warning) {
            (true, _) => button.on_hover_text(
                "Not a key Operandi can use here (unreadable, or kept for the File menu); press a new one",
            ),
            (false, Some(others)) => button.on_hover_text(format!(
                "Also does {} at the same time. Both are kept; your own key runs instead of a factory one.",
                others.join(", ")
            )),
            (false, None) if recording => button.on_hover_text("Press the keys; Esc cancels"),
            (false, None) => {
                let shared = shared(shown, name, binding);
                if shared.is_empty() {
                    button.on_hover_text("Click, then press the new shortcut")
                } else {
                    button.on_hover_text(format!(
                        "Click, then press the new shortcut.\nAlso used (in other contexts) by {}",
                        shared.join(", ")
                    ))
                }
            }
        };
        if button.clicked() {
            self.input_map_ui.recording = (!recording).then(|| Recording::Action(name.to_owned()));
        }
    }

    /// Every row the Input Map lists: the factory actions, then any pie
    /// they don't already open (a user's pies, UIC-311), then the kits'
    /// commands and any other line with a key (input_map_kits.rs).
    pub(crate) fn input_map_actions(&self) -> Vec<String> {
        let mut rows: Vec<String> = input::ACTIONS
            .iter()
            .map(|&(name, _)| name.to_owned())
            .collect();
        for id in self.pie_ids() {
            let line = crate::pie_menu::line(&id);
            if !rows.contains(&line) {
                rows.push(line);
            }
        }
        self.add_input_map_lines(&mut rows);
        rows
    }

    /// Open the Input Map on the saved maps: the global one and the
    /// current layout's keys.
    pub(crate) fn open_input_map(&mut self) {
        self.input_map_ui.bindings_draft = self.global_keys.actions.clone();
        self.input_map_ui.layout_keys_draft = self.current_layout_keys();
        self.input_map_ui.extra_keys_draft = self.global_keys.extras.clone();
        self.input_map_ui.modifiers_draft = self.global_keys.modifiers.clone();
        self.note_input_map_kits();
        self.show_bindings = true;
    }

    /// Wait for the next chord to assign to `action` (Esc cancels).
    pub(crate) fn record_keys_for(&mut self, action: String) {
        self.input_map_ui.recording = Some(Recording::Action(action));
    }

    /// The action the Input Map is waiting for keys for, if any.
    #[cfg(test)]
    pub(crate) fn recording_keys_for(&self) -> Option<&str> {
        match &self.input_map_ui.recording {
            Some(Recording::Action(action)) => Some(action),
            _ => None,
        }
    }

    /// The map the rows show: the global draft, or the layout's keys over
    /// it.
    pub(crate) fn input_map_shown(&self) -> BTreeMap<String, String> {
        match self.input_map_ui.scope {
            Scope::Global => self.input_map_ui.bindings_draft.clone(),
            Scope::Layout => layout_keys::layered(
                &self.input_map_ui.bindings_draft,
                &self.input_map_ui.layout_keys_draft,
            ),
        }
    }

    /// The draft the editor changes in its scope.
    fn input_map_draft_mut(&mut self) -> &mut BTreeMap<String, String> {
        match self.input_map_ui.scope {
            Scope::Global => &mut self.input_map_ui.bindings_draft,
            Scope::Layout => &mut self.input_map_ui.layout_keys_draft,
        }
    }

    /// Put `chord` on `action` in the draft and report any clash.
    pub(crate) fn assign(&mut self, action: &str, chord: String) {
        // Some rows are holds only, whatever key they get.
        let chord = hold_keys::for_action(action, &chord);
        if input::reserved_file_chord(action, &chord) {
            self.status = format!(
                "{} is reserved for the File menu",
                input::display_chord(&chord)
            );
            return;
        }
        let scope = self.input_map_ui.scope;
        let before = self.input_map_shown();
        let draft = self.input_map_draft_mut();
        let mut previous = draft.insert(action.to_owned(), chord.clone());
        if scope == Scope::Global {
            previous = Some(previous.unwrap_or_default());
        }
        let shown = self.input_map_shown();
        let extras = match scope {
            Scope::Global => self.input_map_ui.extra_keys_draft.as_slice(),
            Scope::Layout => &[],
        };
        let others = clashes_with(&shown, extras, &Binding::row(action, &chord));
        self.input_map_ui.clash = (!others.is_empty()).then(|| Clash {
            action: action.to_owned(),
            chord: chord.clone(),
            others,
            previous,
        });
        let name = self.action_label(action);
        let layout = &self.layouts.current;
        let key = input::display_chord(&chord);
        self.status = match scope {
            Scope::Global if chord.is_empty() => format!("{name} has no shortcut"),
            Scope::Global => format!("{name}: {key} (not saved yet)"),
            Scope::Layout if chord.is_empty() => {
                format!("{name} has no key in the {layout} layout (not saved yet)")
            }
            Scope::Layout => {
                // Global keys this one now hides in the layout.
                let hidden: Vec<String> = before
                    .iter()
                    .filter(|(other, b)| {
                        other.as_str() != action
                            && !b.is_empty()
                            && shown.get(*other).is_some_and(String::is_empty)
                    })
                    .map(|(other, _)| other.clone())
                    .collect();
                if hidden.is_empty() {
                    format!("{name}: {key} in the {layout} layout (not saved yet)")
                } else {
                    format!(
                        "{name}: {key} in the {layout} layout, instead of {} there (not saved yet)",
                        hidden.join(", ")
                    )
                }
            }
        };
    }

    /// Write the drafts (the input map file and the current layout's keys)
    /// and make them live.
    pub(crate) fn save_input_map(&mut self) {
        // Every chord must be one Operandi reads, globally and with this
        // layout's keys on top. Clashes are allowed (IM-35).
        if !input::chords_valid(&self.input_map_ui.bindings_draft)
            || problems_in_layout(
                &self.input_map_ui.bindings_draft,
                &self.input_map_ui.layout_keys_draft,
            ) > 0
        {
            self.status =
                "Some keys can't be used; press new ones for the keys marked in red".into();
            return;
        }
        // Only what differs from the factory keys (G4, keymap_file.rs).
        let keys = crate::input_devices::keymap_file::Keys {
            actions: self.input_map_ui.bindings_draft.clone(),
            extras: self.input_map_ui.extra_keys_draft.clone(),
            modifiers: self.input_map_ui.modifiers_draft.clone(),
        };
        // G12: conditional commands are checked before anything is written.
        if let Err(e) = self.save_conditional_commands() {
            self.status = format!("Conditional command {e}");
            return;
        }
        if let Err(e) = self.save_global_keys(keys) {
            self.status = e;
            return;
        }
        let layout = self.layouts.current.clone();
        if let Err(e) = self.set_layout_keys(&layout, self.input_map_ui.layout_keys_draft.clone()) {
            self.status = e;
            return;
        }
        self.refresh_bindings();
        self.status = "Input map saved".into();
        self.show_bindings = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_round_trips_through_its_text() {
        for &key in Key::ALL {
            for mods in [
                Modifiers::NONE,
                Modifiers::SHIFT,
                Modifiers::ALT | Modifiers::SHIFT,
                Modifiers::CTRL,
                crate::tests::PLATFORM_CMD | Modifiers::SHIFT,
            ] {
                let text = chord_text(mods, key, false);
                assert!(
                    input::matches_chord(&text, key, mods),
                    "{key:?} {mods:?} -> {text:?} doesn't parse back"
                );
            }
        }
    }

    #[test]
    fn recorded_text_matches_the_factory_spelling() {
        let cmd = Modifiers::MAC_CMD | Modifiers::COMMAND;
        assert_eq!(
            chord_text(cmd | Modifiers::SHIFT, Key::Z, false),
            "Shift+Cmd+Z"
        );
        assert_eq!(
            chord_text(Modifiers::ALT | Modifiers::SHIFT, Key::A, false),
            "Alt+Shift+A"
        );
        assert_eq!(
            chord_text(Modifiers::SHIFT, Key::ArrowUp, false),
            "Shift+ArrowUp"
        );
        assert_eq!(
            chord_text(Modifiers::SHIFT, Key::CloseBracket, false),
            "Shift+]"
        );
        assert_eq!(chord_text(cmd, Key::Comma, false), "Cmd+,");
        assert_eq!(chord_text(Modifiers::NONE, Key::Num1, true), "Numpad1");
        assert_eq!(
            chord_text(Modifiers::NONE, Key::Period, true),
            "NumpadDecimal"
        );
        assert_eq!(chord_text(Modifiers::NONE, Key::Num1, false), "1");
    }

    fn key(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    #[test]
    fn capture_handles_escape_space_keypad_and_clipboard() {
        assert_eq!(
            capture(&[key(Key::Escape, Modifiers::NONE)], &[]),
            Some(Captured::Cancel)
        );
        assert_eq!(
            capture(&[key(Key::Escape, Modifiers::SHIFT)], &[]),
            Some(Captured::Chord("Shift+Escape".into()))
        );
        assert_eq!(
            capture(&[key(Key::Space, Modifiers::NONE)], &[]),
            Some(Captured::Chord("Space".into()))
        );
        let pad = crate::native::NumberKey {
            digit: 4,
            keypad: true,
            pressed: true,
        };
        assert_eq!(
            capture(&[key(Key::Num4, Modifiers::NONE)], &[pad]),
            Some(Captured::Chord("Numpad4".into()))
        );
        assert_eq!(
            capture(&[key(Key::Num4, Modifiers::NONE)], &[]),
            Some(Captured::Chord("4".into()))
        );
        assert_eq!(
            capture(&[Event::Copy], &[]),
            Some(Captured::Chord("Cmd+C".into()))
        );
        assert_eq!(capture(&[], &[]), None);
    }

    #[test]
    fn factory_map_has_no_problems_and_context_sharing_is_not_a_clash() {
        let defaults = input::default_bindings();
        assert!(problems(&defaults).is_empty());
        // B is Bevel in Polygon mode and Edge Bevel in Edge mode.
        assert!(clashes(&defaults, "Bevel", "B").is_empty());
        assert!(shared(&defaults, "Bevel", "B").contains(&"Edge Bevel".to_owned()));
    }

    #[test]
    fn a_clash_is_found_both_ways_and_numpad_differs_from_digits() {
        let mut map = input::default_bindings();
        map.insert("Move".into(), "R".into());
        assert_eq!(clashes(&map, "Move", "R"), vec!["Scale".to_owned()]);
        // A clash is a warning, not a problem that blocks Save (IM-35).
        assert!(problems(&map).is_empty());
        let warnings = warnings(&map, &[]);
        assert!(warnings.contains_key("Move") && warnings.contains_key("Scale"));
        // Numpad1 (Top View) and 1 (Vertices) are different keys.
        assert!(clashes(&map, "Top View", "Numpad1").is_empty());
        // A view key on 1 doesn't clash with Vertices' 1: over a view the
        // view key wins (IM-22), elsewhere 1 is still Vertices.
        map.insert("Top View".into(), "1".into());
        assert!(clashes(&map, "Top View", "1").is_empty());
        assert_eq!(shared(&map, "Top View", "1"), vec!["Vertices".to_owned()]);
    }

    #[test]
    fn contexts_read_as_words() {
        assert_eq!(context("Undo"), "Any mode");
        assert_eq!(context("Bevel"), "Polygons");
        assert_eq!(context("Loop"), "Vertices, Edges, Polygons");
        assert_eq!(context("Detriangulate"), "Any mode, no active tool");
        assert_eq!(context("Drop"), "While a tool is active");
        assert_eq!(
            context("Top View"),
            "Any mode, pointer over a viewport (acts on that one)"
        );
        assert!(context("Frame All").ends_with(", acts on the viewport under the pointer"));
    }

    #[test]
    fn search_matches_names_and_keys() {
        let mut state = State::default();
        let check = |state: &State, action, binding| visible(state, action, binding);
        state.search = "bev".into();
        assert!(check(&state, "Edge Bevel", "B"));
        assert!(!check(&state, "Move", "W"));
        state.search = "Shift+X".into();
        assert!(check(&state, "Extrude", "Shift+X"));
        assert!(!check(&state, "Snapping Toggle", "X"));
        assert!(!check(&state, "Shift Thing", ""));
        // A single key finds its binding and names containing it.
        state.search = "w".into();
        assert!(check(&state, "Move", "W"));
        assert!(check(&state, "Wireframe View", "Numpad7"));
        state.search.clear();
        state.mode = Some(Mode::Edge);
        assert!(check(&state, "Edge Bevel", "B"));
        assert!(!check(&state, "Bevel", "B"));
        state.mode = None;
        state.only_assigned = true;
        assert!(!check(&state, "Cube", ""));
    }
}

#[cfg(test)]
mod window_tests {
    use super::*;
    use crate::tests::{draw, key, pointer};
    use egui::accesskit::{self, Role};

    fn frame(a: &mut Operandi, ctx: &Context, events: Vec<Event>) -> Vec<accesskit::Node> {
        draw(a, ctx, vec2(1440., 1000.), events)
            .platform_output
            .accesskit_update
            .expect("AccessKit enabled")
            .nodes
            .into_iter()
            .map(|(_, n)| n)
            .collect()
    }

    fn click(a: &mut Operandi, ctx: &Context, label: &str) {
        let nodes = frame(a, ctx, vec![]);
        // The first enabled button with this label.
        let node = nodes
            .iter()
            .find(|n| n.role() == Role::Button && n.label() == Some(label) && !n.is_disabled())
            .unwrap_or_else(|| panic!("{label} button"));
        let b = node.bounds().expect("bounds");
        let at = egui::pos2(((b.x0 + b.x1) / 2.) as f32, ((b.y0 + b.y1) / 2.) as f32);
        frame(a, ctx, vec![Event::PointerMoved(at)]);
        frame(a, ctx, vec![pointer(at, true, Modifiers::NONE)]);
        frame(a, ctx, vec![pointer(at, false, Modifiers::NONE)]);
    }

    #[test]
    fn press_to_assign_resolve_a_clash_and_save() {
        let ctx = Context::default();
        theme::install(&ctx);
        ctx.enable_accesskit();
        let mut a = Operandi::empty();
        a.show_bindings = true;
        a.input_map_ui.bindings_draft = a.bindings.clone();
        a.input_map_ui.search = "Move".into();
        for _ in 0..2 {
            frame(&mut a, &ctx, vec![]);
        }
        click(&mut a, &ctx, "W");
        assert_eq!(
            a.input_map_ui.recording,
            Some(Recording::Action("Move".into()))
        );
        // Esc while recording cancels the recording, not the window.
        frame(&mut a, &ctx, vec![key(Key::Escape)]);
        assert_eq!(a.input_map_ui.recording, None);
        assert!(a.show_bindings);
        assert_eq!(a.input_map_ui.bindings_draft["Move"], "W");

        click(&mut a, &ctx, "W");
        frame(&mut a, &ctx, vec![key(Key::R)]);
        assert_eq!(a.input_map_ui.bindings_draft["Move"], "R");
        assert_eq!(
            a.input_map_ui.clash.as_ref().map(|c| c.others.clone()),
            Some(vec!["Scale".to_owned()])
        );
        assert!(!warnings(&a.input_map_ui.bindings_draft, &[]).is_empty());
        click(&mut a, &ctx, "Remove it from Scale");
        assert_eq!(a.input_map_ui.bindings_draft["Scale"], "");
        assert!(a.input_map_ui.clash.is_none());
        // Live bindings change only on save.
        assert_eq!(a.bindings["Move"], "W");
        click(&mut a, &ctx, "Save Input Map");
        assert_eq!(a.status, "Input map saved");
        assert!(!a.show_bindings);
        assert_eq!(a.bindings["Move"], "R");
        let loaded = input::load_bindings(&a.environment.paths().input_map());
        assert_eq!(loaded["Move"], "R");
        assert_eq!(loaded["Scale"], "");
    }

    #[test]
    fn undo_on_a_clash_restores_the_old_shortcut_and_cancel_discards() {
        let ctx = Context::default();
        theme::install(&ctx);
        ctx.enable_accesskit();
        let mut a = Operandi::empty();
        a.show_bindings = true;
        // Keep the Rotate row as the only enabled Clear button in this
        // search. Scale still owns R and supplies the clash.
        a.input_map_ui.bindings_draft = a.bindings.clone();
        for action in ["Axis Rotate", "Rotate Work Plane X", "Rotate Work Plane Z"] {
            a.input_map_ui
                .bindings_draft
                .insert(action.into(), String::new());
        }
        a.input_map_ui.search = "Rotate".into();
        frame(&mut a, &ctx, vec![]);
        click(&mut a, &ctx, "E");
        frame(&mut a, &ctx, vec![key(Key::R)]);
        click(&mut a, &ctx, "Undo (keep Rotate as it was)");
        assert_eq!(a.input_map_ui.bindings_draft["Rotate"], "E");
        assert!(a.input_map_ui.clash.is_none());
        click(&mut a, &ctx, "Clear");
        assert_eq!(a.input_map_ui.bindings_draft["Rotate"], "");
        click(&mut a, &ctx, "Cancel");
        assert!(!a.show_bindings);
        assert_eq!(a.bindings["Rotate"], "E");
    }
}
