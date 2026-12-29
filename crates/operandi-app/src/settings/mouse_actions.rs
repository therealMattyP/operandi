//! Mouse actions for the 3D views (input-map spec G8, IM-11): which mouse
//! button and modifiers start each selection gesture, and which buttons
//! drive the live tool. Preferences > Input > Mouse Actions edits them.
//! The navigation chords are `mouse_map.rs`'s; this covers the rest of
//! the mouse.
//!
//! The app's own press handling stays written for the factory chords
//! (plain left selects, Shift adds, Ctrl removes, right lassos, middle
//! lassos through; a live tool's left, right and middle). A press the user
//! moved is translated, as it arrives, into the factory chord of the
//! action it now starts, and its release follows it. So every tool and
//! gesture that reads the press follows the map without being changed,
//! and a map left at its defaults changes nothing.
//!
//! Provisional (SPECIFICATION_QUESTIONS IM-Q5): two tables, Selection
//! (no tool live) and Tool (a tool live); a tool's other modifiers pass
//! through; navigation chords are matched first; a factory chord whose
//! action moved elsewhere does nothing (IM-23); Cmd presses on a Mac
//! (the modelling menu) are never translated; the UV view, the
//! Schematic and the panels keep their own mouse handling for now.
use crate::preferences::NavigationPreset;
use crate::settings::mouse_map::{Button, MouseChord};
use crate::unavailable::Gate;
use eframe::egui::{self, Event, Modifiers, PointerButton};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;

/// Which presses an action is matched against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Table {
    /// No tool is live: the press selects.
    Selection,
    /// A tool is live: the press drives it. Modifiers held beyond the
    /// action's own pass through to the tool (Ctrl constrains, etc.).
    Tool,
}

/// One remappable mouse action.
pub struct Action {
    pub name: &'static str,
    /// The action's name in the saved file and in `pref.value`
    /// (`input.mouse_actions.<key>.button`).
    pub key: &'static str,
    pub table: Table,
    /// The factory chord, which the app's press handling is written for.
    pub default: MouseChord,
}

const fn chord(button: Button, shift: bool, ctrl: bool) -> MouseChord {
    MouseChord {
        button,
        shift,
        ctrl,
        alt: false,
    }
}

/// How many actions there are; the saved map has one slot each.
pub const COUNT: usize = 12;

/// Every action, in the order Preferences lists them (and the order that
/// decides which of two actions on one chord wins).
pub const ACTIONS: [Action; COUNT] = [
    Action {
        name: "Select",
        key: "select",
        table: Table::Selection,
        default: chord(Button::Left, false, false),
    },
    Action {
        name: "Add to Selection",
        key: "add_to_selection",
        table: Table::Selection,
        default: chord(Button::Left, true, false),
    },
    Action {
        name: "Remove from Selection",
        key: "remove_from_selection",
        table: Table::Selection,
        default: chord(Button::Left, false, true),
    },
    Action {
        name: "Lasso",
        key: "lasso",
        table: Table::Selection,
        default: chord(Button::Right, false, false),
    },
    Action {
        name: "Lasso Add",
        key: "lasso_add",
        table: Table::Selection,
        default: chord(Button::Right, true, false),
    },
    Action {
        name: "Lasso Remove",
        key: "lasso_remove",
        table: Table::Selection,
        default: chord(Button::Right, false, true),
    },
    Action {
        name: "Lasso Through",
        key: "lasso_through",
        table: Table::Selection,
        default: chord(Button::Middle, false, false),
    },
    Action {
        name: "Lasso Through Add",
        key: "lasso_through_add",
        table: Table::Selection,
        default: chord(Button::Middle, true, false),
    },
    Action {
        name: "Lasso Through Remove",
        key: "lasso_through_remove",
        table: Table::Selection,
        default: chord(Button::Middle, false, true),
    },
    Action {
        name: "Tool: Main",
        key: "tool_main",
        table: Table::Tool,
        default: chord(Button::Left, false, false),
    },
    Action {
        name: "Tool: Alternate",
        key: "tool_alternate",
        table: Table::Tool,
        default: chord(Button::Right, false, false),
    },
    Action {
        name: "Tool: Middle",
        key: "tool_middle",
        table: Table::Tool,
        default: chord(Button::Middle, false, false),
    },
];

/// The user's mouse actions: each [`ACTIONS`] entry's chord, or None when
/// it has none ("(none)": the action can't be started with the mouse).
/// Saved by action key, every action written out, so `pref.value` (and
/// the Preferences rows, which run through it) can set each part.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Saved", into = "Saved")]
pub struct MouseActions(pub [Option<MouseChord>; COUNT]);

