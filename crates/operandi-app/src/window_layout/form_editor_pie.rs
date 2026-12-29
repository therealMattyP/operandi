//! The Form Editor's pie editing (UIC-308..313): a ring-shaped preview of
//! the selected pie, its eight slots placed as the pie opens them, drawn
//! in the middle column. Click a slot to edit it in the Inspector on the
//! right (command line typed or from the Command History,
//! label, icon, sub-pie, a panel popover, or empty); drag a slot onto
//! another to swap them.
//! Assign Key opens the Input Map on the pie's line (UIC-311), Export Pie
//! writes it with its sub-pies (UIC-312). Every edit is an
//! `operandi.form.*` or `operandi.pie.*` line (UIC-160, UIC-220).
use super::*;
use crate::pie_menu::{self, SLOTS};

/// Browse Icons (Jason, 2026-12-22: "it should be larger"): its width,
/// the grid's height before it scrolls (about eight rows), each icon
/// cell and the icon's inset in it.
const BROWSE_WIDTH: f32 = 520.;
const BROWSE_HEIGHT: f32 = 460.;
const BROWSE_CELL: f32 = 52.;
const BROWSE_INSET: f32 = 4.;

/// The ring preview's size at full scale; narrower panels scale it down.
const RING: Vec2 = vec2(440., 250.);
/// Room kept outside the slots in the ring preview, and between a slot's
/// edge, its icon and its label.
const RING_MARGIN: f32 = 20.;
const SLOT_INSET: f32 = 4.;
/// The largest icon a slot shows in the preview.
const SLOT_ICON: f32 = 16.;
/// The ring preview's label size at full scale and at least, and the
/// widest the pie's name in the centre gets.
const RING_TEXT: f32 = 12.;
const RING_TEXT_MIN_SCALE: f32 = 0.75;
const RING_NAME_WIDTH: f32 = 130.;
/// Where each slot sits, in words, clockwise from the top.
const PLACES: [&str; SLOTS] = [
    "Top",
    "Top Right",
    "Right",
    "Bottom Right",
    "Bottom",
    "Bottom Left",
    "Left",
    "Top Left",
];

/// What a pie slot holds, for its editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Command,
    SubPie,
    /// Opens a panel on its own as a popover: `operandi.panel.popover
    /// panel:<id>` (the Panels pie; Jason, 2026-11-28).
    Popover,
    Empty,
}

fn kind_of(c: Option<&Control>) -> Kind {
    match c {
        Some(c)
            if c.command
                .as_deref()
                .and_then(crate::panel_popover::line_panel)
                .is_some() =>
        {
            Kind::Popover
        }
        Some(c) if c.command.is_some() => Kind::Command,
        Some(c) if c.form.is_some() => Kind::SubPie,
        _ => Kind::Empty,
    }
}

/// `text` on one line at most `width` wide, cut off with "…" (UIC-313).
fn one_line(
    painter: &egui::Painter,
    text: String,
    font: &FontId,
    color: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text, font.clone(), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(0.));
    painter.layout_job(job)
}

/// The icon's side in a preview slot `height` tall.
fn slot_icon_side(height: f32) -> f32 {
    (height - 2. * SLOT_INSET).min(SLOT_ICON)
}

/// Where a preview slot's label starts from the slot's left edge.
fn slot_label_inset(height: f32, icon: bool) -> f32 {
    if icon {
        slot_icon_side(height) + 2. * SLOT_INSET
    } else {
        SLOT_INSET
    }
}

/// What a preview slot says: its label, with ▸ when it opens a pie.
fn slot_text(entry: Option<&pie_menu::Entry>) -> String {
    match entry {
        Some(e) if e.sub.is_some() => format!("{} ▸", e.label),
        Some(e) => e.label.clone(),
        None => "Empty".to_owned(),
    }
}

