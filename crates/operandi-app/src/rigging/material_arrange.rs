//! Arrange on a Node Material's graph (NG-212, NG-311e): the selected
//! nodes, or every node, laid out by data flow as on a rig page, with the
//! user's safe zone between them. The one time nodes are laid out for
//! people is when they ask.
use crate::Operandi;
use crate::nodes::schematic_bar_widgets::{BarGlyph, bar_icon};
use eframe::egui::{Rect, Ui};
use operandi_core::nodes::graph_layer_edit::GraphEdit;
use operandi_core::rigging::graph_group_arrange::{Shape, Sizes, flow_layout};
use operandi_core::schematic_layout::Metrics;

const TIP: &str = "Arrange: lay out the selected nodes, or every node, by data flow (NG-212). The gap between them is in Preferences › Node Graph";

impl Operandi {
    /// The Arrange button on a material graph.
    pub(crate) fn material_bar_arrange(&mut self, ui: &mut Ui) {
        let level = self.material_level();
        let why = match &level {
            Ok(level) => level.read_only.as_deref(),
            Err(why) => Some(why.as_str()),
        };
        if bar_icon(ui, BarGlyph::Arrange, false, why, TIP).clicked() {
            self.material_arrange();
        }
    }

    /// Lays out the selected nodes, or all of them when none is selected,
    /// around where they were. One undo step.
    pub(super) fn material_arrange(&mut self) {
        let level = match self.material_level() {
            Ok(level) => level,
            Err(why) => {
                self.status = why;
                return;
            }
        };
        let state = &mut self.graph_window.level;
        let model = state.model(&level);
        let movable = || model.boxes.iter().filter(|b| b.movable);
        // A group's two ends follow its nodes: alone they select nothing.
        let some = movable().any(|b| b.selected);
        let chosen: Vec<_> = movable().filter(|b| b.selected || !some).collect();
        if chosen.is_empty() {
            return;
        }
        let keys: Vec<String> = chosen.iter().map(|b| b.id.0.clone()).collect();
        let sizes: Sizes = (chosen.iter())
            .map(|b| (b.id.0.clone(), [b.rect[2], b.rect[3]]))
            .collect();
        let wires = level.graph.wires.iter();
        let edges: Vec<(String, String)> = wires
            .map(|w| (w.from.node.to_string(), w.to.node.to_string()))
            .collect();
        let shape = Shape {
            safe: Some(f32::from(self.ui_preferences.arrange_safe_zone)),
            ..Shape::default()
        };
        let laid = flow_layout(&keys, &edges, &sizes, shape, &Metrics::default());
        let was = (chosen.iter()).fold(Rect::NOTHING, |r, b| r.union(b.page_rect()));
        let now = laid.iter().fold(Rect::NOTHING, |r, (key, [x, y])| {
            let [w, h] = sizes[key];
            r.union(Rect::from_min_size([*x, *y].into(), [w, h].into()))
        });
        let by = was.center() - now.center();
        let moved: Vec<(String, [f32; 2])> = (laid.into_iter())
            .map(|(key, [x, y])| (key, [(x + by.x).round(), (y + by.y).round()]))
            .collect();
        match self.material_places(&moved) {
            Ok(places) => self.material_edit(GraphEdit::Steps {
                label: "Arrange".into(),
                edits: places.into_iter().collect(),
            }),
            Err(why) => self.status = why,
        }
    }
}

#[cfg(test)]
#[path = "material_arrange_tests.rs"]
mod tests;
