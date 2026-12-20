//! The Channel Haul tool's app side (FreeHaul stage 1; CHL-183, CHL-185,
//! CHL-213): its start command, its Tool Properties body, and the rows it
//! lists.
//!
//! The tool is a task slot in core (`ToolSession::channel_haul`,
//! `Command::ArmChannelHaul`); C over a 3D view and the Haul column's
//! assignment drag turn it on, its own key or Q / Esc turn it off (UIC-66).
//! Tool Properties lists the channels a drag would change now, which core
//! works out (`haul_assign::haul_targets`): the explicit assignments of the
//! selected items plus the selected channels (the implicit left / sideways
//! for those without one). Each row's value drags and types like the
//! Channels panel's; assignments are made with the haul cells (the
//! Channels panel's Haul column, the Properties rows).
use crate::anim::channels_list_haul::button_index;
use crate::anim::channels_list_icons::paint_haul;
use crate::anim::channels_list_ui::display_name;
use crate::commands::command_handlers::{Commands, on};
use crate::*;
use operandi_core::animation::ChannelKey;
use operandi_core::command_runtime::CommandState;
use operandi_core::haul::{Axis, Button, Slot};

/// The tool's command name: the key's, the menu's and the registry's.
pub(crate) const ACTION: &str = "Channel Haul";

/// The key that turns Channel Haul on over a 3D view (CHL-213).
pub(crate) const KEY: &str = "C";

/// Width of a row's haul mark (the mouse and the direction arrow), points.
const MARK_WIDTH: f32 = 36.;
/// Width of a row's value field while it is open for typing, points
/// (room for "-1234.567 mm").
const VALUE_WIDTH: f32 = 80.;
/// Width of a row's edited dot at its right (CC-42), points.
const DOT_WIDTH: f32 = 14.;
/// Room around a value's text in its cell (the text sits 3 pt in).
const VALUE_PAD: f32 = 8.;

/// One channel Channel Haul would change now.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HaulRow {
    pub key: ChannelKey,
    pub slot: Slot,
    /// The channel's name as the Channels panel shows it, with its item.
    pub name: String,
}

/// "Left button, sideways": a slot in words.
pub(crate) fn slot_text(slot: Slot) -> String {
    let button = match slot.button {
        Button::Left => "Left",
        Button::Middle => "Middle",
        Button::Right => "Right",
    };
    let axis = match slot.axis {
        Axis::Sideways => "sideways",
        Axis::Up => "up and down",
    };
    format!("{button} button, {axis}")
}

/// Turns the tool on (the handler of the "Channel Haul" command) and shows
/// it lit while it is on.
pub(crate) fn register(r: &mut Commands) {
    on(r, &["channel haul"], |a, _| {
        a.run(Command::ArmChannelHaul);
        a.open_channel_haul_panel();
    });
    r.answer(ACTION, |a, _| {
        CommandState::lit(a.editor.session.channel_haul.is_some())
    })
    .unwrap_or_else(|e| panic!("{e}"));
}

impl Operandi {
    /// The channels a haul would change now, with the slot driving each.
    pub(crate) fn channel_haul_rows(&self) -> Vec<HaulRow> {
        let scene = &self.editor.scene;
        let targets = operandi_core::haul_assign::haul_targets(
            scene,
            &self.editor.anim.selected_channels,
            &scene.selected_items(),
        );
        // CC-43 (provisional, CC-Q8): one channel reads by its own name,
        // several as "Item: Channel".
        let alone = targets.len() == 1;
        targets
            .into_iter()
            .map(|(key, slot)| {
                let channel = display_name(scene, &key);
                let name = if alone {
                    channel
                } else {
                    let item = scene
                        .item(key.item)
                        .map_or_else(|| key.item.to_string(), |i| i.name.clone());
                    format!("{item}: {channel}")
                };
                HaulRow { key, slot, name }
            })
            .collect()
    }

