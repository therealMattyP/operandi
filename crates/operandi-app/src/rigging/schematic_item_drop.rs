//! Items dragged from the Items list and let go on the rig Schematic come
//! onto the page as nodes at the drop (node graph 2.2b, NG-177 for items).
//! Several items are spaced evenly on a line across the flow: one below
//! another when the graph flows left to right, side by side when it flows
//! top to bottom. Items already on the page stay where they are. With no page
//! yet, dropped items or channels start a workspace (#2599, #54).
use super::schematic_display::COMPACT_H;
use super::schematic_ui::place_arg;
use crate::form::rows::ChannelDrag;
use crate::node_canvas::canvas::CanvasOutput;
use crate::node_canvas::dots::Orientation;
use crate::node_canvas::view::CanvasView;
use crate::render::pass_group_tree_ui::ItemsDrag;
use crate::*;
use operandi_core::schematic_layout::Metrics;
use operandi_core::schematic_pages::{PageId, PageView};

/// Room left between two dropped nodes, in page points, on top of a node's
/// own size: the column gap Arrange leaves between nodes (`Metrics::gap_y`)
/// doubled, so wires to their ports stay easy to tell apart.
const DROP_SPACING: f32 = 2. * 14.;

/// Page places for `keys`, one step apart on a line centred on `at`
/// across `flow`.
pub(super) fn drop_places(
    keys: &[String],
    at: [f32; 2],
    flow: Orientation,
    m: &Metrics,
) -> Vec<(String, [f32; 2])> {
    // A node with one row is the expanded size of a dropped item; a compact
    // one is smaller, so the same step suits both looks.
    let one_row = (m.head_h + m.row_h + 6.).max(COMPACT_H);
    let step = match flow {
        Orientation::Horizontal => [0., one_row + DROP_SPACING],
        Orientation::Vertical => [m.node_w + DROP_SPACING, 0.],
    };
    let half = (keys.len().saturating_sub(1)) as f32 / 2.;
    keys.iter()
        .enumerate()
        .map(|(i, k)| {
            let t = i as f32 - half;
            (k.clone(), [at[0] + t * step[0], at[1] + t * step[1]])
        })
        .collect()
}

impl Operandi {
    /// Items let go over the canvas: the ones not on the page yet are
    /// placed at the drop, as one undo step (one line).
    pub(super) fn schematic_dropped_items(
        &mut self,
        ui: &Ui,
        shown: &CanvasOutput,
        page: PageId,
        view: &PageView,
        lines: &mut Vec<String>,
    ) {
        // take_payload empties the slot whatever its type: ask first.
        if !egui::DragAndDrop::has_payload_of_type::<ItemsDrag>(ui.ctx()) {
            return;
        }
        let Some(drag) = shown.response.dnd_release_payload::<ItemsDrag>() else {
            return;
        };
        let Some(p) = ui.input(|i| i.pointer.interact_pos()) else {
            return;
        };
        let keys: Vec<String> = self
            .dragged_item_keys(&drag)
            .into_iter()
            .filter(|k| !view.positions.contains_key(k))
            .collect();
        if keys.is_empty() {
            self.schematic.note = Some("Those items are already on this page".into());
            return;
        }
        let at = shown.transform.to_page(p);
        let places = drop_places(
            &keys,
            [at.x, at.y],
            self.schematic_orientation(),
            &Metrics::default(),
        );
        let line = self.schematic_save_line(page, view, &places);
        self.schematic_items_note(keys.len());
        lines.push(line);
    }

    /// Items or channels let go on a Schematic with no page yet: a new
    /// workspace holds them, at the drop.
    pub(super) fn schematic_empty_drops(
        &mut self,
        ui: &Ui,
        panel: Rect,
        response: &egui::Response,
        lines: &mut Vec<String>,
    ) {
        let Some(p) = ui.input(|i| i.pointer.interact_pos()) else {
            return;
        };
        // The new page opens at the starting view: that is the page point
        // under the pointer.
        let page_point = || {
            CanvasView {
                pan: Vec2::ZERO,
                zoom: 1.,
                fitted: true,
            }
            .transform(panel, super::schematic_canvas::rig_style(ui).anchor)
            .to_page(p)
        };
        // take_payload empties the slot whatever its type: ask first.
        if egui::DragAndDrop::has_payload_of_type::<ItemsDrag>(ui.ctx()) {
            if let Some(drag) = response.dnd_release_payload::<ItemsDrag>() {
                self.schematic_first_items(&drag, page_point(), lines);
            }
        } else if egui::DragAndDrop::has_payload_of_type::<ChannelDrag>(ui.ctx())
            && let Some(drag) = response.dnd_release_payload::<ChannelDrag>()
            && let Some(line) = self.schematic_channels_line(&drag, page_point())
        {
            self.schematic.forget_views();
            lines.push(format!(
                "operandi.rig.workspaceAdd name:Workspace{}",
                self.new_page_looks()
            ));
            self.schematic.after_save.push(line);
        }
    }

    /// A new workspace holding the dragged items at `at`, as one line (one
    /// undo step).
    fn schematic_first_items(&mut self, drag: &ItemsDrag, at: Pos2, lines: &mut Vec<String>) {
        let keys = self.dragged_item_keys(drag);
        if keys.is_empty() {
            return;
        }
        self.schematic.forget_views();
        let places = drop_places(
            &keys,
            [at.x, at.y],
            self.schematic_orientation(),
            &Metrics::default(),
        );
        self.schematic_items_note(keys.len());
        lines.push(format!(
            "operandi.rig.workspaceAdd name:Workspace place:{}{}",
            place_arg(places.iter().map(|(k, p)| (k, p))),
            self.new_page_looks()
        ));
    }

    /// The node keys of the dragged items that are still in the scene.
    fn dragged_item_keys(&self, drag: &ItemsDrag) -> Vec<String> {
        drag.0
            .iter()
            .filter(|id| self.editor.scene.item(**id).is_some())
            .map(|id| format!("item:{id}"))
            .collect()
    }

    fn schematic_items_note(&mut self, n: usize) {
        self.schematic.note = Some(format!(
            "Added {n} item{} to this page",
            if n == 1 { "" } else { "s" }
        ));
    }
}
