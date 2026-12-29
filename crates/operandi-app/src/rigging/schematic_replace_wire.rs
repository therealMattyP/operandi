//! An input takes one wire (Sylvain, 2026-12-17). A wire let go on an
//! input that already has one asks first: OK replaces the old wire with
//! the new one in one undo step, Cancel keeps the old one (UIC-97).

use operandi_core::rig_schematic::{self, Schematic, Wire};
use operandi_core::rigging::composed_ports;

use super::schematic_delete::wire_selection;
use super::schematic_select::{folded, unwire_line};
use crate::*;

/// A replacement waiting for the user's answer.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ReplaceWire {
    pub message: String,
    /// The old wire's unwire and the new wire, folded into one step.
    pub lines: Vec<String>,
}

/// The wire already going into input `to_port` of node `to`, if any.
/// Locked wires (a constraint's output to its item's world, Q5) don't
/// count: they can't be replaced and the world isn't wired by hand.
/// Into a composed port, the wires into its parts count too (NG-29a).
pub(crate) fn existing<'a>(model: &'a Schematic, to: &str, to_port: &str) -> Vec<&'a Wire> {
    composed_ports::replaced(model, to, to_port)
}

/// "Torus pos.X": a node's name and port, for the question.
fn named(model: &Schematic, key: &str, port: &str) -> String {
    let label = model
        .nodes
        .iter()
        .find(|n| n.key == key)
        .map_or(key, |n| n.label.as_str());
    format!("{label} {port}")
}

/// What to do with `line`, the new wire from `from:from_port` into
/// `to:to_port`: `Ok(line)` to run it now, or `Err` with the question to
/// ask when the input is taken. `None` when it's the same wire again.
pub(crate) fn check(
    model: &Schematic,
    (from, from_port): (&str, &str),
    (to, to_port): (&str, &str),
    line: String,
) -> Option<std::result::Result<String, ReplaceWire>> {
    let taken = existing(model, to, to_port);
    let Some(old) = taken.first() else {
        return Some(Ok(line));
    };
    if old.from == from && old.from_port == from_port && old.to_port == to_port {
        return None;
    }
    // A kit driver's wire selects nothing: leave it to the command.
    let Some(gone) = (taken.iter().map(|w| wire_selection(w))).collect::<Option<Vec<_>>>() else {
        return Some(Ok(line));
    };
    let parts: Vec<&str> = (taken.iter())
        .map(|w| w.to_port.as_str())
        .filter(|p| *p != to_port)
        .collect();
    let there = if parts.is_empty() {
        format!(
            "already has a wire from {}",
            named(model, &old.from, &old.from_port)
        )
    } else {
        format!("already has wires on its parts ({})", parts.join(", "))
    };
    let which = if taken.len() > 1 { "them" } else { "it" };
    let message = format!(
        "{} {there}. Replace {which} with the wire from {}?",
        named(model, to, to_port),
        named(model, from, from_port),
    );
    let mut lines: Vec<String> = gone.iter().map(unwire_line).collect();
    lines.push(line);
    Some(Err(ReplaceWire {
        message,
        lines: folded("Replace Wire", lines),
    }))
}

impl Operandi {
    /// Runs `line` unless the input is taken; then asks first. The whole
    /// rig is checked, not only this page: an input wired from a node on
    /// another page (drawn as a stub here) is taken too.
    pub(super) fn schematic_connect_checked(
        &mut self,
        from: (&str, &str),
        to: (&str, &str),
        line: String,
        lines: &mut Vec<String>,
    ) {
        let rig = rig_schematic::build(&self.editor.scene);
        // A whole wire to a node on another page blocks its parts too.
        let refused = composed_ports::blocked(&rig, from.0, from.1, true)
            .or_else(|| composed_ports::blocked(&rig, to.0, to.1, false));
        if let Some(why) = refused {
            self.status = why;
            return;
        }
        match check(&rig, from, to, line) {
            None => self.status = "Those ports are already wired".into(),
            Some(Ok(line)) => lines.push(line),
            Some(Err(ask)) => self.schematic.replace = Some(ask),
        }
    }

    /// The Replace Wire question while one is waiting.
    pub(super) fn schematic_replace_dialog(&mut self, ctx: &Context, lines: &mut Vec<String>) {
        let Some(ask) = self.schematic.replace.clone() else {
            return;
        };
        match self.show_confirm(ctx, "Replace Wire", &ask.message, &[]) {
            crate::form::Outcome::Ok => {
                self.schematic.replace = None;
                lines.extend(ask.lines);
            }
            crate::form::Outcome::Cancel => {
                self.schematic.replace = None;
                self.status = "Kept the wire that was there".into();
            }
            _ => {}
        }
    }
}
