//! Dynamic Toolbox (Jason, 2026-12-22, picked "+ New > Dynamic Toolbox"):
//! a toolbox form whose tools follow the selection mode. It starts with
//! one group per mode, each shown only in its mode (`operandi.mode.is`):
//! Vertices, Edges and Polygons hold the shipped Vertex, Edge and Polygon
//! tabs, and Items holds the shipped item tools (`toolbox.items`, Jason,
//! 2026-12-24), which isn't a tab of its own. Materials (Jason, same day)
//! holds `toolbox.materials`; it takes the Polygons group's place in that
//! mode (`command_form::gives_way`). Center and Pivot (#2905, Jason,
//! 2026-12-29) hold `toolbox.center` and `toolbox.pivot`. Each group is an
//! ordinary inline form, so the canvas, the In Mode picker and every edit
//! work on it as on any other; nothing here is special at run time.
//!
//! `operandi.panel.popover panel:form.<id>` opens one just right of the
//! pointer (panel_popover.rs). The shipped one, `toolbox.dynamic`, opens
//! while Space is held (tap_hold.rs) and has no factory key of its own
//! (Jason, 2026-12-27; it was Ctrl+`).
use super::*;

/// The `preset:` word of `operandi.form.new` that makes one.
pub(crate) const PRESET: &str = "dynamic";
/// The shipped Dynamic Toolbox (`assets/forms/toolbox.dynamic.json`),
/// made the same way as a new one (`OPEN_LINE` names it).
#[cfg(test)]
pub(crate) const SHIPPED: &str = "toolbox.dynamic";
/// Opens the shipped Dynamic Toolbox beside the pointer: what holding Space
/// runs, and the Input Map row for a key of the user's own.
pub(crate) const OPEN_LINE: &str = "operandi.panel.popover panel:form.toolbox.dynamic";

/// What a mode group's `showWhen` starts with.
const MODE_LINE: &str = "operandi.mode.is";

/// Each group's name, its mode word and the shipped form it starts with.
const MODES: [(&str, &str, &str); 7] = [
    ("Vertices", "vertex", "toolbox.vertex"),
    ("Edges", "edge", "toolbox.edge"),
    ("Polygons", "polygon", "toolbox.polygon"),
    ("Items", "item", "toolbox.items"),
    ("Materials", "material", "toolbox.materials"),
    ("Center", "center", "toolbox.center"),
    ("Pivot", "pivot", "toolbox.pivot"),
];

/// A new Dynamic Toolbox's controls: one group per selection mode.
pub(crate) fn controls() -> Vec<Control> {
    MODES
        .iter()
        .map(|(label, mode, tools)| {
            let group = Form {
                version: cf::FORM_VERSION,
                id: String::new(),
                label: (*label).to_owned(),
                style: Style::Vertical,
                icons: IconMode::default(),
                icon_size: IconSize::default(),
                exported: false,
                show_when: Some(format!("{MODE_LINE} {mode}")),
                slot: None,
                columns: None,
                workbench: false,
                compact_keys: false,
                controls: vec![Control {
                    form: Some(FormRef::Id((*tools).to_owned())),
                    ..Default::default()
                }],
            };
            Control {
                form: Some(FormRef::Inline(Box::new(group))),
                ..Default::default()
            }
        })
        .collect()
}

/// The mode group a control holds, if it is one.
pub(crate) fn mode_group(c: &Control) -> Option<&Form> {
    match c.form.as_ref()? {
        FormRef::Inline(group) => group
            .show_when
            .as_deref()
            .is_some_and(|l| l.trim_start().starts_with(MODE_LINE))
            .then_some(group.as_ref()),
        FormRef::Id(_) => None,
    }
}

/// Whether `f` is a Dynamic Toolbox: a toolbox form holding groups that
/// show by selection mode.
pub(crate) fn is_dynamic(f: &Form) -> bool {
    !f.workbench && f.style == Style::Vertical && f.controls.iter().any(|c| mode_group(c).is_some())
}

