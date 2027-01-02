//! The Mesh Stack tab (Mesh Stack v1, MO-10..28): the selected mesh's
//! operation stack, top = last evaluated, with its Base Mesh at the bottom,
//! and the selected op's Properties under it. Every change goes through a
//! command (mesh_stack_editor.rs), so buttons, menus and scripts agree.
//!
//! Provisional for v1: the list shows only the selected mesh (Single item
//! view, MO-28); Add Operator is a menu, not the preset browser (MO-15); no
//! Filter header button yet (MO-25), no Defer/Pause (MO-29). Ghosted view
//! and Hide: MSS-102 (stack_ghost.rs draws the ghost).
use crate::items::mesh_op_links::{FormLinks, RowLink};
use crate::meshblend_ui::sections as blend_sections;
use crate::tools::value_strip::StripNumber;
use crate::tree_list::{
    Cell, ClickHow, Column, DropAt, Heading, RowIcon, Selected, TreeEvent, TreeHooks, TreeRow,
    TreeSpec,
};
use crate::unavailable::Gate;
use crate::*;
use operandi_core::mesh_stack::{OpKind, OpStatus, op_defs};
use operandi_core::mesh_stack_editor::{OpRef, OpRow};
use operandi_core::meshop_coplanar::{self, CoplanarConnect};
use operandi_core::meshop_selection::SelKind;
use operandi_core::meshop_types::FieldKind;
use operandi_core::step_switch;
use std::borrow::Cow;

/// The Properties panel's one category while an op is selected.
pub(crate) const MESH_OP_TAB: &str = "Mesh Op";

/// A row of the Mesh Operations list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum OpKey {
    /// The mesh item's own row, at the top (MOL-01, UIC-151).
    Mesh(u64),
    Op(u64, u64),
    Base(u64),
    /// An effector op's "Effector" group row (MOL-04), as (item, op).
    EffectorSlot(u64, u64),
    /// The effector item's row inside it, as (item, op, effector).
    Effector(u64, u64, u64),
    /// An op's Tool Chain input row (MSF-02), as (item, op).
    Chain(u64, u64),
    /// A falloff in an op's Tool Chain, as (item, op, falloff item).
    Falloff(u64, u64, u64),
    /// The dimmed (Add Tool Chain) row.
    AddFalloff(u64, u64),
    /// An op's Selection input row (MSS-02), as (item, op).
    SelSlot(u64, u64),
    /// A row of an op's Selection input, as (item, op, row; bottom = 0).
    Sel(u64, u64, usize),
    /// The dimmed (Add Selection) row.
    AddSel(u64, u64),
    /// A row inside a selection group (MSS-82), as (item, op, group item,
    /// row; bottom = 0).
    GroupSel(u64, u64, u64, usize),
    /// A group's own dimmed (Add Selection) row, as (item, op, group item).
    AddGroupSel(u64, u64, u64),
    /// A falloff inside a falloff group (MSS-82), as (item, op, group,
    /// falloff item).
    GroupFalloff(u64, u64, u64, u64),
    /// A falloff group's own dimmed (Add Falloff) row, as (item, op, group).
    AddGroupFalloff(u64, u64, u64),
}

/// The ghost of the stack's full result (MSS-103/104): the theme's
/// Ghosted Mesh colour at `opacity` percent.
pub(crate) fn ghost_color(opacity: u8) -> Color32 {
    let [r, g, b, _] = crate::theme::viewport::ghost_mesh().to_array();
    let alpha = (f32::from(opacity.min(100)) / 100. * 255.).round() as u8;
    Color32::from_rgba_unmultiplied(r, g, b, alpha)
}

/// The Mesh Operations list's **Ghosted view** and **Hide** header
/// buttons (MSS-102), as (Ghosted view, Hide) clicks: the new state of the
/// one clicked.
fn ghost_buttons(ui: &mut Ui, ghosted: bool, hidden: bool) -> (Option<bool>, Option<bool>) {
    let hide = tree_list::toggle_button(ui, "Hide", hidden)
        .on_hover_text("Hides the final mesh instead of ghosting it");
    let ghost = tree_list::toggle_button(ui, "Ghosted", ghosted)
        .on_hover_text("Ghosts the final mesh, so you can work on the selected op");
    (
        ghost.clicked().then_some(!ghosted),
        hide.clicked().then_some(!hidden),
    )
}

/// A Mesh Ops row's shown name and dimmed suffix (MOL-03): an effector
/// op is named after its operator ("Transform", not "Transform
/// Effector", which is its effector item's name), and a deformer acting
/// on the whole mesh reads "(Full Mesh)". A name the user gave shows as
/// it is. Other influence types get no suffix until measured (MOL-Q3).
fn op_row_name(op: &operandi_core::mesh_stack::MeshOp, label: &str) -> (String, Option<String>) {
    use operandi_core::meshop_deformer_influence::TYPE_KEY;
    let values = op.kind.values();
    let whole = values.get(TYPE_KEY).and_then(|v| v.as_u64()).unwrap_or(0) == 0;
    let suffix = (op.kind.has_influence() && whole).then(|| "(Full Mesh)".to_owned());
    let name = match (&op.name, label.strip_suffix(" Effector")) {
        (None, Some(short))
            if operandi_core::meshop_effector::takes_effector(op.kind.type_id()) =>
        {
            short.to_owned()
        }
        _ => label.to_owned(),
    };
    (name, suffix)
}

fn spec() -> TreeSpec {
    TreeSpec {
        id: "mesh-stack-tree",
        columns: vec![
            Column::state(
                Heading::Eye,
                "On or off · off passes its input straight through",
            ),
            Column::name(),
        ],
        own_search: false,
        last_fills: false,
    }
}

/// Choices for an item link: "(none)", the other meshes, and the linked
/// id itself when it names no mesh any more (SAFE-08 "missing input").
fn item_options(meshes: &[(u64, String)], current: u64) -> Vec<(u64, &str)> {
    let mut out: Vec<(u64, &str)> = vec![(0, "(none)")];
    out.extend(meshes.iter().map(|(id, n)| (*id, n.as_str())));
    if current != 0 && !meshes.iter().any(|(id, _)| *id == current) {
        out.push((current, "(missing item)"));
    }
    out
}

/// A Minimum and Maximum pair; a Maximum below the Minimum is no limit.
fn min_max(
    ui: &mut Ui,
    min: &mut f64,
    max: &mut f64,
    dmin: f64,
    dmax: f64,
    unit: crate::form::Unit,
    what: &str,
) {
    use crate::form::rows;
    rows::number_d(
        ui,
        "Minimum",
        min,
        dmin,
        unit,
        -1e9..=1e9,
        &format!("Smallest {what}"),
    );
    rows::number_d(
        ui,
        "Maximum",
        max,
        dmax,
        unit,
        -1e9..=1e9,
        &format!("Largest {what}; below Minimum means no limit"),
    );
}
/// Three rows for a direction, "Direction X" then "Y" and "Z" (UIC-114).
fn direction(ui: &mut Ui, label: &str, x: &mut f64, y: &mut f64, z: &mut f64, d: (f64, f64, f64)) {
    use crate::form::{Unit, rows};
    let first = format!("{label} X");
    for (l, v, dv) in [(first.as_str(), x, d.0), ("Y", y, d.1), ("Z", z, d.2)] {
        // #21: "Y" and "Z" repeat under Position and Normal; each row
        // keys on its whole name so their fields stay apart.
        let key = format!("{label} {}", l.trim_start_matches(label).trim());
        rows::number_keyed_d(
            ui,
            &key,
            l,
            v,
            dv,
            Unit::Scalar,
            -1e9..=1e9,
            "A direction; only its way matters",
        );
    }
}

/// Select by Falloff's rows (TB-01..05): Threshold and the op's own
/// falloff copy, with Use Active Falloff and Clear Falloff (UIC-14 greyed
/// with a reason when they can't act).
fn selop_falloff_rows(
    ui: &mut Ui,
    threshold: &mut f64,
    falloff: &mut Option<operandi_core::ShapeWeights>,
    active: Option<&operandi_core::ShapeWeights>,
) {
    use crate::form::{Unit, rows};
    use crate::unavailable::Gate as _;
    let mut percent = *threshold * 100.;
    rows::number_d(
        ui,
        "Threshold",
        &mut percent,
        50.,
        Unit::Percent,
        0.0..=100.0,
        "Picks what the falloff weighs at least this much (at each element's centre)",
    );
    *threshold = percent / 100.;
    let shown = falloff.as_ref().map_or_else(
        || "None".to_owned(),
        |w| {
            let mut names = vec![w.first.label()];
            names.extend(w.added.iter().map(|a| a.0.label()));
            names.join(" + ")
        },
    );
    rows::value(ui, "Falloff", &shown);
    ui.gated_ui(
        crate::unavailable::unless(
            active.is_some(),
            "Turn on a Linear, Radial, Cylinder or Noise falloff from the Falloff menu first",
        ),
        |ui| {
            if rows::button(ui, "Use Active Falloff")
                .on_hover_text("Copy the falloff from the Falloff menu into this selection")
                .clicked()
            {
                *falloff = active.cloned();
            }
        },
    );
    ui.gated_ui(
        crate::unavailable::unless(falloff.is_some(), "This selection has no falloff"),
        |ui| {
            if rows::button(ui, "Clear Falloff")
                .on_hover_text("Remove the falloff; the selection then picks nothing")
                .clicked()
            {
                *falloff = None;
            }
        },
    );
}

/// Select Conditional Loop's rows (TB-10..20), in the reference's order.
fn conditional_loop_rows(ui: &mut Ui, r: &mut operandi_core::meshop_conditional_loop::LoopRules) {
    use crate::form::{Unit, rows};
    use operandi_core::meshop_conditional_loop::LoopMethod;
    rows::check_d(
        ui,
        "Loop Both Directions",
        &mut r.loop_both_dirs,
        true,
        "Grow from both ends of each edge",
    );
    rows::check_d(
        ui,
        "Start Direction",
        &mut r.direction_ab,
        true,
        "With one direction: on grows from the edge's first point, off from its second",
    );
    rows::choice_d(
        ui,
        "Loop Method",
        &mut r.method,
        &LoopMethod::Angle,
        &LoopMethod::ALL,
        "Middle: straight through 4-edge points only. Angle, Dot Product: the straightest edge",
    );
    rows::number_d(
        ui,
        "Max Loop Count",
        &mut r.cap_loop_count,
        0,
        Unit::Count,
        0..=u32::MAX,
        "Edges each way, counting the start edge; 0 = no limit",
    );
    rows::check_d(
        ui,
        "Stop At Selection",
        &mut r.stop_at_selection,
        true,
        "Stop where selected edges meet",
    );
    rows::number_d(
        ui,
        "Selection Count",
        &mut r.stop_at_selection_count,
        2,
        Unit::Count,
        1..=u32::MAX,
        "How many selected edges must meet",
    );
    rows::check_d(
        ui,
        "Shared Polygon",
        &mut r.stop_at_shared_polygon,
        true,
        "Stop before an edge of the same polygon",
    );
    rows::check_d(
        ui,
        "Sharp Angles",
        &mut r.stop_at_sharp_angles,
        true,
        "Stop before a turn of 90° or more",
    );
    rows::check_d(
        ui,
        "Stop At Selection Set",
        &mut r.stop_at_selection_set,
        true,
        "Stop where edges of a selection set meet",
    );
    rows::text_d(
        ui,
        "Set Name",
        &mut r.stop_at_set_name,
        "",
        "The edge selection set; empty never stops",
    );
    rows::number_d(
        ui,
        "Set Count",
        &mut r.stop_at_set_count,
        2,
        Unit::Count,
        1..=u32::MAX,
        "How many set edges must meet",
    );
    rows::check_d(
        ui,
        "Stop At Cut Map",
        &mut r.stop_at_seam_map,
        true,
        "Stop where seam edges meet",
    );
    rows::text_d(
        ui,
        "Cut Map Name",
        &mut r.stop_at_seam_name,
        "UV Seam",
        "The UV seam map",
    );
    rows::number_d(
        ui,
        "Seam Count",
        &mut r.stop_at_seam_count,
        2,
        Unit::Count,
        1..=u32::MAX,
        "How many seam edges must meet",
    );
    rows::note(ui, "Grows each edge selected so far into an edge loop.");
}

/// Three rows for a position, "<label> X" then "Y" and "Z", each keyed on
/// its whole name (#21), defaulting to the origin.
fn position_rows(
    ui: &mut Ui,
    label: &str,
    x: &mut f64,
    y: &mut f64,
    z: &mut f64,
    unit: crate::form::Unit,
    tip: &str,
) {
    let first = format!("{label} X");
    for (axis, l, v) in [("X", first.as_str(), x), ("Y", "Y", y), ("Z", "Z", z)] {
        let key = format!("{label} {axis}");
        crate::form::rows::number_keyed_d(ui, &key, l, v, 0., unit, -1e9..=1e9, tip);
    }
}

/// A selection op's own values (its kind's rows), shared by every op
/// that links it.
pub(crate) fn selop_kind_rows(
    ui: &mut Ui,
    kind: &mut SelKind,
    what: &str,
    below: &[operandi_core::mesh_stack::MeshOp],
    active_falloff: Option<&operandi_core::ShapeWeights>,
) {
    match kind {
        SelKind::Index { .. }
        | SelKind::Range { .. }
        | SelKind::Pattern { .. }
        | SelKind::Previous { .. }
        | SelKind::SelectionSet { .. }
        | SelKind::Random { .. } => set_kind_rows(ui, kind, what, below),
        SelKind::Group { .. } => crate::form::rows::note(
            ui,
            "A group: its rows are under it in the Mesh Stack list. They combine into one \
             selection first, then this row blends it in.",
        ),
        SelKind::Kit(pick) => kit_rule_rows(ui, pick),
        _ => rule_kind_rows(ui, kind, active_falloff),
    }
}

