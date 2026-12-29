//! The rig's groups on the Schematic's shared toolbar (node graph plan
//! 4.8, #1763; NG-452): what the rig page shows and how it is drawn. The
//! toolbar itself (`nodes/schematic_toolbar.rs`) lays the groups out and
//! folds them; each control runs its command (NG-350).

use crate::nodes::schematic_bar_widgets::{BarGlyph, bar_icon, bar_label};
use crate::nodes::schematic_toolbar::Group;
use crate::*;
use operandi_core::rigging::schematic_pages::{self, PageId, PageView};

/// The rig page the toolbar acts on, and what it holds.
#[derive(Clone, Default)]
pub(crate) struct RigBar {
    pub page: Option<PageId>,
    pub view: PageView,
}

impl Operandi {
    /// Before the toolbar draws on a rig page: the page it acts on.
    pub(crate) fn rig_bar_begin(&mut self) {
        self.schematic.bar = self.rig_bar();
    }

    /// One of the toolbar's groups on a rig page.
    pub(crate) fn rig_bar_group(&mut self, ui: &mut Ui, group: Group, lines: &mut Vec<String>) {
        let bar = std::mem::take(&mut self.schematic.bar);
        match group {
            Group::Title => {}
            Group::Flow => {
                self.rig_bar_flow(ui, lines);
                self.rig_bar_arrange(ui, &bar, lines);
            }
            Group::Nodes => self.rig_bar_nodes(ui, lines),
            Group::Select => self.rig_bar_select(ui, lines),
            Group::Show => self.rig_bar_show(ui, &bar, lines),
            Group::Pin => self.rig_bar_pin(ui, &bar, lines),
            Group::Frame => {
                self.rig_bar_fit(ui, lines);
                if crate::nodes::schematic_toolbar::toolbar_zoom(ui, self.rig_bar_zoom(&bar)) {
                    self.rig_bar_zoom_reset(&bar);
                }
            }
            Group::Domain => self.rig_bar_domain(ui, &bar, lines),
        }
        self.schematic.bar = bar;
    }

    /// The rig page shown: the one picked, else the first.
    fn rig_bar(&mut self) -> RigBar {
        let pages = schematic_pages::pages(&self.editor.scene);
        let page = self
            .schematic
            .page
            .filter(|p| pages.iter().any(|(q, _)| q == p))
            .or(pages.first().map(|p| p.0));
        let view = page.map(|p| self.schematic_page(p)).unwrap_or_default();
        RigBar { page, view }
    }

    /// Flow: → or ↓ (NG-44).
    fn rig_bar_flow(&mut self, ui: &mut Ui, lines: &mut Vec<String>) {
        self.schematic_flow_buttons(ui, lines);
    }

    /// Nodes: Compact or Expanded (NG-75).
    fn rig_bar_nodes(&mut self, ui: &mut Ui, lines: &mut Vec<String>) {
        self.schematic_nodes_buttons(ui, lines);
    }

    /// Select: Box, Lasso, Cut (NG-162, NG-184a).
    fn rig_bar_select(&mut self, ui: &mut Ui, lines: &mut Vec<String>) {
        self.schematic_select_buttons(ui, lines);
    }

    /// Show: values, port links, minimap (NG-137, NG-127d, NG-135a).
    fn rig_bar_show(&mut self, ui: &mut Ui, bar: &RigBar, lines: &mut Vec<String>) {
        self.schematic_show_menu(ui, bar.page, &bar.view, lines);
    }

    /// Arrange and its safe zone, right after Flow (NG-212d, NG-212f,
    /// NG-452).
    fn rig_bar_arrange(&mut self, ui: &mut Ui, bar: &RigBar, lines: &mut Vec<String>) {
        let Some(page) = bar.page else {
            bar_icon(
                ui,
                BarGlyph::Arrange,
                false,
                Some("Open a rig page first"),
                "",
            );
            return;
        };
        let tip = "Arrange: lay out the selected nodes by data flow, or the whole page when nothing is selected (NG-212d)\noperandi.rig.schematicArrange";
        if bar_icon(ui, BarGlyph::Arrange, false, None, tip).clicked() {
            // Editing a stack in place: only its inside (its frame stays put).
            if let Some(line) = self.frame_arrange_line() {
                lines.push(line);
            } else if let Some(line) = self.schematic_arrange_line(&bar.view) {
                // Each unfolded stack's inside first, then the page round
                // the frames, one undo step (NG-212h).
                let (mut step, _) = self.frames_for_arrange(self.frame_flow());
                self.schematic_on_page(page, &bar.view, line, &mut step);
                lines.extend(super::schematic_select::folded("Arrange", step));
            }
        }
        self.schematic_safe_zone_field(ui, lines);
    }

    /// Pin (NG-212e).
    fn rig_bar_pin(&mut self, ui: &mut Ui, bar: &RigBar, lines: &mut Vec<String>) {
        let Some(page) = bar.page else {
            bar_icon(ui, BarGlyph::Pin, false, Some("Open a rig page first"), "");
            return;
        };
        self.schematic_pin_buttons(ui, page, &bar.view, lines);
    }

    /// Fit All and Fit Selected (SC-66; Shift+click Fit frames the
    /// selection).
    fn rig_bar_fit(&mut self, ui: &mut Ui, lines: &mut Vec<String>) {
        bar_label(ui, "Fit");
        for (glyph, name, selected, action) in [
            (BarGlyph::FitAll, "Fit All", false, "Frame All"),
            (
                BarGlyph::FitSelected,
                "Fit Selected",
                true,
                "Frame Selection",
            ),
        ] {
            let tip = format!(
                "{name}: {}\noperandi.rig.schematicFit selected:{selected}",
                self.schematic_frame_hint(action)
            );
            if bar_icon(ui, glyph, false, None, &tip).clicked() {
                lines.push(format!("operandi.rig.schematicFit selected:{selected}"));
            }
        }
    }

    /// The zoom of the rig page shown, and a reset to 100%.
    fn rig_bar_zoom(&self, bar: &RigBar) -> f32 {
        bar.page.map_or(1., |p| self.schematic.view(p).1)
    }

    fn rig_bar_zoom_reset(&mut self, bar: &RigBar) {
        if let Some(p) = bar.page {
            let (pan, _) = self.schematic.view(p);
            self.schematic.set_view(p, pan, 1.);
        }
    }

    /// The rig's own buttons, at the toolbar's end: Add ▾, Add Selected,
    /// Add Rig, Delete (SC-10, SC-17, NG-200).
    fn rig_bar_domain(&mut self, ui: &mut Ui, bar: &RigBar, lines: &mut Vec<String>) {
        self.schematic_add_buttons(ui, bar.page, &bar.view, lines);
        self.schematic_delete_button(ui);
    }
}
