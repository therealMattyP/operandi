//! Properties of a Python Mesh Op (operandi-core `meshop_python.rs`): the
//! script, its approval, presets, what it printed, and its user channels
//! as ordinary rows.
//!
//! The script is edited in a draft (kept in egui's memory per op) and
//! written with Apply Script, one undo step that also approves it for this
//! computer (the person has the code in front of them) and adds the
//! channels its `# channels:` header declares. A script that came from a
//! file or another computer shows Approve instead. Channel rows change
//! the op's `channels` value like any other field (one undo step per
//! drag, SAFE-13).
//!
//! UI note: the code editor is a full-width multi-line field, which the
//! form component (UIC-125) has no row kind for; everything else uses
//! the shared rows (UIC-110..117).
use crate::form::{Unit, rows};
use crate::unavailable::{Gate as _, unless};
use eframe::egui;
use operandi_core::mesh_stack::OpStatus;
use operandi_core::meshop_python::{self as py, Channel, ChannelKind, PyOpValues};
use serde_json::{Map, Value, json};

/// The light and haul cell of the row for a channel of this op, by the
/// channel's name (`mesh_op_channel_rows.rs`); `None`: no light.
pub(crate) type OpLight<'a> = dyn Fn(&str) -> Option<crate::anim::anim_ui::RowLight> + 'a;

/// The draft of one op's script: (the code it started from, the text).
type Draft = (String, String);
/// A unit with its shown-from-stored and stored-from-shown conversions.
type Shown = (Unit, fn(f64) -> f64, fn(f64) -> f64);

/// The sections of op `op` on mesh `item`. Writes changed values into `changes` (code,
/// channels, trust); returns whether a field is being dragged.
pub(crate) fn sections(
    ui: &mut egui::Ui,
    (item, op): (u64, u64),
    values: &Value,
    status: Option<&OpStatus>,
    runtime: &operandi_core::mesh_stack::Runtime,
    changes: &mut Map<String, Value>,
    light: &OpLight,
) -> bool {
    let v = match PyOpValues::read(values) {
        Ok(v) => v,
        Err(e) => {
            rows::note(ui, &format!("Its values don't read: {e}"));
            return false;
        }
    };
    let log = runtime.script_log(item, op);
    script_section(ui, item, op, &v, status, log.as_ref(), changes);
    if crate::items::python_meshop_log_ui::section(ui, item, op, log.as_ref(), &v.code) {
        runtime.clear_script_log(item, op);
    }
    channels_section(ui, item, op, &v, changes, light)
}

fn script_section(
    ui: &mut egui::Ui,
    item: u64,
    op: u64,
    v: &PyOpValues,
    status: Option<&OpStatus>,
    log: Option<&operandi_core::meshop_python_log::ScriptLog>,
    changes: &mut Map<String, Value>,
) {
    let id = egui::Id::new(("python-meshop-draft", item, op));
    let mut draft: Draft = ui
        .data_mut(|d| d.get_temp::<Draft>(id))
        .filter(|(from, _)| *from == v.code)
        // The code changed elsewhere (undo, the bridge): start again from it.
        .unwrap_or_else(|| (v.code.clone(), v.code.clone()));
    rows::section(ui, "Script", false, |ui| {
        let approval = if v.code.trim().is_empty() {
            "No script yet"
        } else if v.approved() {
            "Approved on this computer"
        } else {
            "Not approved: read it, then Approve"
        };
        rows::value(ui, "Approval", approval).on_hover_text(
            "A script runs only once it is approved on this computer. Apply Script \
             approves what you wrote; a script from a file or another computer \
             waits for Approve.",
        );
        if !v.code.trim().is_empty()
            && !v.approved()
            && rows::button(ui, "Approve")
                .on_hover_text("Let this script run on this computer")
                .clicked()
        {
            changes.insert("trust".into(), json!(py::trust_token(&v.code)));
        }
        // Presets fill the draft; Apply Script writes it.
        let presets = py::presets();
        let mut pick = 0usize;
        let mut options: Vec<(usize, &str)> = vec![(0, "(choose)")];
        options.extend(presets.iter().enumerate().map(|(n, p)| (n + 1, p.name)));
        if rows::choice_d(
            ui,
            "Load Preset",
            &mut pick,
            &0,
            &options,
            "Put an example script into the editor (Apply Script runs it)",
        )
        .changed()
            && pick > 0
        {
            draft.1 = presets[pick - 1].code.to_owned();
        }
        ui.add_space(2.0);
        // The failed run's line, marked while the editor holds that
        // script (edits move lines about).
        let error_line = match status {
            Some(OpStatus::Failed(reason)) if draft.1 == v.code => {
                operandi_core::meshop_python_log::error_line(reason)
            }
            _ => None,
        }
        .or_else(|| {
            log.and_then(|l| l.last_error_line())
                .filter(|_| draft.1 == v.code)
        });
        crate::controls::code_editor::show(
            ui,
            editor_id(item, op),
            &mut draft.1,
            error_line,
            14,
            "def run(mesh, channels):\n    return mesh",
        );
        let edited = draft.1 != v.code;
        ui.gated_ui(unless(edited, "No edits to apply"), |ui| {
            if rows::button(ui, "Apply Script")
                .on_hover_text(
                    "Write the script, approve it for this computer and run it (one undo step); \
                     channels its '# channels:' header declares are added",
                )
                .clicked()
            {
                let mut next = v.clone();
                py::add_declared(&mut next, &draft.1);
                next.code = draft.1.clone();
                next.trust = py::trust_token(&next.code);
                changes.insert("code".into(), json!(next.code));
                changes.insert("trust".into(), json!(next.trust));
                changes.insert("channels".into(), json!(next.channels));
            }
            if rows::button(ui, "Revert Script")
                .on_hover_text("Throw away the edits in the editor")
                .clicked()
            {
                draft.1 = v.code.clone();
            }
        });
        if let Some(OpStatus::Noted(notes)) = status {
            for text in notes
                .iter()
                .filter_map(|n| n.text.strip_prefix("Printed: "))
            {
                ui.add(egui::Label::new(egui::RichText::new(text).monospace().weak()).wrap());
            }
        }
        rows::note(
            ui,
            "The script defines run(mesh, channels) and returns a Mesh (or edits mesh and \
             returns None). mesh.points, mesh.polygons, mesh.materials; Mesh(), add_point, \
             add_polygon. No files, processes or network; a run stops after 10 s.",
        );
    });
    ui.data_mut(|d| d.insert_temp(id, draft));
}

