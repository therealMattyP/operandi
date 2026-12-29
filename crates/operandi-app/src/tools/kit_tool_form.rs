//! Tool Properties of a kit's tool: a row per `[[tool.field]]`, in the
//! manifest's order. A kit's falloff has the same rows ([`value_row`]). The rows drive `Parameters::kit`, so typing, hauls,
//! the value strip and `tool.attr` work as for Operandi's own tools.
use crate::form::Unit;
use crate::tool_form::{self as tf, Field, ToolForm};
use crate::*;
use operandi_core::kit_tools::KitTool;
use operandi_core::kits::kit_manifest::MeshOpField;
use serde_json::{Value, json};

/// The rows of `tool`.
pub(crate) fn kit_tool_form(tool: KitTool, f: &mut ToolForm<Parameters>) {
    let decl = &tool.info().decl;
    let amounts = decl.amounts();
    for tool_field in &decl.fields {
        let field = &tool_field.field;
        let key = &field.key;
        let Some(mut row) = value_row(key, field, get(key), put(key)) else {
            continue;
        };
        // PF-03: the short view has what a drag changes, or every value of
        // a tool without drags.
        if amounts.is_empty() || amounts.contains(field.key.as_str()) {
            row = row.mini();
        }
        f.field(row);
    }
    if let Some(hint) = &decl.hint {
        f.note(hint.clone());
    }
}

/// Reads value `key`; every value is there from the tool's start.
fn get(key: &str) -> impl Fn(&Parameters) -> Value + 'static {
    let key = key.to_owned();
    move |p| p.kit.get(&key).cloned().unwrap_or_default()
}

fn put(key: &str) -> impl Fn(&mut Parameters, Value) + 'static {
    let key = key.to_owned();
    move |p, value| {
        p.kit.insert(key.clone(), value);
    }
}

/// The row of one value of a kit, known to the form as `id`. `None` for a
/// kind the manifest reader doesn't let through.
pub(crate) fn value_row<P: 'static>(
    id: &str,
    field: &MeshOpField,
    get: impl Fn(&P) -> Value + 'static,
    put: impl Fn(&mut P, Value) + 'static,
) -> Option<Field<P>> {
    let label = &field.label;
    let row = match field.kind.as_str() {
        "distance" => number(id, label, Unit::Distance, get, put),
        "angle" => number(id, label, Unit::Angle, get, put),
        "percent" => number(id, label, Unit::Percent, get, put),
        "number" => number(id, label, Unit::Scalar, get, put),
        "count" => count(id, field, get, put),
        "check" => tf::check(
            id,
            label,
            move |p| get(p).as_bool().unwrap_or_default(),
            move |p, on| put(p, json!(on)),
        ),
        "choice" => {
            let options: Vec<(u64, &str)> = (0..)
                .zip(field.choices.iter().map(String::as_str))
                .collect();
            tf::choice(
                id,
                label,
                &options,
                move |p| get(p).as_u64().unwrap_or_default(),
                move |p, index| put(p, json!(index)),
            )
        }
        "text" => tf::text(
            id,
            label,
            move |p| get(p).as_str().unwrap_or_default().to_owned(),
            move |p, text| put(p, json!(text)),
        ),
        _ => return None,
    };
    Some(match &field.hint {
        Some(hint) => row.tip(hint),
        None => row,
    })
}

/// A number in the unit it is typed in; the kit gets metres, radians and
/// fractions (1 is 100 %), as a Mesh Stack step does.
fn number<P: 'static>(
    key: &str,
    label: &str,
    unit: Unit,
    get: impl Fn(&P) -> Value + 'static,
    put: impl Fn(&mut P, Value) + 'static,
) -> Field<P> {
    let shown = match unit {
        Unit::Angle => f64::to_degrees(1.),
        Unit::Percent => 100.,
        _ => 1.,
    };
    tf::number(
        key,
        label,
        unit,
        move |p| get(p).as_f64().unwrap_or_default() * shown,
        move |p, typed| {
            if !typed.is_finite() {
                return Err("type a number".into());
            }
            put(p, json!(typed / shown));
            Ok(())
        },
    )
}

fn count<P: 'static>(
    key: &str,
    field: &MeshOpField,
    get: impl Fn(&P) -> Value + 'static,
    put: impl Fn(&mut P, Value) + 'static,
) -> Field<P> {
    let (least, most) = field.count_range();
    let mut row = tf::number(
        key,
        &field.label,
        Unit::Count,
        move |p| get(p).as_f64().unwrap_or_default(),
        move |p, typed| {
            if typed.fract() != 0. || !(f64::from(least)..=f64::from(most)).contains(&typed) {
                return Err(format!("a whole number from {least} to {most}"));
            }
            put(p, json!(typed as u32));
            Ok(())
        },
    );
    row.row = row.row.range(f64::from(least), f64::from(most));
    row
}
