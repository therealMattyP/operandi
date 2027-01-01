//! Tools remember what they finished with, across restarts (spec
//! tool-memory-2026-12-16, TLM3-01..09, which replaces v1 TLM-xx and v2
//! TLM2-xx; GitHub #1424).
//!
//! Two parts:
//!
//! - **Every live tool** keeps the panel values it was dropped with
//!   ([`LiveToolMemory`], one record per tool). A primitive keeps all of
//!   them, so Apply makes the same shape again (TLM3-01). Every other tool
//!   keeps its counts and options but starts the amounts its drag sets
//!   ([`PARAMETER_AMOUNTS`]) at their factory values (TLM3-02..05); so do
//!   the tool preset keys in [`TOOL_PRESET_AMOUNTS`]. Picking never applies anything
//!   (TLM3-06). What belongs to one use only (a drawn path, the element a
//!   drag holds, the UV view it ran in) is not kept.
//! - **The whole memory** ([`ToolMemory`]: the preset store plus the few
//!   editor fields that hold last-used tool values) is what the app writes
//!   to the user's data folder and reads back at launch (TLM-02). It is per
//!   user, not per scene (TLM-07): the app hands it to every document.
//!
//! Reset: Ctrl+D (`Command::ResetToolAttributes`) puts the active tool back
//! to its factory values and forgets its record (TLM-10); Reset All Tool
//! Settings (Preferences, TLM-15, Jason 2026-12-14) is [`ToolMemory::reset`].
use crate::{Editor, Live, Parameters, PresetKey, Tool, ToolPresets};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The live tools' last values, by [`memory_name`].
pub enum LiveToolMemory {}
impl PresetKey for LiveToolMemory {
    const NAME: &str = "LiveTools";
    type Value = BTreeMap<String, Parameters>;
}

/// A tool's name in the memory: its variant name, which never changes
/// meaning (a renamed variant only forgets its old values). A kit tool's is
/// its command name.
pub fn memory_name(tool: Tool) -> String {
    match tool {
        Tool::Kit(tool) => tool.info().name.clone(),
        tool => format!("{tool:?}"),
    }
}

/// The amounts a live tool's own drag sets (`tool_form_haul::OWN_DRAGS`
/// in the app, plus the transforms' and Extrude's): what a tool starts
/// back at its factory value on its next pick (TLM3-02..05). Counts,
/// switches, choice lists and profiles are kept. Dotted field paths.
pub const PARAMETER_AMOUNTS: &[&str] = &[
    "bend.angle",
    "bend_box.rings.current",
    "bend_box.rings.list",
    "bend_box.strength",
    "chamfer.offset",
    "delta",
    "edge_bevel.support",
    "extent",
    "inset",
    "jitter.range",
    "linear_align.weight",
    "offset_cut.width",
    "poly_haul_offset",
    "quantize.step",
    "radial_align.radius",
    "radial_align.start_angle",
    "rotation_delta",
    "scale_delta",
    "shift",
    "smart_inset.offset",
    "smooth.strength",
    "symmetry_fix.threshold",
    "twist_bevel.bend",
    "twist_bevel.bend_direction",
    "twist_bevel.inset",
    "twist_bevel.rotation",
    "twist_bevel.shift",
];

/// The tool preset keys that hold an amount: key name, the tools that start
/// from it, and the paths of its amounts (as [`PARAMETER_AMOUNTS`]).
/// Picking one of those tools puts them back to factory values; picking
/// another tool leaves them alone. Sorted. Other keys (Slice, Vertex
/// Merge, Bridge, Duplicate ...) hold only options and counts, and command
/// dialogs (Freeze, Subdivide, Remesh, UV) keep everything. Smooth Shift
/// and Thicken keep their Offset for now: their saved Tool States are
/// built on the retained values (surface-tool-states spec; TLM3-Q5,
/// provisional).
pub const TOOL_PRESET_AMOUNTS: &[(&str, &[Tool], &[&str])] = &[
    ("BendPreset", &[Tool::Bend], &["angle"]),
    ("ChamferPreset", &[Tool::Chamfer], &["offset"]),
    (
        "EdgeBevelToolPreset",
        &[Tool::EdgeBevel],
        &["options.support"],
    ),
    (
        "EdgeChamferToolPreset",
        &[Tool::EdgeChamfer],
        &["options.support"],
    ),
    ("ExtrudePreset", &[Tool::Extrude], PARAMETER_AMOUNTS),
    ("PolyHaulPreset", &[Tool::PolyHaul], &[""]),
];

