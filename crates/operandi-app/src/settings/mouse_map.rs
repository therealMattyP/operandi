//! A mouse map of your own for the views (input-map spec 2026-12-04, G8;
//! IM-11, IM-14): Preferences > Input > Mouse Navigation > Custom lets each
//! navigation action (orbit, pan, zoom, roll, look around, pan up/down,
//! box zoom) start from any mouse button with any modifiers, instead of
//! one of the fixed presets. Picking Custom starts from the preset in use.
//!
//! The map rides in `NavigationPreset::Custom`, so every place that asks
//! the preset which navigation a press starts (views, Schematic, the
//! navigation pointer) follows it unchanged.
//!
//! A plain left click (no modifiers) is never a navigation: it selects
//! and drives tools. The editor refuses it.
use crate::input::NavigationKind;
use crate::unavailable::Gate;
use eframe::egui::{self, Modifiers, PointerButton};
use serde::{Deserialize, Serialize};

/// The navigation actions a mouse map binds, in the order the
/// Preferences rows show them.
pub const ACTIONS: [(NavigationKind, &str); 7] = [
    (NavigationKind::Orbit, "Orbit"),
    (NavigationKind::Pan, "Pan"),
    (NavigationKind::Zoom, "Zoom"),
    (NavigationKind::Roll, "Roll"),
    (NavigationKind::Look, "Look Around"),
    (NavigationKind::PanVertical, "Pan Up/Down"),
    (NavigationKind::BoxZoom, "Box Zoom"),
];

/// A mouse button a navigation can start from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Button {
    Left,
    Middle,
    Right,
}

impl Button {
    pub(crate) const ALL: [Self; 3] = [Self::Left, Self::Middle, Self::Right];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Left => "Left",
            Self::Middle => "Middle",
            Self::Right => "Right",
        }
    }

    pub(crate) fn of(button: PointerButton) -> Option<Self> {
        match button {
            PointerButton::Primary => Some(Self::Left),
            PointerButton::Middle => Some(Self::Middle),
            PointerButton::Secondary => Some(Self::Right),
            _ => None,
        }
    }

    pub(crate) fn pointer(self) -> PointerButton {
        match self {
            Self::Left => PointerButton::Primary,
            Self::Middle => PointerButton::Middle,
            Self::Right => PointerButton::Secondary,
        }
    }
}

/// A button and the modifiers held with it. Ctrl means Control or
/// Command (NAV-06).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MouseChord {
    pub button: Button,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub alt: bool,
}

impl MouseChord {
    /// Whether a press of `button` with `mods` is this chord (exactly
    /// these modifiers).
    pub fn matches(self, button: PointerButton, mods: Modifiers) -> bool {
        Button::of(button) == Some(self.button)
            && mods.shift == self.shift
            && mods.alt == self.alt
            && (mods.ctrl || mods.mac_cmd) == self.ctrl
    }

    /// A plain left click, which belongs to selection and tools.
    pub fn is_plain_left(self) -> bool {
        self.button == Button::Left && !self.shift && !self.ctrl && !self.alt
    }

    /// The chord in words ("Alt + Shift + Left drag").
    pub fn words(self) -> String {
        let mut parts = vec![];
        for (on, name) in [
            (self.alt, "Alt"),
            (self.shift, "Shift"),
            (self.ctrl, "Ctrl"),
        ] {
            if on {
                parts.push(name);
            }
        }
        parts.push(self.button.label());
        format!("{} drag", parts.join(" + "))
    }

    fn modifiers(self) -> Modifiers {
        Modifiers {
            alt: self.alt,
            shift: self.shift,
            ctrl: self.ctrl,
            ..Modifiers::NONE
        }
    }
}

/// Which chord starts each navigation action, in [`ACTIONS`] order (None:
/// that action has no mouse chord).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MouseMap(pub [Option<MouseChord>; 7]);