/// The values of a kit's rule, as the kit declares them (KIT-4).
fn kit_rule_rows(ui: &mut Ui, pick: &mut operandi_core::kits::kit_selection_op::KitPick) {
    use crate::form::rows;
    let Some(rule) = pick.rule() else {
        // UIC-92: the values stay as they are; without the kit there is no
        // form for them.
        rows::note(
            ui,
            &format!(
                "This selection needs the kit {} on. Its values are kept.",
                pick.kit
            ),
        );
        return;
    };
    let defaults = rule.defaults();
    let mut changes = serde_json::Map::new();
    for (field, declared) in rule.fields().iter().zip(&rule.decl().fields) {
        let key: &str = &field.key;
        let default = &defaults[key];
        plain_field_row(
            ui,
            &field.kind,
            &FieldRow {
                key,
                label: &field.label,
                value: pick.values.get(key).unwrap_or(default),
                default,
                tip: declared.hint.as_deref().unwrap_or(&field.label),
            },
            &mut changes,
        );
    }
    pick.values.extend(changes);
    if let Some(hint) = &rule.decl().hint {
        rows::note(ui, hint);
    }
}

/// The rows of the kinds that pick by number, set or chance.
fn set_kind_rows(
    ui: &mut Ui,
    kind: &mut SelKind,
    what: &str,
    below: &[operandi_core::mesh_stack::MeshOp],
) {
    use crate::form::{Unit, rows};
    match kind {
        SelKind::Index { index, .. } => {
            let tip = format!("Numbers of the {what} it picks, like 0-9,12");
            rows::text_d(ui, "Index", index, "", &tip);
        }
        SelKind::Range { start, end, step } => {
            rows::number_d(
                ui,
                "Start",
                start,
                0,
                Unit::Count,
                0..=u32::MAX,
                "The first number",
            );
            rows::number_d(
                ui,
                "End",
                end,
                0,
                Unit::Count,
                0..=u32::MAX,
                "The last number; 0 = the last one",
            );
            rows::number_d(
                ui,
                "Step",
                step,
                1,
                Unit::Count,
                1..=u32::MAX,
                "Every nth one",
            );
        }
        SelKind::Pattern { pattern } => {
            rows::text_d(
                ui,
                "Pattern",
                pattern,
                "1,0",
                "Repeating 1/0 list: 1,0 = every other",
            );
        }
        SelKind::Previous { source, name } => {
            let mut sources: Vec<(u64, String)> = vec![(0, "(none)".into())];
            // Numbered like the rows, so two of a kind differ.
            let labels = operandi_core::mesh_stack::op_labels(below);
            sources.extend(below.iter().zip(labels).map(|(o, l)| (o.id, l)));
            let options: Vec<(u64, &str)> =
                sources.iter().map(|(id, l)| (*id, l.as_str())).collect();
            rows::choice_d(
                ui,
                "Source Item",
                source,
                &0,
                &options,
                "An operation lower in this stack",
            );
            // PG-03: show labels, store the short ids.
            let groups = below
                .iter()
                .find(|o| o.id == *source)
                .and_then(|o| o.kind.def())
                .map(|d| d.groups())
                .unwrap_or_default();
            let mut names: Vec<(String, String)> = vec![(String::new(), "(none)".into())];
            names.extend(groups);
            if !names.iter().any(|(id, _)| id == name) {
                names.push((name.clone(), name.clone()));
            }
            let options: Vec<(String, &str)> = names
                .iter()
                .map(|(id, l)| (id.clone(), l.as_str()))
                .collect();
            rows::choice_d(
                ui,
                "Name",
                name,
                &String::new(),
                &options,
                "The group it picks",
            );
        }
        SelKind::SelectionSet { name } => {
            rows::text_d(
                ui,
                "Selection Set",
                name,
                "",
                "A selection set on the mesh below, of this kind or of polygons",
            );
        }
        SelKind::Random { seed, probability } => {
            rows::number_d(
                ui,
                "Seed",
                seed,
                0,
                Unit::Count,
                0..=u32::MAX,
                "Random number generator seed",
            );
            rows::number_d(
                ui,
                "Probability",
                probability,
                50.0,
                Unit::Percent,
                0.0..=100.0,
                "The chance each one is picked",
            );
        }
        _ => {}
    }
}

/// The rows of the rule kinds (#19), answered again on every evaluation.
fn rule_kind_rows(
    ui: &mut Ui,
    kind: &mut SelKind,
    active_falloff: Option<&operandi_core::ShapeWeights>,
) {
    match kind {
        SelKind::NonAdjacentVertices { .. }
        | SelKind::NonAdjacent { .. }
        | SelKind::RandomCount { .. }
        | SelKind::RandomParts { .. }
        | SelKind::Symmetric { .. }
        | SelKind::UvSeam { .. }
        | SelKind::Connected { .. }
        | SelKind::PolygonTag { .. }
        | SelKind::Coplanar { .. }
        | SelKind::HardEdges { .. }
        | SelKind::BooleanSeam { .. }
        | SelKind::VertexMapValue { .. }
        | SelKind::Falloff { .. }
        | SelKind::ConditionalLoop(..) => other_rule_rows(ui, kind, active_falloff),
        SelKind::GrowShrink { .. }
        | SelKind::GrowPattern { .. }
        | SelKind::BoundaryEdges {}
        | SelKind::Loop {}
        | SelKind::Ring {} => reshape_rows(ui, kind),
        _ => measure_rule_rows(ui, kind),
    }
}

/// The rule kinds that measure angles, sizes, directions and places.
fn measure_rule_rows(ui: &mut Ui, kind: &mut SelKind) {
    use crate::form::{Unit, rows};
    match kind {
        SelKind::EdgeAngle {
            min,
            max,
            convex,
            concave,
        } => {
            min_max(
                ui,
                min,
                max,
                30.,
                180.,
                Unit::Angle,
                "angle between the two polygons (0° = flat)",
            );
            rows::check_d(ui, "Convex", convex, true, "Outward bends");
            rows::check_d(ui, "Concave", concave, true, "Inward bends");
        }
        SelKind::Border {} => {
            rows::note(ui, "Edges with a polygon on one side only.");
        }
        SelKind::VertexCount { min, max } => {
            rows::number_d(
                ui,
                "Minimum",
                min,
                3,
                Unit::Count,
                0..=u32::MAX,
                "Fewest corners",
            );
            rows::number_d(
                ui,
                "Maximum",
                max,
                3,
                Unit::Count,
                0..=u32::MAX,
                "Most corners; below Minimum means no limit",
            );
        }
        SelKind::Area { min, max } => {
            min_max(
                ui,
                min,
                max,
                0.,
                1.,
                Unit::Distance,
                "side of a square of the polygon's area",
            );
        }
        SelKind::EdgeLength { min, max } => {
            min_max(ui, min, max, 0., 1., Unit::Distance, "edge length");
        }
        SelKind::Normal { x, y, z, min, max } => {
            direction(ui, "Direction", x, y, z, (0., 1., 0.));
            min_max(
                ui,
                min,
                max,
                0.,
                45.,
                Unit::Angle,
                "angle from the direction",
            );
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
            position_rows(
                ui,
                "Position",
                x,
                y,
                z,
                Unit::Distance,
                "A point on the plane",
            );
            direction(ui, "Normal", nx, ny, nz, (0., 1., 0.));
            rows::check_d(
                ui,
                "Negative Side",
                negative,
                false,
                "Pick the side the normal points away from",
            );
            rows::check_d(
                ui,
                "Include Zero",
                include_zero,
                true,
                "Elements on the plane count too",
            );
        }
        SelKind::Distance { x, y, z, min, max } => {
            position_rows(
                ui,
                "From",
                x,
                y,
                z,
                Unit::Distance,
                "Where distance is measured from",
            );
            min_max(
                ui,
                min,
                max,
                0.,
                1.,
                Unit::Distance,
                "distance of each element's centre",
            );
        }
        SelKind::VertexEdges { min, max } => {
            rows::number_d(
                ui,
                "Minimum Edges",
                min,
                5,
                Unit::Count,
                0..=u32::MAX,
                "Fewest edges at the point",
            );
            rows::number_d(
                ui,
                "Maximum Edges",
                max,
                0,
                Unit::Count,
                0..=u32::MAX,
                "Most edges; below Minimum means no limit",
            );
        }
        _ => {}
    }
}

/// The kinds that reshape the selection below (#494, MSS-112..116).
fn reshape_rows(ui: &mut Ui, kind: &mut SelKind) {
    use crate::form::{Unit, rows};
    match kind {
        SelKind::GrowPattern {
            steps,
            offset,
            pattern,
        } => {
            rows::number_d(
                ui,
                "Steps",
                steps,
                2,
                Unit::Count,
                0..=GROW_STEPS_LIMIT as u32,
                "How many rings to reach from the selection below",
            );
            rows::number_d(
                ui,
                "Offset",
                offset,
                0,
                Unit::Count,
                -GROW_STEPS_LIMIT..=GROW_STEPS_LIMIT,
                "Shift the starting position in the pattern. Negative values wrap backwards",
            );
            rows::text_d(
                ui,
                "Pattern",
                pattern,
                "10",
                "Repeat from the starting selection. 1 or T keeps a ring, 0 or F skips it. For example, 10 keeps every other ring",
            );
        }
        SelKind::GrowShrink { steps } => {
            rows::number_d(
                ui,
                "Steps",
                steps,
                0,
                Unit::Count,
                -GROW_STEPS_LIMIT..=GROW_STEPS_LIMIT,
                "Rings to grow the selection below by (negative shrinks it; 0 passes it on). \
                 Polygons grow through shared points, points and edges along edges",
            );
        }
        SelKind::BoundaryEdges {} => {
            rows::note(
                ui,
                "The outline of the polygons selected below: edges with one selected polygon.",
            );
        }
        SelKind::Loop {} => {
            rows::note(
                ui,
                "Adds the loops through the selection below: polygon loops, edge loops, \
                 or the loops of edges whose two points are selected.",
            );
        }
        SelKind::Ring {} => {
            rows::note(
                ui,
                "Adds the rings through the selected edges below (or edges whose two points \
                 are selected). Polygons pass through unchanged.",
            );
        }
        _ => {}
    }
}
/// The most rings Grow / Shrink's Steps field offers either way (a
/// field limit only; more rings than a mesh has change nothing).
const GROW_STEPS_LIMIT: i32 = 1000;

/// The rows of Select Non-Adjacent Polygons and Vertices.
fn non_adjacent_rows(ui: &mut Ui, kind: &mut SelKind) {
    use crate::form::{Unit, rows};
    let (seed, number, percent, tip, shared) = match kind {
        SelKind::NonAdjacent {
            number,
            percent,
            allow_shared_vertex,
            seed,
        } => (
            seed,
            number,
            percent,
            "How many polygons; 0 uses Percentage",
            Some(allow_shared_vertex),
        ),
        SelKind::NonAdjacentVertices {
            number,
            percent,
            seed,
        } => (
            seed,
            number,
            percent,
            "How many vertices; 0 uses Percentage",
            None,
        ),
        _ => return,
    };
    rows::number_d(
        ui,
        "Seed",
        seed,
        0,
        Unit::Count,
        0..=u32::MAX,
        "Changes the repeatable selection order",
    );
    rows::number_d(ui, "Number", number, 0, Unit::Count, 0..=u32::MAX, tip);
    let why = (*number != 0).then_some("Set Number to 0 first");
    ui.gated_ui(why, |ui| {
        rows::number_d(
            ui,
            "Percentage",
            percent,
            10.,
            Unit::Percent,
            0.0..=100.0,
            "The share requested when Number is 0",
        );
    });
    if let Some(shared) = shared {
        rows::check_d(
            ui,
            "Allow Shared Vertex",
            shared,
            false,
            "Allow polygons to touch at points, but never along an edge",
        );
    }
}

/// The other rule kinds: random picks, maps, tags and growing rules.
fn other_rule_rows(
    ui: &mut Ui,
    kind: &mut SelKind,
    active_falloff: Option<&operandi_core::ShapeWeights>,
) {
    use crate::form::{Unit, rows};
    match kind {
        SelKind::NonAdjacentVertices { .. } | SelKind::NonAdjacent { .. } => {
            non_adjacent_rows(ui, kind);
        }
        SelKind::RandomCount {
            seed,
            number,
            percent,
        } => {
            rows::number_d(
                ui,
                "Seed",
                seed,
                0,
                Unit::Count,
                0..=u32::MAX,
                "Random number generator seed",
            );
            rows::number_d(
                ui,
                "Number",
                number,
                10,
                Unit::Count,
                0..=u32::MAX,
                "How many; 0 uses Percentage",
            );
            rows::number_d(
                ui,
                "Percentage",
                percent,
                50.,
                Unit::Percent,
                0.0..=100.0,
                "The share picked when Number is 0",
            );
        }
        SelKind::RandomParts { seed, chance } => {
            rows::number_d(
                ui,
                "Seed",
                seed,
                0,
                Unit::Count,
                0..=u32::MAX,
                "Random number generator seed",
            );
            rows::number_d(
                ui,
                "Chance",
                chance,
                50.,
                Unit::Percent,
                0.0..=100.0,
                "The chance each connected part is picked",
            );
        }
        SelKind::Symmetric { x, y, z, tolerance } => {
            rows::check_d(ui, "Reflect X", x, true, "Mirror across X");
            rows::check_d(ui, "Reflect Y", y, false, "Mirror across Y");
            rows::check_d(ui, "Reflect Z", z, false, "Mirror across Z");
            rows::number_d(
                ui,
                "Tolerance",
                tolerance,
                0.0001,
                Unit::Distance,
                0.0..=1e9,
                "How close a mirrored element must be",
            );
            rows::note(
                ui,
                "Picks the mirror image of the selection below; set Blend Mode to Add to keep both.",
            );
        }
        SelKind::UvSeam { map } => {
            rows::text_d(
                ui,
                "UV Map",
                map,
                "Texture",
                "The UV map whose seams it picks",
            );
        }
        SelKind::Connected {} => {
            rows::note(
                ui,
                "Every element of the parts the selection below touches.",
            );
        }
        SelKind::PolygonTag { tag, name } => {
            rows::choice_d(
                ui,
                "Tag",
                tag,
                &0,
                &[(0, "Material"), (1, "Part")],
                "Which polygon tag it reads",
            );
            rows::text_d(ui, "Name", name, "Default", "The tag's name, as typed");
        }
        SelKind::Coplanar {
            angle,
            connect,
            range,
        } => coplanar_rows(ui, angle, connect, range),
        SelKind::BooleanSeam {} => {
            rows::note(ui, "The edges where the last Boolean's shapes cross.");
        }
        SelKind::HardEdges {} => {
            rows::note(ui, "Edges marked hard by the vertex normal tools.");
        }
        SelKind::VertexMapValue { map, min, max } => {
            rows::text_d(ui, "Weight Map", map, "Weight", "The weight map it reads");
            min_max(
                ui,
                min,
                max,
                0.5,
                1.,
                Unit::Scalar,
                "weight value (1 = 100%)",
            );
        }
        SelKind::Falloff { threshold, falloff } => {
            selop_falloff_rows(ui, threshold, falloff, active_falloff);
        }
        SelKind::ConditionalLoop(rules) => conditional_loop_rows(ui, rules),
        _ => {}
    }
}

