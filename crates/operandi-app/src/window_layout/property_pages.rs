//! The Properties panel's picked tabs (UIC-100): one tab, or several
//! stacked in one page. Ctrl+click on a tab adds or removes it; a plain
//! click goes back to one. Spec: properties-tab-multi-select, PT-01..16.
//!
//! `Operandi::properties_tab` is the last tab picked, and while the panel
//! draws, the tab whose rows are being drawn. Code that wants to show a tab
//! just sets it: `settle` then shows that tab alone, unless it is already
//! on show. Not part of the document and not saved, like the single shown
//! tab before it (PT-16).
use crate::*;

/// Height of a tab's heading in a stacked page: a little taller than a
/// section bar, which sits under it.
const HEADING_HEIGHT: f32 = 22.;
/// Keeps a heading's fold apart from a section of the same name ("Surface")
/// in the saved folds (PT-12).
const FOLD_KEY: &str = "properties-tab/";

/// What a click on a tab does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TabClick {
    /// Leaves only this tab (PT-03; Cmd+click on a Mac too, PT-04).
    Only,
    /// Ctrl+click, on a Mac too: adds or removes it (PT-01/02).
    Toggle,
    /// Shift or Option: nothing, there is no range pick (PT-04).
    Nothing,
}

impl TabClick {
    pub(crate) fn from_modifiers(m: Modifiers) -> Self {
        if m.shift || m.alt {
            Self::Nothing
        } else if m.ctrl {
            Self::Toggle
        } else {
            Self::Only
        }
    }
}

/// Which tabs are picked, for each layout's Properties panel.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PropertyPages {
    /// The picked tabs, in click order (drawn in strip order, PT-06).
    pub(crate) picked: Vec<String>,
    /// The layout `picked` belongs to, and the other layouts' own (PT-16).
    layout: String,
    others: BTreeMap<String, Vec<String>>,
    /// While drawing: the rows tabs share (Name, a layer's title) belong to
    /// another picked tab, so this one leaves them out (PT-10).
    pub(crate) shared_rows_elsewhere: bool,
}

impl PropertyPages {
    /// Brings the picks up to date before drawing `tabs`, the selection's
    /// tabs in `layout`. `shown` is `Operandi::properties_tab`.
    pub(crate) fn settle(&mut self, layout: &str, shown: &mut String, tabs: &[String]) {
        // Something asked for a tab that isn't on show: that one, alone.
        let asked = !self.picked.contains(shown);
        if self.layout != layout {
            let left = std::mem::replace(&mut self.layout, layout.to_owned());
            self.others.insert(left, self.picked.clone());
            // A layout seen for the first time starts from what was shown.
            if let Some(own) = self.others.remove(layout) {
                self.picked = own;
                if !asked && let Some(last) = self.picked.last() {
                    shown.clone_from(last);
                }
            }
        }
        if !self.picked.contains(shown) {
            self.picked = vec![shown.clone()];
        }
        // Nothing selected has no tabs; the picks wait for the next item.
        let Some(first) = tabs.first() else {
            return;
        };
        // PT-14: on every change of item, Shader Tree row or Render, tabs
        // it doesn't have are dropped for good; the first tab when none is
        // left (UIC-101). To change that rule, change these lines.
        self.picked.retain(|t| tabs.contains(t));
        if self.picked.is_empty() {
            self.picked.push(first.clone());
        }
        self.show_last_if_gone(shown);
    }

    /// A click on `tab`.
    pub(crate) fn click(&mut self, shown: &mut String, tab: &str, how: TabClick) {
        match how {
            TabClick::Nothing => {}
            TabClick::Only => {
                self.picked = vec![tab.to_owned()];
                tab.clone_into(shown);
            }
            TabClick::Toggle if !self.picked.iter().any(|t| t == tab) => {
                self.picked.push(tab.to_owned());
                tab.clone_into(shown);
            }
            // PT-02: one tab always stays picked.
            TabClick::Toggle if self.picked.len() > 1 => {
                self.picked.retain(|t| t != tab);
                self.show_last_if_gone(shown);
            }
            TabClick::Toggle => {}
        }
    }

    fn show_last_if_gone(&self, shown: &mut String) {
        if !self.picked.contains(shown)
            && let Some(last) = self.picked.last()
        {
            shown.clone_from(last);
        }
    }

