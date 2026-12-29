//! The Form Editor's right column (UIC-213, redesign 2026-12-20): the
//! settings of what is selected in the middle, in folding sections
//! (UIC-105..107). A control: Button (label, command with Pick and
//! History, tooltip, icon, shortcut), Look (width, toggle, pop-up; not in
//! menus), When It Shows (level, show only when) and Advanced (the macOS
//! menu key), then move and delete. The form itself: Form (name, group,
//! style), Look, Pie (a pie's key and export), When It Shows and Advanced
//! (the head/tail slot), then Save to File. Text fields set on Enter or
//! when they lose focus (UIC-51); each setting is an `operandi.form.set`
//! line.
use super::canvas::{fit_name, whole_name_tip};
use super::*;
use crate::form::inline_path as ip;
use crate::form::rows;

/// The most of the Inspector's top line the form's name takes, so what
/// follows it still shows.
const TITLE_SHARE: f32 = 0.5;

/// The form a selected control sits in ("Create ›"), at most `share` of
/// the line wide.
fn inspector_title(ui: &mut Ui, title: &str, share: f32) {
    let shown = fit_name(ui, title, ui.available_width() * share - TITLE_ARROW);
    let r = ui.weak(format!("{shown} ›"));
    whole_name_tip(r, title, &shown);
}
/// Room for the " ›" after it.
const TITLE_ARROW: f32 = 16.;

/// The selection modes When It Shows offers: the button and its
/// `operandi.mode.is` word, in the mode bar's order.
const MODES: [(&str, &str); 5] = [
    ("Vertices", "vertex"),
    ("Edges", "edge"),
    ("Polygons", "polygon"),
    ("Items", "item"),
    ("Materials", "material"),
];

/// The command a mode condition runs.
const MODE_LINE: &str = "operandi.mode.is";

/// The modes a condition names, in `MODES` order: `Some(empty)` for no
/// condition, `None` for a condition that isn't (only) a mode check.
pub(super) fn mode_words(when: &str) -> Option<Vec<&'static str>> {
    let when = when.trim();
    if when.is_empty() {
        return Some(Vec::new());
    }
    let rest = when.strip_prefix(MODE_LINE)?;
    let named: Vec<String> = rest
        .split_whitespace()
        .map(str::to_ascii_lowercase)
        .collect();
    if named.is_empty() || named.iter().any(|w| !MODES.iter().any(|(_, m)| m == w)) {
        return None;
    }
    Some(
        MODES
            .iter()
            .map(|(_, m)| *m)
            .filter(|m| named.iter().any(|w| w == m))
            .collect(),
    )
}

/// The condition for `words` (none: no condition).
pub(super) fn mode_line(words: &[&str]) -> String {
    let ordered: Vec<&str> = MODES
        .iter()
        .map(|(_, m)| *m)
        .filter(|m| words.contains(m))
        .collect();
    if ordered.is_empty() {
        String::new()
    } else {
        format!("{MODE_LINE} {}", ordered.join(" "))
    }
}

/// The modes a condition names, as people say them ("Vertices, Edges"),
/// for the canvas's section titles; `None` with no mode condition.
pub(super) fn mode_names(when: &str) -> Option<String> {
    let words = mode_words(when)?;
    if words.is_empty() {
        return None;
    }
    let names: Vec<&str> = MODES
        .iter()
        .filter(|(_, m)| words.contains(m))
        .map(|(label, _)| *label)
        .collect();
    Some(names.join(", "))
}

/// The fold key of a Form Editor section, so its fold is its own and not
/// shared with another panel's section of the same name.
fn key(name: &str) -> String {
    format!("Form Editor/{name}")
}