/// Select Coplanar Polygons' rows.
fn coplanar_rows(ui: &mut Ui, angle: &mut f64, connect: &mut CoplanarConnect, range: &mut f64) {
    use crate::form::{Unit, rows};
    rows::number_d(
        ui,
        "Angle",
        angle,
        1.,
        Unit::Angle,
        0.0..=180.0,
        "How far a neighbor may turn from the polygon it grows from",
    );
    rows::choice_d(
        ui,
        "Connect",
        connect,
        &CoplanarConnect::Edges,
        &CoplanarConnect::ALL,
        "Edges: neighbors across edges. None: anywhere. Polygon: the same piece. Select: \
         joined through picked polygons",
    );
    let unused = (!connect.uses_range()).then_some("Only for None and Polygon");
    ui.gated_ui(unused, |ui| {
        rows::number_d(
            ui,
            "Range",
            range,
            meshop_coplanar::RANGE,
            Unit::Distance,
            0.0..=f64::MAX,
            "How far from the plane of the selection below a loose polygon may be",
        );
    });
}

pub(crate) const ADD_OPERATOR: &str = "add-operator";

/// Add Operator's contents (AB §5): every op type in its folder under
/// Mesh Operations, and the deformers in a top folder of their own. Unbuilt
/// ops aren't in the table, and folders without ops don't show (AB-41).
pub(crate) fn operator_catalog() -> crate::add_browser::Catalog {
    use crate::add_browser::{DEFORMERS, MESH_OPERATIONS};
    let mut entries = Vec::new();
    // MSF-01: the stack-wide Falloff step is retired (Tool Chain instead).
    for d in op_defs()
        .into_iter()
        .filter(|d| d.id() != operandi_core::meshop_tool_pipe::FALLOFF_ID)
    {
        let mut folder: Vec<String> = d.folder().split('/').map(str::to_owned).collect();
        if folder[0] != DEFORMERS {
            folder.insert(0, MESH_OPERATIONS.into());
        }
        entries.push(crate::add_browser::Entry {
            id: d.id().into(),
            label: d.label().into(),
            folder,
            icon: op_icon(d.id()),
        });
    }
    crate::add_browser::Catalog {
        roots: vec![
            MESH_OPERATIONS.into(),
            DEFORMERS.into(),
            "Mesh Operation Assemblies".into(),
        ],
        entries,
        plain: false,
        noted_roots: Vec::new(),
    }
}
/// An op type's icon in the Add browser: its direct tool's icon from the
/// generator where there is one; `None` = the default cube.
pub(crate) fn op_icon(id: &str) -> Option<crate::icons::Icon> {
    let slug = match id {
        "prim.cube.item" => "cube",
        "operandi.skin.item" => "skin-mesh",
        "operandi.muscle.item" => "muscle",
        "operandi.musclePush.item" => "attach-muscles",
        // Placeholder until the studio renders its own icon.
        "python.meshop.item" => "script-action",
        "prim.sphere.item" => "sphere",
        "prim.cylinder.item" => "cylinder",
        "prim.cone.item" => "cone",
        "prim.capsule.item" => "capsule",
        "prim.ellipsoid.item" => "ellipsoid",
        "prim.toroid.item" => "torus",
        "prim.text.item" => "text",
        "typeop.richtext.item" => "text",
        "typeop.modifier.item" => "transform",
        "prim.arc.item" => "arc",
        "qk.screws" => "screw",
        "poly.bevel.item" => "bevel",
        "poly.smshift.item" => "smooth-shift",
        "subdivide.tool.item" => "subdivide-smooth",
        "pmodel.triangulate.item" | "poly.cdt.meshop.item" => "triple",
        "mirror.clone.item" => "mirror",
        "array.clone.item" => "array",
        "radial.array.item" => "radial-array",
        "radial.sweep.item" => "radial-sweep",
        "linear.clone.item" => "clone",
        "boolean.meshop.item" | "solidDrill.meshop.item" | "axisDrill.meshop.item" => "boolean",
        // Its own studio icon comes with the full MeshBlend Item (B1b).
        "meshblend.item" => "boolean",
        "pmodel.meshmerge" | "pmodel.mergePolygons.item" => "merge",
        "poly.extrude.item" => "extrude",
        "symmetrize.meshop.item" => "symmetry",
        "detriangulate.meshop.item" => "detriangulate",
        "poly.unsubdiv.item" => "unsubdivide",
        "pmodel.materialTag.item" => "tag-material",
        "poly.spikey.item" => "spike",
        "edge.bevel.item" => "edge-bevel",
        "edge.chamfer.item" => "edge-chamfer",
        "edge.extrude.item" => "edge-extrude",
        "edge.offsetCut.item" => "edge-offset-cut",
        "edge.relax.item" => "edge-relax",
        "pmodel.edge.subdivide" => "edge-add-point",
        "pmodel.splitEdges.item" => "edge",
        // Batch 1 tool steps: their direct tools' icons.
        "edge.bridge.item" => "bridge",
        "poly.loopSlice.item" => "loop-slice",
        "prim.slice.item" => "primitive-slice",
        "curve.slice.item" => "curve-slice",
        "pen.slice.item" => "pen-slice",
        "edge.slide.item" => "edge-slide",
        "chamfer.edit.item" => "edge-chamfer",
        "poly.thicken.item" => "thicken",
        "poly.setType.meshop.item" => "sds-subdivide",
        "pmodel.partTag.item" => "tag-part",
        "setvmap.subd.item" => "edge-crease",
        "hardedge.meshop.item" | "hardedgeconvert.meshop.item" => "harden-normals",
        "freeze.meshop.item" => "freeze",
        "assignselectionset.meshop.item" => "tag-selection-set",
        "symmetry.tool.item" => "symmetry",
        "pmodel.workplane.item" => "workplane",
        "falloff.meshop.item" => "falloff",
        "deform.bend.item" => "bend",
        "deform.bendBox.item" => "bend-plus-plus",
        "deform.twist.item" => "twist",
        "deform.transform.item" => "transform",
        "deform.rotate.item" => "rotate",
        "deform.magnet.item" => "soft-move",
        "deform.pushInfluence.item" => "push",
        "deform.morphInfluence.item" => "vmap-set-value",
        "deform.mddPlayback.item" => "play",
        "deform.pointCache.item" => "play",
        "physics.ocean" => "ocean",
        "deform.wrap.item" => "uv-unwrap",
        "deform.lattice.item" => "cube",
        // The studio Cage Deformer icon (#251).
        "deform.cage.item" | "deform.meshWrap.item" => "cage-deformer",
        "deform.spline.item" | "deform.splineNodes.item" | "deform.bezierNodes.item" => "curve",
        "deform.bezier.item" => "bezier-curve",
        "deform.curveConstraint.item" => "curve-extrude",
        "uv.create.item" | "uvtransform" => "uv-project",
        "uv.relax.item" => "uv-relax",
        "uv.pelt.item" => "uv-pelt",
        "uvflip.meshop.item" => "uv-flip-u",
        "uvconvert.meshop.item" | "setvmap.create.item" => "tree-uv-map",
        "setvmap.weight.item" => "paint-paintbrush",
        "setvmap.flood.item" => "paint-fill",
        "setvmap.rgb.item" => "add-color-texture",
        "setvmap.seam.item" => "uv-split",
        "setvmap.vnorm.item" => "harden-normals",
        "pmodel.geodesic.mOp" => "paint-target",
        // Weight ops (meshops-full-pass 12-16), borrowed icons until their own.
        "setvmap.grow" => "paint-fill",
        "setvmap.jitter" => "jitter",
        "setvmap.remap" => "vmap-set-value",
        "setvmap.smooth" => "smooth",
        "cRebuild.mOp" | "curve.rebuildSpan" | "curvefill" | "curveWinding.meshop.item" => "curve",
        "pmodel.edgeToCurve.item" => "edges-to-curves",
        "curveBoolean.meshop.item" => "curve-boolean",
        "curveconvert.meshop.item" => "bezier-curve",
        // Curve To Bezier (meshops-full-pass 12-16), borrowed icon.
        "curveToBezier" => "bezier-curve",
        // Curve tools and batch 5 (provisional: borrowed icons until their own).
        "curve.circle.item"
        | "curve.ellipse.item"
        | "curve.rectangle.item"
        | "curve.diamond.item"
        | "curve.nsided.item"
        | "curve.star.item" => "bezier-curve",
        "curve.spiral.item" => "curve-spiral",
        "curve.extrude.item" => "sketch-extrude",
        "curve.sweep" | "laceGeom" => "curve-extrude",
        "cable.grow" => "cable-grow",
        "cable.sim" => "cable-sim",
        "cable.geometry" => "cable-geometry",
        // Placeholder icon: strand.grow (borrowed until a studio icon).
        "strand.grow" => "curve",
        // Placeholder icon: strand.tubes (borrowed until a studio icon).
        "strand.tubes" => "cable-geometry",
        "curve.clone.item" | "pen.clone.item" | "scatter.clone.item" => "clone",
        "surfaceConstraint.meshop.item" => "pen",
        "uvrect.meshop.item" | "uvfit.meshop.item" | "vertexmaptransfer" => "tree-uv-map",
        "vert.bevel.item" => "vertex-bevel",
        "vert.extrude.item" => "vertex-extrude",
        "pmodel.createVertex" => "vertex-create",
        "vert.merge.item" => "vertex-merge",
        "vert.split.meshop.item" => "vertex-tear",
        "vert.setpos.meshop.item" => "vertex",
        "poly.knife.item" => "polygon-slice",
        "poly.julienne.item" => "julienne",
        "poly.reduct.item" => "poly-reduct",
        "xfrm.jitter.item" => "jitter",
        "xfrm.quantize.item" => "quantize",
        "xfrm.radialAlign.item" => "radial-align",
        "xfrm.linearAlign.item" => "linear-align",
        "xfrm.push.item" => "push",
        "smooth.meshop.item" => "smooth",
        "uv.unwrap.item" | "uvpack.meshop.item" | "pmodel.transformMap" => "tree-uv-map",
        _ => return None,
    };
    crate::icons::Icon::from_slug(slug)
}
impl Operandi {
    /// Draws the Add browser `key` while it's open; the id of what was
    /// added, if anything.
    pub(crate) fn show_add_browser(
        &mut self,
        ctx: &egui::Context,
        key: &'static str,
        title: &str,
        catalog: crate::add_browser::Catalog,
    ) -> Option<String> {
        let kept = self.add_browser_size(title);
        let (state, anchor) = self.add_browsers.get_mut(key)?;
        // It opens at the size it was last dragged to (AB-10).
        if let Some(size) = kept.filter(|_| !state.is_shown()) {
            state.window = size;
        }
        let out = crate::add_browser::show(ctx, key, title, *anchor, &catalog, state);
        let resized = out.resized.then_some(state.window);
        // #280: a pinned browser leaves the keys to the app unless the
        // pointer is over it.
        if state.open && state.owns_keys {
            self.menu_owned_input = true;
        }
        if let Some(size) = resized {
            self.keep_add_browser_size(title, size);
        }
        out.added
    }
}

/// Is the last row pushed open (its children follow)?
fn row_open(rows: &[TreeRow<OpKey>]) -> bool {
    rows.last().and_then(|r| r.disclosure).unwrap_or(false)
}

/// A value's conversion between stored and shown.
type Convert = fn(f64) -> f64;

/// Right-click menus of the list.
struct Hooks {
    picked: Option<MenuPick>,
    /// The list rows that are groups (for Ungroup).
    groups: Vec<OpKey>,
    /// Group's key over the panel, from the input map (MSS-Q11).
    group_key: Option<String>,
}
#[derive(Clone, Copy)]
enum MenuPick {
    Freeze(OpRef, bool),
    Delete(OpRef),
    EditBase(u64, bool),
    Unlink(OpRef, u64),
    RemoveSel(OpRef, usize),
    RemoveGroupSel(OpRef, u64, usize),
    RemoveGroupFalloff(OpRef, u64, u64),
    Rows(crate::items::mesh_stack_group_rows_ui::GroupPick),
}
impl TreeHooks<OpKey> for Hooks {
    fn has_row_menu(&self, key: OpKey) -> bool {
        !matches!(
            key,
            OpKey::AddFalloff(..)
                | OpKey::AddSel(..)
                | OpKey::AddGroupSel(..)
                | OpKey::AddGroupFalloff(..)
                | OpKey::Mesh(..)
                | OpKey::EffectorSlot(..)
                | OpKey::Effector(..)
        )
    }
    fn row_menu(&mut self, ui: &mut Ui, key: OpKey, rename: &mut dyn FnMut()) {
        if matches!(key, OpKey::Op(..) | OpKey::Sel(..) | OpKey::GroupSel(..))
            && ui.button("Rename…").clicked()
        {
            rename();
            ui.close();
        }
        self.list_row_menu(ui, key);
        if crate::items::mesh_stack_group_rows_ui::ListRow::of(key).is_some()
            && let Some(p) = crate::items::mesh_stack_group_rows_ui::group_menu(
                ui,
                key,
                &self.groups,
                self.group_key.as_deref(),
            )
        {
            self.picked = Some(MenuPick::Rows(p));
        }
    }
}

