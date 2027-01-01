//! The routes a command takes before the tool sessions see it, in the
//! order `dispatch_after_mesh_stack` asks them. Were the first part of that
//! function (split-the-giants, 2026-12-01).
use super::falloff_commands::is_falloff_edit;
use super::*;

impl Editor {
    /// The Deformers tab's commands (`meshops::add_deformer`); `None` when
    /// `cmd` isn't one.
    fn route_deformer(&mut self, cmd: &Command) -> Option<Result<()>> {
        Some(match cmd {
            Command::AddDeformer(deformer) => self.add_tab_deformer(*deformer),
            Command::AddLattice(setup) => self.add_lattice(*setup),
            Command::AddSplineNodes(setup) => self.add_spline_nodes(*setup, false),
            Command::AddBezierNodes(setup) => self.add_spline_nodes(*setup, true),
            Command::SetNodeTangent { item, outgoing, to } => {
                self.set_node_tangent(*item, *outgoing, *to)
            }
            Command::AddCurveConstraint(curve) => self.add_curve_constraint(*curve),
            Command::AddMeshWrap(cage) => self.add_mesh_wrap(*cage),
            _ => return None,
        })
    }

    /// Edits that run the same whatever tool is open: their own preflight
    /// refuses a Pen draft, a live stage or a session instead of confirming,
    /// dropping or consuming it, so they come before every other route.
    ///
    /// `Ok(None)`: the command was handled here. `Ok(Some(cmd))`: it wasn't;
    /// the next route gets it.
    pub(super) fn route_direct_edits(&mut self, cmd: Command) -> Result<Option<Command>> {
        if let Command::CenterSelection(axes) = cmd {
            return self.center_selection(axes).map(|()| None);
        }
        let cmd = match self.route_transform_edits(cmd)? {
            Some(cmd) => cmd,
            None => return Ok(None),
        };
        if let Command::MatchWorkplane(edit) = cmd {
            return self.match_workplane(edit).map(|()| None);
        }
        if let Command::ApplyChannelPreset(preset) = cmd {
            return self.apply_channel_preset(preset).map(|()| None);
        }
        if let Command::VertexCommand(command) = cmd {
            return self.vertex_command(command).map(|()| None);
        }
        if let Command::NewVertex(world) = cmd {
            return self.new_vertex(world).map(|()| None);
        }
        if let Command::WeldVertices { sources, target } = &cmd {
            return self.weld_vertices(sources.clone(), *target).map(|()| None);
        }
        if let Command::WeldDrag { source, drop } = cmd {
            return self.weld_drag(source, drop).map(|()| None);
        }
        if let Command::SculptStroke(edit) = cmd {
            return self.sculpt_stroke(*edit).map(|()| None);
        }
        if let Command::WeightStroke(edit) = cmd {
            return self.weight_stroke(*edit).map(|()| None);
        }
        if let Command::NewWeightMap { name, value } = cmd {
            return self.new_weight_map(name, value).map(|()| None);
        }
        if let Command::CreateTangentBasis { uvs } = &cmd {
            return self.create_tangent_basis(uvs).map(|()| None);
        }
        let cmd = match self.route_morph_commands(cmd)? {
            Some(cmd) => cmd,
            None => return Ok(None),
        };
        let cmd = match self.route_weight_map_edit(cmd)? {
            Some(cmd) => cmd,
            None => return Ok(None),
        };
        let cmd = match self.route_color_commands(cmd)? {
            Some(cmd) => cmd,
            None => return Ok(None),
        };
        if let Command::SelectWeightMap(name) = cmd {
            return self.select_weight_map(name).map(|()| None);
        }
        if let Command::SyncVertexOrder {
            source_item,
            source_faces,
        } = cmd
        {
            return self
                .sync_vertex_order(source_item, source_faces)
                .map(|()| None);
        }
        if let Command::AddEdgeLoop { a, b, t } = cmd {
            return self.add_edge_loop_whole_ring(a, b, t).map(|()| None);
        }
        if let Command::SetPosition(assignment) = &cmd {
            return self.set_position(assignment.clone()).map(|()| None);
        }
        // Idle-only like Set Position: its preflight refuses live state.
        if let Command::AbsoluteScale(scale) = &cmd {
            return self.absolute_scale(*scale).map(|()| None);
        }
        // SO-C03: idle-only like Set Position; its preflight refuses a Pen
        // draft, live stage or session instead of confirming or consuming it.
        if let Command::ScaleOffsetPolygon(distance) = &cmd {
            return self.scale_offset_polygon(*distance).map(|()| None);
        }
        if let Command::ScaleOffsetDetach(distance) = &cmd {
            return self.scale_offset_detach(*distance).map(|()| None);
        }
        // MAT-001: like Set Position, Set Material is an idle-only modal edit.
        // Route it before Pen, I2 and session dispatch so its own preflight
        // refuses a Pen draft, live stage or Reduction/Bridge session atomically
        // instead of confirming, dropping or consuming that unrelated state.
        if let Command::SetMaterial(assignment) = &cmd {
            return self.set_material(assignment.clone()).map(|()| None);
        }
        if let Command::RenameMaterial { old, new } = &cmd {
            return self.rename_material(old, new).map(|()| None);
        }
        if let Command::RenameTool(edit) = &cmd {
            return self.rename_tool(edit).map(|()| None);
        }
        if let Command::CommandRegion(edit) = &cmd {
            return self.edit_command_regions(edit).map(|()| None);
        }
        if let Some(done) = self.route_deformer(&cmd) {
            return done.map(|()| None);
        }
        if let Command::ShaderTree(edit) = &cmd {
            return self.edit_shader_tree(edit.clone()).map(|()| None);
        }
        if let Command::Paint(edit) = &cmd {
            return self.edit_paint(edit.clone()).map(|()| None);
        }
        if let Command::ApplyEnvironmentPreset { preset, mode, name } = &cmd {
            return self
                .apply_environment_preset((**preset).clone(), *mode, name)
                .map(|_| ())
                .map(|()| None);
        }
        if let Command::LoadPreset { preset, group } = &cmd {
            return self.load_preset((**preset).clone(), *group).map(|()| None);
        }
        if let Command::ImportScene { scene } = &cmd {
            return self.import_scene((**scene).clone()).map(|()| None);
        }
        if let Command::InsertMaterialPreset { preset, beside } = &cmd {
            return self
                .insert_material_preset((**preset).clone(), *beside)
                .map(|()| None);
        }
        if let Command::SetEnvironmentImage {
            path,
            width,
            height,
            item,
        } = &cmd
        {
            return self
                .set_environment_image(path, *width, *height, *item)
                .map(|()| None);
        }
        if let Command::ApplyMaterialPreset {
            preset,
            item,
            faces,
        } = &cmd
        {
            return self
                .apply_material_preset((**preset).clone(), *item, faces)
                .map(|()| None);
        }
        Ok(Some(cmd))
    }

