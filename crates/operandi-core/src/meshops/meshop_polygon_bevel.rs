//! Polygon Bevel as a Mesh Stack operation (#872).
use super::mesh_stack_builtin::{FRONT_SIDES, check, choice, distance, front_and_sides};
use super::meshop_bevel_profile::{self, DETAIL, Laid, POLYGON_BEVEL};
use super::meshop_types::{Field, FieldKind, OpContext, OpDef, Typed, TypedOp};
use crate::{Mesh, Result};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Polygon Bevel's values. Every option of the Bevel tool has a value
/// here (MFP lane 4, 2026-12-16) except Profile Start Index. A profile is
/// a curve of another item (`meshop_bevel_profile.rs`). Saved under the reference's names
/// (`srand`, `edgeRail`, ...) so `item.channel` scripts port. Values
/// added later are read as their defaults from older files.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct BevelOp {
    pub shift: f64,
    /// Shift's random +/- range.
    #[serde(rename = "srand")]
    pub shift_range: f64,
    pub inset: f64,
    /// Inset's random +/- range.
    #[serde(rename = "irand")]
    pub inset_range: f64,
    /// 0 Inner, 1 Outer.
    pub edges: u32,
    #[serde(rename = "useMat")]
    pub use_material: bool,
    #[serde(rename = "matName")]
    pub material: String,
    /// Group Polygons: bevel touching polygons as one region.
    pub group: bool,
    /// 0 Connected, 1 U, 2 V (the reference's none, u, v).
    pub uvs: u32,
    pub segments: u32,
    pub auto_weld: bool,
    pub thicken: bool,
    pub square: bool,
    pub edge_rail: bool,
    pub offset_even: bool,
    /// Radians (the tool keeps degrees).
    pub max_angle: f64,
    pub use_vertex_normal_map: bool,
    #[serde(rename = "openBound")]
    pub open_boundary: bool,
    pub weld_range: f64,
    /// Falloff Weight in the reference's order: 0 Vertex, 1 Polygon,
    /// 2 Averaged.
    #[serde(rename = "falloffAveraged")]
    pub falloff_weight: u32,
    pub falloff_shift: bool,
    pub falloff_inset: bool,
    /// The mesh item whose first curve gives the rings; 0 = none. This and
    /// the settings that go with it are saved only once they are changed.
    #[serde(skip_serializing_if = "is_start")]
    pub profile_curve: u64,
    /// Keep Aspect: Shift sizes the curve both ways, and Inset isn't used.
    #[serde(skip_serializing_if = "Clone::clone")]
    pub aspect: bool,
    #[serde(rename = "reversex", skip_serializing_if = "is_start")]
    pub reverse_direction: bool,
    #[serde(rename = "reversey", skip_serializing_if = "is_start")]
    pub reverse_inset: bool,
    /// The part of the curve used, as shares of it, and how far it slides.
    #[serde(skip_serializing_if = "is_start")]
    pub start: f64,
    #[serde(skip_serializing_if = "is_whole")]
    pub end: f64,
    #[serde(skip_serializing_if = "is_start")]
    pub slide: f64,
    /// Rings per span at Segments 1, in twos.
    #[serde(rename = "resmultiplier", skip_serializing_if = "is_start_detail")]
    pub detail: u32,
}

fn is_start<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}
fn is_whole(end: &f64) -> bool {
    *end == 1.
}
fn is_start_detail(detail: &u32) -> bool {
    *detail == DETAIL
}

/// Choice orders as saved (the reference's option order).
const EDGES: [crate::BevelEdges; 2] = [crate::BevelEdges::Inner, crate::BevelEdges::Outer];
const UVS: [crate::BevelUvs; 3] = [
    crate::BevelUvs::Connected,
    crate::BevelUvs::U,
    crate::BevelUvs::V,
];
const FALLOFF_WEIGHTS: [crate::BevelFalloff; 3] = [
    crate::BevelFalloff::Vertex,
    crate::BevelFalloff::Polygon,
    crate::BevelFalloff::Averaged,
];