    /// The picked ones of `tabs`, in strip order (PT-06).
    pub(crate) fn in_order(&self, tabs: &[String]) -> Vec<String> {
        tabs.iter()
            .filter(|t| self.picked.contains(t))
            .cloned()
            .collect()
    }
}

/// A tab's heading in a stacked page (PT-08): a fold triangle, its name in
/// bold and a line. True while it is open; a click folds it (PT-11).
fn heading(ui: &mut Ui, tab: &str) -> bool {
    let key = format!("{FOLD_KEY}{tab}");
    let open = !crate::form::rows::is_folded(&key, false);
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), HEADING_HEIGHT), Sense::click());
    #[cfg(test)]
    crate::ui_inventory::row_rect(&key, rect);
    let painter = ui.painter();
    let after = crate::form::rows::fold_triangle(painter, rect, open);
    let bold = crate::typography::bold_font(ui.ctx());
    let fake_bold = bold.is_none();
    let galley = painter.layout_no_wrap(
        tab.to_owned(),
        bold.unwrap_or_else(crate::typography::standard_font),
        theme::text(),
    );
    let at = pos2(after, rect.center().y - galley.size().y / 2.);
    if fake_bold {
        // No bold face installed: drawn twice, as bold list names are.
        painter.galley(at + vec2(0.5, 0.), galley.clone(), theme::text());
    }
    painter.galley(at, galley, theme::text());
    painter.line_segment(
        [
            pos2(rect.left(), rect.bottom() - 0.5),
            pos2(rect.right(), rect.bottom() - 0.5),
        ],
        Stroke::new(1.0_f32, theme::weak_text()),
    );
    response.widget_info(|| WidgetInfo::selected(WidgetType::CollapsingHeader, true, open, tab));
    if response.clicked() {
        crate::form::rows::flip(&key);
    }
    open
}

impl Operandi {
    /// The Properties panel's tabs for what is selected now, in strip order.
    fn properties_strip(&self) -> Vec<String> {
        // A selected op adds one tab per falloff, named after it (MSF-04).
        if self.mesh_op_tab() {
            return self.mesh_op_tabs();
        }
        self.property_tabs()
            .into_iter()
            .map(str::to_owned)
            .chain(self.kit_property_tabs())
            .collect()
    }