impl Hooks {
    /// A row's own menu items.
    fn list_row_menu(&mut self, ui: &mut Ui, key: OpKey) {
        match key {
            OpKey::Falloff(item, op, falloff) => {
                if ui
                    .button("Remove Falloff")
                    .on_hover_text("Unlink this falloff; the falloff item stays in the scene")
                    .clicked()
                {
                    self.picked = Some(MenuPick::Unlink(OpRef { item, op }, falloff));
                    ui.close();
                }
            }
            OpKey::GroupFalloff(item, op, group, falloff) => {
                if ui
                    .button("Remove From Group")
                    .on_hover_text("Unlink this falloff from its group; the falloff item stays")
                    .clicked()
                {
                    let r = OpRef { item, op };
                    self.picked = Some(MenuPick::RemoveGroupFalloff(r, group, falloff));
                    ui.close();
                }
            }
            OpKey::Chain(..) | OpKey::AddFalloff(..) | OpKey::AddGroupFalloff(..) => {
                ui.weak("Pick (Add Falloff) to add a falloff");
            }
            OpKey::Sel(item, op, n) => {
                if ui
                    .button("Remove Selection")
                    .on_hover_text("Unlink this selection; nothing else changes")
                    .clicked()
                {
                    self.picked = Some(MenuPick::RemoveSel(OpRef { item, op }, n));
                    ui.close();
                }
            }
            OpKey::GroupSel(item, op, group, n) => {
                if ui
                    .button("Remove From Group")
                    .on_hover_text("Unlink this row from its group; nothing else changes")
                    .clicked()
                {
                    self.picked = Some(MenuPick::RemoveGroupSel(OpRef { item, op }, group, n));
                    ui.close();
                }
            }
            OpKey::SelSlot(..) | OpKey::AddSel(..) | OpKey::AddGroupSel(..) => {
                ui.weak("Pick (Add Selection) to add a selection");
            }
            // No menus of their own (has_row_menu).
            OpKey::Mesh(..) | OpKey::EffectorSlot(..) | OpKey::Effector(..) => {}
            OpKey::Op(item, op) => {
                let r = OpRef { item, op };
                if ui
                    .button("Freeze")
                    .on_hover_text("Bake this op and those below it into the Base Mesh")
                    .clicked()
                {
                    self.picked = Some(MenuPick::Freeze(r, false));
                    ui.close();
                }
                if ui
                    .button("Duplicate and Freeze")
                    .on_hover_text("A new mesh item with this op and those below it baked in")
                    .clicked()
                {
                    self.picked = Some(MenuPick::Freeze(r, true));
                    ui.close();
                }
                ui.separator();
                if ui.button("Delete").clicked() {
                    self.picked = Some(MenuPick::Delete(r));
                    ui.close();
                }
            }
            OpKey::Base(item) => {
                if ui
                    .button("Edit Base Mesh")
                    .on_hover_text("Direct tools edit the Base Mesh; the result shows as a ghost unless Hide is on")
                    .clicked()
                {
                    self.picked = Some(MenuPick::EditBase(item, true));
                    ui.close();
                }
            }
        }
    }
}

impl Operandi {
    /// The Mesh Stack panel body (registered in panel_registry.rs).
    pub(crate) fn mesh_stack_section(&mut self, ui: &mut Ui, _area: Rect) {
        // MFP-16: a selected effector shows the stack of the mesh it drives.
        let Some(item) = self.editor.stack_owner().cloned() else {
            ui.add_space(6.);
            crate::form::rows::note(ui, "Select a mesh item to see its Mesh Stack.");
            return;
        };
        crate::input_devices::key_dispatch::note_mesh_stack_rect(ui.ctx(), ui.clip_rect());
        let mut state = std::mem::take(&mut self.mesh_stack_tree);
        let mut add: Option<String> = None;
        let mut add_open: Option<egui::Rect> = None;
        let editing_base = self.editor.base_edit == Some(item.id);
        let mut base_toggle = None;
        let mut open_graph = false;
        let ghosted = self.editor.ghosted_view(item.id);
        let hidden =
            self.viewport_preferences.ghost_style == crate::viewport_preferences::GhostStyle::Hide;
        let mut ghost_toggles = (None, None);
        tree_list::tool_row(ui, &mut state, false, |ui, side| match side {
            tree_list::Side::Left => {
                ui.gated_ui(
                    None,
                    |ui| {
                        let b = ui.button("Add Operator…").on_hover_text(
                            "Add a mesh operation above the selected row (on top when none is \
                             selected); polygons selected on the Base Mesh become its Select by Index",
                        );
                        if b.clicked() {
                            add_open = Some(b.rect);
                        }
                    },
                );
            }
            tree_list::Side::Right => {
                if item.mesh_stack.is_some() {
                    let r = tree_list::toggle_button(ui, "Base", editing_base).on_hover_text(
                        if editing_base {
                            "Stop editing the Base Mesh"
                        } else {
                            "Edit Base Mesh: direct tools edit the Base Mesh, with the result \
                             drawn as a ghost unless Hide is on"
                        },
                    );
                    if r.clicked() {
                        base_toggle = Some(!editing_base);
                    }
                    ghost_toggles = ghost_buttons(ui, ghosted, hidden);
                    // Plan 4.1: the stack as a graph, on the Schematic
                    // (UIC-04: the tooltip names its command).
                    if ui
                        .button("Graph")
                        .on_hover_text(format!(
                            "Show this Mesh Stack as a graph on the Schematic\noperandi.graph.openLevel level:stack:{}",
                            item.id
                        ))
                        .clicked()
                    {
                        open_graph = true;
                    }
                }
            }
        });
        if open_graph {
            self.stack_open_graph(item.id);
        }
        let evaluated = self.editor.stack_result(item.id);
        let ops = item.mesh_stack.as_ref().map_or(&[][..], |s| &s.ops[..]);
        let mut rows = self.mesh_stack_rows(&item, evaluated.as_ref(), editing_base);
        self.mark_picked_rows(&mut rows);
        let mut hooks = Hooks {
            picked: None,
            groups: self.group_row_keys(&rows),
            group_key: self.group_rows_key(),
        };
        let mut editors = std::mem::take(&mut self.text_editors);
        let events = tree_list::show(ui, &spec(), &mut state, &rows, &mut hooks, &mut editors);
        self.text_editors = editors;
        state.retain(|k| rows.iter().any(|r| r.key == k));
        self.mesh_stack_tree = state;

        // AB-01: Add Operator opens the Add browser.
        if let Some(rect) = add_open {
            let entry = self
                .add_browsers
                .entry(ADD_OPERATOR)
                .or_insert_with(|| (Default::default(), egui::Rect::NOTHING));
            entry.0.open = !entry.0.open;
            entry.1 = rect;
        }
        if let Some(id) = self.show_add_browser(
            ui.ctx(),
            ADD_OPERATOR,
            "Add Mesh Operation",
            operator_catalog(),
        ) {
            add = Some(id);
        }
        if let Some(t) = add {
            self.run(Command::MeshOpCreate(t));
        }
        if let Some(on) = base_toggle {
            self.run(Command::MeshOpEditBase { item: item.id, on });
        }
        self.apply_ghost_toggles(item.id, ghost_toggles);
        self.run_mesh_stack_menu(hooks.picked);
        self.add_falloff_browser(ui.ctx());
        for event in events {
            self.mesh_stack_event(ui, event, ops);
        }
    }

    /// The Mesh Stack list rows, top = last evaluated, Base Mesh last.
    pub(crate) fn mesh_stack_rows(
        &self,
        item: &operandi_core::scene::Item,
        evaluated: Option<&operandi_core::mesh_stack::Evaluated>,
        editing_base: bool,
    ) -> Vec<TreeRow<OpKey>> {
        let ops = item.mesh_stack.as_ref().map_or(&[][..], |s| &s.ops[..]);
        // A driven switch shows as the step runs with it now.
        let mut shown = Cow::Borrowed(ops);
        for (id, on) in step_switch::driven_steps(&self.editor, item.id) {
            if let Some(op) = shown.to_mut().iter_mut().find(|o| o.id == id) {
                op.enabled = on;
            }
        }
        let ops = &shown[..];
        let row_sel = self.editor.meshop_row.filter(|r| r.item == item.id);
        let mut rows = Vec::new();
        let labels = operandi_core::mesh_stack::op_labels(ops);
        // NG-462: unplugged steps sit at the end of the op list; they're
        // listed below Base Mesh, not on top of the stack.
        for (i, op) in ops.iter().enumerate().rev().filter(|(_, o)| !o.unplugged) {
            self.op_rows(
                item,
                op,
                &labels[i],
                evaluated.and_then(|e| e.statuses.get(i)),
                row_sel,
                &mut rows,
            );
        }
        let mut base = TreeRow::new(OpKey::Base(item.id), 0, "Base Mesh", 2);
        base.icon = RowIcon::Icon(icons::Icon::ListMesh);
        base.fixed = true;
        base.style.italic = editing_base;
        base.selected = if row_sel
            == Some(OpRow {
                item: item.id,
                op: None,
            }) {
            Selected::Primary
        } else {
            Selected::No
        };
        base.tip = Some(format!(
            "{} polygons{}",
            item.mesh.faces.len(),
            if editing_base { " · being edited" } else { "" }
        ));
        rows.push(base);
        for (i, op) in ops.iter().enumerate().filter(|(_, o)| o.unplugged) {
            self.op_rows(item, op, &labels[i], None, row_sel, &mut rows);
        }
        // MOL-01, UIC-151: the mesh item's own row on top, its operators
        // and Base Mesh one level in.
        let open = !self.mesh_stack_toggled.closed_meshes.contains(&item.id);
        let mut out = vec![self.mesh_row(item, row_sel.is_none(), open)];
        if open {
            out.extend(rows.into_iter().map(|mut r| {
                r.depth += 1;
                r
            }));
        }
        out
    }

