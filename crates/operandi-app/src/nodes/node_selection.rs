//! The Schematic's selected nodes as JSON, for scripts and kits
//! (`operandi.graph.selection`, commands/window_query.rs).
use super::schematic_instances::Domain;
use super::schematic_path;
use crate::*;
use operandi_core::material_graph;
use serde_json::{Value, json};

impl Operandi {
    /// The selected nodes of the Schematic panel used last, by the keys
    /// `operandi.graph.query` gives them on that level.
    pub(crate) fn node_selection_answer(&self) -> Value {
        let path = self.schematic_path();
        let level = path
            .here()
            .map_or_else(String::new, |c| c.address.to_string());
        let w = &self.graph_window;
        let nodes: Vec<String> = match level.split(':').next().unwrap_or_default() {
            schematic_path::RIG | schematic_path::GROUP => self.rig_nodes_selected(),
            schematic_path::STACK => self.stack_nodes_selected(),
            schematic_path::PRESET => self
                .schematic
                .preset
                .shell
                .selected
                .iter()
                .cloned()
                .collect(),
            schematic_path::MATERIAL => (w.board.selected.iter())
                .map(|name| material_graph::key_of(name))
                .collect(),
            schematic_path::MTLX | schematic_path::MTLXGROUP => {
                (w.level.shell.selected.iter()).cloned().collect()
            }
            _ => vec![],
        };
        json!({"level": level, "nodes": nodes})
    }

    fn rig_nodes_selected(&self) -> Vec<String> {
        let scene = &self.editor.scene;
        let there = |key: &str| match key.split_once(':') {
            Some(("item", id)) => id.parse().is_ok_and(|id| scene.item(id).is_some()),
            Some(("piece", id)) => id
                .parse()
                .is_ok_and(|id| scene.animation.rig.piece(id).is_some()),
            _ => true,
        };
        (self.schematic.selected_nodes.iter())
            .filter(|key| there(key))
            .cloned()
            .collect()
    }

    /// A stack is shown in the panel, or edited in a frame on a rig page.
    fn stack_nodes_selected(&self) -> Vec<String> {
        let s = &self.schematic;
        let panel = self.schematics.get(self.schematics.current());
        let shown = if panel.is_some_and(|p| p.domain == Domain::Stack) {
            &s.stack
        } else {
            &s.frame
        };
        shown.shell.selected.iter().cloned().collect()
    }
}