    /// Reset, Freeze, Zero and the other edits of an item's transform rows.
    /// Returns as `route_direct_edits` does.
    fn route_transform_edits(&mut self, cmd: Command) -> Result<Option<Command>> {
        match cmd {
            Command::ResetTransform { items, part } => self.reset_transform(items, part)?,
            Command::FreezeTransform { items, part } => self.freeze_transform(items, part)?,
            Command::ZeroTransform { items, part } => self.zero_transform(items, part)?,
            Command::TransformStackEdit { item, edit } => self.edit_transform_stack(item, edit)?,
            other => return Ok(Some(other)),
        }
        Ok(None)
    }

    /// `Command::SelectWeightMap` (VM-02): tool context; a live tool under a
    /// Vertex Map falloff re-applies with the new map.
    fn select_weight_map(&mut self, name: Option<String>) -> Result<()> {
        if name.as_ref().is_some_and(|n| n.trim().is_empty()) {
            return Err("A weight map needs a name".into());
        }
        let reweight = name != self.selected_weight_map
            && self.session.last_transform_step.is_some()
            && self.active_falloff().is_some_and(|f| f.reads_map());
        let mut next = self.clone();
        // WX-90: what Edge Weight has done so far stays with the map (or
        // the edges) it was done to; the next drag goes to the new pick.
        if name != self.selected_weight_map
            && next
                .session
                .live
                .as_ref()
                .is_some_and(|l| l.tool == Tool::EdgeCrease && l.applied)
        {
            next.settle_kit_falloff()?;
            next.keep_live_stage();
        }
        next.color_map_shown = name.is_none() && !next.picked_color_maps.is_empty();
        next.selected_weight_map = name;
        if next.spatial_falloff.is_some()
            && let Some(l) = next.session.live.as_ref().filter(|l| l.applied)
        {
            next.dispatch(Command::Preview(l.params.clone()))?;
        } else if reweight {
            next.reapply_transform_falloff()?;
        }
        *self = next;
        Ok(())
    }

