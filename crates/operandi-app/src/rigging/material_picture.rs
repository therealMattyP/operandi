//! Picking the picture of an image node on a Node Material's graph (S5,
//! #2728): its `file` field on the node, or Browse… in the side panel, opens
//! the system's file panel. The chosen path is core's ordinary value edit,
//! one undo step; Cancel changes nothing.
use crate::Operandi;
use crate::file_chooser::{Choose, PictureFor, Purpose, split};
use crate::project_files::SOURCE_IMAGES;
use operandi_core::Command;
use operandi_core::nodes::graph_layer_edit::{Gesture, GraphEdit};
use operandi_core::nodes::graph_model::PortRef;
use operandi_core::nodes::mtlx_graph::GraphLevel;
use operandi_core::shader_tree::ShaderTreeEdit;
use std::path::{Path, PathBuf};

impl Operandi {
    /// Asks for the picture of `input`, starting beside the one it has,
    /// else beside the scene's last image.
    pub(super) fn material_browse(&mut self, level: &GraphLevel, input: &PortRef) {
        let Some(graph) = self.graph_window.graph else {
            return;
        };
        let node = match self.material_node_at(&input.node.to_string()) {
            Ok(node) => node,
            Err(why) => return self.refuse(&why),
        };
        let now = level.values.get(input).map_or("", |v| v.text.as_str());
        let beside = |path: &str| Some(split(path).0).filter(|f| f.is_dir());
        let last = || self.editor.scene.images.last();
        let folder: PathBuf = beside(now)
            .or_else(|| beside(&last()?.path))
            .unwrap_or_default();
        let to = PictureFor {
            scene: self.editor.identities.document_token(),
            graph,
            node,
            input: input.port.clone(),
        };
        if !self.choose(Choose::Image { folder }, Purpose::GraphPicture(to)) {
            self.status = "No file panel is available to choose a picture".into();
        }
    }

    /// The panel's answer.
    pub(crate) fn graph_picture_chosen(&mut self, to: &PictureFor, path: &Path) {
        if self.editor.identities.document_token() != to.scene {
            return self.refuse("The active scene changed while choosing a picture");
        }
        // Checked first, so a refused file isn't copied into the project.
        let size = crate::image_decode::reader(path)
            .map_err(|e| e.to_string())
            .and_then(|r| r.into_dimensions().map_err(|e| e.to_string()));
        let (width, height) = match size {
            Ok(size) => size,
            Err(e) => return self.refuse(&format!("Can't read {}: {e}", path.display())),
        };
        let path = self.adopt_file(SOURCE_IMAGES, path);
        let edit = GraphEdit::SetValue {
            node: to.node.clone(),
            input: to.input.clone(),
            value: Some(path.to_string_lossy().into_owned()),
        };
        if self.run_ok(Command::ShaderTree(ShaderTreeEdit::Graph {
            graph: to.graph,
            edit,
            gesture: Gesture::Once,
        })) {
            let name = path.file_name().unwrap_or(path.as_os_str());
            self.status = format!("{} {width} × {height} px", name.to_string_lossy());
        }
    }
}

#[cfg(test)]
#[path = "material_picture_tests.rs"]
mod tests;
