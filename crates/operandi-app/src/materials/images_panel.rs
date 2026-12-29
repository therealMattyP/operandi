//! The Images panel (spec MIT-34..45, issue #1743): every image in the
//! scene as a list, on the shared tree list (UI bible §10, UIC-130). It is
//! one of the Right Viewport's content icons (window_pie.rs) and a panel
//! like any other ("+" menu, Window menu).
//!
//! - Columns: Name, then the picture's pixel size and file format
//!   (MIT-35 full layout). Hovering a row shows its file path (MIT-07).
//! - Double-click shows the image in the Image Preview window (MIT-37,
//!   IP-01; image_preview.rs), not in the Render window.
//! - Right-click: Rename, Delete | Reload, Replace… | Open Image Folder
//!   (the part of MIT-38's menu Operandi has). Empty space: Load Image…,
//!   Load Sequence….
//! - A picked image sequence shows its settings above the list
//!   (image_sequence_ui.rs).
//! - Every change is a command line (UIC-160): `operandi.clip.rename`,
//!   `operandi.clip.delete`, `operandi.clip.replace`, `clip.reload`,
//!   `clip.addStill`; each scene change is one undo step.
//! - Delete asks first while a layer, Backdrop or camera shows the image
//!   (MIT-42).
//! - Reload reads the file again, and also brings a picture back once a
//!   missing file is there again (Jason, MIT-Q3).
//!
//! Not built yet (MIT-35/36): the gallery and thumbnail modes, sorting,
//! star ratings and keyword search; Save/Export entries (MIT-38).
use crate::tree_list::{self, ClickHow, Column, RowIcon, Selected, TreeEvent, TreeHooks};
use crate::tree_list::{TreeRow, TreeSpec};
use crate::*;

/// The panel's view state (not part of the document, not undone).
#[derive(Default)]
pub(crate) struct ImagesPanel {
    pub tree: tree_list::TreeState<u64>,
    /// The picked image, by id.
    pub picked: Option<u64>,
    /// An image waiting for Delete's confirmation (MIT-42).
    pub confirm_delete: Option<u64>,
}

const LOAD_SEQUENCE_TIP: &str =
    "Add numbered picture files (such as fire.0001.png) as one moving image; pick any one of them";

/// Size and Format columns' starting widths.
const SIZE_WIDTH: f32 = 76.;
const FORMAT_WIDTH: f32 = 48.;

fn spec() -> TreeSpec {
    TreeSpec {
        id: "images-tree",
        columns: vec![
            Column::name(),
            Column::value("Size", SIZE_WIDTH, "The picture's size in pixels"),
            Column::value("Format", FORMAT_WIDTH, "The picture's file type"),
        ],
        own_search: false,
        last_fills: false,
    }
}

/// The file type shown in the Format column: the extension, in capitals.
pub(crate) fn format_label(path: &str) -> String {
    std::path::Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_uppercase())
        .unwrap_or_default()
}

/// How a command line names an image: by name, in braces.
fn image_arg(name: &str) -> String {
    format!("image:{{{name}}}")
}

/// The list's cells and menus.
struct Hooks<'a> {
    app: &'a mut Operandi,
}

