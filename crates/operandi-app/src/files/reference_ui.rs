//! Reference items in the app (USD roadmap step 4, #228;
//! operandi_core::reference_item): File > Reference… and Item > Add
//! Reference…, the `reference.*` commands, a click on a referenced file's
//! items selecting their Reference item, the Properties rows (file,
//! state, Reload, Make Local) and the note when a file changes on disk.
use crate::*;
use operandi_core::command_args;
use operandi_core::reference_item::{self, ReferenceEdit};
use std::path::Path;

/// How often linked files are checked for changes on disk.
const CHECK_EVERY: std::time::Duration = std::time::Duration::from_secs(2);

/// The commands `reference_canonical` reads.
pub(crate) const COMMANDS: [&str; 3] = ["reference.add", "reference.makeLocal", "reference.reload"];

thread_local! {
    /// When linked files were last checked, and which changed files the
    /// user was already told about.
    static CHECKED: std::cell::RefCell<(Option<std::time::Instant>, std::collections::BTreeSet<String>)> =
        Default::default();
}

impl Operandi {
    /// `reference.add`, `reference.makeLocal` and `reference.reload`.
    pub(crate) fn reference_canonical(&mut self, text: &str) -> bool {
        let Ok(args) = command::tokens(text) else {
            return false;
        };
        let Some(first) = args.first() else {
            return false;
        };
        let Some(name) = COMMANDS.into_iter().find(|c| c.eq_ignore_ascii_case(first)) else {
            return false;
        };
        if let Err(e) = self.reference_command(name, &args[1..]) {
            self.status = e;
        }
        true
    }

    fn reference_command(
        &mut self,
        name: &str,
        args: &[String],
    ) -> std::result::Result<(), String> {
        let id = |text: Option<&str>, what: &str| -> std::result::Result<Option<u64>, String> {
            text.map(|t| {
                t.trim()
                    .parse()
                    .map_err(|_| format!("{what} must be an item id, not {t}"))
            })
            .transpose()
        };
        match name {
            "reference.add" => {
                let bound = command_args::bind(name, args, &["filename", "parent"])?;
                let parent = id(bound[1], "parent")?;
                match bound[0] {
                    Some(path) => self.add_reference(Path::new(path), parent),
                    None => self.choose_reference_file(),
                }
            }
            "reference.makeLocal" => {
                let bound = command_args::bind(name, args, &["item"])?;
                let item = match id(bound[0], "item")? {
                    Some(item) => item,
                    None => reference_item::selected_references(&self.editor)
                        .first()
                        .map(|(id, _)| *id)
                        .ok_or("Select a Reference item to make local")?,
                };
                self.make_reference_local(item);
            }
            _ => {
                let bound = command_args::bind(name, args, &["item", "filename"])?;
                let item = match id(bound[0], "item")? {
                    Some(item) => Some((item, self.reference_file(item)?)),
                    None => None,
                };
                let files = reference_item::reload_files(&self.editor, item, bound[1])?;
                self.reload_reference_files(&files);
            }
        }
        Ok(())
    }

    /// The file Reference item `id` links.
    fn reference_file(&self, id: u64) -> std::result::Result<String, String> {
        self.editor
            .scene
            .item(id)
            .and_then(|i| i.reference.as_ref())
            .map(|r| r.file.clone())
            .ok_or(format!("Item {id} isn't a Reference item"))
    }

    /// File > Reference…: the Import panel's file types, then a link.
    pub(crate) fn choose_reference_file(&mut self) {
        let (folder, _) = file_chooser::split(&self.open_dialog_default());
        if !self.choose(
            file_chooser::Choose::Import { folder },
            file_chooser::Purpose::AddReference,
        ) {
            self.status = "No file panel is available to choose a file to reference".into();
        }
    }

    /// Link `path` as a new Reference item, selected (one undo step): at
    /// the top of the scene, or under `parent`.
    pub(crate) fn add_reference(&mut self, path: &Path, parent: Option<u64>) {
        let file = path.to_string_lossy().into_owned();
        let name = crate::preset_browser::folder_name(path);
        if self.run_ok(Command::Reference(ReferenceEdit::Add { file, parent })) {
            self.status = format!("Referenced {name}");
        }
    }

    /// Make Local: the Reference item's file contents become ordinary
    /// items under it (one undo step).
    pub(crate) fn make_reference_local(&mut self, id: u64) {
        if self.run_ok(Command::Reference(ReferenceEdit::MakeLocal { item: id })) {
            self.status = "Made the referenced items local".into();
        }
    }

    /// Read `files` again and say how that went.
    fn reload_reference_files(&mut self, files: &[String]) {
        for file in files {
            reference_item::reload(file);
            CHECKED.with(|c| c.borrow_mut().1.remove(file));
        }
        let missing = files
            .iter()
            .filter(|f| reference_item::content(f).is_err())
            .count();
        self.status = match (files.len(), missing) {
            (1, 0) => format!(
                "Reloaded {}",
                crate::preset_browser::folder_name(Path::new(&files[0]))
            ),
            (n, 0) => format!("Reloaded {n} referenced files"),
            (n, m) => format!("Reloaded {n} referenced files; {m} can't be read"),
        };
    }

    /// Item mode: a click that hits no document item but a referenced
    /// file's item selects its Reference item (those items aren't
    /// document items).
    pub(crate) fn pick_reference_member(&self, p: egui::Pos2, r: egui::Rect) -> Option<u64> {
        let scene = &self.editor.scene;
        if scene.selection.mode != operandi_core::Mode::Item
            || !scene.items.iter().any(|i| i.reference.is_some())
        {
            return None;
        }
        let shown = self
            .editor
            .evaluated(operandi_core::evaluate::Purpose::Display { base_edit: None });
        let surface = self.surface_cache.get(&shown, &self.subdivision_cache);
        let (id, _, _) = surface.pick(&self.camera, p, r)?;
        reference_item::member_reference(id)
            .filter(|id| scene.item(*id).is_some_and(|i| i.is_viewport_selectable()))
    }

