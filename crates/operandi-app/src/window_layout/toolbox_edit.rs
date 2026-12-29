//! The panel a workbench is edited in, and editing a Dynamic Toolbox the
//! same way (Jason, 2026-12-24; UIC-212).
//!
//! Edit Workbench opens the workbench in a pinned popover beside the tool
//! bar, which goes back to its tools, so there is something to pick from.
//! While picking, a tab or a tool set opens instead of being added.
//!
//! The pencil in a Dynamic Toolbox's title strip turns its popover into the
//! workbench's edit rows for the selection mode's group: Pick to Add,
//! drag to reorder, right-click for an item's properties.
//!
//! A new Dynamic Toolbox links the toolbox's own Vertex, Edge and Polygon
//! tabs. An edit here never reaches those: the first one swaps the
//! group's links for copies of what they hold ([`Operandi::own_group`]),
//! then changes the copy. Until then the group follows the shipped tabs.
//!
//! The edits are the `operandi.workbench.*` commands (workbench.rs). Given
//! the toolbox's id they act on the group showing now; the rows name
//! theirs by address (`toolbox.dynamic#1`, form/inline_path.rs).
use crate::form::command_form::gives_way;
use crate::form::command_form::{Control, End, Form, FormRef, IconMode, Style, Width};
use crate::form::inline_path as ip;
use crate::form_editor::dynamic::{is_dynamic, mode_group};
use crate::panel_popover::PopPanel;
use crate::toolbox::{Category, ToolSet};
use crate::window_layout::toolbox_columns::MAX_COLUMN;
use crate::workbench::{TOOLBOX_WORKBENCH, TOP_WORKBENCH, control_name};
use crate::*;

/// The panel an edited workbench opens in sits this far inside the views'
/// top-left corner, next to the tool bar.
const BESIDE_TOOL_BAR: Vec2 = vec2(8., 8.);
/// Lines that only bring up other tools: Pick to Add runs them, and
/// their right-click menu adds the button itself.
const OPENERS: [&str; 3] = [
    "operandi.panel.popover",
    "operandi.toolbox.set",
    "operandi.toolbox.tab",
];

/// What the title strip's pencil is called in `toolbox_rects`.
pub(crate) const EDIT_PENCIL: &str = "Edit pencil";
/// The right-click entry that adds an opening button while picking.
pub(crate) const ADD_THIS: &str = "Add This Button";

/// Whether `line` only brings up a tab, a tool set or a panel.
pub(crate) fn opens_tools(line: &str) -> bool {
    line.split_whitespace()
        .next()
        .is_some_and(|verb| OPENERS.iter().any(|o| verb.eq_ignore_ascii_case(o)))
}

impl Operandi {
    /// While Pick to Add is on, a click on a button that opens tools opens
    /// them, so its right-click menu adds the button itself.
    pub(crate) fn pick_opener_menu(&mut self, response: &Response, line: &str) {
        if !self.workbench.picking || !opens_tools(line) {
            return;
        }
        let mut add = false;
        response.context_menu(|ui| {
            if ui
                .button(ADD_THIS)
                .on_hover_text("Add the button itself; a click opens what it holds")
                .clicked()
            {
                add = true;
                ui.close();
            }
        });
        if add {
            self.workbench_pick_line(line);
        }
    }

    /// Whether `id` is a Dynamic Toolbox: a toolbox form holding groups
    /// that show by selection mode.
    pub(crate) fn is_mode_toolbox(&self, id: &str) -> bool {
        self.forms.get(id).is_some_and(is_dynamic)
    }