impl Operandi {
    /// A pie's own tools in the Form Editor's Inspector: its key and
    /// Assign Key (UIC-311), Export Pie and Open Pie. The ring itself is
    /// drawn in the middle column (form_editor_canvas.rs).
    pub(super) fn pie_form_tools(&mut self, ui: &mut Ui, form: &Form) {
        let id = form.id.clone();
        let line = pie_menu::line(&id);
        let key = self
            .bindings
            .get(&line)
            .filter(|k| !k.is_empty())
            .map(|k| input::display_chord(k))
            .unwrap_or_else(|| "no key".into());
        ui.horizontal(|ui| {
            ui.add_sized([96., 18.], egui::Label::new("Key"));
            ui.label(&key);
            if ui
                .button("Assign Key…")
                .on_hover_text("Opens the Input Map on this pie's row: press the keys you want")
                .clicked()
            {
                self.execute(&format!("operandi.pie.assignKey {id}"));
            }
        });
        ui.horizontal(|ui| {
            if ui
                .button("Export Pie…")
                .on_hover_text("Saves this pie and every sub-pie it opens to one file")
                .clicked()
            {
                self.execute(&format!("operandi.pie.export {id}"));
            }
            if ui
                .button("Open Pie")
                .on_hover_text("Opens the pie at the pointer, as its key does")
                .clicked()
            {
                self.execute(&format!("operandi.pie.open {id}"));
            }
        });
    }

    /// Where slot `i` of the ring preview sits, in `area` scaled by `s`,
    /// at least `width` wide: like the pie's own buttons, a slot grows
    /// away from the centre for a long label, but never out of `area`.
    fn ring_rect(area: Rect, i: usize, s: f32, width: f32) -> Rect {
        let half = area.width() / 2. / s - RING_MARGIN;
        let least = pie_menu::label_rect(Pos2::ZERO, i, 0.);
        let most = if least.center().x == 0. {
            2. * half
        } else {
            half - least.left().abs().min(least.right().abs())
        };
        let r = pie_menu::label_rect(Pos2::ZERO, i, (width / s).min(most));
        Rect::from_min_max(
            area.center() + r.min.to_vec2() * s,
            area.center() + r.max.to_vec2() * s,
        )
    }

