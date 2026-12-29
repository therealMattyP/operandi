//! The Section Cut tab in Properties (section_cut.rs in the core): Radius,
//! Own Material and Show Box. Each change is one undo step
//! (`Command::EditSectionCut`); a field drag ends as one step too. Rows use
//! the option-row layout of the other item tabs (UIC-87, UIC-100). Also the
//! box the 3D view draws for one.
use crate::*;
use operandi_core::scene_items::section_cut::SECTION_CUT_NAME;

pub(crate) const SECTION_CUT_TAB: &str = SECTION_CUT_NAME;

/// The box to outline for a Section Cut, in the item's space; `None` when
/// its Show Box is off.
pub(crate) fn section_cut_box(item: &operandi_core::Item) -> Option<[DVec3; 2]> {
    let cut = item.section_cut.as_deref()?;
    let corner = DVec3::splat(cut.half_side());
    cut.show_box.then_some([-corner, corner])
}

impl Operandi {
    pub(crate) fn section_cut_properties(&mut self, ui: &mut Ui, item: &operandi_core::Item) {
        let Some(current) = item.section_cut.as_deref().cloned() else {
            return;
        };
        let mut next = current.clone();
        let section = ui.scope(|ui| {
            crate::form::rows::section(ui, SECTION_CUT_TAB, false, |ui| {
                ui.horizontal(|ui| {
                    crate::option_row::label(ui, "Radius");
                    crate::option_row::fill(ui, |ui| {
                        ui.add(
                            crate::numeric_tab::DragValue::new(&mut next.radius)
                                .range(0.0..=f64::MAX)
                                .speed(0.01)
                                .suffix(" m"),
                        )
                        .on_hover_text(
                            "From the box's centre to its sides, before the item's own scale",
                        );
                    });
                });
                crate::option_row::check(ui, "Own Material", &mut next.own_material).on_hover_text(
                    "The cut faces take this item's material. Off, each takes the material \
                         of the surface that was cut",
                );
                crate::option_row::check(ui, "Show Box", &mut next.show_box)
                    .on_hover_text("Draw the box in the 3D view");
            });
        });
        // UIC-301: the Properties rows open the item's guide page.
        self.help_region(
            section.response.rect.intersect(ui.clip_rect()),
            "item.create section.cut",
        );
        // A field drag is one undo step: every change while the button is
        // held folds into the step the press started.
        if ui.input(|i| i.pointer.primary_pressed()) {
            self.fold_serial = self.fold_serial.wrapping_add(1);
        }
        if next != current && next.validate().is_ok() {
            let held = ui.input(|i| i.pointer.primary_down());
            let gesture = 0x5EC7_0000_0000_0000 ^ self.fold_serial;
            let previous = if held {
                self.editor.history.undo_fold.replace(gesture)
            } else {
                self.editor.history.undo_fold
            };
            self.run(Command::EditSectionCut {
                item: item.id,
                cut: Box::new(next),
            });
            self.editor.history.undo_fold = previous;
        }
    }
}