    /// One op's row, and its input rows when it's open.
    fn op_rows(
        &self,
        item: &operandi_core::scene::Item,
        op: &operandi_core::mesh_stack::MeshOp,
        label: &str,
        status: Option<&OpStatus>,
        row_sel: Option<OpRow>,
        rows: &mut Vec<TreeRow<OpKey>>,
    ) {
        let (name, suffix) = op_row_name(op, label);
        // NG-462: off the chain, kept but not evaluated.
        let name = if op.unplugged {
            format!("Unplugged · {name}")
        } else {
            name
        };
        // NG-467a: past the step the stack ends at, in its place but off.
        let past_end = op.past_end && !op.unplugged;
        let suffix = match suffix {
            Some(s) if past_end => Some(format!("{s} · off")),
            None if past_end => Some("· off".to_owned()),
            s => s,
        };
        let mut row = TreeRow::new(OpKey::Op(item.id, op.id), 0, name, 2);
        row.suffix = suffix;
        // Renaming edits the op's own label, not the shown short name.
        row.rename_text = Some(label.to_owned());
        row.icon = op_icon(op.kind.type_id()).map_or(
            RowIcon::Icon(crate::icons::Icon::TreeMesh),
            RowIcon::Operation,
        );
        row.draggable = true;
        row.renamable = true;
        row.double_click_renames = true;
        row.selected = if row_sel
            == Some(OpRow {
                item: item.id,
                op: Some(op.id),
            }) {
            Selected::Primary
        } else {
            Selected::No
        };
        let driven = step_switch::is_driven(&self.editor.scene, item.id, op.id);
        row.style.dimmed = !op.live();
        if let Some(OpStatus::Failed(reason)) = status {
            row.tint = Some(theme::error());
            row.tip = Some(format!("Failed, passed through: {reason}"));
        } else if let Some(OpStatus::Noted(notes)) = status {
            if notes.iter().any(|n| n.problem) {
                row.tint = Some(theme::error());
            }
            row.tip = Some(
                notes
                    .iter()
                    .map(|n| n.text.as_str())
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
        } else if op.unplugged {
            row.tip = Some(
                "Unplugged: kept, not evaluated. Wire it into the chain on the Mesh Stack graph"
                    .into(),
            );
        } else if past_end {
            row.tip = Some(
                "After the step wired to the stack's mesh output: kept, not evaluated. \
                 Click its eye to turn it on, with the steps before it"
                    .into(),
            );
        } else if op.kind.takes_selection() && !op.selection.is_empty() {
            row.tip = Some("Works on its Select by Index".into());
        }
        row.cells[0] = Cell::Toggle {
            on: op.eye(),
            tip: if driven {
                step_switch::DRIVEN.into()
            } else {
                "On or off".into()
            },
            dimmed: driven,
        };
        // MSS-02, MSF-02: its Selection and Falloffs inputs nested
        // under it.
        row.disclosure = self.op_inputs_open(item.id, op);
        rows.push(row);
        if row_open(rows) {
            if op.kind.takes_selection() {
                self.selection_slot_rows(item.id, op, rows);
            }
            self.effector_slot_rows(item.id, op, rows);
            if operandi_core::meshop_tool_chain::takes_falloff(op.kind.type_id()) {
                self.tool_chain_rows(item.id, op, rows);
            }
        }
    }

    /// The mesh item's row at the top of its stack (MOL-01, MOL-05): its
    /// eye is the item's visibility; selected while the mesh is and no
    /// row under it is picked.
    fn mesh_row(
        &self,
        item: &operandi_core::scene::Item,
        no_row_picked: bool,
        open: bool,
    ) -> TreeRow<OpKey> {
        let mut row = TreeRow::new(OpKey::Mesh(item.id), 0, item.name.clone(), 2);
        row.icon = crate::render::item_icons::row_icon(item);
        row.disclosure = Some(open);
        row.fixed = true;
        row.style.dimmed = !item.visible;
        row.cells[0] = Cell::Toggle {
            on: item.visible,
            tip: "Show or hide the mesh".into(),
            dimmed: false,
        };
        row.selected = if no_row_picked && self.editor.scene.selection.item == Some(item.id) {
            Selected::Primary
        } else {
            Selected::No
        };
        row
    }

    /// An effector op's "Effector" group row and its effector item's row
    /// (MOL-04, MOL-05): the group is a plain label; the effector row has
    /// the item's eye and is selected while the effector is (MOL-06).
    fn effector_slot_rows(
        &self,
        item: u64,
        op: &operandi_core::mesh_stack::MeshOp,
        rows: &mut Vec<TreeRow<OpKey>>,
    ) {
        if !operandi_core::meshop_effector::takes_effector(op.kind.type_id()) {
            return;
        }
        let mut slot = TreeRow::new(OpKey::EffectorSlot(item, op.id), 1, "Effector", 2);
        slot.fixed = true;
        slot.tip = Some("The item this operation follows: move, rotate or scale it".into());
        let effector = operandi_core::meshop_effector::effector_of(&op.kind)
            .and_then(|id| self.editor.scene.item(id));
        slot.disclosure = self.slot_open(slot.key, effector.is_some());
        rows.push(slot);
        let Some(fx) = effector.filter(|_| row_open(rows)) else {
            return;
        };
        let mut row = TreeRow::new(OpKey::Effector(item, op.id, fx.id), 2, fx.name.clone(), 2);
        row.icon = crate::render::item_icons::row_icon(fx);
        row.fixed = true;
        row.style.dimmed = !fx.visible;
        row.cells[0] = Cell::Toggle {
            on: fx.visible,
            tip: "Show or hide the effector".into(),
            dimmed: false,
        };
        row.selected = if self.editor.scene.selection.item == Some(fx.id) {
            Selected::Primary
        } else {
            Selected::No
        };
        row.tip =
            Some("Click to select the effector; W, E and R then move, rotate, scale it".into());
        rows.push(row);
    }

    /// Runs what was picked in a Mesh Stack row's right-click menu.
    fn run_mesh_stack_menu(&mut self, picked: Option<MenuPick>) {
        match picked {
            Some(MenuPick::Freeze(op, duplicate)) => {
                self.run(Command::MeshOpFreeze { op, duplicate })
            }
            Some(MenuPick::Delete(r)) => self.run(Command::MeshOpDelete(vec![r])),
            Some(MenuPick::EditBase(id, on)) => self.run(Command::MeshOpEditBase { item: id, on }),
            Some(MenuPick::Unlink(op, falloff)) => {
                self.run(Command::MeshOpFalloff(Box::new(
                    operandi_core::meshop_tool_chain::FalloffEdit::Unlink { op, falloff },
                )));
            }
            Some(MenuPick::RemoveSel(op, n)) => self.remove_selection_row(op, n),
            Some(MenuPick::RemoveGroupSel(op, group, n)) => self.remove_group_row(op, group, n),
            Some(MenuPick::RemoveGroupFalloff(op, group, f)) => {
                self.remove_group_falloff(op, group, f);
            }
            Some(MenuPick::Rows(p)) => match p {
                crate::items::mesh_stack_group_rows_ui::GroupPick::Group(k) => {
                    self.group_list_rows(k)
                }
                crate::items::mesh_stack_group_rows_ui::GroupPick::Ungroup(k) => {
                    self.ungroup_list_row(k);
                }
            },
            None => {}
        }
    }

    /// One event of the Mesh Stack list.
    pub(crate) fn mesh_stack_event(
        &mut self,
        ui: &Ui,
        event: TreeEvent<OpKey>,
        ops: &[operandi_core::mesh_stack::MeshOp],
    ) {
        // MSS-80..82: picking several rows, moving rows between lists,
        // group rows and arrows.
        if self.row_pick_event(&event)
            || self.rows_drop_event(&event)
            || self.selection_group_event(ui, &event)
            || self.falloff_group_event(ui, &event)
        {
            return;
        }
        match event {
            // MSS-94: Ctrl+click on the op of the picked selection row
            // picks both.
            TreeEvent::Click {
                key: OpKey::Op(item, op),
                how: ClickHow::Toggle,
            } if self
                .editor
                .picked_sel_row()
                .is_some_and(|(r, _)| r == OpRef { item, op }) =>
            {
                let (r, n) = self.editor.picked_sel_row().expect("checked");
                self.pick_op_selection_with(r, n, true);
            }
            TreeEvent::Rename { key, name } => self.rename_stack_row(key, &name),
            TreeEvent::Click { key, how: _ } | TreeEvent::DoubleClick(key) => {
                self.mesh_stack_click(ui, key);
            }
            TreeEvent::Disclosure {
                key: OpKey::Mesh(item),
                ..
            } => {
                let closed = &mut self.mesh_stack_toggled.closed_meshes;
                if !closed.remove(&item) {
                    closed.insert(item);
                }
            }
            // MOL-05: the mesh's and the effector's eyes are the items'.
            TreeEvent::Toggle {
                key: OpKey::Mesh(id) | OpKey::Effector(_, _, id),
                ..
            } => {
                let visible = self.editor.scene.item(id).is_some_and(|i| i.visible);
                self.run(Command::SetItemsVisible {
                    items: vec![id],
                    visible: !visible,
                    hides_children: self.mesh_items_preferences.auto_hide_children,
                });
            }
            TreeEvent::Disclosure {
                key: OpKey::Op(item, op),
                ..
            } => {
                let shown = ops.iter().find(|o| o.id == op);
                if let Some(open) = shown.and_then(|o| self.op_inputs_open(item, o)) {
                    self.mesh_stack_toggled.op_open.insert((item, op), !open);
                }
            }
            TreeEvent::Disclosure {
                key: key @ (OpKey::SelSlot(..) | OpKey::EffectorSlot(..) | OpKey::Chain(..)),
                ..
            } => {
                let closed = &mut self.mesh_stack_toggled.closed_slots;
                if !closed.remove(&key) {
                    closed.insert(key);
                }
            }
            TreeEvent::Toggle {
                key: OpKey::Op(item, op),
                ..
            } => {
                let on = ops.iter().find(|o| o.id == op).is_some_and(|o| o.eye());
                self.run(Command::MeshOpEnable {
                    op: OpRef { item, op },
                    on: !on,
                });
            }
            // #118 F-2: a falloff row's eye is its Enable.
            TreeEvent::Toggle {
                key: OpKey::Falloff(item, op, falloff),
                ..
            } => {
                let on = ops
                    .iter()
                    .find(|o| o.id == op)
                    .and_then(|o| o.falloffs.iter().find(|l| l.falloff == falloff))
                    .is_some_and(|l| l.enable);
                self.run(Command::MeshOpFalloff(Box::new(
                    operandi_core::meshop_tool_chain::FalloffEdit::SetRow {
                        op: OpRef { item, op },
                        falloff,
                        enable: Some(!on),
                        invert: None,
                        blend: None,
                    },
                )));
            }
            // MSS-10: a selection row's eye is its Enable.
            TreeEvent::Toggle {
                key: OpKey::Sel(item, op, n),
                ..
            } => self.toggle_selection_row(OpRef { item, op }, n),
            TreeEvent::Drop { keys, at, .. } if matches!(keys.as_slice(), [OpKey::Sel(..)]) => {
                self.drop_selection_row(&keys, at);
            }
            // #118 F-8: a falloff row dropped among its own op's rows.
            TreeEvent::Drop { keys, at, .. } if matches!(keys.as_slice(), [OpKey::Falloff(..)]) => {
                self.drop_falloff_row(&keys, at, ops);
            }
            TreeEvent::Drop { keys, at, .. } => self.drop_op_row(&keys, at, ops),
            _ => {}
        }
    }

    /// A click on a Mesh Stack row: selects it, or opens Add Falloff.
    fn mesh_stack_click(&mut self, ui: &Ui, key: OpKey) {
        let row = match key {
            OpKey::Op(item, op)
            | OpKey::Chain(item, op)
            | OpKey::SelSlot(item, op)
            | OpKey::EffectorSlot(item, op) => OpRow { item, op: Some(op) },
            // MOL-01: the mesh row selects the mesh itself.
            OpKey::Mesh(item) => {
                self.run(Command::MeshOpSelect(None));
                self.run(Command::SelectItem(Some(item)));
                return;
            }
            // MOL-06: the effector row selects the effector item.
            OpKey::Effector(_, _, fx) => {
                self.select_effector(fx);
                return;
            }
            OpKey::Sel(item, op, n) => {
                self.pick_op_selection(OpRef { item, op }, n);
                return;
            }
            OpKey::GroupSel(item, op, group, n) => {
                self.pick_group_row(OpRef { item, op }, group, n);
                return;
            }
            OpKey::GroupFalloff(item, op, group, falloff) => {
                self.pick_group_falloff(OpRef { item, op }, group, falloff);
                return;
            }
            // Handled with the group events.
            OpKey::AddGroupSel(..) | OpKey::AddGroupFalloff(..) => return,
            OpKey::AddSel(item, op) => {
                let at = ui
                    .ctx()
                    .pointer_latest_pos()
                    .unwrap_or_else(|| ui.max_rect().center());
                self.run(Command::MeshOpSelect(Some(OpRow { item, op: Some(op) })));
                self.open_add_selection(
                    OpRef { item, op },
                    egui::Rect::from_center_size(at, egui::vec2(1., 1.)),
                );
                return;
            }
            OpKey::Base(item) => {
                // MSS-107: the Base Mesh row of a stack is Edit Base Mesh.
                if self.editor.base_edit != Some(item)
                    && self
                        .editor
                        .scene
                        .item(item)
                        .is_some_and(|i| i.mesh_stack.is_some())
                {
                    self.run(Command::MeshOpEditBase { item, on: true });
                    return;
                }
                OpRow { item, op: None }
            }
            OpKey::Falloff(item, op, falloff) => {
                self.pick_op_falloff(OpRef { item, op }, falloff);
                return;
            }
            OpKey::AddFalloff(item, op) => {
                let at = ui
                    .ctx()
                    .pointer_latest_pos()
                    .unwrap_or_else(|| ui.max_rect().center());
                self.run(Command::MeshOpSelect(Some(OpRow { item, op: Some(op) })));
                self.open_add_falloff(
                    OpRef { item, op },
                    egui::Rect::from_center_size(at, egui::vec2(1., 1.)),
                );
                return;
            }
        };
        if matches!(key, OpKey::Op(..)) {
            // MSH-19: picking it again turns its drags back on.
            self.mesh_op_drag_off = None;
            self.mesh_stack_falloff = None;
            self.mesh_stack_toggled.selection = None;
        }
        self.run(Command::MeshOpSelect(Some(row)));
    }

    /// A falloff row dropped among its own op's rows (#118 F-8).
    fn drop_falloff_row(
        &mut self,
        keys: &[OpKey],
        at: DropAt<OpKey>,
        ops: &[operandi_core::mesh_stack::MeshOp],
    ) {
        let [OpKey::Falloff(item, op, falloff)] = keys else {
            return;
        };
        let Some(rows) = ops.iter().find(|o| o.id == *op).map(|o| &o.falloffs) else {
            return;
        };
        let index_of = |f: u64| rows.iter().position(|l| l.falloff == f);
        // Rows show top = last evaluated, as ops do. Falloff
        // rows are fixed, so a drop on one lands below it, and
        // one on the Falloffs row above them goes to the top.
        let target = match at {
            DropAt::After(OpKey::Chain(i, o)) | DropAt::On(OpKey::Chain(i, o))
                if (i, o) == (*item, *op) =>
            {
                Some(rows.len())
            }
            DropAt::Before(OpKey::Falloff(i, o, g)) | DropAt::On(OpKey::Falloff(i, o, g))
                if (i, o) == (*item, *op) =>
            {
                index_of(g).map(|n| n + 1)
            }
            DropAt::After(OpKey::Falloff(i, o, g)) if (i, o) == (*item, *op) => index_of(g),
            _ => None,
        };
        if let (Some(mut to), Some(from)) = (target, index_of(*falloff)) {
            if to > from {
                to -= 1;
            }
            self.run(Command::MeshOpFalloff(Box::new(
                operandi_core::meshop_tool_chain::FalloffEdit::Move {
                    op: OpRef {
                        item: *item,
                        op: *op,
                    },
                    falloff: *falloff,
                    position: to,
                },
            )));
        }
    }

    /// An op row dropped in the list: moves it in the stack (MO-21).
    fn drop_op_row(
        &mut self,
        keys: &[OpKey],
        at: DropAt<OpKey>,
        ops: &[operandi_core::mesh_stack::MeshOp],
    ) {
        // Rows show top = last evaluated, so "before" a row in the
        // list is above it in the stack (MO-21).
        let index_of = |op: u64| ops.iter().position(|o| o.id == op);
        let target = match at {
            DropAt::Before(OpKey::Op(_, o)) | DropAt::On(OpKey::Op(_, o)) => {
                index_of(o).map(|i| i + 1)
            }
            DropAt::After(OpKey::Op(_, o)) => index_of(o),
            DropAt::Before(OpKey::Base(_)) | DropAt::End => Some(0),
            _ => None,
        };
        if let (Some(mut to), [OpKey::Op(item, op)]) = (target, keys)
            && let Some(from) = index_of(*op)
        {
            if to > from {
                to -= 1;
            }
            self.run(Command::MeshOpMove {
                op: OpRef {
                    item: *item,
                    op: *op,
                },
                position: to,
            });
        }
    }

    /// The active mesh and its selected op row, when an op is selected.
    pub(crate) fn selected_mesh_op(&self) -> Option<(operandi_core::scene::Item, u64)> {
        let item = self.editor.stack_owner()?;
        let row = self.editor.meshop_row.filter(|r| r.item == item.id)?;
        Some((item.clone(), row.op?))
    }

    /// The Properties panel body for the selected op: its own tab, or
    /// one of its falloffs' tabs (MSF-04).
    pub(crate) fn mesh_op_properties_panel(&mut self, ui: &mut Ui, tab: &str) {
        let Some((item, op)) = self.selected_mesh_op() else {
            // MSS-95: a selection row picked on its own.
            if let Some((r, n)) = self.picked_row_alone() {
                self.selection_row_tab(ui, r, n);
            }
            return;
        };
        let r = OpRef { item: item.id, op };
        if let Some((_, n)) = self.op_selection_tabs().into_iter().find(|(n, _)| n == tab) {
            self.selection_row_tab(ui, r, n);
        } else if let Some((_, falloff)) =
            self.op_falloff_tabs().into_iter().find(|(n, _)| n == tab)
        {
            self.falloff_item_rows(ui, falloff, Some(r));
        } else {
            let evaluated = self.editor.stack_result(item.id);
            self.mesh_op_properties(ui, &item, evaluated.as_ref());
        }
    }

    /// The selected op's Properties (MO-19). A drag is one undo step.
    /// MSS-102/104: Ghosted view is the stack's own switch; Hide is the
    /// Ghosted Mesh Drawing preference's style (on = Hide, off = Shade).
    pub(crate) fn apply_ghost_toggles(
        &mut self,
        item: u64,
        (ghost, hide): (Option<bool>, Option<bool>),
    ) {
        use crate::viewport_preferences::GhostStyle;
        if let Some(on) = ghost {
            self.editor.set_ghosted_view(item, on);
        }
        if let Some(on) = hide {
            let style = if on {
                GhostStyle::Hide
            } else {
                GhostStyle::Shade
            };
            self.set_ghost_style(style);
        }
    }

    /// Sets Ghosted Mesh Drawing's Drawing Style and saves it.
    pub(crate) fn set_ghost_style(&mut self, style: crate::viewport_preferences::GhostStyle) {
        use crate::prefs_file::PrefsFile;
        self.viewport_preferences.ghost_style = style;
        if let Err(error) = self
            .viewport_preferences
            .save(&self.environment.paths().viewport_display())
        {
            self.status = format!("Preference changed; could not save it: {error}");
        }
    }

    fn mesh_op_properties(
        &mut self,
        ui: &mut Ui,
        item: &operandi_core::scene::Item,
        evaluated: Option<&operandi_core::mesh_stack::Evaluated>,
    ) {
        use crate::form::rows;
        let Some(OpRow {
            op: Some(op_id), ..
        }) = self.editor.meshop_row.filter(|r| r.item == item.id)
        else {
            if self.editor.base_edit == Some(item.id) {
                rows::note(
                    ui,
                    "Editing the Base Mesh: direct tools change it and the stack re-runs on top. \
                     The full result is drawn as a ghost unless Hide is on.",
                );
            }
            return;
        };
        self.op_properties(ui, item, op_id, evaluated);
    }

    /// MU-16: a muscle item's Properties show its Muscle step, so its
    /// settings are there when the item is selected, not only when the
    /// step is picked in the Mesh Stack.
    pub(crate) fn muscle_item_properties(
        &mut self,
        ui: &mut Ui,
        item: &operandi_core::scene::Item,
    ) {
        let Some((op, _)) = operandi_core::muscle::muscle_op(&self.editor.scene, item.id) else {
            return;
        };
        let evaluated = self.editor.stack_result(item.id);
        self.op_properties(ui, item, op, evaluated.as_ref());
    }

    /// Op `op_id` of `item`'s stack as Properties rows.
    fn op_properties(
        &mut self,
        ui: &mut Ui,
        item: &operandi_core::scene::Item,
        op_id: u64,
        evaluated: Option<&operandi_core::mesh_stack::Evaluated>,
    ) {
        use crate::form::rows;
        let Some(stack) = item.mesh_stack.as_ref() else {
            return;
        };
        let Some(index) = stack.index_of(op_id) else {
            return;
        };
        let op = &stack.ops[index];
        let r = OpRef {
            item: item.id,
            op: op_id,
        };
        if let Some(OpStatus::Failed(reason)) = evaluated.and_then(|e| e.statuses.get(index)) {
            ui.colored_label(theme::error(), format!("Failed, passed through: {reason}"));
        }
        // UIC-151: a step whose kit became available uses the regular stack row and form.
        let kind = op.kind.revived();
        if let OpKind::Placeholder { reason, .. } = kind.as_ref() {
            rows::note(ui, reason);
            return;
        }
        let Some(def) = kind.def() else {
            return;
        };
        let values = def.shown(kind.values());
        let defaults = def.shown(def.starting_values());
        let lists = self.field_lists(item, &*def, &values);
        let mut open_editor: Option<(String, String)> = None;
        let mut changes = serde_json::Map::new();
        let mut picked_row = None;
        let mut selop_open: Option<egui::Rect> = None;
        let mut dragged = false;
        let mut blend_commands = Vec::new();
        let mut blend_dragged = false;
        let mut links = std::mem::take(&mut self.step_links);
        rows::scope(ui, "mesh-op-properties", |ui| {
            let title = operandi_core::mesh_stack::op_labels(&stack.ops)[index].clone();
            rows::section(ui, &title, false, |ui| {
                if op.name.is_some() {
                    rows::value(ui, "Type", def.label());
                }
                // The form comes from the op's type (KIT-4: kits describe
                // their forms, the app draws them).
                let mut linked = FormLinks {
                    links: &mut links,
                    form: def.id(),
                    owner: step_owner(r),
                    fields: def.fields(),
                    values: &values,
                };
                for (at, f) in def.fields().iter().enumerate() {
                    let key: &str = &f.key;
                    if f.kind == FieldKind::Hidden || def.field_replaced(key, &values) {
                        continue;
                    }
                    let label: &str = &f.label;
                    let value = values.get(key).cloned().unwrap_or_default();
                    let default = defaults.get(key).cloned().unwrap_or_default();
                    let tip = format!("{label} ({key})");
                    let why = def.field_unavailable(key, &values);
                    // MU-70, UIC-112: Tension and Bulge hold keys, so their
                    // rows get the status light, the key click and menu.
                    if def.id() == operandi_core::muscle::MUSCLE_OP
                        && let Some(channel) = operandi_core::muscle::key_channel(key)
                    {
                        self.anim_row_keys(
                            &[operandi_core::animation::ChannelKey::new(item.id, channel)],
                            value != default,
                        );
                    } else if is_number_field(&f.kind)
                        && let Some(light) = self.op_row_light(item.id, op_id, key)
                    {
                        // OH-01/OH-31, UIC-326: every number value of an
                        // op is a channel, so its row keys and hauls.
                        light.apply(value != default);
                    }
                    let row = FieldRow {
                        key,
                        label,
                        value: &value,
                        default: &default,
                        tip: &tip,
                    };
                    let response = ui
                        .gated_ui(why.as_deref(), |ui| {
                            let link = linked.row(at);
                            let edited = (&mut changes, &mut open_editor);
                            op_field_row(ui, &f.kind, &row, &lists, edited, link)
                        })
                        .inner;
                    if response.changed() {
                        // UIC-56/57: a linked X/Y/Z row takes the others along.
                        let greyed = |key: &str| def.field_unavailable(key, &values).is_some();
                        linked.spread(ui, at, greyed, &mut changes);
                    }
                    dragged |= response.dragged();
                }
            });
            let status = evaluated.and_then(|e| e.statuses.get(index));
            let (commands, blend_drag, python_drag) =
                self.op_type_sections(ui, item, op_id, def.id(), &values, status, &mut changes);
            (blend_commands, blend_dragged) = (commands, blend_drag);
            dragged |= python_drag;
            if op.kind.takes_selection() {
                (picked_row, selop_open) = self.op_selection_section(ui, op);
            }
        });
        self.step_links = links;
        let op_label = operandi_core::mesh_stack::op_labels(&stack.ops)[index].clone();
        self.apply_op_edits(
            ui,
            r,
            &op_label,
            OpEdits {
                changes,
                dragged,
                picked_row,
                selop_open,
                open_editor,
                blend_commands,
                blend_dragged,
            },
        );
    }

    /// The numbers on step `r`'s form (the value strip watches them).
    pub(crate) fn step_numbers(&self, r: OpRef) -> Vec<StripNumber> {
        let Some((kind, _)) = self.step_kind(r) else {
            return Vec::new();
        };
        let Some(def) = kind.def() else {
            return Vec::new();
        };
        field_numbers(def.fields(), &def.shown(kind.values()))
    }

    /// Step `r`'s kind and name in its list.
    fn step_kind(&self, r: OpRef) -> Option<(OpKind, String)> {
        let stack = self.editor.scene.item(r.item)?.mesh_stack.as_ref()?;
        let index = stack.index_of(r.op)?;
        let name = operandi_core::mesh_stack::op_labels(&stack.ops)[index].clone();
        Some((stack.ops[index].kind.revived().into_owned(), name))
    }

    /// Fields `keys` of step `r`'s form side by side, each `width` wide
    /// (the value strip). Edits go the same way as the Properties rows'.
    pub(crate) fn step_strip_fields(&mut self, r: OpRef, ui: &mut Ui, keys: &[String], width: f32) {
        let Some((kind, name)) = self.step_kind(r) else {
            return;
        };
        let Some(def) = kind.def() else {
            return;
        };
        let values = def.shown(kind.values());
        let (changes, dragged) = strip_rows(
            ui,
            FormLinks {
                links: &mut self.step_links,
                form: def.id(),
                owner: step_owner(r),
                fields: def.fields(),
                values: &values,
            },
            &def.shown(def.defaults()),
            |key, values| def.field_unavailable(key, values),
            keys,
            width,
        );
        let edits = OpEdits {
            changes,
            dragged,
            picked_row: None,
            selop_open: None,
            open_editor: None,
            blend_commands: Vec::new(),
            blend_dragged: false,
        };
        self.apply_op_edits(ui, r, &name, edits);
    }

    /// The scene lists `def`'s link and font rows need.
    pub(crate) fn field_lists(
        &self,
        item: &operandi_core::scene::Item,
        def: &dyn operandi_core::meshop_types::OpDef,
        values: &serde_json::Value,
    ) -> FieldLists {
        // Other items a link can name (SAFE-07 refuses loops when set).
        let mut meshes: Vec<(u64, String)> = self
            .editor
            .scene
            .items
            .iter()
            // Group locators too: a group links all its meshes (Boolean).
            .filter(|i| (i.is_mesh() || i.is_group_locator()) && i.kit.is_none() && i.id != item.id)
            .map(|i| (i.id, i.name.clone()))
            .collect();
        // Merge Meshes takes item groups as well (#3034).
        let merges = def.id() == operandi_core::mesh_stack_items::MERGE_MESHES_OP;
        let mut layers = Vec::new();
        if merges {
            let groups = self.editor.scene.groups.iter();
            meshes.extend(groups.map(|g| (g.id, format!("{} (group)", g.name))));
            meshes.sort_by_cached_key(|(_, name)| name.to_lowercase()); // MMS-70
            layers = operandi_core::merge_sources::mesh_layer_choices(&self.editor.scene, values);
        }
        // Items of any kind, for a value that reads an item's place
        // (Muscle's Start and End, MU-10). Listed only when asked for.
        let any_items: Vec<(u64, String)> =
            if def.fields().iter().any(|f| f.kind == FieldKind::AnyItem) {
                self.editor
                    .scene
                    .items
                    .iter()
                    .filter(|i| i.kit.is_none() && i.id != item.id)
                    .map(|i| (i.id, i.name.clone()))
                    .collect()
            } else {
                Vec::new()
            };
        // Font rows list the computer's fonts (#161); read only when asked.
        let font_names = if def.fields().iter().any(|f| f.kind == FieldKind::Font) {
            step_font_names(def.id())
        } else {
            Vec::new()
        };
        // Plain Locators, for a Locators field (Geodesic Weight's start
        // locators, MFP-Q7). Listed only when asked for.
        let locators: Vec<(u64, String)> =
            if def.fields().iter().any(|f| f.kind == FieldKind::Locators) {
                self.editor
                    .scene
                    .items
                    .iter()
                    .filter(|i| i.is_plain_locator() && i.kit.is_none())
                    .map(|i| (i.id, i.name.clone()))
                    .collect()
            } else {
                Vec::new()
            };
        let materials = if def.fields().iter().any(|f| names_a_material(&f.key)) {
            self.editor.scene.material_names()
        } else {
            Vec::new()
        };
        FieldLists {
            meshes,
            any_items,
            locators,
            font_names,
            layers,
            bottom_up: merges,
            materials,
        }
    }

    /// The sections only some op types have (Wrap, Muscle, Python, Cage,
    /// Cable, MeshBlend, Stash). Returns MeshBlend's commands, whether they were
    /// a drag, and whether a Python row was dragged.
    #[allow(clippy::too_many_arguments)]
    fn op_type_sections(
        &mut self,
        ui: &mut Ui,
        item: &operandi_core::scene::Item,
        op_id: u64,
        def_id: &str,
        values: &serde_json::Value,
        status: Option<&OpStatus>,
        changes: &mut serde_json::Map<String, serde_json::Value>,
    ) -> (Vec<Command>, bool, bool) {
        use crate::form::rows;
        let mut dragged = false;
        let mut blend_commands = Vec::new();
        let mut blend_dragged = false;
        if def_id == operandi_core::meshop_tool_pipe::FALLOFF_ID {
            rows::note(
                ui,
                "Falloff steps are retired: add a falloff with (Add Falloff) under the \
                 operation it should shape, and delete this step.",
            );
        }
        if let Some(why) =
            operandi_core::merge_sources::idle_group(&self.editor.scene, def_id, values)
        {
            rows::note(ui, &why);
        }
        if def_id == operandi_core::meshop_bend_box::BEND_BOX_ID {
            let op = OpRef {
                item: item.id,
                op: op_id,
            };
            if let Err(why) = crate::deformers::bend_box_step_panel::section(
                ui,
                &self.editor,
                op,
                values,
                changes,
            ) {
                self.status = why;
            }
        }
        if def_id == operandi_core::meshop_spiral::SPIRAL_ID
            && let Err(why) = crate::spiral_step_panel::section(ui, values, changes)
        {
            self.status = why;
        }
        if def_id == operandi_core::meshop_wrap::WRAP_ID
            && let Some(e) = wrap_section(ui, &self.editor.scene, values, item.id, op_id, changes)
        {
            self.status = e;
        }
        if def_id == operandi_core::muscle::MUSCLE_OP
            && let Some(e) = muscle_section(ui, &self.editor.scene, item.id, op_id, changes)
        {
            self.status = e;
        }
        if def_id == operandi_core::meshop_python::PYTHON_MESHOP {
            let light = |name: &str| self.op_row_light(item.id, op_id, name);
            dragged |= crate::python_meshop_ui::sections(
                ui,
                (item.id, op_id),
                values,
                status,
                &self.editor.mesh_stack,
                changes,
                &light,
            );
        }
        // DI-02: a deformer's Influence picks the points it moves.
        if operandi_core::meshop_types::op_def(def_id).is_some_and(|d| d.has_influence()) {
            let result = self.editor.stack_result(item.id);
            let mut meshes: Vec<&operandi_core::Mesh> = vec![&item.mesh];
            meshes.extend(result.as_ref().map(|e| &*e.mesh));
            crate::items::deformer_influence_ui::section(ui, &meshes, values, changes);
        }
        if let Some(bind) = crate::cage_ui::binder(def_id)
            && let Some(e) = crate::cage_ui::section(
                ui,
                &self.editor.scene,
                values,
                item.id,
                op_id,
                bind,
                changes,
            )
        {
            self.status = e;
        }
        if def_id == operandi_core::meshop_cable_sim::ID
            && let Some(e) = crate::cable_sim_ui::section(
                ui,
                &self.editor.scene,
                values,
                item.id,
                op_id,
                changes,
            )
        {
            self.status = e;
        }
        if def_id == operandi_core::meshop_cable_geometry::ID {
            crate::cable_sim_ui::geometry_section(ui, status, changes);
        }
        if def_id == operandi_core::meshblend::MESHBLEND_OP {
            (blend_commands, blend_dragged) =
                blend_sections(ui, &self.editor.scene, item, status, &mut self.strip_pick);
        }
        if def_id == operandi_core::meshop_stash::STASH_ID {
            let stored = item
                .mesh_stack
                .as_ref()
                .and_then(|s| s.ops.iter().find(|o| o.id == op_id))
                .and_then(|o| o.stash.as_ref())
                .map(|m| m.faces.len());
            let r = OpRef {
                item: item.id,
                op: op_id,
            };
            if let Some(clear) = crate::items::meshop_stash_ui::section(ui, stored) {
                match operandi_core::meshop_stash::stash_command(&self.editor, r, clear) {
                    Ok(c) => blend_commands.push(c),
                    Err(e) => self.status = e,
                }
            }
        }
        (blend_commands, blend_dragged, dragged)
    }

    /// The op's Selection section: its selection rows (MSS-03). Select
    /// by Index's buttons are on that row's own tab (MSS-96, #494).
    /// Returns the row picked and where Add Selection was clicked.
    fn op_selection_section(
        &self,
        ui: &mut Ui,
        op: &operandi_core::mesh_stack::MeshOp,
    ) -> (Option<usize>, Option<egui::Rect>) {
        use crate::form::rows;
        let mut picked_row = None;
        let mut selop_open = None;
        rows::section(ui, "Selection", false, |ui| {
            // MSS-03: each row's settings are on its own tab.
            (picked_row, selop_open) = self.op_selection_list(ui, op);
        });
        (picked_row, selop_open)
    }

    /// Runs what the op's Properties changed this frame. A drag is one
    /// undo step.
    fn apply_op_edits(&mut self, ui: &Ui, r: OpRef, op_label: &str, edits: OpEdits) {
        let OpEdits {
            changes,
            dragged,
            picked_row,
            selop_open,
            open_editor,
            blend_commands,
            blend_dragged,
        } = edits;
        if !blend_commands.is_empty() {
            // One undo step per drag, as for the form's own fields.
            let dragging = blend_dragged || ui.input(|i| i.pointer.any_down());
            let gesture = match self.mesh_stack_gesture {
                Some(g) if dragging => g,
                _ => crate::colour_field::next_gesture(),
            };
            self.mesh_stack_gesture = dragging.then_some(gesture);
            let previous = self.editor.history.undo_fold.replace(gesture);
            for c in blend_commands {
                self.run(c);
            }
            self.editor.history.undo_fold = previous;
        }
        if let Some((key, label)) = open_editor {
            let title = format!("{} · {label}", op_label);
            self.open_text_editor(r, &key, title);
        }
        // MSS-03, MSS-20: a row's tab, or the Add Selection browser.
        // MSS-95: from the op's tab, the row is picked with its op.
        if let Some(n) = picked_row {
            self.pick_op_selection_with(r, n, true);
        }
        if let Some(rect) = selop_open {
            self.open_add_selection(r, rect);
        }
        if changes.is_empty() {
            if !ui.input(|i| i.pointer.any_down()) {
                self.mesh_stack_gesture = None;
            }
            return;
        }
        // One undo step per drag (SAFE-13).
        let dragging = dragged || ui.input(|i| i.pointer.any_down());
        let gesture = match self.mesh_stack_gesture {
            Some(g) if dragging => g,
            _ => crate::colour_field::next_gesture(),
        };
        self.mesh_stack_gesture = dragging.then_some(gesture);
        let previous = self.editor.history.undo_fold.replace(gesture);
        self.run(Command::MeshOpSet {
            op: r,
            values: changes,
        });
        self.editor.history.undo_fold = previous;
    }
}

/// One form row's identity and values (the op's field, as read).
pub(crate) struct FieldRow<'a> {
    pub(crate) key: &'a str,
    pub(crate) label: &'a str,
    pub(crate) value: &'a serde_json::Value,
    pub(crate) default: &'a serde_json::Value,
    pub(crate) tip: &'a str,
}

