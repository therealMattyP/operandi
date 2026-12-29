//! Ctrl+Shift+Home, End, Page Up and Page Down switch the tabs of the
//! panel under the pointer (measured 2026-12-22): Home opens the first tab,
//! End the last, Page Up the next one to the right and Page Down the one to
//! the left, wrapping at both ends.
//!
//! - The pointer picks the panel, as for Maximise (MN-08.2): the innermost
//!   panel with more than one tab, a view's as well as a list's. Other
//!   panels keep their tabs.
//! - A key opens a tab as a click on it does: layout, not scene, so never
//!   an undo step.
//! - Floating windows run the same keys for their own tabs.
//! - The toolbox's tabs aren't a panel's: they have Ctrl+Tab
//!   (tool_tab_cycle.rs).
use crate::floating::Panel;
use crate::*;
use egui_tiles::{Container, Tile, TileId, Tree};
use operandi_layout::Pane;

/// The tab group a key acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TabGroup {
    /// The Items or Properties panel's own tabs.
    Side(Panel),
    /// A tab row of a dock tree: the main window's (`None`) or a floating
    /// window's.
    Tree(Option<u32>, TileId),
}

/// Which tab a key opens.
#[derive(Clone, Copy, Debug)]
enum Step {
    First,
    Last,
    Next,
    Previous,
}

impl Step {
    /// The tab to open, of `count` with `active` in front.
    fn from(self, active: usize, count: usize) -> usize {
        match self {
            Self::First => 0,
            Self::Last => count - 1,
            Self::Next => (active + 1) % count,
            Self::Previous => (active + count - 1) % count,
        }
    }
}

/// The tabs of `id` that aren't hidden, if it is a tab group.
fn shown_tabs(tree: &Tree<Pane>, id: TileId) -> Vec<TileId> {
    match tree.tiles.get(id) {
        Some(Tile::Container(Container::Tabs(tabs))) => tabs
            .children
            .iter()
            .copied()
            .filter(|&tab| tree.tiles.is_visible(tab))
            .collect(),
        _ => Vec::new(),
    }
}

/// The tiles under `pos`, from the root in. Only front tabs count: the
/// others keep the place they were last drawn at.
fn tiles_at(tree: &Tree<Pane>, pos: Pos2) -> Vec<TileId> {
    let mut path = Vec::new();
    let under = |&tile: &TileId| {
        tree.tiles.is_visible(tile) && tree.tiles.rect(tile).is_some_and(|r| r.contains(pos))
    };
    let mut next = tree.root.filter(under);
    while let Some(id) = next {
        path.push(id);
        next = match tree.tiles.get(id) {
            Some(Tile::Container(Container::Tabs(tabs))) => tabs.active.filter(under),
            Some(Tile::Container(container)) => container.children().copied().find(under),
            _ => None,
        };
    }
    path
}

impl Operandi {
    /// The tab group under the pointer in the window `ctx` draws.
    pub(crate) fn tab_group_under_pointer(&self, ctx: &Context) -> Option<TabGroup> {
        let pos = ctx.pointer_hover_pos()?;
        let window = ctx.viewport_id();
        if window == egui::ViewportId::ROOT {
            if self.layouts.mixed_dock {
                return self.tab_group_in(&self.views.main, None, pos);
            }
            return self
                .dock_panel_at(pos)
                .and_then(|pane| self.side_tab_group(pane))
                .or_else(|| self.tab_group_in(&self.views.main, None, pos));
        }
        if let Some(floating) = [Panel::Items, Panel::Properties]
            .into_iter()
            .find(|&panel| {
                window == egui::ViewportId::from_hash_of(("operandi-panel-window", panel))
            })
        {
            return self.side_tab_group(floating.pane());
        }
        let floating =
            (self.views.windows.iter()).find(|w| self.dock_window_viewport(w.id) == window)?;
        self.tab_group_in(&floating.tree, Some(floating.id), pos)
    }

    /// The Items or Properties panel's tabs, when it has more than one.
    fn side_tab_group(&self, pane: Pane) -> Option<TabGroup> {
        let panel = match pane {
            Pane::Items => Panel::Items,
            Pane::Properties => Panel::Properties,
            _ => return None,
        };
        (self.sidebar_group(panel).tabs.len() > 1).then_some(TabGroup::Side(panel))
    }

    /// The innermost tab group of `tree` under `pos` with more than one tab.
    fn tab_group_in(&self, tree: &Tree<Pane>, window: Option<u32>, pos: Pos2) -> Option<TabGroup> {
        let path = tiles_at(tree, pos);
        path.iter().rev().find_map(|&id| match tree.tiles.get(id) {
            Some(Tile::Pane(pane)) => self.side_tab_group(*pane),
            _ => (shown_tabs(tree, id).len() > 1).then_some(TabGroup::Tree(window, id)),
        })
    }

    /// Opens another tab of the panel the pointer is over.
    fn step_panel_tab(&mut self, step: Step) {
        let opened = match self.tab_target.take() {
            Some(TabGroup::Side(panel)) => {
                let group = self.sidebar_group_mut(panel);
                let count = group.tabs.len();
                if count > 0 {
                    group.active = step.from(group.active, count);
                }
                count > 0
            }
            Some(TabGroup::Tree(window, id)) => self.step_tree_tab(window, id, step),
            None => false,
        };
        if !opened {
            self.status = "Point at a panel with more than one tab first".into();
        }
    }

    /// The same in a dock tree's tab row; false when it is gone.
    fn step_tree_tab(&mut self, window: Option<u32>, id: TileId, step: Step) -> bool {
        let tree = match window {
            None => &mut self.views.main,
            Some(window) => match self.views.windows.iter_mut().find(|w| w.id == window) {
                Some(window) => &mut window.tree,
                None => return false,
            },
        };
        let shown = shown_tabs(tree, id);
        let Some(Tile::Container(Container::Tabs(tabs))) = tree.tiles.get_mut(id) else {
            return false;
        };
        if shown.is_empty() {
            return false;
        }
        let active = shown.iter().position(|&tab| tabs.is_active(tab));
        tabs.set_active(shown[step.from(active.unwrap_or(0), shown.len())]);
        true
    }
}

/// The four commands (the Input Map's keys run them).
pub(crate) fn register(r: &mut crate::commands::command_handlers::Commands) {
    use crate::commands::command_handlers::on;
    on(r, &["First Panel Tab"], |a, _| {
        a.step_panel_tab(Step::First)
    });
    on(r, &["Last Panel Tab"], |a, _| a.step_panel_tab(Step::Last));
    on(r, &["Next Panel Tab"], |a, _| a.step_panel_tab(Step::Next));
    on(r, &["Previous Panel Tab"], |a, _| {
        a.step_panel_tab(Step::Previous)
    });
}
