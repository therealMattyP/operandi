//! The Tool Presets panel's form (node graph plan 5.1, #1409; NG-294):
//! one preset's recipe as written (a TOML table, core
//! tool_preset_user.rs), in recipe order: the preset, its layers in pipe
//! order, then the tool and its values, then which values are exposed
//! (plan 5.2, NG-292). It edits the table in place; the panel saves it
//! (tool_presets_panel.rs). The Schematic's preset graph edits the same
//! table (`rigging/preset_canvas.rs`), with this form's choices.
//!
//! The choices are the factory table's own words
//! (`presets/factory-tool-presets.toml`). Values only a few factory rows
//! carry (a UV rule, a path tool's curve, a Duplicate copier) are kept as
//! they are and listed, not edited here.
use crate::form::rows;
use crate::unavailable::Gate;
use eframe::egui::{self, Ui};
use operandi_core::Tool;

use operandi_core::tool_preset_graph::{self as pg, SLOTS};

const CENTERS: [(&str, &str); 9] = [
    ("automatic", "Automatic"),
    ("selection", "Selection"),
    ("selection_border", "Selection Border"),
    ("element", "Element"),
    ("screen", "Screen"),
    ("origin", "Origin"),
    ("parent", "Parent"),
    ("local", "Local"),
    ("pivot", "Pivot"),
];
const AXES: [(&str, &str); 4] = [
    ("world", "World"),
    ("selection", "Selection (polygons)"),
    ("selection_all", "Selection (any mode)"),
    ("auto", "Auto"),
];
const KINDS: [(&str, &str); 7] = [
    ("linear", "Linear"),
    ("radial", "Radial"),
    ("cylinder", "Cylinder"),
    ("selection", "Selection"),
    ("soft_selection", "Soft Selection"),
    ("element", "Element"),
    ("screen", "Screen"),
];
const SHAPES: [(&str, &str); 4] = [
    ("linear", "Linear"),
    ("ease_in", "Ease In"),
    ("ease_out", "Ease Out"),
    ("smooth", "Smooth"),
];
const TARGETS: [(&str, &str); 1] = [("points", "Points")];

/// The words value `key` takes (`center`, `shape`, …), for the graph's
/// value editor (NG-297); `None` for a number or an on/off.
pub(crate) fn choices(key: &str) -> Option<&'static [(&'static str, &'static str)]> {
    match key {
        "center" => Some(&CENTERS),
        "axis" => Some(&AXES),
        "kind" => Some(&KINDS),
        "shape" => Some(&SHAPES),
        "target" => Some(&TARGETS),
        _ => None,
    }
}
/// The tool's on/off values the form edits.
const TOOL_CHECKS: [(&str, &str, &str); 3] = [
    (
        "angle_by_weight",
        "Angle by Weight",
        "Rotate turns each point by weight × Angle",
    ),
    (
        "single_ring",
        "Single Ring",
        "Rotate shows one ring, on the work plane's normal",
    ),
    (
        "topology_pen",
        "Topology Pen",
        "Shift+drag on an edge pulls out a new strip",
    ),
];
/// Smooth Shift's values, edited when the row sets them.
const TOOL_NUMBERS: [(&str, &str); 3] = [
    ("shift", "Shift"),
    ("scale", "Scale"),
    ("max_smoothing_angle", "Max Smoothing Angle"),
];
/// Actor keys this form shows itself.
const ACTOR_SHOWN: [&str; 9] = [
    "tool",
    "operation",
    "app",
    "angle_by_weight",
    "single_ring",
    "topology_pen",
    "thicken",
    "shift",
    "scale",
];

/// The whole form.
pub(crate) fn form(ui: &mut Ui, table: &mut operandi_core::tool_preset_user::Table) {
    rows::section(ui, "Preset", false, |ui| preset_rows(ui, table));
    rows::section(ui, "Layers", false, |ui| layer_rows(ui, table));
    rows::section(ui, "Tool", false, |ui| tool_rows(ui, table));
    rows::section(ui, "Exposed", false, |ui| exposed_rows(ui, table));
    pg::prune_exposed(table);
}

/// NG-292: every value of the preset, on when it shows on the preset's
/// own panel when it runs.
fn exposed_rows(ui: &mut Ui, table: &mut operandi_core::tool_preset_user::Table) {
    let graph = pg::build_from("", table, true);
    let values: Vec<_> = graph.nodes.iter().flat_map(|n| n.rows.clone()).collect();
    if values.is_empty() {
        rows::note(
            ui,
            "No values to expose: the tool runs as the preset sets it.",
        );
    }
    for v in values {
        let part = v.key.split_once('.').map_or("", |(p, _)| p);
        let owner = if part == "tool" {
            "Tool"
        } else {
            pg::slot_name(part)
        };
        let mut on = v.exposed;
        let label = format!("{} ({owner})", v.label);
        if rows::check_d(
            ui,
            &label,
            &mut on,
            false,
            "Exposed: shown on the preset's own panel when it runs; the others are fixed by the preset",
        )
        .changed()
        {
            pg::toggle_exposed(table, &v.key);
        }
    }
}

