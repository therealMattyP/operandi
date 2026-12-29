//! The toolbox keys (measured 2026-12-22, shortcut answers, third pass,
//! item 7): F2 modeling, F3 brush and F4 setup tools as a popover at the
//! pointer, the tools with their tabs on top and the active tool's
//! properties below; the same key closes it (panel_popover.rs). Each opens
//! on the tab it showed last. The docked toolbox keeps its own set and tab.
use crate::toolbox::ToolSet;
use crate::*;

/// The Input Map lines behind F2, F3 and F4.
pub(crate) const MODELING_LINE: &str = "operandi.panel.popover panel:modelingTools";
pub(crate) const BRUSH_LINE: &str = "operandi.panel.popover panel:brushTools";
pub(crate) const SETUP_LINE: &str = "operandi.panel.popover panel:setupTools";

/// The sets with a popover, and its name.
pub(crate) const SETS: [(ToolSet, &str); 3] = [
    (ToolSet::Model, "Modeling Tools"),
    (ToolSet::Brush, "Brush Tools"),
    (ToolSet::Setup, "Setup Tools"),
];

/// How much of the popover the tools take; the active tool's properties
/// get the rest.
const TOOLS_SHARE: f32 = 0.6;
/// The gap between the two.
const GAP: f32 = 6.;

/// `set`'s popover name.
pub(crate) fn name(set: ToolSet) -> &'static str {
    SETS.iter()
        .find(|(s, _)| *s == set)
        .map_or("Toolbox", |(_, name)| name)
}

impl Operandi {
    /// The popover's body: `set`'s tools above the tool properties.
    pub(crate) fn tool_set_popover_ui(&mut self, ui: &mut Ui, set: ToolSet) {
        let all = ui.available_rect_before_wrap();
        let split = all.top() + (all.height() * TOOLS_SHARE).round();
        let tools = Rect::from_min_max(all.min, pos2(all.right(), split));
        let props = Rect::from_min_max(pos2(all.left(), split + GAP), all.max);
        ui.scope_builder(UiBuilder::new().max_rect(tools), |ui| {
            self.tools_of_set(ui, set)
        });
        ui.painter()
            .hline(all.x_range(), split + GAP / 2., (1.0f32, theme::border()));
        self.tool_properties_panel(ui, props, false);
        ui.allocate_rect(all, Sense::hover());
    }

    /// The toolbox drawn on `set`, with the docked one's set and tab put
    /// back afterwards.
    fn tools_of_set(&mut self, ui: &mut Ui, set: ToolSet) {
        let layouts = &mut self.layouts;
        let docked = (
            layouts.tool_set,
            layouts.uv_tab,
            layouts.tool_tabs_horizontal.take(),
            // On its own the toolbox leaves Tool Properties to us.
            std::mem::replace(&mut layouts.mixed_dock, true),
            self.category,
        );
        self.layouts.tool_set = set;
        self.layouts.uv_tab = false;
        let tabs = &mut self.panel_popovers.tool_tabs;
        let shown = tabs.iter().find(|(s, _)| *s == set).map(|(_, tab)| *tab);
        if let Some(tab) = shown.or(set.first_category()) {
            self.category = tab;
        }
        self.toolbox_full(ui);
        if self.set_tabs(set).contains(&self.category) {
            let tabs = &mut self.panel_popovers.tool_tabs;
            tabs.retain(|(s, _)| *s != set);
            tabs.push((set, self.category));
        }
        (
            self.layouts.tool_set,
            self.layouts.uv_tab,
            self.layouts.tool_tabs_horizontal,
            self.layouts.mixed_dock,
            self.category,
        ) = docked;
    }
}
