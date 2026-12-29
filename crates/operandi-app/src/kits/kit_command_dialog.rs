//! The dialog of a kit command that is missing an argument (kit platform
//! design 2.2; UIC-80): a row per `[[command.arg]]`, on the shared form
//! (UIC-98). OK runs the command's line with every value on it, so the
//! history and a macro hold the line and not the dialog (CMD-14).
//!
//! Only what the person starts opens it. A script, another kit's command
//! and the MCP bridge get the message that names the argument.
use crate::kit_import_ui::memory_prefix;
use crate::*;
use operandi_core::command_record::quote_text;
use operandi_core::kit_commands::{ArgDecl, KitCommand};
use serde_json::Value as Json;
use std::sync::Arc;

/// The dialog, open.
pub(crate) struct KitArgsAsk {
    kit: Arc<KitCommand>,
    pub(crate) form: form::Dialog,
}

/// Where the values last accepted are kept (UIC-95): they go with the kit.
fn memory_key(kit: &KitCommand) -> String {
    format!("{}command:{}", memory_prefix(&kit.kit_id), kit.decl.name)
}

/// The dialog's title (UIC-81): the command's label, else the last part of
/// its name in words ("bevelKit.insetFlip": "Inset Flip").
fn title(kit: &KitCommand) -> String {
    match &kit.decl.label {
        Some(label) => label.trim_end_matches('…').to_owned(),
        None => {
            let name = kit.decl.name.rsplit('.').next().unwrap_or_default();
            crate::anim::channels_list_ui::title_case(name)
        }
    }
}

fn label(arg: &ArgDecl) -> &str {
    arg.label.as_deref().unwrap_or(&arg.name)
}

/// An argument's row, starting at `value` (as [`KitCommand::typed`] gives
/// it). Without one, a number starts at 0 and a choice at its first.
fn row(arg: &ArgDecl, value: &Json) -> form::Row {
    use form::{Row, Unit};
    let (key, label) = (arg.name.as_str(), label(arg));
    let number = value.as_f64().unwrap_or(0.);
    let row =
        |unit, shown| Row::number(key, label, unit, shown).range(f64::NEG_INFINITY, f64::INFINITY);
    match arg.ty.as_str() {
        "distance" => row(Unit::Distance, number),
        "angle" => row(Unit::Angle, number),
        "percent" => row(Unit::Percent, number * 100.),
        "integer" => row(Unit::Count, number),
        "float" => row(Unit::Scalar, number),
        "boolean" => Row::check(key, label, value.as_bool().unwrap_or(false)),
        "choice" => {
            let names: Vec<&str> = arg.choices.iter().flatten().map(String::as_str).collect();
            let at = names.iter().position(|n| value == n).unwrap_or(0);
            Row::choice(key, label, &names, at)
        }
        _ => Row::text(key, label, value.as_str().unwrap_or("")),
    }
}

/// `name:value` as a command line takes it: metres, degrees and fractions
/// without a unit, whatever the dialog showed.
fn word(arg: &ArgDecl, values: &form::Values) -> String {
    let key = &arg.name;
    let value = match arg.ty.as_str() {
        "percent" => (values.number(key) / 100.).to_string(),
        "integer" => (values.number(key).round() as i64).to_string(),
        "distance" | "angle" | "float" => values.number(key).to_string(),
        "boolean" => values.bool(key).to_string(),
        "choice" => {
            let chosen = arg.choices.iter().flatten().nth(values.choice(key));
            quote_text(chosen.map_or("", String::as_str))
        }
        _ => quote_text(values.text(key)),
    };
    format!("{key}:{value}")
}

impl Operandi {
    /// Opens the dialog when `given` lacks an argument and a person can
    /// answer. `false`: go on, which refuses the command if one is missing.
    pub(crate) fn ask_kit_args(
        &mut self,
        kit: &Arc<KitCommand>,
        given: &[Option<String>],
    ) -> Result<bool> {
        if !kit.lacks_argument(given) || kit.asks(given) || !self.a_person_runs_this() {
            return Ok(false);
        }
        let mut rows = Vec::new();
        let mut typed = Vec::new();
        for (arg, given) in kit.decl.args.iter().zip(given) {
            let default = match &arg.default {
                Some(text) => kit.typed(arg, text)?,
                None => Json::Null,
            };
            rows.push(row(arg, &default));
            if let Some(text) = given {
                typed.push((arg.name.clone(), row(arg, &kit.typed(arg, text)?).default));
            }
        }
        let mut values = self.dialog_memory.values(&memory_key(kit), &rows);
        for (name, value) in typed {
            values.set(&name, value);
        }
        self.kits.asking = Some(Box::new(KitArgsAsk {
            kit: kit.clone(),
            form: form::Dialog::new(&title(kit), rows, values),
        }));
        Ok(true)
    }

    /// Once a frame.
    pub(crate) fn kit_args_dialog(&mut self, ctx: &Context) {
        let Some(mut ask) = self.kits.asking.take() else {
            return;
        };
        // What opened meanwhile owns the screen, as for Set Part.
        if self.has_modal() {
            return;
        }
        match self.show_form(ctx, &mut ask.form) {
            form::Outcome::Ok => {
                self.remember_form_as(&memory_key(&ask.kit), &ask.form);
                let args = ask.kit.decl.args.iter();
                let words: Vec<_> = args.map(|arg| word(arg, &ask.form.values)).collect();
                self.execute(&format!("{} {}", ask.kit.decl.name, words.join(" ")));
            }
            form::Outcome::Cancel | form::Outcome::No => {
                self.status = format!("{} canceled", ask.form.title);
            }
            _ => self.kits.asking = Some(ask),
        }
    }
}
