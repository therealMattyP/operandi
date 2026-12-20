//! User channels in the Channels panel (spec CHL-25, 70..78, 93, 94).
//!
//! - The greyed "(add user channel)" row at the end of an item's node opens
//!   the Create User Channel dialog (CHL-25, 70; bible section 8, UIC-98).
//! - `user_channel_menu` draws the row-menu entries Edit User Channel...,
//!   Change User Channel Type... and Delete Channel (CHL-93, 94, 95) at the
//!   end of the row menu (channels_list_menu.rs).
//! - Each dialog's OK runs one command, so each is one undo step (CHL-78,
//!   UIC-96).
//!
//! Provisional (docs/SPECIFICATION_QUESTIONS.md, "Channels list panel"):
//! Edit is a dialog, not a popover that applies per field (CHL-75); the
//! "Remove Minimum / Maximum Value" buttons are the Use Minimum / Maximum
//! checkboxes, ticked off; numbers are plain (angles in radians, distances
//! in metres, percentages 0-1); no transform items, so the add row is
//! only at the end of an item's node (CHL-25, 26).
use crate::anim::channels_list_ui::ChannelsList;
use crate::form::{self, Row, Unit, When};
use crate::unavailable::Gate;
use crate::*;
use operandi_core::animation::ChannelKey;
use operandi_core::rig::UserType;

/// The label of the add row (CHL-25).
pub(crate) const ADD_ROW_LABEL: &str = "(add user channel)";

/// Types the Create dialog offers: the v1 minimum plus Time (CHL-71),
/// with the command's word for each.
const TYPES: [(&str, &str); 9] = [
    ("Float", "float"),
    ("Distance", "distance"),
    ("Angle", "angle"),
    ("Percentage", "percentage"),
    ("Time", "time"),
    ("Integer", "integer"),
    ("Boolean", "boolean"),
    ("String", "string"),
    ("Divider", "divider"),
];
/// How many of `TYPES` hold a number (a channel can change among these,
/// CHL-76): everything before String.
const NUMBER_TYPES: usize = 7;
/// Modes (CHL-72), with the command's word for each.
const MODES: [(&str, &str); 7] = [
    ("Scalar", "scalar"),
    ("Vector XY", "xy"),
    ("Vector XYZ", "xyz"),
    ("RGB", "rgb"),
    ("RGBA", "rgba"),
    ("UV", "uv"),
    ("UVW", "uvw"),
];
/// The Float entry (the only type that takes the colour modes, CHL-73).
const FLOAT: usize = 0;

/// What an open dialog does on OK.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum UserAction {
    Create { item: u64 },
    Edit { item: u64, name: String },
    Retype { item: u64, name: String },
}

/// The open user channel dialog (kept in the panel's state).
#[derive(Clone)]
pub(crate) struct UserDialog {
    pub(crate) action: UserAction,
    pub(crate) form: form::Dialog,
}

fn labels(list: &[(&'static str, &'static str)]) -> Vec<&'static str> {
    list.iter().map(|(l, _)| *l).collect()
}

/// The rows of the Create User Channel dialog, top to bottom (CHL-70).
pub(crate) fn create_rows() -> Vec<Row> {
    let mut rows = vec![
        Row::text("display", "Username", "")
            .tip("The name shown in lists (optional)"),
        Row::text("name", "Channel Name", "")
            .tip("The internal name, used in scripts and links: no spaces, colons or commas"),
        Row::choice("type", "Type", &labels(&TYPES), FLOAT)
            .tip("What the channel holds. Angles are in radians, distances in metres, percentages 0 to 1"),
        Row::choice("mode", "Mode", &labels(&MODES), 0)
            .tip("Scalar is one channel; the vector modes make one channel per component (RGB and RGBA need the float type)"),
    ];
    rows.extend(limit_rows(0., None, None));
    rows
}

/// Default, minimum and maximum rows (shared by Create and Edit).
fn limit_rows(default: f64, min: Option<f64>, max: Option<f64>) -> Vec<Row> {
    vec![
        Row::number("default", "Default Value", Unit::Scalar, default)
            .tip("The value a new channel starts at and Reset goes back to"),
        Row::check("use_min", "Use Minimum Value", min.is_some())
            .tip("Clamp the channel from below"),
        Row::number("min", "Minimum Value", Unit::Scalar, min.unwrap_or(0.))
            .when(When::Checked("use_min")),
        Row::check("use_max", "Use Maximum Value", max.is_some())
            .tip("Clamp the channel from above"),
        Row::number("max", "Maximum Value", Unit::Scalar, max.unwrap_or(1.))
            .when(When::Checked("use_max")),
    ]
}