/// The scene lists a form's link and font rows choose from.
pub(crate) struct FieldLists {
    /// Other items a link can name (SAFE-07 refuses loops when set).
    pub(crate) meshes: Vec<(u64, String)>,
    /// Items of any kind (Muscle's Start and End, MU-10).
    any_items: Vec<(u64, String)>,
    /// Plain Locators (a Locators field, MFP-Q7).
    locators: Vec<(u64, String)>,
    /// The computer's fonts (#161).
    font_names: Vec<String>,
    /// Merge Meshes' Mesh Layers: saved text and label.
    pub(crate) layers: Vec<(String, String)>,
    /// The linked items read from the bottom up, as Merge Meshes' (MMS-14).
    bottom_up: bool,
    /// The scene's materials, for a step that names one (#3236).
    materials: Vec<String>,
}

/// A field drawn as a number row (a count, a distance, an angle, a
/// percentage or a plain number): the rows that take a haul cell.
pub(crate) fn is_number_field(kind: &FieldKind) -> bool {
    matches!(
        kind,
        FieldKind::Count { .. }
            | FieldKind::Number
            | FieldKind::Distance
            | FieldKind::Angle
            | FieldKind::Percent
    )
}

/// The number fields among `fields` with their `values`, named as they
/// stand alone, for the value strip.
pub(crate) fn field_numbers(
    fields: &[operandi_core::meshop_types::Field],
    values: &serde_json::Value,
) -> Vec<StripNumber> {
    let mut group = None;
    fields
        .iter()
        .filter(|f| is_number_field(&f.kind))
        .filter_map(|f| {
            let label = crate::tool_form::label_alone(&f.label, &mut group);
            let value = values.get(&*f.key)?.as_f64()?;
            Some(StripNumber::new(&f.key, label, value))
        })
        .collect()
}

