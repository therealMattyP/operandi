//! 3D view header: the Analysis button (Jason, 2026-12-28), one pop-up
//! button for the views that check a model rather than show it. A click
//! turns the whole set off, and the next one brings the same set back;
//! right-click (or press and hold) opens the list, whose entries tick on
//! and off without closing it (UIC-25).
use super::*;
use crate::prefs_file::PrefsFile;
use crate::view::advanced_view::CurvatureDisplay;
use serde::{Deserialize, Serialize};

/// The list's entry size, wide enough for a name and "under Weightmaps".
const ENTRY: Vec2 = vec2(216., 20.);
/// What an entry says at its right end while Weightmaps covers it.
const COVERED: &str = "under Weightmaps";
/// The button's own command, also its Input Map action (unbound).
pub const TOGGLE_ANALYSIS: &str = "Toggle Analysis Views";

/// One entry of the Analysis list. Each is an existing setting of the
/// view, the same one as its Viewport Properties row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AnalysisView {
    /// HT-5 Show Weightmaps.
    Weights,
    /// Show Edge Weights (Jason, 2026-12-22).
    EdgeWeights,
    /// HT-6 Show UV Distortion.
    Distortion,
    /// UVT-114 Checker.
    Checker,
    /// Show UV Boundaries.
    UvBoundaries,
    /// Curvature Display > Viewport (Lux Options).
    Curvature,
}

impl AnalysisView {
    /// The list's order: weights, UVs, then the surface itself.
    pub const ALL: [Self; 6] = [
        Self::Weights,
        Self::EdgeWeights,
        Self::Distortion,
        Self::Checker,
        Self::UvBoundaries,
        Self::Curvature,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Weights => "Weightmaps",
            Self::EdgeWeights => "Edge Weights",
            Self::Distortion => "UV Distortion",
            Self::Checker => "UV Checker",
            Self::UvBoundaries => "UV Boundaries",
            Self::Curvature => "Curvature",
        }
    }

    fn tip(self) -> &'static str {
        match self {
            Self::Weights => "Colour meshes by the selected weight map",
            Self::EdgeWeights => "Colour edges that carry a subdivision weight",
            Self::Distortion => "Colour polygons by UV stretch in the selected UV map",
            Self::Checker => {
                "Show a check through the selected UV map: stretched UVs show as stretched squares. Other pictures: Checker Image in Viewport Properties"
            }
            Self::UvBoundaries => "Draw the edges where the selected UV map is cut apart",
            Self::Curvature => {
                "Brighten raised edges and darken creases; how strongly is in Viewport Properties > Lux Options"
            }
        }
    }

    pub(super) fn glyph(self) -> Glyph {
        match self {
            Self::Weights => Glyph::Weights,
            Self::EdgeWeights => Glyph::EdgeWeights,
            Self::Distortion => Glyph::Distortion,
            Self::Checker => Glyph::Checker,
            Self::UvBoundaries => Glyph::UvBoundaries,
            Self::Curvature => Glyph::Curvature,
        }
    }

    /// The command line that turns it on or off (UIC-165).
    pub fn line(self, on: bool) -> String {
        match self {
            Self::Weights => format!("view3d.showweights {on}"),
            Self::EdgeWeights => format!("operandi.view3d.showEdgeWeights {on}"),
            Self::Distortion => format!("view3d.showDistortion {on}"),
            Self::Checker => format!("operandi.view3d.showChecker {on}"),
            Self::UvBoundaries => format!("view3d.showUVBounds {on}"),
            Self::Curvature => format!(
                "operandi.view3d.advancedCurvatureDisplay {}",
                if on { "Viewport" } else { "Off" }
            ),
        }
    }

    pub fn is_on(self, settings: &view_display::Settings) -> bool {
        let d = &settings.drawing;
        match self {
            Self::Weights => d.weights,
            Self::EdgeWeights => d.edge_weights,
            Self::Distortion => d.distortion,
            Self::Checker => d.checker,
            Self::UvBoundaries => d.uv_seams,
            // Material is a material's own look, not an analysis view.
            Self::Curvature => d.advanced.curvature_display == CurvatureDisplay::Viewport,
        }
    }

    fn set(self, settings: &mut view_display::Settings, on: bool) {
        let d = &mut settings.drawing;
        match self {
            Self::Weights => d.weights = on,
            Self::EdgeWeights => d.edge_weights = on,
            Self::Distortion => d.distortion = on,
            Self::Checker => d.checker = on,
            Self::UvBoundaries => d.uv_seams = on,
            Self::Curvature => {
                d.advanced.curvature_display = if on {
                    CurvatureDisplay::Viewport
                } else {
                    CurvatureDisplay::Off
                };
            }
        }
    }

    /// Why this view can't show it, if it can't (UIC-117): the ones that
    /// colour surfaces need surfaces, and curvature is the Lux renderer's.
    pub fn unavailable(self, settings: &view_display::Settings) -> Option<&'static str> {
        match self {
            Self::EdgeWeights | Self::UvBoundaries => None,
            Self::Weights | Self::Distortion | Self::Checker => {
                transparency_unavailable(settings, false)
            }
            Self::Curvature if !crate::view::advanced_view::visible(settings) => {
                Some("Only with Performance or Quality shading")
            }
            Self::Curvature => (settings.active.transparency.mode != TransparencyMode::Normal)
                .then_some("Not with Ghost or X-Ray"),
        }
    }

    /// Whether Weightmaps' colours hide this one: they replace the surface
    /// colour wherever a mesh has the selected map (HT-19).
    fn covered(self, settings: &view_display::Settings, weight_map: bool) -> bool {
        weight_map
            && settings.drawing.weights
            && matches!(self, Self::Distortion | Self::Checker)
            && self.is_on(settings)
    }
}

