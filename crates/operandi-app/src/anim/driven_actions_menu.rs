//! The Driven part of the Actions menu (DA-01..17): the active action
//! played by its own percentage channels. Each entry runs one
//! `operandi.drivenAction.*` line.
use super::actors_bar::{Do, NO_ACTION, NO_ACTOR, entry};
use crate::unavailable::{Gate, unless};
use crate::*;
use operandi_core::actors::{Action, Actor};

const NOT_DRIVEN: &str = "Use Set Driven Action first";
const DRIVEN: &str = "The action is driven already";
const NONE_DRIVEN: &str = "The actor has no driven action";

/// A check entry that closes the menu.
fn check(ui: &mut Ui, why: Option<&str>, label: &str, tip: &str, on: bool) -> bool {
    let mut shown = on;
    let mut clicked = false;
    ui.gated_ui(why, |ui| {
        clicked = ui.checkbox(&mut shown, label).on_hover_text(tip).clicked();
    });
    if clicked {
        ui.close();
    }
    clicked
}

/// The Driven submenu for `actor`, whose active action is `active`.
pub(super) fn driven_menu(
    ui: &mut Ui,
    actor: Option<&Actor>,
    active: Option<&Action>,
    out: &mut Option<Do>,
) {
    let run = |line: String| Do::Run(format!("operandi.drivenAction.{line}"));
    let none = unless(active.is_some(), NO_ACTION);
    let driven = active.and_then(|a| a.driven);
    let not_driven = none.or(unless(driven.is_some(), NOT_DRIVEN));
    let already = none.or(unless(driven.is_none(), DRIVEN));
    ui.gated_ui(unless(actor.is_some(), NO_ACTOR), |ui| {
        ui.menu_button("Driven", |ui| {
            entry(ui, already, "Set Driven Action", run("set".into()), out);
            ui.separator();
            let forward = run("keyForward".into());
            entry(ui, not_driven, "Key Forward", forward, out);
            let reverse = run("keyReverse".into());
            entry(ui, not_driven, "Key Reverse", reverse, out);
            let drivers = run("selectDrivers".into());
            entry(ui, not_driven, "Select Drivers", drivers, out);
            ui.separator();
            let on = driven.is_some_and(|d| !d.off);
            let tip = "Off, the drivers keep their keys and don't play the action";
            if check(ui, not_driven, "Enabled", tip, on) {
                *out = Some(run(format!("enable on:{}", !on)));
            }
            let off = actor.is_some_and(|a| a.driving_off);
            let any = actor.is_some_and(|a| a.actions.iter().any(|x| x.driven.is_some()));
            let tip = "Play only the active action, whatever is driven";
            let gate = unless(any, NONE_DRIVEN);
            if check(ui, gate, "Disable All", tip, off) {
                *out = Some(run(format!("disableAll on:{}", !off)));
            }
            ui.separator();
            let remove = run("remove".into());
            entry(ui, not_driven, "Remove Driven Action", remove, out);
        });
    });
}
