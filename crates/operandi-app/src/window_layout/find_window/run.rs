//! What picking a row does.
use super::Open;
use super::results::Pick;
use crate::panel_registry::PanelKind;
use crate::*;
use operandi_core::statistics::Row;

/// How many picked commands Find remembers while the app runs.
const RECENT_KEPT: usize = 12;

/// The command that goes up to polygons, for good.
pub(super) const TO_POLYGONS: &str = "Convert to Polygons";

impl Operandi {
    /// Carries out `pick`; `framed` (Shift+Enter or the Frame button) also
    /// frames an item in the view. True when Find is done and closes.
    pub(super) fn find_pick(&mut self, open: &mut Open, pick: Pick, framed: bool) -> bool {
        match pick {
            Pick::More(scope) => {
                open.scope = scope;
                open.marked = 0;
                return false;
            }
            Pick::Command(i) | Pick::Convert(i, _) if framed => {
                let command = &open.commands[i];
                self.show_where(&command.line, &command.name);
            }
            Pick::Command(i) => {
                let command = &open.commands[i];
                // "Recent scene 2" is another file the next time.
                if !command.window {
                    self.remember_found(&command.line);
                }
                self.execute(&command.line);
            }
            Pick::Convert(i, to) => {
                let command = open.commands[i].clone();
                self.remember_found(&command.line);
                self.run_converted(&command.line, command.infers, to);
            }
            Pick::Item(id) => self.show_found_item(id, framed),
            Pick::Named(i) => {
                let named = &open.index.named[i];
                self.pick_named(named.item, named.row.clone());
            }
            Pick::Shader(key) => {
                if self.confirm_fields() {
                    self.pick_shader_row(key);
                    self.bring_to_front(PanelKind::ShaderTree);
                }
            }
        }
        true
    }

    fn remember_found(&mut self, line: &str) {
        let recent = &mut self.panel_popovers.find.recent;
        recent.retain(|l| l != line);
        recent.insert(0, line.to_owned());
        recent.truncate(RECENT_KEPT);
    }

    /// Selects the item as a click on its Items list row does, and shows
    /// that row. The view moves only when asked to frame it.
    fn show_found_item(&mut self, id: u64, framed: bool) {
        if !self.confirm_fields() {
            return;
        }
        self.pick_item_row(id);
        if self.editor.scene.selection.item != Some(id) {
            return;
        }
        self.show_selection_in_items_list();
        if self.registry_panel_open(PanelKind::Items) {
            self.bring_to_front(PanelKind::Items);
        }
        if framed {
            // The item itself, whatever the selection mode.
            let mode = std::mem::replace(&mut self.editor.scene.selection.mode, Mode::Item);
            self.frame_views(true);
            self.editor.scene.selection.mode = mode;
        }
    }

    /// Selects a set's or part's elements on mesh `item`, in their own
    /// selection mode, or picks a vertex map and shows it in its panel.
    fn pick_named(&mut self, item: u64, row: Row) {
        if !self.confirm_fields() {
            return;
        }
        // A click that opens nothing new leaves the other selected meshes
        // out: the row named this one.
        self.pick_item_row(item);
        if self.editor.scene.selection.item != Some(item) {
            return;
        }
        if let Row::VertexMap(kind, name) = &row {
            self.pick_vertex_map(*kind, name);
            self.bring_to_front(PanelKind::VertexMaps);
        } else {
            self.execute(&format!(
                "operandi.statistics.select row:{{{row}}} action:only"
            ));
        }
    }

    /// Shows the list the picked row is in: to the front of its tabs, and
    /// opened as the Window menu does when it is closed.
    pub(crate) fn bring_to_front(&mut self, panel: PanelKind) {
        // Undocked side columns (no `mixed_dock` yet) hide as one.
        let hidden = !self.layouts.mixed_dock && self.layouts.right_collapsed;
        if (hidden || !self.front_panel(panel))
            && let Err(e) = self.reveal_registry_panel(panel)
        {
            self.status = e.to_string();
        }
    }

    /// Runs `line` on the selection turned into `to`. A tool that `infers`
    /// does that itself, and keeps the mode and selection. Other point and
    /// edge commands borrow the converted selection (the same rule) and
    /// give it back. Going up to polygons is Convert to Polygons, then the
    /// command: a polygon tool started from points or edges would work on
    /// the whole mesh (GitHub #86).
    pub(super) fn run_converted(&mut self, line: &str, infers: bool, to: Mode) {
        if infers {
            self.execute(line);
            return;
        }
        if to == Mode::Polygon {
            let from = self.editor.scene.selection.mode;
            let made = self.editor.conversion_to(to);
            if made.selected > 0 && made.made == 0 {
                self.status = crate::selections::convert_ui::gives_nothing(from, to).into();
                return;
            }
            self.execute(TO_POLYGONS);
            if self.editor.scene.selection.mode == Mode::Polygon {
                self.execute(line);
            }
            return;
        }
        self.return_found_selection(true);
        match self.editor.borrow_selection(to) {
            Ok(borrowed) => {
                self.execute(line);
                self.panel_popovers.find.borrowed = Some(borrowed);
                self.return_found_selection(false);
            }
            Err(e) => self.status = e.to_string(),
        }
    }

    /// Gives a borrowed selection back once the command's dialog is closed
    /// and its tool dropped, or right away when `now`.
    pub(super) fn return_found_selection(&mut self, now: bool) {
        let busy = self.has_modal() || self.editor.require_idle().is_err();
        if (now || !busy)
            && let Some(borrowed) = self.panel_popovers.find.borrowed.take()
        {
            self.editor.return_selection(borrowed);
        }
    }
}
