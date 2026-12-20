//! Switching the Schematic's flow turns every page's layout once (NG-44,
//! Sylvain 2026-12-17): each node and nodegraph port box swaps its x and
//! y, so what read left to right reads top to bottom and back. Positions
//! stay stored as drawn, so Arrange, groups, pins and the minimap need no
//! conversion. Turning twice gives the layout back.

use super::schematic_select::folded;
use super::schematic_ui::place_arg;
use operandi_core::scene::Scene;

/// The lines that turn every page of `scene`, as one undo step.
pub(super) fn turn_lines(scene: &Scene) -> Vec<String> {
    let rig = &scene.animation.rig;
    let mut lines = Vec::new();
    for w in &rig.workspaces {
        // Keep each node's moved-by-hand mark as it was (SC-60).
        for by_hand in [true, false] {
            let turned: Vec<(String, [f32; 2])> = w
                .nodes
                .iter()
                .filter(|n| n.pinned == by_hand)
                .map(|n| (n.key.clone(), [n.y, n.x]))
                .collect();
            if !turned.is_empty() {
                let place = place_arg(turned.iter().map(|(k, p)| (k, p)));
                lines.push(format!(
                    "operandi.rig.schematicPlace workspace:{} place:{place} pinned:{by_hand}",
                    w.id
                ));
            }
        }
        // Wire elbows too (NG-135c).
        for e in &w.elbows {
            let turned: Vec<[f32; 2]> = e.points.iter().map(|p| [p[1], p[0]]).collect();
            lines.push(super::schematic_elbows_ui::elbows_line(
                w.id, &e.wire, &turned,
            ));
        }
        // Notes turn with the nodes (NG-135b).
        for n in &w.notes {
            lines.push(format!(
                "operandi.graph.noteSet note:{} at:{}/{}",
                n.id,
                n.y.round(),
                n.x.round()
            ));
        }
    }
    for p in &rig.graph_ports {
        for (n, i) in p.instances.iter().enumerate() {
            lines.push(format!(
                "operandi.graph.ngPortMove port:{} instance:{n} at:{}/{}",
                p.id,
                i.y.round(),
                i.x.round()
            ));
        }
    }
    folded("Turn Schematic Layout", lines)
}
