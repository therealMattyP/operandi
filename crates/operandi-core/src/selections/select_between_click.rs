//! Shift + right-click on a point, edge or polygon (#2822, SRB-01..06): it
//! joins the selection together with everything between it and the last
//! pick, as one undo step. What lies between is Select Between's answer.
use crate::{Component, Editor, Mode, Result, Scene, SelectionOperation};

/// The mode whose clicks pick `hit`; `None` for a whole item.
fn mode_of(hit: Component) -> Option<Mode> {
    match hit {
        Component::Vertex(_) => Some(Mode::Vertex),
        Component::Edge(..) => Some(Mode::Edge),
        Component::Polygon(_) => Some(Mode::Polygon),
        Component::Item => None,
    }
}

fn sorted((a, b): (u32, u32)) -> (u32, u32) {
    (a.min(b), a.max(b))
}

/// The last pick on mesh `item` in `mode`.
fn last_pick(scene: &Scene, item: u64, mode: Mode) -> Option<Component> {
    let s = &scene.selection;
    match mode {
        Mode::Vertex => s.vertices_of(item).last().map(|&v| Component::Vertex(v)),
        Mode::Edge => (s.edges_of(item).last()).map(|&e| {
            let (a, b) = sorted(e);
            Component::Edge(a, b)
        }),
        Mode::Polygon => s.faces_of(item).last().map(|&f| Component::Polygon(f)),
        Mode::Item | Mode::Center | Mode::Pivot => None,
    }
}

/// Moves an element that is already selected to the end of its mesh's pick
/// order, so it counts as the newest pick.
fn make_newest(scene: &mut Scene, item: u64, hit: Component) {
    fn to_end<T: PartialEq>(list: &mut Vec<T>, value: T) {
        if list.contains(&value) {
            list.retain(|v| v != &value);
            list.push(value);
        }
    }
    let mut c = scene.selection.take_components(item);
    match hit {
        Component::Vertex(v) => to_end(&mut c.vertices, v),
        Component::Edge(a, b) => to_end(&mut c.edges, sorted((a, b))),
        Component::Polygon(f) => to_end(&mut c.faces, f),
        Component::Item => {}
    }
    scene.selection.put_components(item, c);
}

impl Editor {
    /// Adds `hit` on mesh `item` and fills from the last pick to it.
    pub(crate) fn select_between_click(&mut self, item: u64, hit: Component) -> Result<()> {
        self.require_idle()?;
        let mode = self.scene.selection.mode;
        if mode_of(hit) != Some(mode) {
            return Err("Select Between works on points, edges or polygons".into());
        }
        let hit = match hit {
            Component::Edge(a, b) => {
                let (a, b) = sorted((a, b));
                Component::Edge(a, b)
            }
            other => other,
        };
        let mirror = self.mirror_pick(item, hit);
        let last = last_pick(&self.scene, item, mode);
        // The last pick itself: nothing lies between.
        if last.is_some() && (last == Some(hit) || last == mirror) {
            return Ok(());
        }
        // SRB-06: from a pick on another mesh there is nothing to fill.
        // Pick order is kept per mesh, so with picks on several meshes the
        // last one isn't known, and the element is only added
        // (docs/questions/shift-right-click-between.md). A tag mode picks
        // whole regions.
        let fills = last.is_some()
            && self.scene.tag_mode().is_none()
            && !(self.scene.active_meshes().into_iter())
                .any(|m| m != item && last_pick(&self.scene, m, mode).is_some());
        let before = self.scene.clone();
        self.pick_with_mirror(item, hit, false, false)?;
        let mut label = "Selection";
        if fills {
            for newest in [Some(hit), mirror].into_iter().flatten() {
                make_newest(&mut self.scene, item, newest);
            }
            let added = self.scene.selection.component_count();
            let symmetry = self.symmetry_in(item);
            // SRB-05: when nothing joins the two, the element stays added;
            // a failed fill leaves the scene as the pick made it.
            let _ = self.scene.as_sole_mesh(item, |s| {
                s.selection_operation_symmetric(SelectionOperation::Between, symmetry)
            });
            if self.scene.selection.component_count() > added {
                label = SelectionOperation::Between.label();
            }
        }
        if self.scene != before {
            self.record_selection(label.into(), before);
        }
        Ok(())
    }
}
