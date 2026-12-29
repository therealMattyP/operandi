//! The Actors, Actions and Poses row under the timeline (AA-50): for each, a menu
//! button and a list to pick the current one, plus Key Actor. The Poses
//! part is in `actor_poses_bar.rs`, Onion Skins in `onion_skins_bar.rs`, the active action's layers in
//! `action_layers_bar.rs`. It shows in
//! the Animate layout, and in any layout once the scene has an actor.
//!
//! Every entry runs one `operandi.actor.*`, `operandi.action.*` or
//! `operandi.actorPose.*` line;
//! the ones with "…" ask for the values first (UIC-80).
use super::action_layers_bar::{self as layers_bar, AskLayer};
use super::actor_poses_bar::{self as poses_bar, AskPose};
use crate::controls::dropdown::ComboBox;
use crate::unavailable::{Gate, unless};
use crate::*;
use operandi_core::actors::{Actor, Actors};
use operandi_core::anim_curve::PlayAs;
use operandi_core::command_record::quote_text;

const ROW_H: f32 = 26.;
/// The pick lists' width.
pub(super) const LIST_W: f32 = 140.;
pub(super) const NO_ACTOR: &str = "Make an actor first (Actors > New Actor)";
pub(super) const NO_ACTION: &str = "Pick an action first";
pub(super) const NO_ITEMS: &str = "Select items first";
pub(super) const NO_CHANNELS: &str = "Click rows' labels to pick channels first";
const NO_KEYS: &str = "The actor has no keys yet";
/// The dialogs' rows.
pub(super) const NAME: &str = "name";
const FROM: &str = "from";
const TRANSFER: &str = "transfer";
const ACTIVATE: &str = "activate";
const FRAMES: &str = "frames";

/// What New Actor's From offers: the label and the command's word.
const SOURCES: [(&str, &str); 3] = [
    ("Selected Items", "items"),
    ("Selected Channels", "channels"),
    ("Empty", "empty"),
];

/// What an open dialog's OK runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Ask {
    NewActor,
    RenameActor(u64),
    DeleteActor(u64),
    /// Taking these items out deletes their animation (AA-06).
    RemoveItems(u64),
    NewAction,
    RenameAction(u64),
    DuplicateAction(u64),
    OffsetAction(u64),
    ClearAction(u64),
    DeleteAction(u64),
    Pose(AskPose),
    Layer(AskLayer),
}

/// The row's open dialog.
#[derive(Default)]
pub(crate) struct ActorsUi {
    dialog: Option<(Ask, form::Dialog)>,
    /// The Onion Skins popover (onion_skins_bar.rs).
    pub(super) onion: super::onion_skins_bar::OnionPopover,
}

impl ActorsUi {
    pub(crate) fn asking(&self) -> bool {
        self.dialog.is_some()
    }
}

/// What a menu entry does.
pub(super) enum Do {
    Run(String),
    Ask(Ask),
}

/// "one action", "3 actions".
fn actions_text(n: usize) -> String {
    match n {
        1 => "one action".into(),
        n => format!("{n} actions"),
    }
}

/// A menu entry that closes the menu and asks for `what`.
pub(super) fn entry(ui: &mut Ui, why: Option<&str>, label: &str, what: Do, out: &mut Option<Do>) {
    if ui.gated(why, egui::Button::new(label)).clicked() {
        *out = Some(what);
        ui.close();
    }
}

impl Operandi {
    /// The row, as its own bottom panel; call it before the timeline's, so
    /// it sits under it.
    pub(crate) fn actors_panel(&mut self, ctx: &Context) {
        let used = !self.editor.scene.animation.actors.list.is_empty();
        let here = used || self.layouts.current == "Animate";
        if !self.timeline.open || !here || !crate::anim_switch::enabled() {
            return;
        }
        egui::TopBottomPanel::bottom("actors")
            .exact_height(ROW_H)
            .resizable(false)
            .show(ctx, |ui| self.actors_row(ui));
    }

