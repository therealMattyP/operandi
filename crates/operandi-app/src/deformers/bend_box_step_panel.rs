//! What a DForm step's Properties have besides its rows
//! (`operandi_core::meshop_bend_box`): the buttons the tool's panel has.
use crate::unavailable::Gate as _;
use crate::*;
use operandi_core::deformers::bend_rings::{END_RING_STAYS, MOST_RINGS, TOO_MANY_RINGS};
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::meshop_bend_box::{changes_to, options_of};
use serde_json::{Map, Value};

/// The ring and box buttons of step `op`. Returns why one couldn't do its
/// job.
pub(crate) fn section(
    ui: &mut Ui,
    editor: &operandi_core::Editor,
    op: OpRef,
    values: &Value,
    changes: &mut Map<String, Value>,
) -> Result<()> {
    use crate::form::rows;
    let Ok(mut o) = options_of(values) else {
        return Ok(());
    };
    let (room, end) = (
        o.rings.list.len() < MOST_RINGS,
        o.rings.is_end(o.rings.current),
    );
    let mut done = Ok(());
    let button = |ui: &mut Ui, why: Option<&str>, label: &str, tip: &str| {
        ui.gated_ui(why, |ui| {
            rows::button(ui, label).on_hover_text(tip).clicked()
        })
        .inner
    };
    rows::section(ui, "Rings and Box", false, |ui| {
        if button(
            ui,
            (!room).then_some(TOO_MANY_RINGS),
            "Add Ring",
            "Puts a ring in the middle of the widest gap",
        ) {
            done = o.add_ring_in_widest_gap();
            changes.extend(changes_to(&o));
        }
        if button(
            ui,
            end.then_some(END_RING_STAYS),
            "Remove Ring",
            "Takes the current ring out",
        ) {
            done = o.rings.remove();
            changes.extend(changes_to(&o));
        }
        if button(
            ui,
            None,
            "Fit to Mesh",
            "Puts the box back round the mesh as this step gets it",
        ) {
            match editor.bend_box_step_fitted(op) {
                Ok(fitted) => changes.extend(fitted),
                Err(why) => done = Err(why),
            }
        }
        if o.may_fold() {
            rows::note(
                ui,
                "The mesh may fold through itself: bend it less, make the box longer or the rings smaller.",
            );
        }
        rows::note(
            ui,
            "The handles in the view work as the DForm tool's do. Double-click the curve to add a ring.",
        );
    });
    done
}