fn text(table: &operandi_core::tool_preset_user::Table, key: &str) -> String {
    table
        .get(key)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_owned()
}

/// A text row; an empty optional value leaves the key out.
fn text_row(
    ui: &mut Ui,
    table: &mut operandi_core::tool_preset_user::Table,
    key: &str,
    label: &str,
    tip: &str,
) {
    let mut value = text(table, key);
    if rows::text_d(ui, label, &mut value, "", tip).changed() {
        if value.is_empty() && !matches!(key, "id" | "label") {
            table.remove(key);
        } else {
            table.insert(key.into(), value.into());
        }
    }
}

fn preset_rows(ui: &mut Ui, table: &mut operandi_core::tool_preset_user::Table) {
    text_row(
        ui,
        table,
        "label",
        "Label",
        "The button's and the undo history's name",
    );
    text_row(ui, table, "id", "Id", "The script name: tool.set <id> on");
    text_row(
        ui,
        table,
        "tooltip",
        "Tooltip",
        "What pointing at the button says",
    );
    text_row(ui, table, "icon", "Icon", "An icon name from the icon set");
    text_row(
        ui,
        table,
        "group",
        "Group",
        "Where the button sits, tab.group",
    );
    // CS-01/05: unset follows the tool's own setting.
    let options = [
        (None, "Tool's own"),
        (Some(true), "On"),
        (Some(false), "Off"),
    ];
    let mut auto = table.get("auto_activate").and_then(|v| v.as_bool());
    if rows::choice_d(
        ui,
        "Auto-Activate",
        &mut auto,
        &None,
        &options,
        "On: the tool is live at once. Off: it waits for a click in a 3D view",
    )
    .changed()
    {
        match auto {
            Some(on) => table.insert("auto_activate".into(), on.into()),
            None => table.remove("auto_activate"),
        };
    }
}

/// The layers, in pipe order (TP-03): each with its values, ↑ ↓ ✕, and
/// Add Layer for the slots not used yet (one layer per slot).
fn layer_rows(ui: &mut Ui, table: &mut operandi_core::tool_preset_user::Table) {
    let mut layers: Vec<operandi_core::tool_preset_user::Table> = table
        .get("layers")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|l| l.as_table().cloned()).collect())
        .unwrap_or_default();
    let before = layers.clone();
    let count = layers.len();
    let mut moved = None;
    let mut removed = None;
    for (i, layer) in layers.iter_mut().enumerate() {
        let slot = text(layer, "slot");
        let title = pg::slot_name(&slot);
        ui.push_id(("tool_preset_layer", i), |ui| {
            ui.horizontal(|ui| {
                ui.strong(format!("{}. {title}", i + 1));
                if ui
                    .gated(
                        (i == 0).then_some("Already the first layer"),
                        egui::Button::new("↑").small(),
                    )
                    .on_hover_text("Earlier in the pipe")
                    .clicked()
                {
                    moved = Some((i, i - 1));
                }
                if ui
                    .gated(
                        (i + 1 >= count).then_some("Already the last layer"),
                        egui::Button::new("↓").small(),
                    )
                    .on_hover_text("Later in the pipe")
                    .clicked()
                {
                    moved = Some((i, i + 1));
                }
                if ui
                    .small_button("✕")
                    .on_hover_text("Remove this layer")
                    .clicked()
                {
                    removed = Some(i);
                }
            });
            layer_values(ui, &slot, layer);
        });
    }
    if let Some((a, b)) = moved {
        layers.swap(a, b);
    }
    if let Some(i) = removed {
        layers.remove(i);
    }
    let unused: Vec<&(&str, &str)> = SLOTS
        .iter()
        .filter(|(key, _)| !layers.iter().any(|l| text(l, "slot") == *key))
        .collect();
    if layers.is_empty() {
        rows::note(ui, "No layers: the tool starts with the user's own pipe.");
    }
    if !unused.is_empty() {
        ui.menu_button("Add Layer", |ui| {
            for (key, title) in unused {
                if ui.button(*title).clicked() {
                    layers.extend(pg::fresh_layer(key));
                    ui.close();
                }
            }
        });
    }
    if layers != before {
        if layers.is_empty() {
            table.remove("layers");
        } else {
            let array = layers
                .into_iter()
                .map(operandi_core::tool_preset_user::Value::Table)
                .collect();
            table.insert(
                "layers".into(),
                operandi_core::tool_preset_user::Value::Array(array),
            );
        }
    }
}

