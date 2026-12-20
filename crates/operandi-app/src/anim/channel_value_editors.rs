//! The Channels panel's Value cells (CHL-50..57, 97..99): each channel
//! type shows and edits its value its own way.
//!
//! - Numbers (units, min/max clamp): flat text that opens a field on a
//!   selected row (v1.1 CHL-220, channels_list_values.rs).
//! - Booleans read "True" / "False"; one click flips (CHL-52).
//! - Choices (item enums, user Choice channels): the label and a drop
//!   arrow; a click opens the list under the cell (CHL-53).
//! - Strings: flat text, opened like numbers; empty reads "(empty)"
//!   (CHL-55, 222, UIC-51).
//! - Item links: the item's name or "(none)", a drop list with a filter
//!   (CHL-56, UIC-42).
//! - Dividers: a greyed "Divider", no value (CHL-99).
//!
//! A merged row sets every listed item (CHL-32) as one undo step
//! ([`Operandi::channels_list_run`]). A locked channel (CHL-224) or a
//! driven one (CHL-225, its value dark blue) refuses edits.
use crate::anim::channel_row::{DRIVEN, set_line};
use crate::unavailable::Gate;
use crate::value_display::MIXED;
use crate::*;
use operandi_core::animation::{self, ChannelKey};
use operandi_core::channels::{self, ChannelType, Target};
use operandi_core::rig::UserType;

/// Values closer than this read as equal for "(mixed)" (CHL-31).
const SAME_VALUE: f64 = 1e-9;
/// A drop list longer than this gets a filter field (UIC-42).
const FILTER_FROM: usize = 8;
/// The drop list scrolls past this height.
const LIST_HEIGHT: f32 = 320.;
/// Half the width of the drop arrow, and its height.
const ARROW_HALF: f32 = 4.;
const ARROW_HEIGHT: f32 = 3.5;
/// Space kept right of the text for the drop arrow.
const ARROW_ROOM: f32 = 14.;
/// Why a locked channel's value is greyed (CHL-97).
const LOCKED: &str = "Locked";
/// An empty string's placeholder (CHL-222).
const EMPTY: &str = "(empty)";
/// The label for "no item" in a link's drop list (CHL-56).
const NONE: &str = "(none)";

/// How a channel's value is shown and edited here.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ValueKind {
    Number,
    Bool,
    /// The choice labels, in order (the value is the index).
    Choice(Vec<String>),
    Text,
    ItemRef,
    Divider,
}

/// Where a Channels list value drag is this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DragPhase {
    Start,
    Move,
    Stop,
    Cancel,
}

impl DragPhase {
    pub(crate) fn of(started: bool, stopped: bool, cancel: bool) -> Self {
        if cancel {
            Self::Cancel
        } else if stopped {
            Self::Stop
        } else if started {
            Self::Start
        } else {
            Self::Move
        }
    }
}

/// A Channels list value drag in progress: what it started from.
pub(crate) struct ValueDrag {
    slot: Id,
    starts: Vec<f64>,
    /// Points dragged so far, modifiers applied per frame.
    total: f64,
    scene: operandi_core::Scene,
}

/// One edit of a channel's value.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Edit {
    /// Stored units (radians, 0-1 fractions, 1/0 for a boolean).
    Number(f64),
    /// A choice's index.
    Index(usize),
    Text(String),
    Item(Option<u64>),
}

/// The kind of `key`'s value.
pub(crate) fn value_kind(scene: &operandi_core::Scene, key: &ChannelKey) -> ValueKind {
    if let Some(u) = scene.animation.rig.user_channel(key.item, &key.channel) {
        return match u.ty {
            UserType::Divider => ValueKind::Divider,
            UserType::String => ValueKind::Text,
            UserType::Boolean => ValueKind::Bool,
            UserType::Choice => ValueKind::Choice(u.choices.clone()),
            _ => ValueKind::Number,
        };
    }
    if key.transform_part().is_some() || key.layer_id().is_some() {
        return if crate::anim::channel_row::kind(scene, key).boolean {
            ValueKind::Bool
        } else {
            ValueKind::Number
        };
    }
    let base = key.channel.split('.').next().unwrap_or("");
    match channels::find(scene, Target::Item(key.item), base).map(|c| c.ty) {
        Some(ChannelType::Bool) => ValueKind::Bool,
        Some(ChannelType::Text) => ValueKind::Text,
        Some(ChannelType::ItemRef) => ValueKind::ItemRef,
        Some(ChannelType::Enum(names)) => {
            ValueKind::Choice(names.iter().map(|n| (*n).to_string()).collect())
        }
        _ => ValueKind::Number,
    }
}

