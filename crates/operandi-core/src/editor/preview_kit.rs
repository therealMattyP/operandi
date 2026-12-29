//! The live preview of a kit's tool (kit_tools.rs).
//!
//! The kit works out the mesh in its own process, which may take longer
//! than a frame. In the app a preview therefore only takes a result that is
//! there already. For one that isn't, the values change at once, the scene
//! keeps the last result, and `Live::kit_waiting` lists what is missing;
//! `kit_tool_background.rs` gets it and shows it. Apply and Drop, and
//! everything without a window, wait for the kit instead.
use super::*;
use crate::Symmetry;
use crate::kit_tools::{Call, Input, InputOf, KitTool, Made};
use crate::kits::kit_tool_decl::ToolLayer;
use crate::kits::mesh_packet::{Picked, Place};
use glam::DMat4;
use serde_json::{Map, Value, json};
use std::sync::Arc;

impl Editor {
    /// Previews `p`, or changes only the values while the kit still has to
    /// work it out. With `wait` it waits for the kit.
    pub(super) fn preview_kit(&mut self, tool: KitTool, p: Parameters, wait: bool) -> Result<()> {
        if tool.hears_events() {
            return self.preview_event_tool(tool, p);
        }
        tool.binding()?.next_turn();
        let shown = self.scene.clone();
        let live = self.session.live.as_mut().ok_or("No active tool")?;
        live.kit_waiting.clear();
        let mut before = live.clone();
        self.preview_any(p.clone(), wait)?;
        let live = self.session.live.as_mut().ok_or("No active tool")?;
        if !live.kit_waiting.is_empty() {
            before.kit_waiting = std::mem::take(&mut live.kit_waiting);
            before.params = p;
            before.applied = true;
            *live = before;
            self.scene = shown;
        }
        Ok(())
    }

    /// The tool on the active mesh. Without the kit's result the mesh stays
    /// as it is and the call comes back; with it, what the person should
    /// know about it.
    pub(super) fn preview_kit_mesh(
        &self,
        tool: KitTool,
        scene: &mut Scene,
        live: &Live,
        p: &Parameters,
        wait: bool,
    ) -> Result<(Option<Call>, Option<String>)> {
        let binding = tool.binding()?;
        let call = self.kit_call(tool, scene, live, p)?;
        let made = if wait || !binding.in_background {
            binding.evaluate(&call)
        } else {
            match binding.remembered(&call) {
                Some(made) => made,
                None => return Ok((Some(call), None)),
            }
        };
        let label = &tool.info().decl.label;
        let made = made.map_err(|e| format!("{label}: {e}"))?;
        let note = (!made.notes.is_empty()).then(|| made.notes.join("; "));
        put(scene, made);
        Ok((None, note))
    }

    /// What the kit's function gets for the active mesh.
    fn kit_call(&self, tool: KitTool, scene: &Scene, live: &Live, p: &Parameters) -> Result<Call> {
        let decl = &tool.info().decl;
        let (input, world) = self.kit_input(tool, scene)?;
        Ok(Call {
            callback: decl.evaluate.clone(),
            input,
            values: Value::Object(tool.checked(&p.kit)?),
            context: Value::Object(self.kit_context(tool, live, world)),
            time: decl.time.then(|| self.scene.time.current.seconds()),
        })
    }

    /// The active mesh of `scene` for the kit, and its world matrix.
    pub(super) fn kit_input(&self, tool: KitTool, scene: &Scene) -> Result<(Arc<Input>, DMat4)> {
        let decl = &tool.info().decl;
        let item = scene.active().ok_or("Select a mesh")?;
        let world = scene.world_matrix(item.id)?;
        let falloff = decl
            .uses(ToolLayer::Falloff)
            .then(|| self.active_falloff())
            .flatten();
        let of = InputOf {
            stamp: item.mesh.stamp(),
            selection: selection_of(scene),
            falloff,
            symmetry: self.kit_symmetry(tool),
            place: Place {
                item: item.id,
                name: item.name.clone(),
                world,
            },
        };
        let input = tool.binding()?.input(scene, item.mesh.shared(), of);
        Ok((input, world))
    }

    fn kit_symmetry(&self, tool: KitTool) -> Option<Symmetry> {
        Some(self.active_symmetry())
            .filter(|s| s.axis.is_some() && tool.info().decl.uses(ToolLayer::Symmetry))
    }

    /// The action centre and the symmetry plane, in the space of a mesh
    /// that stands at `world`.
    pub(super) fn kit_context(
        &self,
        tool: KitTool,
        live: &Live,
        world: DMat4,
    ) -> Map<String, Value> {
        let mut context = Map::new();
        if let Some(frame) = live.action_frame {
            context.insert("action_center".into(), in_mesh_space(frame, world));
        }
        let symmetry = self.kit_symmetry(tool);
        if let Some((symmetry, normal)) = symmetry.and_then(|s| Some((s, s.normal()?))) {
            context.insert(
                "symmetry".into(),
                json!({ "normal": normal.to_array(), "offset": symmetry.offset }),
            );
        }
        context
    }

    /// Before Apply, Drop or a switch to another tool: waits for the result
    /// a kit's tool still owes, so what is kept is what the values say.
    pub(crate) fn settle_kit_tool(&mut self) -> Result<()> {
        let Some(live) = self.session.live.as_ref() else {
            return Ok(());
        };
        if !live.kit_events.is_empty() {
            return self.settle_kit_events();
        }
        if live.kit_waiting.is_empty() {
            return Ok(());
        }
        let p = live.params.clone();
        let result = self.preview(p, true);
        if let (Err(e), Some(live)) = (&result, self.session.live.as_mut()) {
            live.preview_error = Some(e.clone());
        }
        result
    }
}

/// The components of the current mode that are selected; `None` when none
/// is, which works on the whole mesh.
fn selection_of(scene: &Scene) -> Option<Picked> {
    let selection = &scene.selection;
    let picked = match selection.mode {
        Mode::Vertex => Picked::Points(selection.vertices.to_vec()),
        Mode::Edge => Picked::Edges(selection.edges.to_vec()),
        Mode::Polygon => Picked::Polygons(selection.faces.to_vec()),
        Mode::Item | Mode::Center | Mode::Pivot => return None,
    };
    (!picked.is_empty()).then_some(picked)
}

/// A world frame as the kit gets it: a point and three unit axes in the
/// mesh's own space.
fn in_mesh_space(frame: crate::ActionFrame, world: DMat4) -> Value {
    let inverse = world.inverse();
    let axis = |axis: DVec3| {
        inverse
            .transform_vector3(axis)
            .normalize_or_zero()
            .to_array()
    };
    json!({
        "position": inverse.transform_point3(frame.center).to_array(),
        "axes": [axis(frame.basis.x_axis), axis(frame.basis.y_axis), axis(frame.basis.z_axis)],
    })
}

/// The kit's mesh and selection, on the active item.
pub(super) fn put(scene: &mut Scene, made: Made) {
    if let Some(item) = scene.active_mut() {
        item.mesh = made.mesh.into();
    }
    let selection = &mut scene.selection;
    if !made.same_elements {
        selection.vertices.clear();
        selection.edges.clear();
        selection.faces.clear();
    }
    match made.selected {
        Some(Picked::Points(points)) => selection.vertices = points.into(),
        Some(Picked::Edges(edges)) => selection.edges = edges.into(),
        Some(Picked::Polygons(faces)) => selection.faces = faces.into(),
        None => {}
    }
}