    /// Picking a tool, inserting a unit or changing the item selection
    /// while a tool is open: the open tool is dropped first, on a staged
    /// copy, so a failure leaves everything as it was.
    /// Returns as `route_direct_edits` does.
    pub(super) fn route_tool_switches(&mut self, cmd: Command) -> Result<Option<Command>> {
        // One rule for picking a tool while another is open (Jason,
        // 2026-11-05): the same tool's button drops it; another tool drops
        // the open one first, keeping its geometry, then starts. Both run on
        // a staged copy, so a Drop that fails (a field error) or a start that
        // fails leaves the open tool, scene and history as they were.
        // Unit insertion while a tool is open drops it first, the same way:
        // its work is one step and the unit another, or nothing changes.
        if matches!(
            &cmd,
            Command::InsertUnit { .. }
                | Command::InsertEllipsoidUnit(_)
                | Command::InsertShapeUnit(..)
        ) && (self.session.has_active_task() || self.i2_active())
        {
            if self.selection_start.is_some() {
                return Err("Finish the selection gesture before unit insertion".into());
            }
            let mut staged = self.clone();
            staged.dispatch(Command::Drop)?;
            if staged.session.has_active_task() || staged.i2_active() {
                return Err("Finish the current tool before unit insertion".into());
            }
            staged.dispatch(cmd)?;
            *self = staged;
            return Ok(None);
        }
        if let Some(switch) = self.tool_switch(&cmd) {
            return match switch {
                crate::active_task::ToolSwitch::Toggle => self.dispatch(Command::Drop),
                crate::active_task::ToolSwitch::Replace => {
                    let mut staged = self.clone();
                    staged.dispatch(Command::Drop)?;
                    if staged.session.has_active_task() || staged.i2_active() {
                        return Err("Finish the current tool before starting another".into());
                    }
                    staged.dispatch(cmd)?;
                    *self = staged;
                    Ok(())
                }
            }
            .map(|()| None);
        }
        // Clicking another item in the Items tree while Move, Rotate, Scale
        // or Transform is live keeps the tool and re-targets it (Jason,
        // 2026-11-08): the open tool's work is dropped as its own step, the
        // selection changes, and the same tool starts again on the new
        // selection with a fresh zero offset and its handle there. If the
        // tool can't start there (nothing selected, an empty mesh), the
        // selection still stands and the tool stays dropped, as after Undo
        // past a transform's activation. Runs on a staged copy so a Drop or
        // selection error leaves tool, scene and history as they were.
        // Activation may switch a camera/light/backdrop to Item mode, as
        // activating the tool by hand does. A drag in the Items list
        // (`MoveItems`: reorder, parent, unparent) does the same (#979), so
        // rows can be sorted without putting the tool down first.
        if (cmd.selects_items() || matches!(&cmd, Command::MoveItems { .. }))
            && self.selection_keeps_tool()
            && let Some(live) = self.session.live.as_ref()
        {
            let tool = live.tool;
            return self.retarget_transform(tool, cmd).map(|()| None);
        }
        // UIC-307: Setup edits settle a live drag and restart the same
        // transform with its handle on the edited frame.
        let edits_frame = matches!(&cmd, Command::EditCenterPivot(_))
            || self.scene.selection.mode.edits_item_frame()
                && matches!(
                    &cmd,
                    Command::DropAction {
                        action: crate::DropAction::MatchPosition | crate::DropAction::MatchRotation,
                        ..
                    }
                );
        if edits_frame
            && self.selection_keeps_tool()
            && let Some(live) = self.session.live.as_ref()
        {
            return self.retarget_transform(live.tool, cmd).map(|()| None);
        }
        if self.convert_drops_tool(&cmd) {
            return self.drop_tool_then(cmd).map(|()| None);
        }
        // Grow and Shrink (Shift+Up/Down) re-target a live transform tool
        // the same way in component modes (UIC-306, Jason 2026-11-27), and
        // so do the other selection operations (More, Less, Loop, Ring,
        // Select All, Invert, Convert ...; UIC-307, Jason 2026-11-21): the handle
        // follows the new selection.
        if matches!(&cmd, Command::Selection(_))
            && self.scene.selection.mode != Mode::Item
            && self.selection_keeps_tool()
            && let Some(live) = self.session.live.as_ref()
        {
            let tool = live.tool;
            return self.retarget_transform(tool, cmd).map(|()| None);
        }
        Ok(Some(cmd))
    }