    /// Properties rows for Reference item `id`: its file, whether it shows,
    /// and Reload and Make Local. Read-only text like an origin line
    /// (UIC-117); the buttons run the same commands as scripts (UIC-165).
    pub(crate) fn reference_rows(&mut self, ui: &mut egui::Ui, id: u64) {
        let Some(file) = self
            .editor
            .scene
            .item(id)
            .and_then(|i| i.reference.as_ref())
            .map(|r| r.file.clone())
        else {
            return;
        };
        let name = crate::preset_browser::folder_name(Path::new(&file));
        ui.weak(format!("Reference to {name}")).on_hover_text(&file);
        match reference_item::content(&file) {
            Ok(content) => {
                if reference_item::changed_on_disk(&file) {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        "The file changed on disk. Reload to see it.",
                    );
                } else {
                    let n = content.items.iter().filter(|i| i.is_mesh()).count();
                    ui.weak(format!("{n} mesh item{}", if n == 1 { "" } else { "s" }));
                }
            }
            Err(e) => {
                ui.colored_label(ui.visuals().error_fg_color, format!("Missing: {e}"));
            }
        }
        ui.horizontal(|ui| {
            if ui
                .button("Reload")
                .on_hover_text("Read the file again (reference.reload)")
                .clicked()
            {
                self.reload_reference_files(std::slice::from_ref(&file));
            }
            if ui
                .button(reference_item::MAKE_LOCAL)
                .on_hover_text(
                    "Turn the referenced items into ordinary items you can edit (reference.makeLocal)",
                )
                .clicked()
            {
                self.make_reference_local(id);
            }
        });
    }

    /// Every couple of seconds, say once when a linked file changed on
    /// disk (the Properties rows keep saying it until Reload).
    pub(crate) fn notice_changed_references(&mut self) {
        let files: Vec<String> = self
            .editor
            .scene
            .items
            .iter()
            .filter_map(|i| i.reference.as_ref().map(|r| r.file.clone()))
            .collect();
        if files.is_empty() {
            return;
        }
        let now = std::time::Instant::now();
        let due = CHECKED.with(|c| {
            let mut c = c.borrow_mut();
            let due = c.0.is_none_or(|t| now.duration_since(t) >= CHECK_EVERY);
            if due {
                c.0 = Some(now);
            }
            due
        });
        if !due {
            return;
        }
        for file in files {
            if reference_item::changed_on_disk(&file)
                && CHECKED.with(|c| c.borrow_mut().1.insert(file.clone()))
            {
                self.status = format!(
                    "{} changed on disk: select its Reference item and Reload to see it",
                    crate::preset_browser::folder_name(Path::new(&file))
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prop(dir: &Path) -> std::path::PathBuf {
        let a = crate::tests::box_app();
        let file = dir.join("prop.opscene");
        operandi_core::persistence::save(&file, &a.editor.scene).unwrap();
        file
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "operandi-reference-ui-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The commands do what the menus and buttons do: add (one undo
    /// step), reload, make local; a bad file says why.
    #[test]
    fn reference_commands_add_reload_and_make_local() {
        let dir = scratch("commands");
        let file = prop(&dir);
        let mut a = crate::tests::box_app();
        let count = a.editor.scene.items.len();
        let undo = a.editor.history.undo.len();
        a.execute(&format!("reference.add filename:\"{}\"", file.display()));
        assert_eq!(a.editor.history.undo.len(), undo + 1, "{}", a.status);
        assert_eq!(a.editor.scene.items.len(), count + 1);
        assert_eq!(a.status, "Referenced prop.opscene");
        let id = a.editor.scene.selection.item.unwrap();
        assert!(a.editor.scene.item(id).unwrap().reference.is_some());

        a.execute("reference.reload");
        assert_eq!(a.status, "Reloaded prop.opscene");
        assert_eq!(
            a.editor.history.undo.len(),
            undo + 1,
            "Reload isn't an undo step"
        );

        a.execute("reference.makeLocal");
        assert!(
            a.editor.scene.item(id).unwrap().reference.is_none(),
            "{}",
            a.status
        );
        assert!(a.editor.scene.items.len() > count + 1);

        // A second one goes to the top even with a local item selected,
        // or under the item parent names; reload by item.
        let local = a
            .editor
            .scene
            .items
            .iter()
            .rev()
            .find(|i| i.parent == Some(id))
            .unwrap()
            .id;
        a.execute(&format!("select.item item:{local}"));
        a.execute(&format!("reference.add filename:\"{}\"", file.display()));
        let top = a.editor.scene.selection.item.unwrap();
        assert_eq!(
            a.editor.scene.item(top).unwrap().parent,
            None,
            "{}",
            a.status
        );
        a.execute(&format!(
            "reference.add filename:\"{}\" parent:{id}",
            file.display()
        ));
        let under = a.editor.scene.selection.item.unwrap();
        assert_eq!(
            a.editor.scene.item(under).unwrap().parent,
            Some(id),
            "{}",
            a.status
        );
        a.execute(&format!("reference.reload item:{under}"));
        assert_eq!(a.status, "Reloaded prop.opscene");
        a.execute("reference.reload item:9999");
        assert!(a.status.contains("isn't a Reference item"), "{}", a.status);

        a.execute(&format!(
            "reference.add filename:\"{}\"",
            dir.join("nope.usda").display()
        ));
        assert!(a.status.contains("missing"), "{}", a.status);
        std::fs::remove_dir_all(dir).ok();
    }
}
