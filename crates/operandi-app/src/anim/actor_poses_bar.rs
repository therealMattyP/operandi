//! The Poses part of the row under the timeline (AA-50, PO-01..07): a menu,
//! a list to pick the active pose, and Set.
use super::actors_bar::{Ask, Do, LIST_W, NAME, NO_ACTOR, NO_ITEMS, entry};
use crate::controls::dropdown::ComboBox;
use crate::unavailable::{Gate, unless};
use crate::*;
use operandi_core::actors::Actor;
use operandi_core::command_record::quote_text;

const NO_POSE: &str = "Pick a pose first";
/// The dialogs' rows.
const ITEMS: &str = "items";
const CHANNELS: &str = "channels";
const TRANSFORMS: &str = "transforms";

/// What Source Items and Source Channels offer: the label and the
/// command's word (PO-01).
const SOURCE_ITEMS: [(&str, &str); 2] = [("All Items", "actor"), ("Selected Items", "items")];
const SOURCE_CHANNELS: [(&str, &str); 3] = [
    ("Edited", "edited"),
    ("Animated", "animated"),
    ("All", "all"),
];

/// What an open pose dialog's OK runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum AskPose {
    Store,
    Add(u64),
    Rename(u64),
    Duplicate(u64),
    Delete(u64),
}

/// "one pose", "3 poses".
pub(super) fn poses_text(n: usize) -> String {
    match n {
        1 => "one pose".into(),
        n => format!("{n} poses"),
    }
}

impl Operandi {
    pub(super) fn poses_row(&self, ui: &mut Ui, actor: Option<&Actor>, out: &mut Option<Do>) {
        let button = ui
            .button("Poses ⏷")
            .on_hover_text("Poses: values of the actor to key anywhere");
        egui::Popup::menu(&button).show(|ui| self.poses_menu(ui, actor, out));
        pose_list(ui, actor, out);
        let picked = actor.is_some_and(|a| a.active_pose.is_some());
        let why = unless(actor.is_some(), NO_ACTOR).or(unless(picked, NO_POSE));
        let set = ui
            .gated(why, egui::Button::new("Set"))
            .on_hover_text("Key the pose at the current time");
        if set.clicked() {
            *out = Some(Do::Run("operandi.actorPose.set".into()));
        }
    }

    fn poses_menu(&self, ui: &mut Ui, actor: Option<&Actor>, out: &mut Option<Do>) {
        let ask = |what| Do::Ask(Ask::Pose(what));
        let run = |line: &str| Do::Run(line.to_owned());
        let no_actor = unless(actor.is_some(), NO_ACTOR);
        let active = actor.and_then(|a| a.active_pose);
        let none = no_actor.or(unless(active.is_some(), NO_POSE));
        let id = active.unwrap_or(0);
        let selected = !self.editor.scene.selected_items().is_empty();
        let no_items = none.or(unless(selected, NO_ITEMS));
        entry(ui, no_actor, "Store Pose…", ask(AskPose::Store), out);
        let update = run("operandi.actorPose.update");
        entry(ui, none, "Update", update, out);
        entry(ui, none, "Duplicate…", ask(AskPose::Duplicate(id)), out);
        entry(ui, none, "Rename…", ask(AskPose::Rename(id)), out);
        entry(ui, none, "Delete…", ask(AskPose::Delete(id)), out);
        ui.separator();
        let add = ask(AskPose::Add(id));
        entry(ui, no_items, "Add Selected Items…", add, out);
        let remove = run("operandi.actorPose.remove");
        entry(ui, no_items, "Remove Selected Items", remove, out);
    }

    /// The dialog for `ask`; `None` when the pose has gone.
    pub(super) fn pose_form(&self, ask: AskPose) -> Option<form::Dialog> {
        use form::{Dialog, Row};
        let name_of = |id| {
            let found = self.editor.scene.pose_or_active(Some(id)).ok();
            found.map(|(_, p)| p.name.clone())
        };
        let name_row = |start: &str| Row::text(NAME, "Name", start).fresh();
        let channels = || {
            let tip = "Edited: not at its setup value. Animated: has keys";
            let labels = SOURCE_CHANNELS.map(|s| s.0);
            [
                Row::choice(CHANNELS, "Source Channels", &labels, 0).tip(tip),
                Row::check(TRANSFORMS, "Transforms Only", false),
            ]
        };
        Some(match ask {
            AskPose::Store => {
                let labels = SOURCE_ITEMS.map(|s| s.0);
                let items = Row::choice(ITEMS, "Source Items", &labels, 0);
                let rows = [name_row("Pose"), items].into_iter().chain(channels());
                let form = self.form_dialog("Store Pose", rows.collect());
                form.focus_name(NAME)
            }
            AskPose::Add(id) => {
                name_of(id)?;
                self.form_dialog("Add Selected Items", channels().into())
            }
            AskPose::Rename(id) => {
                let rows = vec![name_row(&name_of(id)?)];
                self.form_dialog("Rename Pose", rows).focus_name(NAME)
            }
            AskPose::Duplicate(id) => {
                let rows = vec![name_row(&name_of(id)?)];
                self.form_dialog("Duplicate Pose", rows).focus_name(NAME)
            }
            AskPose::Delete(id) => {
                Dialog::confirm("Delete Pose", &format!("Delete {}?", name_of(id)?))
            }
        })
    }
}

/// The command a pose dialog's OK runs.
pub(super) fn line_for(ask: AskPose, values: &form::Values) -> String {
    let name = || quote_text(values.text(NAME).trim());
    let channels = || {
        let source = SOURCE_CHANNELS.get(values.choice(CHANNELS));
        let source = source.map_or("edited", |s| s.1);
        let only = values.bool(TRANSFORMS);
        format!("channels:{source} transformsOnly:{only}")
    };
    match ask {
        AskPose::Store => {
            let from = SOURCE_ITEMS.get(values.choice(ITEMS));
            let from = from.map_or("actor", |s| s.1);
            let (name, channels) = (name(), channels());
            format!("operandi.actorPose.store name:{name} from:{from} {channels}")
        }
        AskPose::Add(id) => format!("operandi.actorPose.add pose:{id} {}", channels()),
        AskPose::Rename(id) => format!("operandi.actorPose.rename pose:{id} name:{}", name()),
        AskPose::Duplicate(id) => {
            format!("operandi.actorPose.duplicate pose:{id} name:{}", name())
        }
        AskPose::Delete(id) => format!("operandi.actorPose.delete pose:{id}"),
    }
}

fn pose_list(ui: &mut Ui, actor: Option<&Actor>, out: &mut Option<Do>) {
    let active = actor.and_then(|a| a.pose(a.active_pose?));
    let shown = active.map_or("(none)", |p| p.name.as_str());
    ui.gated_ui(unless(actor.is_some(), NO_ACTOR), |ui| {
        ComboBox::from_id_salt("poses-active")
            .width(LIST_W)
            .truncate()
            .selected_text(shown)
            .show_ui(ui, |ui| {
                let Some(actor) = actor else {
                    return;
                };
                if ui.selectable_label(active.is_none(), "(none)").clicked() {
                    let id = actor.id;
                    let line = format!("operandi.actorPose.activate actor:{id} pose:none");
                    *out = Some(Do::Run(line));
                }
                for p in &actor.poses {
                    let on = actor.active_pose == Some(p.id);
                    if ui.selectable_label(on, &p.name).clicked() {
                        let line = format!("operandi.actorPose.activate pose:{}", p.id);
                        *out = Some(Do::Run(line));
                    }
                }
            });
    });
}
