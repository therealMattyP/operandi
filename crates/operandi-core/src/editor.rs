use crate::{Mode, Result, Scene};
use glam::DVec3;
use std::sync::Arc;

mod activate;
pub mod bend_ring_reach;
mod command;
#[cfg(test)]
mod command_cost_probe;
mod context;
mod dispatch;
mod dispatch_commands;
mod dispatch_items;
mod dispatch_routes;
mod falloff_commands;
pub(crate) mod falloff_history;
mod finish;
pub mod graph_drag;
mod history;
pub mod kit_edit;
mod kit_event_tool;
pub mod kit_events;
pub mod kit_request;
mod live_tool;
mod parameters;
mod point_copy_drag;
pub mod preset_history;
mod preview;
pub(crate) use preview::mark_flat_polygons;
mod preview_deform;
mod preview_edges;
mod preview_extrude;
mod preview_extrude_curves;
pub(crate) mod preview_falloff;
mod preview_kit;
mod preview_polygons;
mod preview_primitives;
mod preview_transform;
mod preview_vertices;
mod script_items;
mod tool;
pub mod tool_memory;
mod transform_stack_edit;
pub mod tweak_states;

/// The Transform tool's batch 4 options (switches, hands-on rows).
pub use crate::transforms::transform_options;
pub use command::Command;
pub use parameters::Parameters;
pub use tool::Tool;