/// Whether `key` is locked (CHL-84, 97): the scene's saved lock set, set
/// by `operandi.channel.lock`.
pub(crate) fn channel_locked(scene: &operandi_core::Scene, key: &ChannelKey) -> bool {
    scene.is_channel_locked(key)
}

/// Why `key` can't be edited here (CHL-97, 98), if it can't.
pub(crate) fn refusal(scene: &operandi_core::Scene, key: &ChannelKey) -> Option<&'static str> {
    if channel_locked(scene, key) {
        Some(LOCKED)
    } else if operandi_core::rig::driven_by(scene, key.item, &key.channel).is_some() {
        Some(DRIVEN)
    } else {
        None
    }
}

/// Whether this row's name draws greyed: every channel of it is locked
/// (CHL-224: the value keeps its colour), or it is a divider (CHL-99).
pub(crate) fn greyed(scene: &operandi_core::Scene, keys: &[ChannelKey]) -> bool {
    value_kind(scene, &keys[0]) == ValueKind::Divider
        || keys.iter().all(|k| channel_locked(scene, k))
}

/// The item's name, or "(none)" (CHL-56).
fn item_label(scene: &operandi_core::Scene, id: Option<u64>) -> String {
    id.map_or_else(
        || NONE.to_string(),
        |id| {
            scene
                .item(id)
                .map_or_else(|| "(missing)".to_string(), |i| i.name.clone())
        },
    )
}

/// The text a non-number value shows now (CHL-50).
pub(crate) fn shown_text(scene: &operandi_core::Scene, key: &ChannelKey) -> Option<String> {
    let kind = value_kind(scene, key);
    let user = scene.animation.rig.user_channel(key.item, &key.channel);
    match kind {
        ValueKind::Divider => Some("Divider".into()),
        ValueKind::Number => animation::read(scene, key).map(|v| format!("{v}")),
        ValueKind::Bool => {
            animation::read(scene, key).map(|v| if v >= 0.5 { "True" } else { "False" }.to_string())
        }
        ValueKind::Choice(names) => {
            let i = animation::read(scene, key)?.round().max(0.) as usize;
            Some(names.get(i).cloned().unwrap_or_default())
        }
        ValueKind::Text => match user {
            Some(u) => Some(u.text.clone()),
            None => channels::get(scene, Target::Item(key.item), &key.channel).ok(),
        },
        ValueKind::ItemRef => {
            let text = channels::get(scene, Target::Item(key.item), &key.channel).ok()?;
            Some(item_label(scene, text.trim().parse().ok()))
        }
    }
}

/// A command-line argument holding free text: quoted (the line splitter
/// has no escape, so a quote inside becomes an apostrophe).
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "'"))
}

/// The command line that makes `edit` of `key`, one undo step. `None` when
/// the edit doesn't fit the channel.
pub(crate) fn edit_line(
    scene: &operandi_core::Scene,
    key: &ChannelKey,
    edit: &Edit,
) -> Option<String> {
    let (item, c) = (key.item, &key.channel);
    let user = scene.animation.rig.user_channel(item, c).is_some();
    Some(match edit {
        Edit::Number(v) => set_line(scene, key, *v),
        Edit::Index(i) if user => {
            format!("operandi.rig.userChannelSet item:{item} name:{c} value:{i}")
        }
        Edit::Index(i) => {
            let ValueKind::Choice(names) = value_kind(scene, key) else {
                return None;
            };
            format!(
                "item.channel item:{item} name:{c} value:{}",
                quoted(names.get(*i)?)
            )
        }
        Edit::Text(t) if user => {
            format!(
                "operandi.rig.userChannelSet item:{item} name:{c} text:{}",
                quoted(t)
            )
        }
        Edit::Text(t) => format!("item.channel item:{item} name:{c} value:{}", quoted(t)),
        Edit::Item(id) => format!(
            "item.channel item:{item} name:{c} value:{}",
            id.map_or_else(|| "none".to_string(), |i| i.to_string())
        ),
    })
}