impl TreeHooks<u64> for Hooks<'_> {
    fn cell(&mut self, ui: &mut Ui, column: usize, key: u64, rect: Rect) {
        let Some(image) = self.app.editor.scene.images.iter().find(|i| i.id == key) else {
            return;
        };
        let text = match column {
            1 => format!("{} × {}", image.width, image.height),
            _ => format_label(&image.path),
        };
        ui.painter().text(
            rect.left_center() + vec2(3., 0.),
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(10.),
            theme::text(),
        );
    }
    fn has_row_menu(&self, key: u64) -> bool {
        self.app.editor.scene.images.iter().any(|i| i.id == key)
    }
    fn row_menu(&mut self, ui: &mut Ui, key: u64, rename: &mut dyn FnMut()) {
        self.app.menu_owned_input = true;
        let Some(image) = self
            .app
            .editor
            .scene
            .images
            .iter()
            .find(|i| i.id == key)
            .cloned()
        else {
            return;
        };
        if ui.button("Rename…").clicked() {
            rename();
            ui.close();
        }
        if ui
            .button("Delete")
            .on_hover_text("Remove this image from the scene; the file stays on disk")
            .clicked()
        {
            self.app.delete_image(key);
            ui.close();
        }
        ui.separator();
        if ui
            .button("Reload")
            .on_hover_text("Read the picture file again")
            .clicked()
        {
            self.app.execute(&format!("clip.reload {{{}}}", image.name));
            ui.close();
        }
        if ui
            .button("Replace…")
            .on_hover_text("Pick another picture file for everything that shows this image")
            .clicked()
        {
            self.app.choose_clip_file(Some(key), &image.path);
            ui.close();
        }
        ui.separator();
        if ui
            .button("Open Image Folder")
            .on_hover_text(crate::image_viewer_ui::reveal_label())
            .clicked()
        {
            if let Err(e) = crate::bug_report::reveal(std::path::Path::new(&image.path)) {
                self.app.status = format!("Couldn't show the picture: {e}");
            }
            ui.close();
        }
    }
    fn has_empty_menu(&self) -> bool {
        true
    }
    fn empty_menu(&mut self, ui: &mut Ui) {
        self.app.menu_owned_input = true;
        if ui
            .button("Load Image…")
            .on_hover_text("Add a picture file to the scene's images")
            .clicked()
        {
            self.app.choose_clip_file(None, "");
            ui.close();
        }
        if ui
            .button("Load Sequence…")
            .on_hover_text(LOAD_SEQUENCE_TIP)
            .clicked()
        {
            self.app.choose_image_sequence();
            ui.close();
        }
    }
}

impl Operandi {
    /// The panel (`PanelKind::Images`).
    pub(crate) fn images_panel(&mut self, ui: &mut Ui, _area: Rect) {
        let mut panel = std::mem::take(&mut self.images_panel);
        let images = self.editor.scene.images.clone();
        panel
            .picked
            .take_if(|id| !images.iter().any(|i| i.id == *id));
        let (mut load, mut load_sequence) = (false, false);
        tree_list::tool_row(ui, &mut panel.tree, true, |ui, side| {
            if side == tree_list::Side::Left {
                load = ui
                    .button("Load Image…")
                    .on_hover_text("Add a picture file to the scene's images")
                    .clicked();
                load_sequence = ui
                    .button("Load Sequence…")
                    .on_hover_text(LOAD_SEQUENCE_TIP)
                    .clicked();
            }
        });
        // A picked sequence's settings, above the list so a long list
        // can't push them out of the panel.
        self.image_sequence_rows(ui, panel.picked);
        if images.is_empty() {
            ui.weak("No images in this scene. Click Load Image… to add one.");
        }
        let rows: Vec<TreeRow<u64>> = images
            .iter()
            .map(|image| {
                let mut row = TreeRow::new(image.id, 0, image.name.clone(), 3);
                row.icon = RowIcon::Icon(crate::icons::Icon::AddColorTexture);
                row.selected = if panel.picked == Some(image.id) {
                    Selected::Primary
                } else {
                    Selected::No
                };
                row.renamable = true;
                row.tip = Some(image.path.clone());
                row.cells = vec![
                    tree_list::Cell::Empty,
                    tree_list::Cell::Custom,
                    tree_list::Cell::Custom,
                ];
                row
            })
            .collect();
        let mut editors = std::mem::take(&mut self.text_editors);
        let events = tree_list::show(
            ui,
            &spec(),
            &mut panel.tree,
            &rows,
            &mut Hooks { app: self },
            &mut editors,
        );
        self.text_editors = editors;
        for event in events {
            self.images_event(&mut panel, event);
        }
        self.images_panel = panel;
        if load {
            self.choose_clip_file(None, "");
        }
        if load_sequence {
            self.choose_image_sequence();
        }
        self.image_delete_dialog(ui.ctx());
    }

