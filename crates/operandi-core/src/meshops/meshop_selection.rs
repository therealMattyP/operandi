//! Selection operations (MO-50..54, PG-xx): an op's Selection input,
//! re-answered on every evaluation. A stack of them sits on each op after
//! its Select by Index (MO-20): each picks polygons of the mesh below and
//! combines with what's under it by its Blend Mode (MO-51).
//!
//! Select by Previous Operation (PG-xx) reads named groups an op lower in
//! the stack produced, such as a primitive's `caps` or an Array's `clone2`.
//! A producing op writes each group as a reserved polygon set on its
//! result ([`OpContext::tag`](crate::meshop_types::OpContext::tag)), so the
//! group follows the polygons through every op above that carries
//! selection sets along. The runtime strips reserved sets from what it
//! hands out (viewport, render, Freeze, links).
//!
//! Each op says what its Selection input picks ([`SelElement`], GitHub
//! #19): polygons, edges (numbered as `Mesh::edges`) or points. Index,
//! Range, Pattern and Random count in that kind; groups, sets and the rule
//! ops pick in their own kind and convert (MSS-110, spec v1.2: going
//! down is "any part", an edge or point of any picked polygon, a point
//! of any picked edge; going up is "all parts", an edge whose two points
//! are picked, a polygon whose corners or edges are all picked).
//!
//! Provisional (MOQ-21..24, SEL-Q01..Q06): Range and Pattern channel
//! names, Select by Selection Set's type id and the rule ops' ids are
//! Operandi's own; the rules follow Steve Hill's own descriptions of his
//! Selma kit (GitHub #19), measured in the mesh's own space.
use crate::kits::kit_selection_op::{self, KitPick};
use crate::meshop_types::SelElement;
use crate::meshops::meshop_coplanar::CoplanarConnect;
use crate::{Mesh, Result};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// Reserved polygon set names start with this (not typeable).
const GROUP_PREFIX: &str = "\u{1}meshop:";

/// The reserved set that holds op `op`'s group `group` (PG-03 short id).
pub fn group_set(op: u64, group: &str) -> String {
    format!("{GROUP_PREFIX}{op}:{group}")
}

/// `mesh` without reserved group sets; borrowed when it has none.
pub fn strip_groups(mesh: &crate::Shared<Mesh>) -> crate::Shared<Mesh> {
    if !mesh
        .attributes
        .polygon_sets
        .keys()
        .any(|k| k.starts_with(GROUP_PREFIX))
    {
        return mesh.clone();
    }
    let mut m = mesh.to_owned_value();
    m.attributes
        .polygon_sets
        .retain(|k, _| !k.starts_with(GROUP_PREFIX));
    let out = crate::Shared::new(m);
    out.record_checked();
    out
}

/// `mesh` without its group sets, and those sets. Kernels never see the
/// sets (some refuse any selection set); [`carry_groups`] puts them back.
pub fn split_groups(mesh: &Mesh) -> (std::borrow::Cow<'_, Mesh>, Vec<(String, Vec<u32>)>) {
    if !mesh
        .attributes
        .polygon_sets
        .keys()
        .any(|k| k.starts_with(GROUP_PREFIX))
    {
        return (std::borrow::Cow::Borrowed(mesh), Vec::new());
    }
    let mut clean = mesh.clone();
    let mut groups = Vec::new();
    clean.attributes.polygon_sets.retain(|k, v| {
        if k.starts_with(GROUP_PREFIX) {
            groups.push((k.clone(), v.iter().copied().collect()));
            false
        } else {
            true
        }
    });
    (std::borrow::Cow::Owned(clean), groups)
}

/// Puts `groups` of `input` onto `output`: a polygon of the output that
/// has exactly the corners of a grouped input polygon (same point numbers
/// in the same order) is in its groups. Kernels keep untouched polygons
/// that way, so a group follows the polygons an op leaves alone; a
/// polygon an op rebuilt leaves its groups (provisional, MOQ-22).
pub fn carry_groups(groups: &[(String, Vec<u32>)], input: &Mesh, output: &mut Mesh) {
    if groups.is_empty() {
        return;
    }
    let mut at: std::collections::HashMap<&[u32], u32> = std::collections::HashMap::new();
    for (f, face) in input.faces.iter().enumerate() {
        at.entry(face.vertices.as_slice()).or_insert(f as u32);
    }
    let mut map: Vec<Option<u32>> = vec![None; input.faces.len()];
    for (f, face) in output.faces.iter().enumerate() {
        if let Some(&old) = at.get(face.vertices.as_slice())
            && map[old as usize].is_none()
        {
            map[old as usize] = Some(f as u32);
        }
    }
    for (name, faces) in groups {
        if output.attributes.polygon_sets.contains_key(name) {
            continue;
        }
        let set: std::collections::BTreeSet<u32> = faces
            .iter()
            .filter_map(|&f| map.get(f as usize).copied().flatten())
            .collect();
        output.attributes.polygon_sets.insert(name.clone(), set);
    }
}

/// MO-51 Blend Mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Blend {
    /// Replaces what's below it.
    #[default]
    Override,
    Add,
    Subtract,
    /// Keeps only what both select.
    Multiply,
}
impl Blend {
    pub const ALL: [Blend; 4] = [Self::Override, Self::Add, Self::Subtract, Self::Multiply];
    pub fn label(self) -> &'static str {
        match self {
            Self::Override => "Override",
            Self::Add => "Add",
            Self::Subtract => "Subtract",
            Self::Multiply => "Multiply",
        }
    }
}

