//! `command_help` for the types `meshop.create` and `selop.create` take:
//! which there are, and each one's values with their units and defaults.
//! Read from the types themselves, so a new one (a kit's too) is listed.
use crate::kits::kit_selection_op::KitSelectionOp;
use crate::meshop_selection::{SelKind, SelOp};
use crate::meshop_types::{Field, FieldKind, OpDef, op_def};
use serde_json::{Value, json};

/// Every selection operation type `selop.create` takes. Several menu rows
/// make the same type with other values, so a type lists all its labels.
pub(super) fn selection_types() -> Value {
    let mut types: Vec<(String, Vec<String>)> = Vec::new();
    for (label, kind) in SelKind::creatable() {
        let Some(id) = kind.type_id() else { continue };
        match types.iter_mut().find(|(t, _)| *t == id) {
            Some((_, labels)) => labels.push(label.into()),
            None => types.push((id, vec![label.into()])),
        }
    }
    types
        .into_iter()
        .map(|(id, labels)| json!({"type": id, "label": labels.join(", ")}))
        .collect()
}

/// The help entry of the type `id`, a Mesh Operation's or a selection
/// operation's.
pub(super) fn type_entry(id: &str) -> Option<Value> {
    op_def(id)
        .map(|def| operation_entry(&*def))
        .or_else(|| selection_entry(id))
}

fn operation_entry(def: &dyn OpDef) -> Value {
    // What a newly added step holds, which a type may set itself.
    let mut defaults = def.defaults();
    def.created(&mut defaults, &[]);
    let none = serde_json::Map::new();
    let values = fields_help(def.fields(), defaults.as_object().unwrap_or(&none));
    json!({
        "meshop_type": def.id(),
        "label": def.label(),
        "about": "Add it with meshop.create, change its values with meshop_set.",
        "values": values,
        "selection": def.takes_selection().then(|| def.selection_element().plural()),
        "falloffs": def.takes_falloffs(),
    })
}

fn selection_entry(id: &str) -> Option<Value> {
    let (label, kind) = SelKind::creatable()
        .into_iter()
        .find(|(_, k)| k.type_id().as_deref() == Some(id))?;
    if let SelKind::Kit(pick) = &kind {
        return kit_selection_entry(&*pick.rule()?, &kind);
    }
    let mut defaults = serde_json::to_value(SelOp::new(kind)).ok()?;
    defaults.as_object_mut()?.remove("type");
    Some(json!({
        "selop_type": id,
        "label": label,
        "about": "Add it with selop.create, change its values with selop.edit. \
                  Angles are in degrees, distances in metres.",
        "defaults": defaults,
    }))
}

/// A kit's rule: its own values, as a Mesh Operation's are listed.
fn kit_selection_entry(rule: &KitSelectionOp, kind: &SelKind) -> Option<Value> {
    let defaults = rule.defaults();
    let row = SelOp::new(kind.clone());
    Some(json!({
        "selop_type": rule.id(),
        "label": rule.decl().label,
        "kit": rule.kit_name(),
        "about": rule.decl().hint.as_deref().unwrap_or(
            "Add it with selop.create, change its values with selop.edit."
        ),
        "values": fields_help(rule.fields(), &defaults),
        "defaults": { "blendmode": row.blend, "space": row.space },
    }))
}

fn fields_help(fields: &[Field], defaults: &serde_json::Map<String, Value>) -> Vec<Value> {
    fields
        .iter()
        .filter(|f| f.kind != FieldKind::Hidden)
        .map(|f| {
            json!({
                "name": &*f.key,
                "label": &*f.label,
                "type": value_type(&f.kind),
                "default": defaults.get(&*f.key),
            })
        })
        .collect()
}

/// What a value is, in words, with its unit.
fn value_type(kind: &FieldKind) -> String {
    match kind {
        FieldKind::Distance => "number, metres".into(),
        FieldKind::Angle => "number, radians".into(),
        FieldKind::Percent => "number, fraction (1 = 100%)".into(),
        FieldKind::Number => "number".into(),
        FieldKind::Count { min, max } => format!("integer, {min} to {max}"),
        FieldKind::Choice(names) => {
            let choices: Vec<String> = names
                .iter()
                .enumerate()
                .map(|(n, name)| format!("{n} = {name}"))
                .collect();
            format!("integer: {}", choices.join(", "))
        }
        FieldKind::Check => "boolean".into(),
        FieldKind::Text | FieldKind::LongText => "string".into(),
        FieldKind::Font => "string, a font name (empty = the default font)".into(),
        FieldKind::Item => "integer, a mesh item's id (0 = none)".into(),
        FieldKind::Items => "array of mesh item ids".into(),
        FieldKind::Locators => "array of locator ids".into(),
        FieldKind::AnyItem => "integer, an item's id (0 = none)".into(),
        FieldKind::AlongPath => {
            "array of keys along the curve, {at, out, shape}: at is a fraction \
             of its length, out a fraction (1 = 100%), shape Smooth, Linear or Stepped"
                .into()
        }
        FieldKind::Hidden => "not shown".into(),
    }
}