impl Operandi {
    /// The right column for the current selection.
    pub(super) fn form_editor_inspector(&mut self, ui: &mut Ui) {
        let Some((id, index)) = self.form_editor.selected.clone() else {
            ui.weak("Select a form on the left, then a control in the middle.");
            self.tool_bar_looks(ui);
            return;
        };
        let Some(form) = self.form_at(&id) else {
            self.form_editor.selected = None;
            return;
        };
        let title = super::canvas::form_title(&form);
        match index.and_then(|i| form.controls.get(i).cloned().map(|c| (i, c))) {
            Some((i, _)) if form.style == Style::Pie => {
                inspector_title(ui, &title, 1.);
                self.pie_slot_editor(ui, &form, i);
            }
            Some((i, c)) => {
                ui.horizontal(|ui| {
                    inspector_title(ui, &title, TITLE_SHARE);
                    // Cut short with …: a long command would push the
                    // whole Inspector wider than its column (#2777).
                    let name = RichText::new(control_name(&c)).strong();
                    ui.add(egui::Label::new(name).truncate());
                });
                self.inspect_control(ui, &form, i, &c);
            }
            None if index.is_some() && form.style == Style::Pie => {
                // An empty pie slot past the stored controls.
                let i = index.unwrap_or_default();
                inspector_title(ui, &title, 1.);
                self.pie_slot_editor(ui, &form, i);
            }
            None => {
                ui.horizontal(|ui| {
                    let width = ui.available_width() * TITLE_SHARE;
                    let shown = fit_name(ui, &title, width);
                    let r = ui.label(RichText::new(&shown).strong());
                    whole_name_tip(r, &title, &shown);
                    ui.add(egui::Label::new(RichText::new(&id).weak()).truncate());
                });
                self.inspect_form(ui, &form);
            }
        }
    }