/// The views `settings` has on, in the list's order.
fn views_on(settings: &view_display::Settings) -> Vec<AnalysisView> {
    AnalysisView::ALL
        .into_iter()
        .filter(|v| v.is_on(settings))
        .collect()
}

/// The set a click on the button brings back, one for every view, kept in
/// `analysis-views.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct AnalysisSet {
    version: u32,
    views: Vec<AnalysisView>,
}

impl Default for AnalysisSet {
    fn default() -> Self {
        Self {
            version: 1,
            views: Vec::new(),
        }
    }
}

impl PrefsFile for AnalysisSet {
    const INVALID: &'static str = "Invalid analysis views";
    fn valid(&self) -> bool {
        self.version == 1
    }
}

/// The Analysis button's open list.
#[derive(Clone, Debug)]
pub struct AnalysisList {
    pub view: u32,
    /// Opened by holding the button, which is still down: letting go over
    /// an entry ticks it.
    holding: bool,
    /// Each entry's rect last frame (tests, hold-slide-release).
    pub entries: Vec<(AnalysisView, Rect)>,
    /// The whole list last frame.
    rect: Option<Rect>,
}

/// The Analysis button's state across frames.
#[derive(Default)]
pub struct AnalysisState {
    pub list: Option<AnalysisList>,
    press: Option<ListPress>,
    /// The remembered set, read from its file on first use.
    set: Option<AnalysisSet>,
}

impl Operandi {
    /// Whether this view has any analysis view on: the button is lit.
    pub(crate) fn analysis_on(&self) -> bool {
        !views_on(&self.display.settings).is_empty()
    }

    fn analysis_set(&mut self) -> Vec<AnalysisView> {
        let path = self.environment.paths().analysis_views();
        self.corner
            .analysis
            .set
            .get_or_insert_with(|| AnalysisSet::load(&path))
            .views
            .clone()
    }

    /// Keeps what this view has on as the set a click brings back. An empty
    /// one is not kept: unticking the last entry leaves something to go
    /// back to.
    fn remember_analysis(&mut self) {
        let views = views_on(&self.display.settings);
        if views.is_empty() || views == self.analysis_set() {
            return;
        }
        let set = AnalysisSet {
            views,
            ..AnalysisSet::default()
        };
        if let Err(e) = set.save(&self.environment.paths().analysis_views()) {
            self.status = format!("Could not keep the analysis views: {e}");
        }
        self.corner.analysis.set = Some(set);
    }

