//! The Form Editor's middle column (UIC-213, the maintainer's redesign of
//! 2026-12-20): the selected form drawn the way it shows, and edited on
//! the drawing. A menu is a menu box, a horizontal form a row of buttons,
//! any other form a toolbox column, a pie its ring (form_editor_pie.rs).
//!
//! Jason, 2026-12-22: a toolbox tab shows as it looks in the toolbox, its
//! buttons with their icons and its rows as rows, and every button can be
//! edited where it sits, even inside a row. Rows and button stacks are
//! forms written inside the tab's file; they are reached by their address
//! (`toolbox.create#1`, inline_path.rs), so a row's buttons take the same
//! `operandi.form.*` lines as any form's.
//!
//! Click a button to select it (its settings show on the right), drag it
//! to move it (into another row too), double-click a sub-form or a button
//! stack to open it; a row's grip (⋮ at its left) selects and drags the
//! whole row, and a click on the empty space around the form selects the
//! form itself. Above it, the form's path, whether it shipped or is the
//! user's own, Undo Edit and Revert; below it, the Add buttons.
use super::*;
use crate::button_variants::fit_label;
use crate::form::inline_path as ip;

/// The menu box's width.
const MENU_WIDTH: f32 = 300.;
/// A toolbox column's width (about the tool bar's).
const COLUMN_WIDTH: f32 = 260.;
/// One drawn control's height.
const ROW_HEIGHT: f32 = 24.;
/// A row of buttons' height: tall enough for its icons.
const CELL_HEIGHT: f32 = 34.;
/// A button's icon in a column, and in a cell of a row.
const COLUMN_ICON: f32 = 18.;
const CELL_ICON: f32 = 24.;
/// The grip at a row's left that selects and drags the whole row.
const GRIP: f32 = 14.;
/// The gap between a row's cells.
const CELL_GAP: f32 = 2.;
/// Space around the drawn form.
const MARGIN: f32 = 24.;
/// The command box in Add Button's pop-up (#2777).
const ADD_LINE_WIDTH: f32 = 420.;
/// The other-form pop-up's width, and the widest a form's name gets in it.
const SUB_LIST_WIDTH: f32 = 280.;
/// The open form's name above the drawing, and the room each name in its
/// path leaves for the "›" after it.
const PATH_NAME_SIZE: f32 = 15.;
const PATH_GAP: f32 = 24.;
/// The most of the Add buttons' line the form's name takes.
const ADD_NAME_SHARE: f32 = 0.4;
/// The drag's insertion line.
const DROP_LINE: f32 = 2.;

/// How the canvas lays a form's controls out.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Menu,
    Row,
    Column,
}

fn shape_of(form: &Form) -> Shape {
    match form.style {
        Style::Menu => Shape::Menu,
        Style::Horizontal => Shape::Row,
        _ => Shape::Column,
    }
}

/// A drag let go over a control: move `from` of `from_form` to `to` of
/// `to_form` (the same form: an ordinary move).
struct Drop {
    from_form: String,
    from: usize,
    to_form: String,
    to: usize,
}

/// What the canvas calls a form of this style ("menu", "tool bar"...).
pub(super) fn kind_word(form: &Form) -> &'static str {
    if ip::is_inline(&form.id) {
        return match form.style {
            Style::Horizontal => "row",
            Style::Hold => "button stack",
            Style::Flyout => "tool flyout",
            Style::Menu => "pop-up menu",
            _ => "group",
        };
    }
    match form.style {
        Style::Menu => "menu",
        Style::Horizontal => "tool bar",
        Style::Pie => "pie",
        _ if form.id.starts_with("toolbox.") => "toolbox tab",
        _ => "form",
    }
}

/// The text on a drawn control's right: its shortcut, a sub-form's arrow,
/// or what fills a live list.
fn right_text(c: &Control) -> String {
    if c.form.is_some() {
        return "▸".into();
    }
    if c.list.is_some() {
        return "live list".into();
    }
    c.shortcut.clone().unwrap_or_default()
}

/// The icon a control wears on the canvas: a button's own (or its tool's),
/// else the first one inside a row or button stack.
fn canvas_icon(c: &Control) -> Option<icons::Icon> {
    if let Some(line) = &c.command {
        return crate::toolbox_form::control_icon(c, line);
    }
    if let Some(icon) = c.icon.as_deref().and_then(icons::Icon::from_slug) {
        return Some(icon);
    }
    match &c.form {
        Some(FormRef::Inline(inner)) if inner.style != Style::Horizontal => {
            inner.controls.iter().find_map(canvas_icon)
        }
        _ => None,
    }
}

/// A row of buttons written inside a form: drawn in place, in its form.
fn inline_row(c: &Control) -> Option<&Form> {
    match &c.form {
        Some(FormRef::Inline(inner)) if inner.style == Style::Horizontal => Some(inner),
        _ => None,
    }
}

/// A group written inside a column (a Dynamic Toolbox's mode groups):
/// drawn open in place, its title on top.
fn inline_group(c: &Control) -> Option<&Form> {
    match &c.form {
        Some(FormRef::Inline(inner)) if matches!(inner.style, Style::Vertical | Style::Sheet) => {
            Some(inner)
        }
        _ => None,
    }
}

/// A form written inside another that opens on its own (a button stack,
/// a tool flyout): it shows a corner mark.
fn inline_stack(c: &Control) -> bool {
    matches!(&c.form, Some(FormRef::Inline(inner)) if inner.style != Style::Horizontal)
}