/// The value strip's boxes for number fields `keys` of a step or its
/// effector, each `width` wide. Returns what was changed and whether a box
/// was dragged. `form` has the fields, their values and their links, which
/// count here too (their buttons stay in Properties).
pub(crate) fn strip_rows(
    ui: &mut Ui,
    mut form: FormLinks<'_>,
    defaults: &serde_json::Value,
    why: impl Fn(&str, &serde_json::Value) -> Option<String>,
    keys: &[String],
    width: f32,
) -> (serde_json::Map<String, serde_json::Value>, bool) {
    let (fields, values) = (form.fields, form.values);
    let mut changes = serde_json::Map::new();
    let mut dragged = false;
    for n in field_numbers(fields, values) {
        if !keys.contains(&n.key) {
            continue;
        }
        let Some(at) = fields.iter().position(|f| *f.key == *n.key) else {
            continue;
        };
        let f = &fields[at];
        let value = values.get(&n.key).cloned().unwrap_or_default();
        let default = defaults.get(&n.key).cloned().unwrap_or_default();
        let row = FieldRow {
            key: &n.key,
            label: &n.label,
            value: &value,
            default: &default,
            tip: "",
        };
        let size = vec2(width, crate::option_row::ROW_HEIGHT);
        let greyed = why(&n.key, values);
        ui.allocate_ui_with_layout(size, Layout::top_down(Align::Min), |ui| {
            ui.set_width(width);
            crate::form::rows::scope(ui, &format!("value-strip-{}", n.key), |ui| {
                crate::form::captions::with(ui, |ui| {
                    let link = match form.row(at) {
                        RowLink::Off => RowLink::Off,
                        _ => RowLink::Room,
                    };
                    let drawn = ui.gated_ui(greyed.as_deref(), |ui| {
                        number_field_row(ui, &f.kind, &row, &mut changes, link)
                    });
                    dragged |= drawn.inner.dragged();
                    if drawn.inner.changed() {
                        let greyed = |key: &str| why(key, values).is_some();
                        form.spread(ui, at, greyed, &mut changes);
                    }
                });
            });
        });
    }
    (changes, dragged)
}

/// The step `r` as its links' owner ([`FormLinks::owner`]).
fn step_owner(r: OpRef) -> String {
    format!("step {}.{}", r.item, r.op)
}

/// The keys of the steps' fields that hold one material's name.
pub(crate) const MATERIAL_KEYS: [&str; 6] = [
    "conductorMaterial",
    "matName",
    "material",
    "materialName",
    "materialTag",
    "tieMaterial",
];

/// Whether a step's field `key` names a material, so its row lists the
/// scene's.
fn names_a_material(key: &str) -> bool {
    MATERIAL_KEYS.contains(&key)
}

/// A step's material name: typed, or picked from the scene's `materials`.
fn material_row(
    ui: &mut Ui,
    row: &FieldRow,
    materials: &[String],
    changes: &mut serde_json::Map<String, serde_json::Value>,
) -> egui::Response {
    let mut name = row.value.as_str().unwrap_or_default().to_string();
    let default = row.default.as_str().unwrap_or_default();
    let names = materials.to_vec();
    let r = crate::form::rows::text_pick_d(ui, row.label, &mut name, default, names, row.tip);
    if r.changed() {
        changes.insert(row.key.into(), name.into());
    }
    r
}

/// One row of an op's form, drawn by its field kind. Returns its edits in
/// the changes and the text editor to open.
fn op_field_row(
    ui: &mut Ui,
    kind: &FieldKind,
    row: &FieldRow,
    lists: &FieldLists,
    (changes, open_editor): (
        &mut serde_json::Map<String, serde_json::Value>,
        &mut Option<(String, String)>,
    ),
    link: RowLink<'_>,
) -> egui::Response {
    match kind {
        _ if is_number_field(kind) => number_field_row(ui, kind, row, changes, link),
        FieldKind::Text if names_a_material(row.key) => {
            material_row(ui, row, &lists.materials, changes)
        }
        FieldKind::Check | FieldKind::Choice(_) | FieldKind::Text => {
            plain_field_row(ui, kind, row, changes)
        }
        _ => linked_field_row(ui, kind, row, lists, changes, open_editor),
    }
}

/// Check, choice, count, text and number rows.
pub(crate) fn plain_field_row(
    ui: &mut Ui,
    kind: &FieldKind,
    row: &FieldRow,
    changes: &mut serde_json::Map<String, serde_json::Value>,
) -> egui::Response {
    use crate::form::rows;
    let FieldRow {
        key,
        label,
        value,
        default,
        tip,
    } = *row;
    match kind {
        _ if is_number_field(kind) => number_field_row(ui, kind, row, changes, RowLink::Off),
        FieldKind::Check => {
            let mut on = value.as_bool().unwrap_or(false);
            let d = default.as_bool().unwrap_or(false);
            let r = rows::check_d(ui, label, &mut on, d, tip);
            if r.changed() {
                changes.insert(key.into(), on.into());
            }
            r
        }
        FieldKind::Choice(names) => {
            let mut i = value.as_u64().unwrap_or(0) as usize;
            let d = default.as_u64().unwrap_or(0) as usize;
            let options: Vec<(usize, &str)> = names
                .iter()
                .enumerate()
                .map(|(i, n)| (i, n.as_ref()))
                .collect();
            let r = rows::choice_d(ui, label, &mut i, &d, &options, tip);
            if r.changed() {
                changes.insert(key.into(), (i as u64).into());
            }
            r
        }
        FieldKind::Text => {
            let mut t = value.as_str().unwrap_or_default().to_string();
            let d = default.as_str().unwrap_or_default();
            let r = rows::text_d(ui, label, &mut t, d, tip);
            if r.changed() {
                changes.insert(key.into(), t.into());
            }
            r
        }
        _ => ui.label(""),
    }
}

/// A count, distance, angle, percentage or plain number row, with its
/// X/Y/Z group's `link`.
pub(crate) fn number_field_row(
    ui: &mut Ui,
    kind: &FieldKind,
    row: &FieldRow,
    changes: &mut serde_json::Map<String, serde_json::Value>,
    link: RowLink<'_>,
) -> egui::Response {
    use crate::form::Unit;
    let (value, default) = (row.value, row.default);
    if let FieldKind::Count { min, max } = kind {
        let mut n = value.as_u64().unwrap_or(0) as u32;
        let d = default.as_u64().unwrap_or(0) as u32;
        let r = link.number(
            ui,
            row.key,
            row.label,
            &mut n,
            d,
            Unit::Count,
            *min..=*max,
            row.tip,
        );
        if r.changed() {
            changes.insert(row.key.into(), n.into());
        }
        return r;
    }
    let (unit, shown, back): (Unit, Convert, Convert) = match kind {
        FieldKind::Angle => (Unit::Angle, f64::to_degrees, f64::to_radians),
        FieldKind::Percent => (Unit::Percent, |v| v * 100., |v| v / 100.),
        FieldKind::Number => (Unit::Scalar, |v| v, |v| v),
        _ => (Unit::Distance, |v| v, |v| v),
    };
    let mut x = shown(value.as_f64().unwrap_or(0.));
    let d = shown(default.as_f64().unwrap_or(0.));
    let r = link.number(ui, row.key, row.label, &mut x, d, unit, -1e9..=1e9, row.tip);
    if r.changed() {
        changes.insert(row.key.into(), back(x).into());
    }
    r
}

