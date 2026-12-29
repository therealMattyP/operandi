//! When a view shows edge weights (`edge_weights_shown`), and Edge Weight's
//! labels.
//!
//! Edge Weight's Show Weight (SW-10, shift-w-edge-weights 2026-12-22):
//! while the tool is live with Show Weight on, each weighted target edge
//! shows its weight as text near its middle ("58.5 %"). The targets are the
//! tool's edges on each active mesh, or every edge when none are listed
//! (SW-04); only edges that carry a weight get a label. Vertices mode shows
//! none (VW-03).
use super::*;

/// How far the label sits from the edge's middle, in screen points, so it
/// doesn't cover the edge itself.
const LABEL_OFFSET: Vec2 = vec2(4., -4.);

/// The weight `w` (1.0 = 100 %) as the label shows it: one decimal, no
/// trailing ".0".
pub(crate) fn weight_text(w: f64) -> String {
    let percent = (w * 1000.).round() / 10.;
    if percent.fract() == 0. {
        format!("{percent:.0} %")
    } else {
        format!("{percent:.1} %")
    }
}

/// The weighted edges of `mesh` among `targets` (every edge when
/// `targets` is empty), with their weights.
pub(crate) fn weighted_targets(
    mesh: &operandi_core::Mesh,
    targets: &[(u32, u32)],
) -> Vec<((u32, u32), f64)> {
    let wanted: std::collections::BTreeSet<(u32, u32)> =
        targets.iter().map(|&(a, b)| (a.min(b), a.max(b))).collect();
    mesh.attributes
        .creases
        .iter()
        .filter(|c| wanted.is_empty() || wanted.contains(&(c.a, c.b)))
        .map(|c| ((c.a, c.b), c.weight))
        .collect()
}

/// Whether a view draws its weighted edges in the Edge Weight colour
/// (EW-08): its Show Edge Weights is on, or the Edge Weight tool is live, so
/// weights can always be seen while they change (Jason, 2026-12-22).
pub(crate) fn edge_weights_shown(editor: &Editor, display: &view_display::ViewDisplay) -> bool {
    display.settings.drawing.edge_weights
        || editor
            .session
            .live
            .as_ref()
            .is_some_and(|live| live.tool == Tool::EdgeCrease)
}

impl Operandi {
    /// The labels, when Edge Weight is live with Show Weight on.
    pub(super) fn draw_edge_weight_labels(&self, painter: &Painter, r: Rect) {
        let Some(live) = self.editor.session.live.as_ref() else {
            return;
        };
        if live.tool != Tool::EdgeCrease || !live.params.edge_weight_show {
            return;
        }
        let scene = &self.editor.scene;
        let selection = &live.base.selection;
        // VW-03: Vertices mode weights points, which have no readout.
        // On a weight map (WX-90) the edges aren't what is weighted.
        if selection.mode == operandi_core::Mode::Vertex || self.editor.weight_tool_map().is_some()
        {
            return;
        }
        for id in scene.active_meshes() {
            let targets: Vec<(u32, u32)> = if selection.item == Some(id) {
                selection.edges.to_vec()
            } else if let Some(c) = selection.others.get(&id) {
                c.edges.to_vec()
            } else {
                continue;
            };
            let (Some(item), Ok(world)) = (scene.item(id), scene.world_matrix(id)) else {
                continue;
            };
            let mesh = &item.mesh;
            for ((a, b), w) in weighted_targets(mesh, &targets) {
                let (Some(pa), Some(pb)) =
                    (mesh.vertices.get(a as usize), mesh.vertices.get(b as usize))
                else {
                    continue;
                };
                let middle = world.transform_point3((*pa + *pb) * 0.5);
                let Some((at, _)) = self.camera.project(middle, r) else {
                    continue;
                };
                if !r.contains(at) {
                    continue;
                }
                painter.text(
                    at + LABEL_OFFSET,
                    Align2::LEFT_BOTTOM,
                    weight_text(w),
                    FontId::proportional(11.),
                    palette::edge_weight(),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_read_as_percent() {
        assert_eq!(weight_text(0.585), "58.5 %");
        assert_eq!(weight_text(2.5), "250 %");
        assert_eq!(weight_text(-1.5), "-150 %");
    }

    #[test]
    fn only_weighted_targets_get_labels() {
        let cube = operandi_core::Mesh::box_mesh(glam::DVec3::ZERO, glam::DVec3::ONE, 1).unwrap();
        let edges = cube.edges();
        let weighted = operandi_core::edge_crease_geometry(&cube, &edges[..2], 0.4, false).unwrap();
        // Every edge is a target: only the two weighted ones show.
        assert_eq!(weighted_targets(&weighted, &[]).len(), 2);
        // One target: just that one.
        assert_eq!(
            weighted_targets(&weighted, &edges[..1]),
            vec![(edges[0], 0.4)]
        );
        // A target with no weight shows nothing.
        assert!(weighted_targets(&weighted, &edges[3..4]).is_empty());
    }
}
