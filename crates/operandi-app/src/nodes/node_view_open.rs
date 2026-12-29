//! Window ▸ Node View and its key (Cmd+Shift+N): opens the node view of
//! the Material Group the Shader Tree selection is in, without going
//! through the layer's right-click Show as Nodes.
//!
//! Which group (provisional, no spec yet):
//! - the selected layer itself when it is a Material Group;
//! - otherwise the nearest Material Group it sits in (a layer, or a
//!   Folder, inside a group);
//! - with nothing suitable selected, the group the node view shows now,
//!   else the first Material Group in the Shader Tree;
//! - with no Material Group at all, the Node View still opens, empty ("Select
//!   a material in the Shader Tree to see its nodes"), and the status line
//!   says what to add (#1190: it used to open nothing, which looked broken).
//!
//! Only `open_group_nodes` is called, so this works the same whether the
//! node view is a floating window or a docked panel.
//!
//! It opens the docked Schematic panel at the material level (One
//! Schematic step 6, #1953: the Node View tab of its own is gone).
//!
//! The command toggles (UIC-205's "opened and closed by the same toggle";
//! Jason, 2026-11-21: the node view had no way to close): with the docked
//! Schematic showing a material and in front it closes (panel_close.rs);
//! maximised, the first press puts its group back and the next closes it.
//! Open behind another tab, it comes to the front. Window ▸ Panels ▸ Node
//! View is ticked while the docked Schematic shows a material; Layout ▸
//! Windows/Palettes ▸ Node View while the Schematic panel is open.
//!
//! Departs from UIC-184 (a key opens a panel as a popover, the Window
//! menu as a floating window): the node view has no popover form, so the
//! key and the menu open the same node view.
use crate::Operandi;
use operandi_core::shader_tree::{NodeId, NodeKind, ShaderTree};

/// The status line when there's no group to show.
pub(crate) const NOTHING_TO_SHOW: &str =
    "Node View: the scene has no Material Group; add one in the Shader Tree";

/// The Material Group `layer` is, or the nearest one it sits in.
pub(crate) fn enclosing_group(tree: &ShaderTree, layer: NodeId) -> Option<NodeId> {
    let mut at = tree.get(layer);
    while let Some(node) = at {
        if matches!(node.kind, NodeKind::Group(_)) {
            return Some(node.id);
        }
        at = node.parent.and_then(|p| tree.get(p));
    }
    None
}

impl Operandi {
    /// The group Window > Node View would show now (`group_to_show`), for
    /// callers outside this area (the viewport zones, window_pie.rs).
    pub(crate) fn node_view_group(&self) -> Option<NodeId> {
        group_to_show(self)
    }

    /// Window ▸ Node View / its key: close the Node View when it is open
    /// and in front, else open it (see the module notes).
    pub(crate) fn toggle_node_view(&mut self) {
        use crate::panel_registry::PanelKind;
        // One Schematic 5A: the panel it opens may be a Schematic already
        // at a material level; only the docked panel closes by the key.
        self.schematic_route_material();
        let docked = self.schematic_panel_at_material();
        // A Show as Nodes this frame is opening it, not closing it.
        if self.graph_window.reveal
            || !docked
            || !self.registry_panel_in_front(PanelKind::Schematic)
        {
            // Closed (or hidden) with a material still kept and the
            // selection where it was: back as it was left, same material,
            // pan and zoom.
            let w = &self.graph_window;
            if (w.group.is_some() || w.graph.is_some())
                && self.shading.selected.last().copied() == w.followed
            {
                self.graph_window.reveal = true;
                return;
            }
            self.open_node_view();
            return;
        }
        if let Some(pane) = self.registry_dock_pane(PanelKind::Schematic)
            && self.panel_maximized == Some(pane)
        {
            self.toggle_panel_maximized(pane);
            return;
        }
        self.request_close_panel(PanelKind::Schematic);
    }

    /// Window ▸ Node View / its key: the node view of the selection's
    /// Material Group, else the one shown or the first, else a status
    /// message.
    pub(crate) fn open_node_view(&mut self) {
        match group_to_show(self) {
            Some(g) => self.open_group_nodes(g),
            None => {
                // An empty Node View, so the menu item and key always do
                // something visible (#1190).
                self.graph_window.reveal = true;
                self.status = NOTHING_TO_SHOW.into();
            }
        }
    }
}

/// The Material Group Window ▸ Node View shows (see the module notes).
pub(crate) fn group_to_show(a: &Operandi) -> Option<NodeId> {
    let tree = &a.editor.scene.shader_tree;
    a.shading
        .selected
        .last()
        .and_then(|&l| enclosing_group(tree, l))
        .or_else(|| {
            a.graph_window
                .group
                .filter(|&g| enclosing_group(tree, g) == Some(g))
        })
        .or_else(|| {
            tree.nodes
                .iter()
                .find(|n| matches!(n.kind, NodeKind::Group(_)))
                .map(|n| n.id)
        })
}
