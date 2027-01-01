//! The Collapsed tool bar (TMB-09, TMB-11, TMB-30; toolbar_mode.rs has
//! the modes): only the tab strip, always shown in its own column, the
//! view starting after it. Hovering or clicking a tab opens a pop-out
//! in front of that tab (Sylvain, 2026-11-30), kept inside the view below
//! its header, with its tools in the same rows as Open (Jason,
//! 2026-12-31), or one to a row in the layout's button look (the
//! maintainer, 2026-11-30). Moving away
//! closes it while no tool has been picked; picking a tool adds its Tool
//! Properties beside the icons and keeps the pop-out open until the tool
//! is dropped, and while it is kept, hovering other tabs doesn't switch
//! it.
use crate::toolbar_mode::STRIP_HIDE_SECONDS;
use crate::*;
use theme::chrome;

/// Tool Properties' width in the pop-out when the bar has never been
/// open in this layout.
const PROPERTIES_WIDTH: f32 = 260.;
/// How far outside the strip and the pop-out the pointer may stray before
/// it counts as leaving.
const SLACK: f32 = 8.;

impl Operandi {
    /// Collapsed in a dock tree (Jason, 2026-11-29): the views take the
    /// whole width, and the strip floats over their left edge in its own
    /// layer, as the tabs do in Open and Compact.
    pub(crate) fn collapsed_float(&mut self, ui: &Ui) {
        let area = ui.max_rect();
        let column = Rect::from_min_size(
            area.min,
            vec2(crate::toolbar_mode::collapsed_width(), area.height()),
        );
        egui::Area::new(Id::new("collapsed-tool-strip"))
            .order(egui::Order::Middle)
            .fixed_pos(column.min)
            .constrain(false)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                ui.set_clip_rect(column);
                // Only the strip below the header row takes the pointer;
                // the rest of the column is the view's.
                let inner = column.shrink(toolbox::DOCK_PANEL_INSET);
                let mut child = ui.new_child(UiBuilder::new().max_rect(inner));
                self.toolbar.collapsed_floating = true;
                self.collapsed_toolbar(&mut child);
                self.toolbar.collapsed_floating = false;
                // TMB-13b, c: the strip's outer edge is the bar's edge:
                // dragging it outward goes back to Compact, then Open.
                if let Some(strip) = self.toolbar.collapsed_strip {
                    // The visible grip down the strip's right edge, from
                    // the header's bottom (Sylvain, 2026-11-30).
                    let edge = Rect::from_min_max(
                        pos2(
                            strip.right() - crate::toolbar_mode::STRIP_EDGE_GRAB,
                            strip.top() - toolbox::DOCK_PANEL_INSET,
                        ),
                        strip.max,
                    );
                    let response =
                        ui.interact(edge, Id::new("collapsed-strip-edge"), Sense::drag());
                    if response.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    }
                    crate::toolbar_mode::paint_grip(
                        ui,
                        edge,
                        response.hovered() || response.dragged() || self.toolbar.strip_drag,
                    );
                    self.toolbox_rects
                        .insert("Collapsed strip edge".into(), edge);
                    // The drag itself runs in strip_edge_gesture, so it
                    // goes on through Compact to Open in one go.
                    if response.drag_started() {
                        self.start_strip_drag(0.);
                    }
                }
            });
        self.toolbar.strip_rect = self.toolbar.collapsed_strip;
    }

    pub(crate) fn collapsed_toolbar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        let area = ui.max_rect();
        // The strip starts under the views' header row, as Open's and
        // Compact's does (Jason, 2026-11-29; TMB-08), and draws nothing
        // over it (Sylvain, 2026-11-30): its background from the header's
        // bottom, the tabs an inset below.
        // In its own column (Sylvain, 2026-12-02) too: the corner beside
        // the view's header row stays empty, so the top tab lines up with
        // the top of its pop-out's first header (the maintainer,
        // 2026-12-09; TMB-08).
        let top = (area.top() + crate::viewport_buttons::HEADER_CLEARANCE).min(area.bottom());
        // The tabs, then the grip beside them (Sylvain, 2026-11-30).
        let strip = Rect::from_min_max(
            pos2(area.left(), top),
            pos2(
                area.left() + toolbox::CATEGORY_HIT_WIDTH + crate::toolbar_mode::STRIP_EDGE_GRAB,
                area.bottom(),
            ),
        );
        self.toolbar.collapsed_strip = Some(strip);
        // Floating over the views, the bar has no panel of its own to
        // grip; in a floating window or an old column layout it does.
        if !self.toolbar.collapsed_floating {
            self.panel_dot(
                ui,
                crate::panel_dot::Dot::Side(floating::Panel::Toolbox),
                area.expand(toolbox::DOCK_PANEL_INSET),
                Some(crate::panel_dot::header_edge(
                    area.expand(toolbox::DOCK_PANEL_INSET),
                    16.,
                )),
            );
        } else {
            ui.painter().rect_filled(
                Rect::from_min_max(
                    pos2(
                        area.left() - toolbox::DOCK_PANEL_INSET,
                        top - toolbox::DOCK_PANEL_INSET,
                    ),
                    pos2(area.left() + toolbox::CATEGORY_HIT_WIDTH, area.bottom()),
                ),
                0.,
                chrome::header(),
            );
        }
        let categories = self.tool_categories(ui);
        if categories.is_empty() {
            self.toolbar.flyout = None;
            self.toolbar.flyout_rect = None;
            return;
        }
        let shown = self.category;
        let reordering =
            self.vertical_tool_tabs(ui, crate::toolbar_mode::tabs_of(strip), &categories);
        // A click on a tab shows it (TMB-10); a click or a hover opens its
        // pop-out unless one is kept for a tool (TMB-11, TMB-30).
        let clicked = self.category != shown;
        let pointer = ctx.input(|i| i.pointer.hover_pos());
        // UIC-21: crossing a tab during a reorder is not a request to open it.
        let hovered = pointer.filter(|_| !reordering).and_then(|p| {
            categories.entries().find(|&c| {
                self.toolbox_rects
                    .get(&format!("Category {}", self.category_tab_label(c)))
                    .is_some_and(|r| r.contains(p))
            })
        });
        let tool = self.tool_is_active();
        let props_away = self.tool_properties_elsewhere();
        // Picking a tool closes the pop-out (Jason, 2026-11-29, replacing
        // TMB-30's Tool Properties beside the list): its properties come
        // up in Compact's popover instead, or in the Tool Properties panel
        // when one is elsewhere (TMB-44).
        if !tool {
            self.toolbar.flyout_tool = false;
        } else {
            if self.toolbar.flyout.is_some() && !self.toolbar.flyout_tool {
                self.toolbar.flyout = None;
            }
            self.toolbar.flyout_tool = true;
        }
        self.toolbar.flyout_locked = false;
        if !self.toolbar.flyout_locked
            && let Some(tab) = hovered.or(clicked.then_some(self.category))
        {
            self.toolbar.flyout = Some(tab);
            self.category = tab;
        }
        let inside = pointer.is_some_and(|p| {
            strip.expand(SLACK).contains(p)
                || self
                    .toolbar
                    .flyout_rect
                    .is_some_and(|r| r.expand(SLACK).contains(p))
        });
        if inside {
            self.toolbar.flyout_inside_at = now;
        }
        // A pop-up opened from a button (a flyout's list) hangs outside it.
        let menu_open = egui::Popup::is_any_open(&ctx);
        if !self.toolbar.flyout_locked
            && !menu_open
            && now - self.toolbar.flyout_inside_at > STRIP_HIDE_SECONDS
        {
            self.toolbar.flyout = None;
        } else if !inside && self.toolbar.flyout.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(STRIP_HIDE_SECONDS));
        }
        // The Tool Properties popover, beside the strip the first time.
        if !props_away {
            let column = Rect::from_min_max(
                area.min - Vec2::splat(toolbox::DOCK_PANEL_INSET),
                area.max + Vec2::splat(toolbox::DOCK_PANEL_INSET),
            );
            let width = self.toolbar.popout_width.unwrap_or(PROPERTIES_WIDTH);
            self.tool_properties_popout(ui, column, width);
        }
        let Some(tab) = self.toolbar.flyout else {
            self.toolbar.flyout_rect = None;
            return;
        };
        self.collapsed_flyout(&ctx, area, strip, tab);
    }

    /// The pop-out beside the strip: the tab's tools, and Tool Properties beside them while a tool picked here is active.
    fn collapsed_flyout(&mut self, ctx: &Context, area: Rect, strip: Rect, tab: toolbox::Category) {
        let inset = toolbox::DOCK_PANEL_INSET;
        let look = self.collapsed_look();
        let icons = self.collapsed_list_width(ctx);
        let properties = self
            .toolbar
            .flyout_locked
            .then(|| self.toolbar.popout_width.unwrap_or(PROPERTIES_WIDTH));
        let width = icons + properties.unwrap_or(0.);
        // In front of the hovered tab and inside the view, below its
        // header row (Sylvain, 2026-11-30): centred on the tab, moved
        // down below the header or up off the bottom so it never covers
        // the view's menus or leaves the view. Only as tall
        // as its tools (as last drawn); taller than the view, it scrolls.
        let lowest = area.bottom() + inset;
        // Never over the views' header row.
        let header = area.top() + crate::viewport_buttons::HEADER_CLEARANCE;
        let highest = strip.top().max(header) - inset;
        let room = (lowest - highest).max(0.);
        // A tab not drawn yet is measured in one invisible frame first, so
        // the pop-out never shows at a size or place it then leaves.
        let measured = self
            .toolbar
            .flyout_content
            .iter()
            .find(|(shown, _)| *shown == tab)
            .map(|(_, height)| *height);
        let content = match measured {
            Some(height) => height + 2. * inset,
            None => {
                ctx.request_repaint();
                room
            }
        };
        let height = content.min(room);
        // Centred on the hovered tab (Sylvain, 2026-11-30), then moved
        // to stay inside the view.
        let label = self.category_tab_label(tab);
        let centred = self
            .toolbox_rects
            .get(&format!("Category {label}"))
            .map_or(highest, |r| r.center().y - height / 2.);
        let top = centred.min(lowest - height).max(highest);
        let rect = Rect::from_min_size(
            pos2(strip.right() + inset + operandi_layout::GAP, top),
            vec2(width, height),
        );
        self.toolbar.flyout_rect = Some(rect);
        egui::Area::new(Id::new("collapsed-tool-flyout"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .constrain(false)
            .fade_in(false)
            .show(ctx, |ui| {
                if measured.is_none() {
                    ui.set_invisible();
                }
                ui.set_clip_rect(rect);
                chrome::apply(ui);
                // The whole rect is the pop-out's: the view never takes a
                // press on an empty part of it.
                ui.allocate_rect(rect, Sense::hover());
                ui.painter().rect_filled(rect, 0., chrome::background());
                ui.painter().rect_stroke(
                    rect,
                    0.,
                    Stroke::new(1.0f32, chrome::border()),
                    StrokeKind::Inside,
                );
                let list = Rect::from_min_size(rect.min, vec2(icons, rect.height()))
                    .shrink(toolbox::DOCK_PANEL_INSET);
                self.toolbox_rects
                    .insert("Collapsed flyout tools".into(), list);
                let mut child = ui.new_child(
                    UiBuilder::new()
                        .id_salt("collapsed-flyout-list")
                        .max_rect(list),
                );
                child.set_clip_rect(list);
                let form = self.tab_form(tab);
                let jump = crate::toolbar_mode::take_scroll_jump(&child);
                let scroll = ScrollArea::vertical()
                    .id_salt("collapsed-flyout-body")
                    .auto_shrink([false, false])
                    .max_height(list.height());
                // Tool Bar Scroll Bars (off by default) adds a bar.
                let mut scroll = crate::window_layout::toolbar_scroll_bars::configure(
                    &mut child,
                    scroll,
                    egui::scroll_area::ScrollSource::ALL,
                );
                if let Some(offset) = jump {
                    scroll = scroll.vertical_scroll_offset(offset);
                }
                let scrolled = scroll.show(&mut child, |ui| {
                    crate::window_layout::toolbar_scroll_bars::leave_room(ui);
                    // TMB-11: one tool per row with its name, under the
                    // group headers, or as the layout says Open's rows
                    // side by side (Jason, 2026-12-31); icons only, it is
                    // Compact's column of cells.
                    let icons_only = look == crate::toolbar_mode::BarButtons::Icons;
                    let rows = look == crate::toolbar_mode::BarButtons::Rows;
                    self.toolbar.drawing_popout = true;
                    self.toolbar.drawing_list = !icons_only && !rows;
                    self.toolbar.drawing_compact = icons_only;
                    self.toolbar.bar_icons = (!rows).then(|| look.icon_mode());
                    if icons_only {
                        ui.style_mut().interaction.tooltip_delay =
                            crate::toolbar_mode::tooltip_delay();
                    }
                    self.draw_form(ui, &form);
                    self.toolbar.drawing_popout = false;
                    self.toolbar.drawing_list = false;
                    self.toolbar.drawing_compact = false;
                    self.toolbar.bar_icons = None;
                });
                let height = scrolled.content_size.y;
                match self
                    .toolbar
                    .flyout_content
                    .iter_mut()
                    .find(|(t, _)| *t == tab)
                {
                    Some(entry) => entry.1 = height,
                    None => self.toolbar.flyout_content.push((tab, height)),
                }
                self.tool_scroll_cues(&child, &scrolled);
                if properties.is_some() {
                    let props = Rect::from_min_max(pos2(rect.left() + icons, rect.top()), rect.max)
                        .shrink(toolbox::DOCK_PANEL_INSET);
                    ui.painter().vline(
                        props.left() - toolbox::DOCK_PANEL_INSET,
                        rect.y_range(),
                        Stroke::new(1.0f32, chrome::border()),
                    );
                    self.tool_properties_panel(ui, props, false);
                }
            });
    }

    /// The Collapsed pop-out's button look in this layout (icon and name,
    /// one tool to a row, by default).
    pub(crate) fn collapsed_look(&self) -> crate::toolbar_mode::BarButtons {
        self.bar_buttons(crate::toolbar_mode::ToolbarMode::Collapsed)
            .unwrap_or(crate::toolbar_mode::BarButtons::IconsText)
    }

    /// The pop-out's tool list width, its insets included: one icon cell
    /// wide with icons only; as wide as Open's tools with Open's rows (Jason,
    /// 2026-12-31), never narrower than Open starts at, so names keep
    /// their room; else with names, as wide as the longest name in
    /// the set's tabs needs (Sylvain, 2026-12-02), as Compact fits its
    /// column. The pop-out shows no keys, so they take no room.
    pub(crate) fn collapsed_list_width(&self, ctx: &Context) -> f32 {
        let look = self.collapsed_look();
        // Tool Bar Scroll Bars' bar gets its own room, so the icon cell
        // and names keep theirs.
        let bar = crate::window_layout::toolbar_scroll_bars::room();
        if look == crate::toolbar_mode::BarButtons::Icons {
            return crate::toolbar_mode::compact_width() + bar;
        }
        if look == crate::toolbar_mode::BarButtons::Rows {
            use crate::toolbar_mode::{INNER_STRIP_WIDTH, OPEN_DEFAULT};
            let open = self.toolbar.popout_width.unwrap_or(OPEN_DEFAULT);
            return open.max(OPEN_DEFAULT) - INNER_STRIP_WIDTH + bar;
        }
        let forms: Vec<String> = self
            .set_tabs(self.layouts.tool_set)
            .into_iter()
            .map(|tab| self.tab_form(tab))
            .collect();
        let forms: Vec<&str> = forms.iter().map(String::as_str).collect();
        self.bar_fit_width(ctx, &forms, look.icon_mode(), false)
            .ceil()
            + bar
    }
}