/// The lines that set every editable key in `keys` to `edit` (CHL-32);
/// locked and driven ones are skipped (CHL-97, 98).
pub(crate) fn edit_lines(
    scene: &operandi_core::Scene,
    keys: &[ChannelKey],
    edit: &Edit,
) -> Vec<String> {
    keys.iter()
        .filter(|k| refusal(scene, k).is_none())
        .filter_map(|k| edit_line(scene, k, edit))
        .collect()
}

/// Selects a row's channels (a click on an unselected row's value).
fn select_line(keys: &[ChannelKey]) -> String {
    let all: Vec<String> = keys.iter().map(ChannelKey::text).collect();
    format!("operandi.channel.select channels:{}", all.join(","))
}

/// Whether the keys of a merged row read differently (CHL-31).
fn is_mixed(scene: &operandi_core::Scene, keys: &[ChannelKey], kind: &ValueKind) -> bool {
    if *kind == ValueKind::Number {
        let values: Vec<Option<f64>> = keys.iter().map(|k| animation::read(scene, k)).collect();
        return values.windows(2).any(|w| match (w[0], w[1]) {
            (Some(a), Some(b)) => (a - b).abs() > SAME_VALUE,
            (a, b) => a.is_some() != b.is_some(),
        });
    }
    let texts: Vec<Option<String>> = keys.iter().map(|k| shown_text(scene, k)).collect();
    texts.windows(2).any(|w| w[0] != w[1])
}

fn paint_arrow(ui: &Ui, c: Pos2, colour: Color32) {
    ui.painter().add(Shape::convex_polygon(
        vec![
            pos2(c.x - ARROW_HALF, c.y - ARROW_HEIGHT / 2.),
            pos2(c.x + ARROW_HALF, c.y - ARROW_HEIGHT / 2.),
            pos2(c.x, c.y + ARROW_HEIGHT / 2.),
        ],
        colour,
        Stroke::NONE,
    ));
}