/// The script editor's id (the log's Go to Line focuses it).
pub(crate) fn editor_id(item: u64, op: u64) -> egui::Id {
    egui::Id::new(("python-meshop-editor", item, op))
}

/// The user channels as rows, then Add and Remove. Returns whether one
/// is being dragged.
fn channels_section(
    ui: &mut egui::Ui,
    item: u64,
    op: u64,
    v: &PyOpValues,
    changes: &mut Map<String, Value>,
    light: &OpLight,
) -> bool {
    let mut channels = v.channels.clone();
    let mut dragged = false;
    let mut changed = false;
    rows::section(ui, "Channels", false, |ui| {
        for c in &mut channels {
            let (d, c_changed) = channel_rows(ui, c, light);
            dragged |= d;
            changed |= c_changed;
        }
        if channels.is_empty() {
            rows::note(
                ui,
                "No channels. Declare them in the script's '# channels:' header, or add one here.",
            );
        }
        // Add Channel: a name, a type, the button.
        let id = egui::Id::new(("python-meshop-new-channel", item, op));
        let (mut name, mut kind) = ui
            .data_mut(|d| d.get_temp::<(String, usize)>(id))
            .unwrap_or_default();
        ui.add_space(4.0);
        rows::text_d(
            ui,
            "New Channel",
            &mut name,
            "",
            "The new channel's name (letters, digits, _)",
        );
        let kinds: Vec<(usize, &str)> = ChannelKind::ALL
            .iter()
            .enumerate()
            .map(|(n, k)| (n, k.word()))
            .collect();
        rows::choice_d(
            ui,
            "Type",
            &mut kind,
            &0,
            &kinds,
            "What the new channel holds",
        );
        let why = py::check_name(name.trim()).err().or_else(|| {
            channels
                .iter()
                .any(|c| c.name == name.trim())
                .then(|| "That name is taken".to_owned())
        });
        ui.gated_ui(why.as_deref(), |ui| {
            let r = rows::button(ui, "Add Channel")
                .on_hover_text("Add the channel; the script reads it as channels[\"name\"]");
            if r.clicked() {
                let k = ChannelKind::ALL[kind.min(ChannelKind::ALL.len() - 1)];
                if let Ok(c) = Channel::new(name.trim(), k, k.zero()) {
                    channels.push(c);
                    changed = true;
                    name.clear();
                }
            }
        });
        ui.data_mut(|d| d.insert_temp(id, (name, kind)));
        // Remove Channel: pick one.
        if !channels.is_empty() {
            let mut pick = 0usize;
            let mut options: Vec<(usize, &str)> = vec![(0, "(choose)")];
            options.extend(
                channels
                    .iter()
                    .enumerate()
                    .map(|(n, c)| (n + 1, c.name.as_str())),
            );
            if rows::choice_d(
                ui,
                "Remove Channel",
                &mut pick,
                &0,
                &options,
                "Remove a channel",
            )
            .changed()
                && pick > 0
            {
                channels.remove(pick - 1);
                changed = true;
            }
        }
    });
    if changed {
        changes.insert("channels".into(), json!(channels));
    }
    dragged
}

