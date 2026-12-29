//! The Form Editor's left column (UIC-213, redesign 2026-12-20): the
//! Library. Groups of forms, each form by its name with its id after it
//! in grey and a dot when it has the user's changes; a sub-form sits
//! indented under the form that places it. Click a form to open it in the
//! middle. A group unfolds once when the search text changes or a form in
//! it gets selected, and is never held open, so its arrow always works
//! (#1836). Search matches ids, names, control labels and command lines.
use super::*;

/// How far each level of sub-form is indented.
const INDENT: f32 = 14.;

impl Operandi {
    /// The Library: the search-filtered groups and their forms.
    pub(super) fn form_editor_library(&mut self, ui: &mut Ui) {
        ui.label(
            RichText::new("LIBRARY")
                .small()
                .strong()
                .color(theme::weak_text()),
        );
        let tree = self.form_tree();
        let reveal = self.form_editor_reveal();
        let reveal_group = reveal.as_deref().map(|f| self.form_group(f));
        let new_search = self.form_editor.search != self.form_editor.searched;
        if new_search {
            self.form_editor.searched = self.form_editor.search.clone();
        }
        let searching = !self.form_editor.search.trim().is_empty();
        if searching && tree.is_empty() {
            ui.weak("Nothing matches.");
        }
        egui::ScrollArea::vertical()
            .id_salt("form-editor-library")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (group, ids) in tree {
                    // Unfolded once (new search, newly selected form), never
                    // held open, so its arrow can fold it again (#1836).
                    let unfold = (searching && new_search) || reveal_group.as_ref() == Some(&group);
                    let header = egui::CollapsingHeader::new(
                        RichText::new(format!("{group}  {}", ids.len())).strong(),
                    )
                    .id_salt(("form-group", &group))
                    .default_open(group != "Toolbox")
                    .open(unfold.then_some(true))
                    .show(ui, |ui| {
                        for (id, depth) in self.library_order(&ids) {
                            self.library_row(ui, &id, depth);
                        }
                    });
                    self.form_editor
                        .rects
                        .insert(format!("group:{group}"), header.header_response.rect);
                }
            });
    }

    /// `ids` with each sub-form right under the form that places it, and
    /// how deep it sits (a form placed nowhere in the list is at 0).
    fn library_order(&self, ids: &[String]) -> Vec<(String, usize)> {
        let parent = |id: &str| self.form_parent(id).filter(|p| ids.contains(p));
        let mut out: Vec<(String, usize)> = Vec::new();
        let mut stack: Vec<(String, usize)> = ids
            .iter()
            .rev()
            .filter(|id| parent(id).is_none())
            .map(|id| (id.clone(), 0))
            .collect();
        while let Some((id, depth)) = stack.pop() {
            if out.iter().any(|(o, _)| *o == id) {
                continue;
            }
            let children: Vec<String> = self
                .forms
                .get(&id)
                .map(|f| {
                    f.controls
                        .iter()
                        .filter_map(|c| match &c.form {
                            Some(FormRef::Id(s)) if ids.contains(s) => Some(s.clone()),
                            _ => None,
                        })
                        .collect()
                })
                .unwrap_or_default();
            out.push((id, depth));
            for child in children.into_iter().rev() {
                stack.push((child, depth + 1));
            }
        }
        // Anything left (sub-forms whose parent loops back) at the top.
        for id in ids {
            if !out.iter().any(|(o, _)| o == id) {
                out.push((id.clone(), 0));
            }
        }
        out
    }

    /// One form in the Library: its name, its id in grey, the changed dot.
    fn library_row(&mut self, ui: &mut Ui, id: &str, depth: usize) {
        let Some(form) = self.forms.get(id) else {
            return;
        };
        let title = super::canvas::form_title(form);
        let changed = self.forms.is_changed(id);
        // A row or button stack selected inside a form lights that form.
        let on = self
            .form_editor
            .selected
            .as_ref()
            .is_some_and(|(f, _)| crate::form::inline_path::root(f) == id);
        let mut text = egui::text::LayoutJob::default();
        let body = TextStyle::Body.resolve(ui.style());
        let small = TextStyle::Small.resolve(ui.style());
        text.append(
            &title,
            0.,
            egui::TextFormat::simple(body.clone(), theme::text()),
        );
        if title != id {
            text.append(
                &format!("  {id}"),
                0.,
                // On the selection's highlight the grey id can't be read
                // (Jason, 2026-12-22), so it takes the name's colour there.
                egui::TextFormat::simple(
                    small,
                    if on {
                        theme::text()
                    } else {
                        theme::weak_text()
                    },
                ),
            );
        }
        if changed {
            text.append("  ●", 0., egui::TextFormat::simple(body, theme::orange()));
        }
        let r = ui
            .horizontal(|ui| {
                ui.add_space(depth as f32 * INDENT);
                ui.add(egui::Button::selectable(on, text).truncate())
            })
            .inner;
        self.form_editor.rects.insert(id.to_owned(), r.rect);
        let r = r.on_hover_text(if changed {
            format!("{id} · has your changes")
        } else {
            id.to_owned()
        });
        if r.clicked() {
            self.form_editor.selected = Some((id.to_owned(), None));
        }
    }
}