#[derive(Clone, PartialEq)]
pub struct Live {
    pub identity_base: Option<crate::IdentityScene>,
    pub identity_preview: Option<(crate::EditCorrespondence, crate::MeshIdentity)>,
    pub tool: Tool,
    pub base: Scene,
    pub params: Parameters,
    pub applied: bool,
    pub action_frame: Option<crate::ActionFrame>,
    /// ACS-07: a centre the user placed (a viewport click or a typed
    /// centre, `SetActionCenter`), world space; `None` while the pivot
    /// service places it.
    pub placed_centre: Option<DVec3>,
    /// RBQ-2: Automatic's main axis (0 X, 1 Y, 2 Z of the frame) as a
    /// placement press in a Perspective view set it
    /// (`SetActionMainAxis`); it goes when the placed centre goes.
    pub main_axis: Option<u8>,
    pub preview_error: Option<String>,
    /// What a kit still has to work out before the scene shows `params`;
    /// until then it shows an older result (preview_kit.rs).
    pub kit_waiting: Vec<crate::kit_tools::Call>,
    /// What a kit's event tool has yet to answer (kit_event_tool.rs).
    pub kit_events: crate::kit_tool_events::Queue,
    /// Point-copy drags keep falloff weights on the copies without reaching originals.
    pub(crate) point_copy_drag: bool,
    /// The pivot service's answer for this tool on `base`, kept so a drag
    /// resolves it once (`Editor::live_pivots`). Derived; not compared.
    pub pivots: crate::pivot_service::PivotCache,
    /// The tool changed topology while a morph was picked, so for the rest
    /// of this session it acts on the base (MRF-17, morph_edit.rs).
    pub(crate) morph_on_base: bool,
}
#[derive(Clone, PartialEq)]
pub struct Checkpoint {
    /// A tool falloff edit's runtime settings, when this step changed them.
    #[doc(hidden)]
    pub falloff: Option<falloff_history::FalloffChange>,
    /// The user tool presets' change, when this step made one (NG-299).
    pub tool_presets: Option<preset_history::PresetChange>,
    pub identity_before: Option<crate::IdentityScene>,
    pub identity_after: Option<crate::IdentityScene>,
    pub label: String,
    pub before: Scene,
    pub after: Scene,
    /// The gesture this step belongs to (`History::undo_fold`).
    pub fold: Option<u64>,
    /// The command lines that made this step (UIC-226).
    pub records: crate::StepRecords,
    /// `Editor::history_mark` right after this step was recorded: which
    /// steps are newer than a mark, however trimming shifted the list.
    pub mark: u64,
}
/// Most memory the undo history takes (`trim_undo_memory`), counting the
/// mesh data each step alone keeps (undo_memory.rs).
pub const UNDO_MEMORY_BUDGET: usize = 4 << 30;
/// Merge Tool's Distance after Reset (recorded, VTO-D0-05).
pub const MERGE_TOOL_DISTANCE: f64 = 0.001;
/// Where the editor asks how much memory is free (bytes). Not editor
/// state: two editors compare equal whatever their sources.
#[derive(Clone, Copy, Debug, Default)]
pub struct FreeMemory(pub Option<fn() -> u64>);
impl PartialEq for FreeMemory {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

#[derive(Clone, Default, PartialEq)]
pub struct Editor {
    /// Undo and redo steps, their marks and limits (undo_history.rs).
    pub history: crate::History,
    /// The tools' last-used values, one per tool (preset_store.rs).
    pub presets: crate::ToolPresets,
    /// The running tool session: arming, tweaks, the tool Redo reopens and
    /// the command and gesture running now (tool_session.rs).
    pub session: crate::ToolSession,
    /// Meshes a tool or command has just run on as one of several active
    /// meshes (multi_tools.rs): their components were written by that
    /// tool for the new geometry, so they survive the topology check in
    /// `prune_component_selections`. Kept while a live tool is open;
    /// cleared after every other command.
    pub multi_fresh: std::collections::BTreeSet<u64>,
    /// Select > Polygon Tag Type: what tag selection modes select by.
    pub polygon_tag_kind: crate::PolygonTagKind,
    /// What the open tool's start inferred from another selection mode
    /// (selection_inference.rs), if anything.
    pub inference: Option<crate::selection_inference::Inference>,
    /// A one-off Symmetry message from the last creation (SYM3-25, e.g.
    /// "Crosses the symmetry plane: not mirrored"); the app shows it in the
    /// status bar and clears it.
    pub symmetry_note: Option<String>,
    /// The Symmetry Tool's points still without a mirror partner, in the
    /// active mesh (the viewport marks them).
    pub symmetry_unpaired: Vec<u32>,
    /// The setting Toggle Symmetry turns back on (the last one before Off).
    pub symmetry_resume: Option<crate::Symmetry>,
    /// AA-30 Auto Fit: making an action active sets the current range to
    /// its keys. An app preference for every scene, not scene data.
    pub action_auto_fit: bool,
    /// OS-11: whose onion skins show and in which 3D views. A preference
    /// like Auto Fit.
    pub onion_view: crate::anim::actors::onion::OnionView,
    /// Interactive Pen options, kept between Pen sessions.
    pub pen_options: crate::PenOptions,
    /// Solid Sketch options, kept between sessions (spec Q18).
    pub solid_sketch_options: crate::solid_sketch::SketchOptions,
    pub i2: crate::LiveExtrudeHistory,
    pub identities: crate::IdentityRuntime,
    pub bevel_states: std::collections::BTreeMap<String, crate::BevelRecipe>,
    pub bevel_state: Option<String>,
    pub bevel_profile: Option<crate::BevelProfile>,
    /// The active falloff (FAL-M-01); `None` is Falloff None.
    pub spatial_falloff: Option<crate::Falloff>,
    /// Constrain to Background, when on (background_constraint.rs). Tool
    /// context: not saved, not an undo step.
    pub background_constraint: Option<crate::background_constraint::BackgroundConstraint>,
    /// Its last options, offered when it is turned on again.
    pub background_constraint_preset: crate::background_constraint::BackgroundConstraint,
    /// The view the last press happened in (Screen Axis searches along it).
    pub background_view: crate::background_constraint::LastView,
    /// The background meshes' surface, kept while they don't change.
    pub background_cache: crate::background_constraint::BackgroundCache,
    /// Topology Pen's options for the session: a new activation starts
    /// from them (TP-10, values stick within the session).
    pub topology_pen_memory: crate::TopologyPenOptions,
    /// Falloffs added on top of the active one, each with its Mix Mode
    /// (VMF-10, VMF-11). Picking another falloff type clears them.
    pub added_falloffs: Vec<(crate::Falloff, crate::MixMode)>,
    /// The active falloff's own Mix Mode (FO-11). Shown on every layer;
    /// on the first layer it has no effect (FO-32, measured), except over
    /// Element Move's own falloff (EMV-41). Picking
    /// another type resets it.
    pub spatial_falloff_mix: crate::MixMode,
    /// The Element falloff's pick (FO-45): the element a press on the
    /// model grabbed. Tool context; cleared when the falloff changes.
    pub falloff_element: Option<crate::TweakGrab>,
    /// Screen, Lasso and Airbrush weights per (stack layer, item), worked
    /// out by the app when drawn or painted (FO-Q08). Tool context.
    pub falloff_stamps: std::collections::BTreeMap<(usize, u64), std::sync::Arc<Vec<f64>>>,
    /// The Path falloff's control points (FO-53), in its space. Tool
    /// context.
    pub falloff_path: Vec<glam::DVec3>,
    /// Screen-space outline and picture kept with the tool falloff's undo state.
    pub falloff_outline: std::sync::Arc<Vec<glam::DVec2>>,
    pub falloff_image: Option<(String, std::sync::Arc<crate::GrayImage>)>,
    /// The selected weight map's name (VM-02): the Vertex Map Tools paint
    /// it and the Vertex Map falloff reads it. Tool context, not scene
    /// data.
    pub selected_weight_map: Option<String>,
    /// The picked morph maps, first-picked first (MRF-13): point-moving
    /// edits write the first one, and the views draw it. Tool context, not
    /// scene data (morph_edit.rs).
    pub picked_morphs: Vec<String>,
    /// The picked colour maps' names, first-picked first (CLR-10, CLR-29b):
    /// colour edits write only the first, and the views' Vertex Map style
    /// shows it. Tool context (color_maps.rs).
    pub picked_color_maps: Vec<String>,
    /// The Vertex Map style shows the picked colour map rather than the
    /// selected weight map: whichever of the two was picked last.
    pub color_map_shown: bool,
    /// The meshes drawn at the picked morph, kept until a mesh changes.
    #[doc(hidden)]
    pub morph_lens: crate::morph_edit::LensCache,
    /// Mesh Instances following the edit in progress (instance_live.rs).
    #[doc(hidden)]
    pub live_instances: crate::duplication::instance_live::LiveInstances,
    /// Last Linear and Radial settings, offered on reactivation (FAL-M-03).
    pub linear_falloff_preset: crate::LinearFalloff,
    pub radial_falloff_preset: crate::RadialFalloff,
    /// CS-01 (click_start.rs): honour the tools' Auto-Activate flags, so a
    /// tool flagged off only arms when picked. The app turns it on; off,
    /// every tool starts at once as before (scripts, staged one-shots).
    pub auto_activate_flags: bool,
    /// 3D painting's saved-image record and last-made image and layer.
    pub paint: crate::paint::PaintSession,
    pub surface_states: std::collections::BTreeMap<
        String,
        std::collections::BTreeMap<String, crate::SmoothShiftParameters>,
    >,
    pub surface_state: std::collections::BTreeMap<String, String>,

