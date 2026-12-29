//! Shared links (Jason, 2026-12-22, after editing a Dynamic Toolbox group
//! next to the "Vertex ▸" link): a control that places another form by
//! its id is a link, so an edit made after opening it changes that form
//! everywhere it shows, the toolbox's own tab included. The Inspector and
//! the canvas header say so before an edit, and Make My Own Copy swaps
//! the link for a copy written inside the form, which then changes alone.
//!
//! `operandi.form.makeCopy form:<id> index:<n>` swaps the link at `n`.
use super::*;
use crate::form::inline_path as ip;

/// The command that swaps a link for a copy.
pub(crate) const COMMAND: &str = "operandi.form.makeCopy";

impl Operandi {
    /// `operandi.form.makeCopy`.
    pub(super) fn form_run_make_copy(
        &mut self,
        name: &str,
        rest: &str,
    ) -> std::result::Result<String, String> {
        let a = bound(name, rest, &["form", "index"])?;
        let id = self.editor_form(a[0].as_deref())?;
        let i = index_arg(a[1].as_deref(), "index")?;
        let linked = match self.forms.get(&id).and_then(|f| f.controls.get(i)) {
            Some(Control {
                form: Some(FormRef::Id(sub)),
                ..
            }) => sub.clone(),
            Some(_) => return Err(format!("index:{i} in {id} isn't a link to a form")),
            None => return Err(format!("{id} has nothing at index:{i}")),
        };
        let mut copy = self
            .forms
            .get(&linked)
            .cloned()
            .ok_or_else(|| format!("there is no form {linked}"))?;
        copy.id = String::new();
        copy.exported = false;
        let title = super::canvas::form_title(&copy);
        let status = self.form_edit(&id, |f| {
            f.controls[i].form = Some(FormRef::Inline(Box::new(copy)));
            Ok(format!("{title} is now your own copy in {}", f.id))
        })?;
        self.form_editor.selected = Some((ip::child(&id, i), None));
        Ok(status)
    }

    /// The Inspector's note on a link at `i` in `form`, with Make My Own
    /// Copy.
    pub(super) fn form_link_note(&mut self, ui: &mut Ui, form: &str, i: usize, sub: &str) {
        let name = self
            .forms
            .get(sub)
            .map(super::canvas::form_title)
            .unwrap_or_else(|| sub.to_owned());
        ui.colored_label(
            theme::orange(),
            format!(
                "A link to {name}, a form of its own. Changing what's in it changes {name} everywhere it shows."
            ),
        );
        if ui
            .button("Make My Own Copy")
            .on_hover_text(format!(
                "Puts a copy of {name} here instead, so changes stay in this form"
            ))
            .clicked()
        {
            self.execute(&format!("{COMMAND} index:{i} form:{form}"));
        }
    }

    /// The canvas header's warning when the open form is linked from
    /// another form: an edit here shows there too.
    pub(super) fn form_link_banner(&self, ui: &mut Ui, id: &str) {
        if ip::is_inline(id) {
            return;
        }
        let Some(parent) = self.form_parent(id) else {
            return;
        };
        let parent = self
            .form_at(&parent)
            .map(|f| super::canvas::form_title(&f))
            .unwrap_or(parent);
        ui.colored_label(
            theme::orange(),
            format!(
                "Shared: {parent} links to this form, and so may others. Changes here show everywhere it's used. To change it for {parent} only, select the link there and use Make My Own Copy."
            ),
        );
    }
}