/// The rows of Edit User Channel for `u` (CHL-75).
pub(crate) fn edit_rows(u: &operandi_core::rig::UserChannel) -> Vec<Row> {
    let mut rows = vec![
        Row::text("display", "Username", &u.display),
        Row::text("name", "Name", &u.name).tip("Renaming keeps the channel's keys and links"),
    ];
    rows.extend(limit_rows(u.default, u.min, u.max));
    rows
}

/// The one row of Change User Channel Type (CHL-76).
pub(crate) fn retype_rows(current: UserType) -> Vec<Row> {
    let at = TYPES
        .iter()
        .position(|(_, word)| *word == current.name())
        .filter(|&i| i < NUMBER_TYPES)
        .unwrap_or(FLOAT);
    vec![
        Row::choice("type", "Type", &labels(&TYPES[..NUMBER_TYPES]), at)
            .tip("The channel keeps its name and its place in the list"),
    ]
}

/// A command argument's text: no quotes inside, so one pair wraps it.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.trim().replace('"', "'"))
}

/// The command line a finished Create dialog runs (CHL-70..73).
pub(crate) fn create_line(item: u64, v: &form::Values) -> std::result::Result<String, String> {
    let name = v.text("name").trim();
    if name.is_empty() {
        return Err("Give the channel a name".into());
    }
    let mut line = format!(
        "operandi.rig.userChannelAdd item:{item} name:{} type:{} mode:{} default:{}",
        quoted(name),
        TYPES[v.choice("type").min(TYPES.len() - 1)].1,
        MODES[v.choice("mode").min(MODES.len() - 1)].1,
        v.number("default"),
    );
    let display = v.text("display").trim();
    if !display.is_empty() {
        line += &format!(" display:{}", quoted(display));
    }
    if v.bool("use_min") {
        line += &format!(" min:{}", v.number("min"));
    }
    if v.bool("use_max") {
        line += &format!(" max:{}", v.number("max"));
    }
    Ok(line)
}

/// The command line a finished Edit dialog runs (CHL-75).
pub(crate) fn edit_line(
    item: u64,
    was: &str,
    v: &form::Values,
) -> std::result::Result<String, String> {
    let name = v.text("name").trim();
    if name.is_empty() {
        return Err("Give the channel a name".into());
    }
    let mut line = format!(
        "operandi.rig.userChannelEdit item:{item} name:{} display:{} default:{}",
        quoted(was),
        quoted(v.text("display")),
        v.number("default"),
    );
    if name != was {
        line += &format!(" rename:{}", quoted(name));
    }
    for (check, key, word, remove) in [
        ("use_min", "min", "min", "removeMin"),
        ("use_max", "max", "max", "removeMax"),
    ] {
        if v.bool(check) {
            line += &format!(" {word}:{}", v.number(key));
        } else {
            line += &format!(" {remove}:true");
        }
    }
    Ok(line)
}

/// The command line a finished Change Type dialog runs (CHL-76).
pub(crate) fn retype_line(item: u64, name: &str, v: &form::Values) -> String {
    let ty = TYPES[v.choice("type").min(NUMBER_TYPES - 1)].1;
    format!(
        "operandi.rig.userChannelEdit item:{item} name:{} type:{ty}",
        quoted(name)
    )
}

/// The String and Divider user channels of `id`, which the key-based
/// channel lists leave out: the panel lists them too (CHL-74).
pub(crate) fn text_user_channels(scene: &operandi_core::Scene, id: u64) -> Vec<String> {
    scene
        .animation
        .rig
        .user
        .iter()
        .filter(|u| u.item == id && !u.ty.numeric())
        .map(|u| u.name.clone())
        .collect()
}

/// Whether `key` is a user channel (the edit entries need one, CHL-95).
fn is_user(scene: &operandi_core::Scene, key: &ChannelKey) -> bool {
    scene
        .animation
        .rig
        .user_channel(key.item, &key.channel)
        .is_some()
}

impl ChannelsList {
    /// Opens the Create dialog for `item` (CHL-25).
    pub(crate) fn open_create(&mut self, item: u64) {
        self.user_dialog = Some(UserDialog {
            action: UserAction::Create { item },
            form: form::Dialog::with_defaults("Create User Channel", create_rows()).focus("name"),
        });
    }

    /// Opens Edit User Channel for `key`'s channel; false when it isn't one.
    pub(crate) fn open_edit(&mut self, scene: &operandi_core::Scene, key: &ChannelKey) -> bool {
        let Some(u) = scene.animation.rig.user_channel(key.item, &key.channel) else {
            return false;
        };
        self.user_dialog = Some(UserDialog {
            action: UserAction::Edit {
                item: key.item,
                name: u.name.clone(),
            },
            form: form::Dialog::with_defaults("Edit User Channel", edit_rows(u)),
        });
        true
    }