    /// `operandi.view3d.toggleAnalysis`: every analysis view of this view
    /// off, or the remembered set back on.
    pub(crate) fn toggle_analysis(&mut self) {
        if self.analysis_on() {
            self.remember_analysis();
            for view in AnalysisView::ALL {
                if view.is_on(&self.display.settings) {
                    view.set(&mut self.display.settings, false);
                }
            }
            self.status = "Analysis views off".into();
            return;
        }
        let set = self.analysis_set();
        if set.is_empty() {
            self.status = "Right-click the Analysis button and tick what to show first".into();
            return;
        }
        // Nothing of the set would show: change nothing and say why.
        let settings = &self.display.settings;
        if let Some(why) = set
            .iter()
            .map(|v| v.unavailable(settings))
            .collect::<Option<Vec<_>>>()
            .and_then(|all| all.first().copied())
        {
            self.status = why.into();
            return;
        }
        for view in &set {
            view.set(&mut self.display.settings, true);
        }
        let names: Vec<_> = set.iter().map(|v| v.label()).collect();
        self.status = format!("Analysis: {}", names.join(", "));
    }

    /// An entry clicked in the list: on or off, through its own command.
    fn tick_analysis(&mut self, view: AnalysisView) {
        let on = view.is_on(&self.display.settings);
        if !on && let Some(why) = view.unavailable(&self.display.settings) {
            self.status = why.into();
            return;
        }
        // Before too: views turned on elsewhere, now unticked one by one.
        self.remember_analysis();
        self.execute(&view.line(!on));
        self.remember_analysis();
    }

    fn open_analysis_list(&mut self, view: u32, holding: bool) {
        self.corner.analysis.list = Some(AnalysisList {
            view,
            holding,
            entries: Vec::new(),
            rect: None,
        });
    }

    fn analysis_tip(&mut self) -> String {
        let on = views_on(&self.display.settings);
        let names =
            |set: &[AnalysisView]| set.iter().map(|v| v.label()).collect::<Vec<_>>().join(", ");
        let set = self.analysis_set();
        let click = if !on.is_empty() {
            format!("Analysis: {}. Click: all off.", names(&on))
        } else if set.is_empty() {
            "Analysis: views that check weights, UVs and shape. Click: choose.".into()
        } else {
            format!("Analysis: off. Click: {}.", names(&set))
        };
        let keys = hint(&self.bindings, &[TOGGLE_ANALYSIS]);
        format!("{click} Right-click or hold: choose.{keys}")
    }

    /// The Analysis button: lit while any of its views is on (UIC-01), with
    /// a pop-up button's corner triangle (UIC-25).
    pub(super) fn analysis_button(
        &mut self,
        ui: &mut Ui,
        view: u32,
        rect: Rect,
        hits: &mut Vec<Rect>,
    ) {
        let response = ui.interact(rect, ui.id().with("corner-analysis"), Sense::click());
        let lit = self.analysis_on();
        paint_button(ui, rect, Glyph::Analysis, &response, lit, true);
        paint_list_corner(ui, rect, theme::viewport::header_text());
        let open_here = self
            .corner
            .analysis
            .list
            .as_ref()
            .is_some_and(|l| l.view == view);
        self.hold_opens_analysis(ui, view, &response);
        let held = self.corner.analysis.press.is_some_and(|p| p.handled);
        let tip = self.analysis_tip();
        let response = response.on_hover_text(tip);
        if response.secondary_clicked() {
            if open_here {
                self.corner.analysis.list = None;
            } else {
                self.open_analysis_list(view, false);
            }
        } else if response.clicked() && !held {
            if !lit && self.analysis_set().is_empty() {
                self.open_analysis_list(view, false);
            } else {
                self.execute("operandi.view3d.toggleAnalysis");
            }
        }
        self.end_analysis_hold(ui, view);
        self.analysis_list_ui(ui, view, rect, hits);
    }

    /// Holding the button opens the list (UIC-25).
    fn hold_opens_analysis(&mut self, ui: &Ui, view: u32, response: &Response) {
        if !response.is_pointer_button_down_on() || !ui.input(|i| i.pointer.primary_down()) {
            return;
        }
        let now = ui.input(|i| i.time);
        let press = *self.corner.analysis.press.get_or_insert(ListPress {
            view,
            start: now,
            handled: false,
        });
        if press.view == view && !press.handled && now - press.start >= TRANSPARENCY_HOLD {
            self.open_analysis_list(view, true);
            self.corner.analysis.press = Some(ListPress {
                handled: true,
                ..press
            });
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(50));
    }