/// `operandi.form.set attr:dynamic` (Jason, 2026-12-24: "turn a form into
/// a dynamic toolbar"). On, the form gets a group per selection mode, each
/// starting with every tool it has now, so nothing goes missing and each
/// mode can then be changed on its own. Off, the tools show in every mode
/// again: groups that still match become one list, others stay as groups.
pub(crate) fn set_dynamic(f: &mut Form, on: bool) -> std::result::Result<(), String> {
    if is_dynamic(f) == on {
        return Ok(());
    }
    if !on {
        let mut kept: Vec<Control> = Vec::new();
        for mut control in std::mem::take(&mut f.controls) {
            if mode_group(&control).is_some()
                && let Some(FormRef::Inline(group)) = &mut control.form
            {
                group.show_when = None;
                let tools = &group.controls;
                let same = |c: &Control| matches!(&c.form, Some(FormRef::Inline(g)) if &g.controls == tools);
                if tools.is_empty() || kept.iter().any(same) {
                    continue;
                }
            }
            kept.push(control);
        }
        // One list for every mode: no group round it.
        if let [
            Control {
                form: Some(FormRef::Inline(group)),
                ..
            },
        ] = kept.as_mut_slice()
        {
            kept = std::mem::take(&mut group.controls);
        }
        f.controls = kept;
        return Ok(());
    }
    if f.style != Style::Vertical {
        return Err("Only a toolbox form (Style: vertical) can be a Dynamic Toolbox".into());
    }
    if f.controls.iter().any(|c| c.property.is_some()) {
        return Err(
            "A Dynamic Toolbox holds buttons only: delete this form's Tool Properties rows first"
                .into(),
        );
    }
    let tools = std::mem::take(&mut f.controls);
    f.controls = controls();
    for control in &mut f.controls {
        if let Some(FormRef::Inline(group)) = &mut control.form {
            group.icons = f.icons;
            group.controls = tools.clone();
        }
    }
    f.workbench = false;
    Ok(())
}

impl Operandi {
    /// The Inspector's Dynamic Toolbox checkbox, beside Customizable
    /// Workbench.
    pub(super) fn form_dynamic_row(&mut self, ui: &mut Ui, form: &Form) {
        if form.style != Style::Vertical {
            return;
        }
        let mut on = is_dynamic(form);
        ui.horizontal(|ui| {
            ui.add_space(100.);
            if ui
                .checkbox(&mut on, "Dynamic Toolbox")
                .on_hover_text(
                    "Its tools follow the selection mode. Each mode starts with the tools it has now; then change them mode by mode.",
                )
                .changed()
            {
                let value = if on { "true" } else { "false" };
                self.form_set(&form.id, None, "dynamic", value);
            }
        });
    }

    /// The Inspector's Use It section (Jason, 2026-12-22: "load it into a
    /// tab on the tool bar OR float it"): add the form as a toolbox tab of
    /// a tool set or take it off, or float it beside the pointer.
    pub(super) fn form_use_section(&mut self, ui: &mut Ui, id: &str) {
        use crate::toolbox::{Category, ToolSet, form_for};
        let built_in = Category::ALL.iter().any(|c| form_for(*c) == id);
        if built_in {
            ui.weak("One of the toolbox's own tabs.");
        } else if self.is_user_tab(id) {
            if ui
                .button("Remove From Toolbox")
                .on_hover_text("Takes the tab off the toolbox; the form stays here")
                .clicked()
            {
                self.execute(&format!(
                    "{} form:{id}",
                    crate::window_layout::toolbox_user_tabs::REMOVE
                ));
            }
        } else {
            ui.menu_button("Add as Toolbox Tab ▸", |ui| {
                ui.weak("Show it as a tab of:");
                for set in ToolSet::ALL {
                    if ui.button(set.label()).clicked() {
                        self.execute(&format!(
                            "{} form:{id} set:{}",
                            crate::window_layout::toolbox_user_tabs::ADD,
                            word(set.label())
                        ));
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text("Adds it after the set's own tabs");
        }
        if ui
            .button("Float It")
            .on_hover_text("Opens it beside the pointer, pinned so it stays")
            .clicked()
        {
            self.float_form(id);
        }
    }

    /// Opens form `id` as a pinned popover beside the pointer.
    pub(crate) fn float_form(&mut self, id: &str) {
        let panel = crate::panel_popover::PopPanel::Form(id.into());
        if !self.panel_popover_open(&panel) {
            self.execute(&panel.line());
        }
        if let Some(open) = self
            .panel_popovers
            .active
            .as_mut()
            .filter(|p| p.panel == panel)
        {
            open.pinned = true;
            open.held = false;
            open.opened_from = None;
        }
    }
}
