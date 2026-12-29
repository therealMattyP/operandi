//! What every level of the Schematic panel shares (node graph plan 3.6,
//! #2548; spec page 04, NG-140 onwards): its canvas state and view, its
//! selection, the pointer, Fit All / Fit Selected and the zoom, and the
//! Fit group of the toolbar, and selecting (NG-160, NG-162, NG-184a):
//! click, Shift / Cmd click, box or lasso, and the cut line.
//!
//! A level (a tool preset, a Mesh Stack, and in later steps a material)
//! keeps one [`LevelShell`] and supplies the rest: its model,
//! its menus, and how the canvas's events become its commands. The rig's
//! page keeps its own state for now; it moves onto this as the shared
//! layer grows (selection tools, notes, minimap, value cells).

use crate::node_canvas::canvas::{BoxFrame, CanvasInput, CanvasOutput, show_with_box_extras};
use crate::node_canvas::elbow_edit::PickedElbow;
use crate::node_canvas::events::CanvasEvent;
use crate::node_canvas::gesture::CanvasState;
use crate::node_canvas::marking::{CanvasTool, SelectOp};
use crate::node_canvas::model::CanvasModel;
use crate::node_canvas::style::CanvasStyle;
use crate::node_canvas::view::CanvasView;
use crate::nodes::schematic_bar_widgets::{BarGlyph, bar_icon, bar_label, bar_segments};
use eframe::egui::{Modifiers, Pos2, Rect, Ui};
use std::collections::BTreeSet;

/// One level's shared state, parked with its Schematic panel.
#[derive(Default)]
pub(crate) struct LevelShell {
    pub(crate) canvas: CanvasState,
    pub(crate) view: CanvasView,
    /// Selected nodes, by key.
    pub(crate) selected: BTreeSet<String>,
    /// Selected wires, by the level's wire id (NG-456).
    pub(crate) selected_wires: BTreeSet<String>,
    /// The clicked wire elbow (NG-184b).
    pub(crate) selected_elbow: PickedElbow,
    /// The pointer on screen this frame: where a menu opens.
    pub(crate) pointer: Pos2,
    /// The pointer on the page this frame: where Tab adds (NG-457).
    pub(crate) pointer_page: Pos2,
    /// The modifiers held this frame: Shift / Cmd click adds (NG-160).
    pub(crate) mods: Modifiers,
    /// The next fit frames only the selected nodes (Fit Selected).
    fit_selected: bool,
    /// The next left-drag on empty space cuts (NG-184a).
    pub(crate) cut_armed: bool,
}

/// What the toolbar's Fit group says on a level: the disabled Fit
/// Selected's reason and its tooltip.
pub(crate) struct FitWords {
    pub(crate) select_first: &'static str,
    pub(crate) fit_selected: &'static str,
}

impl LevelShell {
    /// The state for another graph on the same panel: all new but the
    /// pointer, where a menu the opening gesture asks for opens.
    pub(crate) fn fresh(&self) -> Self {
        Self {
            pointer: self.pointer,
            pointer_page: self.pointer_page,
            ..Self::default()
        }
    }

    /// Fit All or Fit Selected on the next frame (NG-151, NG-152).
    pub(crate) fn fit(&mut self, selected: bool) {
        self.view.fitted = false;
        self.fit_selected = selected && !self.selected.is_empty();
    }

    /// The view's zoom, 1 at 100%.
    pub(crate) fn zoom(&self) -> f32 {
        self.view.zoom
    }

    /// Back to 100%, keeping the pan.
    pub(crate) fn zoom_reset(&mut self) {
        self.view.zoom = 1.;
    }

    /// Selects `node` alone (or nothing), and `wire` alone (or nothing).
    pub(crate) fn select_only(&mut self, node: Option<String>, wire: Option<String>) {
        self.selected = node.into_iter().collect();
        self.selected_wires = wire.into_iter().collect();
    }

    /// What a left-drag on empty space does: the cut line once armed,
    /// else the user's Box or Lasso (NG-162).
    pub(crate) fn tool(&self, lasso: bool) -> CanvasTool {
        if self.cut_armed {
            CanvasTool::Cut
        } else if lasso {
            CanvasTool::Lasso
        } else {
            CanvasTool::Box
        }
    }

    /// A click (NG-160): alone it selects only what is under the pointer;
    /// Shift or Cmd adds or takes out the node and wire under it.
    pub(crate) fn clicked(&mut self, node: Option<String>, wire: Option<String>) {
        let op = match SelectOp::from_mods(self.mods) {
            SelectOp::Replace => SelectOp::Replace,
            _ => SelectOp::Toggle,
        };
        let node: Vec<String> = node.into_iter().collect();
        let wire: Vec<String> = wire.into_iter().collect();
        op.apply(&mut self.selected, &node);
        op.apply(&mut self.selected_wires, &wire);
    }