/// One channel's row (three for a vector). Returns (dragged, changed).
fn channel_rows(ui: &mut egui::Ui, c: &mut Channel, light: &OpLight) -> (bool, bool) {
    let label = c.shown_label().to_owned();
    // OH-01/OH-31, UIC-326: a number channel's row keys and hauls (its
    // light and haul cell); a three-number one, each part's row.
    let (name, start) = (c.name.clone(), c.value.clone());
    let lit = |part: Option<usize>| {
        let (channel, v) = match part {
            Some(i) => (format!("{name}.{}", ["X", "Y", "Z"][i]), &start[i]),
            None => (name.clone(), &start),
        };
        if let Some(l) = light(&channel) {
            l.apply(v.as_f64().is_some_and(|x| x != 0.0));
        }
    };
    let tip = format!("{label} (channels[\"{}\"], {})", c.name, c.kind.word());
    let mut dragged = false;
    let mut changed = false;
    let mut number = |ui: &mut egui::Ui, label: &str, x: &mut f64, unit: Unit| {
        let r = rows::number_d(ui, label, x, 0.0, unit, -1e9..=1e9, &tip);
        dragged |= r.dragged();
        r.changed()
    };
    match c.kind {
        ChannelKind::Boolean => {
            let mut on = c.value.as_bool().unwrap_or(false);
            if rows::check_d(ui, &label, &mut on, false, &tip).changed() {
                c.value = json!(on);
                changed = true;
            }
        }
        ChannelKind::String => {
            let mut t = c.value.as_str().unwrap_or_default().to_owned();
            if rows::text_d(ui, &label, &mut t, "", &tip).changed() {
                c.value = json!(t);
                changed = true;
            }
        }
        ChannelKind::Integer => {
            lit(None);
            let mut n = c.value.as_i64().unwrap_or(0);
            let r = rows::number_d(
                ui,
                &label,
                &mut n,
                0,
                Unit::Count,
                -1_000_000_000..=1_000_000_000,
                &tip,
            );
            dragged |= r.dragged();
            if r.changed() {
                c.value = json!(n);
                changed = true;
            }
        }
        ChannelKind::Gradient => {
            // The shared gradient editor: a strip and its keys.
            let Ok(mut curve) = py::gradient_keys(&c.value) else {
                ui.label(format!("{label}: not a gradient"));
                return (false, false);
            };
            let before = curve.clone();
            ui.label(&label).on_hover_text(&tip);
            dragged |=
                crate::materials::gradient_ui::value_curve(ui, &format!("py-{name}"), &mut curve);
            curve.sort();
            if curve != before {
                c.value = json!(curve.keys);
                changed = true;
            }
        }
        ChannelKind::Xyz | ChannelKind::Rgb => {
            let axes = if c.kind == ChannelKind::Xyz {
                ["X", "Y", "Z"]
            } else {
                ["R", "G", "B"]
            };
            let unit = if c.kind == ChannelKind::Xyz {
                Unit::Distance
            } else {
                Unit::Scalar
            };
            let mut xyz: Vec<f64> = (0..3).map(|i| c.value[i].as_f64().unwrap_or(0.0)).collect();
            for (i, axis) in axes.iter().enumerate() {
                // UIC-114: "Name X", then "Y", "Z".
                let row = if i == 0 {
                    format!("{label} {axis}")
                } else {
                    (*axis).to_owned()
                };
                lit(Some(i));
                if number(ui, &row, &mut xyz[i], unit) {
                    c.value = json!(xyz);
                    changed = true;
                }
            }
        }
        kind => {
            let (unit, shown, back): Shown = match kind {
                ChannelKind::Angle => (Unit::Angle, f64::to_degrees, f64::to_radians),
                ChannelKind::Percent => (Unit::Percent, |v| v * 100.0, |v| v / 100.0),
                ChannelKind::Distance => (Unit::Distance, |v| v, |v| v),
                _ => (Unit::Scalar, |v| v, |v| v),
            };
            let mut x = shown(c.value.as_f64().unwrap_or(0.0));
            lit(None);
            if number(ui, &label, &mut x, unit) {
                c.value = json!(back(x));
                changed = true;
            }
        }
    }
    (dragged, changed)
}
