//! The preset browser's Folders layout (Jason 2026-12-20): no folder tree;
//! the contents fill the browser, the shown folder's subfolders come first
//! as big folder tiles (a "(parent)" tile before them goes back up), then
//! its files; a path drop-down at the top left says where you are. The
//! footer's layout toggle and `operandi.pbview.layout` switch between this
//! and the tree.
//!
//! Folder tiles act like the tree's rows: double-click opens one, a click
//! highlights it, right-click has the folder's menu (PB-121), and items or
//! materials dragged onto one save there (PB-120).
//!
//! The two tile renders share a silhouette. Selection stays on the tile background (UIC-23).
use super::*;
use crate::preset_browser::{BrowserLayout, PresetBrowser};

/// The layout toggle's icon size, points: the toolbar's small icon size,
/// clamped to the footer row's height.
const LAYOUT_ICON: f32 = 16.;
/// The corner rounding of the lit toggle's accent fill, points.
const LIT_CORNER: f32 = 2.;

/// One folder tile before the files in the Folders layout.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FolderTile {
    pub path: PathBuf,
    /// The "(parent)" tile: goes up to `path`.
    pub parent: bool,
}

impl PresetBrowser {
    /// Every root in the tree's order: the user's, the Basics, then the
    /// online libraries that are on.
    pub(crate) fn all_roots(&self) -> Vec<PathBuf> {
        let mut roots: Vec<PathBuf> = self.roots.iter().map(|r| r.path.clone()).collect();
        roots.extend(self.basics.clone());
        roots.extend(self.online_roots.iter().map(|(r, _)| r.clone()));
        roots
    }

    /// The root `folder` is in (the deepest, when roots nest).
    pub(crate) fn root_of(&self, folder: &Path) -> Option<PathBuf> {
        self.all_roots()
            .into_iter()
            .filter(|r| folder.starts_with(r))
            .max_by_key(|r| r.components().count())
    }

    /// The shown folder and the folders above it up to its root, root
    /// first: the path drop-down's top part.
    pub(crate) fn folder_chain(&self) -> Vec<PathBuf> {
        let Some(folder) = self.folder.clone() else {
            return Vec::new();
        };
        let Some(root) = self.root_of(&folder) else {
            return vec![folder];
        };
        let mut chain: Vec<PathBuf> = folder
            .ancestors()
            .take_while(|a| a.starts_with(&root))
            .map(Path::to_path_buf)
            .collect();
        chain.reverse();
        chain
    }

    /// Whether a search is showing results from below the folder.
    pub(crate) fn searching(&self) -> bool {
        self.search_open && !self.search.trim().is_empty()
    }

    /// The folder tiles before the files: "(parent)" unless the shown
    /// folder is a root, then its subfolders. None in the Tree layout or
    /// while a search shows its results (those come from every folder
    /// below, so the folders would only be in the way).
    pub(crate) fn folder_tiles(&mut self) -> Vec<FolderTile> {
        if self.layout != BrowserLayout::Folders || self.searching() {
            return Vec::new();
        }
        let Some(folder) = self.folder.clone() else {
            return Vec::new();
        };
        let mut tiles = Vec::new();
        let at_root = self.all_roots().contains(&folder);
        if !at_root && let Some(up) = folder.parent() {
            tiles.push(FolderTile {
                path: up.to_path_buf(),
                parent: true,
            });
        }
        tiles.extend(self.subfolders(&folder).into_iter().map(|path| FolderTile {
            path,
            parent: false,
        }));
        tiles
    }

    /// Show `folder`; coming up from a subfolder highlights the folder
    /// you came from, so you can see where you were.
    pub(crate) fn open_folder_tile(&mut self, folder: PathBuf) {
        let from = self.folder.clone();
        self.show_folder(folder.clone());
        if let Some(from) = from
            && from.parent() == Some(folder.as_path())
        {
            self.highlight = Some(from);
        }
    }

    pub(crate) fn set_layout(&mut self, layout: BrowserLayout) {
        if self.layout != layout {
            self.layout = layout;
            self.highlight = None;
        }
    }
}

