//! Shift+A (Frame Selection) over the Shader Tree (#1285): find the
//! selected layer in the list. Called from `input_devices/frame_panel.rs`.
use crate::materials::shading_panel::ShaderKey;
use crate::*;

impl Operandi {
    /// The selected Shader Tree layer's row: its folders and groups opened
    /// (as #1230 does for a picked material) and the row scrolled into
    /// view.
    pub(crate) fn show_selection_in_shader_tree(&mut self) {
        let Some(&layer) = self.shading.selected.first() else {
            self.status = "Frame Selection: no Shader Tree layer is selected".into();
            return;
        };
        self.shading
            .reveal_layers(&self.editor.scene.shader_tree, &[layer]);
        self.shading.tree.scroll_to = Some(ShaderKey::Layer(layer));
    }
}