    /// Opens Change User Channel Type for `key`'s channel.
    pub(crate) fn open_retype(&mut self, scene: &operandi_core::Scene, key: &ChannelKey) -> bool {
        let Some(u) = scene
            .animation
            .rig
            .user_channel(key.item, &key.channel)
            .filter(|u| u.ty.numeric())
        else {
            return false;
        };
        self.user_dialog = Some(UserDialog {
            action: UserAction::Retype {
                item: key.item,
                name: u.name.clone(),
            },
            form: form::Dialog::with_defaults("Change User Channel Type", retype_rows(u.ty)),
        });
        true
    }
}

impl Operandi {
    /// The row-menu entries CHL-93 and CHL-94 add for the selected
    /// channels `keys`: Edit User Channel..., Change User Channel Type...
    /// (one channel), Delete Channel. Greyed, not hidden, when they can't
    /// apply (CHL-95). Returns true when an entry was clicked, so the
    /// menu can close.
    pub(crate) fn user_channel_menu(&mut self, ui: &mut Ui, keys: &[ChannelKey]) -> bool {
        let s = &self.editor.scene;
        let all_user = !keys.is_empty() && keys.iter().all(|k| is_user(s, k));
        let single = (keys.len() == 1).then(|| &keys[0]);
        let why_not = (!all_user).then_some("Only user channels have this");
        let why_one = why_not.or((single.is_none()).then_some("Select one channel"));
        let mut clicked = false;
        let mut lines: Vec<String> = Vec::new();
        if ui
            .gated(why_one, egui::Button::new("Edit User Channel..."))
            .on_hover_text("Change its name, default value and range")
            .clicked()
            && let Some(k) = single
        {
            let scene = self.editor.scene.clone();
            clicked = self.channels_list.open_edit(&scene, k);
        }
        let numeric = single.is_some_and(|k| {
            s.animation
                .rig
                .user_channel(k.item, &k.channel)
                .is_some_and(|u| u.ty.numeric())
        });
        let why_type = why_one.or((!numeric).then_some("Only a number channel can change type"));
        if ui
            .gated(why_type, egui::Button::new("Change User Channel Type..."))
            .on_hover_text("Change what kind of number it holds; it keeps its name and place")
            .clicked()
            && let Some(k) = single
        {
            let scene = self.editor.scene.clone();
            clicked |= self.channels_list.open_retype(&scene, k);
        }
        if ui
            .gated(why_not, egui::Button::new("Delete Channel"))
            .on_hover_text("Delete the user channel, its keys and the links using it")
            .clicked()
        {
            lines = delete_lines(&self.editor.scene, keys);
            clicked = true;
        }
        for l in lines {
            self.execute(&l);
        }
        clicked
    }

    /// Shows the open user channel dialog, if any, and runs it on OK.
    pub(crate) fn channels_list_user_dialog(&mut self, ctx: &Context) {
        let Some(mut open) = self.channels_list.user_dialog.take() else {
            return;
        };
        match self.show_form(ctx, &mut open.form) {
            form::Outcome::Cancel => {
                self.status = format!("{} canceled; nothing changed", open.form.title);
            }
            form::Outcome::Ok => {
                if self.run_user_dialog(&mut open) {
                    return;
                }
                self.channels_list.user_dialog = Some(open);
            }
            _ => self.channels_list.user_dialog = Some(open),
        }
    }

    /// Runs the dialog's command; false (with `error` set) keeps it open.
    fn run_user_dialog(&mut self, open: &mut UserDialog) -> bool {
        let v = &open.form.values;
        let line = match &open.action {
            UserAction::Create { item } => create_line(*item, v),
            UserAction::Edit { item, name } => edit_line(*item, name, v),
            UserAction::Retype { item, name } => Ok(retype_line(*item, name, v)),
        };
        let result = line.and_then(|l| self.execute_dialog_line(&l));
        match result {
            Ok(()) => true,
            Err(e) => {
                open.form.error = Some(e);
                false
            }
        }
    }
}

/// The lines that delete the user channels among `keys`, each once
/// (a vector channel's components are one channel, CHL-77).
pub(crate) fn delete_lines(scene: &operandi_core::Scene, keys: &[ChannelKey]) -> Vec<String> {
    let mut done: Vec<(u64, String)> = Vec::new();
    for k in keys {
        if let Some(u) = scene.animation.rig.user_channel(k.item, &k.channel)
            && !done.contains(&(k.item, u.name.clone()))
        {
            done.push((k.item, u.name.clone()));
        }
    }
    done.into_iter()
        .map(|(item, name)| {
            format!(
                "operandi.rig.userChannelRemove item:{item} name:{}",
                quoted(&name)
            )
        })
        .collect()
}