    /// Selected-item Properties: category tabs down the right edge, one per
    /// kind of property the selection has, and the rows beside them.
    /// `tabs_id` keeps two copies (the panel and Mini Properties) apart.
    pub(crate) fn properties_body(&mut self, ui: &mut Ui, body: Rect, tabs_id: &str) {
        let tabs = self.properties_strip();
        self.property_pages
            .settle(&self.layouts.current, &mut self.properties_tab, &tabs);
        let content = self.properties_tab_strip(ui, body, tabs_id, &tabs);
        let picked = self.property_pages.in_order(&tabs);
        // Presets ⏷ / One Tab ⏷ / All Tabs ⏷ (panel_presets.rs) over the
        // rows; what their menus asked for runs here, with the panel's rows.
        let content = if tabs.is_empty() || self.panel_preset_kind().is_none() {
            content
        } else {
            let header = Rect::from_min_size(
                content.min,
                vec2(content.width(), crate::panel_presets::HEADER),
            );
            // Its right edge lines up with the rows', which stop short of
            // the scroll bar.
            let room = crate::form::layout::scroll_bar_room(ui);
            let menus =
                Rect::from_min_max(header.min, pos2(header.right() - room, header.bottom()));
            ui.scope_builder(UiBuilder::new().max_rect(menus), |ui| {
                self.panel_preset_header(ui, &picked, &tabs);
            });
            self.run_panel_preset(ui, &tabs);
            Rect::from_min_max(pos2(content.left(), header.bottom()), content.max)
        };
        ui.scope_builder(UiBuilder::new().max_rect(content), |ui| {
            // One scroll area whatever is picked, so its offset stays when
            // a tab is added or removed (PT-09).
            ScrollArea::vertical()
                .id_salt("item-properties")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // Rows stop short of the scroll bar (it floats over
                    // the content otherwise).
                    let room = crate::form::layout::scroll_bar_room(ui);
                    ui.set_max_width((ui.available_width() - room).max(0.));
                    self.picked_tab_rows(ui, &picked);
                });
        });
        // MSS-20: the Add Selection browser, from the list or an op's tab;
        // once however many of the op's tabs are on show.
        if self.mesh_op_tab() {
            self.add_selection_browser(ui.ctx());
        }
    }

    /// Draws the strip down `body`'s right edge, takes its clicks and
    /// returns the room left for the rows.
    fn properties_tab_strip(
        &mut self,
        ui: &mut Ui,
        body: Rect,
        tabs_id: &str,
        tabs: &[String],
    ) -> Rect {
        if tabs.is_empty() {
            self.properties_tab_rects.clear();
            return body;
        }
        let strip = Rect::from_min_max(
            pos2(body.right() - crate::side_tabs::WIDTH, body.top()),
            body.max,
        );
        let pages = &self.property_pages;
        let labels: Vec<(&str, bool)> = tabs
            .iter()
            .map(|t| (t.as_str(), pages.picked.contains(t)))
            .collect();
        let rects = &mut self.properties_tab_rects;
        if let Some(index) = crate::side_tabs::show(ui, tabs_id, strip, &labels, rects) {
            let how = TabClick::from_modifiers(ui.input(|i| i.modifiers));
            self.property_pages
                .click(&mut self.properties_tab, &tabs[index], how);
        }
        Rect::from_min_max(body.min, pos2(strip.left() - 2., body.bottom()))
    }

    /// The rows of the `picked` tabs: one tab's as they are, several under
    /// a heading each (PT-08).
    fn picked_tab_rows(&mut self, ui: &mut Ui, picked: &[String]) {
        let last = self.properties_tab.clone();
        // One label edge for the whole page (UIC-111).
        let page = format!("properties/{}", picked.join("+"));
        let asked = crate::form::rows::scope(ui, &page, |ui| match picked {
            [] => {
                self.properties_tab_rows(ui, "");
                None
            }
            [tab] => self.one_picked_tab(ui, tab),
            _ => self.stacked_tabs(ui, picked),
        });
        self.properties_tab = asked.unwrap_or(last);
    }

    /// PT-06..13: the tabs under each other. A folded tab keeps its Name
    /// row to itself, so no other tab shows it instead (PT-10/11).
    fn stacked_tabs(&mut self, ui: &mut Ui, picked: &[String]) -> Option<String> {
        let shared = picked.iter().position(|t| self.tab_has_name_row(t));
        let mut asked = None;
        for (index, tab) in picked.iter().enumerate() {
            if !heading(ui, tab) {
                continue;
            }
            self.property_pages.shared_rows_elsewhere = shared.is_some_and(|s| s != index);
            // Tabs may use the same widget ids: they never met before.
            let wants = ui.push_id(("properties-tab", tab), |ui| self.one_picked_tab(ui, tab));
            asked = asked.or(wants.inner);
            self.property_pages.shared_rows_elsewhere = false;
        }
        asked
    }

    /// Draws `tab`'s rows; returns the tab they asked to show instead (Show
    /// Camera Overlay opens the overlay's).
    fn one_picked_tab(&mut self, ui: &mut Ui, tab: &str) -> Option<String> {
        tab.clone_into(&mut self.properties_tab);
        self.properties_tab_rows(ui, tab);
        (self.properties_tab != tab).then(|| self.properties_tab.clone())
    }

    /// Does `tab` start with the Name row tabs share (UIC-104)? Matches
    /// what `properties_tab_rows` draws; a test compares the two.
    fn tab_has_name_row(&self, tab: &str) -> bool {
        use crate::environment_ui::EnvironmentRow;
        use crate::material_layout::{TAGS_TAB, USER_CHANNELS_TAB};
        if self.mesh_op_tab() {
            return false;
        }
        if !self.shader_properties_active() {
            return true;
        }
        let extra = [
            USER_CHANNELS_TAB,
            TAGS_TAB,
            crate::shading_panel::LOCATOR_TAB,
        ];
        !matches!(self.shading.environment, Some(EnvironmentRow::Item(_))) && !extra.contains(&tab)
    }

    /// One Properties tab's rows.
    pub(crate) fn properties_tab_rows(&mut self, ui: &mut Ui, tab: &str) {
        if self.shader_properties_active() {
            self.shading_properties(ui);
        } else if self.mesh_op_tab() {
            self.mesh_op_properties_panel(ui, tab);
        } else {
            // A tab only kits fill has no rows of Operandi's.
            if self.kit_property_tabs().iter().any(|t| t == tab) {
                self.item_name_row(ui);
            } else {
                self.item_properties(ui, tab);
            }
            self.kit_item_sections(ui, tab);
        }
    }
}
