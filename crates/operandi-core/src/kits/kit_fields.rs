//! The values a kit asks for (`[[importer.option]]`, docs/KITS.md): their
//! defaults and the check that a value fits its kind. The field kinds are
//! kit API 2's `[[meshop.field]]` kinds (kit_manifest.rs `FIELD_KINDS`).
use crate::Result;
use crate::kit_manifest::MeshOpField;
use serde_json::{Value, json};

/// A field's default as JSON, checked against its kind.
pub fn default_value(f: &MeshOpField) -> Result<Value> {
    let given = f.default.as_ref().map(|v| match v {
        toml::Value::String(s) => json!(s),
        toml::Value::Integer(i) => json!(i),
        toml::Value::Float(x) => json!(x),
        toml::Value::Boolean(b) => json!(b),
        toml::Value::Array(a) if f.kind == "color" => json!(a),
        toml::Value::Array(a) => json!(
            a.iter()
                .filter_map(toml::Value::as_integer)
                .collect::<Vec<_>>()
        ),
        _ => Value::Null,
    });
    let v = match f.kind.as_str() {
        "distance" | "angle" | "percent" | "number" => given.unwrap_or(json!(0.0)),
        "count" => given.unwrap_or(json!(f.min.unwrap_or(0))),
        "choice" | "item" => given.unwrap_or(json!(0)),
        "check" => given.unwrap_or(json!(false)),
        "text" => given.unwrap_or(json!("")),
        "color" => given.unwrap_or(json!([0.8, 0.8, 0.8])),
        _ => given.unwrap_or(json!([])),
    };
    check_value(f, &v).map(|()| v)
}

/// Whether `v` fits field `f` (its kind, range and choices).
pub(crate) fn check_value(f: &MeshOpField, v: &Value) -> Result<()> {
    let bad = || Err(format!("{} must be a {}", f.key, f.kind));
    match f.kind.as_str() {
        "distance" | "angle" | "percent" | "number" => match v.as_f64() {
            Some(x) if x.is_finite() => Ok(()),
            _ => bad(),
        },
        "count" => {
            let (least, most) = f.count_range();
            match v.as_u64() {
                Some(n) if (u64::from(least)..=u64::from(most)).contains(&n) => Ok(()),
                _ => Err(format!(
                    "{} must be a whole number {least} to {most}",
                    f.key
                )),
            }
        }
        "choice" => match v.as_u64() {
            Some(n) if (n as usize) < f.choices.len() => Ok(()),
            _ => bad(),
        },
        "item" => v
            .as_u64()
            .map(|_| ())
            .ok_or_else(|| format!("{} must be an item id", f.key)),
        "check" => v
            .as_bool()
            .map(|_| ())
            .ok_or_else(|| format!("{} must be true or false", f.key)),
        "text" => v
            .as_str()
            .map(|_| ())
            .ok_or_else(|| format!("{} must be a text", f.key)),
        "color" => match v.as_array() {
            Some(a)
                if a.len() == 3
                    && a.iter()
                        .all(|x| x.as_f64().is_some_and(|c| c.is_finite() && c >= 0.)) =>
            {
                Ok(())
            }
            _ => Err(format!(
                "{} must be a colour with exactly three finite numbers 0 or more (0.8 0.2 0.1)",
                f.key
            )),
        },
        _ => match v.as_array() {
            Some(a) if a.iter().all(|x| x.as_u64().is_some()) => Ok(()),
            _ => Err(format!("{} must be a list of item ids", f.key)),
        },
    }
}