/// The amounts to reset when `tool` is picked: `(key name, paths)`.
pub fn preset_amounts_of(tool: Tool) -> Vec<(&'static str, &'static [&'static str])> {
    TOOL_PRESET_AMOUNTS
        .iter()
        .filter(|(_, tools, _)| tools.contains(&tool))
        .map(|(name, _, paths)| (*name, *paths))
        .collect()
}

impl Parameters {
    /// Element Move holds something: an element, or in Items mode the
    /// selected items by a spot on one of them.
    pub fn holds(&self) -> bool {
        self.tweak.is_some() || self.tweak_at.is_some()
    }

    /// What `tool` keeps of these values for its next use: everything but
    /// what belongs to this one use.
    pub fn remembered(&self, tool: Tool) -> Parameters {
        let rest = Parameters::default();
        let mut p = self.clone();
        p.sketch_path = rest.sketch_path;
        p.poly_haul_target = rest.poly_haul_target;
        p.poly_haul_amount = rest.poly_haul_amount;
        p.tweak = rest.tweak;
        p.tweak_more = rest.tweak_more;
        p.tweak_at = rest.tweak_at;
        p.tweak_ignores_selection = rest.tweak_ignores_selection;
        p.tweak_plan = rest.tweak_plan;
        p.uv = rest.uv;
        p.kit_event = rest.kit_event;
        p.relax_session = rest.relax_session;
        p.uv_unwrap_applied = rest.uv_unwrap_applied;
        // Pins hold one mesh's points; Save Constraints keeps them apart.
        p.uv_relax.pins.clear();
        // #1779 (UVB-P01, UIC-77): a placed Box Transform pivot belongs to
        // this selection. The next session starts at its own box centre.
        if tool == Tool::UvBoxTransform {
            p.uv_box.pivot = None;
        }
        // RAC-01, RAC-13: Radial Align's placed centre belongs to this
        // selection; the next first click places its own.
        p.hands_on.radial_center = rest.hands_on.radial_center;
        p.absolute_handles = rest.absolute_handles;
        p.slice = p.slice.options_only();
        p.duplicate = Box::new(p.duplicate.options_only());
        p.contour = rest.contour;
        if tool.is_primitive() {
            // A primitive keeps everything, so Apply can make the same one
            // again (TLM3-01).
            return p;
        }
        let mut kept = p.without_amounts();
        if let Tool::Kit(tool) = tool {
            kept.kit = tool.start_values(&self.kit);
        }
        // SW-06: Edge Weight's Weight field starts at its last value (an
        // amount it keeps, unlike other tools' amounts).
        if tool == Tool::EdgeCrease {
            kept.shift = p.shift;
        }
        kept
    }

    /// These values with every amount ([`PARAMETER_AMOUNTS`]) back at its
    /// factory value, and counts and other settings kept (TLM3-02..05).
    pub fn without_amounts(&self) -> Parameters {
        let rest = Parameters::default();
        let (Ok(kept), Ok(factory)) = (serde_json::to_value(self), serde_json::to_value(&rest))
        else {
            return rest;
        };
        let kept = crate::tools::preset_store::without_amounts(kept, &factory, PARAMETER_AMOUNTS);
        serde_json::from_value(kept).unwrap_or(rest)
    }
}

impl Editor {
    /// The values `tool` starts from: its last drop's, or the defaults.
    pub(crate) fn remembered_parameters(&self, tool: Tool) -> Parameters {
        self.presets
            .get::<LiveToolMemory>()
            .get(&memory_name(tool))
            .map(|p| p.remembered(tool))
            .unwrap_or_default()
    }

    /// Keeps the dropped tool's values for its next use (TLM-01). A
    /// toolbar preset row's values are the row's, not the tool's, so they
    /// are not kept (TLM-04 for rows: provisional, TLM-Q4).
    pub(crate) fn remember_live(&mut self, live: &Live) {
        self.unpick_tweak_state();
        let row = self
            .session
            .preset
            .as_ref()
            .is_some_and(|p| p.tool == live.tool);
        if row {
            return;
        }
        let kept = live.params.remembered(live.tool);
        let memory = self.presets.get::<LiveToolMemory>();
        if memory.get(&memory_name(live.tool)) == Some(&kept) {
            return;
        }
        self.presets
            .get_mut::<LiveToolMemory>()
            .insert(memory_name(live.tool), kept);
    }

    /// Forgets `tool`'s record, so its next pick starts from the factory
    /// values (Ctrl+D, TLM-10).
    pub(crate) fn forget_live(&mut self, tool: Tool) {
        if self
            .presets
            .get::<LiveToolMemory>()
            .contains_key(&memory_name(tool))
        {
            self.presets
                .get_mut::<LiveToolMemory>()
                .remove(&memory_name(tool));
        }
    }
}

/// Everything the tools remember: what the app saves and gives every
/// document (TLM-02, TLM-07).
#[derive(Clone, PartialEq)]
pub struct ToolMemory {
    presets: ToolPresets,
    fields: Fields,
}

/// The editor's own fields that hold last-used tool values ("Shared:
/// last-used tool options" in `document_state.rs`, less the Tool States,
/// which the app saves on their own).
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Fields {
    pen_options: crate::PenOptions,
    solid_sketch_options: crate::solid_sketch::SketchOptions,
    topology_pen_memory: crate::TopologyPenOptions,
    linear_falloff_preset: crate::LinearFalloff,
    radial_falloff_preset: crate::RadialFalloff,
    background_constraint_preset: crate::background_constraint::BackgroundConstraint,
    spike_strength: f64,
    sphere_unit_resolution: Option<[u32; 2]>,
    cylinder_unit_resolution: Option<[u32; 2]>,
    cylinder_shape: Option<([crate::CylinderCap; 2], usize)>,
    sphere_shape: Option<(usize, Option<u32>, bool)>,
    primitive_uvs_off: [bool; 3],
    primitive_place: [Option<crate::PrimitivePlace>; 3],
    uv_island_memory: crate::uv_edit::IslandMemory,
    uv_texel: crate::uv_ops::TexelOptions,
}

impl Default for Fields {
    fn default() -> Self {
        ToolMemory::fresh().fields
    }
}

impl Fields {
    fn of(e: &Editor) -> Self {
        Fields {
            pen_options: e.pen_options,
            solid_sketch_options: e.solid_sketch_options.clone(),
            topology_pen_memory: e.topology_pen_memory,
            linear_falloff_preset: e.linear_falloff_preset,
            radial_falloff_preset: e.radial_falloff_preset,
            background_constraint_preset: e.background_constraint_preset,
            spike_strength: e.spike_strength,
            sphere_unit_resolution: e.sphere_unit_resolution,
            cylinder_unit_resolution: e.cylinder_unit_resolution,
            cylinder_shape: e.cylinder_shape,
            sphere_shape: e.sphere_shape,
            primitive_uvs_off: e.primitive_uvs_off,
            primitive_place: e.primitive_place,
            uv_island_memory: e.uv_island_memory,
            uv_texel: e.uv_texel,
        }
    }
    fn put(self, e: &mut Editor) {
        e.pen_options = self.pen_options;
        e.solid_sketch_options = self.solid_sketch_options;
        e.topology_pen_memory = self.topology_pen_memory;
        e.linear_falloff_preset = self.linear_falloff_preset;
        e.radial_falloff_preset = self.radial_falloff_preset;
        e.background_constraint_preset = self.background_constraint_preset;
        e.spike_strength = self.spike_strength;
        e.sphere_unit_resolution = self.sphere_unit_resolution;
        e.cylinder_unit_resolution = self.cylinder_unit_resolution;
        e.cylinder_shape = self.cylinder_shape;
        e.sphere_shape = self.sphere_shape;
        e.primitive_uvs_off = self.primitive_uvs_off;
        e.primitive_place = self.primitive_place;
        e.uv_island_memory = self.uv_island_memory;
        e.uv_texel = self.uv_texel;
    }
}

/// The saved file's layout version.
const VERSION: u32 = 1;

/// The saved file: the store by key name, and the editor fields.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Saved {
    version: u32,
    presets: serde_json::Map<String, serde_json::Value>,
    fields: serde_json::Value,
}