/// What a selection op picks (MO-53).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum SelKind {
    /// Stored element numbers, `0-9,12` form (MSS-04: polygons, points,
    /// or one number per edge of `Mesh::edges`). No numbers, or text that
    /// doesn't read, acts as if the row weren't there (MSS-13).
    #[serde(rename = "index.selop.item")]
    Index {
        index: String,
        /// How many of that kind the mesh had when they were captured; a
        /// different count below means the numbers may have shifted (#19).
        #[serde(default, rename = "madeOn", skip_serializing_if = "Option::is_none")]
        made_on: Option<u32>,
    },
    /// Every `step`th polygon from `start` to `end` (inclusive; 0 = the
    /// last polygon).
    #[serde(rename = "selbyrange.selop.item")]
    Range { start: u32, end: u32, step: u32 },
    /// A repeating on/off list: `1,0` = every other polygon. Accepts
    /// 1/0, True/False, Yes/No.
    #[serde(rename = "pattern.selop.item")]
    Pattern { pattern: String },
    /// A group an op lower in the stack produced (PG-01..04): `source` is
    /// that op's id, `name` its short group id (case-sensitive).
    #[serde(rename = "previous.selop")]
    Previous { source: u64, name: String },
    /// The polygons of a selection set on the mesh below.
    #[serde(rename = "operandi.selset.selop")]
    SelectionSet { name: String },
    /// Random selection
    #[serde(rename = "random.selop")]
    Random { seed: u32, probability: f32 },
    // ---- Rule ops (#19; Steve Hill's Selma descriptions, 2026-11-25).
    // Worked out again on every evaluation, so they follow topology
    // changes below. Where a Maximum is below its Minimum, only the
    // Minimum applies. Angles in degrees, distances in metres, in the
    // mesh's own space.
    /// Edges whose two polygons meet at between `min` and `max` degrees
    /// (0 = flat); `convex` and `concave` say which bends count.
    #[serde(rename = "operandi.edgeAngle.selop")]
    EdgeAngle {
        min: f64,
        max: f64,
        #[serde(default = "yes")]
        convex: bool,
        #[serde(default = "yes")]
        concave: bool,
    },
    /// Edges on an open border (one polygon).
    #[serde(rename = "operandi.border.selop")]
    Border {},
    /// Polygons with `min` to `max` corners (Triangles 3-3, Quads 4-4,
    /// N-gons 5 with no maximum).
    #[serde(rename = "operandi.vertexCount.selop")]
    VertexCount { min: u32, max: u32 },
    /// Polygons whose area is between `min`² and `max`² (the sides of
    /// squares of that area, so the values have sensible units).
    #[serde(rename = "operandi.area.selop")]
    Area { min: f64, max: f64 },
    /// Edges `min` to `max` metres long.
    #[serde(rename = "operandi.edgeLength.selop")]
    EdgeLength { min: f64, max: f64 },
    /// Elements whose normal is `min` to `max` degrees from the direction
    /// `x y z` (an edge's normal is its points' average, a point's its
    /// polygons' average).
    #[serde(rename = "operandi.normal.selop")]
    Normal {
        x: f64,
        y: f64,
        z: f64,
        min: f64,
        max: f64,
    },
    /// Elements on one side of the plane through `x y z` facing `nx ny nz`
    /// (`negative` = the other side), measured at each element's centre.
    #[serde(rename = "operandi.plane.selop")]
    Plane {
        x: f64,
        y: f64,
        z: f64,
        nx: f64,
        ny: f64,
        nz: f64,
        negative: bool,
        #[serde(rename = "includeZero")]
        include_zero: bool,
    },
    /// Elements whose centre is `min` to `max` metres from `x y z`.
    #[serde(rename = "operandi.distance.selop")]
    Distance {
        x: f64,
        y: f64,
        z: f64,
        min: f64,
        max: f64,
    },
    /// `number` elements at random, or `percent` of them when `number` is 0.
    #[serde(rename = "operandi.randomCount.selop")]
    RandomCount {
        seed: u32,
        number: u32,
        percent: f64,
    },
    /// Seeded vertex picks with no shared edge.
    #[serde(rename = "operandi.nonAdjacentVertices.selop")]
    NonAdjacentVertices {
        number: u32,
        percent: f64,
        seed: u32,
    },
    /// Seeded polygon picks that share no vertices or edges unless allowed.
    #[serde(rename = "operandi.nonAdjacent.selop")]
    NonAdjacent {
        number: u32,
        percent: f64,
        allow_shared_vertex: bool,
        seed: u32,
    },
    /// Every element of randomly chosen parts (connected polygon islands),
    /// each part with `chance` percent.
    #[serde(rename = "operandi.randomParts.selop")]
    RandomParts { seed: u32, chance: f64 },
    /// Points with `min` to `max` edges.
    #[serde(rename = "operandi.vertexEdges.selop")]
    VertexEdges { min: u32, max: u32 },
    /// The mirror image of the selection below it, across the checked
    /// axes together (X and Y: (1,1,1) picks (-1,-1,1)), matched within
    /// `tolerance` metres. Override by default; Add keeps both.
    #[serde(rename = "operandi.symmetric.selop")]
    Symmetric {
        x: bool,
        y: bool,
        z: bool,
        tolerance: f64,
    },
    /// Edges on a seam of the UV map `map`: two polygons share the edge
    /// but not its UVs.
    #[serde(rename = "operandi.uvSeam.selop")]
    UvSeam { map: String },
    // ---- Batch 2 (meshops-gaps-2026-11-25; ids Operandi's own, MOQ-39).
    /// Every element of the parts (polygons joined through shared points)
    /// the selection below touches.
    #[serde(rename = "operandi.connected.selop")]
    Connected {},
    /// Polygons whose tag `tag` (0 Material, 1 Part) is `name`.
    #[serde(rename = "operandi.polygonTag.selop")]
    PolygonTag { tag: u32, name: String },
    /// Polygons reached from the selection below while facing within
    /// `angle` degrees of a polygon they grew from: across edges, or as
    /// `connect` and `range` (meters) say (meshop_coplanar.rs).
    #[serde(rename = "operandi.coplanar.selop")]
    Coplanar {
        angle: f64,
        #[serde(default, skip_serializing_if = "CoplanarConnect::is_edges")]
        connect: CoplanarConnect,
        #[serde(
            default = "crate::meshops::meshop_coplanar::range",
            skip_serializing_if = "crate::meshops::meshop_coplanar::is_range"
        )]
        range: f64,
    },
    /// Edges marked hard (the vertex normal tools' Hard Edges).
    #[serde(rename = "operandi.hardEdges.selop")]
    HardEdges {},
    /// The seam of the latest Boolean below (its Intersecting Edges), or of
    /// the Offset Cut after it.
    #[serde(rename = "operandi.booleanSeam.selop")]
    BooleanSeam {},
    /// Points whose value in weight map `map` is `min` to `max` (a point
    /// with no value counts as 0).
    #[serde(rename = "operandi.vmapValue.selop")]
    VertexMapValue { map: String, min: f64, max: f64 },
    // ---- Tidy batch (MESHOPS-TIDY-SPEC 2026-11-27, MOQ-69).
    /// Elements whose weight in the op's own falloff (a copy taken when
    /// added; Use Active Falloff / Clear Falloff change it) is at least
    /// `threshold` (a fraction), measured at each element's centre in the
    /// mesh's own space (TB-01..05). No falloff picks nothing.
    #[serde(rename = "pmodel.falloffSelOp")]
    Falloff {
        threshold: f64,
        #[serde(default)]
        falloff: Option<crate::ShapeWeights>,
    },
    /// The edge loops grown from the selection so far (TB-10..20).
    #[serde(rename = "selop.loopConditional.item")]
    ConditionalLoop(crate::meshop_conditional_loop::LoopRules),
    // ---- #494 (spec v1.2; ids Operandi's own, MSS-Q13).
    /// The selection below grown (`steps` > 0) or shrunk (< 0) by that
    /// many rings (MSS-113..116).
    #[serde(rename = "operandi.growShrink.selop")]
    GrowShrink { steps: i32 },
    /// Repeat the pattern from the nearest seed, including ring zero.
    #[serde(rename = "operandi.growPattern.selop")]
    GrowPattern {
        steps: u32,
        offset: i32,
        pattern: String,
    },
    /// The outline of the polygon selection below (MSS-112).
    #[serde(rename = "operandi.boundaryEdges.selop")]
    BoundaryEdges {},
    // ---- Meshops full pass 2026-12-16 (reference ids, MFP-01).
    /// The loops through the selection below (meshop_loop_ring.rs).
    #[serde(rename = "loop.selop.item")]
    Loop {},
    /// The rings (quad strips) through the selection below.
    #[serde(rename = "ring.selop.item")]
    Ring {},
    /// A selection group (MSS-80/81): its own rows, bottom first, folded
    /// by the same rules (MSS-11) into one result, which then blends in
    /// with the group row's own Enable / Invert / Blend / Convert. Groups
    /// nest and share like any selection item; one can't hold itself.
    #[serde(rename = "operandi.group.selop")]
    Group {
        #[serde(default)]
        rows: Vec<crate::meshop_selection_items::SelLink>,
        /// The rows as selection ops, filled in when the group's row is
        /// read for evaluation ([`SelLink::view`](crate::meshop_selection_items::SelLink::view)).
        /// Never saved.
        #[serde(skip)]
        resolved: Vec<SelOp>,
    },
    /// A rule from a kit (`[[selection_op]]`).
    #[serde(rename = "operandi.kit.selop")]
    Kit(KitPick),
}
fn yes() -> bool {
    true
}
impl SelKind {
    /// Select Coplanar Polygons as it is added, with `angle` in degrees.
    pub fn coplanar(angle: f64) -> Self {
        Self::Coplanar {
            angle,
            connect: CoplanarConnect::Edges,
            range: crate::meshops::meshop_coplanar::RANGE,
        }
    }
    /// A new row's Blend Mode (MSS-10 v1.1): Add, so a second row adds to
    /// the first. Provisional, Operandi's own: the ops that answer with a
    /// new selection made from the one below (Symmetric's mirror image,
    /// Conditional Loop's loops, Grow / Shrink's rings, Boundary Edges'
    /// outline, MSS-Q13; Select Loop and Ring, whose measured default is
    /// Override, MFP-01) keep Override, so they still mean what
    /// their labels say; Add would keep the selection below as well.
    pub fn default_blend(&self) -> Blend {
        match self {
            Self::Symmetric { .. }
            | Self::ConditionalLoop(_)
            | Self::GrowShrink { .. }
            | Self::GrowPattern { .. }
            | Self::BoundaryEdges {}
            | Self::Loop {}
            | Self::Ring {} => Blend::Override,
            Self::Kit(pick) => pick.rule().map_or(Blend::Add, |rule| rule.decl().blend()),
            _ => Blend::Add,
        }
    }
    /// The kinds Add Selection offers, with their labels, in menu order.
    pub fn menu() -> Vec<(&'static str, SelKind)> {
        let mut out = Self::menu_stored();
        out.extend(Self::menu_rules());
        out
    }
    /// Every kind `selop.create` makes: the menu's, a new, empty selection
    /// group, and the rules of the kits that are on.
    pub(crate) fn creatable() -> Vec<(Cow<'static, str>, SelKind)> {
        let mut out: Vec<(Cow<'static, str>, SelKind)> = Self::menu()
            .into_iter()
            .map(|(label, kind)| (label.into(), kind))
            .collect();
        out.push((
            GROUP_LABEL.into(),
            SelKind::Group {
                rows: Vec::new(),
                resolved: Vec::new(),
            },
        ));
        out.extend(
            kit_selection_op::on()
                .iter()
                .map(|rule| (rule.decl().label.clone().into(), rule.kind())),
        );
        out
    }
    /// Its type id, as `selop.create type:` takes it: the saved one, or a
    /// kit's rule's own.
    pub(crate) fn type_id(&self) -> Option<String> {
        if let Self::Kit(pick) = self {
            return Some(pick.op.clone());
        }
        let value = serde_json::to_value(self).ok()?;
        value["type"].as_str().map(str::to_owned)
    }
    /// Menu kinds that store or draw their picks (index, range, pattern,
    /// groups, sets, random).
    fn menu_stored() -> Vec<(&'static str, SelKind)> {
        vec![
            (
                "Select by Index",
                SelKind::Index {
                    index: String::new(),
                    made_on: None,
                },
            ),
            (
                "Select by Range",
                SelKind::Range {
                    start: 0,
                    end: 0,
                    step: 1,
                },
            ),
            (
                "Select by Pattern",
                SelKind::Pattern {
                    pattern: "1,0".into(),
                },
            ),
            (
                "Select by Previous Operation",
                SelKind::Previous {
                    source: 0,
                    name: String::new(),
                },
            ),
            (
                "Select by Selection Set",
                SelKind::SelectionSet {
                    name: String::new(),
                },
            ),
            (
                "Select Randomly",
                SelKind::Random {
                    seed: 314159265,
                    probability: 50.0,
                },
            ),
            (
                "Select N Randomly",
                SelKind::RandomCount {
                    seed: 314159265,
                    number: 10,
                    percent: 50.,
                },
            ),
            (
                "Select Non-Adjacent Vertices",
                SelKind::NonAdjacentVertices {
                    number: 0,
                    percent: 10.,
                    seed: 0,
                },
            ),
            (
                "Select Non-Adjacent Polygons",
                SelKind::NonAdjacent {
                    number: 0,
                    percent: 10.,
                    allow_shared_vertex: false,
                    seed: 0,
                },
            ),
            (
                "Select Random Parts",
                SelKind::RandomParts {
                    seed: 314159265,
                    chance: 50.,
                },
            ),
        ]
    }
    /// Menu rule kinds (#19), worked out from the mesh each evaluation.
    fn menu_rules() -> Vec<(&'static str, SelKind)> {
        vec![
            ("Select Triangles", SelKind::VertexCount { min: 3, max: 3 }),
            ("Select Quads", SelKind::VertexCount { min: 4, max: 4 }),
            ("Select N-gons", SelKind::VertexCount { min: 5, max: 0 }),
            (
                "Select Polygons by Vertex Count",
                SelKind::VertexCount { min: 3, max: 4 },
            ),
            (
                "Select Polygons by Area",
                SelKind::Area { min: 0., max: 1. },
            ),
            (
                "Select Edges by Angle",
                SelKind::EdgeAngle {
                    min: 30.,
                    max: 180.,
                    convex: true,
                    concave: true,
                },
            ),
            (
                "Select Edges by Length",
                SelKind::EdgeLength { min: 0., max: 1. },
            ),
            ("Select Border", SelKind::Border {}),
            (
                "Select Edges by UV Seam",
                SelKind::UvSeam {
                    map: "Texture".into(),
                },
            ),
            (
                "Select Vertices by Edge Count",
                SelKind::VertexEdges { min: 5, max: 0 },
            ),
            (
                "Select by Normal",
                SelKind::Normal {
                    x: 0.,
                    y: 1.,
                    z: 0.,
                    min: 0.,
                    max: 45.,
                },
            ),
            (
                "Select by Plane",
                SelKind::Plane {
                    x: 0.,
                    y: 0.,
                    z: 0.,
                    nx: 0.,
                    ny: 1.,
                    nz: 0.,
                    negative: false,
                    include_zero: true,
                },
            ),
            (
                "Select by Distance",
                SelKind::Distance {
                    x: 0.,
                    y: 0.,
                    z: 0.,
                    min: 0.,
                    max: 1.,
                },
            ),
            (
                "Select Symmetric",
                SelKind::Symmetric {
                    x: true,
                    y: false,
                    z: false,
                    tolerance: 0.0001,
                },
            ),
            ("Select Connected", SelKind::Connected {}),
            (
                "Select by Polygon Tag",
                SelKind::PolygonTag {
                    tag: 0,
                    name: "Default".into(),
                },
            ),
            ("Select Coplanar Polygons", SelKind::coplanar(1.)),
            ("Select by Hard Edges", SelKind::HardEdges {}),
            ("Select by Boolean Seam", SelKind::BooleanSeam {}),
            (
                "Select Vertex Map Value",
                SelKind::VertexMapValue {
                    map: "Weight".into(),
                    min: 0.5,
                    max: 1.,
                },
            ),
            (
                "Select by Falloff",
                SelKind::Falloff {
                    threshold: 0.5,
                    falloff: None,
                },
            ),
            (
                "Select Conditional Loop",
                SelKind::ConditionalLoop(Default::default()),
            ),
            ("Grow / Shrink", SelKind::GrowShrink { steps: 0 }),
            (
                "Grow with Pattern",
                SelKind::GrowPattern {
                    steps: 2,
                    offset: 0,
                    pattern: "10".into(),
                },
            ),
            ("Boundary Edges", SelKind::BoundaryEdges {}),
            ("Select Loop", SelKind::Loop {}),
            ("Select Ring", SelKind::Ring {}),
        ]
    }
    pub fn label(&self) -> &str {
        match self {
            Self::Index { .. } => "Select by Index",
            Self::Range { .. } => "Select by Range",
            Self::Pattern { .. } => "Select by Pattern",
            Self::Previous { .. } => "Select by Previous Operation",
            Self::SelectionSet { .. } => "Select by Selection Set",
            Self::Random { .. } => "Select Randomly",
            Self::EdgeAngle { .. } => "Select Edges by Angle",
            Self::Border {} => "Select Border",
            Self::VertexCount { min: 3, max: 3 } => "Select Triangles",
            Self::VertexCount { min: 4, max: 4 } => "Select Quads",
            Self::VertexCount { min: 5, max: 0 } => "Select N-gons",
            Self::VertexCount { .. } => "Select Polygons by Vertex Count",
            Self::Area { .. } => "Select Polygons by Area",
            Self::EdgeLength { .. } => "Select Edges by Length",
            Self::Normal { .. } => "Select by Normal",
            Self::Plane { .. } => "Select by Plane",
            Self::Distance { .. } => "Select by Distance",
            Self::NonAdjacentVertices { .. } => "Select Non-Adjacent Vertices",
            Self::NonAdjacent { .. } => "Select Non-Adjacent Polygons",
            Self::RandomCount { .. } => "Select N Randomly",
            Self::RandomParts { .. } => "Select Random Parts",
            Self::VertexEdges { .. } => "Select Vertices by Edge Count",
            Self::Symmetric { .. } => "Select Symmetric",
            Self::UvSeam { .. } => "Select Edges by UV Seam",
            Self::Connected {} => "Select Connected",
            Self::PolygonTag { .. } => "Select by Polygon Tag",
            Self::Coplanar { .. } => "Select Coplanar Polygons",
            Self::HardEdges {} => "Select by Hard Edges",
            Self::BooleanSeam {} => "Select by Boolean Seam",
            Self::VertexMapValue { .. } => "Select Vertex Map Value",
            Self::Falloff { .. } => "Select by Falloff",
            Self::ConditionalLoop(_) => "Select Conditional Loop",
            Self::GrowShrink { .. } => "Grow / Shrink",
            Self::GrowPattern { .. } => "Grow with Pattern",
            Self::BoundaryEdges {} => "Boundary Edges",
            Self::Loop {} => "Select Loop",
            Self::Ring {} => "Select Ring",
            Self::Group { .. } => GROUP_LABEL,
            Self::Kit(pick) => &pick.label,
        }
    }
}

/// The coordinate system a geometric rule measures (#884).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SelectionSpace {
    Model,
    World,
}