    pub(super) fn images_event(&mut self, panel: &mut ImagesPanel, event: TreeEvent<u64>) {
        let name_of = |a: &Operandi, id: u64| {
            a.editor
                .scene
                .images
                .iter()
                .find(|i| i.id == id)
                .map(|i| (i.name.clone(), i.path.clone()))
        };
        match event {
            TreeEvent::Click { key, how } => {
                panel.picked = match how {
                    ClickHow::Toggle if panel.picked == Some(key) => None,
                    _ => Some(key),
                };
            }
            // MIT-37, IP-01: double-click shows the image in the Image
            // Preview (never the Render window's history, IP-02).
            TreeEvent::DoubleClick(key) => {
                if let Some((_, path)) = name_of(self, key) {
                    self.show_image_preview(std::path::Path::new(&path), Some(key));
                }
            }
            TreeEvent::Rename { key, name } => {
                let name = name.trim();
                if let Some((from, _)) = name_of(self, key)
                    && !name.is_empty()
                    && name != from
                {
                    self.execute(&format!(
                        "operandi.clip.rename {} name:{{{name}}}",
                        image_arg(&from)
                    ));
                }
            }
            _ => {}
        }
    }

    /// Delete on an image: at once when nothing shows it, otherwise after
    /// the question (MIT-42).
    pub(crate) fn delete_image(&mut self, id: u64) {
        let Some(image) = self.editor.scene.images.iter().find(|i| i.id == id) else {
            return;
        };
        if image_users(&self.editor.scene, id) == 0 {
            let line = format!("operandi.clip.delete {}", image_arg(&image.name));
            self.execute(&line);
        } else {
            self.images_panel.confirm_delete = Some(id);
        }
    }

    /// Delete's question while one is waiting.
    fn image_delete_dialog(&mut self, ctx: &Context) {
        let Some(id) = self.images_panel.confirm_delete else {
            return;
        };
        let Some(image) = self
            .editor
            .scene
            .images
            .iter()
            .find(|i| i.id == id)
            .cloned()
        else {
            self.images_panel.confirm_delete = None;
            return;
        };
        let users = image_users(&self.editor.scene, id);
        let message = format!(
            "Delete the image {}? {users} layer{} or item{} show it; they keep their settings \
             and show no image.",
            image.name,
            if users == 1 { "" } else { "s" },
            if users == 1 { "" } else { "s" },
        );
        match self.show_confirm(ctx, "Delete Image", &message, &[]) {
            form::Outcome::Ok => {
                self.images_panel.confirm_delete = None;
                self.execute(&format!("operandi.clip.delete {}", image_arg(&image.name)));
            }
            form::Outcome::Open => {}
            _ => self.images_panel.confirm_delete = None,
        }
    }

    /// Load Image… (`replace` none) or Replace… on image `replace`: the
    /// file panel, opening in `near`'s folder.
    pub(crate) fn choose_clip_file(&mut self, replace: Option<u64>, near: &str) {
        let folder = std::path::Path::new(near)
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_default();
        let purpose = match replace {
            Some(id) => crate::file_chooser::Purpose::ClipReplace(id),
            None => crate::file_chooser::Purpose::ClipLoad,
        };
        if !self.choose(crate::file_chooser::Choose::Image { folder }, purpose) {
            self.status = "No file panel is available to choose a picture".into();
        }
    }

    /// A picture picked for Load Image… or Replace….
    pub(crate) fn clip_file_chosen(&mut self, replace: Option<u64>, path: &std::path::Path) {
        let file = path.to_string_lossy();
        match replace.and_then(|id| self.editor.scene.images.iter().find(|i| i.id == id)) {
            Some(image) => {
                let line = format!(
                    "operandi.clip.replace {} filename:{{{file}}}",
                    image_arg(&image.name)
                );
                self.execute(&line);
            }
            None => {
                // Files the scene will refer to go into the project first,
                // as for an Image Map's picture.
                let path = self.adopt_file(crate::project_files::SOURCE_IMAGES, path);
                let file = path.to_string_lossy();
                self.execute(&format!("clip.addStill filename:{{{file}}}"));
            }
        }
    }
}

/// How many layers, Backdrops and camera backgrounds show image `id`.
pub(crate) fn image_users(scene: &operandi_core::Scene, id: u64) -> usize {
    let layers = scene
        .shader_tree
        .nodes
        .iter()
        .filter(|n| scene.shader_tree.layer_image(n.id) == Some(id))
        .count();
    let items = scene
        .items
        .iter()
        .filter(|i| {
            i.backdrop.as_ref().is_some_and(|b| b.image == Some(id))
                || i.camera
                    .as_ref()
                    .is_some_and(|c| c.background.image == Some(id))
        })
        .count();
    layers + items
}