impl Default for MouseActions {
    fn default() -> Self {
        Self(ACTIONS.map(|a| Some(a.default)))
    }
}

/// The saved form: action key to setting. Unknown keys are ignored and
/// missing ones keep their factory chord.
type Saved = std::collections::BTreeMap<String, Setting>;

/// One action as saved: plain fields, one `pref.value` leaf each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Setting {
    button: Pick,
    #[serde(default)]
    shift: bool,
    #[serde(default)]
    ctrl: bool,
    #[serde(default)]
    alt: bool,
}

/// A saved button, or none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Pick {
    Left,
    Middle,
    Right,
    #[serde(rename = "None")]
    Unmapped,
}

impl From<Saved> for MouseActions {
    fn from(saved: Saved) -> Self {
        let mut map = Self::default();
        for (i, a) in ACTIONS.iter().enumerate() {
            if let Some(s) = saved.get(a.key) {
                let button = match s.button {
                    Pick::Left => Some(Button::Left),
                    Pick::Middle => Some(Button::Middle),
                    Pick::Right => Some(Button::Right),
                    Pick::Unmapped => None,
                };
                map.0[i] = button.map(|button| MouseChord {
                    button,
                    shift: s.shift,
                    ctrl: s.ctrl,
                    alt: s.alt,
                });
            }
        }
        map
    }
}

impl From<MouseActions> for Saved {
    fn from(map: MouseActions) -> Self {
        ACTIONS
            .iter()
            .zip(map.0)
            .map(|(a, chord)| {
                let c = chord.unwrap_or(MouseChord {
                    button: Button::Left,
                    shift: false,
                    ctrl: false,
                    alt: false,
                });
                let button = match chord.map(|c| c.button) {
                    Some(Button::Left) => Pick::Left,
                    Some(Button::Middle) => Pick::Middle,
                    Some(Button::Right) => Pick::Right,
                    None => Pick::Unmapped,
                };
                let setting = Setting {
                    button,
                    shift: c.shift,
                    ctrl: c.ctrl,
                    alt: c.alt,
                };
                (a.key.to_owned(), setting)
            })
            .collect()
    }
}

/// What becomes of a press.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Remap {
    /// It reaches the view as it is.
    Keep,
    /// It reaches the view as this button and these modifiers.
    To(PointerButton, Modifiers),
    /// It does nothing: its factory action moved to another chord.
    Drop,
}

impl MouseActions {
    /// Whether every action has its factory chord.
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Action `i`'s chord, or None when it is unmapped.
    pub fn chord(&self, i: usize) -> Option<MouseChord> {
        self.0[i]
    }

    /// Set action `i`'s chord (None: unmapped).
    pub fn set(&mut self, i: usize, chord: Option<MouseChord>) {
        self.0[i] = chord;
    }

    /// What a press of `button` with `mods` becomes in a 3D view.
    pub fn remap(
        &self,
        navigation: NavigationPreset,
        tool_live: bool,
        button: PointerButton,
        mods: Modifiers,
    ) -> Remap {
        // Navigation chords win (mouse_map.rs); Cmd presses on a Mac open
        // the modelling menu, and are never someone's action here.
        if self.is_default() || mods.mac_cmd || navigation.navigation(button, mods).is_some() {
            return Remap::Keep;
        }
        let Some(b) = Button::of(button) else {
            return Remap::Keep;
        };
        let remap = if tool_live {
            self.remap_tool(b, mods)
        } else {
            self.remap_selection(b, mods)
        };
        // A press that comes out as it went in isn't followed.
        match remap {
            Remap::To(to, m) if to == button && same_keys(m, mods) => Remap::Keep,
            remap => remap,
        }
    }

    /// Selection chords match exactly.
    fn remap_selection(&self, b: Button, mods: Modifiers) -> Remap {
        let pressed = MouseChord {
            button: b,
            shift: mods.shift,
            ctrl: mods.ctrl,
            alt: mods.alt,
        };
        let actions = self.in_table(Table::Selection);
        if let Some(&(_, a, _)) = actions.iter().find(|(_, _, c)| *c == Some(pressed)) {
            return Remap::To(a.default.button.pointer(), factory_mods(a.default, NONE));
        }
        if actions
            .iter()
            .any(|(_, a, c)| a.default == pressed && *c != Some(pressed))
        {
            return Remap::Drop;
        }
        Remap::Keep
    }