impl Operandi {
    /// The form at `id` (an inline address too) with `id` as its id, so
    /// the editor's lines name it.
    pub(super) fn form_at(&self, id: &str) -> Option<Form> {
        let mut form = self.forms.get(id)?.clone();
        form.id = id.to_owned();
        Some(form)
    }

    /// The form the middle draws for a selection in `id`: rows written
    /// inside a form are drawn in it, so a button in a row shows the
    /// row's outer form.
    pub(super) fn canvas_form_id(&self, id: &str) -> String {
        let mut at = id.to_owned();
        while let Some((outer, _)) = ip::parent(&at) {
            // Rows and groups draw inside their column (groups open in
            // place, form_canvas_group).
            let in_place = self.forms.get(&at).is_some_and(|f| {
                matches!(f.style, Style::Horizontal | Style::Vertical | Style::Sheet)
            }) && self
                .forms
                .get(outer)
                .is_some_and(|o| shape_of(o) == Shape::Column);
            if !in_place {
                break;
            }
            at = outer.to_owned();
        }
        at
    }

    #[cfg(test)]
    pub(crate) fn canvas_form_id_for_test(&self, id: &str) -> String {
        self.canvas_form_id(id)
    }

    /// The middle column: header, the drawn form, the Add buttons.
    pub(super) fn form_editor_canvas(&mut self, ui: &mut Ui) {
        let Some((selected, _)) = self.form_editor.selected.clone() else {
            ui.add_space(MARGIN);
            ui.vertical_centered(|ui| {
                ui.weak("Pick a form on the left, or make one with + New.");
            });
            return;
        };
        let shown = self.canvas_form_id(&selected);
        let Some(form) = self.form_at(&shown) else {
            self.form_editor.selected = None;
            return;
        };
        self.form_canvas_header(ui, &form);
        ui.separator();
        let add_height = 58.;
        let body = vec2(
            ui.available_width(),
            (ui.available_height() - add_height).max(80.),
        );
        ui.allocate_ui(body, |ui| {
            egui::ScrollArea::both()
                .id_salt(("form-editor-canvas", &shown))
                .auto_shrink([false, false])
                .show(ui, |ui| self.form_canvas_body(ui, &form));
        });
        ui.separator();
        if form.style == Style::Pie {
            ui.weak("Click a slot to edit it; drag one onto another to swap them.");
        } else {
            // Adding goes where the selection is (form_add_target).
            let (target, at) = self.form_add_target(&form);
            self.form_add_row(ui, &target, at);
        }
    }

    /// The form's path, its kind, Undo Edit and Revert.
    fn form_canvas_header(&mut self, ui: &mut Ui, form: &Form) {
        let id = form.id.clone();
        let root = ip::root(&id).to_owned();
        let shipped = self.forms.shipped(&root).is_some();
        let changed = self.forms.is_changed(&root);
        self.form_link_banner(ui, &id);
        ui.horizontal_wrapped(|ui| {
            let path = self.form_path(&id);
            let last = path.len().saturating_sub(1);
            // One line however long the names are: each keeps to its share.
            let share = ui.available_width() / path.len().max(1) as f32 - PATH_GAP;
            for (n, (fid, label)) in path.into_iter().enumerate() {
                if n == last {
                    let font = FontId::proportional(PATH_NAME_SIZE);
                    let shown = fit_label(ui, &label, &font, share);
                    let text = RichText::new(&shown).strong().size(PATH_NAME_SIZE);
                    let r = ui.add(egui::Label::new(text).extend());
                    whole_name_tip(r, &label, &shown);
                } else {
                    let shown = fit_name(ui, &label, share);
                    let r = ui.link(&shown);
                    if r.clicked() {
                        self.form_editor.selected = Some((fid, None));
                    }
                    whole_name_tip(r, &label, &shown);
                    ui.weak("›");
                }
            }
            let from = match self.forms.kit_form(&root) {
                Some(kit) => format!("From the {} kit", kit.kit_name),
                None => "Shipped".to_owned(),
            };
            ui.weak(match (shipped, changed) {
                (true, true) => format!("{from} · edited"),
                (true, false) => from,
                (false, _) => "Your form".to_owned(),
            });
            let revert = match (shipped, self.forms.kit_form(&root)) {
                (true, Some(_)) => "Revert to the Kit's",
                (true, None) => "Revert to Shipped",
                (false, _) => "Delete Form",
            };
            let why = if shipped && !changed {
                Some("This form has no changes")
            } else {
                None
            };
            if ui
                .gated(why, Button::new(revert))
                .on_hover_text("Drops every change you made to this form")
                .clicked()
            {
                self.execute(&format!("operandi.form.revert {root}"));
                if !shipped {
                    self.form_editor.selected = None;
                }
            }
            let undo = self.workbench_state("operandi.workbench.undo", &format!("form:{root}"));
            if ui
                .gated(undo.unavailable.as_deref(), Button::new("Undo Edit"))
                .on_hover_text("Takes back your last change to this form")
                .clicked()
            {
                self.execute(&format!("operandi.workbench.undo form:{root}"));
            }
            if form.style != Style::Pie {
                let trying = self.form_editor.preview;
                if ui
                    .add(crate::theme::lit::button(Button::new("Try It"), trying))
                    .on_hover_text("Shows the form working under the drawing: its buttons run")
                    .clicked()
                {
                    self.execute(&format!("operandi.form.preview form:{root}"));
                }
            }
        });
    }

