//! Reordering the tool tabs by dragging them along the strip (TMB-41,
//! GitHub #208). The order is kept per tool set, app-wide, in the layouts'
//! state file; a tab the saved order doesn't name (a new one, or one a
//! switch brings in) takes its built-in place at the end. A plain click
//! still opens a tab; Reset Tab Order in a tab's menu brings back the
//! built-in order.
use crate::toolbox::{Category, ToolSet};
use crate::*;

pub(crate) const COMMAND: &str = "operandi.toolbox.tabOrder";

pub(crate) fn register(r: &mut crate::commands::command_handlers::Commands) {
    crate::commands::command_handlers::on_words(r, &[COMMAND], |app, call| {
        match app.tab_order_line(call.rest) {
            Ok(message) => app.status = message,
            Err(message) => {
                app.last_failure = Some(message.clone());
                app.status = message;
            }
        }
    });
}

fn order_args(rest: &str) -> Result<(ToolSet, String)> {
    let words = command::tokens(rest).map_err(str::to_owned)?;
    let args = operandi_core::command_args::bind(COMMAND, &words, &["set", "order"])?;
    let set = args[0]
        .and_then(ToolSet::named)
        .ok_or("Expected a tool set")?;
    Ok((
        set,
        args[1].ok_or("Expected a tab order, default, or ?")?.into(),
    ))
}

/// The tabs' saved names, comma-separated (a user tab is `form:<id>`).
fn tab_names(app: &Operandi, tabs: &[Category]) -> String {
    tabs.iter()
        .map(|&tab| app.tab_key(tab))
        .collect::<Vec<_>>()
        .join(",")
}

/// A drag belongs to the strip and tool set where it began. egui clears
/// the payload on Escape or release, even when that strip is no longer drawn.
struct TabDrag {
    strip: Id,
    set: ToolSet,
    tab: Category,
}

/// The insertion line's thickness while a tab is dragged.
const MARK_WIDTH: f32 = 2.;

/// The set's tabs in `order`'s order, then any `order` leaves out in their
/// built-in order. Names `order` has that the set lacks are skipped.
#[cfg(test)]
pub(crate) fn arranged(built_in: &[Category], order: &[String]) -> Vec<Category> {
    arranged_by(built_in, order, Category::named)
}

/// [`arranged`], with `named` reading the saved names (user tabs too).
fn arranged_by(
    built_in: &[Category],
    order: &[String],
    named: impl Fn(&str) -> Option<Category>,
) -> Vec<Category> {
    let mut out = Vec::with_capacity(built_in.len());
    for tab in order.iter().filter_map(|name| named(name)) {
        if built_in.contains(&tab) && !out.contains(&tab) {
            out.push(tab);
        }
    }
    for &tab in built_in {
        if !out.contains(&tab) {
            out.push(tab);
        }
    }
    out
}

impl Operandi {
    /// The current set's tabs in the order the strip shows them.
    pub(crate) fn ordered_tabs(&self) -> Vec<Category> {
        self.ordered_tabs_for(self.layouts.tool_set)
    }

    #[cfg(test)]
    pub(crate) fn ordered_tabs_for_test(&self, set: ToolSet) -> Vec<Category> {
        self.ordered_tabs_for(set)
    }

    fn ordered_tabs_for(&self, set: ToolSet) -> Vec<Category> {
        let order = self.layouts.tab_order.get(set.label());
        arranged_by(
            &self.set_tabs(set),
            order.map_or(&[][..], Vec::as_slice),
            |n| self.tab_named(n),
        )
    }

    /// Move `tab` to `index` in the current set's order and keep it.
    pub(crate) fn move_tool_tab(&mut self, tab: Category, index: usize) {
        let mut order = self.ordered_tabs();
        let Some(from) = order.iter().position(|&t| t == tab) else {
            return;
        };
        if from == index.min(order.len() - 1) {
            return;
        }
        order.remove(from);
        order.insert(index.min(order.len()), tab);
        self.execute_from(
            operandi_core::Source::Button,
            &format!(
                "{COMMAND} set:{} order:{}",
                self.layouts.tool_set.label(),
                operandi_core::command_record::quote(&tab_names(self, &order)),
            ),
        );
    }

    /// Reset Tab Order: the current set's built-in order again.
    pub(crate) fn reset_tool_tab_order(&mut self) {
        self.execute_from(
            operandi_core::Source::Menu,
            &format!(
                "{COMMAND} set:{} order:default",
                self.layouts.tool_set.label()
            ),
        );
    }

    pub(crate) fn tab_order_query(&self, rest: &str) -> Option<String> {
        let (set, value) = order_args(rest).ok()?;
        (value == "?").then(|| tab_names(self, &self.ordered_tabs_for(set)))
    }

    fn tab_order_line(&mut self, rest: &str) -> Result<String> {
        let (set, value) = order_args(rest)?;
        if value == "?" {
            return Ok(tab_names(self, &self.ordered_tabs_for(set)));
        }
        if value.eq_ignore_ascii_case("default") {
            self.layouts.tab_order.remove(set.label());
            self.write_layouts_state();
            return Ok(format!("{} tabs back in their built-in order", set.label()));
        }
        let built_in = self.set_tabs(set);
        let order = value
            .split(',')
            .map(|name| self.tab_named(name))
            .collect::<Option<Vec<_>>>();
        let Some(order) = order.filter(|tabs| {
            tabs.len() == built_in.len() && built_in.iter().all(|tab| tabs.contains(tab))
        }) else {
            return Err(format!(
                "List each {} tab once ({})",
                set.label(),
                tab_names(self, &built_in)
            ));
        };
        self.save_tab_order(set, &order);
        Ok(format!("{} tab order saved", set.label()))
    }