impl ToolMemory {
    /// What a fresh install remembers: nothing (Reset All Tool Settings).
    pub fn fresh() -> Self {
        static FRESH: std::sync::OnceLock<ToolMemory> = std::sync::OnceLock::new();
        FRESH.get_or_init(|| Self::of(&Editor::default())).clone()
    }

    /// What Reset All Tool Settings leaves `editor` with: a fresh install's
    /// memory and the Tool States the user saved by name.
    pub fn reset(editor: &Editor) -> Self {
        use crate::tweak_states::{ElementMoveStates, TweakStates};
        let mut memory = Self::fresh();
        let states = editor.tweak_states();
        if *states != TweakStates::default() {
            *memory.presets.get_mut::<ElementMoveStates>() = states.clone();
        }
        memory
    }

    /// `editor`'s memory.
    pub fn of(editor: &Editor) -> Self {
        ToolMemory {
            presets: editor.presets.clone(),
            fields: Fields::of(editor),
        }
    }

    /// Gives `editor` this memory (a new document, a launch, a reset).
    pub fn put(&self, editor: &mut Editor) {
        editor.presets = self.presets.clone();
        self.fields.clone().put(editor);
    }

    /// Whether `editor` remembers exactly this.
    pub fn matches(&self, editor: &Editor) -> bool {
        self.presets == editor.presets && self.fields == Fields::of(editor)
    }