/// A value cell with a drop arrow; a click opens `options` under it.
/// Answers the index picked this frame (CHL-53, 56, UIC-42).
fn dropdown_cell(
    ui: &mut Ui,
    id: Id,
    shown: &str,
    options: &[String],
    current: Option<usize>,
) -> Option<usize> {
    let rect = ui.max_rect();
    let response = ui.interact(rect, id, Sense::click());
    let colour = if ui.is_enabled() {
        ui.visuals().text_color()
    } else {
        theme::weak_text()
    };
    let text_rect = rect.with_max_x(rect.right() - ARROW_ROOM);
    ui.painter().with_clip_rect(text_rect).text(
        pos2(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        shown,
        crate::typography::standard_font(),
        colour,
    );
    paint_arrow(
        ui,
        pos2(rect.right() - ARROW_ROOM / 2., rect.center().y),
        colour,
    );
    if !ui.is_enabled() {
        return None;
    }
    let filter_id = id.with("filter");
    egui::Popup::menu(&response)
        .width(rect.width().max(120.))
        .show(|ui| {
            let mut filter: String = ui.data_mut(|d| d.get_temp(filter_id).unwrap_or_default());
            if options.len() > FILTER_FROM {
                let edit = ui.add(
                    crate::controls::field_edit::singleline(&mut filter)
                        .hint_text("Filter")
                        .desired_width(f32::INFINITY),
                );
                crate::numeric_tab::register(ui, &edit, Some(&filter));
                if !edit.has_focus() && filter.is_empty() {
                    edit.request_focus();
                }
            }
            let needle = filter.to_lowercase();
            let mut picked = None;
            egui::ScrollArea::vertical()
                .max_height(LIST_HEIGHT)
                .show(ui, |ui| {
                    for (i, option) in options.iter().enumerate() {
                        if !needle.is_empty() && !option.to_lowercase().contains(&needle) {
                            continue;
                        }
                        if ui.selectable_label(Some(i) == current, option).clicked() {
                            picked = Some(i);
                        }
                    }
                });
            if picked.is_some() {
                filter.clear();
                ui.close();
            }
            ui.data_mut(|d| d.insert_temp(filter_id, filter));
            picked
        })
        .and_then(|r| r.inner)
}

impl Operandi {
    /// The Value cell of a Channels panel row (`keys`: one key, or one per
    /// item of a merged row; `selected`: the row is selected). Flat text
    /// (CHL-220): numbers and strings open a field on a click on a
    /// selected row; booleans flip on a click; choices and item links drop
    /// a list. The command lines for any edit made this frame come back;
    /// run them with [`Self::channels_list_run`].
    pub(crate) fn channel_value_cell(
        &mut self,
        ui: &mut Ui,
        keys: &[ChannelKey],
        selected: bool,
    ) -> Vec<String> {
        use crate::anim::channels_list_values::{DRIVEN_BLUE, Flat, number_text, parse_number};
        let scene = &self.editor.scene;
        let kind = value_kind(scene, &keys[0]);
        if kind == ValueKind::Divider {
            ui.gated(Some("A divider holds no value"), Label::new("Divider"));
            return Vec::new();
        }
        let mixed = is_mixed(scene, keys, &kind);
        let blocked = keys.iter().all(|k| refusal(scene, k).is_some());
        // CHL-224: a locked value keeps its colour but can't be opened.
        let why = if blocked {
            refusal(scene, &keys[0]).or(Some(LOCKED))
        } else {
            None
        };
        let driven = keys
            .iter()
            .all(|k| operandi_core::rig::driven_by(scene, k.item, &k.channel).is_some());
        let colour = if driven {
            DRIVEN_BLUE
        } else if selected {
            theme::orange()
        } else {
            ui.visuals().text_color()
        };
        let shown = if mixed {
            MIXED.to_string()
        } else if kind == ValueKind::Number {
            number_text(scene, &keys[0]).unwrap_or_default()
        } else if let Some(t) = shown_text(scene, &keys[0]) {
            t
        } else {
            ui.weak("—");
            return Vec::new();
        };
        let id = Id::new(("channels-value", &keys[0]));
        let edit = match kind {
            ValueKind::Number | ValueKind::Text => {
                let shown = if kind == ValueKind::Text && shown.is_empty() {
                    EMPTY.to_string()
                } else {
                    shown
                };
                let start = if shown == EMPTY || mixed { "" } else { &shown };
                let draggable = kind == ValueKind::Number;
                match self.flat_value(ui, id, start, colour, why, (selected, draggable)) {
                    Flat::Select => return vec![select_line(keys)],
                    Flat::Drag {
                        dx,
                        started,
                        stopped,
                        cancel,
                    } => {
                        let phase = DragPhase::of(started, stopped, cancel);
                        return self.channel_value_drag(id, keys, selected, (dx, phase));
                    }
                    Flat::Commit(text) if kind == ValueKind::Text => Some(Edit::Text(text)),
                    Flat::Commit(text) => {
                        parse_number(&self.editor.scene, &keys[0], &text).map(Edit::Number)
                    }
                    Flat::None => {
                        if shown == EMPTY {
                            // CHL-222: an empty string reads "(empty)", greyed.
                            let r = ui.max_rect();
                            ui.painter().with_clip_rect(r).text(
                                r.left_center(),
                                Align2::LEFT_CENTER,
                                EMPTY,
                                crate::typography::standard_font(),
                                theme::weak_text(),
                            );
                        }
                        None
                    }
                }
            }
            ValueKind::Bool => {
                let on = shown == "True";
                let r =
                    ui.add(Label::new(RichText::new(&shown).color(colour)).sense(Sense::click()));
                (r.clicked() && why.is_none()).then_some(Edit::Number(if on && !mixed {
                    0.
                } else {
                    1.
                }))
            }
            ValueKind::Choice(names) => {
                let current = animation::read(&self.editor.scene, &keys[0])
                    .map(|v| v.round().max(0.) as usize);
                let r = ui.gated_ui(why, |ui| {
                    dropdown_cell(ui, id, &shown, &names, current.filter(|_| !mixed))
                });
                r.inner.map(Edit::Index)
            }
            ValueKind::ItemRef => {
                let scene = &self.editor.scene;
                let others: Vec<(u64, String)> = scene
                    .items
                    .iter()
                    .filter(|i| i.id != keys[0].item)
                    .map(|i| (i.id, i.name.clone()))
                    .collect();
                let mut options = vec![NONE.to_string()];
                options.extend(others.iter().map(|(_, n)| n.clone()));
                let current = channels::get(scene, Target::Item(keys[0].item), &keys[0].channel)
                    .ok()
                    .and_then(|t| t.trim().parse::<u64>().ok())
                    .and_then(|id| others.iter().position(|(i, _)| *i == id))
                    .map_or(0, |p| p + 1);
                let r = ui.gated_ui(why, |ui| {
                    dropdown_cell(ui, id, &shown, &options, (!mixed).then_some(current))
                });
                r.inner
                    .map(|p| Edit::Item(p.checked_sub(1).map(|i| others[i].0)))
            }
            ValueKind::Divider => None,
        };
        edit.map(|e| edit_lines(&self.editor.scene, keys, &e))
            .unwrap_or_default()
    }

    /// A press and drag on a number value (Flat::Drag): every key moves
    /// from its own starting value. While it runs, each frame previews
    /// the values on the starting scene with checked writes and no
    /// history, so a drag never touches earlier steps or Redo. Release puts
    /// the start back and runs one `operandi.channel.setValues` line: one
    /// undo step, keys at the key time. Esc, or a release back at the
    /// start, records nothing (no key, no step; Astra review).
    /// A drag on an unselected row selects it too (returned as a line).
    pub(crate) fn channel_value_drag(
        &mut self,
        id: Id,
        keys: &[ChannelKey],
        selected: bool,
        (dx, phase): (f64, DragPhase),
    ) -> Vec<String> {
        let slot = id.with("drag");
        let mut lines = Vec::new();
        if phase == DragPhase::Start {
            let scene = &self.editor.scene;
            let starts = keys
                .iter()
                .map(|k| animation::read(scene, k).unwrap_or_default())
                .collect();
            self.channels_list.value_drag = Some(ValueDrag {
                slot,
                starts,
                total: 0.,
                scene: self.editor.scene.clone(),
            });
            if !selected {
                lines.push(select_line(keys));
            }
        }
        let Some(drag) = self
            .channels_list
            .value_drag
            .as_mut()
            .filter(|d| d.slot == slot)
        else {
            return lines;
        };
        drag.total += dx;
        let (total, starts) = (drag.total, drag.starts.clone());
        let (step, whole) =
            crate::anim::channels_list_values::drag_step(&self.editor.scene, &keys[0]);
        let values: Vec<f64> = starts
            .iter()
            .map(|start| {
                let v = start + total * step;
                if whole { v.round() } else { v }
            })
            .collect();
        use operandi_core::channel_set_values::{line, write_checked};
        let pairs: Vec<(ChannelKey, f64)> = keys.iter().cloned().zip(values).collect();
        match phase {
            DragPhase::Cancel | DragPhase::Stop => {
                let drag = self.channels_list.value_drag.take().expect("checked above");
                self.editor.scene = drag.scene;
                let moved = pairs.iter().zip(&starts).any(|((_, v), s)| v != s);
                if phase == DragPhase::Stop && moved {
                    // One setValues line: one undo step, keys at the key time.
                    let time = self.editor.key_time();
                    self.execute(&line(&pairs, time));
                }
            }
            DragPhase::Start | DragPhase::Move if dx != 0. => {
                // The preview: checked writes on the starting scene, no history.
                let drag = self
                    .channels_list
                    .value_drag
                    .as_ref()
                    .expect("checked above");
                self.editor.scene = drag.scene.clone();
                for (key, v) in &pairs {
                    let _ = write_checked(&mut self.editor.scene, key, *v);
                }
            }
            _ => {}
        }
        lines
    }

    /// Runs the panel's command lines. The lines one frame makes (a merged
    /// row sets every item) fold into one undo step (CHL-32, 78).
    pub(crate) fn channels_list_run(&mut self, lines: Vec<String>) {
        let mark = self.editor.history_mark();
        for l in &lines {
            self.execute(l);
        }
        if self.editor.steps_since(mark) > 1 {
            operandi_core::command_exec::fold_steps(&mut self.editor, mark, "Set channel values");
        }
    }
}
