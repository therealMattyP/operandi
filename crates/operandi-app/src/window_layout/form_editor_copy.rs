//! Copy from Screen (Jason, 2026-12-22: "just pressing a +Button then
//! clicking the toolbar button you want to copy it would be great"). From
//! the pop-up of the Add row's Button entry, click any toolbox, tool bar
//! or menu button in the app and a copy of it (its command, label, icon
//! and tooltip) lands where a new button would go. The clicked button
//! doesn't run and stays where it is. Copying stays on, each copy going
//! after the last, until Esc or a right-click.
//!
//! `operandi.form.copyButton form:<id> index:<n> [on:]` turns it on for
//! that place. It works with every button that runs a command line (the
//! same buttons Pick and Find on Screen take); fields, sliders, colour
//! swatches and the 3D view's handles aren't buttons and can't be copied.
use super::*;

/// The command that turns Copy from Screen on or off.
pub(crate) const COMMAND: &str = "operandi.form.copyButton";

impl Operandi {
    /// `operandi.form.copyButton`.
    pub(super) fn form_run_copy_button(
        &mut self,
        name: &str,
        rest: &str,
    ) -> std::result::Result<String, String> {
        let a = bound(name, rest, &["form", "index", "on"])?;
        let id = self.editor_form(a[0].as_deref())?;
        let len = self.forms.get(&id).map_or(0, |f| f.controls.len());
        let at = match a[1].as_deref() {
            Some(i) => index_arg(Some(i), "index")?.min(len),
            None => len,
        };
        let on = match a[2].as_deref() {
            Some(v) => operandi_core::command_args::boolean("on", v)?,
            None => self.form_editor.copy_to.is_none(),
        };
        // The click that turned it on isn't a copy.
        self.workbench.click_now = false;
        if !on {
            self.form_editor.copy_to = None;
            return Ok("Copy from Screen is off".into());
        }
        self.pie_edit.pick = None;
        self.form_editor.copy_to = Some((id.clone(), at));
        Ok(format!(
            "Copy from Screen: click any button to copy it into {} (Esc stops)",
            self.form_title_of(&id)
        ))
    }

    /// Whether Copy from Screen is on.
    pub(crate) fn form_copying(&self) -> bool {
        self.form_editor.copy_to.is_some()
    }

    /// Start of a frame: Esc or a right-click stops copying.
    pub(crate) fn form_copy_frame_begin(&mut self, ctx: &Context) {
        if self.form_editor.copy_to.is_none() {
            return;
        }
        let right = ctx.input(|i| i.pointer.secondary_clicked());
        if right || ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.form_editor.copy_to = None;
            self.status = "Copy from Screen is off".into();
        }
    }

    /// A button's line clicked while copying: a copy of the button goes
    /// into the form instead of it running. True when it was taken.
    pub(crate) fn form_copy_take(&mut self, line: &str) -> bool {
        let Some((form, at)) = self.form_editor.copy_to.clone() else {
            return false;
        };
        if !self.workbench_clicked_now() {
            return false;
        }
        let line = line.trim();
        let lower = line.to_ascii_lowercase();
        // The Form Editor's own buttons still work while copying.
        if ["operandi.form.", "operandi.pie.", "operandi.workbench."]
            .iter()
            .any(|p| lower.starts_with(p))
        {
            return false;
        }
        self.workbench.click_now = false;
        let control = self.copied_button(line);
        match self.form_insert(&form, Some(at), control) {
            Ok(status) => {
                // The next copy goes after this one.
                self.form_editor.copy_to = Some((form, at + 1));
                self.status = format!("{status} (copying: click another, Esc stops)");
            }
            Err(e) => {
                self.form_editor.copy_to = None;
                self.last_failure = Some(e.clone());
                self.status = e;
            }
        }
        true
    }

    /// A copy of the button that runs `line`: the first form control
    /// running it, whole (label, icon, tooltip, look), else a plain button
    /// wearing its tool's name and icon.
    fn copied_button(&self, line: &str) -> Control {
        let found = self
            .forms
            .ids()
            .into_iter()
            .filter_map(|id| self.forms.get(id))
            .filter(|f| !f.workbench)
            .flat_map(all_buttons)
            .find(|c| c.command.as_deref() == Some(line));
        if let Some(c) = found {
            return c;
        }
        let (label, icon, icon_file) = self.picked_face(line);
        Control {
            command: Some(line.to_owned()),
            label,
            icon,
            icon_file,
            ..Default::default()
        }
    }

    /// A form's name for the status line.
    fn form_title_of(&self, id: &str) -> String {
        self.forms
            .get(id)
            .map(canvas::form_title)
            .unwrap_or_else(|| id.to_owned())
    }
}

/// Every button of `form`, those inside its rows and stacks too.
fn all_buttons(form: &Form) -> Vec<Control> {
    let mut out = Vec::new();
    for c in &form.controls {
        if c.command.is_some() {
            out.push(c.clone());
        } else if let Some(FormRef::Inline(inner)) = &c.form {
            out.extend(all_buttons(inner));
        }
    }
    out
}