    fn actors_row(&mut self, ui: &mut Ui) {
        let actors = self.editor.scene.animation.actors.clone();
        let current = actors.current_actor();
        let mut todo = None;
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            let button = ui
                .button("Actors ⏷")
                .on_hover_text("Actors: items animated together");
            egui::Popup::menu(&button).show(|ui| self.actors_menu(ui, current, &mut todo));
            actor_list(ui, &actors, &mut todo);
            let keyed = current.is_some_and(|a| {
                let mut channels = self.editor.scene.animation.channels.iter();
                channels.any(|(k, c)| !c.curve.is_empty() && a.has(k))
            });
            let why = match current {
                None => Some(NO_ACTOR),
                Some(_) => unless(keyed, NO_KEYS),
            };
            let button = icons::button(ui, icons::Icon::KeyActor, "").min_size(vec2(22., 20.));
            let key = ui.gated(why, button).on_hover_text(
                "Key Actor: key every animated channel of the actor at the current time\noperandi.actor.key",
            );
            if key.clicked() {
                todo = Some(Do::Run("operandi.actor.key".into()));
            }
            ui.separator();
            let button = ui
                .button("Actions ⏷")
                .on_hover_text("Actions: versions of the actor's animation");
            egui::Popup::menu(&button)
                .show(|ui| self.actions_menu(ui, &actors, current, &mut todo));
            action_list(ui, current, &mut todo);
            self.layers_button(ui, current, &mut todo);
            ui.separator();
            self.poses_row(ui, current, &mut todo);
            ui.separator();
            self.onion_button(ui, current);
        });
        match todo {
            Some(Do::Run(line)) => self.execute(&line),
            Some(Do::Ask(ask)) => self.open_actors_dialog(ask),
            None => {}
        }
    }

    fn actors_menu(&self, ui: &mut Ui, current: Option<&Actor>, out: &mut Option<Do>) {
        let run = |line: &str| Do::Run(line.to_owned());
        let no_actor = unless(current.is_some(), NO_ACTOR);
        let selected = self.editor.scene.selected_items();
        let no_items = no_actor.or(unless(!selected.is_empty(), NO_ITEMS));
        let picked = !self.editor.anim.selected_channels.is_empty();
        let no_channels = no_actor.or(unless(picked, NO_CHANNELS));
        let id = current.map_or(0, |a| a.id);
        entry(ui, None, "New Actor…", Do::Ask(Ask::NewActor), out);
        entry(ui, no_actor, "Rename…", Do::Ask(Ask::RenameActor(id)), out);
        entry(ui, no_actor, "Delete…", Do::Ask(Ask::DeleteActor(id)), out);
        ui.separator();
        let add = run("operandi.actor.add from:items");
        entry(ui, no_items, "Add Selected Items", add, out);
        let animated = current.is_some_and(|a| selected.iter().any(|i| a.holds_values_of(*i)));
        let remove = match animated {
            true => Do::Ask(Ask::RemoveItems(id)),
            false => run("operandi.actor.remove from:items"),
        };
        entry(ui, no_items, "Remove Selected Items", remove, out);
        let add = run("operandi.actor.add from:channels");
        entry(ui, no_channels, "Add Selected Channels", add, out);
        let remove = run("operandi.actor.remove from:channels");
        entry(ui, no_channels, "Remove Selected Channels", remove, out);
        ui.separator();
        let items = run("operandi.actor.selectItems");
        entry(ui, no_actor, "Select Items", items, out);
        let channels = run("operandi.actor.selectChannels");
        entry(ui, no_actor, "Select Animated Channels", channels, out);
    }

    fn actions_menu(
        &self,
        ui: &mut Ui,
        actors: &Actors,
        current: Option<&Actor>,
        out: &mut Option<Do>,
    ) {
        let no_actor = unless(current.is_some(), NO_ACTOR);
        let active = current.and_then(Actor::active_action);
        let none = no_actor.or(unless(active.is_some(), NO_ACTION));
        let id = active.map_or(0, |a| a.id);
        entry(ui, no_actor, "New Action…", Do::Ask(Ask::NewAction), out);
        let duplicate = Do::Ask(Ask::DuplicateAction(id));
        entry(ui, none, "Duplicate…", duplicate, out);
        entry(ui, none, "Rename…", Do::Ask(Ask::RenameAction(id)), out);
        let others = || {
            let other = |a: &&Actor| Some(a.id) != actors.current && !a.actions.is_empty();
            actors.list.iter().filter(other)
        };
        let no_source = unless(others().next().is_some(), "No other actor has an action");
        ui.gated_ui(no_actor.or(no_source), |ui| {
            ui.menu_button("Import From", |ui| {
                for actor in others() {
                    for action in &actor.actions {
                        let line = format!("operandi.action.import from:{}", action.id);
                        let label = format!("{}: {}", actor.name, action.name);
                        entry(ui, None, &label, Do::Run(line), out);
                    }
                }
            });
        });
        ui.separator();
        ui.gated_ui(none, |ui| {
            ui.menu_button("Interpolation", |ui| {
                let now = active.map_or(PlayAs::Curve, |a| a.interpolation);
                for (name, how) in PlayAs::NAMES {
                    if ui.radio(now == how, how.label()).clicked() {
                        let line = format!("operandi.action.interpolation type:{name}");
                        *out = Some(Do::Run(line));
                        ui.close();
                    }
                }
            });
        });
        entry(ui, none, "Offset…", Do::Ask(Ask::OffsetAction(id)), out);
        let mut fit = self.editor.action_auto_fit;
        let tip = "Picking an action sets the current range to its first and last key";
        if ui
            .checkbox(&mut fit, "Auto Fit")
            .on_hover_text(tip)
            .clicked()
        {
            *out = Some(Do::Run(format!("operandi.action.autoFit on:{fit}")));
            ui.close();
        }
        super::driven_actions_menu::driven_menu(ui, current, active, out);
        ui.separator();
        // DA-05: where driven actions overlap, the higher one plays.
        let place = current.and_then(|a| a.actions.iter().position(|x| Some(x.id) == a.active));
        let last = current.map_or(0, |a| a.actions.len().saturating_sub(1));
        let up = none.or(unless(place != Some(0), "It is the first action"));
        let line = |by: i64| Do::Run(format!("operandi.action.move by:{by}"));
        entry(ui, up, "Move Up", line(-1), out);
        let down = none.or(unless(place != Some(last), "It is the last action"));
        entry(ui, down, "Move Down", line(1), out);
        ui.separator();
        entry(ui, none, "Clear…", Do::Ask(Ask::ClearAction(id)), out);
        entry(ui, none, "Delete…", Do::Ask(Ask::DeleteAction(id)), out);
    }

    pub(super) fn open_actors_dialog(&mut self, ask: Ask) {
        if self.has_modal() {
            self.status = "Close the open dialog first".into();
            return;
        }
        if let Some(form) = self.actors_form(ask) {
            self.actors_ui.dialog = Some((ask, form));
        }
    }

    /// The dialog for `ask`; `None` when what it names has gone.
    fn actors_form(&self, ask: Ask) -> Option<form::Dialog> {
        use form::{Dialog, Row};
        let actors = &self.editor.scene.animation.actors;
        let name_row = |start: &str| Row::text(NAME, "Name", start).fresh();
        Some(match ask {
            Ask::NewActor => {
                let from = Row::choice(FROM, "From", &SOURCES.map(|s| s.0), 0);
                let rows = vec![name_row("Actor"), from];
                self.form_dialog("New Actor", rows).focus_name(NAME)
            }
            Ask::RenameActor(id) => {
                let rows = vec![name_row(&actors.actor(id)?.name)];
                self.form_dialog("Rename Actor", rows).focus_name(NAME)
            }
            Ask::DeleteActor(id) => {
                let actor = actors.actor(id)?;
                let text = match actor.actions.len() {
                    0 => format!("Delete {}?", actor.name),
                    n => format!("Delete {} and its {}?", actor.name, actions_text(n)),
                };
                Dialog::confirm("Delete Actor", &text)
            }
            Ask::RemoveItems(id) => {
                let actor = actors.actor(id)?;
                let items = self.editor.scene.selected_items();
                let holding = actor
                    .actions
                    .iter()
                    .filter(|a| items.iter().any(|id| a.holds_item(*id)));
                let posed = actor.poses.iter().filter(|p| {
                    let mut keys = p.values.keys();
                    keys.any(|k| items.contains(&k.item))
                });
                // PO-10: the poses lose them too.
                let what = match (holding.count(), posed.count()) {
                    (0, n) => poses_bar::poses_text(n),
                    (n, 0) => actions_text(n),
                    (n, m) => format!("{} and {}", actions_text(n), poses_bar::poses_text(m)),
                };
                let text = format!("The items' animation in {what} will be removed.");
                Dialog::confirm("Remove Selected Items", &text)
            }
            Ask::NewAction => {
                let tip = "Move the actor's keys into the action. Off, it starts empty and they show through";
                let transfer = Row::check(TRANSFER, "Transfer", false).tip(tip);
                let rows = vec![name_row("Action"), transfer];
                self.form_dialog("New Action", rows).focus_name(NAME)
            }
            Ask::RenameAction(id) => {
                let rows = vec![name_row(&actors.find_action(id)?.1.name)];
                self.form_dialog("Rename Action", rows).focus_name(NAME)
            }
            Ask::DuplicateAction(id) => {
                let activate = Row::check(ACTIVATE, "Make the Copy Active", false);
                let rows = vec![name_row(&actors.find_action(id)?.1.name), activate];
                self.form_dialog("Duplicate Action", rows).focus_name(NAME)
            }
            Ask::OffsetAction(_) => {
                let tip = "Frames every key moves by; negative is earlier";
                let rows = vec![Row::number(FRAMES, "Frames", form::Unit::Scalar, 0.).tip(tip)];
                self.form_dialog("Offset Action", rows).focus(FRAMES)
            }
            Ask::Pose(ask) => return self.pose_form(ask),
            Ask::Layer(ask) => return self.layer_form(ask),
            Ask::ClearAction(id) => {
                let name = &actors.find_action(id)?.1.name;
                let text = format!("Remove every key, value and layer of {name}?");
                Dialog::confirm("Clear Action", &text)
            }
            Ask::DeleteAction(id) => {
                let name = &actors.find_action(id)?.1.name;
                Dialog::confirm("Delete Action", &format!("Delete {name}?"))
            }
        })
    }

    /// One frame of the row's dialog, and the preferences' file
    /// (settings/action_preferences.rs).
    pub(crate) fn actors_dialog(&mut self, ctx: &Context) {
        self.keep_action_preferences();
        self.onion_popover(ctx);
        let Some((ask, mut form)) = self.actors_ui.dialog.take() else {
            return;
        };
        match self.show_form(ctx, &mut form) {
            form::Outcome::Cancel => {}
            form::Outcome::Ok => {
                self.last_failure = None;
                self.execute(&line_for(ask, &form.values));
                match self.last_failure.clone() {
                    None => self.remember_form(&form),
                    failed => {
                        form.error = failed;
                        self.actors_ui.dialog = Some((ask, form));
                    }
                }
            }
            _ => self.actors_ui.dialog = Some((ask, form)),
        }
    }
}