    /// A tool action matches its button with at least its modifiers; the
    /// one needing the most modifiers wins, and the rest pass through.
    fn remap_tool(&self, b: Button, mods: Modifiers) -> Remap {
        let actions = self.in_table(Table::Tool);
        let best = actions
            .iter()
            .filter_map(|(_, a, c)| c.map(|c| (a, c)))
            .filter(|(_, c)| {
                c.button == b
                    && (!c.shift || mods.shift)
                    && (!c.ctrl || mods.ctrl)
                    && (!c.alt || mods.alt)
            })
            .max_by_key(|(_, c)| u8::from(c.shift) + u8::from(c.ctrl) + u8::from(c.alt));
        if let Some((a, c)) = best {
            let rest = Modifiers {
                alt: mods.alt && !c.alt,
                shift: mods.shift && !c.shift,
                ctrl: mods.ctrl && !c.ctrl,
                ..NONE
            };
            return Remap::To(a.default.button.pointer(), factory_mods(a.default, rest));
        }
        if actions
            .iter()
            .any(|(_, a, c)| a.default.button == b && *c != Some(a.default))
        {
            return Remap::Drop;
        }
        Remap::Keep
    }

    fn in_table(&self, table: Table) -> Vec<(usize, &'static Action, Option<MouseChord>)> {
        ACTIONS
            .iter()
            .enumerate()
            .filter(|(_, a)| a.table == table)
            .map(|(i, a)| (i, a, self.chord(i)))
            .collect()
    }

    /// Problems worth a warning, in words: two actions of one table on
    /// one chord (the first listed wins), and chords navigation takes.
    pub fn clashes(&self, navigation: NavigationPreset) -> Vec<String> {
        let mut out = vec![];
        for (i, a) in ACTIONS.iter().enumerate() {
            let Some(c) = self.chord(i) else { continue };
            for (j, b) in ACTIONS.iter().enumerate().skip(i + 1) {
                if a.table == b.table && self.chord(j) == Some(c) {
                    out.push(format!(
                        "{} and {} share {}: {} wins",
                        a.name,
                        b.name,
                        words(c),
                        a.name
                    ));
                }
            }
            if navigation
                .navigation(c.button.pointer(), factory_mods(c, NONE))
                .is_some()
            {
                out.push(format!(
                    "{} navigates the view, so {} never starts",
                    words(c),
                    a.name
                ));
            }
        }
        out
    }
}

const NONE: Modifiers = Modifiers::NONE;

/// Whether two modifier sets hold the same Alt, Shift and Ctrl.
fn same_keys(a: Modifiers, b: Modifiers) -> bool {
    a.alt == b.alt && a.shift == b.shift && a.ctrl == b.ctrl
}

/// The modifiers the app's press handling expects for `chord`, plus
/// `extra`. Ctrl is the real Control key (a Mac's Cmd opens the
/// modelling menu instead); elsewhere egui also reports it as Command.
fn factory_mods(chord: MouseChord, extra: Modifiers) -> Modifiers {
    let ctrl = chord.ctrl || extra.ctrl;
    Modifiers {
        alt: chord.alt || extra.alt,
        shift: chord.shift || extra.shift,
        ctrl,
        mac_cmd: false,
        command: ctrl && !cfg!(target_os = "macos"),
    }
}

/// A chord in words ("Shift + Right").
pub fn words(c: MouseChord) -> String {
    let mut parts = vec![];
    for (on, name) in [(c.alt, "Alt"), (c.shift, "Shift"), (c.ctrl, "Ctrl")] {
        if on {
            parts.push(name);
        }
    }
    parts.push(c.button.label());
    parts.join(" + ")
}

/// A press translated (or dropped) by the map, until its release has been
/// seen by every view drawn in the frame it arrives.
struct Held {
    physical: PointerButton,
    remap: Remap,
    pressed_pass: u64,
    released_pass: Option<u64>,
}

thread_local! {
    // Per thread like the rest of the frame's input state (custom_modifiers.rs):
    // the app runs on one thread, and each test on its own.
    static HELD: RefCell<Vec<Held>> = const { RefCell::new(Vec::new()) };
}