    /// `editor` is a new one that nobody gave a memory: no tool value was
    /// ever written in it.
    pub fn is_untouched(editor: &Editor) -> bool {
        editor.presets.is_untouched() && Self::fresh().fields == Fields::of(editor)
    }

    /// The memory as the JSON the app saves.
    pub fn to_json(&self) -> serde_json::Value {
        let saved = Saved {
            version: VERSION,
            presets: self.presets.to_saved(),
            fields: serde_json::to_value(&self.fields).unwrap_or_default(),
        };
        serde_json::to_value(saved).unwrap_or_default()
    }

    /// Memory read back from saved JSON. Anything that no longer reads
    /// (another build's layout, a removed option) starts from its default
    /// instead of refusing the rest (spec builder notes).
    pub fn from_json(json: &serde_json::Value) -> Self {
        let saved = serde_json::from_value::<Saved>(json.clone()).unwrap_or_default();
        let mut memory = Self::fresh();
        read_every_key(&mut memory.presets, &saved.presets);
        if let Ok(fields) = serde_json::from_value::<Fields>(saved.fields) {
            memory.fields = fields;
        }
        memory
    }
}

/// Reads every [`PresetKey`] from saved memory. A new key needs its line
/// here, in sorted place (`every_preset_key_is_read_back` checks).
fn read_every_key(p: &mut ToolPresets, saved: &serde_json::Map<String, serde_json::Value>) {
    p.read_saved::<crate::deformers::bend::BendPreset>(saved);
    p.read_saved::<crate::deformers::deform_finish::RelaxMeshPreset>(saved);
    p.read_saved::<crate::duplication::duplicate::DuplicatePreset>(saved);
    p.read_saved::<crate::duplication::transform_duplicate::TransformDuplicatePreset>(saved);
    p.read_saved::<crate::edges::bridge::BridgePreset>(saved);
    p.read_saved::<crate::edges::chamfer::ChamferPreset>(saved);
    p.read_saved::<crate::edges::edge_bevel::EdgeBevelToolPreset>(saved);
    p.read_saved::<crate::edges::edge_bevel::EdgeChamferToolPreset>(saved);
    p.read_saved::<crate::editor::tool_memory::LiveToolMemory>(saved);
    p.read_saved::<crate::editor::tweak_states::ElementMoveStates>(saved);
    p.read_saved::<crate::polygons::detriangulate::DetriangulatePreset>(saved);
    p.read_saved::<crate::polygons::extrude::PolyHaulPreset>(saved);
    p.read_saved::<crate::polygons::extrude::SketchPrecisionPreset>(saved);
    p.read_saved::<crate::polygons::live_extrude::ExtrudePreset>(saved);
    p.read_saved::<crate::polygons::polygon_subdivide::SubdividePreset>(saved);
    p.read_saved::<crate::polygons::polygon_subdivide::UnsubdividePreset>(saved);
    p.read_saved::<crate::polygons::smooth_shift::SmoothShiftPreset>(saved);
    p.read_saved::<crate::polygons::smooth_shift::ThickenPreset>(saved);
    p.read_saved::<crate::polygons::vertex_commands::VertexMergePreset>(saved);
    p.read_saved::<crate::primitives::cone::ConePreset>(saved);
    p.read_saved::<crate::primitives::ellipsoid::EllipsoidPreset>(saved);
    p.read_saved::<crate::primitives::primitive::CubePreset>(saved);
    p.read_saved::<crate::primitives::shapes::ShapePreset>(saved);
    p.read_saved::<crate::sculpting::remesh::OctreeRemeshPreset>(saved);
    p.read_saved::<crate::sculpting::remesh::RetopoPreset>(saved);
    p.read_saved::<crate::sculpting::remesh::VoxelRemeshPreset>(saved);
    p.read_saved::<crate::slicing::boolean::BooleanPreset>(saved);
    p.read_saved::<crate::slicing::drill::AxisDrillPreset>(saved);
    p.read_saved::<crate::slicing::drill::SolidDrillPreset>(saved);
    p.read_saved::<crate::slicing::slice::SlicePreset>(saved);
    p.read_saved::<crate::tools::tool_preset::SmoothBrushPreset>(saved);
    p.read_saved::<crate::transforms::freeze::FreezePreset>(saved);
    p.read_saved::<crate::uv::uv_atlas::UvAtlasPreset>(saved);
    p.read_saved::<crate::uv::uv_tools::UvPackPreset>(saved);
    p.read_saved::<crate::uv::uv_tools::UvUnwrapPreset>(saved);
}