/// The command a dialog's OK runs.
fn line_for(ask: Ask, values: &form::Values) -> String {
    let name = || quote_text(values.text(NAME).trim());
    match ask {
        Ask::NewActor => {
            let from = SOURCES.get(values.choice(FROM)).map_or("items", |s| s.1);
            format!("operandi.actor.new name:{} from:{from}", name())
        }
        Ask::RenameActor(id) => format!("operandi.actor.rename actor:{id} name:{}", name()),
        Ask::DeleteActor(id) => format!("operandi.actor.delete actor:{id}"),
        Ask::RemoveItems(id) => format!("operandi.actor.remove actor:{id} from:items"),
        Ask::NewAction => {
            let transfer = values.bool(TRANSFER);
            format!("operandi.action.new name:{} transfer:{transfer}", name())
        }
        Ask::RenameAction(id) => format!("operandi.action.rename action:{id} name:{}", name()),
        Ask::DuplicateAction(id) => format!(
            "operandi.action.duplicate action:{id} name:{} activate:{}",
            name(),
            values.bool(ACTIVATE)
        ),
        Ask::OffsetAction(id) => {
            let frames = values.number(FRAMES);
            format!("operandi.action.offset action:{id} frames:{frames}")
        }
        Ask::ClearAction(id) => format!("operandi.action.clear action:{id}"),
        Ask::DeleteAction(id) => format!("operandi.action.delete action:{id}"),
        Ask::Pose(ask) => poses_bar::line_for(ask, values),
        Ask::Layer(ask) => layers_bar::line_for(ask, values),
    }
}