impl SelKind {
    pub fn measures_geometry(&self) -> bool {
        if let Self::Kit(pick) = self {
            return pick.rule().is_some_and(|rule| rule.decl().space);
        }
        matches!(
            self,
            Self::EdgeAngle { .. }
                | Self::Area { .. }
                | Self::EdgeLength { .. }
                | Self::Normal { .. }
                | Self::Plane { .. }
                | Self::Distance { .. }
                | Self::Symmetric { .. }
                | Self::Coplanar { .. }
                | Self::Falloff { .. }
                | Self::ConditionalLoop(_)
        )
    }
}

/// One selection op (MO-51 common settings + its kind).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SelOp {
    pub enable: bool,
    pub invert: bool,
    #[serde(rename = "blendmode")]
    pub blend: Blend,
    /// Convert from (MSS-70): the kind this row picks in, converted to
    /// the op's kind; `None` picks in the op's own kind.
    #[serde(
        default,
        rename = "convertfrom",
        skip_serializing_if = "Option::is_none"
    )]
    pub convert: Option<SelElement>,
    /// Tight Conversion (GitHub #502): when this row's picks change kind,
    /// keep only what the picks fully enclose (see [`Elements::tight`]).
    #[serde(default, rename = "tightconvert", skip_serializing_if = "is_false")]
    pub tight: bool,
    /// Absent for legacy rows, whose measurements used unchanged input points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub space: Option<SelectionSpace>,
    #[serde(flatten)]
    pub kind: SelKind,
}
fn is_false(b: &bool) -> bool {
    !*b
}
/// A selection group's name in the Add browser and on new items.
pub const GROUP_LABEL: &str = "Selection Group";