    fn save_tab_order(&mut self, set: ToolSet, order: &[Category]) {
        // Fill the visible slots in their new order. A temporarily unavailable
        // tab (e.g. Rig) keeps its saved place until it can be shown again.
        let previous = self
            .layouts
            .tab_order
            .remove(set.label())
            .unwrap_or_default();
        let mut visible = order.iter().map(|&tab| self.tab_key(tab));
        let mut seen = Vec::new();
        let mut names = Vec::new();
        for name in previous {
            if let Some(tab) = self.tab_named(&name).filter(|tab| order.contains(tab)) {
                if !seen.contains(&tab) {
                    seen.push(tab);
                    names.extend(visible.next());
                }
            } else {
                names.push(name);
            }
        }
        names.extend(visible);
        if !names
            .iter()
            .map(String::as_str)
            .eq(self.set_tabs(set).iter().map(|&tab| self.tab_key(tab)))
        {
            self.layouts.tab_order.insert(set.label().to_owned(), names);
        }
        self.write_layouts_state();
    }

    /// A tab's drag along the strip (TMB-41) and its menu. While dragging,
    /// a line marks where it will land; letting go moves it there.
    pub(crate) fn tool_tab_drag(&mut self, ui: &Ui, category: Category, response: &Response) {
        response.context_menu(|ui| {
            self.menu_owned_input = true;
            if ui.button("Reset Tab Order").clicked() {
                self.reset_tool_tab_order();
                ui.close();
            }
        });
        if response.drag_started_by(PointerButton::Primary) {
            egui::DragAndDrop::set_payload(
                ui.ctx(),
                TabDrag {
                    strip: ui.id(),
                    set: self.layouts.tool_set,
                    tab: category,
                },
            );
        }
    }

    /// Use the visible part of the UIC-100 strip for both the UIC-13
    /// insertion mark and the drop, after all tab rectangles are available.
    pub(crate) fn finish_tool_tab_drag(&mut self, ui: &Ui, strip: Rect) -> bool {
        let Some(drag) = egui::DragAndDrop::payload::<TabDrag>(ui.ctx()) else {
            return false;
        };
        if drag.strip != ui.id() || drag.set != self.layouts.tool_set {
            return false;
        }
        let Some(at) = ui
            .input(|i| i.pointer.interact_pos())
            .filter(|&at| strip.intersect(ui.clip_rect()).contains(at))
        else {
            return true;
        };
        let category = drag.tab;
        let index = self.tab_drop_index(category, at.y);
        if ui.input(|i| i.pointer.button_released(PointerButton::Primary)) {
            self.move_tool_tab(category, index);
            return true;
        }
        // Over its own place the drop changes nothing, so no line
        // (Sylvain, 2026-12-03): it shows only where the tab would move.
        let stays = self.ordered_tabs().iter().position(|&t| t == category) == Some(index);
        if !stays && let Some(y) = self.tab_drop_line(category, index) {
            let line = Stroke::new(MARK_WIDTH, theme::workspace::drop_indicator());
            ui.painter().hline(strip.x_range(), y, line);
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        true
    }

    /// Where a dragged tab lands for the pointer at `y`: among the other
    /// tabs, before the first whose middle is below the pointer.
    fn tab_drop_index(&self, dragged: Category, y: f32) -> usize {
        self.ordered_tabs()
            .into_iter()
            .filter(|&t| t != dragged)
            .filter_map(|t| self.tab_hit_rect(t))
            .take_while(|r| r.center().y < y)
            .count()
    }

    /// The insertion line's height for `index` (between two tabs, or at
    /// either end of the strip).
    fn tab_drop_line(&self, dragged: Category, index: usize) -> Option<f32> {
        let others: Vec<Rect> = self
            .ordered_tabs()
            .into_iter()
            .filter(|&t| t != dragged)
            .filter_map(|t| self.tab_hit_rect(t))
            .collect();
        match (
            index.checked_sub(1).and_then(|i| others.get(i)),
            others.get(index),
        ) {
            (Some(above), Some(below)) => Some((above.bottom() + below.top()) / 2.),
            (Some(above), None) => Some(above.bottom()),
            (None, Some(below)) => Some(below.top()),
            (None, None) => None,
        }
    }

    fn tab_hit_rect(&self, tab: Category) -> Option<Rect> {
        let label = self.category_tab_label(tab);
        self.toolbox_rects
            .get(&format!("Category {label}"))
            .copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_order_leads_and_missing_tabs_follow_in_built_in_order() {
        let built_in = [Category::Create, Category::Select, Category::Deform];
        let order = ["Deform".to_owned(), "Nope".to_owned(), "Create".to_owned()];
        assert_eq!(
            arranged(&built_in, &order),
            [Category::Deform, Category::Create, Category::Select]
        );
        assert_eq!(arranged(&built_in, &[]), built_in);
        // An order saved since Create became Main reads the same.
        let order = ["Deform".to_owned(), "Main".to_owned()];
        assert_eq!(
            arranged(&built_in, &order),
            [Category::Deform, Category::Create, Category::Select]
        );
    }
}