    /// The ring preview: the pie's name in the centre and its slots around
    /// it (UIC-313); click selects, drag onto another swaps.
    pub(super) fn pie_ring(&mut self, ui: &mut Ui, form: &Form, selected: Option<usize>) {
        let id = form.id.clone();
        let width = ui.available_width().max(200.);
        let s = (width / RING.x).min(1.);
        let pie = crate::pie_forms::pie_from_form(&self.forms, form);
        let font = FontId::proportional(RING_TEXT * s.max(RING_TEXT_MIN_SCALE));
        // The width each slot's whole label needs; the preview widens for
        // long ones into the room the column has.
        let slot_height = pie_menu::label_rect(Pos2::ZERO, 0, 0.).height() * s;
        let needs: [f32; SLOTS] = std::array::from_fn(|i| {
            let text = slot_text(pie.slot(i));
            let galley = one_line(ui.painter(), text, &font, theme::text(), f32::INFINITY);
            slot_label_inset(slot_height, pie.shows(i).0.is_some()) + galley.size().x + SLOT_INSET
        });
        let reach = (0..SLOTS)
            .map(|i| pie_menu::label_rect(Pos2::ZERO, i, needs[i] / s))
            .map(|r| r.left().abs().max(r.right().abs()))
            .fold(0., f32::max);
        let wanted = 2. * (reach + RING_MARGIN) * s;
        let size = vec2(wanted.min(width).max(RING.x * s), RING.y * s);
        let (area, _) = ui.allocate_exact_size(size, Sense::hover());
        let pictures = self.slot_pictures(ui.ctx(), &pie);
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 6., theme::chrome::background());
        // The name plate in the centre.
        let name = one_line(
            &painter,
            pie.title.clone(),
            &font,
            theme::text(),
            RING_NAME_WIDTH * s,
        );
        let plate = Rect::from_center_size(area.center(), name.size() + vec2(12., 6.));
        painter.rect(
            plate,
            plate.height() / 2.,
            theme::popup_fill(),
            Stroke::new(1.0f32, theme::border()),
            StrokeKind::Inside,
        );
        painter.galley(area.center() - name.size() / 2., name, theme::text());
        let mut hovered = None;
        let mut released_on = None;
        for (i, place) in PLACES.iter().enumerate() {
            let r = Self::ring_rect(area, i, s, needs[i]);
            let response = ui.interact(
                r,
                ui.id().with(("pie-slot", &id, i)),
                Sense::click_and_drag(),
            );
            self.form_editor.rects.insert(format!("{id}@{i}"), r);
            if response.hovered() {
                hovered = Some(i);
            }
            if response.clicked() {
                self.form_editor.selected = Some((id.clone(), Some(i)));
            }
            if response.drag_started() {
                self.form_editor.pie_drag = Some((id.clone(), i));
            }
            if ui.input(|inp| inp.pointer.any_released())
                && ui.input(|inp| inp.pointer.interact_pos().is_some_and(|p| r.contains(p)))
            {
                released_on = Some(i);
            }
            let entry = pie.slot(i);
            let status = entry.map(|e| self.slot_status(e, std::iter::once(id.as_str())));
            let lit = selected == Some(i);
            let dragging_here = self
                .form_editor
                .pie_drag
                .as_ref()
                .is_some_and(|(f, from)| *f == id && *from != i && hovered == Some(i));
            let (fill, text) = match status {
                None => (theme::chrome::background(), theme::weak_text()),
                Some(st) if st.unknown => (theme::popup_fill(), theme::error()),
                Some(st) if !st.enabled => (theme::popup_fill(), theme::disabled_text()),
                Some(_) => (theme::popup_fill(), theme::text()),
            };
            let stroke = if lit || dragging_here {
                Stroke::new(2.0f32, theme::orange())
            } else if status.is_some_and(|st| st.unknown) {
                Stroke::new(1.0f32, theme::error())
            } else {
                Stroke::new(1.0f32, theme::border())
            };
            painter.rect(r, 5. * s, fill, stroke, StrokeKind::Inside);
            // Centred, but clear of the icon when the label is long.
            let icon = pie.shows(i).0;
            let inset = slot_label_inset(r.height(), icon.is_some());
            let room = r.width() - inset - SLOT_INSET;
            let galley = one_line(&painter, slot_text(entry), &font, text, room);
            let cut = galley.elided;
            let at = r.center() - galley.size() / 2.;
            painter.galley(pos2(at.x.max(r.left() + inset), at.y), galley, text);
            if let Some(icon) = icon {
                let size = slot_icon_side(r.height());
                let ir = Rect::from_min_size(
                    pos2(r.left() + SLOT_INSET, r.center().y - size / 2.),
                    Vec2::splat(size),
                );
                pie_menu::paint_slot_icon(ui, ir, &icon, pictures[i], true);
            }
            let hint = match entry {
                Some(e) if e.sub.is_some() => format!("{place}: opens {}", e.command),
                Some(e) => format!("{place}: {}", e.command),
                None => format!("{place}: empty"),
            };
            // UIC-319: a label cut off with "…" is whole in the tooltip.
            response.on_hover_text(match entry {
                Some(e) if cut => format!("{}\n{hint}", e.label),
                _ => hint,
            });
        }
        if let Some(to) = released_on
            && let Some((f, from)) = self.form_editor.pie_drag.take()
            && f == id
            && from != to
        {
            self.execute(&format!("operandi.form.swap a:{from} b:{to} form:{id}"));
        }
        if ui.input(|i| !i.pointer.any_down()) {
            self.form_editor.pie_drag = None;
        }
    }

    /// Slot `i`'s editor: what it holds and its label and icon.
    pub(super) fn pie_slot_editor(&mut self, ui: &mut Ui, form: &Form, i: usize) {
        let id = form.id.clone();
        let control = form.controls.get(i).cloned();
        let kind = kind_of(control.as_ref());
        ui.label(RichText::new(format!("Slot {} · {}", i + 1, PLACES[i])).strong());
        let showing = self.pie_slot_showing(&id, i, kind);
        // What the slot holds.
        ui.horizontal(|ui| {
            ui.add_sized([96., 18.], egui::Label::new("Holds"));
            let mut picked = None;
            let label = |k: Kind| match k {
                Kind::Command => "Command",
                Kind::SubPie => "Sub-pie",
                Kind::Popover => "Panel popover",
                Kind::Empty => "Empty",
            };
            crate::controls::dropdown::ComboBox::from_id_salt(("pie-slot-kind", &id, i))
                .selected_text(label(showing))
                .show_ui(ui, |ui| {
                    for k in [Kind::Command, Kind::SubPie, Kind::Popover, Kind::Empty] {
                        if ui.selectable_label(k == showing, label(k)).clicked() {
                            picked = Some(k);
                        }
                    }
                });
            match picked {
                Some(Kind::Empty) if kind != Kind::Empty => {
                    self.form_editor.pie_kind = None;
                    self.execute(&format!("operandi.form.slot index:{i} form:{id}"));
                }
                // A command slot starts from the typed line below, a
                // sub-pie or a window from the pick below.
                Some(k) if k != showing => self.form_editor.pie_kind = Some((id.clone(), i, k)),
                _ => {}
            }
        });
        let shows_sub = showing == Kind::SubPie;
        let shows_line = showing == Kind::Command;
        if showing == Kind::Popover {
            self.pie_popover_pick(ui, &id, i, control.as_ref());
        }
        let label = control
            .as_ref()
            .map(|c| c.label.clone())
            .unwrap_or_default();
        if shows_line {
            self.pie_line_field(ui, &id, i, control.as_ref(), &label);
        }
        if shows_sub {
            let current = match control.as_ref().and_then(|c| c.form.as_ref()) {
                Some(FormRef::Id(sub)) => sub.clone(),
                _ => String::new(),
            };
            // UIC-310: only pies that don't lead back to this one.
            let choices: Vec<String> = self
                .pie_ids()
                .into_iter()
                .filter(|p| {
                    *p != pie_menu::LAYOUTS && !crate::pie_forms::would_loop(&self.forms, &id, p)
                })
                .collect();
            ui.horizontal(|ui| {
                ui.add_sized([96., 18.], egui::Label::new("Sub-pie"));
                let mut picked = None;
                crate::controls::dropdown::ComboBox::from_id_salt(("pie-slot-sub", &id, i))
                    .selected_text(if current.is_empty() {
                        "Choose a pie…"
                    } else {
                        current.as_str()
                    })
                    .show_ui(ui, |ui| {
                        if choices.is_empty() {
                            ui.weak("No other pie can go here");
                        }
                        for p in &choices {
                            if ui.selectable_label(*p == current, p).clicked() {
                                picked = Some(p.clone());
                            }
                        }
                    });
                if let Some(p) = picked
                    && p != current
                {
                    self.form_editor.pie_kind = None;
                    self.execute(&format!(
                        "operandi.form.slot index:{i} sub:{p} label:{} form:{id}",
                        word(&label)
                    ));
                }
            });
        }
        if kind != Kind::Empty {
            self.form_text_field(ui, "Label", &id, Some(i), "label", &label);
            // UIC-314: built-in icon, custom file, or none.
            if let Some(c) = &control {
                self.icon_picker(ui, &id, i, c);
            }
        }
    }

    /// What slot `i` of pie `id` shows its editor for: what it holds, or
    /// the kind just chosen for it before it holds one.
    fn pie_slot_showing(&self, id: &str, i: usize, kind: Kind) -> Kind {
        match &self.form_editor.pie_kind {
            Some((f, at, k)) if f == id && *at == i => *k,
            _ => kind,
        }
    }

    /// A panel-popover slot's choice: every panel a popover can show.
    /// Choosing one sets the slot's line, and its label when it had none
    /// or the old panel's name.
    fn pie_popover_pick(&mut self, ui: &mut Ui, id: &str, i: usize, control: Option<&Control>) {
        use crate::panel_popover::{PopPanel, line_panel};
        let current = control
            .and_then(|c| c.command.as_deref())
            .and_then(line_panel);
        let mut picked = None;
        ui.horizontal(|ui| {
            ui.add_sized([96., 18.], egui::Label::new("Panel"));
            crate::controls::dropdown::ComboBox::from_id_salt(("pie-slot-panel", id, i))
                .selected_text(current.as_ref().map_or("Choose a panel…", PopPanel::name))
                .show_ui(ui, |ui| {
                    for panel in PopPanel::all() {
                        if ui
                            .selectable_label(current.as_ref() == Some(&panel), panel.name())
                            .clicked()
                        {
                            picked = Some(panel);
                        }
                    }
                });
        });
        if let Some(panel) = picked
            && current.as_ref() != Some(&panel)
        {
            let old = control.map(|c| c.label.clone()).unwrap_or_default();
            let keep =
                !old.is_empty() && current.as_ref().map(PopPanel::name) != Some(old.as_str());
            let label = if keep { old } else { panel.name().to_owned() };
            self.form_editor.pie_kind = None;
            self.execute(&format!(
                "operandi.form.slot index:{i} line:{} label:{} form:{id}",
                word(&panel.line()),
                word(&label)
            ));
        }
    }

    /// Pick and History ▾ beside a Command field: Pick fills control `i`
    /// of `form` from the next button clicked (UIC-212's Pick); History
    /// offers recent lines, each set by `set_line`'s command (UIC-160).
    pub(super) fn command_sources(
        &mut self,
        ui: &mut Ui,
        form: &str,
        i: usize,
        set_line: impl Fn(&str) -> String,
    ) {
        let picking = self.pie_edit.pick.as_ref() == Some(&(form.to_owned(), i));
        let mut chosen = None;
        ui.horizontal(|ui| {
            ui.add_space(100.);
            if ui
                .add(crate::theme::lit::button(Button::new("Pick"), picking))
                .on_hover_text(
                    "Click, then click any toolbox, toolbar or menu button: its line and icon go here instead of it running. Esc or a right-click stops.",
                )
                .clicked()
            {
                self.execute(&format!("operandi.form.pick index:{i} form:{form}"));
            }
            let recent = self.recent_lines();
            ui.menu_button("History ▾", |ui| {
                if recent.is_empty() {
                    ui.weak("No commands run yet");
                }
                for line in recent {
                    if ui.button(&line).clicked() {
                        chosen = Some(line);
                        ui.close();
                    }
                }
            });
        });
        if let Some(line) = chosen {
            self.execute(&set_line(&line));
        }
    }

    /// The icon picker (UIC-314): a swatch opening Browse Icons (a
    /// searchable grid of the built-in icons), Choose File… for a custom
    /// picture, and Clear; the chosen name or file shows underneath.
    pub(super) fn icon_picker(&mut self, ui: &mut Ui, form: &str, i: usize, c: &Control) {
        let builtin = c.icon.as_deref().and_then(icons::Icon::from_slug);
        // The tool's own icon, worn when none is chosen (the canvas shows
        // it; Jason 2026-12-22 saw "No icon" beside it).
        let tool_icon = c
            .command
            .as_deref()
            .and_then(|line| crate::toolbox_form::control_icon(c, line));
        let picture = c
            .icon_file
            .clone()
            .and_then(|p| self.workbench_icon(ui.ctx(), &p));
        let mut picked: Option<String> = None;
        ui.horizontal(|ui| {
            ui.add_sized([96., 18.], egui::Label::new("Icon"));
            let swatch = ui
                .add_sized([28., 28.], Button::new(""))
                .on_hover_text("Browse Icons");
            self.form_editor
                .rects
                .insert("Browse Icons".into(), swatch.rect);
            let inner = swatch.rect.shrink(4.);
            match (&c.icon_file, picture, builtin.or(tool_icon)) {
                (Some(path), _, _) => pie_menu::paint_slot_icon(
                    ui,
                    inner,
                    &pie_menu::SlotIcon::File(path.clone()),
                    picture,
                    true,
                ),
                (None, _, Some(icon)) => icons::paint(ui, inner, icon),
                (None, _, None) => {
                    ui.painter().text(
                        inner.center(),
                        Align2::CENTER_CENTER,
                        "—",
                        FontId::proportional(12.),
                        theme::weak_text(),
                    );
                }
            }
            // Jason, 2026-12-22: it closed on a click in its search field
            // (a menu closes on any click) and the icons were tiny. Only a
            // click outside, a pick or Esc closes it now.
            egui::Popup::menu(&swatch)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    ui.set_width(BROWSE_WIDTH);
                    ui.label(RichText::new("Browse Icons").strong());
                    let edit = ui.add(
                        crate::controls::field_edit::singleline(&mut self.form_editor.icon_search)
                            .hint_text("Search icons")
                            .desired_width(ui.available_width()),
                    );
                    crate::numeric_tab::register(ui, &edit, None);
                    self.form_editor
                        .rects
                        .insert("Browse Icons search".into(), edit.rect);
                    let words: Vec<String> = self
                        .form_editor
                        .icon_search
                        .to_lowercase()
                        .split_whitespace()
                        .map(str::to_owned)
                        .collect();
                    // The studio's icons, stored by the name forms use.
                    let shown: Vec<(icons::Icon, &str)> = crate::rendered_icons::RENDERED
                        .iter()
                        .map(|(icon, _)| (*icon, icon.slug()))
                        .filter(|(_, slug)| {
                            let name = slug.replace(['-', '_'], " ");
                            !slug.is_empty() && words.iter().all(|w| name.contains(w.as_str()))
                        })
                        .collect();
                    egui::ScrollArea::vertical()
                        .max_height(BROWSE_HEIGHT)
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                for (icon, slug) in &shown {
                                    let r = ui
                                        .add_sized(
                                            [BROWSE_CELL, BROWSE_CELL],
                                            crate::theme::lit::button(
                                                Button::new(""),
                                                builtin == Some(*icon),
                                            ),
                                        )
                                        .on_hover_text(slug.replace(['-', '_'], " "));
                                    icons::paint(ui, r.rect.shrink(BROWSE_INSET), *icon);
                                    if r.clicked() {
                                        picked = Some((*slug).to_owned());
                                        ui.close();
                                    }
                                }
                            });
                            if shown.is_empty() {
                                ui.weak("No icon matches");
                            }
                        });
                });
            if ui.button("Choose File…").clicked() {
                self.execute(&format!("operandi.form.chooseIcon index:{i} form:{form}"));
            }
            let has = c.icon.is_some() || c.icon_file.is_some();
            if ui
                .gated(
                    crate::unavailable::unless(has, "No icon to clear"),
                    Button::new("Clear"),
                )
                .clicked()
            {
                self.execute(&format!("operandi.form.setIcon index:{i} form:{form}"));
            }
        });
        if let Some(slug) = picked {
            self.execute(&format!(
                "operandi.form.setIcon index:{i} name:{slug} form:{form}"
            ));
        }
        // What was chosen, read only.
        ui.horizontal(|ui| {
            ui.add_space(100.);
            match (&c.icon_file, &c.icon) {
                (Some(path), _) if !std::path::Path::new(path).exists() => {
                    ui.colored_label(theme::error(), format!("Missing file: {path}"));
                }
                (Some(path), _) => {
                    ui.weak(path);
                }
                (None, Some(slug)) if builtin.is_none() => {
                    ui.colored_label(theme::error(), format!("No icon called {slug}"));
                }
                (None, Some(slug)) => {
                    ui.weak(slug.replace('-', " "));
                }
                (None, None) if tool_icon.is_some() => {
                    ui.weak("The tool's own icon");
                }
                (None, None) => {
                    ui.weak("No icon");
                }
            }
        });
    }

    /// A command slot's line: typed (set on Enter or leaving the field) or
    /// picked from the Command History (UIC-160). The label stays.
    fn pie_line_field(
        &mut self,
        ui: &mut Ui,
        id: &str,
        i: usize,
        control: Option<&Control>,
        label: &str,
    ) {
        let current = control.and_then(|c| c.command.clone()).unwrap_or_default();
        let key = (id.to_owned(), Some(i), "pie-line".to_owned());
        let chosen = self
            .command_draft(ui, "Command", &key, &current)
            .map(|line| line.trim().to_owned())
            .filter(|line| *line != current && !line.is_empty());
        // Pick and History beside it; a line from either keeps a command
        // slot's label (a new slot shows its line until it gets one).
        let keep = if current.is_empty() { "" } else { label };
        let set = |line: &str| {
            format!(
                "operandi.form.slot index:{i} line:{} label:{} form:{id}",
                word(line),
                word(keep)
            )
        };
        self.command_sources(ui, id, i, set);
        if let Some(line) = chosen {
            self.form_editor.pie_kind = None;
            // A slot that was a command keeps its label; a new one shows
            // its line until it gets one.
            let label = if current.is_empty() { "" } else { label };
            self.execute(&format!(
                "operandi.form.slot index:{i} line:{} label:{} form:{id}",
                word(&line),
                word(label)
            ));
        }
        if !current.is_empty() && self.line_state(&current).is_none() {
            ui.colored_label(
                theme::error(),
                "No command has this line: the slot shows red and does nothing (UIC-221)",
            );
        }
    }

    /// The Command History's last distinct lines that worked, newest
    /// first, leaving out the Form Editor's own.
    pub(crate) fn recent_lines(&self) -> Vec<String> {
        self.history
            .log
            .records
            .iter()
            .rev()
            .filter(|r| {
                let l = r.line.to_ascii_lowercase();
                r.ok && !l.starts_with("operandi.form.") && !l.starts_with("operandi.pie.")
            })
            .map(|r| r.line.clone())
            .fold(Vec::new(), |mut v, l| {
                if !v.contains(&l) && v.len() < 20 {
                    v.push(l);
                }
                v
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A slot holds a panel popover when its line is `operandi.panel.popover
    /// panel:<id>` naming a panel; anything else is a plain command.
    #[test]
    fn popover_slots_are_panel_popover_lines() {
        let control = |line: &str| Control {
            command: Some(line.into()),
            ..Default::default()
        };
        assert_eq!(
            kind_of(Some(&control("operandi.panel.popover panel:items"))),
            Kind::Popover
        );
        assert_eq!(
            kind_of(Some(&control("operandi.panel.popover panel:nothing"))),
            Kind::Command
        );
        assert_eq!(kind_of(Some(&control("Toggle Grid"))), Kind::Command);
        assert_eq!(kind_of(None), Kind::Empty);
    }
}