fn index_of<T: PartialEq>(all: &[T], value: &T) -> u32 {
    all.iter().position(|v| v == value).unwrap_or(0) as u32
}
fn pick<T: Copy>(all: &[T], index: u32, what: &str) -> Result<T> {
    all.get(index as usize)
        .copied()
        .ok_or_else(|| format!("{what} must be 0 to {}", all.len() - 1))
}

impl Default for BevelOp {
    fn default() -> Self {
        let o = crate::BevelOptions::default();
        Self {
            shift: 0.,
            shift_range: o.shift_range,
            inset: 0.,
            inset_range: o.inset_range,
            edges: index_of(&EDGES, &o.edges),
            use_material: o.use_material,
            material: o.material.clone(),
            group: true,
            uvs: index_of(&UVS, &o.uvs),
            segments: o.segments,
            auto_weld: o.auto_weld,
            thicken: o.thicken,
            square: o.square,
            edge_rail: o.edge_rail,
            offset_even: o.offset_even,
            max_angle: o.max_angle.to_radians(),
            use_vertex_normal_map: o.use_normal_map,
            open_boundary: o.open_boundary,
            weld_range: o.weld_range,
            falloff_weight: index_of(&FALLOFF_WEIGHTS, &o.falloff),
            falloff_shift: o.falloff_shift,
            falloff_inset: o.falloff_inset,
            profile_curve: 0,
            aspect: true,
            reverse_direction: false,
            reverse_inset: false,
            start: 0.,
            end: 1.,
            slide: 0.,
            detail: DETAIL,
        }
    }
}

impl BevelOp {
    /// The tool's options for these values; an out-of-range choice (a
    /// script's) is an error, not a guess (SAFE-10).
    fn options(&self) -> Result<crate::BevelOptions> {
        super::mesh_stack_builtin::finite(
            &[
                self.shift_range,
                self.inset_range,
                self.max_angle,
                self.start,
                self.end,
                self.slide,
            ],
            "Polygon Bevel",
        )?;
        Ok(crate::BevelOptions {
            shift_range: self.shift_range,
            inset_range: self.inset_range,
            edges: pick(&EDGES, self.edges, "Edges")?,
            use_material: self.use_material,
            material: self.material.clone(),
            segments: self.segments,
            square: self.square,
            edge_rail: self.edge_rail,
            offset_even: self.offset_even,
            thicken: self.thicken,
            max_angle: self.max_angle.to_degrees(),
            use_normal_map: self.use_vertex_normal_map,
            open_boundary: self.open_boundary,
            auto_weld: self.auto_weld,
            weld_range: self.weld_range,
            falloff: pick(&FALLOFF_WEIGHTS, self.falloff_weight, "Falloff Weight")?,
            falloff_shift: self.falloff_shift,
            falloff_inset: self.falloff_inset,
            uvs: pick(&UVS, self.uvs, "Make UVs")?,
            ..Default::default()
        })
    }
}

pub(crate) fn entry() -> Arc<dyn OpDef> {
    Arc::new(
        Typed::<BevelOp>::new(POLYGON_BEVEL, "Polygon Bevel", "Polygon", true, fields())
            .with_groups(FRONT_SIDES),
    )
}

/// The rows in the tool panel's order.
fn fields() -> Vec<Field> {
    let mut fields = vec![
        distance("shift", "Shift"),
        distance("srand", "Shift +/-"),
        distance("inset", "Inset"),
        distance("irand", "Inset +/-"),
        choice("edges", "Edges", &["Inner", "Outer"]),
        check("useMat", "Use Material"),
        Field::new("matName", "Material Name", FieldKind::Text),
        check("group", "Group Polygons"),
        Field::new(
            "segments",
            "Segments",
            FieldKind::Count {
                min: 1,
                max: crate::polygons::bevel::MAX_SEGMENTS,
            },
        ),
        check("square", "Square Corner"),
        check("edgeRail", "Edge Rail"),
        check("offsetEven", "Offset Even"),
        check("thicken", "Thicken Polygons"),
        Field::new("maxAngle", "Max. Smoothing Angle", FieldKind::Angle),
        check("useVertexNormalMap", "Use Vertex Normal Map"),
        check("openBound", "Open Boundary"),
        check("autoWeld", "Auto Weld"),
        distance("weldRange", "Weld Range"),
        choice(
            "falloffAveraged",
            "Falloff Weight",
            &["Vertex", "Polygon", "Averaged"],
        ),
        check("falloffShift", "Falloff Shift"),
        check("falloffInset", "Falloff Inset"),
        choice("uvs", "Make UVs", &["Connected", "U", "V"]),
    ];
    fields.extend(meshop_bevel_profile::fields());
    fields
}

