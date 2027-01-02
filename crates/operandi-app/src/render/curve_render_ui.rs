//! The Render Curves rows of a mesh item's Render section (curve_render.rs
//! in the core): the switch, and the tubes' thickness, shape and the part
//! of each curve that renders. The rows under the switch are greyed while
//! it is off (UIC-117); every row has a tooltip (UIC-119). A field drag is
//! one undo step.
use crate::Operandi;
use crate::numeric_tab::DragValue;
use crate::unavailable::{Gate, unless};
use eframe::egui::{Response, Ui};
use operandi_core::curve_render::{
    CurveRender, CurveRenderEdit as Edit, CurveUnits, ON_SOURCE, SIDES_MAX, SIDES_MIN,
};

/// Tells these rows' drags from other fields' in the undo history.
const GESTURE: u64 = 0xC0E5_0000_0000_0000;

fn number(ui: &mut Ui, label: &str, changed: bool, field: DragValue<'_>, hint: &str) -> Response {
    crate::form::rows::status(changed);
    ui.horizontal(|ui| {
        crate::option_row::label(ui, label);
        crate::option_row::fill(ui, |ui| ui.add(field))
    })
    .inner
    .on_hover_text(hint)
}

/// A field for the share `value`, shown as a percentage.
fn percent(ui: &mut Ui, label: &str, value: &mut f64, default: f64, hint: &str) {
    let mut shown = *value * 100.0;
    let field = DragValue::new(&mut shown)
        .range(0.0..=100.0)
        .speed(0.5)
        .suffix(" %");
    if number(ui, label, *value != default, field, hint).changed() {
        *value = (shown / 100.0).clamp(0.0, 1.0);
    }
}

/// The rows under the switch.
fn tube_rows(ui: &mut Ui, next: &mut CurveRender) {
    let defaults = CurveRender::default();
    crate::form::rows::status(next.units != defaults.units);
    crate::option_row::choice(
        ui,
        "curve-units",
        "Curve Units",
        &mut next.units,
        &CurveUnits::ALL.map(|u| (u, u.label())),
    )
    .response
    .on_hover_text(
        "Meters is real size. Pixels stays the same width in the picture at any distance",
    );
    let (radius, default, suffix, speed) = match next.units {
        CurveUnits::Meters => (&mut next.radius, defaults.radius, " m", 0.001),
        CurveUnits::Pixels => (&mut next.pixel_radius, defaults.pixel_radius, " px", 0.05),
    };
    let changed = *radius != default;
    let field = DragValue::new(radius)
        .range(0.0..=f64::MAX)
        .speed(speed)
        .suffix(suffix);
    let hint = "Half the tube's thickness, before the item's own scale";
    number(ui, "Curve Radius", changed, field, hint);
    crate::form::rows::status(next.polygon_tubes != defaults.polygon_tubes);
    crate::option_row::check(ui, "Polygon Tubes", &mut next.polygon_tubes).on_hover_text(
        "Flat sides, sharp corners and flat ends. Off, tubes are round with round ends",
    );
    ui.gated_ui(
        unless(next.polygon_tubes, "Turn on Polygon Tubes first"),
        |ui| {
            let changed = next.sides != defaults.sides;
            let field = DragValue::new(&mut next.sides)
                .range(SIDES_MIN..=SIDES_MAX)
                .speed(0.05);
            let hint = "How many flat sides go round each tube";
            number(ui, "Curve Sides", changed, field, hint);
        },
    );
    percent(
        ui,
        "Curve Start",
        &mut next.start,
        defaults.start,
        "Where along its length each curve starts to render",
    );
    percent(
        ui,
        "Curve End",
        &mut next.end,
        defaults.end,
        "Where along its length each curve stops. Key it from 0 % to 100 % to draw the curve",
    );
}

/// The one row that differs, as its edit.
fn edit_between(old: &CurveRender, new: &CurveRender) -> Option<Edit> {
    let edits = [
        (old.enable != new.enable, Edit::Enable(new.enable)),
        (old.units != new.units, Edit::Units(new.units)),
        (old.radius != new.radius, Edit::Radius(new.radius)),
        (
            old.pixel_radius != new.pixel_radius,
            Edit::PixelRadius(new.pixel_radius),
        ),
        (
            old.polygon_tubes != new.polygon_tubes,
            Edit::PolygonTubes(new.polygon_tubes),
        ),
        (old.sides != new.sides, Edit::Sides(new.sides)),
        (old.start != new.start, Edit::Start(new.start)),
        (old.end != new.end, Edit::End(new.end)),
    ];
    edits.into_iter().find(|(differs, _)| *differs).map(|e| e.1)
}

impl Operandi {
    pub(crate) fn curve_render_rows(&mut self, ui: &mut Ui, item: &operandi_core::Item) {
        let rows = self.editor.scene.curve_rows(item);
        let current = rows.cloned().unwrap_or_default();
        let own = item.instance_of.is_none();
        let mut next = current.clone();
        let rows = ui.scope(|ui| {
            crate::form::rows::status(next.enable);
            ui.gated_ui(unless(own, ON_SOURCE), |ui| {
                crate::option_row::check(ui, "Render Curves", &mut next.enable).on_hover_text(
                    "Curves and lines in this mesh render as tubes. The mesh itself doesn't change",
                );
                ui.gated_ui(unless(next.enable, "Turn on Render Curves first"), |ui| {
                    tube_rows(ui, &mut next);
                });
            });
        });
        // UIC-301: these rows open their own guide page.
        self.help_region(
            rows.response.rect.intersect(ui.clip_rect()),
            "Render Curves",
        );
        // A field drag is one undo step: every change while the button is
        // held folds into the step the press started.
        if ui.input(|i| i.pointer.primary_pressed()) {
            self.fold_serial = self.fold_serial.wrapping_add(1);
        }
        if let Some(edit) = edit_between(&current, &next) {
            let held = ui.input(|i| i.pointer.primary_down());
            let gesture = GESTURE ^ self.fold_serial;
            let previous = if held {
                self.editor.history.undo_fold.replace(gesture)
            } else {
                self.editor.history.undo_fold
            };
            self.run(edit.command(item.id));
            self.editor.history.undo_fold = previous;
        }
    }
}
