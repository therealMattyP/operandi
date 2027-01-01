//! World items in the app (core physics_world.rs): one Simulation tab for
//! every kind. It draws a row per key of the item's settings, as the
//! kind's `fields` table (physics_world_kinds.rs) says, so a new kind
//! needs no panel code. The water surface and other results show through
//! the evaluated scene, so there is nothing extra to draw.
//!
//! Every edit goes through `Command::Physics(PhysicsCommand::World)`, the
//! same operation `operandi.physics.world.set` runs (UIC-225). World items
//! go beyond the handoff spec: labels, layout and defaults are
//! provisional.
use crate::*;
use operandi_core::physics_commands::PhysicsCommand;
use operandi_core::physics_world::WorldEdit;
use operandi_core::physics_world_commands::WorldCommand;
use operandi_core::physics_world_kinds::{self as kinds, WorldField};
use serde_json::{Map, Value};

/// The Properties tab of a World item.
pub(crate) const WORLD_TAB: &str = "Simulation";
/// The pseudo key of a kind's `fields` for the item's links.
const LINKS: &str = "links";
const GENERAL: &str = "Simulation";
const OTHER: &str = "Other";

/// What a row read: the item's settings over the kind's defaults, and
/// its links and the items it may pick from.
struct Shown<'a> {
    id: u64,
    settings: Map<String, Value>,
    links: Vec<u64>,
    items: &'a [(u64, String)],
}

impl Operandi {
    /// The Simulation tab.
    pub(crate) fn world_tab(&mut self, ui: &mut Ui) {
        let Some(item) = self.editor.scene.active().cloned() else {
            return;
        };
        let Some(world) = item.world_item().cloned() else {
            return;
        };
        let Some(kind) = kinds::kind(&world.kind) else {
            ui.colored_label(ui.visuals().error_fg_color, unknown(&world.kind));
            return;
        };
        let items: Vec<(u64, String)> = (self.editor.scene.items.iter())
            .filter(|i| {
                i.id != item.id && ((i.is_mesh() && !i.is_world()) || i.is_transform_locator())
            })
            .map(|i| (i.id, i.name.clone()))
            .collect();
        let mut settings = match (kind.defaults)() {
            Value::Object(m) => m,
            _ => Map::new(),
        };
        if let Value::Object(own) = &world.settings {
            settings.extend(own.clone());
        }
        let shown = Shown {
            id: item.id,
            settings,
            links: world.links.clone(),
            items: &items,
        };
        let mut edits = Vec::new();
        crate::form::rows::section(ui, GENERAL, false, |ui| {
            let mut on = world.enabled;
            crate::option_row::check(ui, "Enable", &mut on)
                .on_hover_text("Off simulates nothing; the item shows its own mesh");
            if on != world.enabled {
                edits.push(WorldEdit::Enabled(on));
            }
        });
        for section in sections(kind.fields) {
            crate::form::rows::section(ui, section, false, |ui| {
                for field in kind.fields.iter().filter(|f| f.section == section) {
                    edits.extend(field_row(ui, field, &shown));
                }
            });
        }
        others(ui, kind.fields, &shown, &mut edits);
        for edit in edits {
            self.run(Command::Physics(PhysicsCommand::World(
                WorldCommand::Edit {
                    items: self.editor.scene.picked_items(),
                    edit,
                },
            )));
        }
        if let Some(why) = self.editor.scene.world_problem(item.id) {
            ui.colored_label(ui.visuals().error_fg_color, why);
        }
    }
}

fn unknown(kind: &str) -> String {
    format!("This build has no {kind} simulation")
}

/// The sections of `fields`, in their first row's order.
fn sections(fields: &[WorldField]) -> Vec<&'static str> {
    let mut all: Vec<&'static str> = Vec::new();
    for f in fields {
        if !all.contains(&f.section) {
            all.push(f.section);
        }
    }
    all
}

/// The settings `fields` doesn't list, under their own names.
fn others(ui: &mut Ui, fields: &[WorldField], shown: &Shown, edits: &mut Vec<WorldEdit>) {
    let rest: Vec<String> = (shown.settings.keys())
        .filter(|k| !fields.iter().any(|f| f.key == k.as_str()))
        .cloned()
        .collect();
    if rest.is_empty() {
        return;
    }
    crate::form::rows::section(ui, OTHER, true, |ui| {
        for key in rest {
            let label = title_of(&key);
            let field = WorldField::number("", "", "", (OTHER, ""), (0.01, [-f64::MAX, f64::MAX]));
            edits.extend(value_row(ui, &key, &label, &field, shown));
        }
    });
}

/// "cellSize" as "Cell Size".
pub(crate) fn title_of(key: &str) -> String {
    let mut out = String::new();
    for (i, c) in key.chars().enumerate() {
        if i == 0 {
            out.extend(c.to_uppercase());
        } else if c.is_uppercase() {
            out.push(' ');
            out.push(c);
        } else if c == '_' {
            out.push(' ');
        } else {
            out.push(c);
        }
    }
    out
}

