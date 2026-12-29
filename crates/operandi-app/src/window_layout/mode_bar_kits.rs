//! The slot at the end of the mode bar's buttons: the form `bar.mode`,
//! shipped empty, which kits (and people, in the Form Editor) add buttons
//! to (docs/KITS.md "Forms and keys"; UIC-214). It comes after all of
//! Operandi's own buttons, so it is the first to go into the "»" menu
//! (UIC-323). With nothing in it the
//! bar has no trace of it.
use crate::form::command_form::{self as cf, Control, IconMode, Item};
use crate::unavailable::Gate;
use crate::*;

/// The slot's form.
pub(crate) const MODE_BAR_FORM: &str = "bar.mode";

/// A picture file's size on the bar: that of the bar's icons (UIC-323).
const PICTURE: f32 = 20.;

impl Operandi {
    fn mode_bar_items(&self) -> Vec<Item> {
        let shows = |item: &Item| match item {
            Item::Button(..) | Item::Menu { .. } | Item::Hold { .. } | Item::Flyout { .. } => true,
            Item::Row(controls, ..) => !controls.is_empty(),
            _ => false,
        };
        let items = cf::plan(&self.forms, MODE_BAR_FORM, self.form_level(), &|l| {
            self.line_enabled(l)
        });
        if items.iter().any(shows) {
            items
        } else {
            Vec::new()
        }
    }

    /// Whether the slot has a button to show.
    pub(crate) fn mode_bar_has_kits(&self) -> bool {
        // Nothing to plan is the usual case, on every frame.
        let empty = self
            .forms
            .get(MODE_BAR_FORM)
            .is_none_or(|f| f.controls.is_empty())
            && [cf::End::Head, cf::End::Tail]
                .iter()
                .all(|&at| self.forms.slotted(MODE_BAR_FORM, at).is_empty());
        !empty && !self.mode_bar_items().is_empty()
    }

    /// Draws the slot's buttons.
    pub(crate) fn mode_bar_kits(&mut self, ui: &mut Ui) {
        let mut drawn = false;
        for item in self.mode_bar_items() {
            match item {
                Item::Button(control, icons) => self.mode_bar_form_button(ui, &control, icons),
                Item::Row(controls, icons, _) => {
                    for control in &controls {
                        match &control.form {
                            Some(cf::FormRef::Inline(stack)) => {
                                self.mode_bar_form_menu(ui, &control.label, &stack.controls);
                            }
                            _ => self.mode_bar_form_button(ui, control, icons),
                        }
                    }
                }
                Item::Menu {
                    label, controls, ..
                } => self.mode_bar_form_menu(ui, &label, &controls),
                Item::Hold { controls, .. } | Item::Flyout { controls, .. } => {
                    self.mode_bar_form_menu(ui, "", &controls);
                }
                Item::Separator if drawn => {
                    ui.separator();
                    continue;
                }
                // Headings, gaps and fields have no place in one row.
                _ => continue,
            }
            drawn = true;
        }
    }

    /// One button, showing what the form's `icons` says: icon, name or
    /// both (the usual). `noLabel` leaves the name to the tooltip. In the
    /// bar's "»" menu, a column, every button has its name.
    fn mode_bar_form_button(&mut self, ui: &mut Ui, control: &Control, icons: IconMode) {
        let Some(line) = control.command.as_deref() else {
            return;
        };
        let state = self.line_state(line);
        let known = state.is_some();
        let state = state.unwrap_or_default();
        let why = if known {
            state.unavailable.clone()
        } else {
            // UIC-221.
            Some(format!("Unknown command {line}"))
        };
        let picture = self.control_picture(ui.ctx(), control, None);
        let label = if control.label.is_empty() {
            crate::ui_text::command_title(line)
        } else {
            control.label.clone()
        };
        let icon = crate::toolbox_form::control_icon(control, line);
        let has_icon = picture.is_some() || icon.is_some();
        let in_menu = ui.layout().is_vertical();
        let text = match icons {
            _ if in_menu => label.clone(),
            IconMode::Icon if has_icon => String::new(),
            _ if has_icon && control.no_label => String::new(),
            _ => label.clone(),
        };
        let button = match (picture, icon) {
            _ if icons == IconMode::Text => text_button(&text),
            (Some(texture), _) => {
                let image = egui::Image::new((texture, vec2(PICTURE, PICTURE)));
                let button = if text.is_empty() {
                    Button::new(image)
                } else {
                    let text = RichText::new(text).size(icons::MODE_BAR_LABEL_SIZE);
                    Button::new((image, text))
                };
                button.small().min_size(vec2(0., MODE_BAR_BUTTON_HEIGHT))
            }
            (None, Some(icon)) => icons::mode_bar_button(ui, icon, text),
            (None, None) => text_button(&text),
        };
        let response = ui.gated(why.as_deref(), crate::theme::lit::button(button, state.on));
        // An icon alone still has a name for a screen reader.
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, why.is_none(), &label)
        });
        self.form_rects.insert(line.to_owned(), response.rect);
        if response.clicked() {
            self.run_form_line(ui, control, line);
        }
        if let Some(tip) = self.form_button_tooltip(control, line) {
            response.on_hover_text(tip);
        }
    }

    /// A pop-up of `controls` under one button.
    fn mode_bar_form_menu(&mut self, ui: &mut Ui, label: &str, controls: &[Control]) {
        let label = match controls.first() {
            Some(first) if label.is_empty() => first.label.clone(),
            _ => label.to_owned(),
        };
        let button = text_button(&format!("{label} ▾"));
        let response = ui.add(button);
        self.form_rects
            .insert(format!("menu:{label}"), response.rect);
        egui::Popup::menu(&response).show(|ui| {
            for control in controls {
                let Some(line) = control.command.as_deref() else {
                    continue;
                };
                let name = if control.label.is_empty() {
                    crate::ui_text::command_title(line)
                } else {
                    control.label.clone()
                };
                let state = self.line_state(line);
                let why = match &state {
                    Some(s) => s.unavailable.as_deref(),
                    None => Some("Unknown command"),
                };
                let on = state.as_ref().is_some_and(|s| s.on);
                let text = format!("{name}{}", self.shortcut(line));
                let item = ui.gated(why, Button::selectable(on, text));
                self.form_rects.insert(line.to_owned(), item.rect);
                if item.clicked() {
                    self.run_form_line(ui, control, line);
                    ui.close();
                }
                if let Some(tip) = self.form_button_tooltip(control, line) {
                    item.on_hover_text(tip);
                }
            }
        });
    }
}

/// The bar's button height, as `icons::mode_bar_button` has it.
const MODE_BAR_BUTTON_HEIGHT: f32 = 22.;

fn text_button(text: &str) -> Button<'static> {
    Button::new(RichText::new(text).size(icons::MODE_BAR_LABEL_SIZE))
        .small()
        .min_size(vec2(0., MODE_BAR_BUTTON_HEIGHT))
}