/// UIC-117: why a stored value has no effect with these values (greyed,
/// never hidden), matching the tool panel's reasons.
fn unavailable(key: &str, values: &serde_json::Value) -> Option<&'static str> {
    match key {
        "weldRange" if values["autoWeld"] != true => Some("Enable Auto Weld to change Weld Range"),
        "matName" if values["useMat"] != true => Some("Turn on Use Material first"),
        "edgeRail" if values["group"] == false => Some("Turn on Group Polygons first"),
        "falloffAveraged" if values["group"] != false => Some("Turn off Group Polygons first"),
        _ => meshop_bevel_profile::unavailable(key, values),
    }
}

impl TypedOp for BevelOp {
    /// 3: every tool option (srand ... falloffAveraged), 2026-12-16.
    const VERSION: u32 = 3;

    fn validate(&self) -> Result<()> {
        crate::polygons::bevel::check_amounts(self.shift, self.inset, &self.options()?)
    }

    fn field_unavailable(key: &str, values: &serde_json::Value) -> Option<String> {
        unavailable(key, values).map(Into::into)
    }

    fn unsaved() -> Vec<(&'static str, serde_json::Value)> {
        vec![
            ("aspect", true.into()),
            ("start", 0f64.into()),
            ("end", 1f64.into()),
            ("slide", 0f64.into()),
            ("resmultiplier", DETAIL.into()),
        ]
    }

    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let o = self;
        let whole = ctx.chosen()?.is_empty();
        let faces = ctx.chosen_or_all()?;
        let laid = meshop_bevel_profile::laid(o, self.options()?, ctx)?;
        // #43: the Falloff below weighs the shift and inset, as the tool's.
        let weights = ctx.point_weights();
        let bevel = |group: bool| {
            crate::bevel_geometry_applied(
                ctx.input,
                &faces,
                o.shift,
                laid.inset,
                group,
                &laid.options,
                weights.as_deref(),
                laid.profile.as_ref(),
            )
        };
        let r = match bevel(o.group) {
            Ok(r) => r,
            // A whole closed mesh has no region edge to group by; bevel
            // each polygon instead (MOQ-11, provisional).
            Err(_) if whole && o.group => bevel(false)?,
            // GitHub #25/#29: a rule or random selection often picks
            // regions a grouped bevel can't take in one go (islands
            // touching at a corner, a whole closed part). Bevel each
            // region on its own instead of failing (MOQ-31, provisional).
            Err(e) if o.group => {
                match bevel_by_region(ctx.input, &faces, o.shift, &laid, weights.as_deref()) {
                    Some(r) => r,
                    None => return Err(e),
                }
            }
            Err(e) => return Err(e),
        };
        // Thicken's back copies count as fronts here, also with Group
        // Polygons off, where the tool leaves them unselected.
        let mut front = r.selected;
        if !o.group {
            front.extend(&r.back);
        }
        Ok(front_and_sides(ctx, r.mesh, &front))
    }
}