impl SelOp {
    /// A new row of `kind` with the default settings (MSS-10 v1.1: on,
    /// not inverted, [`SelKind::default_blend`]).
    pub fn new(kind: SelKind) -> Self {
        Self {
            enable: true,
            invert: false,
            blend: kind.default_blend(),
            convert: None,
            tight: false,
            space: kind.measures_geometry().then_some(SelectionSpace::Model),
            kind,
        }
    }
}

fn truthy(word: &str) -> Option<bool> {
    match word.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" => Some(true),
        "0" | "false" | "no" => Some(false),
        _ => None,
    }
}

/// A mesh's elements as one kind sees them: the edge list and which edge
/// numbers each polygon uses, worked out once per resolve.
#[derive(Clone)]
struct Elements<'a> {
    mesh: &'a Mesh,
    element: SelElement,
    edges: std::rc::Rc<Vec<(u32, u32)>>,
    edge_at: std::rc::Rc<std::collections::HashMap<(u32, u32), u32>>,
    /// Tight Conversion (GitHub #502, MSS-111, Operandi's own, Jason
    /// 2026-12-05): picked polygons give only the edges two picked
    /// polygons share (the same as Convert then Boundary Edges Subtract)
    /// and the points all of whose edges are such edges. Every other
    /// conversion is already "all parts" or has no outline to drop.
    tight: bool,
}
impl<'a> Elements<'a> {
    fn new(mesh: &'a Mesh, element: SelElement) -> Self {
        let edges = mesh.edges();
        let edge_at = edges
            .iter()
            .enumerate()
            .map(|(i, &e)| (e, i as u32))
            .collect();
        Self {
            mesh,
            element,
            edges: std::rc::Rc::new(edges),
            edge_at: std::rc::Rc::new(edge_at),
            tight: false,
        }
    }
    /// The same elements, converting tightly or not (shares the edge
    /// tables).
    fn with_tight(&self, tight: bool) -> Self {
        Self {
            tight,
            ..self.clone()
        }
    }
    fn count(&self) -> usize {
        match self.element {
            SelElement::Polygon => self.mesh.faces.len(),
            SelElement::Edge => self.edges.len(),
            SelElement::Point => self.mesh.vertices.len(),
        }
    }
    fn face_edges(&self, f: usize) -> impl Iterator<Item = u32> + '_ {
        self.mesh
            .element_spans(f)
            .filter_map(|(a, b)| self.edge_at.get(&(a.min(b), a.max(b))).copied())
    }
    /// Picked polygons as this kind.
    fn of_polygons(&self, faces: &[bool]) -> Vec<bool> {
        if self.tight && self.element != SelElement::Polygon {
            return self.inside_polygons(faces);
        }
        let mut out = vec![false; self.count()];
        for (f, _) in faces.iter().enumerate().filter(|(_, p)| **p) {
            match self.element {
                SelElement::Polygon => out[f] = true,
                SelElement::Edge => self.face_edges(f).for_each(|e| out[e as usize] = true),
                SelElement::Point => {
                    for &v in &self.mesh.faces[f].vertices {
                        out[v as usize] = true;
                    }
                }
            }
        }
        out
    }
    /// Tight polygons to edges or points (#502, MSS-111): an edge counts
    /// when two or more picked polygons share it, so the region's outline
    /// (edges with one picked polygon, MSS-112) and the mesh's border drop
    /// out; a point counts when every edge from it counts.
    fn inside_polygons(&self, faces: &[bool]) -> Vec<bool> {
        let mut picked_on = vec![0u32; self.edges.len()];
        for (f, _) in faces.iter().enumerate().filter(|(_, p)| **p) {
            for e in self.face_edges(f) {
                picked_on[e as usize] += 1;
            }
        }
        let inside: Vec<bool> = picked_on.iter().map(|&n| n >= 2).collect();
        if self.element == SelElement::Edge {
            return inside;
        }
        // A point is inside when it has edges and every one is inside.
        let mut has_edge = vec![false; self.mesh.vertices.len()];
        let mut all_inside = vec![true; self.mesh.vertices.len()];
        for (e, &(a, b)) in self.edges.iter().enumerate() {
            for v in [a as usize, b as usize] {
                has_edge[v] = true;
                all_inside[v] &= inside[e];
            }
        }
        has_edge
            .iter()
            .zip(all_inside)
            .map(|(&h, i)| h && i)
            .collect()
    }
    /// `picked`, elements of `from`'s kind, as this kind (MSS-70), by the
    /// rules selection ops already use.
    fn converted(&self, from: &Elements, picked: &[bool]) -> Vec<bool> {
        match from.element {
            SelElement::Polygon => self.of_polygons(picked),
            SelElement::Edge => self.of_edges(picked),
            SelElement::Point => self.of_points(picked),
        }
    }
    /// Picked edges (numbered as `edges`) as this kind.
    fn of_edges(&self, picked: &[bool]) -> Vec<bool> {
        match self.element {
            SelElement::Edge => picked.to_vec(),
            SelElement::Point => {
                let mut out = vec![false; self.count()];
                for (i, _) in picked.iter().enumerate().filter(|(_, p)| **p) {
                    let (a, b) = self.edges[i];
                    out[a as usize] = true;
                    out[b as usize] = true;
                }
                out
            }
            // MSS-110: a polygon whose edges are all picked.
            SelElement::Polygon => (0..self.mesh.faces.len())
                .map(|f| {
                    let mut edges = self.face_edges(f).peekable();
                    edges.peek().is_some() && edges.all(|e| picked[e as usize])
                })
                .collect(),
        }
    }
    fn polygon_set(&self, set: &std::collections::BTreeSet<u32>) -> Vec<bool> {
        let mut faces = vec![false; self.mesh.faces.len()];
        for &f in set {
            if let Some(o) = faces.get_mut(f as usize) {
                *o = true;
            }
        }
        self.of_polygons(&faces)
    }
    /// Picked points as this kind: an edge or polygon when all its points
    /// are picked.
    fn of_points(&self, picked: &[bool]) -> Vec<bool> {
        match self.element {
            SelElement::Point => picked.to_vec(),
            SelElement::Edge => self
                .edges
                .iter()
                .map(|&(a, b)| picked[a as usize] && picked[b as usize])
                .collect(),
            SelElement::Polygon => self
                .mesh
                .faces
                .iter()
                .map(|f| !f.vertices.is_empty() && f.vertices.iter().all(|&v| picked[v as usize]))
                .collect(),
        }
    }
    /// Each element's centre: a polygon's average point, an edge's middle,
    /// a point itself.
    fn centres(&self) -> Vec<glam::DVec3> {
        let p = &self.mesh.vertices;
        match self.element {
            SelElement::Point => p.to_vec(),
            SelElement::Edge => self
                .edges
                .iter()
                .map(|&(a, b)| (p[a as usize] + p[b as usize]) * 0.5)
                .collect(),
            SelElement::Polygon => self
                .mesh
                .faces
                .iter()
                .map(|f| {
                    f.vertices
                        .iter()
                        .map(|&v| p[v as usize])
                        .sum::<glam::DVec3>()
                        / f.vertices.len().max(1) as f64
                })
                .collect(),
        }
    }
    /// Each element's normal (unit, or zero where it has none).
    fn normals(&self) -> Vec<glam::DVec3> {
        let mesh = self.mesh;
        let faces: Vec<glam::DVec3> = (0..mesh.faces.len()).map(|f| mesh.normal(f)).collect();
        if self.element == SelElement::Polygon {
            return faces;
        }
        let mut points = vec![glam::DVec3::ZERO; mesh.vertices.len()];
        for (f, face) in mesh.faces.iter().enumerate() {
            for &v in &face.vertices {
                points[v as usize] += faces[f];
            }
        }
        let points: Vec<glam::DVec3> = points.iter().map(|n| n.normalize_or_zero()).collect();
        match self.element {
            SelElement::Point => points,
            _ => self
                .edges
                .iter()
                .map(|&(a, b)| (points[a as usize] + points[b as usize]).normalize_or_zero())
                .collect(),
        }
    }
    /// Each polygon's part: polygons joined through shared points.
    fn parts(&self) -> (Vec<u32>, u32) {
        let mesh = self.mesh;
        let mut parent: Vec<u32> = (0..mesh.vertices.len() as u32).collect();
        fn find(parent: &mut [u32], mut i: u32) -> u32 {
            while parent[i as usize] != i {
                parent[i as usize] = parent[parent[i as usize] as usize];
                i = parent[i as usize];
            }
            i
        }
        for f in mesh.faces.iter() {
            for w in f.vertices.windows(2) {
                let (a, b) = (find(&mut parent, w[0]), find(&mut parent, w[1]));
                parent[a.max(b) as usize] = a.min(b);
            }
        }
        let mut ids = std::collections::HashMap::new();
        let part: Vec<u32> = mesh
            .faces
            .iter()
            .map(|f| {
                let root = f
                    .vertices
                    .first()
                    .map_or(u32::MAX, |&v| find(&mut parent, v));
                let next = ids.len() as u32;
                *ids.entry(root).or_insert(next)
            })
            .collect();
        (part, ids.len() as u32)
    }
    /// The polygons `picked` (of this kind) touches: the polygons
    /// themselves, or those using a picked edge or point.
    fn touched_polygons(&self, picked: &[bool]) -> Vec<bool> {
        let mesh = self.mesh;
        match self.element {
            SelElement::Polygon => picked.to_vec(),
            SelElement::Edge => (0..mesh.faces.len())
                .map(|f| self.face_edges(f).any(|e| picked[e as usize]))
                .collect(),
            SelElement::Point => mesh
                .faces
                .iter()
                .map(|f| f.vertices.iter().any(|&v| picked[v as usize]))
                .collect(),
        }
    }
    /// Each edge's polygons (one for a border edge).
    fn edge_faces(&self) -> Vec<Vec<u32>> {
        let mut out = vec![Vec::new(); self.edges.len()];
        for f in 0..self.mesh.faces.len() {
            for e in self.face_edges(f) {
                out[e as usize].push(f as u32);
            }
        }
        out
    }
}