/// Long text, font and item-link rows.
fn linked_field_row(
    ui: &mut Ui,
    kind: &FieldKind,
    row: &FieldRow,
    lists: &FieldLists,
    changes: &mut serde_json::Map<String, serde_json::Value>,
    open_editor: &mut Option<(String, String)>,
) -> egui::Response {
    use crate::form::rows;
    let FieldRow {
        key,
        label,
        value,
        default,
        tip,
    } = *row;
    let FieldLists {
        meshes,
        any_items,
        locators,
        font_names,
        layers,
        bottom_up,
        materials: _,
    } = lists;
    match kind {
        // #160: a preview of the document and the
        // button that opens the text editor window.
        FieldKind::LongText => {
            let t = value.as_str().unwrap_or_default();
            let d = default.as_str().unwrap_or_default();
            rows::status(t != d);
            let preview = crate::rich_text_editor_ui::preview_line(t);
            let r = rows::value(ui, label, &preview).on_hover_text(tip);
            if rows::take_reset() {
                changes.insert(key.into(), d.into());
            }
            let b = rows::button(ui, "Edit Text…")
                .on_hover_text("Open the text in the text editor window");
            if b.clicked() || r.double_clicked() {
                *open_editor = Some((key.to_owned(), label.to_owned()));
            }
            r | b
        }
        // #161, #2408: the fonts the computer has, filtered as you type
        // (UIC-42).
        FieldKind::Font => {
            let mut name = value.as_str().unwrap_or_default().to_string();
            let d = default.as_str().unwrap_or_default().to_string();
            let current = name.clone();
            let options = font_options(font_names, &current, &d);
            let r = rows::choice_d(ui, label, &mut name, &d, &options, tip);
            if r.changed() {
                changes.insert(key.into(), name.into());
            }
            r
        }
        FieldKind::Item => {
            let mut id = value.as_u64().unwrap_or(0);
            let options = item_options(meshes, id);
            let r = rows::choice_d(ui, label, &mut id, &0, &options, tip);
            if r.changed() {
                changes.insert(key.into(), id.into());
            }
            r
        }
        FieldKind::AnyItem => {
            let mut id = value.as_u64().unwrap_or(0);
            let options = item_options(any_items, id);
            let r = rows::choice_d(ui, label, &mut id, &0, &options, tip);
            if r.changed() {
                changes.insert(key.into(), id.into());
            }
            r
        }
        FieldKind::Items if *bottom_up => source_rows(ui, row, meshes, changes),
        FieldKind::Items => item_list_rows(ui, label, key, value, tip, meshes, changes),
        FieldKind::Locators => item_list_rows(ui, label, key, value, tip, locators, changes),
        FieldKind::MeshLayer => {
            let mut layer = value.as_str().unwrap_or_default().to_owned();
            let current = layer.clone();
            let d = default.as_str().unwrap_or_default().to_owned();
            let mut options: Vec<(String, &str)> = layers
                .iter()
                .map(|(t, l)| (t.clone(), l.as_str()))
                .collect();
            // A step of a group's or a child's mesh, or one that is gone.
            if !options.iter().any(|(t, _)| *t == current) {
                options.push((current, "(not in the sources)"));
            }
            // MMS-46: grey until there is a source.
            let why = crate::unavailable::unless(layers.len() > 1, "Add a source first");
            let r = ui.gated_ui(why, |ui| {
                rows::choice_d(ui, label, &mut layer, &d, &options, tip)
            });
            if r.inner.changed() {
                changes.insert(key.into(), layer.into());
            }
            r.inner
        }
        FieldKind::AlongPath => along_path_row(ui, row, changes),
        FieldKind::Hidden => ui.label(""),
        _ => ui.label(""),
    }
}

/// The fonts step type `id` can draw: Rich Text ships faces of its own.
fn step_font_names(id: &str) -> Vec<String> {
    if id == operandi_core::typeop_op::RICH_TEXT_ID {
        operandi_core::typeop_fonts::font_names()
    } else {
        operandi_core::text::font_names()
    }
}

/// A Font row's list: "(default)" where the step's default is no name at
/// all, then `names`, then `current` when this computer hasn't got it.
fn font_options<'a>(
    names: &'a [String],
    current: &'a str,
    default: &str,
) -> Vec<(String, &'a str)> {
    let unnamed =
        (default.is_empty() || current.is_empty()).then_some((String::new(), "(default)"));
    let missing = !current.is_empty() && !names.iter().any(|n| n == current);
    unnamed
        .into_iter()
        .chain(names.iter().map(|n| (n.clone(), n.as_str())))
        .chain(missing.then(|| (current.to_owned(), current)))
        .collect()
}

/// Keys along a path (Curve Sweep's Scale and Twist): the row says how many
/// there are, over the gradient editor's strip and key list.
fn along_path_row(
    ui: &mut Ui,
    row: &FieldRow,
    changes: &mut serde_json::Map<String, serde_json::Value>,
) -> egui::Response {
    use crate::form::rows;
    let Ok(mut keys) =
        serde_json::from_value::<operandi_core::gradient::Curve<f64>>(row.value.clone())
    else {
        return ui.label("");
    };
    rows::status(row.value != row.default);
    let count = match keys.keys.len() {
        1 => "1 key".to_owned(),
        n => format!("{n} keys"),
    };
    let r = rows::value(ui, row.label, &count).on_hover_text(row.tip);
    if rows::take_reset() {
        changes.insert(row.key.into(), row.default.clone());
        return r;
    }
    let before = keys.clone();
    crate::gradient_ui::along_path(ui, row.key, &mut keys);
    if keys != before
        && let Ok(value) = serde_json::to_value(&keys)
    {
        changes.insert(row.key.into(), value);
    }
    r
}

/// A list-of-items field (Items, Locators): one row per linked item
/// ("(none)" removes it) and an Add row, picking from `options`.
fn item_list_rows(
    ui: &mut Ui,
    label: &str,
    key: &str,
    value: &serde_json::Value,
    tip: &str,
    options_from: &[(u64, String)],
    changes: &mut serde_json::Map<String, serde_json::Value>,
) -> egui::Response {
    use crate::form::rows;
    // One row per linked item ("(none)" removes it)
    // and an Add row.
    let mut ids: Vec<u64> = value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_u64())
        .collect();
    let mut changed = None;
    for (n, id) in ids.clone().iter().enumerate() {
        let mut pick = *id;
        let options = item_options(options_from, pick);
        let row = format!("{label} {}", n + 1);
        let r = rows::choice_d(ui, &row, &mut pick, id, &options, tip);
        if r.changed() {
            ids[n] = pick;
        }
        changed = Some(changed.map_or(r.clone(), |c: egui::Response| c | r));
    }
    let mut pick = 0u64;
    let options = item_options(options_from, 0);
    let r = rows::choice_d(ui, &format!("Add {label}"), &mut pick, &0, &options, tip);
    if pick != 0 {
        ids.push(pick);
    }
    let r = changed.map_or(r.clone(), |c| c | r);
    ids.retain(|&id| id != 0);
    let before: Vec<u64> = value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_u64())
        .collect();
    if ids != before {
        changes.insert(key.into(), ids.into());
    }
    r
}

/// A source picked by hand gets number 0 and comes in first (MMS-10); one
/// that is there already stays put (MMS-03).
pub(crate) fn add_source(ids: &mut Vec<u64>, new: u64) {
    if new != 0 && !ids.contains(&new) {
        ids.insert(0, new);
    }
}

/// Merge Meshes' sources: a list that reads from the bottom up (MMS-14),
/// each row numbered as Index counts it.
fn source_rows(
    ui: &mut Ui,
    row: &FieldRow,
    options_from: &[(u64, String)],
    changes: &mut serde_json::Map<String, serde_json::Value>,
) -> egui::Response {
    use crate::form::rows;
    let list = row.value.as_array().into_iter().flatten();
    let before: Vec<u64> = list.filter_map(|v| v.as_u64()).collect();
    let mut ids = before.clone();
    let pick = |ui: &mut Ui, label: &str, id: u64| {
        let mut now = id;
        let options = item_options(options_from, id);
        let r = rows::choice_d(ui, label, &mut now, &id, &options, row.tip);
        (r, now)
    };
    let mut all: Option<egui::Response> = None;
    for n in (0..ids.len()).rev() {
        let (r, now) = pick(ui, &format!("{} {n}", row.label), ids[n]);
        if now != before[n] && !before.contains(&now) {
            ids[n] = now;
        }
        all = Some(all.map_or(r.clone(), |a| a | r));
    }
    let (r, new) = pick(ui, &format!("Add {}", row.label), 0);
    add_source(&mut ids, new);
    ids.retain(|&id| id != 0);
    if ids != before {
        changes.insert(row.key.into(), ids.into());
    }
    all.map_or(r.clone(), |a| a | r)
}

/// What the op's Properties changed this frame, run after drawing.
struct OpEdits {
    changes: serde_json::Map<String, serde_json::Value>,
    dragged: bool,
    picked_row: Option<usize>,
    selop_open: Option<egui::Rect>,
    open_editor: Option<(String, String)>,
    blend_commands: Vec<Command>,
    blend_dragged: bool,
}

/// Muscle's rest rows (MU-12): how long it is now, and Set Rest, which
/// measures Rest Length again from where Start and End are (the same
/// pattern as Wrap's Rebind). Returns why Set Rest failed.
fn muscle_section(
    ui: &mut egui::Ui,
    scene: &operandi_core::Scene,
    item: u64,
    op: u64,
    changes: &mut serde_json::Map<String, serde_json::Value>,
) -> Option<String> {
    use crate::form::rows;
    use crate::unavailable::Gate as _;
    let now = operandi_core::muscle_commands::rest_length(scene, item, op);
    let mut failed = None;
    rows::section(ui, "Rest", false, |ui| {
        let shown = match &now {
            Ok(v) => operandi_core::units::format_distance(v.as_f64().unwrap_or(0.)),
            Err(_) => "No muscle yet".to_owned(),
        };
        rows::value(ui, "Length Now", &shown);
        ui.gated_ui(
            crate::unavailable::unless(now.is_ok(), "Pick a Start and an End first"),
            |ui| {
                if rows::button(ui, "Set Rest")
                    .on_hover_text(
                        "Measure Rest Length again from where Start and End are now: the \
                         muscle has its rest shape at this length",
                    )
                    .clicked()
                {
                    match &now {
                        Ok(v) => {
                            changes.insert("restLength".into(), v.clone());
                        }
                        Err(e) => failed = Some(e.to_string()),
                    }
                }
            },
        );
        rows::note(
            ui,
            "Shorter than its Rest Length the muscle gets fatter, longer it gets thinner. \
             Select the muscles, then a mesh, and run Attach Muscles to make the mesh's \
             skin ride them.",
        );
    });
    failed
}

/// Wrap's binding rows: how many points are stuck to the Target, and
/// Rebind, which measures the binding again from where the mesh and the
/// Target are now. Returns why a Rebind failed.
fn wrap_section(
    ui: &mut egui::Ui,
    scene: &operandi_core::Scene,
    values: &serde_json::Value,
    item: u64,
    op: u64,
    changes: &mut serde_json::Map<String, serde_json::Value>,
) -> Option<String> {
    use crate::form::rows;
    use crate::unavailable::Gate as _;
    let bound = values["binding"].as_array().map_or(0, Vec::len);
    let has_target = values["target"].as_u64().is_some_and(|t| t != 0);
    let mut failed = None;
    rows::section(ui, "Binding", false, |ui| {
        let shown = if bound == 0 {
            "Not bound".to_owned()
        } else {
            format!("{bound} points")
        };
        rows::value(ui, "Bound", &shown);
        ui.gated_ui(
            crate::unavailable::unless(has_target, "Pick a Target first"),
            |ui| {
                if rows::button(ui, "Rebind")
                    .on_hover_text(
                        "Stick each point to its nearest spot on the Target, as things are now",
                    )
                    .clicked()
                {
                    match operandi_core::meshop_wrap::bind(scene, item, op) {
                        Ok(v) => {
                            changes.insert("binding".into(), v);
                        }
                        Err(e) => failed = Some(e.to_string()),
                    }
                }
            },
        );
        rows::note(
            ui,
            "The points follow the Target when it moves or changes shape. Press Rebind \
             after changing the mesh below or the Target's polygons.",
        );
    });
    failed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_op_value_has_a_form_field() {
        for d in op_defs() {
            let values = d.defaults();
            for key in values.as_object().unwrap().keys() {
                assert!(
                    d.fields().iter().any(|f| f.key == key.as_str()),
                    "{}: {key} has no form field",
                    d.id()
                );
            }
        }
    }
}

#[cfg(test)]
mod font_row_tests {
    use super::*;

    /// #2408: the Text step lists the Text tool's fonts, and only fonts it
    /// can draw (Rich Text's own faces aren't among them).
    #[test]
    fn the_text_step_lists_the_text_tools_fonts() {
        use operandi_core::text::DEFAULT_FONT;
        let names = step_font_names("prim.text.item");
        assert_eq!(names, operandi_core::text::font_names());
        assert!(names.iter().any(|n| n == DEFAULT_FONT));
        let rich = step_font_names(operandi_core::typeop_op::RICH_TEXT_ID);
        assert!(rich.len() > names.len());
    }

    #[test]
    fn a_font_row_offers_default_only_when_no_name_is_the_default() {
        let names = vec!["A".to_owned(), "B".to_owned()];
        let shown = |current, default| -> Vec<&str> {
            font_options(&names, current, default)
                .iter()
                .map(|(_, n)| *n)
                .collect()
        };
        assert_eq!(shown("", ""), ["(default)", "A", "B"]);
        assert_eq!(shown("A", "A"), ["A", "B"]);
        assert_eq!(shown("", "A"), ["(default)", "A", "B"]);
        // A font from another computer stays on the step.
        assert_eq!(shown("C", "A"), ["A", "B", "C"]);
    }
}