/// Polygon Bevel with Group Polygons on, one edge-connected region at a
/// time (MOQ-31): each region is bevelled as a group, and a region a
/// grouped bevel refuses (a whole closed part, a pinched outline) is
/// bevelled polygon by polygon. Bevel keeps the input's polygon numbers
/// and adds the new polygons after them, so the regions still to go keep
/// their numbers; `None` when that doesn't hold or a region still fails.
fn bevel_by_region(
    input: &Mesh,
    faces: &[u32],
    shift: f64,
    laid: &Laid,
    weights: Option<&[f64]>,
) -> Option<crate::BevelResult> {
    let regions = edge_connected_regions(input, faces);
    let mut mesh = input.clone();
    let mut fronts = Vec::new();
    let mut back = Vec::new();
    for region in regions {
        // Bevel keeps the input's points first, so the weights still line
        // up with them; points an earlier region added get full weight.
        let run = |m: &Mesh, group: bool| {
            let w = weights.map(|w| {
                let mut w = w.to_vec();
                w.resize(m.vertices.len(), 1.);
                w
            });
            crate::bevel_geometry_applied(
                m,
                &region,
                shift,
                laid.inset,
                group,
                &laid.options,
                w.as_deref(),
                laid.profile.as_ref(),
            )
        };
        let r = run(&mesh, true).or_else(|_| run(&mesh, false)).ok()?;
        let mut kept = r.selected.clone();
        kept.sort_unstable();
        let mut want = region.clone();
        want.sort_unstable();
        if kept != want || r.mesh.faces.len() < mesh.faces.len() {
            return None;
        }
        fronts.extend(r.selected);
        back.extend(r.back);
        mesh = r.mesh;
    }
    Some(crate::BevelResult {
        mesh,
        selected: fronts,
        back,
    })
}

/// `faces` split into groups joined by shared edges, each in `faces`'
/// order.
fn edge_connected_regions(mesh: &Mesh, faces: &[u32]) -> Vec<Vec<u32>> {
    use std::collections::HashMap;
    let mut by_edge: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (i, &f) in faces.iter().enumerate() {
        let v = &mesh.faces[f as usize].vertices;
        for c in 0..v.len() {
            let (a, b) = (v[c], v[(c + 1) % v.len()]);
            by_edge.entry((a.min(b), a.max(b))).or_default().push(i);
        }
    }
    // Union-find over positions in `faces`.
    let mut parent: Vec<usize> = (0..faces.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for users in by_edge.values() {
        for w in users.windows(2) {
            let (a, b) = (root(&mut parent, w[0]), root(&mut parent, w[1]));
            parent[a.max(b)] = a.min(b);
        }
    }
    let mut order: Vec<usize> = Vec::new();
    let mut groups: HashMap<usize, Vec<u32>> = HashMap::new();
    for (i, &f) in faces.iter().enumerate() {
        let r = root(&mut parent, i);
        if !groups.contains_key(&r) {
            order.push(r);
        }
        groups.entry(r).or_default().push(f);
    }
    order
        .into_iter()
        .filter_map(|r| groups.remove(&r))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_2_values_read_with_the_new_defaults() {
        let old = serde_json::json!({
            "shift": 0.1, "inset": 0.05, "group": true, "segments": 2,
            "autoWeld": false, "weldRange": 0.0001,
            "falloffShift": true, "falloffInset": true
        });
        let op: BevelOp = serde_json::from_value(old).unwrap();
        assert_eq!(
            op,
            BevelOp {
                shift: 0.1,
                inset: 0.05,
                segments: 2,
                ..BevelOp::default()
            }
        );
        assert_eq!(
            op.options().unwrap(),
            crate::BevelOptions {
                segments: 2,
                ..Default::default()
            }
        );
    }

    #[test]
    fn rows_grey_like_the_tool_panel() {
        let values = serde_json::to_value(BevelOp::default()).unwrap();
        for key in ["weldRange", "matName", "falloffAveraged"] {
            assert!(unavailable(key, &values).is_some(), "{key}");
        }
        assert!(unavailable("edgeRail", &values).is_none());
        // The profile's rows wait for a Profile Curve.
        for key in ["reversex", "reversey", "aspect", "start"] {
            assert!(values.get(key).is_none(), "{key}");
            assert!(unavailable(key, &values).is_some(), "{key}");
        }
        let every: Vec<String> = values.as_object().unwrap().keys().cloned().collect();
        let shown: Vec<String> = fields().iter().map(|f| f.key.to_string()).collect();
        for key in every {
            assert!(shown.contains(&key), "{key} has no row");
        }
    }
}
