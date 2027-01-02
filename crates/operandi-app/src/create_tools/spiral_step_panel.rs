//! What a Spiral step's Properties have besides its rows
//! (`operandi_core::meshop_spiral`): the buttons that add and remove points.
use crate::unavailable::Gate as _;
use crate::*;
use operandi_core::meshop_spiral::{changes_to, options_of};
use operandi_core::spiral::{FEWEST_RINGS, TWO_RINGS_STAY};
use serde_json::{Map, Value};

/// The point buttons of a step with `values`. Returns why one couldn't do
/// its job.
pub(crate) fn section(ui: &mut Ui, values: &Value, changes: &mut Map<String, Value>) -> Result<()> {
    use crate::form::rows;
    let Ok(mut o) = options_of(values) else {
        return Ok(());
    };
    let mut done = Ok(());
    rows::section(ui, "Rings", false, |ui| {
        let tip = "Puts a ring in the middle of the longest stretch; the curve stays as it is";
        if rows::button(ui, "Add Ring").on_hover_text(tip).clicked() {
            done = o.insert_in_longest();
            changes.extend(changes_to(&o));
        }
        let why = (o.rings.len() <= FEWEST_RINGS).then_some(TWO_RINGS_STAY);
        let tip = "Takes the current ring out. A middle one's turns go to the stretch before it";
        let remove = ui.gated_ui(why, |ui| {
            rows::button(ui, "Remove Ring").on_hover_text(tip).clicked()
        });
        if remove.inner {
            done = o.remove(o.current);
            changes.extend(changes_to(&o));
        }
        rows::note(
            ui,
            "The handles in the view work as the Spiral tool's do. Double-click the center line to add a ring. Turn on the Spiral tool to go on drawing.",
        );
    });
    done
}
