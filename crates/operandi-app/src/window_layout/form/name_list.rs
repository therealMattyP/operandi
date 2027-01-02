//! The ▾ beside a words field that lists names already in use, so a name
//! can be picked instead of typed (UIC-91): dialogs, Properties rows and
//! Tool Properties.
use super::widgets::{FILTER_FROM, paint_down};
use crate::controls::field_edit;
use eframe::egui::{Color32, Rect};
use eframe::egui::{
    Id, Popup, PopupCloseBehavior, RectAlign, Response, ScrollArea, Sense, Ui, WidgetInfo,
    WidgetType,
};
use std::sync::Arc;

const TIP: &str = "Existing names";
/// How tall the list gets before it scrolls, points.
const LIST_HEIGHT: f32 = 320.;

/// An open list: its names, read once when it opens (a huge scene has many
/// items to ask), and what is typed in its filter.
#[derive(Clone, Default)]
struct OpenList {
    names: Arc<[String]>,
    filter: String,
}

/// Draws the ▾ in `rect`, and its list `width` wide while open. Returns the
/// ▾'s response and the name that was picked.
pub(crate) fn show(
    ui: &mut Ui,
    rect: Rect,
    id: Id,
    (current, width, ink): (&str, f32, Color32),
    names: impl FnOnce() -> Vec<String>,
) -> (Response, Option<String>) {
    let arrow = ui.interact(rect, id, Sense::click()).on_hover_text(TIP);
    let enabled = ui.is_enabled();
    arrow.widget_info(|| WidgetInfo::labeled(WidgetType::ComboBox, enabled, TIP));
    paint_down(ui, rect.center(), ink);
    let state = id.with("open-list");
    let shown = Popup::menu(&arrow)
        .width(width)
        .align(RectAlign::BOTTOM_END)
        // A click in the filter must not close the list; a pick does.
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_min_width(width - 8.);
            let opened = ui.data(|d| d.get_temp::<OpenList>(state));
            let mut list = opened.unwrap_or_else(|| OpenList {
                names: names().into(),
                filter: String::new(),
            });
            let picked = entries(ui, &mut list, current);
            ui.data_mut(|d| d.insert_temp(state, list));
            if picked.is_some() {
                ui.close();
            }
            picked
        });
    let picked = shown.and_then(|list| list.inner);
    if picked.is_some() || !Popup::is_id_open(ui.ctx(), Popup::default_response_id(&arrow)) {
        ui.data_mut(|d| d.remove::<OpenList>(state));
    }
    (arrow, picked)
}

/// The filter (on a long list, UIC-42) and the names.
fn entries(ui: &mut Ui, list: &mut OpenList, current: &str) -> Option<String> {
    if list.names.len() > FILTER_FROM {
        let edit = ui.add(
            field_edit::singleline(&mut list.filter)
                .hint_text("Filter")
                .desired_width(f32::INFINITY),
        );
        crate::numeric_tab::register(ui, &edit, Some(&list.filter));
        if edit.gained_focus() || !edit.has_focus() && list.filter.is_empty() {
            edit.request_focus();
        }
    }
    let needle = list.filter.to_lowercase();
    let mut matches = list
        .names
        .iter()
        .filter(|name| name.to_lowercase().contains(&needle))
        .peekable();
    if matches.peek().is_none() {
        ui.weak("No matches");
    }
    let mut picked = None;
    ScrollArea::vertical()
        .max_height(LIST_HEIGHT)
        .show(ui, |ui| {
            for name in matches {
                if ui.selectable_label(name == current, name).clicked() {
                    picked = Some(name.clone());
                }
            }
        });
    picked
}