    /// Tool Properties (and Mini Properties, which C opens at the pointer)
    /// while Channel Haul is on: each channel it would haul now, with its
    /// haul mark, its name and its value. The value drags like the
    /// Channels panel's (one undo step per drag), and a click types a new
    /// one (OH-33: the tool's value slots; Jason 2026-12-16).
    pub(crate) fn channel_haul_properties(&mut self, ui: &mut Ui) {
        let rows = self.channel_haul_rows();
        if rows.is_empty() {
            ui.weak(
                "Select channels, or items whose channels have a Haul assignment, then drag in a \
                 3D view with the assigned mouse button.",
            );
            return;
        }
        let mut lines = Vec::new();
        for row in rows {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(
                    vec2(MARK_WIDTH, ui.spacing().interact_size.y),
                    Sense::hover(),
                );
                paint_haul(
                    ui,
                    rect,
                    Some(button_index(row.slot.button)),
                    Some(row.slot.axis == Axis::Up),
                    false,
                );
                ui.label(&row.name).on_hover_text(slot_text(row.slot));
                // Jason 2026-12-16: mark and name sit left, the value
                // right (then the edited dot), so values line up.
                let height = ui.spacing().interact_size.y;
                let width = self.channel_haul_value_width(ui, &row.key);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (dot, response) =
                        ui.allocate_exact_size(vec2(DOT_WIDTH, height), Sense::click());
                    lines.extend(self.channel_haul_edit_dot(ui, dot, &response, &row.key));
                    ui.allocate_ui(vec2(width.min(ui.available_width()), height), |ui| {
                        lines.extend(self.channel_haul_value(ui, &row.key))
                    });
                });
            });
        }
        if !lines.is_empty() {
            self.channels_list_run(lines);
        }
    }

    /// How wide a row's value cell is: just its text, so the text ends at
    /// the right edge; [`VALUE_WIDTH`] while it is open for typing.
    fn channel_haul_value_width(&self, ui: &Ui, key: &ChannelKey) -> f32 {
        let id = ui.id().with(("channel-haul-value", key));
        if ui
            .data(|d| d.get_temp::<bool>(id.with("open")))
            .unwrap_or(false)
        {
            return VALUE_WIDTH;
        }
        let shown = crate::anim::channels_list_values::number_text(&self.editor.scene, key)
            .unwrap_or_else(|| "—".into());
        let galley = ui.painter().layout_no_wrap(
            shown,
            crate::typography::standard_font(),
            ui.visuals().text_color(),
        );
        galley.size().x + VALUE_PAD
    }

    /// One row's value cell: the command lines a drag's end or a typed
    /// value asks for.
    fn channel_haul_value(&mut self, ui: &mut Ui, key: &ChannelKey) -> Vec<String> {
        use crate::anim::channel_value_editors::DragPhase;
        use crate::anim::channels_list_values::{Flat, number_text, parse_number};
        let scene = &self.editor.scene;
        let Some(shown) = number_text(scene, key) else {
            ui.weak("—");
            return Vec::new();
        };
        let why = operandi_core::channel_set_values::refusal(scene, key);
        let id = ui.id().with(("channel-haul-value", key));
        let colour = ui.visuals().text_color();
        let keys = std::slice::from_ref(key);
        match self.flat_value(ui, id, &shown, colour, why.as_deref(), (true, true)) {
            Flat::Drag {
                dx,
                started,
                stopped,
                cancel,
            } => {
                let phase = DragPhase::of(started, stopped, cancel);
                self.channel_value_drag(id, keys, true, (dx, phase))
            }
            Flat::Commit(text) => parse_number(&self.editor.scene, key, &text)
                .map(|v| {
                    let time = self.editor.key_time();
                    operandi_core::channel_set_values::line(&[(key.clone(), v)], time)
                })
                .into_iter()
                .collect(),
            Flat::Select | Flat::None => Vec::new(),
        }
    }
}