impl Operandi {
    /// A root's name as the tree shows it.
    fn root_label(&self, root: &Path) -> String {
        let browser = &self.preset_browser;
        if let Some(r) = browser.roots.iter().find(|r| r.path == root) {
            return browser.root_title(r);
        }
        if browser.basics.as_deref() == Some(root) {
            return operandi_core::preset::basics::ROOT_NAME.into();
        }
        if let Some((_, source)) = browser.online_roots.iter().find(|(r, _)| r == root) {
            return source.label().into();
        }
        crate::preset_browser::folder_name(root)
    }

    /// The Folders layout's path drop-down at the top left: the shown
    /// folder's name; open, the folders from its root down to it
    /// (indented), the other roots, and "(add path…)". Picking one shows
    /// it (UIC-88 choice field).
    pub(super) fn browser_path_menu(&mut self, ui: &mut Ui, wants: &mut Wants) {
        let chain = self.preset_browser.folder_chain();
        let shown = match chain.last() {
            Some(f) if chain.len() == 1 => self.root_label(f),
            Some(f) => crate::preset_browser::folder_name(f),
            None => "No folder".into(),
        };
        let others: Vec<(PathBuf, String)> = self
            .preset_browser
            .all_roots()
            .into_iter()
            .filter(|r| chain.first() != Some(r))
            .map(|r| {
                let label = self.root_label(&r);
                (r, label)
            })
            .collect();
        let current = self.preset_browser.folder.clone();
        ComboBox::from_id_salt("preset-browser-path")
            .selected_text(RichText::new(shown).strong())
            .width(180.)
            .show_ui(ui, |ui| {
                for (depth, folder) in chain.iter().enumerate() {
                    let name = if depth == 0 {
                        self.root_label(folder)
                    } else {
                        crate::preset_browser::folder_name(folder)
                    };
                    let text = format!("{}{name}", "    ".repeat(depth));
                    let on = current.as_ref() == Some(folder);
                    if ui.selectable_label(on, text).clicked() && !on {
                        wants.show = Some(folder.clone());
                    }
                }
                if !others.is_empty() {
                    ui.separator();
                }
                for (root, label) in &others {
                    if ui.selectable_label(false, label).clicked() {
                        wants.show = Some(root.clone());
                    }
                }
                ui.separator();
                if ui
                    .selectable_label(false, "(add path…)")
                    .on_hover_text("Add any folder as a new top-level root")
                    .clicked()
                {
                    wants.add_root = true;
                }
            })
            .response
            .on_hover_text("Where you are; pick a folder above it or another root to go there");
    }

    /// One folder tile in `rect`: its name on top (UIC-86 tile text), the
    /// folder picture below; "(parent)" has its own folder with an up arrow. Double-click
    /// opens it, a click highlights it, right-click has the folder's menu.
    pub(super) fn folder_tile(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        response: Response,
        tile: &FolderTile,
        wants: &mut Wants,
    ) {
        let (picture, name_rect, _, align) = self.tile_rects(rect);
        let highlighted =
            !tile.parent && self.preset_browser.highlight.as_ref() == Some(&tile.path);
        if highlighted {
            ui.painter().rect_filled(
                rect.shrink(1.),
                3.,
                crate::theme::orange().gamma_multiply(0.5),
            );
        }
        let art = Rect::from_center_size(picture.center(), picture.size() * 0.8);
        let icon = if tile.parent {
            crate::icons::Icon::PresetBrowserParentFolder
        } else {
            crate::icons::Icon::PresetBrowserFolder
        };
        crate::icons::paint(ui, art, icon);
        let name = if tile.parent {
            "(parent)".to_owned()
        } else {
            crate::preset_browser::folder_name(&tile.path)
        };
        let color = if highlighted {
            theme::chrome::active()
        } else {
            ui.visuals().text_color()
        };
        tile_text(ui, &name, 11., color, name_rect, align);
        self.preset_browser
            .folder_rects
            .push((tile.path.clone(), rect));
        let tip = if tile.parent {
            format!("Up to {}", self.root_or_folder_name(&tile.path))
        } else {
            format!("Double-click to open\n{}", tile.path.display())
        };
        let response = response.on_hover_text(tip);
        if response.double_clicked() {
            wants.show_tile = Some(tile.path.clone());
        } else if response.clicked() {
            self.preset_browser.contents_focus = true;
            self.preset_browser.highlight = (!tile.parent).then(|| tile.path.clone());
        }
        if !tile.parent {
            let read_only = self.preset_browser.read_only(&tile.path);
            let has_material = self.selected_material_row().is_some();
            let has_items = PresetSource::Items.build(&self.editor.scene).is_ok();
            response.context_menu(|ui| {
                folder_menu(
                    ui,
                    &tile.path,
                    false,
                    read_only,
                    wants,
                    has_material,
                    has_items,
                );
            });
        }
    }