/// What a kit's rule picks. A rule that works in another kind gets the
/// selection so far and hands its answer over as Convert From does
/// (MSS-70).
fn kit_picks(pick: &KitPick, el: &Elements, below: &[bool], ask: bool) -> Result<Vec<bool>> {
    let picks = |el: &Elements, below: &[bool]| -> Result<Vec<bool>> {
        let mut out = vec![false; el.count()];
        for n in pick.picks(el.mesh, el.element, &numbers(below), ask)? {
            out[n as usize] = true;
        }
        Ok(out)
    };
    match pick.element().filter(|&own| own != el.element) {
        None => picks(el, below),
        Some(own) => {
            let own = Elements::new(el.mesh, own);
            let below = own.converted(&el.with_tight(false), below);
            Ok(el.converted(&own, &picks(&own, &below)?))
        }
    }
}

/// The places that are picked.
fn numbers(picked: &[bool]) -> Vec<u32> {
    let all = (0..).zip(picked);
    all.filter(|(_, on)| **on).map(|(n, _)| n).collect()
}

/// `v` in `min..=max`; a Maximum below the Minimum is ignored.
fn within(v: f64, min: f64, max: f64) -> bool {
    v >= min - 1e-9 && (max < min || v <= max + 1e-9)
}
fn finite(values: &[f64], what: &str) -> Result<()> {
    if values.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(format!("{what} needs finite values"))
    }
}

impl SelOp {
    /// The elements of `mesh` this op picks, before Invert and Blend;
    /// `below` is the selection so far (Symmetric mirrors it).
    fn picks(&self, el: &Elements, below: &[bool], space: &MeasureSpace) -> Result<Vec<bool>> {
        match &self.kind {
            SelKind::Index { .. }
            | SelKind::Range { .. }
            | SelKind::Pattern { .. }
            | SelKind::Previous { .. }
            | SelKind::SelectionSet { .. }
            | SelKind::Random { .. }
            | SelKind::NonAdjacentVertices { .. }
            | SelKind::NonAdjacent { .. }
            | SelKind::RandomCount { .. }
            | SelKind::RandomParts { .. } => self.set_picks(el),
            SelKind::EdgeAngle { .. }
            | SelKind::Border { .. }
            | SelKind::VertexCount { .. }
            | SelKind::Area { .. }
            | SelKind::EdgeLength { .. }
            | SelKind::Normal { .. }
            | SelKind::Plane { .. }
            | SelKind::Distance { .. } => self.measure_picks(el),
            SelKind::VertexEdges { .. }
            | SelKind::Symmetric { .. }
            | SelKind::UvSeam { .. }
            | SelKind::Connected { .. }
            | SelKind::Coplanar { .. }
            | SelKind::HardEdges { .. }
            | SelKind::BooleanSeam { .. } => self.shape_picks(el, below),
            SelKind::PolygonTag { .. }
            | SelKind::VertexMapValue { .. }
            | SelKind::Falloff { .. }
            | SelKind::ConditionalLoop(_) => self.tagged_picks(el, below),
            // MSS-112..116: they reshape the selection below.
            SelKind::GrowShrink { steps } => Ok(crate::meshops::meshop_grow_shrink::grow_shrink(
                el.mesh, el.element, &el.edges, below, *steps,
            )),
            SelKind::GrowPattern {
                steps,
                offset,
                pattern,
            } => Ok(crate::meshops::meshop_grow_shrink::grow_by_pattern(
                el.mesh,
                el.element,
                &el.edges,
                below,
                (*steps, *offset, pattern),
            )),
            SelKind::BoundaryEdges {} => Ok(crate::meshops::meshop_grow_shrink::boundary_edges(
                el.mesh,
                el.element,
                &el.edges,
                &el.edge_at,
                below,
            )),
            SelKind::Loop {} => Ok(crate::meshops::meshop_loop_ring::loops(
                el.mesh, el.element, &el.edges, below,
            )),
            SelKind::Ring {} => Ok(crate::meshops::meshop_loop_ring::rings(
                el.mesh, el.element, &el.edges, below,
            )),
            // MSS-80: the group's rows fold into one result.
            SelKind::Group { resolved, .. } => fold(resolved, el, space),
            SelKind::Kit(pick) => kit_picks(pick, el, below, space.ask),
        }
    }

    /// Select Non-Adjacent Polygons' picks.
    fn non_adjacent_picks(&self, el: &Elements) -> Result<Vec<bool>> {
        let mut faces = vec![false; el.mesh.faces.len()];
        if let SelKind::NonAdjacent {
            number,
            percent,
            allow_shared_vertex,
            seed,
        } = &self.kind
        {
            let options = crate::non_adjacent_selection::NonAdjacentOptions {
                number: *number,
                percentage: *percent,
                allow_shared_vertex: *allow_shared_vertex,
                seed: *seed,
            };
            for face in crate::non_adjacent_selection::select(el.mesh, options)? {
                faces[face as usize] = true;
            }
        }
        Ok(el.of_polygons(&faces))
    }

    /// Select Non-Adjacent Vertices' picks.
    fn non_adjacent_vertex_picks(&self, el: &Elements) -> Result<Vec<bool>> {
        let mut points = vec![false; el.mesh.vertices.len()];
        if let SelKind::NonAdjacentVertices {
            number,
            percent,
            seed,
        } = &self.kind
        {
            let options = crate::non_adjacent_vertices::NonAdjacentVertexOptions {
                number: *number,
                percentage: *percent,
                seed: *seed,
            };
            for vertex in crate::non_adjacent_vertices::select(el.mesh, options)? {
                points[vertex as usize] = true;
            }
        }
        Ok(el.of_points(&points))
    }

