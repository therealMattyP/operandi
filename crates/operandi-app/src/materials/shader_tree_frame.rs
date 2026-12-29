//! Shift+A (Frame Selection) over the Shader Tree (#1285): find the
//! selected layer in the list. Called from `input_devices/frame_panel.rs`.
use crate::environment_ui::EnvironmentRow;
use crate::materials::shading_panel::{ShaderKey, ShadingPanel};
use crate::*;
use operandi_core::shader_tree::ShaderTree;

impl ShadingPanel {
    /// Opens the section and the closed groups `key`'s row sits in, takes
    /// the Filter off when it hides the row, and scrolls to it.
    fn reveal_row(&mut self, tree: &ShaderTree, key: ShaderKey) {
        match key {
            ShaderKey::Layer(id) => {
                if tree.in_library(id) {
                    self.open_sections.insert("Library");
                } else {
                    self.render_collapsed = false;
                    if tree.get(id).is_some_and(|n| !self.filter.shows(n)) {
                        self.filter = Default::default();
                    }
                }
                self.reveal_layers(tree, &[id]);
            }
            ShaderKey::Graph(_) => {
                self.open_sections.insert("Nodes");
            }
            ShaderKey::Environment(id)
            | ShaderKey::EnvironmentMaterial(id)
            | ShaderKey::EnvironmentLayer(id, _) => self.environments_open(id),
            _ => {}
        }
        self.tree.scroll_to = Some(key);
    }
}

impl Operandi {
    /// The selected Shader Tree layer's row: its folders and groups opened
    /// (as #1230 does for a picked material) and the row scrolled into
    /// view.
    pub(crate) fn show_selection_in_shader_tree(&mut self) {
        let Some(&layer) = self.shading.selected.first() else {
            self.status = "Frame Selection: no Shader Tree layer is selected".into();
            return;
        };
        let tree = &self.editor.scene.shader_tree;
        self.shading.reveal_row(tree, ShaderKey::Layer(layer));
    }

    /// Selects `key`'s row as a plain click on it does, and shows it
    /// (Find).
    pub(crate) fn pick_shader_row(&mut self, key: ShaderKey) {
        match key {
            ShaderKey::Section("Render") => self.select_render_item(),
            ShaderKey::Layer(id) => {
                let s = &mut self.shading;
                s.environment = None;
                s.graph = None;
                s.selected = vec![id];
                s.anchor = Some(id);
            }
            ShaderKey::Graph(id) => self.shading.pick_graph(id),
            ShaderKey::Environment(id) => self.select_environment_row(EnvironmentRow::Item(id)),
            ShaderKey::EnvironmentMaterial(id) => {
                self.select_environment_row(EnvironmentRow::Material(id));
            }
            ShaderKey::EnvironmentLayer(item, layer) => {
                self.select_environment_row(EnvironmentRow::Layer(item, layer));
            }
            _ => return,
        }
        let tree = &self.editor.scene.shader_tree;
        self.shading.reveal_row(tree, key);
    }
}