    fn root_or_folder_name(&self, path: &Path) -> String {
        if self.preset_browser.all_roots().iter().any(|r| r == path) {
            self.root_label(path)
        } else {
            crate::preset_browser::folder_name(path)
        }
    }

    /// The footer's layout toggle (UIC-24 toggle, its button filled with
    /// the accent while the Folders layout is on, UIC-23; tooltip UIC-04).
    /// The rendered icon keeps its own colours (UIC-23: the theme supplies
    /// the active background).
    pub(super) fn browser_layout_toggle(&mut self, ui: &mut Ui) {
        let on = self.preset_browser.layout == BrowserLayout::Folders;
        let response = tree_list::toggle_button(ui, "", on);
        if on {
            ui.painter().rect_filled(
                response.rect.shrink(1.),
                LIT_CORNER,
                theme::lit::toolbox_fill(),
            );
            theme::lit::paint_rim(ui, response.rect.shrink(1.), LIT_CORNER);
        }
        let side = LAYOUT_ICON.min(response.rect.height());
        let art = Rect::from_center_size(response.rect.center(), vec2(side, side));
        crate::icons::paint(ui, art, crate::icons::Icon::PresetBrowserFolderTiles);
        let tip = if on {
            "Folder Tiles: folders are tiles across the whole browser. Click for the folder tree \
             (operandi.pbview.layout)"
        } else {
            "Folder Tiles: show folders as tiles across the whole browser instead of the tree \
             on the left (operandi.pbview.layout)"
        };
        if response.on_hover_text(tip).clicked() {
            self.preset_browser.set_layout(if on {
                BrowserLayout::Tree
            } else {
                BrowserLayout::Folders
            });
        }
    }

    /// `operandi.pbview.layout layout:<tree|folders>`; `?` answers with
    /// the name, bare toggles.
    pub(crate) fn browser_layout_command(&mut self, rest: &str) {
        let tokens = match operandi_core::command_line::tokens(rest) {
            Ok(t) => t,
            Err(e) => {
                self.status = e.to_string();
                return;
            }
        };
        let args =
            match operandi_core::command_args::bind("operandi.pbview.layout", &tokens, &["layout"])
            {
                Ok(a) => a,
                Err(e) => {
                    self.status = e.to_string();
                    return;
                }
            };
        // The browser on screen: the zone's when it last drew in one.
        let zone = self.preset_browser.last_in_zone;
        self.preset_browser.set_in_zone(zone);
        let now = self.preset_browser.layout;
        let next = match args[0] {
            Some("?") => {
                self.preset_browser.set_in_zone(false);
                self.status = now.script_name().into();
                return;
            }
            None => match now {
                BrowserLayout::Tree => BrowserLayout::Folders,
                BrowserLayout::Folders => BrowserLayout::Tree,
            },
            Some(v) => match BrowserLayout::from_script(v) {
                Some(l) => l,
                None => {
                    self.preset_browser.set_in_zone(false);
                    self.status =
                        "operandi.pbview.layout: layout is tree (0) or folders (1)".into();
                    return;
                }
            },
        };
        self.preset_browser.set_layout(next);
        self.preset_browser.set_in_zone(false);
    }
}

#[cfg(test)]
mod tests;