    /// The forms `id` sits in, outermost first, then `id`: (id, label).
    /// An inline form sits in the form whose address it extends.
    pub(super) fn form_path(&self, id: &str) -> Vec<(String, String)> {
        let mut path = Vec::new();
        let mut at = Some(id.to_owned());
        while let Some(f) = at.take() {
            if path.iter().any(|(p, _): &(String, String)| *p == f) {
                break; // a form placed in itself further up
            }
            let label = self
                .form_at(&f)
                .map(|form| form_title(&form))
                .unwrap_or_else(|| f.clone());
            at = match ip::parent(&f) {
                Some((outer, _)) => Some(outer.to_owned()),
                None => self.form_parent(&f),
            };
            path.push((f, label));
        }
        path.reverse();
        path
    }

    /// The first form (in id order) that places `id` as a sub-form.
    pub(super) fn form_parent(&self, id: &str) -> Option<String> {
        self.forms
            .ids()
            .into_iter()
            .find(|p| {
                self.forms.get(p).is_some_and(|f| {
                    f.controls
                        .iter()
                        .any(|c| matches!(&c.form, Some(FormRef::Id(s)) if s == id))
                })
            })
            .map(str::to_owned)
    }

    /// The drawn form, centred, with room around it; a click on the room
    /// selects the form itself.
    fn form_canvas_body(&mut self, ui: &mut Ui, form: &Form) {
        let id = form.id.clone();
        let room = ui.available_rect_before_wrap();
        let background = ui.interact(
            room,
            ui.id().with(("form-canvas-room", &id)),
            Sense::click(),
        );
        if background.clicked() {
            self.form_editor.selected = Some((id.clone(), None));
        }
        ui.add_space(MARGIN);
        if form.style == Style::Pie {
            let selected = match &self.form_editor.selected {
                Some((f, Some(i))) if *f == id => Some(*i),
                _ => None,
            };
            self.pie_ring(ui, form, selected);
            return;
        }
        if form.controls.is_empty() {
            ui.vertical_centered(|ui| {
                ui.weak(format!(
                    "This {} is empty. Use the Add buttons below.",
                    kind_word(form)
                ));
            });
            return;
        }
        let shape = shape_of(form);
        let width = match shape {
            Shape::Menu => MENU_WIDTH,
            Shape::Column => COLUMN_WIDTH,
            Shape::Row => (ui.available_width() - 2. * MARGIN).max(COLUMN_WIDTH),
        };
        let mut drop = None;
        ui.vertical_centered(|ui| {
            ui.allocate_ui(vec2(width, 10.), |ui| {
                ui.set_width(width);
                egui::Frame::new()
                    .fill(theme::chrome::background())
                    .stroke(Stroke::new(1.0f32, theme::border()))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(6.)
                    .show(ui, |ui| match shape {
                        Shape::Row => self.form_canvas_row(ui, form, None, &mut drop),
                        _ => self.form_canvas_cells(ui, form, shape, &mut drop),
                    });
            });
        });
        self.form_canvas_finish_drag(drop);
        if self.form_editor.preview {
            self.form_canvas_try_it(ui, ip::root(&id));
        }
    }

    /// Try It: the form working under its drawing.
    fn form_canvas_try_it(&mut self, ui: &mut Ui, id: &str) {
        ui.add_space(MARGIN);
        ui.vertical_centered(|ui| {
            ui.weak("Try It: the form working, as the app draws it");
            ui.allocate_ui(vec2(COLUMN_WIDTH + 20., 10.), |ui| {
                ui.set_width(COLUMN_WIDTH + 20.);
                egui::Frame::new()
                    .fill(theme::chrome::background())
                    .inner_margin(4.)
                    .show(ui, |ui| {
                        ui.push_id(("form-preview", id), |ui| self.draw_form(ui, id));
                    });
            });
        });
    }

    /// Every control of a column or menu, each a selectable, draggable
    /// cell; a row written inside the form is drawn as its row.
    fn form_canvas_cells(
        &mut self,
        ui: &mut Ui,
        form: &Form,
        shape: Shape,
        drop: &mut Option<Drop>,
    ) {
        for (i, c) in form.controls.iter().enumerate() {
            if shape == Shape::Column
                && let Some(row) = inline_row(c)
            {
                let mut row = row.clone();
                row.id = ip::child(&form.id, i);
                self.form_canvas_row(ui, &row, Some((form, i)), drop);
                continue;
            }
            if shape == Shape::Column
                && let Some(group) = inline_group(c)
            {
                let mut group = group.clone();
                group.id = ip::child(&form.id, i);
                self.form_canvas_group(ui, form, i, &group, drop);
                continue;
            }
            let size = match c {
                _ if c.divider.as_deref().is_some_and(|d| !d.is_empty()) => {
                    vec2(ui.available_width(), ROW_HEIGHT)
                }
                _ if c.divider.is_some() || c.space.is_some() => vec2(ui.available_width(), 9.),
                _ => vec2(ui.available_width(), ROW_HEIGHT),
            };
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            self.form_canvas_cell(ui, &form.id, i, c, shape, form.icons, rect, drop);
        }
    }

