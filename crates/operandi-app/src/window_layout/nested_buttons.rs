//! Nested buttons (UIC-25) and held keys (UIC-27; Jason, 2026-12-23): a
//! button with a list behind it turns into its alternate while Option (Alt)
//! is held, and back on release. A click runs what the button showed.
//!
//! The alternate is the `variants` of the entry the button wears, set per
//! button in its form. It is never worked out from the list: most lists
//! have no alternate, and a button wearing a later entry keeps it (option
//! swap spec OPS-07, OPS-13, OPS-14).
use crate::button_variants::Mods;
use crate::form::command_form::{Control, Variant};
use crate::window_layout::toolbox_form::variant_for;

/// What a nested button wearing `worn` turns into while `held` is down, or
/// `None` while it stays as it is.
pub(crate) fn shown(worn: &Control, held: Mods) -> Option<Control> {
    let Variant::Shown {
        line,
        label,
        tooltip,
        icon,
        ..
    } = variant_for(worn, held)?
    else {
        // An unlabelled line runs on a click but changes nothing on screen.
        return None;
    };
    let mut control = worn.clone();
    control.command = Some(line.clone());
    control.label.clone_from(label);
    if !tooltip.is_empty() {
        control.tooltip.clone_from(tooltip);
    }
    if !icon.is_empty() {
        control.icon = Some(icon.clone());
    }
    Some(control)
}