    pub spike_strength: f64,
    pub scene: Scene,
    #[doc(hidden)]
    pub kit_observers: Option<Box<kit_events::Observers>>,
    pub action_context: crate::ActionContext,
    /// Automatic's Action Axis: main axis, handle setting, turned frame
    /// (auto_axis.rs, AAX). Tool context; never an undo step.
    pub auto_axis: crate::auto_axis::AutoAxis,
    /// Shared Symmetry setting (SYM-ST-01); tool context, not scene data.
    pub symmetry: crate::Symmetry,
    /// The document's key time, channel/key selections and playback
    /// (animation.rs; per scene tab).
    pub anim: crate::animation::AnimSession,
    /// RG-11/RG-30 Compensation: rig edits keep items where they are in
    /// world space (off by default; the app keeps it in its preferences).
    pub rig_compensation: bool,
    pub revision: u64,
    pub next_item_id: u64,
    /// Boxed to keep `Editor` small: the app state is near the stack limit.
    pub selection_start: Option<Box<Scene>>,
    pub extrude_moved_caps: Vec<u32>,
    /// Extrude on several meshes: each mesh's moving caps and the caps it
    /// selects on Drop (multi_tools.rs). Boxed like `selection_start`.
    pub multi_extrude: Option<Box<crate::multi_tools::MultiExtrude>>,
    /// Last dropped Sides/Segments, used by the next activation and unit
    /// insertion. Not scene data.
    pub sphere_unit_resolution: Option<[u32; 2]>,
    pub cylinder_unit_resolution: Option<[u32; 2]>,
    /// Last dropped Cylinder caps (bottom, top) and axis.
    pub cylinder_shape: Option<([crate::CylinderCap; 2], usize)>,
    /// Last dropped Sphere axis and mode (level, and Quad Ball or not).
    pub sphere_shape: Option<(usize, Option<u32>, bool)>,
    /// Make UVs turned off at the last Drop of Cube, Sphere, Cylinder (in
    /// that order). Stored as "off" so the default is on.
    pub primitive_uvs_off: [bool; 3],
    /// Where and how big the Cube, Sphere and Cylinder (in that order)
    /// last finished (TPN-07): the next pick starts from it, so Apply
    /// before a drag makes the same one in the same spot. `None` until
    /// the tool is used, and again after Reset Tool Attributes. Not scene
    /// data.
    pub primitive_place: [Option<PrimitivePlace>; 3],
    /// Cut/Copy's app-wide clipboard (clipboard.rs); not scene data and
    /// not undone. Every command runs on a copy of the editor, so this and
    /// the other clipboards below are held by a shared pointer: a copied
    /// mesh is never copied again by the commands that follow.
    pub clipboard: Option<Arc<crate::Clipboard>>,
    /// Memory free for the app now, in bytes (the undo history's budget).
    /// The app sets it; without it (scripts, tests) nothing is checked.
    pub free_memory: FreeMemory,
    /// All of the computer's memory, in bytes: Subdivide refuses a result
    /// that needs more (`Editor::subdivide_estimate`); without it, more
    /// than `free_memory`. The app sets it with `free_memory`.
    pub total_memory: FreeMemory,
    /// The kit commands this session has on (kit API 2; kit_commands.rs).
    /// The app sets it before lines run, as with `free_memory`: scenes
    /// replace the editor.
    pub added_commands: crate::command_exec::AddedTable,
    /// The UV map clipboard: a whole map copied from the map list (UVE-1
    /// section 1).
    pub uv_map_clipboard: Option<Arc<crate::uv_maps::UvMapClipboard>>,
    /// The E7 dialog values plain clicks use (UVT-08, uv_edit.rs).
    pub uv_island_memory: crate::uv_edit::IslandMemory,
    /// The UV clipboard of Copy / Cut / Paste UVs (UVT-90, uv_ops.rs).
    pub uv_clipboard: Option<Arc<crate::uv_ops::UvClipboard>>,
    /// The Texel Density panel's values (UVT §7.9), kept between uses.
    pub uv_texel: crate::uv_ops::TexelOptions,
    /// The Cut Map popover's UV Seam: the seam map its buttons use (""
    /// is `uv_seams::DEFAULT_SEAM_MAP`).
    pub uv_seam_map: String,
    /// Session-wide UVT-311 switch. Kept outside the scene and undo history.
    pub uv_tear_off: bool,
    /// The UV Symmetry layer (UVT-70): mirrors UV edits in a UV view.
    pub uv_symmetry: crate::uv_symmetry::UvSymmetry,
    /// A remesh the app worked out on a worker thread, used by the next
    /// remesh command when it matches (`remesh::RemeshPrepared`).
    pub remesh_prepared: Option<Arc<crate::remesh::RemeshPrepared>>,
    /// What the last successful Boolean wants on the status line.
    pub boolean_note: Option<String>,
    /// Mesh Cleanup counts collected for an interactive run. The app opens
    /// the collection before dispatch and takes it when dispatch returns.
    pub mesh_cleanup_counts: Option<[usize; 12]>,
    /// Mesh Stack results (mesh_stack.rs): a cache shared by clones, never part
    /// of the scene (SAFE-03).
    pub mesh_stack: crate::mesh_stack::Runtime,
    /// The physics simulations and their caches (physics_runtime.rs): never
    /// part of the scene or undo.
    pub physics: crate::physics_runtime::PhysicsRuntime,
    /// The scene's evaluation graph (eval_state.rs): a cache, never part
    /// of the scene or undo (AR-04, AR-15).
    pub eval: crate::eval_state::EvalState,
    /// The mesh in Edit Base Mesh (MO-27): direct tools edit its Base Mesh.
    pub base_edit: Option<u64>,
    /// The selected row of the Mesh Operations list.
    pub meshop_row: Option<crate::mesh_stack_editor::OpRow>,
    /// The selection row picked in the Mesh Operations list, as (op, row;
    /// bottom = 0). Picked on its own or together with its op (MSS-94):
    /// components are then picked on the op's input (MSS-98) and Select
    /// by Index's buttons edit this row (MSS-97). List state, not undone.
    pub sel_row: Option<(crate::mesh_stack_editor::OpRef, usize)>,
    /// Meshes whose Mesh Operations list has **Ghosted view** off
    /// (MSS-102; on is the default, so the set lists the exceptions).
    /// Off, a picked lower row no longer isolates its level: the view
    /// shows and selects on the full result (*provisional*, MSS-Q16).
    /// List state, not undone or saved.
    pub ghost_off: std::collections::BTreeSet<u64>,
    /// What the last successful drill wants on the status line.
    pub drill_note: Option<String>,
    /// What the last headless command that writes a file (a bake) wants on
    /// the status line; the app shows and clears it.
    pub command_note: Option<String>,
    /// The meshes the last several-mesh tool run left as they were, each
    /// with why (multi_tools.rs); the app shows and clears it, so a skip
    /// is never silent.
    pub skipped_meshes_note: Option<String>,
    /// What the last Reset or Freeze skipped, for the status line
    /// (item_transform_ops.rs, spec section 7).
    pub transform_note: Option<String>,
    /// Why the selection on a Mesh Stack was cleared or not captured
    /// (MSS-32, MSS-41, mesh_stack_selection.rs), or that Cut removed
    /// nothing from it (CPD-11, clipboard.rs); the app shows and clears it.
    pub stack_selection_note: Option<String>,
}
pub const BACKDROP_NO_GEOMETRY: &str =
    "A Backdrop has no geometry to edit; select a mesh, or use Move, Rotate or Scale on it";
pub const LOCATOR_NO_GEOMETRY: &str = "Cameras, lights and locators have no geometry; edit them in Item mode with Move, Rotate or Scale";
fn backdrop_mut(scene: &mut Scene, id: u64) -> Result<&mut crate::backdrop::Backdrop> {
    scene
        .item_mut(id)
        .and_then(|i| i.backdrop.as_mut())
        .ok_or_else(|| "Select a Backdrop".into())
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitDestination {
    ExistingMesh,
    NewMesh,
}

/// What `dispatch_inner` does after a command handler. Most handlers end by
/// advancing `revision`; a few finish early and must leave it unchanged.
pub(crate) enum AfterCommand {
    BumpRevision,
    Done,
}

/// The polygons an applied Extrude selects on Drop: the moving caps in
/// `faces` plus each one's kept bottom cap (`select_extrude_caps`). `None`
/// when the session has no applied stage.
pub(crate) fn extrude_caps_on_drop(l: &Live, faces: &[u32]) -> Option<Vec<u32>> {
    let (plan, _) = l.identity_preview.as_ref().filter(|_| l.applied)?;
    let source_faces = plan.source_layout.len();
    let mut out = faces.to_vec();
    let bottoms: Vec<u32> = faces
        .iter()
        .filter(|&&f| f as usize >= source_faces)
        .filter_map(|&f| plan.face_sources.get(f as usize).map(|&s| s as u32))
        .filter(|s| !faces.contains(s))
        .collect();
    out.extend(bottoms);
    out.sort_unstable();
    out.dedup();
    Some(out)
}

/// Index of a primitive tool in per-primitive settings (Cube, Sphere, Cylinder).
/// The size and position a primitive finished with (`Editor::primitive_place`).
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PrimitivePlace {
    pub position: DVec3,
    pub size: DVec3,
    /// The Sphere's and Cylinder's radius per axis.
    pub radius: Option<DVec3>,
}

impl PrimitivePlace {
    fn of(p: &Parameters) -> Self {
        Self {
            position: p.position,
            size: p.size,
            radius: p.radial.map(|r| r.radius),
        }
    }
    fn put(self, p: &mut Parameters) {
        p.position = self.position;
        p.size = self.size;
        if let (Some(radial), Some(radius)) = (p.radial.as_mut(), self.radius) {
            radial.radius = radius;
        }
    }
}

fn primitive_slot(tool: Tool) -> usize {
    match tool {
        Tool::Sphere => 1,
        Tool::Cylinder => 2,
        _ => 0,
    }
}

/// Sphere or Cylinder geometry from the live settings, through the shape's
/// one generator (primitive_shapes.rs, shared with its MeshOp); `radial`
/// gives size and resolution.
fn radial_mesh(
    tool: Tool,
    position: DVec3,
    radial: crate::RadialParameters,
    p: &Parameters,
    weight: crate::primitive_shapes::Weight,
) -> Result<crate::Mesh> {
    if tool == Tool::Sphere {
        p.sphere_shape(position, radial).mesh_weighted(weight)
    } else {
        p.cylinder_shape(position, radial).mesh_weighted(weight)
    }
}