    /// The addresses of the groups of `id` that show in this mode.
    fn shown_groups(&self, id: &str) -> Vec<String> {
        let Some(form) = self.forms.get(id) else {
            return Vec::new();
        };
        form.controls
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                mode_group(c).is_some_and(|g| {
                    g.show_when.as_deref().is_some_and(|l| self.line_enabled(l))
                        && !gives_way(form, g, &|l| self.line_enabled(l))
                })
            })
            .map(|(i, _)| ip::child(id, i))
            .collect()
    }

    /// The group a workbench command on `id` changes: `id` itself when it
    /// is a group's address, else the first one showing. `None` when `id`
    /// isn't a Dynamic Toolbox's.
    pub(crate) fn edited_group(&self, id: &str) -> Option<std::result::Result<String, String>> {
        if !self.is_mode_toolbox(ip::root(id)) {
            return None;
        }
        if ip::is_inline(id) {
            return Some(Ok(id.to_owned()));
        }
        Some(
            self.shown_groups(id)
                .into_iter()
                .next()
                .ok_or_else(|| "This toolbox has no group for the current selection mode".into()),
        )
    }

    /// The group at address `id` with its links to other forms replaced
    /// by copies of what they hold, so a change stays in this toolbox. A
    /// plain vertical form's controls join the group one by one; any other
    /// form is copied whole. Forms a kit adds to a linked one (UIC-214)
    /// stay links.
    pub(crate) fn own_group(&self, id: &str) -> Option<Form> {
        let (root, places) = ip::split(id)?;
        if places.len() != 1 {
            return None;
        }
        let mut group = mode_group(self.forms.get(root)?.controls.get(places[0])?)?.clone();
        let link = |f: &Form| Control {
            form: Some(FormRef::Id(f.id.clone())),
            ..Default::default()
        };
        let mut own = Vec::with_capacity(group.controls.len());
        for control in std::mem::take(&mut group.controls) {
            let Some(FormRef::Id(linked)) = &control.form else {
                own.push(control);
                continue;
            };
            let Some(form) = self.forms.get(linked).filter(|f| f.slot.is_none()) else {
                own.push(control);
                continue;
            };
            own.extend(self.forms.slotted(linked, End::Head).into_iter().map(link));
            let plain = form.style == Style::Vertical
                && form.show_when.is_none()
                && form.icons == IconMode::default();
            if plain {
                own.extend(form.controls.iter().cloned());
            } else {
                let mut copy = form.clone();
                copy.id = String::new();
                copy.exported = false;
                own.push(Control {
                    form: Some(FormRef::Inline(Box::new(copy))),
                    ..control.clone()
                });
            }
            own.extend(self.forms.slotted(linked, End::Tail).into_iter().map(link));
        }
        group.controls = own;
        Some(group)
    }

    /// `control` as a Dynamic Toolbox holds it: buttons there always run
    /// the full width, and only a workbench draws Tool Properties rows.
    pub(crate) fn fit_mode_toolbox(control: &mut Control) -> std::result::Result<(), String> {
        if control.property.is_some() {
            return Err(
                "A Dynamic Toolbox holds buttons only; Tool Properties rows go on the Workbench tab"
                    .into(),
            );
        }
        control.width = Width::Normal;
        Ok(())
    }

    /// Whether `id`'s popover has the edit pencil: a workbench or a
    /// Dynamic Toolbox.
    pub(crate) fn edits_in_place(&self, id: &str) -> bool {
        self.forms.get(id).is_some_and(|f| f.workbench) || self.is_mode_toolbox(id)
    }

    /// Edit was turned on for `id`: it shows in its own pinned panel, which
    /// stays while the user clicks tools elsewhere (UIC-185). The Workbench
    /// leaves the tool bar for it, so the tools to pick from are there
    /// (Jason, 2026-12-24).
    pub(crate) fn pop_out_edited(&mut self, id: &str) {
        let panel = PopPanel::Form(id.into());
        self.workbench.popped = !self.panel_popover_open(&panel);
        self.float_form(id);
        if self.workbench.popped
            && let Some(open) = self.panel_popovers.active.as_mut()
        {
            // Beside the tool bar, not over it.
            open.at = Some(self.viewport_rect.min + BESIDE_TOOL_BAR);
        }
        if id == TOOLBOX_WORKBENCH {
            self.workbench.tab_shown = true;
        }
        if self.layouts.tool_set == ToolSet::Workbench {
            let (set, tab) = self
                .workbench
                .tools_shown
                .unwrap_or((ToolSet::Model, Category::Create));
            self.select_tool_set(set);
            self.category = tab;
        }
    }

    /// Editing ends: the panel Edit opened closes, and the Workbench shows
    /// in the tool bar again, with what was added.
    pub(crate) fn stop_workbench_edit(&mut self) {
        self.workbench.picking = false;
        self.workbench.end_drag();
        let Some(id) = self.workbench.editing.take() else {
            return;
        };
        if !std::mem::take(&mut self.workbench.popped) {
            return;
        }
        let panel = PopPanel::Form(id.as_str().into());
        if self.panel_popover_open(&panel) {
            self.toggle_panel_popover(panel);
            if id == TOOLBOX_WORKBENCH {
                self.show_toolbox_tab(Category::Workbench);
            }
        }
    }

    /// Each frame: remember the tools the tool bar shows, and end editing
    /// once its panel is closed, and with it Pick to Add: nothing would
    /// show that clicks are being taken.
    pub(crate) fn edited_toolbox_frame(&mut self) {
        if self.layouts.tool_set != ToolSet::Workbench {
            self.workbench.tools_shown = Some((self.layouts.tool_set, self.category));
        }
        let Some(id) = self.workbench.editing.as_deref() else {
            return;
        };
        if id != TOP_WORKBENCH && !self.panel_popover_open(&PopPanel::Form(id.into())) {
            self.stop_workbench_edit();
        }
    }

    /// The pencil in the title strip of `id`'s popover: starts editing it,
    /// and is lit until editing stops.
    pub(crate) fn edit_pencil(&mut self, ui: &Ui, bar_start: Pos2, id: &str) {
        let editing = self.workbench.editing.as_deref() == Some(id);
        let response = crate::popup_title::edit_pencil(ui, bar_start, editing);
        let name = if self.is_mode_toolbox(id) {
            "Edit Toolbox"
        } else {
            "Edit Workbench"
        };
        let tip = if editing {
            format!("{name}: on. Click to stop editing")
        } else {
            format!("{name}: add, reorder, rename or delete its tools")
        };
        self.toolbox_rects.insert(EDIT_PENCIL.into(), response.rect);
        if response.clicked() {
            self.execute(&format!("operandi.workbench.edit form:{id}"));
        }
        response.on_hover_text(tip);
    }

    /// A workbench or Dynamic Toolbox in its popover: its tools, or while
    /// it is edited the edit tools over its edit rows.
    pub(crate) fn edited_toolbox_ui(&mut self, ui: &mut Ui, id: &str) {
        let editing = self.workbench.editing.as_deref() == Some(id);
        if editing {
            self.workbench_tools(ui, id, editing, false);
        }
        let by_mode = self.is_mode_toolbox(id);
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if by_mode && !editing {
                    return self.draw_form_columns(ui, id);
                }
                ui.set_max_width(ui.available_width().min(MAX_COLUMN));
                match (editing, by_mode) {
                    (false, _) => self.workbench_live_items(ui, id),
                    (true, true) => self.mode_group_rows(ui, id),
                    (true, false) => self.workbench_edit_items(ui, id, false),
                }
            });
    }

    /// The edit rows of the groups of `id` showing in this mode.
    fn mode_group_rows(&mut self, ui: &mut Ui, id: &str) {
        let groups = self.shown_groups(id);
        if groups.is_empty() {
            ui.weak("No tools for this selection mode. The Form Editor can add a group.");
        }
        for group in groups {
            if let Some(form) = self.own_group(&group) {
                ui.weak(form.label);
            }
            self.workbench_edit_items(ui, &group, false);
        }
    }

    /// An edit row's right-click menu: what a toolbox button shows. (The
    /// workbench's widths, toggle styles and custom pictures don't apply
    /// to a toolbox's rows.)
    pub(crate) fn toolbox_item_menu(
        &mut self,
        ui: &mut Ui,
        menu: Id,
        group: &str,
        index: usize,
        c: &Control,
    ) {
        self.menu_owned_input = true;
        // Esc cancels what is being typed (egui closes the menu).
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            self.workbench.drop_draft();
        }
        if c.command.is_some() || c.divider.is_some() {
            let label = crate::workbench::shown_label(c);
            self.menu_text(ui, menu, group, index, "label", "Label", &label);
        }
        if let Some(line) = c.command.clone() {
            self.menu_text(ui, menu, group, index, "tooltip", "Tooltip", &c.tooltip);
            self.menu_text(ui, menu, group, index, "command", "Command", &line);
        }
        if c.command.is_some() || c.divider.is_some() {
            ui.separator();
        }
        for (label, verb) in [("Duplicate", "duplicate"), ("Delete", "delete")] {
            if ui.button(label).clicked() {
                self.execute(&format!(
                    "operandi.workbench.{verb} index:{index} form:{group}"
                ));
                ui.close();
            }
        }
        ui.separator();
        if ui.button("Show in Form Editor").clicked() {
            // While the group is still a link, the row is the linked
            // form's, not the group's: show the group.
            let own = ip::split(group)
                .and_then(|(root, places)| ip::walk(self.forms.get(root)?, &places))
                .and_then(|f| f.controls.get(index))
                .is_some_and(|held| control_name(held) == control_name(c));
            let at = if own {
                format!(" index:{index}")
            } else {
                String::new()
            };
            self.execute(&format!("operandi.form.select form:{group}{at}"));
            ui.close();
        }
    }
}