    /// The kinds that pick by number, set or chance.
    fn set_picks(&self, el: &Elements) -> Result<Vec<bool>> {
        let mesh = el.mesh;
        let n = el.count();
        let what = el.element.plural();
        let mut out = vec![false; n];
        match &self.kind {
            SelKind::Index { index, .. } => {
                let s = crate::mesh_stack::SelectByIndex::parse(index)?;
                if let Some(&bad) = s.polygons.iter().find(|&&f| f as usize >= n) {
                    return Err(format!(
                        "Select by Index names number {bad}, but the mesh below has {n} {what}"
                    ));
                }
                for f in s.polygons {
                    out[f as usize] = true;
                }
            }
            SelKind::Range { start, end, step } => {
                if *step == 0 {
                    return Err("Select by Range needs a Step of at least 1".into());
                }
                if n > 0 {
                    let end = if *end == 0 {
                        n - 1
                    } else {
                        (*end as usize).min(n - 1)
                    };
                    let mut i = *start as usize;
                    while i <= end {
                        out[i] = true;
                        i += *step as usize;
                    }
                }
            }
            SelKind::Pattern { pattern } => {
                let bits: Vec<bool> = pattern
                    .split(',')
                    .filter(|w| !w.trim().is_empty())
                    .map(|w| {
                        truthy(w).ok_or_else(|| {
                            format!(
                                "Select by Pattern: “{}” isn't 1/0, True/False or Yes/No",
                                w.trim()
                            )
                        })
                    })
                    .collect::<Result<_>>()?;
                if !bits.is_empty() {
                    for (i, o) in out.iter_mut().enumerate() {
                        *o = bits[i % bits.len()];
                    }
                }
            }
            SelKind::Previous { source, name } => {
                // PG-04: an unknown or empty name selects nothing.
                if let Some(set) = mesh.attributes.polygon_sets.get(&group_set(*source, name)) {
                    out = el.polygon_set(set);
                }
            }
            SelKind::SelectionSet { name } => {
                // The set of this kind, else a polygon set of that name.
                match el.element {
                    SelElement::Edge if mesh.attributes.edge_sets.contains_key(name) => {
                        for e in &mesh.attributes.edge_sets[name] {
                            if let Some(&i) = el.edge_at.get(&(e.0.min(e.1), e.0.max(e.1))) {
                                out[i as usize] = true;
                            }
                        }
                    }
                    SelElement::Point if mesh.attributes.vertex_sets.contains_key(name) => {
                        for &v in &mesh.attributes.vertex_sets[name] {
                            if let Some(o) = out.get_mut(v as usize) {
                                *o = true;
                            }
                        }
                    }
                    _ => {
                        if let Some(set) = mesh.attributes.polygon_sets.get(name) {
                            out = el.polygon_set(set);
                        } else if el.element == SelElement::Polygon
                            && (mesh.attributes.edge_sets.contains_key(name)
                                || mesh.attributes.vertex_sets.contains_key(name))
                        {
                            return Err(format!(
                                "Select by Selection Set: “{name}” is an edge or point set. \
                                 This selection needs polygons. Choose a polygon set or use Convert From."
                            ));
                        }
                    }
                }
            }
            SelKind::Random { seed, probability } => {
                // Each element's draw comes from the seed and its own index
                // (SplitMix64), not from a library generator, so a saved
                // scene picks the same elements on every version and a
                // pick doesn't depend on the ones before it.
                let p = f64::from(*probability) / 100.0;
                for (i, o) in out.iter_mut().enumerate() {
                    let key = (u64::from(*seed) << 32) | i as u64;
                    *o = crate::vertex_map_texture::random01(key) < p;
                }
            }
            SelKind::NonAdjacentVertices { .. } => out = self.non_adjacent_vertex_picks(el)?,
            SelKind::NonAdjacent { .. } => out = self.non_adjacent_picks(el)?,
            SelKind::RandomCount {
                seed,
                number,
                percent,
            } => {
                finite(&[*percent], "Select N Randomly")?;
                let k = if *number > 0 {
                    (*number as usize).min(n)
                } else {
                    ((percent.clamp(0., 100.) / 100.) * n as f64).round() as usize
                };
                // Each element draws a key from the seed and its index;
                // the k lowest are picked (same on every version).
                let mut order: Vec<(f64, usize)> = (0..n)
                    .map(|i| {
                        let key = (u64::from(*seed) << 32) | i as u64;
                        (crate::vertex_map_texture::random01(key), i)
                    })
                    .collect();
                order.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                for &(_, i) in order.iter().take(k) {
                    out[i] = true;
                }
            }
            SelKind::RandomParts { seed, chance } => {
                finite(&[*chance], "Select Random Parts")?;
                let (part, count) = el.parts();
                let p = chance.clamp(0., 100.) / 100.;
                let chosen: Vec<bool> = (0..count)
                    .map(|i| {
                        let key = (u64::from(*seed) << 32) | u64::from(i);
                        crate::vertex_map_texture::random01(key) < p
                    })
                    .collect();
                let faces: Vec<bool> = part
                    .iter()
                    .map(|&i| chosen.get(i as usize).copied().unwrap_or(false))
                    .collect();
                out = el.of_polygons(&faces);
            }
            _ => {}
        }
        Ok(out)
    }

    /// The rule kinds that measure angles, sizes, directions and places.
    fn measure_picks(&self, el: &Elements) -> Result<Vec<bool>> {
        let mesh = el.mesh;
        let n = el.count();
        let mut out = vec![false; n];
        match &self.kind {
            SelKind::EdgeAngle {
                min,
                max,
                convex,
                concave,
            } => {
                finite(&[*min, *max], "Select Edges by Angle")?;
                let normals: Vec<glam::DVec3> =
                    (0..mesh.faces.len()).map(|f| mesh.normal(f)).collect();
                let picked: Vec<bool> = el
                    .edge_faces()
                    .iter()
                    .enumerate()
                    .map(|(e, faces)| {
                        // The angle between the two polygons' facings:
                        // 0 flat, 90 a right-angle corner.
                        let [a, b] = faces[..] else {
                            return false;
                        };
                        let (na, nb) = (normals[a as usize], normals[b as usize]);
                        if na == glam::DVec3::ZERO || nb == glam::DVec3::ZERO {
                            return false;
                        }
                        let angle = na.dot(nb).clamp(-1., 1.).acos().to_degrees();
                        if !within(angle, *min, *max) {
                            return false;
                        }
                        // Convex ("outy"): the other polygon's far points
                        // lie behind the first one's plane.
                        let (p, q) = el.edges[e];
                        let on_a = mesh.vertices[p as usize];
                        let far = mesh.faces[b as usize]
                            .vertices
                            .iter()
                            .find(|&&v| v != p && v != q)
                            .map(|&v| mesh.vertices[v as usize]);
                        let outy = far.is_none_or(|f| (f - on_a).dot(na) <= 0.);
                        if outy { *convex } else { *concave }
                    })
                    .collect();
                out = el.of_edges(&picked);
            }
            SelKind::Border {} => {
                let picked: Vec<bool> = el.edge_faces().iter().map(|f| f.len() == 1).collect();
                out = el.of_edges(&picked);
            }
            SelKind::VertexCount { min, max } => {
                let faces: Vec<bool> = (0..mesh.faces.len())
                    .map(|f| {
                        let k = mesh.faces[f].vertices.len() as u32;
                        !mesh.is_polyline(f) && k >= *min && (*max < *min || k <= *max)
                    })
                    .collect();
                out = el.of_polygons(&faces);
            }
            SelKind::Area { min, max } => {
                finite(&[*min, *max], "Select Polygons by Area")?;
                let faces: Vec<bool> = mesh
                    .faces
                    .iter()
                    .map(|f| {
                        let p = |i: usize| mesh.vertices[f.vertices[i] as usize];
                        let n = f.vertices.len();
                        let twice: glam::DVec3 = (0..n).map(|i| p(i).cross(p((i + 1) % n))).sum();
                        // The side of a square of the same area.
                        within((twice.length() * 0.5).sqrt(), *min, *max)
                    })
                    .collect();
                out = el.of_polygons(&faces);
            }
            SelKind::EdgeLength { min, max } => {
                finite(&[*min, *max], "Select Edges by Length")?;
                let picked: Vec<bool> = el
                    .edges
                    .iter()
                    .map(|&(a, b)| {
                        let d = mesh.vertices[a as usize].distance(mesh.vertices[b as usize]);
                        within(d, *min, *max)
                    })
                    .collect();
                out = el.of_edges(&picked);
            }
            SelKind::Normal { x, y, z, min, max } => {
                let dir = glam::DVec3::new(*x, *y, *z);
                finite(&[*x, *y, *z, *min, *max], "Select by Normal")?;
                if dir == glam::DVec3::ZERO {
                    return Err("Select by Normal needs a direction".into());
                }
                let dir = dir.normalize();
                out = el
                    .normals()
                    .iter()
                    .map(|n| {
                        *n != glam::DVec3::ZERO
                            && within(n.dot(dir).clamp(-1., 1.).acos().to_degrees(), *min, *max)
                    })
                    .collect();
            }
            SelKind::Plane {
                x,
                y,
                z,
                nx,
                ny,
                nz,
                negative,
                include_zero,
            } => {
                finite(&[*x, *y, *z, *nx, *ny, *nz], "Select by Plane")?;
                let (at, n) = (
                    glam::DVec3::new(*x, *y, *z),
                    glam::DVec3::new(*nx, *ny, *nz),
                );
                if n == glam::DVec3::ZERO {
                    return Err("Select by Plane needs a normal".into());
                }
                let n = n.normalize();
                out = el
                    .centres()
                    .iter()
                    .map(|c| {
                        let d = (*c - at).dot(n);
                        if d.abs() <= 1e-9 {
                            *include_zero
                        } else {
                            (d < 0.) == *negative
                        }
                    })
                    .collect();
            }
            SelKind::Distance { x, y, z, min, max } => {
                finite(&[*x, *y, *z, *min, *max], "Select by Distance")?;
                let from = glam::DVec3::new(*x, *y, *z);
                out = el
                    .centres()
                    .iter()
                    .map(|c| within(c.distance(from), *min, *max))
                    .collect();
            }
            _ => {}
        }
        Ok(out)
    }

