//! OS file drags into the Shader Tree (#1268).
use super::*;
use crate::backdrop_ui::{decode, is_still_image};
use crate::files::project_files::SOURCE_IMAGES;
use std::path::PathBuf;

#[derive(Clone, Copy)]
pub(crate) enum FileDrop {
    Insert(TreeDrop),
    NoInsertion,
}

/// Windows may send no cursor events during an OS file drag. Refresh the
/// insertion cue as the system pointer moves, up to one frame at 60 Hz.
const FILE_DRAG_REPAINT: std::time::Duration = std::time::Duration::from_millis(16);

impl Operandi {
    /// Resolve native file drops after layout, so the Shader Tree uses
    /// the same insertion point for the preview and the completed drop.
    pub(crate) fn route_os_file_drop(&mut self, ctx: &Context, target: Option<FileDrop>) {
        let paths: Vec<_> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if paths.is_empty() {
            return;
        }
        if let Some(target) = target {
            self.shader_files_dropped(target, &paths);
        } else {
            self.files_dropped(paths, self.os_file_pointer(ctx));
        }
        ctx.request_repaint();
    }

    pub(super) fn shader_file_drag_pointer(&self, ui: &Ui, area: Rect) -> Option<Pos2> {
        if self.has_modal() {
            return None;
        }
        let (hovering, dropped) = ui.input(|i| {
            (
                !i.raw.hovered_files.is_empty(),
                !i.raw.dropped_files.is_empty(),
            )
        });
        if hovering {
            ui.ctx().request_repaint_after(FILE_DRAG_REPAINT);
        }
        (hovering || dropped)
            .then(|| self.os_file_pointer(ui.ctx()))
            .flatten()
            .filter(|&p| area.intersect(ui.clip_rect()).contains(p))
    }

    pub(super) fn shader_file_drop_target(
        &self,
        at: DropAt<ShaderKey>,
        center: Option<ShaderKey>,
    ) -> Option<(DropAt<ShaderKey>, TreeDrop)> {
        let tree = &self.editor.scene.shader_tree;
        // A plain Material is a leaf (§5.4). Put its texture just above
        // it, inside the same Material Group if there is one.
        let at = if let Some(ShaderKey::Layer(id)) = center
            && tree
                .get(id)
                .is_some_and(|node| matches!(node.kind, NodeKind::Material(_)))
        {
            DropAt::Before(ShaderKey::Layer(id))
        } else {
            at
        };
        match at {
            DropAt::On(ShaderKey::Layer(id))
            | DropAt::Before(ShaderKey::Layer(id))
            | DropAt::After(ShaderKey::Layer(id))
                if tree.in_library(id) =>
            {
                None
            }
            DropAt::Before(ShaderKey::Section("Library")) => None,
            _ => self.shading_drop(at).map(|target| (at, target)),
        }
    }

    /// Handle the panel's drop through the window's OS file-drop router.
    fn shader_files_dropped(&mut self, target: FileDrop, paths: &[PathBuf]) {
        let FileDrop::Insert(drop) = target else {
            self.status = "Drop images on a layer or between layers in the Shader Tree".into();
            return;
        };
        let mut skipped = Vec::new();
        let mut images = Vec::new();
        for path in paths {
            let name = path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy();
            if !is_still_image(path) || path.is_dir() {
                skipped.push(format!("{name} (unsupported file type)"));
                continue;
            }
            match decode(path) {
                Ok((_, (width, height))) => {
                    let path = self.adopt_file(SOURCE_IMAGES, path);
                    images.push((path.to_string_lossy().into_owned(), width, height));
                }
                Err(error) => skipped.push(format!("{name} ({error})")),
            }
        }
        let count = images.len();
        if count == 0 {
            self.status.clear();
        } else if self.run_ok(Command::ShaderTree(ShaderTreeEdit::AddImages {
            drop,
            images,
        })) {
            if let Some(parent) = drop.parent {
                self.shading.collapsed.remove(&parent);
                self.shading
                    .reveal_layers(&self.editor.scene.shader_tree, &[parent]);
            }
            self.shading.render_collapsed = false;
            self.status = if count == 1 {
                "Added Image Map".into()
            } else {
                format!("Added {count} Image Maps")
            };
        }
        if !skipped.is_empty() {
            if !self.status.is_empty() {
                self.status.push_str(" · ");
            }
            self.status
                .push_str(&format!("Skipped {}", skipped.join(", ")));
        }
    }
}