impl MouseMap {
    /// The navigation a press starts, if any: the first action whose chord
    /// it is.
    pub fn navigation(&self, button: PointerButton, mods: Modifiers) -> Option<NavigationKind> {
        ACTIONS
            .iter()
            .zip(self.0)
            .find(|(_, chord)| chord.is_some_and(|c| !c.is_plain_left() && c.matches(button, mods)))
            .map(|((kind, _), _)| *kind)
    }

    /// The map a preset makes: for each action, the first chord (by
    /// button, then modifiers) that starts it.
    pub fn from_preset(
        navigation: impl Fn(PointerButton, Modifiers) -> Option<NavigationKind>,
    ) -> Self {
        let mut map = [None; 7];
        for button in Button::ALL {
            for bits in 0..8u8 {
                let chord = MouseChord {
                    button,
                    shift: bits & 1 != 0,
                    ctrl: bits & 2 != 0,
                    alt: bits & 4 != 0,
                };
                let Some(kind) = navigation(button.pointer(), chord.modifiers()) else {
                    continue;
                };
                if let Some(i) = ACTIONS.iter().position(|(k, _)| *k == kind)
                    && map[i].is_none()
                {
                    map[i] = Some(chord);
                }
            }
        }
        Self(map)
    }

    /// The actions in words, with their chords (Preferences, help).
    pub fn chords(&self) -> Vec<(&'static str, String)> {
        ACTIONS
            .iter()
            .zip(self.0)
            .filter_map(|((_, name), chord)| chord.map(|c| (*name, c.words())))
            .collect()
    }

    /// Pairs of actions that share a chord (the first one wins).
    pub fn clashes(&self) -> Vec<(&'static str, &'static str)> {
        let named: Vec<(&'static str, Option<MouseChord>)> =
            ACTIONS.iter().map(|(_, n)| *n).zip(self.0).collect();
        let mut out = vec![];
        for (i, (a, chord)) in named.iter().enumerate() {
            for (b, other) in &named[i + 1..] {
                if chord.is_some() && chord == other {
                    out.push((*a, *b));
                }
            }
        }
        out
    }
}

/// The Custom map's editing rows: per action, its button (or none) and
/// modifiers. Returns whether anything changed.
pub fn edit_rows(ui: &mut egui::Ui, map: &mut MouseMap) -> bool {
    let before = *map;
    egui::Grid::new("custom-mouse-map")
        .num_columns(5)
        .spacing(egui::vec2(8., 4.))
        .show(ui, |ui| {
            for ((_, name), slot) in ACTIONS.iter().zip(map.0.iter_mut()) {
                ui.label(*name);
                chord_row(ui, name, slot);
                ui.end_row();
            }
        });
    for (a, b) in map.clashes() {
        ui.colored_label(
            crate::theme::orange(),
            format!("{a} and {b} share a chord: {a} wins"),
        );
    }
    *map != before
}

/// One action's button picker and modifier boxes.
fn chord_row(ui: &mut egui::Ui, name: &str, slot: &mut Option<MouseChord>) {
    let mut button = slot.map(|c| c.button);
    crate::controls::dropdown::ComboBox::from_id_salt(("custom-mouse-button", name))
        .selected_text(button.map_or("None", Button::label))
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut button, None, "None");
            for b in Button::ALL {
                ui.selectable_value(&mut button, Some(b), b.label());
            }
        });
    let mut chord = slot.unwrap_or(MouseChord {
        button: Button::Left,
        shift: false,
        ctrl: false,
        alt: true,
    });
    // UIC-117: greyed with a reason, never hidden.
    let why = crate::unavailable::unless(button.is_some(), "Pick a button first");
    ui.gated(why, egui::Checkbox::new(&mut chord.alt, "Alt"));
    ui.gated(why, egui::Checkbox::new(&mut chord.shift, "Shift"));
    ui.gated(why, egui::Checkbox::new(&mut chord.ctrl, "Ctrl"))
        .on_hover_text("Control or Command");
    *slot = button.map(|b| MouseChord { button: b, ..chord });
    // A plain left click stays selection's (see the module comment).
    if slot.is_some_and(MouseChord::is_plain_left) {
        *slot = Some(MouseChord { alt: true, ..chord });
    }
}