#[cfg(test)]
mod tests {
    /// Every `impl crate::PresetKey for X` in core has its line in
    /// `read_every_key`, so no tool's memory is saved but never read.
    #[test]
    fn every_preset_key_is_read_back() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let this = include_str!("tool_memory.rs");
        let mut missing = Vec::new();
        let mut stack = vec![root];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                for line in text.lines() {
                    let Some(rest) = line.trim().strip_prefix("impl crate::PresetKey for ") else {
                        continue;
                    };
                    let name = rest.trim_end_matches(" {");
                    if !this.contains(&format!("::{name}>(saved)")) {
                        missing.push(name.to_string());
                    }
                }
            }
        }
        assert!(missing.is_empty(), "add to read_every_key: {missing:?}");
        let lines: Vec<&str> = this
            .lines()
            .filter(|l| l.trim_start().starts_with("p.read_saved::<"))
            .collect();
        let mut sorted = lines.clone();
        sorted.sort_by_key(|l| l.to_ascii_lowercase());
        assert_eq!(lines, sorted, "keep read_every_key sorted");
    }

    /// Every amount path names a field Parameters has, and both lists stay
    /// sorted; every preset key named is a real key.
    #[test]
    fn every_amount_path_is_a_real_field() {
        use super::*;
        let json = serde_json::to_value(Parameters::default()).unwrap();
        for path in PARAMETER_AMOUNTS {
            let found = path.split('.').try_fold(&json, |v, key| v.get(key));
            assert!(found.is_some(), "Parameters has no {path}");
        }
        let mut sorted = PARAMETER_AMOUNTS.to_vec();
        sorted.sort();
        assert_eq!(PARAMETER_AMOUNTS, sorted.as_slice());
        let names: Vec<&str> = TOOL_PRESET_AMOUNTS.iter().map(|(n, _, _)| *n).collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted);
        let this = include_str!("tool_memory.rs");
        for name in names {
            assert!(
                this.contains(&format!("::{name}>(saved)")),
                "no preset key {name}"
            );
        }
    }

    /// TLM3-02: a dropped tool's amounts go, its counts and options stay.
    #[test]
    fn a_kept_bevel_loses_its_amounts_and_keeps_its_counts() {
        use super::*;
        let mut p = Parameters {
            inset: 0.28,
            shift: 0.1,
            ..Default::default()
        };
        p.bevel.segments = 3;
        p.bevel.offset_even = !p.bevel.offset_even;
        p.smooth_shift.angle = 45.;
        let kept = p.remembered(Tool::Bevel);
        assert_eq!((kept.inset, kept.shift), (0., 0.));
        assert_eq!(kept.bevel.segments, 3);
        assert_eq!(kept.bevel.offset_even, p.bevel.offset_even);
        assert_eq!(kept.smooth_shift.angle, 45.);
        // A primitive keeps everything (TLM3-01).
        p.size = glam::DVec3::new(2., 1., 3.);
        assert_eq!(p.remembered(Tool::Box).size, p.size);
    }
}