    /// Mode changes, then the Solid Sketch and Pen drafts, which own every
    /// command while they are open.
    /// Returns as `route_direct_edits` does.
    pub(super) fn route_modes_and_drafts(
        &mut self,
        cmd: Command,
        report: &mut Option<crate::history_completion::HistoryReport>,
    ) -> Result<Option<Command>> {
        // Mode has one shared, ordered structural resolver. It runs before
        // the Pen and session routes so an open tool (a Pen draft too) is
        // dropped first instead of refusing the mode change.
        if let Command::Mode(mode) = &cmd {
            return self.dispatch_mode(*mode).map(|()| None);
        }
        if let Command::SetPolygonTagKind(kind) = cmd {
            self.polygon_tag_kind = kind;
            self.scene.set_tag_kind(kind);
            self.revision = self.revision.wrapping_add(1);
            return Ok(None);
        }
        if let Command::EnterTagMode { convert } = cmd {
            return self.dispatch_tag_mode(convert).map(|()| None);
        }
        if let Command::SolidSketchStrip = &cmd {
            return self.strip_solid_sketch().map(|()| None);
        }
        if self.session.solid_sketch.is_some()
            || matches!(
                &cmd,
                Command::SolidSketchStart { .. } | Command::SolidSketch { .. }
            )
        {
            return self.solid_sketch_command(cmd, report).map(|()| None);
        }
        if self.session.pen_draft.is_some()
            || matches!(
                &cmd,
                Command::PenStart
                    | Command::PenCapture(_)
                    | Command::PenCaptureEnd(_)
                    | Command::PenSelect(_)
                    | Command::PenRefine(_)
            )
        {
            let point_undo = self.session.pen_draft.is_some() && matches!(&cmd, Command::Undo);
            let cancel = self.session.pen_draft.is_some() && matches!(&cmd, Command::Cancel);
            let result = self.interactive_pen_command(cmd);
            if result.is_ok()
                && let Some(report) = report
            {
                if point_undo {
                    report.effect = crate::HistoryEffect::PenPointUndo;
                }
                if cancel {
                    report.effect = crate::HistoryEffect::Cancel;
                }
            }
            return result.map(|()| None);
        }
        Ok(Some(cmd))
    }

    /// Flip, the UV commands, subdivision and scene settings, Reset Tool
    /// Attributes and the Pen: handled before the tool sessions' input
    /// guards.
    /// Returns as `route_direct_edits` does.
    pub(super) fn route_uv_and_scene_settings(&mut self, cmd: Command) -> Result<Option<Command>> {
        if matches!(&cmd, Command::FlipPolygons) {
            return self.flip_selected_polygons().map(|()| None);
        }
        if let Command::FlipIt { preset, axis } = &cmd {
            return self.flip_it(preset, *axis).map(|()| None);
        }
        if let Command::UvToolSpace(space) = &cmd {
            return self.uv_tool_space(space.clone()).map(|()| None);
        }
        if let Command::UvMap(edit) = &cmd {
            return self.uv_map_edit(edit.clone()).map(|()| None);
        }
        if let Command::UvIsland(op) = &cmd {
            return self.uv_island(*op).map(|()| None);
        }
        if let Command::UvOp(op) = &cmd {
            return self.uv_op(op.clone()).map(|()| None);
        }
        if let Command::UvTexel(o) = &cmd {
            self.uv_texel = *o;
            return Ok(None);
        }
        if let Command::UvSeam(edit) = &cmd {
            return self.uv_seam(edit.clone()).map(|()| None);
        }
        if let Command::UvTearOff(on) = &cmd {
            return self.set_uv_tear_off(*on).map(|()| None);
        }
        if let Command::UvSymmetry(s) = &cmd {
            s.validate()?;
            if let Some(live) = self
                .session
                .live
                .as_ref()
                .filter(|l| l.tool == Tool::UvRelax)
            {
                let mut params = live.params.clone();
                params.relax_session.symmetry = *s;
                self.dispatch(Command::Preview(params))?;
                return Ok(None);
            }
            self.uv_symmetry = *s;
            // A live UV tool redoes its result with the new layer.
            if let Some(l) = self
                .session
                .live
                .as_ref()
                .filter(|l| l.applied && l.params.uv.is_some())
            {
                let p = l.params.clone();
                return self.dispatch(Command::Preview(p)).map(|()| None);
            }
            return Ok(None);
        }
        if matches!(cmd, Command::UvSymmetryCenter) {
            return self.uv_symmetry_center().map(|()| None);
        }
        if let Command::UvSymmetrize(o) = &cmd {
            return self.uv_symmetrize(*o).map(|()| None);
        }
        if matches!(cmd, Command::UvToMesh) {
            return self.uv_to_mesh().map(|()| None);
        }
        if matches!(cmd, Command::UvTransfer) {
            return self.uv_transfer().map(|()| None);
        }
        if let Command::UvIslandPreset { preset, click } = &cmd {
            return self.uv_island_preset(preset, *click).map(|()| None);
        }
        match &cmd {
            Command::ToggleSubdivision(toggle) => {
                return self.toggle_subdivision(*toggle).map(|()| None);
            }
            Command::SetSubdivision(settings) => {
                return self.set_subdivision(settings.clone()).map(|()| None);
            }
            Command::StepSubdivisionLevel(which, up) => {
                return self.step_subdivision_level(*which, *up).map(|()| None);
            }
            Command::Freeze(options) => return self.freeze_mesh(options).map(|()| None),
            Command::SetSmoothing {
                settings,
                continuing,
            } => {
                return self
                    .set_smoothing(settings.clone(), *continuing)
                    .map(|()| None);
            }
            Command::SetRenderSettings(settings) => {
                return self.set_render_settings(settings.clone()).map(|()| None);
            }
            Command::SetSceneTime(time) => return self.set_scene_time(*time).map(|()| None),
            _ => {}
        }
        // MN-05: every tool session takes Reset Tool Attributes, so it runs
        // before the sessions' own input guards.
        if matches!(cmd, Command::ResetToolAttributes) {
            return self.reset_tool_attributes().map(|()| None);
        }
        if self.session.bridge.is_some() && matches!(&cmd, Command::Pen(_)) {
            return Err("Drop or Cancel Bridge before Pen".into());
        }
        if let Command::Pen(input) = &cmd {
            return self.create_pen(input).map(|()| None);
        }
        Ok(Some(cmd))
    }