fn actor_list(ui: &mut Ui, actors: &Actors, out: &mut Option<Do>) {
    let shown = actors.current_actor().map_or("(none)", |a| a.name.as_str());
    ComboBox::from_id_salt("actors-current")
        .width(LIST_W)
        .truncate()
        .selected_text(shown)
        .show_ui(ui, |ui| {
            let none = actors.current.is_none();
            if ui.selectable_label(none, "(none)").clicked() {
                *out = Some(Do::Run("operandi.actor.current actor:none".into()));
            }
            for a in &actors.list {
                let on = actors.current == Some(a.id);
                if ui.selectable_label(on, &a.name).clicked() {
                    let line = format!("operandi.actor.current actor:{}", a.id);
                    *out = Some(Do::Run(line));
                }
            }
        });
}

fn action_list(ui: &mut Ui, actor: Option<&Actor>, out: &mut Option<Do>) {
    let active = actor.and_then(Actor::active_action);
    let shown = active.map_or("(none)", |a| a.name.as_str());
    ui.gated_ui(unless(actor.is_some(), NO_ACTOR), |ui| {
        ComboBox::from_id_salt("actions-active")
            .width(LIST_W)
            .truncate()
            .selected_text(shown)
            .show_ui(ui, |ui| {
                let Some(actor) = actor else {
                    return;
                };
                if ui.selectable_label(active.is_none(), "(none)").clicked() {
                    let id = actor.id;
                    let line = format!("operandi.action.activate actor:{id} action:none");
                    *out = Some(Do::Run(line));
                }
                for a in &actor.actions {
                    let on = actor.active == Some(a.id);
                    if ui.selectable_label(on, &a.name).clicked() {
                        let line = format!("operandi.action.activate action:{}", a.id);
                        *out = Some(Do::Run(line));
                    }
                }
            });
    });
}