    /// A group inside a column, open in place (Jason, 2026-12-22: its
    /// contents were behind a double-click): its title (select, drag,
    /// its modes in the Inspector), then what is in it, indented, with a
    /// + Row at its end.
    fn form_canvas_group(
        &mut self,
        ui: &mut Ui,
        column: &Form,
        i: usize,
        group: &Form,
        drop: &mut Option<Drop>,
    ) {
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::hover());
        let c = &column.controls[i];
        self.form_canvas_hit(ui, &column.id, i, c, Shape::Column, rect, drop);
        let modes = group
            .show_when
            .as_deref()
            .and_then(super::inspector::mode_names)
            .map(|m| format!("  {m} only"));
        let painter = ui.painter_at(rect);
        let title = painter.text(
            rect.left_center() + vec2(6., 0.),
            Align2::LEFT_CENTER,
            form_title(group),
            TextStyle::Button.resolve(ui.style()),
            theme::text(),
        );
        if let Some(modes) = modes {
            painter.text(
                pos2(title.right() + 4., rect.center().y),
                Align2::LEFT_CENTER,
                modes,
                TextStyle::Small.resolve(ui.style()),
                theme::orange(),
            );
        }
        ui.indent(("form-canvas-group", &group.id), |ui| {
            if group.controls.is_empty() {
                let (empty, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::hover());
                self.form_canvas_drop_at(ui, &group.id, 0, Shape::Column, empty, drop);
                ui.painter().text(
                    empty.left_center() + vec2(6., 0.),
                    Align2::LEFT_CENTER,
                    "Empty: add a row below, or drop buttons here",
                    TextStyle::Small.resolve(ui.style()),
                    theme::weak_text(),
                );
            } else {
                self.form_canvas_cells(ui, group, Shape::Column, drop);
            }
            let id = group.id.clone();
            let end = group.controls.len();
            let add = ui
                .small_button("+ Row")
                .on_hover_text("A row of buttons at the end of this group; its + adds buttons");
            self.form_editor
                .rects
                .insert(format!("{id} + Row"), add.rect);
            if add.clicked() {
                self.execute(&format!("operandi.form.addRow index:{end} form:{id}"));
            }
        });
        ui.add_space(CELL_GAP);
    }

    /// A row of buttons: its cells side by side, as the toolbox shares the
    /// width. A row inside a column (`outer`: that column and the row's
    /// place) has a grip at its left that selects and drags the whole row.
    fn form_canvas_row(
        &mut self,
        ui: &mut Ui,
        row: &Form,
        outer: Option<(&Form, usize)>,
        drop: &mut Option<Drop>,
    ) {
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), CELL_HEIGHT), Sense::hover());
        let mut cells = rect;
        if let Some((column, place)) = outer {
            let grip = Rect::from_min_size(rect.min, vec2(GRIP, rect.height()));
            cells.min.x += GRIP + CELL_GAP;
            let c = &column.controls[place];
            self.form_canvas_hit(ui, &column.id, place, c, Shape::Column, grip, drop);
            ui.painter().text(
                grip.center(),
                Align2::CENTER_CENTER,
                "⋮",
                TextStyle::Body.resolve(ui.style()),
                theme::weak_text(),
            );
        }
        if row.controls.is_empty() {
            self.form_canvas_empty_row(ui, row, cells, drop);
            return;
        }
        // Jason, 2026-12-22: a row keeps a + at its end however many
        // buttons it holds, so several go in one after another.
        let plus = Rect::from_min_max(pos2(cells.right() - CELL_HEIGHT, cells.top()), cells.max);
        cells.max.x = plus.left() - CELL_GAP;
        self.row_plus(ui, &row.id, row.controls.len(), plus);
        // The toolbox shares a row's width as if it had at least `columns`
        // buttons (batch 7), so the canvas does too.
        let n = row.controls.len().max(row.columns.unwrap_or(0)).max(1);
        let w = (cells.width() - CELL_GAP * (n - 1) as f32) / n as f32;
        for (j, c) in row.controls.iter().enumerate() {
            let x = cells.left() + j as f32 * (w + CELL_GAP);
            let cell = Rect::from_min_size(pos2(x, cells.top()), vec2(w, cells.height()));
            self.form_canvas_cell(ui, &row.id, j, c, Shape::Row, row.icons, cell, drop);
        }
    }

    /// One control drawn on the canvas at `rect`: its look, the selection,
    /// the drag.
    #[allow(clippy::too_many_arguments)]
    fn form_canvas_cell(
        &mut self,
        ui: &mut Ui,
        owner: &str,
        i: usize,
        c: &Control,
        shape: Shape,
        icons: IconMode,
        rect: Rect,
        drop: &mut Option<Drop>,
    ) {
        self.form_canvas_hit(ui, owner, i, c, shape, rect, drop);
        let painter = ui.painter_at(rect);
        self.form_canvas_paint(ui, &painter, rect, c, shape, icons);
    }

    /// A control's place on the canvas: lit when selected, picked on a
    /// click, opened on a double-click, dragged, and where a dragged one
    /// would land (a line before or after it).
    #[allow(clippy::too_many_arguments)]
    fn form_canvas_hit(
        &mut self,
        ui: &mut Ui,
        owner: &str,
        i: usize,
        c: &Control,
        shape: Shape,
        rect: Rect,
        drop: &mut Option<Drop>,
    ) {
        let r = ui.interact(
            rect,
            ui.id().with(("form-canvas-cell", owner, i)),
            Sense::click_and_drag(),
        );
        self.form_editor.rects.insert(format!("{owner}#{i}"), rect);
        let on = self.form_editor.selected.as_ref() == Some(&(owner.to_owned(), Some(i)));
        let painter = ui.painter_at(rect.expand(2.));
        if on {
            painter.rect(
                rect,
                4.,
                theme::pressed(),
                Stroke::new(2.0f32, theme::orange()),
                StrokeKind::Inside,
            );
        } else if r.hovered() {
            painter.rect_filled(rect, 4., theme::pressed());
        }
        if r.clicked() {
            self.form_editor.selected = Some((owner.to_owned(), Some(i)));
        }
        if r.double_clicked() {
            match &c.form {
                Some(FormRef::Id(sub)) if self.forms.get(sub).is_some() => {
                    self.form_editor.selected = Some((sub.clone(), None));
                }
                Some(FormRef::Inline(_)) => {
                    self.form_editor.selected = Some((ip::child(owner, i), None));
                }
                _ => {}
            }
        }
        if r.drag_started() {
            self.form_editor.drag = Some((owner.to_owned(), i));
            self.form_editor.selected = Some((owner.to_owned(), Some(i)));
        }
        let tip = match (&c.command, &c.form) {
            (Some(line), _) => format!("{} · runs {line}", control_name(c)),
            (_, Some(FormRef::Id(sub))) => format!(
                "A link to {sub}, shared: double-click to edit it, which changes it everywhere it shows"
            ),
            (_, Some(FormRef::Inline(inner))) if inner.style == Style::Horizontal => {
                format!("{} · drag the grip to move the row", control_name(c))
            }
            (_, Some(FormRef::Inline(_))) => {
                format!("{} · double-click to edit what's in it", control_name(c))
            }
            _ => control_name(c),
        };
        r.on_hover_text(tip);
        self.form_canvas_drop_at(ui, owner, i, shape, rect, drop);
    }

    /// While a control is dragged over this one: the line where it would
    /// land, and the move when it is let go.
    fn form_canvas_drop_at(
        &mut self,
        ui: &mut Ui,
        owner: &str,
        i: usize,
        shape: Shape,
        rect: Rect,
        drop: &mut Option<Drop>,
    ) {
        let Some((from_form, from)) = self.form_editor.drag.clone() else {
            return;
        };
        let pointer = ui.input(|inp| inp.pointer.interact_pos());
        let Some(p) = pointer.filter(|p| rect.contains(*p)) else {
            return;
        };
        if from_form == owner && from == i {
            return;
        }
        let across = shape == Shape::Row;
        let (after, to) = if from_form == owner {
            // Within one list: it takes this one's place.
            (from < i, i)
        } else {
            let after = if across {
                p.x > rect.center().x
            } else {
                p.y > rect.center().y
            };
            (after, i + usize::from(after))
        };
        let line_stroke = Stroke::new(DROP_LINE, theme::orange());
        let painter = ui.painter();
        if across {
            let x = if after {
                rect.right() + 1.
            } else {
                rect.left() - 1.
            };
            painter.vline(x, rect.y_range(), line_stroke);
        } else {
            let y = if after { rect.bottom() } else { rect.top() };
            painter.hline(rect.x_range(), y, line_stroke);
        }
        if ui.input(|inp| inp.pointer.any_released()) {
            *drop = Some(Drop {
                from_form,
                from,
                to_form: owner.to_owned(),
                to,
            });
        }
    }

    /// A control's look on the canvas: a button with its icon, a section
    /// title, a divider line, a sub-form or a button stack.
    fn form_canvas_paint(
        &self,
        ui: &Ui,
        painter: &egui::Painter,
        rect: Rect,
        c: &Control,
        shape: Shape,
        icons_mode: IconMode,
    ) {
        let font = TextStyle::Body.resolve(ui.style());
        let text_color = if c.level == crate::form::Proficiency::Advanced {
            theme::weak_text()
        } else {
            theme::text()
        };
        if let Some(label) = &c.divider {
            let stroke = Stroke::new(1.0f32, theme::border());
            if shape == Shape::Row {
                painter.vline(rect.center().x, rect.shrink(3.).y_range(), stroke);
            } else if label.is_empty() {
                painter.hline(rect.shrink(6.).x_range(), rect.center().y, stroke);
            } else {
                painter.text(
                    pos2(rect.left() + 6., rect.center().y),
                    Align2::LEFT_CENTER,
                    format!("▾ {label}"),
                    font,
                    theme::weak_text(),
                );
                // A section that shows only in some selection modes says so.
                if let Some(names) = c
                    .show_when
                    .as_deref()
                    .and_then(super::inspector::mode_names)
                {
                    painter.text(
                        pos2(rect.right() - 6., rect.center().y),
                        Align2::RIGHT_CENTER,
                        format!("{names} only"),
                        TextStyle::Small.resolve(ui.style()),
                        theme::orange(),
                    );
                }
            }
            return;
        }
        if c.space.is_some() {
            return;
        }
        if let Some(h) = &c.heading {
            painter.text(
                pos2(rect.left() + 6., rect.center().y),
                Align2::LEFT_CENTER,
                h,
                font,
                theme::weak_text(),
            );
            return;
        }
        painter.rect_stroke(
            rect.shrink(1.),
            3.,
            Stroke::new(1.0f32, theme::border()),
            StrokeKind::Inside,
        );
        let icon = canvas_icon(c);
        if inline_stack(c) {
            // A button stack's corner mark, as the toolbox draws it.
            let corner = rect.right_bottom() - vec2(3., 3.);
            painter.add(egui::Shape::convex_polygon(
                vec![corner, corner - vec2(6., 0.), corner - vec2(0., 6.)],
                theme::weak_text(),
                Stroke::NONE,
            ));
        }
        let name = self.canvas_name(c);
        if shape == Shape::Row {
            Self::paint_cell_face(ui, painter, rect, icon, &name, icons_mode, text_color);
            return;
        }
        let mut text_left = rect.left() + 8.;
        if let Some(icon) = icon {
            let at = Rect::from_center_size(
                pos2(rect.left() + 6. + COLUMN_ICON / 2., rect.center().y),
                Vec2::splat(COLUMN_ICON),
            );
            icons::paint(ui, at, icon);
            text_left = at.right() + 6.;
        }
        painter.text(
            pos2(text_left, rect.center().y),
            Align2::LEFT_CENTER,
            name,
            font.clone(),
            text_color,
        );
        let right = right_text(c);
        if !right.is_empty() {
            painter.text(
                pos2(rect.right() - 8., rect.center().y),
                Align2::RIGHT_CENTER,
                right,
                font,
                theme::weak_text(),
            );
        }
    }

    /// A row cell's face: its icon alone in an icon row, its name alone in
    /// a text row, else both (the icon alone when the name has no room).
    fn paint_cell_face(
        ui: &Ui,
        painter: &egui::Painter,
        rect: Rect,
        icon: Option<icons::Icon>,
        name: &str,
        mode: IconMode,
        color: Color32,
    ) {
        let font = TextStyle::Body.resolve(ui.style());
        let side = CELL_ICON.min(rect.width() - 6.).max(8.);
        let name_width = ui.fonts_mut(|f| {
            f.layout_no_wrap(name.to_owned(), font.clone(), color)
                .size()
                .x
        });
        let roomy = rect.width() >= side + name_width + 16.;
        match (icon, mode) {
            (Some(icon), IconMode::Icon) | (Some(icon), IconMode::Both)
                if !roomy || mode == IconMode::Icon =>
            {
                icons::paint(
                    ui,
                    Rect::from_center_size(rect.center(), Vec2::splat(side)),
                    icon,
                );
            }
            (Some(icon), IconMode::Both) => {
                let at = Rect::from_center_size(
                    pos2(rect.left() + 4. + side / 2., rect.center().y),
                    Vec2::splat(side),
                );
                icons::paint(ui, at, icon);
                painter.text(
                    pos2(at.right() + 4., rect.center().y),
                    Align2::LEFT_CENTER,
                    name,
                    font,
                    color,
                );
            }
            _ => {
                painter.text(rect.center(), Align2::CENTER_CENTER, name, font, color);
            }
        }
    }

    /// A control's name on the canvas: a sub-form by its form's name.
    fn canvas_name(&self, c: &Control) -> String {
        match &c.form {
            Some(FormRef::Id(sub)) if c.label.is_empty() => self
                .forms
                .get(sub)
                .map(form_title)
                .unwrap_or_else(|| sub.clone()),
            // A button stack shows its first button, as the toolbox does.
            Some(FormRef::Inline(inner)) if c.label.is_empty() && inner.label.is_empty() => inner
                .controls
                .iter()
                .find(|m| m.command.is_some())
                .map(control_name)
                .unwrap_or_else(|| control_name(c)),
            _ => control_name(c),
        }
    }

    /// Where + Button and the other Add buttons put things (Jason,
    /// 2026-12-22: "I hit + button and it adds the button below the
    /// row"): into a selected row or group, at its end; at the end of a
    /// selected section; next to a selected button; else at the end of
    /// the drawn form (`shown`).
    pub(crate) fn form_add_target(&self, shown: &Form) -> (Form, usize) {
        let Some((f, index)) = self.form_editor.selected.clone() else {
            return (shown.clone(), shown.controls.len());
        };
        let Some(owner) = self.form_at(&f) else {
            return (shown.clone(), shown.controls.len());
        };
        let Some(i) = index.filter(|i| *i < owner.controls.len()) else {
            let end = owner.controls.len();
            return (owner, end);
        };
        let c = &owner.controls[i];
        if let Some(FormRef::Inline(inner)) = &c.form
            && matches!(
                inner.style,
                Style::Horizontal | Style::Vertical | Style::Sheet
            )
            && let Some(inside) = self.form_at(&ip::child(&owner.id, i))
        {
            let end = inside.controls.len();
            return (inside, end);
        }
        if c.divider.as_deref().is_some_and(|d| !d.trim().is_empty()) {
            // The section runs to the next titled divider.
            let end = owner.controls[i + 1..]
                .iter()
                .position(|n| n.divider.as_deref().is_some_and(|d| !d.trim().is_empty()))
                .map_or(owner.controls.len(), |n| i + 1 + n);
            return (owner, end);
        }
        (owner, i + 1)
    }

    /// The Add buttons under the drawing: a button (a typed command or
    /// one from the Command History, UIC-160), a row (in a toolbox
    /// column), a section title, and another form placed here; each goes
    /// after the selected control. A row selected takes the buttons.
    fn form_add_row(&mut self, ui: &mut Ui, form: &Form, at: usize) {
        let id = form.id.clone();
        let menu = form.style == Style::Menu;
        let column = shape_of(form) == Shape::Column;
        ui.horizontal_wrapped(|ui| {
            let place = self.add_place_name(form);
            let place = fit_name(ui, &place, ui.available_width() * ADD_NAME_SHARE);
            ui.label(format!("Add to {place}:")).on_hover_text(
                "Where the Add buttons put things: select a row, section or button to change it",
            );
            let button_word = if menu {
                "+ Menu Item…"
            } else {
                "+ Button…"
            };
            egui::containers::menu::MenuButton::new(button_word)
                .config(popover())
                .ui(ui, |ui| self.form_add_command_menu(ui, &id, at))
                .0
                .on_hover_text("A button that runs a command: type it, or pick one you ran lately");
            // A row goes into the column: after the row being filled.
            let row_place = if column && matches!(form.style, Style::Vertical | Style::Sheet) {
                Some((id.clone(), at))
            } else if form.style == Style::Horizontal {
                ip::parent(&id).map(|(outer, i)| (outer.to_owned(), i + 1))
            } else {
                None
            };
            if let Some((col, place)) = &row_place
                && ui
                    .button("+ Row")
                    .on_hover_text(
                        "An empty row of buttons side by side, selected so + Button fills it",
                    )
                    .clicked()
            {
                self.execute(&format!("operandi.form.addRow index:{place} form:{col}"));
            }
            // A section title belongs to the column too: while a row is
            // being filled it goes after that row, not into it.
            let (divider, tip, place) = match &row_place {
                Some(place) => (
                    "+ Section",
                    "A section title: the buttons under it fold away under the title",
                    place.clone(),
                ),
                None => ("+ Divider", "A line between controls", (id.clone(), at)),
            };
            if ui.button(divider).on_hover_text(tip).clicked() {
                let label = if row_place.is_some() {
                    " label:{New Section}"
                } else {
                    ""
                };
                let (owner, index) = place;
                self.execute(&format!(
                    "operandi.form.addDivider{label} index:{index} form:{owner}"
                ));
            }
            let sub_word = if menu {
                "+ Sub-menu…"
            } else {
                "+ Other Form…"
            };
            egui::containers::menu::MenuButton::new(sub_word)
                .config(popover())
                .ui(ui, |ui| self.form_add_sub_menu(ui, form, at))
                .0
                .on_hover_text(if menu {
                    "A sub-menu: a new one, or a menu you already have"
                } else {
                    "A whole form placed here (a new one or one you have): it shows inside this one"
                });
        });
        if self.form_copying() {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    theme::orange(),
                    "Copying: click any button in the app to copy it here",
                );
                if ui
                    .button("Stop")
                    .on_hover_text("Esc or a right-click stops too")
                    .clicked()
                {
                    self.execute(&format!("{} on:false", super::copy::COMMAND));
                }
            });
        } else {
            ui.weak("Click to select · drag to move · double-click to open what's inside");
        }
    }

    /// An empty row: a + that adds a button into it, and a drop place for
    /// a button dragged onto it.
    fn form_canvas_empty_row(
        &mut self,
        ui: &mut Ui,
        row: &Form,
        cells: Rect,
        drop: &mut Option<Drop>,
    ) {
        self.form_canvas_drop_at(ui, &row.id, 0, Shape::Row, cells, drop);
        let plus = Rect::from_min_size(cells.min, vec2(CELL_HEIGHT, cells.height()));
        self.row_plus(ui, &row.id, 0, plus);
        ui.painter().text(
            pos2(plus.right() + 6., cells.center().y),
            Align2::LEFT_CENTER,
            "Empty row: click + or drop a button here",
            TextStyle::Small.resolve(ui.style()),
            theme::weak_text(),
        );
    }

    /// A row's + at `rect`: + Button's pop-up for that row, adding at `at`
    /// (its end).
    fn row_plus(&mut self, ui: &mut Ui, row: &str, at: usize, rect: Rect) {
        let id = row.to_owned();
        self.form_editor.rects.insert(format!("{row} +"), rect);
        ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
            egui::containers::menu::MenuButton::new("+")
                .config(popover())
                .ui(ui, |ui| self.form_add_command_menu(ui, &id, at))
                .0
                .on_hover_text("Add a button to this row (type a command, pick a recent one, or Copy From Screen)");
        });
    }

    /// The Add row's name for where things go: "Create", "the row".
    fn add_place_name(&self, form: &Form) -> String {
        if ip::is_inline(&form.id) {
            return format!("this {}", kind_word(form));
        }
        form_title(form)
    }

    /// Add Button's pop-up: a command line, typed or picked from the
    /// Command History, and Add.
    fn form_add_command_menu(&mut self, ui: &mut Ui, id: &str, at: usize) {
        ui.set_min_width(ADD_LINE_WIDTH);
        // Jason, 2026-12-22: copy a button straight off the screen.
        if ui
            .button("Copy From Screen")
            .on_hover_text(
                "Then click any toolbox, tool bar or menu button in the app: a copy of it lands here. Click more to keep copying; Esc stops.",
            )
            .clicked()
        {
            self.execute(&format!(
                "{} form:{id} index:{at} on:true",
                super::copy::COMMAND
            ));
            ui.close();
        }
        ui.separator();
        let edit = crate::controls::field_edit::add_command_line(
            ui,
            &mut self.form_editor.add_line,
            "Command line, e.g. tool.set poly.bevel",
            ADD_LINE_WIDTH,
        );
        self.form_editor.rects.insert("Add line".into(), edit.rect);
        // Ready to type as soon as it opens: the first frame it draws
        // after a frame it didn't.
        let pass = ui.ctx().cumulative_pass_nr();
        let key = Id::new("form-add-line-drawn");
        let last = ui.ctx().data(|d| d.get_temp::<u64>(key));
        if last.is_none_or(|l| l + 1 < pass) {
            edit.request_focus();
        }
        ui.ctx().data_mut(|d| d.insert_temp(key, pass));
        crate::numeric_tab::register(ui, &edit, None);
        let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let line = self.form_editor.add_line.trim().to_owned();
        let why = line
            .is_empty()
            .then_some("Type a command line or pick one below");
        if (ui.gated(why, Button::new("Add")).clicked() || enter) && !line.is_empty() {
            self.form_editor.add_line.clear();
            self.execute(&format!(
                "operandi.form.add line:{} index:{at} form:{id}",
                word(&line)
            ));
            ui.close();
        }
        ui.separator();
        ui.weak("Recent commands");
        let recent = self.recent_lines();
        if recent.is_empty() {
            ui.weak("No commands run yet");
        }
        for line in recent {
            if ui.button(&line).clicked() {
                self.execute(&format!(
                    "operandi.form.add line:{} index:{at} form:{id}",
                    word(&line)
                ));
                ui.close();
            }
        }
    }

    /// Add Other Form's pop-up: a new, empty sub-form by name, or an
    /// existing form placed here.
    fn form_add_sub_menu(&mut self, ui: &mut Ui, form: &Form, at: usize) {
        ui.set_min_width(SUB_LIST_WIDTH);
        let id = form.id.clone();
        ui.horizontal(|ui| {
            let edit = ui.add(
                crate::controls::field_edit::singleline(&mut self.form_editor.add_sub)
                    .hint_text("Name")
                    .desired_width(180.),
            );
            crate::numeric_tab::register(ui, &edit, None);
            let name = self.form_editor.add_sub.trim().to_owned();
            if ui
                .gated(
                    name.is_empty().then_some("Give it a name"),
                    Button::new("Add New"),
                )
                .clicked()
            {
                self.form_editor.add_sub.clear();
                let style = if form.style == Style::Menu {
                    "menu"
                } else {
                    "vertical"
                };
                let root = ip::root(&id);
                let sub = self.unused_form_id(&format!("{root}.{}", slug(&name)));
                let group = self.form_group(root);
                self.execute(&format!(
                    "operandi.form.new id:{sub} label:{} style:{style} group:{}",
                    word(&name),
                    word(&group)
                ));
                self.execute(&format!(
                    "operandi.form.addForm sub:{sub} index:{at} form:{id}"
                ));
                ui.close();
            }
        });
        ui.separator();
        ui.weak("Or place a form you have");
        let root = ip::root(&id).to_owned();
        let others: Vec<(String, String)> = self
            .forms
            .ids()
            .into_iter()
            .filter(|f| *f != root && self.forms.get(f).is_some_and(|x| x.style != Style::Pie))
            .map(|f| {
                (
                    f.to_owned(),
                    self.forms.get(f).map(form_title).unwrap_or_default(),
                )
            })
            .collect();
        egui::ScrollArea::vertical()
            .max_height(260.)
            .show(ui, |ui| {
                for (f, title) in others {
                    let name = format!("{title}  ·  {f}");
                    let shown = fit_name(ui, &name, SUB_LIST_WIDTH);
                    let r = ui.button(&shown);
                    let clicked = r.clicked();
                    whole_name_tip(r, &name, &shown);
                    if clicked {
                        self.execute(&format!(
                            "operandi.form.addForm sub:{f} index:{at} form:{id}"
                        ));
                        ui.close();
                    }
                }
            });
    }

    /// `base`, or `base2`, `base3`... whichever no form has yet.
    pub(super) fn unused_form_id(&self, base: &str) -> String {
        let mut id = base.to_owned();
        let mut n = 2;
        while self.forms.get(&id).is_some() {
            id = format!("{base}{n}");
            n += 1;
        }
        id
    }

    /// A drop on another control moves the dragged one there (into
    /// another row of the same form too); letting go anywhere ends the
    /// drag.
    fn form_canvas_finish_drag(&mut self, drop: Option<Drop>) {
        let Some(d) = drop else {
            return;
        };
        if d.from_form == d.to_form {
            if d.from != d.to {
                self.execute(&format!(
                    "operandi.form.move from:{} to:{} form:{}",
                    d.from, d.to, d.from_form
                ));
            }
        } else {
            self.execute(&format!(
                "operandi.form.move from:{} to:{} form:{} toForm:{}",
                d.from, d.to, d.from_form, d.to_form
            ));
        }
    }
}