    /// The button let go: a hold that slid onto an entry ticks it (UIC-25).
    /// The list stays open either way.
    fn end_analysis_hold(&mut self, ui: &Ui, view: u32) {
        if self.corner.analysis.press.is_none_or(|p| p.view != view)
            || ui.input(|i| i.pointer.primary_down())
        {
            return;
        }
        self.corner.analysis.press = None;
        let Some(list) = self.corner.analysis.list.as_mut().filter(|l| l.holding) else {
            return;
        };
        list.holding = false;
        let at = ui.input(|i| i.pointer.latest_pos());
        let picked = at.and_then(|at| list.entries.iter().find(|(_, r)| r.contains(at)));
        if let Some(&(picked, _)) = picked {
            self.tick_analysis(picked);
        }
    }

    /// The list under its button. Entries tick on and off and it stays
    /// open; a press elsewhere, Esc or another right-click on the button
    /// closes it.
    fn analysis_list_ui(&mut self, ui: &Ui, view: u32, button: Rect, hits: &mut Vec<Rect>) {
        let Some(list) = self.corner.analysis.list.clone().filter(|l| l.view == view) else {
            return;
        };
        let ctx = ui.ctx().clone();
        let escape = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        if escape || pressed_away(&ctx, button, list.rect) {
            self.corner.analysis.list = None;
            return;
        }
        let mut entries = Vec::new();
        let mut picked = None;
        let area = egui::Area::new(Id::new(("analysis-list", view)))
            .order(egui::Order::Foreground)
            .fixed_pos(button.left_bottom() + vec2(-1., 4.))
            .show(&ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.;
                    for entry in AnalysisView::ALL {
                        let response = self.analysis_entry(ui, entry);
                        entries.push((entry, response.rect));
                        if response.clicked() {
                            picked = Some(entry);
                        }
                    }
                });
            });
        hits.push(area.response.rect);
        if let Some(l) = &mut self.corner.analysis.list {
            l.entries = entries;
            l.rect = Some(area.response.rect);
        }
        if let Some(entry) = picked {
            self.tick_analysis(entry);
        }
    }

    /// Whether the active mesh has UV maps and none of them is selected.
    fn no_uv_map_selected(&self) -> bool {
        self.editor
            .scene
            .active()
            .is_some_and(|item| operandi_core::uv_maps::none_selected(&item.mesh))
    }

    /// One entry: its tick, glyph and name, and why it can't be seen now.
    fn analysis_entry(&self, ui: &mut Ui, entry: AnalysisView) -> Response {
        let settings = &self.display.settings;
        let on = entry.is_on(settings);
        let why = entry.unavailable(settings);
        let weight_map = self.editor.selected_weight_map.is_some();
        let (r, response) = ui.allocate_exact_size(ENTRY, Sense::click());
        let painter = ui.painter();
        // One that is on can always be turned off.
        if response.hovered() && (why.is_none() || on) {
            painter.rect_filled(r, 2., theme::hover());
        }
        let (text, mark) = if why.is_none() {
            (theme::text(), theme::viewport::header_on())
        } else {
            (theme::disabled_text(), theme::disabled_text())
        };
        let middle = r.center().y;
        if on {
            paint_tick(painter, pos2(r.left() + 8., middle), mark);
        }
        paint_glyph(painter, pos2(r.left() + 24., middle), entry.glyph(), text);
        let font = egui::FontId::proportional(12.);
        painter.text(
            pos2(r.left() + 36., middle),
            Align2::LEFT_CENTER,
            entry.label(),
            font.clone(),
            text,
        );
        let covered = why.is_none() && entry.covered(settings, weight_map);
        if covered {
            painter.text(
                pos2(r.right() - 6., middle),
                Align2::RIGHT_CENTER,
                COVERED,
                font,
                theme::weak_text(),
            );
        }
        let note = match why {
            Some(why) => format!("\n{why}"),
            None if covered => "\nHidden where a mesh has the selected weight map".into(),
            // UVC-05: the lit switch alone would look broken.
            None if entry == AnalysisView::Checker && self.no_uv_map_selected() => {
                "\nNo UV map is selected: click one in the Vertex Maps list".into()
            }
            None if entry == AnalysisView::Weights && !weight_map => {
                "\nNo weight map is selected".into()
            }
            None => String::new(),
        };
        response.on_hover_text(format!("{}{note}", entry.tip()))
    }
}

#[cfg(test)]
#[path = "analysis_tests.rs"]
mod tests;