    /// A control's sections, then Move Up / Move Down / Delete.
    fn inspect_control(&mut self, ui: &mut Ui, form: &Form, i: usize, c: &Control) {
        let id = form.id.as_str();
        let menu = form.style == Style::Menu;
        let section = if c.command.is_some() {
            "Button"
        } else if let Some(FormRef::Inline(inner)) = &c.form {
            crate::workbench::inline_kind(inner.style)
        } else if c.form.is_some() {
            "Sub-form"
        } else if c.divider.is_some() {
            "Divider"
        } else if c.list.is_some() {
            "Live List"
        } else {
            "Control"
        };
        rows::section_keyed(ui, &key("Control"), section, false, |ui| {
            self.inspect_control_main(ui, form, i, c);
        });
        if c.command.is_some() && !menu {
            rows::section_keyed(ui, &key("Look"), "Look", false, |ui| {
                self.form_segmented(
                    ui,
                    "Width",
                    id,
                    Some(i),
                    "width",
                    c.width.label(),
                    &["Normal", "Wide", "Full Width"],
                );
                self.form_segmented(
                    ui,
                    "Toggle",
                    id,
                    Some(i),
                    "toggle",
                    c.toggle.label(),
                    &["Default", "Checkbox", "Toggle Button"],
                );
                self.form_segmented(
                    ui,
                    "Pop-up",
                    id,
                    Some(i),
                    "popup",
                    c.popup.label(),
                    &["Default", "Pop-up", "Buttons"],
                );
            });
        }
        rows::section_keyed(ui, &key("When"), "When It Shows", false, |ui| {
            let level = crate::workbench::level_label(c.level);
            self.form_segmented(
                ui,
                "Level",
                id,
                Some(i),
                "level",
                level,
                &["Basic", "Standard", "Advanced"],
            );
            if c.divider.is_some() {
                let when = c.show_when.as_deref().unwrap_or_default();
                self.when_picker(ui, id, Some(i), when);
            }
            // A row or button stack: its own condition (it is a form).
            if let Some(FormRef::Inline(inner)) = &c.form {
                let when = inner.show_when.as_deref().unwrap_or_default();
                self.when_picker(ui, &ip::child(id, i), None, when);
            }
        });
        if c.command.is_some() && menu {
            rows::section_keyed(ui, &key("Advanced"), "Advanced", true, |ui| {
                // Menus as forms: the macOS menu bar's own key ("s" is Cmd+S).
                let key_eq = c.key_equivalent.as_deref().unwrap_or_default();
                self.form_text_field(ui, "Key Equivalent", id, Some(i), "keyEquivalent", key_eq);
            });
        }
        ui.add_space(8.);
        ui.horizontal(|ui| {
            let last = form.controls.len().saturating_sub(1);
            if ui
                .gated((i == 0).then_some("Already first"), Button::new("↑"))
                .on_hover_text("Move up")
                .clicked()
            {
                self.execute(&format!(
                    "operandi.form.move from:{i} to:{} form:{id}",
                    i - 1
                ));
            }
            if ui
                .gated((i >= last).then_some("Already last"), Button::new("↓"))
                .on_hover_text("Move down")
                .clicked()
            {
                self.execute(&format!(
                    "operandi.form.move from:{i} to:{} form:{id}",
                    i + 1
                ));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Delete").clicked() {
                    self.execute(&format!("operandi.form.delete index:{i} form:{id}"));
                }
            });
        });
    }

    /// A control's first section: what it is and runs.
    fn inspect_control_main(&mut self, ui: &mut Ui, form: &Form, i: usize, c: &Control) {
        let id = form.id.as_str();
        let label_word = if c.divider.is_some() {
            "Title"
        } else {
            "Label"
        };
        let row =
            matches!(&c.form, Some(FormRef::Inline(inner)) if inner.style == Style::Horizontal);
        if c.list.is_none() && !row {
            self.form_text_field(ui, label_word, id, Some(i), "label", &c.label);
        }
        if let Some(line) = &c.command {
            self.form_command_field(ui, "Command", id, Some(i), "command", line);
            // Pick and History beside the line (UIC-212, UIC-160).
            self.command_sources(ui, id, i, |line| {
                format!(
                    "operandi.form.set attr:command value:{} index:{i} form:{id}",
                    word(line)
                )
            });
            self.form_text_field(ui, "Tooltip", id, Some(i), "tooltip", &c.tooltip);
            // UIC-314: built-in icon, custom file, or none.
            self.icon_picker(ui, id, i, c);
            self.form_key_row(ui, id, i, line);
            // Not a key: which command's key the button shows (batch 6).
            let shortcut = c.shortcut.as_deref().unwrap_or_default();
            self.form_text_field(ui, "Shows Key Of", id, Some(i), "shortcut", shortcut);
        }
        if let Some(FormRef::Id(sub)) = &c.form {
            let name = self
                .forms
                .get(sub)
                .map(super::canvas::form_title)
                .unwrap_or_else(|| sub.clone());
            ui.horizontal(|ui| {
                ui.add_sized([96., 18.], egui::Label::new("Opens"));
                if ui
                    .add(Button::new(format!("{name} →")).truncate())
                    .on_hover_text(format!("{name} · {sub}"))
                    .clicked()
                {
                    self.form_editor.selected = Some((sub.clone(), None));
                }
            });
            self.form_link_note(ui, id, i, sub);
        }
        if let Some(FormRef::Inline(inner)) = &c.form {
            let address = ip::child(id, i);
            self.inspect_contents(ui, &address, inner);
            let icons = json_word(&inner.icons);
            self.form_choice(
                ui,
                "Icons",
                &address,
                None,
                "icons",
                &icons,
                &["icon", "text", "both"],
            );
        }
        if c.divider.is_some() {
            ui.weak("A divider with a title starts a section that folds; leave the title empty for a plain line.");
        }
        if let Some(source) = &c.list {
            ui.weak(format!(
                "Filled while the app runs from {}; move or delete it as one item.",
                crate::menu_forms::list_title(source)
            ));
        }
    }

    /// The form's own sections, then Save to File.
    fn inspect_form(&mut self, ui: &mut Ui, form: &Form) {
        let id = form.id.clone();
        if ip::is_inline(&id) {
            self.inspect_inline_form(ui, form);
            return;
        }
        rows::section_keyed(ui, &key("Form"), "Form", false, |ui| {
            self.form_text_field(ui, "Name", &id, None, "label", &form.label);
            let group = self.form_group(&id);
            let mut groups: Vec<String> = self.form_tree().into_iter().map(|(g, _)| g).collect();
            if !groups.contains(&group) {
                groups.push(group.clone());
            }
            let choices: Vec<&str> = groups.iter().map(String::as_str).collect();
            self.form_choice(ui, "Group", &id, None, "group", &group, &choices);
            let style = json_word(&form.style);
            let styles = [
                "vertical",
                "horizontal",
                "sheet",
                "menu",
                "flyout",
                "hold",
                "pie",
            ];
            self.form_choice(ui, "Style", &id, None, "style", &style, &styles);
        });
        if form.style == Style::Pie {
            rows::section_keyed(ui, &key("Pie"), "Pie", false, |ui| {
                self.pie_form_tools(ui, form)
            });
        } else {
            rows::section_keyed(ui, &key("FormLook"), "Look", false, |ui| {
                self.inspect_form_look(ui, form)
            });
        }
        rows::section_keyed(ui, &key("FormWhen"), "When It Shows", false, |ui| {
            let when = form.show_when.as_deref().unwrap_or_default();
            self.when_picker(ui, &id, None, when);
        });
        // A toolbox-shaped form can be a tab or float (form_editor_dynamic.rs).
        if matches!(form.style, Style::Vertical | Style::Sheet) {
            rows::section_keyed(ui, &key("FormUse"), "Use It", false, |ui| {
                self.form_use_section(ui, &id)
            });
        }
        rows::section_keyed(ui, &key("FormAdvanced"), "Advanced", true, |ui| {
            // UIC-214: the head/tail slot.
            let slot = form.slot.clone();
            let target = slot.as_ref().map(|s| s.form.as_str()).unwrap_or_default();
            self.form_text_field(ui, "Slot In Form", &id, None, "slot", target);
            if let Some(s) = &slot {
                let at = if s.at == End::Head { "head" } else { "tail" };
                self.form_choice(ui, "Slot At", &id, None, "slotAt", at, &["head", "tail"]);
                self.form_text_field(ui, "Slot Sort", &id, None, "slotSort", &s.sort.to_string());
            }
        });
        ui.add_space(8.);
        if ui
            .button("Save Form to File…")
            .on_hover_text("Saves the form to its own file")
            .clicked()
        {
            self.execute(&format!("operandi.form.export form:{id}"));
        }
    }

    /// A row or button stack written inside another form: its buttons, how
    /// it looks and when it shows. It has no group, slot or file of its
    /// own; those are its outer form's.
    fn inspect_inline_form(&mut self, ui: &mut Ui, form: &Form) {
        let id = form.id.clone();
        let kind = crate::workbench::inline_kind(form.style);
        rows::section_keyed(ui, &key("Inline"), kind, false, |ui| {
            ui.weak(format!(
                "Written inside {}; it has no file of its own.",
                ip::root(&id)
            ));
            self.inspect_contents(ui, &id, form);
            let style = json_word(&form.style);
            self.form_choice(
                ui,
                "Style",
                &id,
                None,
                "style",
                &style,
                &["horizontal", "vertical", "hold", "flyout", "menu"],
            );
        });
        rows::section_keyed(ui, &key("FormLook"), "Look", false, |ui| {
            let icons = json_word(&form.icons);
            self.form_choice(
                ui,
                "Icons",
                &id,
                None,
                "icons",
                &icons,
                &["icon", "text", "both"],
            );
            let columns = form.columns.map(|c| c.to_string()).unwrap_or_default();
            self.form_text_field(ui, "Columns", &id, None, "columns", &columns);
        });
        rows::section_keyed(ui, &key("FormWhen"), "When It Shows", false, |ui| {
            let when = form.show_when.as_deref().unwrap_or_default();
            self.when_picker(ui, &id, None, when);
        });
        if let Some((outer, place)) = ip::parent(&id) {
            ui.add_space(8.);
            let (outer, place) = (outer.to_owned(), place);
            ui.horizontal(|ui| {
                if ui
                    .button(format!("Select the whole {}", kind.to_lowercase()))
                    .on_hover_text("To move or delete it")
                    .clicked()
                {
                    self.form_editor.selected = Some((outer.clone(), Some(place)));
                }
            });
        }
    }

    /// What's inside a row or button stack at `address`: each button, a
    /// click selecting it, and Open for the whole thing.
    fn inspect_contents(&mut self, ui: &mut Ui, address: &str, inner: &Form) {
        ui.horizontal(|ui| {
            ui.add_sized([96., 18.], egui::Label::new("Inside"));
            if inner.controls.is_empty() {
                ui.weak("Nothing yet");
            }
        });
        for (j, c) in inner.controls.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.add_space(100.);
                let on = self.form_editor.selected.as_ref() == Some(&(address.to_owned(), Some(j)));
                if ui
                    .add(Button::selectable(on, control_name(c)).truncate())
                    .on_hover_text("Select it to change it")
                    .clicked()
                {
                    self.form_editor.selected = Some((address.to_owned(), Some(j)));
                }
            });
        }
        let opens_alone = inner.style != Style::Horizontal;
        if opens_alone {
            ui.horizontal(|ui| {
                ui.add_space(100.);
                if ui
                    .button("Open")
                    .on_hover_text(
                        "Shows it on its own in the middle, to add, move or remove buttons",
                    )
                    .clicked()
                {
                    self.form_editor.selected = Some((address.to_owned(), None));
                }
            });
        }
    }

    /// When It Shows' condition (LAY-85): selection-mode buttons, lit for
    /// the modes it shows in (none lit: every mode), which write an
    /// `operandi.mode.is` line, and the line itself for any other
    /// condition (Jason, 2026-12-22: picking a mode beats typing one).
    fn when_picker(&mut self, ui: &mut Ui, form: &str, index: Option<usize>, current: &str) {
        let modes = mode_words(current);
        let mut picked: Option<Vec<&str>> = None;
        ui.horizontal_wrapped(|ui| {
            ui.add_sized([96., 18.], egui::Label::new("In Mode"));
            let any = modes.as_ref().is_some_and(Vec::is_empty);
            if ui
                .add(crate::theme::lit::button(Button::new("Any"), any))
                .on_hover_text("Shows in every selection mode")
                .clicked()
            {
                picked = Some(Vec::new());
            }
            for (label, word) in MODES {
                let on = modes.as_ref().is_some_and(|m| m.contains(&word));
                if ui
                    .add(crate::theme::lit::button(Button::new(label), on))
                    .on_hover_text(format!(
                        "Shows while the selection mode is {label}; light several to show in each"
                    ))
                    .clicked()
                {
                    let mut now = modes.clone().unwrap_or_default();
                    if on {
                        now.retain(|w| *w != word);
                    } else {
                        now.push(word);
                    }
                    picked = Some(now);
                }
            }
        });
        if let Some(words) = picked {
            self.form_set(form, index, "showWhen", &mode_line(&words));
        }
        // The raw condition only when the buttons can't say it (Jason,
        // 2026-12-22: the same setting twice read like code); otherwise
        // it waits under Advanced Condition.
        if modes.is_none() {
            ui.horizontal(|ui| {
                ui.add_space(100.);
                ui.weak("Shows by the condition below; a mode button replaces it.");
            });
            self.form_command_field(ui, "Condition", form, index, "showWhen", current);
        } else {
            let salt = ("form-when-advanced", form.to_owned(), index);
            egui::CollapsingHeader::new(RichText::new("Advanced Condition").weak())
                .id_salt(salt)
                .default_open(false)
                .show(ui, |ui| {
                    ui.weak("Any command line: it shows while that command can run.");
                    self.form_command_field(ui, "Condition", form, index, "showWhen", current);
                });
        }
    }

    /// A form's Look: icons, icon size, columns, workbench and keys.
    fn inspect_form_look(&mut self, ui: &mut Ui, form: &Form) {
        let id = form.id.clone();
        let icons = json_word(&form.icons);
        self.form_choice(
            ui,
            "Icons",
            &id,
            None,
            "icons",
            &icons,
            &["icon", "text", "both"],
        );
        let size = json_word(&form.icon_size);
        self.form_choice(
            ui,
            "Icon Size",
            &id,
            None,
            "iconSize",
            &size,
            &["small", "normal", "large"],
        );
        let columns = form.columns.map(|c| c.to_string()).unwrap_or_default();
        self.form_text_field(ui, "Columns", &id, None, "columns", &columns);
        // LAY-Q53: the Customizable Workbench setting.
        let mut workbench = form.workbench;
        ui.horizontal(|ui| {
            ui.add_space(100.);
            if ui
                .checkbox(&mut workbench, "Customizable Workbench")
                .changed()
            {
                self.form_set(
                    &id,
                    None,
                    "workbench",
                    if workbench { "true" } else { "false" },
                );
            }
        });
        self.form_dynamic_row(ui, form);
        // Jason, 2026-11-29: keys on the Compact tool bar's buttons.
        let mut keys = form.compact_keys;
        ui.horizontal(|ui| {
            ui.add_space(100.);
            if ui
                .checkbox(&mut keys, "Keys in Compact")
                .on_hover_text("Shows each button's key in the Compact tool bar")
                .changed()
            {
                self.form_set(
                    &id,
                    None,
                    "compactKeys",
                    if keys { "true" } else { "false" },
                );
            }
        });
        // The tool bar's own look, with its tab forms (the maintainer,
        // 2026-11-30).
        if id.starts_with("toolbox.") {
            self.tool_bar_looks(ui);
        }
    }

    /// A row of buttons for a short choice, the current one lit; picking
    /// another sets it.
    #[allow(clippy::too_many_arguments)]
    fn form_segmented(
        &mut self,
        ui: &mut Ui,
        label: &str,
        form: &str,
        index: Option<usize>,
        attr: &str,
        current: &str,
        choices: &[&str],
    ) {
        ui.horizontal(|ui| {
            ui.add_sized([96., 18.], egui::Label::new(label));
            let mut picked = None;
            for c in choices {
                if ui
                    .add(crate::theme::lit::button(Button::new(*c), *c == current))
                    .clicked()
                {
                    picked = Some(*c);
                }
            }
            if let Some(c) = picked
                && c != current
            {
                self.form_set(form, index, attr, c);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{mode_line, mode_names, mode_words};

    #[test]
    fn mode_conditions_read_and_write_as_buttons() {
        assert_eq!(mode_words(""), Some(vec![]), "no condition: Any");
        assert_eq!(
            mode_words("operandi.mode.is polygon vertex"),
            Some(vec!["vertex", "polygon"]),
            "in the mode bar's order"
        );
        assert_eq!(
            mode_words("operandi.mode.is center"),
            None,
            "not one of the five"
        );
        assert_eq!(mode_words("Drop Weld"), None, "another condition");
        assert_eq!(
            mode_line(&["edge", "vertex"]),
            "operandi.mode.is vertex edge"
        );
        assert_eq!(mode_line(&[]), "", "none lit clears it");
        assert_eq!(
            mode_names("operandi.mode.is item edge polygon").as_deref(),
            Some("Edges, Polygons, Items")
        );
        assert_eq!(mode_names(""), None);
    }
}