/// A form's name for people: its label, else (written inside another
/// form) what it is and what's in it, else its id.
pub(super) fn form_title(form: &Form) -> String {
    if !form.label.trim().is_empty() {
        form.label.clone()
    } else if ip::is_inline(&form.id) {
        crate::workbench::inline_name(form)
    } else {
        form.id.clone()
    }
}

/// `name` on one line, cut off with "…" to fit `width`.
pub(super) fn fit_name(ui: &Ui, name: &str, width: f32) -> String {
    fit_label(ui, name, &TextStyle::Body.resolve(ui.style()), width)
}

/// The whole `name` in the tooltip when only `shown` of it fits (UIC-319).
pub(super) fn whole_name_tip(r: Response, name: &str, shown: &str) {
    if shown != name {
        r.on_hover_text(name);
    }
}

/// Pop-ups that stay open while typing in them (egui's default closes on
/// any click inside).
pub(super) fn popover() -> egui::containers::menu::MenuConfig {
    egui::containers::menu::MenuConfig::new()
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
}

/// A name as an id word: lower case, letters and digits, runs of anything
/// else one dash ("My Tools!" -> "my-tools").
pub(super) fn slug(name: &str) -> String {
    let mut out = String::new();
    for ch in name.trim().chars() {
        if ch.is_alphanumeric() {
            out.extend(ch.to_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').to_owned();
    if out.is_empty() { "form".into() } else { out }
}