    /// The rule kinds that follow the mesh's shape.
    fn shape_picks(&self, el: &Elements, below: &[bool]) -> Result<Vec<bool>> {
        let mesh = el.mesh;
        let n = el.count();
        let mut out = vec![false; n];
        match &self.kind {
            SelKind::VertexEdges { min, max } => {
                let mut degree = vec![0u32; mesh.vertices.len()];
                for &(a, b) in el.edges.iter() {
                    degree[a as usize] += 1;
                    degree[b as usize] += 1;
                }
                let points: Vec<bool> = degree
                    .iter()
                    .map(|&d| d > 0 && d >= *min && (*max < *min || d <= *max))
                    .collect();
                out = el.of_points(&points);
            }
            SelKind::Symmetric { x, y, z, tolerance } => {
                finite(&[*tolerance], "Select Symmetric")?;
                let flip = glam::DVec3::new(
                    if *x { -1. } else { 1. },
                    if *y { -1. } else { 1. },
                    if *z { -1. } else { 1. },
                );
                let tol = tolerance.max(1e-12);
                let centres = el.centres();
                // Elements by their centre, on a grid of tolerance-sized
                // cells; a mirrored centre looks in its cell and the 26
                // around it.
                let cell = |c: glam::DVec3| (c / tol).floor().as_i64vec3();
                let mut grid: std::collections::HashMap<glam::I64Vec3, Vec<usize>> =
                    std::collections::HashMap::new();
                for (i, c) in centres.iter().enumerate() {
                    grid.entry(cell(*c)).or_default().push(i);
                }
                for (i, _) in below.iter().enumerate().filter(|(_, b)| **b) {
                    let m = centres[i] * flip;
                    let home = cell(m);
                    for dx in -1..=1 {
                        for dy in -1..=1 {
                            for dz in -1..=1 {
                                let key = home + glam::I64Vec3::new(dx, dy, dz);
                                for &j in grid.get(&key).into_iter().flatten() {
                                    if centres[j].distance(m) <= tol {
                                        out[j] = true;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            SelKind::UvSeam { map } => {
                let Some(uvs) = mesh.uv_maps.get(map.as_str()) else {
                    return Err(format!(
                        "Select Edges by UV Seam: the mesh has no UV map “{map}”"
                    ));
                };
                let uv_of = |f: u32, v: u32| -> Option<glam::DVec2> {
                    let face = &mesh.faces[f as usize];
                    let corner = face.vertices.iter().position(|&w| w == v)?;
                    uvs.get(f as usize)?.get(corner).copied().flatten()
                };
                let picked: Vec<bool> = el
                    .edge_faces()
                    .iter()
                    .enumerate()
                    .map(|(e, faces)| {
                        let [a, b] = faces[..] else {
                            return false;
                        };
                        let (p, q) = el.edges[e];
                        let differs = |v: u32| match (uv_of(a, v), uv_of(b, v)) {
                            (Some(x), Some(y)) => x.distance(y) > 1e-9,
                            _ => false,
                        };
                        differs(p) || differs(q)
                    })
                    .collect();
                out = el.of_edges(&picked);
            }
            SelKind::Connected {} => {
                let (part, parts) = el.parts();
                let mut hit = vec![false; parts as usize];
                for (f, &t) in el.touched_polygons(below).iter().enumerate() {
                    if t {
                        hit[part[f] as usize] = true;
                    }
                }
                let faces: Vec<bool> = part.iter().map(|&p| hit[p as usize]).collect();
                out = el.of_polygons(&faces);
            }
            SelKind::Coplanar {
                angle,
                connect,
                range,
            } => {
                finite(&[*angle, *range], "Select Coplanar Polygons")?;
                let limit = angle.max(0.).to_radians() + 1e-9;
                if !connect.is_edges() {
                    let starts = el.touched_polygons(below);
                    let faces = crate::meshops::meshop_coplanar::picks(
                        mesh, &starts, limit, *connect, *range,
                    );
                    return Ok(el.of_polygons(&faces));
                }
                out = el.of_polygons(&coplanar_edge_walk(el, below, limit));
            }
            SelKind::HardEdges {} => {
                let hard = crate::vertex_normals::hard_edges(mesh);
                let picked: Vec<bool> = el.edges.iter().map(|e| hard.contains(e)).collect();
                out = el.of_edges(&picked);
            }
            SelKind::BooleanSeam {} => {
                let seam = crate::slicing::boolean_seam::boolean_seam(mesh);
                let picked: Vec<bool> = (el.edges.iter())
                    .map(|e| seam.is_some_and(|seam| seam.contains(e)))
                    .collect();
                out = el.of_edges(&picked);
            }
            _ => {}
        }
        Ok(out)
    }

    /// The rule kinds that read tags, maps, a falloff or loop rules.
    fn tagged_picks(&self, el: &Elements, below: &[bool]) -> Result<Vec<bool>> {
        let mesh = el.mesh;
        let n = el.count();
        let mut out = vec![false; n];
        match &self.kind {
            SelKind::PolygonTag { tag, name } => {
                let faces: Vec<bool> = match tag {
                    0 => mesh.faces.iter().map(|f| f.material == *name).collect(),
                    1 => mesh
                        .faces
                        .iter()
                        .map(|f| f.part.as_deref() == Some(name.as_str()))
                        .collect(),
                    _ => {
                        return Err(
                            "Select by Polygon Tag: Tag must be 0 (Material) or 1 (Part)".into(),
                        );
                    }
                };
                out = el.of_polygons(&faces);
            }
            SelKind::VertexMapValue { map, min, max } => {
                finite(&[*min, *max], "Select Vertex Map Value")?;
                if let Some(values) = mesh.attributes.point_weights.get(map) {
                    let used = mesh.used_points();
                    let points: Vec<bool> = (0..mesh.vertices.len())
                        .map(|v| {
                            used[v]
                                && within(
                                    values.get(&(v as u32)).copied().unwrap_or(0.),
                                    *min,
                                    *max,
                                )
                        })
                        .collect();
                    out = el.of_points(&points);
                }
            }
            SelKind::Falloff { threshold, falloff } => {
                finite(&[*threshold], "Select by Falloff")?;
                // TB-03: no falloff picks nothing.
                if let Some(w) = falloff {
                    w.validate()?;
                    let weight = w.weigher(glam::DMat4::IDENTITY);
                    let used = (el.element == SelElement::Point).then(|| mesh.used_points());
                    out = el
                        .centres()
                        .iter()
                        .enumerate()
                        .map(|(i, c)| {
                            used.as_ref().is_none_or(|u| u[i]) && weight(*c) >= *threshold - 1e-9
                        })
                        .collect();
                }
            }
            SelKind::ConditionalLoop(rules) => {
                // TB-10: the seeds are the selection so far, as edges.
                let seeds: Vec<bool> = match el.element {
                    SelElement::Edge => below.to_vec(),
                    SelElement::Polygon => {
                        let mut s = vec![false; el.edges.len()];
                        for (f, _) in below.iter().enumerate().filter(|(_, b)| **b) {
                            el.face_edges(f).for_each(|e| s[e as usize] = true);
                        }
                        s
                    }
                    SelElement::Point => el
                        .edges
                        .iter()
                        .map(|&(a, b)| below[a as usize] && below[b as usize])
                        .collect(),
                };
                let loops = crate::meshop_conditional_loop::grow(rules, mesh, &el.edges, &seeds);
                out = el.of_edges(&loops);
            }
            _ => {}
        }
        Ok(out)
    }
}

impl SelOp {
    /// MSS-13: a Select by Index with no numbers (after Clear, or text
    /// that doesn't read) acts as if it weren't there.
    fn is_empty_index(&self) -> bool {
        matches!(&self.kind, SelKind::Index { index, .. }
            if crate::mesh_stack::SelectByIndex::parse(index).map_or(true, |s| s.polygons.is_empty()))
    }
    /// Whether this row takes part: on, not an empty Select by Index, and
    /// not a group with no row that counts (MSS-82).
    pub fn counts(&self) -> bool {
        let filled = match &self.kind {
            SelKind::Group { resolved, .. } => resolved.iter().any(SelOp::counts),
            _ => !self.is_empty_index(),
        };
        self.enable && filled
    }
}

/// `picked` (the polygons `rows` picked) in the order the Select by Index
/// rows name them, then the rest by number (BMO-06).
pub(crate) fn in_pick_order(rows: &[SelOp], picked: Vec<u32>) -> Vec<u32> {
    fn take(rows: &[SelOp], left: &mut std::collections::BTreeSet<u32>, out: &mut Vec<u32>) {
        for row in rows.iter().filter(|r| r.counts() && !r.invert) {
            match &row.kind {
                SelKind::Group { resolved, .. } => take(resolved, left, out),
                SelKind::Index { index, .. }
                    if row.convert.is_none_or(|c| c == SelElement::Polygon) =>
                {
                    let named = crate::mesh_stack::SelectByIndex::parse_in_order(index);
                    out.extend(
                        named
                            .unwrap_or_default()
                            .into_iter()
                            .filter(|n| left.remove(n)),
                    );
                }
                _ => {}
            }
        }
    }
    let mut left = picked.into_iter().collect();
    let mut out = Vec::new();
    take(rows, &mut left, &mut out);
    out.extend(left);
    out
}

/// A Select by Index row without its numbers at or past `count`, when it
/// has any (MSS-44); `None` for every other row.
fn within_count(s: &SelOp, count: usize) -> Option<SelOp> {
    let SelKind::Index { index, made_on } = &s.kind else {
        return None;
    };
    let parsed = crate::mesh_stack::SelectByIndex::parse(index).ok()?;
    if parsed.polygons.iter().all(|&n| (n as usize) < count) {
        return None;
    }
    let kept = crate::mesh_stack::SelectByIndex {
        polygons: parsed
            .polygons
            .into_iter()
            .filter(|&n| (n as usize) < count)
            .collect(),
        made_on: None,
    };
    Some(SelOp {
        kind: SelKind::Index {
            index: kept.text(),
            made_on: *made_on,
        },
        ..s.clone()
    })
}

/// The first Select by Index number at or past the end of `mesh`'s
/// `element`s among the rows that count, with that count (MSS-44).
pub(crate) fn index_past_end(
    rows: &[SelOp],
    mesh: &Mesh,
    element: SelElement,
) -> Option<(u32, usize)> {
    rows.iter()
        .filter(|r| r.counts())
        .filter_map(|r| match &r.kind {
            SelKind::Index { index, .. } => {
                // A converted row numbers its own kind (MSS-70).
                let count = r.convert.unwrap_or(element).count(mesh);
                let s = crate::mesh_stack::SelectByIndex::parse(index).ok()?;
                s.polygons
                    .into_iter()
                    .find(|&n| n as usize >= count)
                    .map(|n| (n, count))
            }
            _ => None,
        })
        .next()
}

/// An op's Selection input, resolved on `mesh` (MSS-10..15): `rows` are
/// its selection rows bottom first, each an item's kind with the row's
/// own Enable / Invert / Blend Mode (MSS-14).
///
/// - No row that counts (none, all off, or only empty Select by Index):
///   `None`, the whole mesh (MSS-12, MSS-13).
/// - Otherwise the rows fold from an empty set, bottom first: each row's
///   picks, then Invert, then its Blend Mode with the result so far
///   (MSS-11). A result with nothing in it is nothing (MSS-15), never the
///   whole mesh.
pub fn resolve(rows: &[SelOp], mesh: &Mesh, element: SelElement) -> Result<Option<Vec<u32>>> {
    resolve_in(rows, mesh, element, glam::DMat4::IDENTITY)
}

pub(crate) fn resolve_in(
    rows: &[SelOp],
    mesh: &Mesh,
    element: SelElement,
    world: glam::DMat4,
) -> Result<Option<Vec<u32>>> {
    resolve_asking(rows, mesh, element, world, true)
}

/// [`resolve_in`] while the window draws: a kit isn't asked and waited for,
/// only an answer it gave when the stack ran is used.
pub(crate) fn resolve_known(
    rows: &[SelOp],
    mesh: &Mesh,
    element: SelElement,
    world: glam::DMat4,
) -> Result<Option<Vec<u32>>> {
    resolve_asking(rows, mesh, element, world, false)
}

fn resolve_asking(
    rows: &[SelOp],
    mesh: &Mesh,
    element: SelElement,
    world: glam::DMat4,
    ask: bool,
) -> Result<Option<Vec<u32>>> {
    if !rows.iter().any(SelOp::counts) {
        return Ok(None);
    }
    let el = Elements::new(mesh, element);
    let space = MeasureSpace {
        local: mesh,
        world,
        transformed: Default::default(),
        ask,
    };
    Ok(Some(numbers(&fold(rows, &el, &space)?)))
}

/// Model and World rows use the same indices. Build the World points at most
/// once per input mesh, including across groups and converted element kinds.
struct MeasureSpace<'a> {
    local: &'a Mesh,
    world: glam::DMat4,
    transformed: std::cell::OnceCell<Mesh>,
    /// Whether a kit's rule may be asked now.
    ask: bool,
}

impl MeasureSpace<'_> {
    fn mesh(&self, row: &SelOp) -> &Mesh {
        if row.space != Some(SelectionSpace::World)
            || !row.kind.measures_geometry()
            || self.world == glam::DMat4::IDENTITY
        {
            return self.local;
        }
        self.transformed.get_or_init(|| {
            let mut mesh = self.local.clone();
            for point in mesh.vertices.iter_mut() {
                *point = self.world.transform_point3(*point);
            }
            mesh
        })
    }
}

/// Whether the answer of a row, or of one in its group, depends on the
/// scene time. Only a kit's rule can.
pub(crate) fn uses_time(rows: &[Option<SelOp>]) -> bool {
    fn row(op: &SelOp) -> bool {
        op.enable
            && match &op.kind {
                SelKind::Kit(pick) => pick.uses_time(),
                SelKind::Group { resolved, .. } => resolved.iter().any(row),
                _ => false,
            }
    }
    rows.iter().flatten().any(row)
}

/// Tells the rows that depend on it the scene time.
pub(crate) fn set_time<'a>(rows: impl IntoIterator<Item = &'a mut SelOp>, seconds: f64) {
    for op in rows {
        match &mut op.kind {
            SelKind::Kit(pick) => pick.at(seconds),
            SelKind::Group { resolved, .. } => set_time(resolved, seconds),
            _ => {}
        }
    }
}

pub(crate) fn uses_world(rows: &[Option<SelOp>]) -> bool {
    rows.iter().flatten().any(row_uses_world)
}

fn row_uses_world(row: &SelOp) -> bool {
    row.enable
        && (row.space == Some(SelectionSpace::World) && row.kind.measures_geometry()
            || matches!(&row.kind, SelKind::Group { resolved, .. } if resolved.iter().any(row_uses_world)))
}

/// Folds `rows` on `el`'s elements from an empty set, bottom first: each
/// row's picks, then Invert, then its Blend Mode with the result so far
/// (MSS-11). Rows that don't count are skipped.
fn fold(rows: &[SelOp], el: &Elements, space: &MeasureSpace) -> Result<Vec<bool>> {
    let mut sel = vec![false; el.count()];
    for s in rows.iter().filter(|s| s.counts()) {
        // MSS-44: numbers past the end are skipped, not an error (the
        // row says so, mesh_stack.rs).
        // #502: this row's own conversions (its picks' kind to the op's)
        // can be tight; handing the selection so far over never is.
        let mut row_el = el.with_tight(s.tight);
        row_el.mesh = space.mesh(s);
        let mut mine = match s.convert.filter(|&from| from != el.element) {
            None => {
                let within = within_count(s, el.count());
                within.as_ref().unwrap_or(s).picks(&row_el, &sel, space)?
            }
            // MSS-70: picks in its own kind (the selection so far handed
            // over to it), then handed back in the op's kind.
            Some(from) => {
                let src = Elements::new(row_el.mesh, from);
                let below = src.converted(el, &sel);
                let within = within_count(s, src.count());
                let picked =
                    within
                        .as_ref()
                        .unwrap_or(s)
                        .picks(&src.with_tight(s.tight), &below, space)?;
                row_el.converted(&src, &picked)
            }
        };
        if s.invert {
            mine.iter_mut().for_each(|b| *b = !*b);
        }
        for (a, b) in sel.iter_mut().zip(mine) {
            *a = match s.blend {
                Blend::Override => b,
                Blend::Add => *a || b,
                Blend::Subtract => *a && !b,
                Blend::Multiply => *a && b,
            };
        }
    }
    Ok(sel)
}

/// Whether a scene has a Select Non-Adjacent Polygons row.
pub(crate) fn has_non_adjacent_selection(scene: &crate::Scene) -> bool {
    let mut rows = scene.selection_items.items.iter();
    rows.any(|row| matches!(row.kind, SelKind::NonAdjacent { .. }))
}

/// Whether a scene has a Select Non-Adjacent Vertices row.
pub(crate) fn has_non_adjacent_vertices(scene: &crate::Scene) -> bool {
    let mut rows = scene.selection_items.items.iter();
    rows.any(|row| matches!(row.kind, SelKind::NonAdjacentVertices { .. }))
}

/// Select Coplanar Polygons with Connect: Edges: grows from each polygon
/// the selection below touches, across edges, to neighbors facing within
/// `limit` of the seed.
fn coplanar_edge_walk(el: &Elements, below: &[bool], limit: f64) -> Vec<bool> {
    let mesh = el.mesh;
    let normals: Vec<glam::DVec3> = (0..mesh.faces.len()).map(|f| mesh.normal(f)).collect();
    // Polygons across each edge.
    let mut next: Vec<Vec<u32>> = vec![Vec::new(); mesh.faces.len()];
    for fs in el.edge_faces() {
        for &a in &fs {
            for &b in &fs {
                if a != b {
                    next[a as usize].push(b);
                }
            }
        }
    }
    let mut faces = vec![false; mesh.faces.len()];
    for (seed, &t) in el.touched_polygons(below).iter().enumerate() {
        if !t || faces[seed] {
            continue;
        }
        let n = normals[seed];
        faces[seed] = true;
        let mut stack = vec![seed];
        while let Some(f) = stack.pop() {
            for &g in &next[f] {
                let g = g as usize;
                let m = normals[g];
                if !faces[g]
                    && n != glam::DVec3::ZERO
                    && m != glam::DVec3::ZERO
                    && n.angle_between(m) <= limit
                {
                    faces[g] = true;
                    stack.push(g);
                }
            }
        }
    }
    faces
}

pub(crate) fn has_grow_pattern(scene: &crate::Scene) -> bool {
    scene
        .selection_items
        .items
        .iter()
        .any(|row| matches!(row.kind, SelKind::GrowPattern { .. }))
}
