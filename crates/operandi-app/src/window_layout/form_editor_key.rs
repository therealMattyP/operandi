//! Assign Key for a button (Jason, 2026-12-22: "if I enter a shortcut in
//! there that differs from the regular shortcut.. what happens?"). The
//! button's old Shortcut field never set a key: it names the command
//! whose key the button shows. Assign Key opens the Input Map on the
//! button's own command line, waiting for keys, where keys are really
//! set; its clash banner warns when a key is taken (IM-35, UIC-311).
//!
//! `operandi.form.assignKey form:<id> index:<n>`.
use super::*;

/// The command that opens the Input Map on a button's line.
pub(crate) const COMMAND: &str = "operandi.form.assignKey";

impl Operandi {
    /// `operandi.form.assignKey`.
    pub(super) fn form_run_assign_key(
        &mut self,
        name: &str,
        rest: &str,
    ) -> std::result::Result<String, String> {
        let a = bound(name, rest, &["form", "index"])?;
        let id = self.editor_form(a[0].as_deref())?;
        let i = index_arg(a[1].as_deref(), "index")?;
        let line = self
            .forms
            .get(&id)
            .and_then(|f| f.controls.get(i))
            .and_then(|c| c.command.clone())
            .ok_or_else(|| format!("index:{i} in {id} isn't a button"))?;
        let line = line.trim().to_owned();
        if !self.show_bindings {
            self.open_input_map();
        }
        // Only this line's row shows, so the key goes where it was meant.
        self.input_map_ui.search = line.clone();
        self.input_map_ui.mode = None;
        self.input_map_ui.only_assigned = false;
        self.record_keys_for(line.clone());
        Ok(format!("Press the keys for {line} (Esc cancels)"))
    }

    /// The Inspector's Key line for a button: its key now and Assign Key.
    pub(super) fn form_key_row(&mut self, ui: &mut Ui, form: &str, i: usize, line: &str) {
        let key = self
            .bindings
            .get(line.trim())
            .filter(|k| !k.is_empty())
            .map(|k| input::display_chord(k))
            .unwrap_or_else(|| "no key".into());
        ui.horizontal(|ui| {
            ui.add_sized([96., 18.], egui::Label::new("Key"));
            ui.label(key);
            if ui
                .button("Assign Key…")
                .on_hover_text(
                    "Opens the Input Map on this button's command: press the keys you want",
                )
                .clicked()
            {
                self.execute(&format!("{COMMAND} index:{i} form:{form}"));
            }
        });
    }
}