/// One field's row(s), and the edit it made.
fn field_row(ui: &mut Ui, field: &WorldField, shown: &Shown) -> Option<WorldEdit> {
    if field.key == LINKS {
        let mut next = shown.links.clone();
        let changed = item_list(ui, field, shown, &mut next);
        return changed.then_some(WorldEdit::Links(next));
    }
    value_row(ui, field.key, field.label, field, shown)
}

/// A setting's row, drawn by what its value is.
fn value_row(
    ui: &mut Ui,
    key: &str,
    label: &str,
    field: &WorldField,
    shown: &Shown,
) -> Option<WorldEdit> {
    let old = shown.settings.get(key)?;
    let tip = if field.tip.is_empty() {
        label
    } else {
        field.tip
    };
    let next = match old {
        Value::Bool(on) => {
            let mut v = *on;
            crate::option_row::check(ui, label, &mut v).on_hover_text(tip);
            Value::Bool(v)
        }
        Value::Number(n) => {
            let mut v = n.as_f64().unwrap_or(0.0);
            number(ui, label, tip, field, &mut v);
            serde_json::json!(v)
        }
        Value::Object(parts) => Value::Object(part_checks(ui, field, tip, parts)),
        Value::Array(ids) => {
            let old: Vec<u64> = ids.iter().filter_map(Value::as_u64).collect();
            let mut next = old.clone();
            item_list(ui, field, shown, &mut next);
            serde_json::json!(next)
        }
        _ => {
            crate::option_row::value(ui, label, &old.to_string()).on_hover_text(tip);
            return None;
        }
    };
    changed(old, &next).then(|| WorldEdit::Setting(key.to_owned(), next))
}

/// Whether `next` differs from `old` (numbers compared as numbers, so a
/// drag that rounds back changes nothing).
fn changed(old: &Value, next: &Value) -> bool {
    match (old.as_f64(), next.as_f64()) {
        (Some(a), Some(b)) => a != b,
        _ => old != next,
    }
}

fn number(ui: &mut Ui, label: &str, tip: &str, field: &WorldField, value: &mut f64) {
    let [low, high] = field.range;
    crate::option_row::field_row(ui, label, |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(value)
                .speed(field.step)
                .range(low..=high)
                .max_decimals(4)
                .suffix(field.unit),
        )
        .on_hover_text(tip);
    });
}

/// A check box per part of an object setting.
fn part_checks(
    ui: &mut Ui,
    field: &WorldField,
    tip: &str,
    parts: &Map<String, Value>,
) -> Map<String, Value> {
    let mut next = parts.clone();
    let named: Vec<(String, String)> = if field.parts.is_empty() {
        let keys = parts.keys().filter(|k| parts[*k].is_boolean());
        keys.map(|k| (k.clone(), title_of(k))).collect()
    } else {
        let parts = field.parts.iter();
        parts.map(|(k, l)| (k.to_string(), l.to_string())).collect()
    };
    for (key, label) in named {
        let mut on = parts.get(&key).and_then(Value::as_bool).unwrap_or(false);
        crate::option_row::check(ui, &label, &mut on).on_hover_text(tip);
        next.insert(key, Value::Bool(on));
    }
    next
}

/// A list of items: a picker per entry (picking "(none)" takes it out),
/// then one to add another. Returns whether it changed.
fn item_list(ui: &mut Ui, field: &WorldField, shown: &Shown, ids: &mut Vec<u64>) -> bool {
    let tip = field.tip;
    let mut options: Vec<(Option<u64>, &str)> = vec![(None, "(none)")];
    options.extend(
        shown
            .items
            .iter()
            .map(|(id, name)| (Some(*id), name.as_str())),
    );
    let before = ids.clone();
    let mut kept = Vec::new();
    for (n, id) in before.iter().enumerate() {
        let mut pick = Some(*id);
        let label = if n == 0 { field.label } else { "" };
        let key = format!("world-{}-{}-{n}", shown.id, field.key);
        crate::option_row::choice(ui, &key, label, &mut pick, &options)
            .response
            .on_hover_text(tip);
        kept.extend(pick);
    }
    let mut add = None;
    let label = if before.is_empty() { field.label } else { "" };
    let key = format!("world-{}-{}-add", shown.id, field.key);
    let mut adding: Vec<(Option<u64>, &str)> = vec![(None, "Add Item…")];
    adding.extend(
        options
            .iter()
            .skip(1)
            .filter(|(i, _)| !kept.contains(&i.unwrap())),
    );
    crate::option_row::choice(ui, &key, label, &mut add, &adding)
        .response
        .on_hover_text(tip);
    kept.extend(add);
    *ids = kept;
    *ids != before
}