    /// A numeric tool session (Reduction, Bridge, Spike, Ellipsoid, the
    /// Shapes) owns input until Drop or Cancel: anything but its own
    /// commands is refused.
    pub(super) fn refuse_while_a_session_owns_input(&self, cmd: &Command) -> Result<()> {
        // RED-001: the Reduction session owns input until Drop or Cancel.
        // Picking another tool is handled by `tool_switch` above.
        if self.session.reduction.is_some()
            && !matches!(
                &cmd,
                Command::InitializeReduction
                    | Command::ConfigureReduction(_)
                    | Command::Apply
                    | Command::Drop
                    | Command::Cancel
                    | Command::Undo
                    | Command::Redo
            )
        {
            return Err(
                "Drop or Cancel Polygon Reduction before changing selection or context".into(),
            );
        }
        // The falloff places the rings, before and after an Apply (FET-10).
        if self.session.bridge.is_some()
            && !is_falloff_edit(cmd)
            && !matches!(
                &cmd,
                Command::ConfigureBridge(_)
                    | Command::ResetBridge
                    | Command::Apply
                    | Command::Drop
                    | Command::Cancel
                    | Command::Undo
                    | Command::Redo
            )
        {
            return Err("Drop or Cancel Bridge before changing selection or context".into());
        }
        // The falloff weighs the spikes, before and after an Apply (FO-14).
        if self.session.spike.is_some()
            && !is_falloff_edit(cmd)
            && !matches!(
                &cmd,
                Command::ConfigureSpike(_)
                    | Command::ResetSpike
                    | Command::Apply
                    | Command::Drop
                    | Command::Cancel
                    | Command::Undo
                    | Command::Redo
            )
        {
            return Err("Drop or Cancel Spike before changing selection or context".into());
        }
        // #35: the falloff shapes the Ellipsoid while it's open.
        if self.session.ellipsoid.is_some()
            && !is_falloff_edit(cmd)
            && !matches!(
                &cmd,
                Command::ConfigureEllipsoid(_)
                    | Command::ResetEllipsoid
                    | Command::Apply
                    | Command::Drop
                    | Command::Cancel
                    // History refusal is owned by the shared policy below.
                    | Command::Undo
                    | Command::Redo
            )
        {
            return Err(
                "Drop or Cancel numeric Ellipsoid before changing selection/context or history"
                    .into(),
            );
        }
        // Torus/Capsule/Arc/Tube own input like the numeric Ellipsoid.
        // #35: the falloff shapes the Torus and Capsule while they're open.
        if let Some(active) = self.session.shape.as_ref().map(|s| s.kind())
            && !(active.takes_falloff() && is_falloff_edit(cmd))
            && !matches!(
                &cmd,
                Command::ConfigureShape(_)
                    | Command::ResetShape
                    | Command::Apply
                    | Command::Drop
                    | Command::Cancel
                    // History refusal is owned by the shared policy below.
                    | Command::Undo
                    | Command::Redo
            )
        {
            return Err(format!(
                "Drop or Cancel {} before changing selection/context or history",
                active.label()
            ));
        }
        Ok(())
    }
}