impl MouseActions {
    /// Translate a view's events for this frame (`pass`): presses inside
    /// the view (`inside`) by the map, releases after their presses.
    /// Every view drawn in one frame sees the same result.
    pub fn apply(
        &self,
        navigation: NavigationPreset,
        tool_live: bool,
        pass: u64,
        inside: impl Fn(egui::Pos2) -> bool,
        events: &mut Vec<Event>,
    ) {
        HELD.with_borrow_mut(|held| {
            held.retain(|h| h.released_pass.is_none_or(|p| p >= pass));
            if self.is_default() && held.is_empty() {
                return;
            }
            events.retain_mut(|event| {
                let Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers,
                } = event
                else {
                    return true;
                };
                let remap = if *pressed {
                    if !inside(*pos) {
                        return true;
                    }
                    let remap = self.remap(navigation, tool_live, *button, *modifiers);
                    press(held, remap, *button, pass)
                } else {
                    release(held, *button, pass)
                };
                match remap {
                    Remap::Keep => true,
                    Remap::To(b, m) => {
                        *button = b;
                        *modifiers = m;
                        true
                    }
                    Remap::Drop => false,
                }
            });
        });
    }
}

/// Note a press and return what it becomes. A kept press isn't followed:
/// its release is already right.
fn press(held: &mut Vec<Held>, remap: Remap, physical: PointerButton, pass: u64) -> Remap {
    // A second view drawing the same frame reuses the first's answer.
    if let Some(h) = held
        .iter()
        .find(|h| h.physical == physical && h.pressed_pass == pass)
    {
        return h.remap;
    }
    held.retain(|h| h.physical != physical);
    if remap != Remap::Keep {
        held.push(Held {
            physical,
            remap,
            pressed_pass: pass,
            released_pass: None,
        });
    }
    remap
}

/// What a release becomes: its press's button (with its press's
/// modifiers), dropped with it, or as it is when its press was kept.
fn release(held: &mut [Held], physical: PointerButton, pass: u64) -> Remap {
    let Some(h) = held
        .iter_mut()
        .find(|h| h.physical == physical && h.released_pass.is_none_or(|p| p == pass))
    else {
        return Remap::Keep;
    };
    h.released_pass = Some(pass);
    h.remap
}

/// Preferences > Input > Mouse Actions: per action, its button (or None)
/// and modifiers, then any clashes. Returns whether anything changed.
pub fn edit_rows(ui: &mut egui::Ui, map: &mut MouseActions, navigation: NavigationPreset) -> bool {
    let before = *map;
    egui::Grid::new("mouse-actions")
        .num_columns(5)
        .spacing(egui::vec2(8., 4.))
        .show(ui, |ui| {
            for (i, action) in ACTIONS.iter().enumerate() {
                ui.label(action.name).on_hover_text(match action.table {
                    Table::Selection => "When no tool is active",
                    Table::Tool => "While a tool is active; other modifiers still reach the tool",
                });
                let mut slot = map.chord(i);
                chord_row(ui, i, &mut slot);
                map.set(i, slot);
                ui.end_row();
            }
        });
    // One line, always there, so the rows above never move or renumber
    // when a clash comes and goes.
    let clashes = map.clashes(navigation);
    if clashes.is_empty() {
        ui.weak("Each gesture starts one action");
    } else {
        ui.colored_label(crate::theme::orange(), clashes.join("\n"));
    }
    // UIC-117: greyed with a reason, never hidden.
    let why = crate::unavailable::unless(!map.is_default(), "Every action has its factory chord");
    if ui
        .gated(why, egui::Button::new("Reset Mouse Actions"))
        .clicked()
    {
        *map = MouseActions::default();
    }
    *map != before
}

/// One action's button picker and modifier boxes.
fn chord_row(ui: &mut egui::Ui, i: usize, slot: &mut Option<MouseChord>) {
    let mut button = slot.map(|c| c.button);
    crate::controls::dropdown::ComboBox::from_id_salt(("mouse-action-button", i))
        .selected_text(button.map_or("None", Button::label))
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut button, None, "None");
            for b in Button::ALL {
                ui.selectable_value(&mut button, Some(b), b.label());
            }
        });
    let mut chord = slot.unwrap_or(ACTIONS[i].default);
    let why = crate::unavailable::unless(button.is_some(), "Pick a button first");
    ui.gated(why, egui::Checkbox::new(&mut chord.alt, "Alt"));
    ui.gated(why, egui::Checkbox::new(&mut chord.shift, "Shift"));
    // Ctrl is the Control key; on a Mac Cmd + click opens the modelling
    // menu (the guide says so; a tooltip here would cover the rows below).
    ui.gated(why, egui::Checkbox::new(&mut chord.ctrl, "Ctrl"));
    *slot = button.map(|b| MouseChord { button: b, ..chord });
}