/// A choice row over the table's words.
fn word_row(
    ui: &mut Ui,
    layer: &mut operandi_core::tool_preset_user::Table,
    key: &str,
    label: &str,
    words: &[(&'static str, &'static str)],
    tip: &str,
) {
    let mut value = text(layer, key);
    let options: Vec<(String, &str)> = words.iter().map(|(w, n)| ((*w).to_owned(), *n)).collect();
    let default = words[0].0.to_owned();
    if rows::choice_d(ui, label, &mut value, &default, &options, tip).changed() {
        layer.insert(key.into(), value.into());
    }
}

fn layer_values(ui: &mut Ui, slot: &str, layer: &mut operandi_core::tool_preset_user::Table) {
    match slot {
        "action_center" => word_row(
            ui,
            layer,
            "center",
            "Center",
            &CENTERS,
            "Where the tool's centre goes",
        ),
        "action_axis" => word_row(ui, layer, "axis", "Axis", &AXES, "Which axes the tool uses"),
        "falloff" => {
            word_row(
                ui,
                layer,
                "kind",
                "Kind",
                &KINDS,
                "The falloff the preset puts in place",
            );
            word_row(ui, layer, "shape", "Shape", &SHAPES, "How the effect fades");
            let mut at_tool = layer
                .get("at_tool")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if rows::check_d(
                ui,
                "Start at Tool",
                &mut at_tool,
                false,
                "Radial and Cylinder: the falloff starts centred where the tool is placed",
            )
            .changed()
            {
                if at_tool {
                    layer.insert("at_tool".into(), true.into());
                } else {
                    layer.remove("at_tool");
                }
            }
        }
        "snapping" => {
            let mut radius = layer.get("radius_px").and_then(as_f64).unwrap_or(20.);
            if rows::number_d(
                ui,
                "Radius",
                &mut radius,
                20.,
                crate::form::Unit::Scalar,
                1.0..=200.,
                "Snaps to points within this many screen points",
            )
            .changed()
            {
                layer.insert("radius_px".into(), radius.into());
            }
        }
        other => rows::note(ui, &format!("A {other} layer is kept as it is")),
    }
}

fn as_f64(v: &operandi_core::tool_preset_user::Value) -> Option<f64> {
    v.as_float().or_else(|| v.as_integer().map(|i| i as f64))
}

/// The tool (or one-shot operation, or app mode) and its values.
fn tool_rows(ui: &mut Ui, table: &mut operandi_core::tool_preset_user::Table) {
    let mut actor = table
        .get("actor")
        .and_then(|v| v.as_table())
        .cloned()
        .unwrap_or_default();
    let before = actor.clone();
    if actor.contains_key("tool") {
        let options: Vec<(String, &str)> = Tool::ALL
            .iter()
            .map(|t| (format!("{t:?}"), t.label()))
            .collect();
        let mut tool = text(&actor, "tool");
        let default = tool.clone();
        if rows::choice_d(
            ui,
            "Tool",
            &mut tool,
            &default,
            &options,
            "The tool the preset starts",
        )
        .changed()
        {
            actor.insert("tool".into(), tool.into());
        }
    } else if let Some(op) = actor.get("operation").and_then(|v| v.as_str()) {
        rows::value(ui, "Operation", op);
    } else if let Some(app) = actor.get("app").and_then(|v| v.as_str()) {
        rows::value(ui, "Mode", app);
    }
    for (key, label, tip) in TOOL_CHECKS {
        let mut on = actor.get(key).and_then(|v| v.as_bool()).unwrap_or(false);
        if rows::check_d(ui, label, &mut on, false, tip).changed() {
            if on {
                actor.insert(key.into(), true.into());
            } else {
                actor.remove(key);
            }
        }
    }
    if let Some(mut on) = actor.get("thicken").and_then(|v| v.as_bool())
        && rows::check_d(
            ui,
            "Thicken",
            &mut on,
            false,
            "Smooth Shift with Thicken on",
        )
        .changed()
    {
        actor.insert("thicken".into(), on.into());
    }
    for (key, label) in TOOL_NUMBERS {
        let Some(mut n) = actor.get(key).and_then(as_f64) else {
            continue;
        };
        let d = n;
        if rows::number_d(
            ui,
            label,
            &mut n,
            d,
            crate::form::Unit::Scalar,
            -1e6..=1e6,
            label,
        )
        .changed()
        {
            actor.insert(key.into(), n.into());
        }
    }
    let kept: Vec<&str> = actor
        .keys()
        .map(String::as_str)
        .filter(|k| !ACTOR_SHOWN.contains(k) && *k != "max_smoothing_angle")
        .collect();
    if !kept.is_empty() {
        rows::note(
            ui,
            &format!("Also kept as copied (not edited here): {}", kept.join(", ")),
        );
    }
    if actor != before {
        table.insert(
            "actor".into(),
            operandi_core::tool_preset_user::Value::Table(actor),
        );
    }
}