    /// Takes the selection events: a box or lasso drag that ended selects
    /// (NG-162), and a cut line puts the tool back to selecting (NG-184a)
    /// and is passed on, since which wires go is the level's. Every other
    /// event is passed on as it came.
    pub(crate) fn take_selection(&mut self, event: CanvasEvent) -> Option<CanvasEvent> {
        match event {
            CanvasEvent::Marked { boxes, wires, op } => {
                let keys: Vec<String> = boxes.into_iter().map(|b| b.0).collect();
                op.apply(&mut self.selected, &keys);
                op.apply(&mut self.selected_wires, &wires);
                None
            }
            CanvasEvent::Cut { wires } => {
                self.cut_armed = false;
                Some(CanvasEvent::Cut { wires })
            }
            other => Some(other),
        }
    }

    /// Draws `input` on the canvas, fitting first when a fit is due, and
    /// notes where the pointer is. `extras` draws with each box what the
    /// level adds to it: its value cells (NG-95).
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        input: &CanvasInput,
        extras: &mut dyn FnMut(&mut Ui, BoxFrame),
    ) -> CanvasOutput {
        self.mods = ui.input(|i| i.modifiers);
        let only = std::mem::take(&mut self.fit_selected).then_some(&self.selected);
        let fit = (!self.view.fitted).then(|| fit_bounds(input.model, only));
        let out = show_with_box_extras(ui, &mut self.canvas, &mut self.view, input, fit, extras);
        self.view.fitted = true;
        // Esc over the canvas puts the cut line away (NG-184a).
        if self.cut_armed
            && out.response.hovered()
            && ui.input(|i| i.key_pressed(eframe::egui::Key::Escape))
        {
            self.cut_armed = false;
        }
        if let Some(p) = ui.ctx().pointer_latest_pos() {
            self.pointer = p;
            self.pointer_page = out.transform.to_page(p);
        }
        out
    }

    /// The toolbar's Fit group: Fit All, Fit Selected and the zoom.
    pub(crate) fn bar_frame(&mut self, ui: &mut Ui, words: &FitWords) {
        bar_label(ui, "Fit");
        let all = "Fit All: frame every node (Frame All)";
        if bar_icon(ui, BarGlyph::FitAll, false, None, all).clicked() {
            self.fit(false);
        }
        let why = self.selected.is_empty().then_some(words.select_first);
        if bar_icon(ui, BarGlyph::FitSelected, false, why, words.fit_selected).clicked() {
            self.fit(true);
        }
        if crate::nodes::schematic_toolbar::toolbar_zoom(ui, self.zoom()) {
            self.zoom_reset();
        }
    }
}

/// The toolbar's Select group (NG-162, NG-184a): the Box / Lasso switch
/// (the user's preference) and Cut, armed or not; the command lines go to
/// `lines`.
pub(crate) fn bar_select(ui: &mut Ui, lasso: bool, cut_armed: bool, lines: &mut Vec<String>) {
    bar_label(ui, "Select");
    let tip = |value: &str| {
        format!(
            "{value}: left-drag on empty space selects with a {value}\noperandi.graph.tool value:{value}"
        )
    };
    let (b, l) = (tip("box"), tip("lasso"));
    let items = [
        (BarGlyph::Box, !lasso, b.as_str()),
        (BarGlyph::Lasso, lasso, l.as_str()),
    ];
    if let Some(i) = bar_segments(ui, &items, None) {
        let value = ["box", "lasso"][i];
        lines.push(format!("operandi.graph.tool value:{value}"));
    }
    let tip = "Cut: drag across wires to cut them (X; middle-drag cuts too)\noperandi.graph.tool value:cut";
    if bar_icon(ui, BarGlyph::Cut, cut_armed, None, tip).clicked() {
        lines.push("operandi.graph.tool value:cut".into());
    }
}

/// A level's look on the canvas: `base` (the rig's), with the panel's
/// wire spread; only the box under the pointer moves, since its place is
/// what a level saves.
pub(crate) fn level_style(base: CanvasStyle, wire_spread: f32) -> CanvasStyle {
    let mut style = base;
    style.wire_spread = wire_spread;
    style.group_moves = false;
    style
}

/// The page area Fit frames: every node, or only those in `only`.
pub(crate) fn fit_bounds(model: &CanvasModel, only: Option<&BTreeSet<String>>) -> Rect {
    let bounds = model.page_bounds(|b| only.is_none_or(|keys| keys.contains(&b.id.0)));
    if bounds.is_negative() {
        Rect::from_min_max(Pos2::ZERO, Pos2::ZERO)
    } else {
        bounds
    }
}
