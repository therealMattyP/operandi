//! Typed channel access for immutable API 4 snapshots and resolved plans.
use crate::animation::{self, AnimChannel, ChannelKey};
use crate::channels::{self, ChannelType, ChannelValue, Target};
use crate::editor::kit_edit::{Edit, EditPlan, PackageRecord};
use crate::time_tick::Tick;
use crate::{Command, Result, Scene};
use operandi_kit_api::identity::ItemId;
use operandi_kit_api::value::{ChannelAddress, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct ChannelDescriptor {
    pub address: ChannelAddress,
    pub value: Value,
    pub unit: Unit,
    pub range: Option<[f64; 2]>,
    pub keyable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Unitless,
    Metres,
    Radians,
    Fraction,
}

pub fn list(scene: &Scene, item: ItemId) -> Result<Vec<ChannelDescriptor>> {
    let attached = &scene
        .item(item.0)
        .ok_or("Missing channel item")?
        .common
        .kit_packages;
    let mut names: Vec<_> = channels::names(scene, Target::Item(item.0))
        .into_iter()
        .flat_map(|name| {
            if channels::find(scene, Target::Item(item.0), name)
                .is_some_and(|c| c.ty == ChannelType::Colour)
            {
                ["r", "g", "b"]
                    .map(|part| format!("{name}.{part}"))
                    .to_vec()
            } else {
                vec![name.to_string()]
            }
        })
        .collect();
    names.extend(animation::keyable_channels(scene, item.0));
    for (kind, package) in attached.iter() {
        if let Some(fields) = package.data.as_object() {
            names.extend(fields.keys().map(|field| format!("{kind}.{field}")));
        }
    }
    names.sort_unstable();
    names.dedup();
    Ok(names
        .into_iter()
        .filter_map(|key| describe(scene, ChannelAddress { item, key }).ok())
        .collect())
}

pub fn describe(scene: &Scene, address: ChannelAddress) -> Result<ChannelDescriptor> {
    describe_at(scene, address, scene.time.current)
}

pub(crate) fn describe_at(
    scene: &Scene,
    address: ChannelAddress,
    time: Tick,
) -> Result<ChannelDescriptor> {
    let (value, unit, keyable) = authored(scene, &address)?;
    let key = ChannelKey::new(address.item.0, &address.key);
    let value = scene
        .animation
        .channels
        .get(&key)
        .filter(|entry| !entry.curve.is_empty() && keyable)
        .map_or(value.clone(), |entry| {
            let sample = if scene.animation.setup {
                entry.rest
            } else {
                entry.curve.value_at(time)
            };
            match value {
                Value::Bool(_) => Value::Bool(sample >= 0.5),
                Value::Integer(_) => Value::Integer(sample.round() as i64),
                _ => Value::Number(sample),
            }
        });
    let range = (unit == Unit::Fraction).then_some([0.0, 1.0]);
    Ok(ChannelDescriptor {
        address,
        value,
        unit,
        range,
        keyable,
    })
}

/// The existing item.channel query can inspect an absent kit's values.
pub(crate) fn saved_field_text(scene: &Scene, item: u64, key: &str) -> Option<Result<String>> {
    let (kind, field) = package_field(key)?;
    let package = scene.item(item)?.common.kit_packages.get(kind)?;
    let data = package.data.get(field)?;
    let address = ChannelAddress {
        item: ItemId(item),
        key: key.into(),
    };
    Some(Ok(
        match describe(scene, address).map(|descriptor| descriptor.value) {
            Ok(Value::Bool(v)) => v.to_string(),
            Ok(Value::Integer(v)) => v.to_string(),
            Ok(Value::Number(v)) => v.to_string(),
            Ok(Value::Text(v)) => v,
            Ok(Value::Item(v)) => v.0.to_string(),
            Err(_) => data.to_string(),
        },
    ))
}

/// The command that sets field `key` (`<package>.<field>`) of a kit's data
/// on `item` from text, as [`saved_field_text`] writes it. `None` when the
/// item has no such field.
pub(crate) fn saved_field_command(
    scene: &Scene,
    item: u64,
    key: &str,
    text: &str,
) -> Option<Result<Command>> {
    let (kind, field) = package_field(key)?;
    let package = scene.item(item)?.common.kit_packages.get(kind)?;
    package.data.get(field)?;
    let address = ChannelAddress {
        item: ItemId(item),
        key: key.into(),
    };
    let bad = |takes: &str| format!("{key} takes {takes}, not \"{text}\"");
    let value = authored(scene, &address).and_then(|(old, _, _)| {
        let word = text.trim();
        Ok(match old {
            Value::Bool(_) => Value::Bool(crate::command_args::boolean(key, word)?),
            Value::Integer(_) => Value::Integer(word.parse().map_err(|_| bad("a whole number"))?),
            Value::Number(_) => Value::Number(crate::numeric::parse_quantity(
                word,
                crate::numeric::Quantity::Scalar,
            )?),
            Value::Text(_) => Value::Text(text.to_owned()),
            Value::Item(_) => Value::Item(ItemId(word.parse().map_err(|_| bad("an item id"))?)),
        })
    });
    Some(value.map(|value| {
        Command::KitEdit(std::sync::Arc::new(EditPlan {
            operations: vec![Edit::SetChannel {
                address,
                package_version: Some(package.version),
                value,
            }],
        }))
    }))
}

fn authored(scene: &Scene, address: &ChannelAddress) -> Result<(Value, Unit, bool)> {
    let item = scene.item(address.item.0).ok_or("Missing channel item")?;
    if let Some((kind, field)) = package_field(&address.key)
        && let Some(record) = item.common.kit_packages.get(kind)
    {
        let value = package_value(record, field)?;
        let keyable = numeric(&value).is_ok();
        return Ok((value, Unit::Unitless, keyable));
    }
    let keyable = animation::keyable(scene, item.id, &address.key);
    let target = Target::Item(item.id);
    if let Some(channel) = channels::find(scene, target, &address.key) {
        let value = (channel.get)(scene, target).ok_or("Missing channel value")?;
        let unit = match channel.ty {
            ChannelType::Distance => Unit::Metres,
            ChannelType::Angle => Unit::Radians,
            ChannelType::Percent => Unit::Fraction,
            _ => Unit::Unitless,
        };
        return Ok((convert_builtin(value)?, unit, keyable));
    }
    let key = ChannelKey::new(item.id, &address.key);
    let value = animation::read(scene, &key)
        .ok_or_else(|| format!("Unknown kit channel {}", address.key))?;
    let unit = match key.transform_part().map(|(group, _)| group) {
        Some("pos") => Unit::Metres,
        Some("rot") => Unit::Radians,
        _ => Unit::Unitless,
    };
    Ok((Value::Number(value), unit, keyable))
}

fn convert_builtin(value: ChannelValue) -> Result<Value> {
    Ok(match value {
        ChannelValue::Bool(v) => Value::Bool(v),
        ChannelValue::Int(v) => Value::Integer(v),
        ChannelValue::Enum(v) => Value::Integer(v as i64),
        ChannelValue::Float(v) => Value::Number(v),
        ChannelValue::Text(v) => Value::Text(v),
        ChannelValue::Item(Some(id)) => Value::Item(ItemId(id)),
        ChannelValue::Colour(_) | ChannelValue::Item(None) => {
            return Err("Channel has no scalar API 4 value".into());
        }
    })
}

pub(crate) fn package_field(key: &str) -> Option<(&str, &str)> {
    key.rsplit_once('.')
        .filter(|(kind, field)| kind.contains('.') && !field.is_empty())
}

fn package_value(record: &PackageRecord, field: &str) -> Result<Value> {
    let value = record.data.get(field).ok_or("Package field is missing")?;
    if let Some(value) = value.as_bool() {
        return Ok(Value::Bool(value));
    }
    if let Some(value) = value.as_i64() {
        return Ok(Value::Integer(value));
    }
    if let Some(value) = value.as_f64() {
        return Ok(Value::Number(value));
    }
    if let Some(value) = value.as_str() {
        return Ok(Value::Text(value.into()));
    }
    match serde_json::from_value(value.clone()) {
        Ok(Value::Item(id)) => Ok(Value::Item(id)),
        _ => Err("Package field has no scalar API 4 value".into()),
    }
}

fn numeric(value: &Value) -> Result<f64> {
    match value {
        Value::Number(v) if v.is_finite() => Ok(*v),
        Value::Integer(v) if v.unsigned_abs() <= (1 << f64::MANTISSA_DIGITS) => Ok(*v as f64),
        Value::Bool(v) => Ok(u8::from(*v).into()),
        _ => Err(
            "Channel requires a finite numeric, integer or boolean value within curve precision"
                .into(),
        ),
    }
}

fn check_type(old: &Value, value: &Value) -> Result<()> {
    if std::mem::discriminant(old) != std::mem::discriminant(value) {
        return Err("Kit channel value has the wrong type".into());
    }
    if matches!(value, Value::Number(v) if !v.is_finite()) {
        return Err("Kit channel value must be finite".into());
    }
    Ok(())
}

pub(crate) fn set(
    scene: &mut Scene,
    address: &ChannelAddress,
    version: Option<u32>,
    value: &Value,
) -> Result<()> {
    let (old, _, _) = authored(scene, address)?;
    check_type(&old, value)?;
    if let Value::Item(id) = value
        && scene.item(id.0).is_none()
    {
        return Err("Missing linked item".into());
    }
    if let Some(version) = version {
        let (kind, field) =
            package_field(&address.key).ok_or("Expected a qualified package field")?;
        let item = scene
            .item_mut(address.item.0)
            .ok_or("Missing package item")?;
        return item.common.kit_packages.change(kind, version, |record| {
            *record.data.get_mut(field).ok_or("Missing package field")? = match value {
                Value::Bool(v) => (*v).into(),
                Value::Integer(v) => (*v).into(),
                Value::Number(v) => (*v).into(),
                Value::Text(v) => v.clone().into(),
                Value::Item(_) => serde_json::to_value(value).map_err(|e| e.to_string())?,
            };
            Ok(())
        });
    }
    let key = ChannelKey::new(address.item.0, &address.key);
    let value = checked_builtin_number(scene, address, value)?;
    animation::write(scene, &key, value)?;
    let setup = scene.animation.setup;
    if let Some(entry) = scene.animation.channels.get_mut(&key) {
        entry.rest = value;
        if !setup && !entry.curve.is_empty() {
            let sampled = entry.curve.value_at(scene.time.current);
            animation::write(scene, &key, sampled)?;
        }
    }
    Ok(())
}

/// Applies an evaluated result to a scratch scene without touching keys or rest.
pub(crate) fn pose(scene: &mut Scene, address: &ChannelAddress, value: &Value) -> Result<Value> {
    let (old, _, keyable) = authored(scene, address)?;
    check_type(&old, value)?;
    if !keyable {
        return Err("Channel cannot be driven".into());
    }
    if let Some((kind, _)) = package_field(&address.key)
        && let Some(record) = scene
            .item(address.item.0)
            .and_then(|item| item.common.kit_packages.get(kind))
    {
        set(scene, address, Some(record.version), value)?;
    } else {
        let key = ChannelKey::new(address.item.0, &address.key);
        let numeric = checked_builtin_number(scene, address, value)?;
        animation::write(scene, &key, numeric)?;
    }
    authored(scene, address).map(|(current, _, _)| current)
}

fn checked_builtin_number(scene: &Scene, address: &ChannelAddress, value: &Value) -> Result<f64> {
    if let Value::Integer(choice) = value
        && let Some(channel) = channels::find(scene, Target::Item(address.item.0), &address.key)
        && let ChannelType::Enum(names) = channel.ty
        && usize::try_from(*choice).map_or(true, |index| index >= names.len())
    {
        return Err("Invalid kit channel choice".into());
    }
    numeric(value)
}

pub(crate) fn set_key(
    scene: &mut Scene,
    address: &ChannelAddress,
    version: Option<u32>,
    time: Tick,
    value: &Value,
) -> Result<()> {
    if time.seconds().abs() > crate::scene_time::MAX_SECONDS {
        return Err("Key time is out of range".into());
    }
    let (old, _, keyable) = authored(scene, address)?;
    check_type(&old, value)?;
    if !keyable {
        return Err("Kit channel can't hold keys".into());
    }
    let key = ChannelKey::new(address.item.0, &address.key);
    let value = if version.is_none() {
        checked_builtin_number(scene, address, value)?
    } else {
        numeric(value)?
    };
    let rest = numeric(&old)?;
    let stepped = matches!(old, Value::Bool(_) | Value::Integer(_));
    let package = package_field(&address.key)
        .and_then(|(kind, _)| scene.item(address.item.0)?.common.kit_packages.get(kind));
    match (package, version) {
        (Some(record), Some(v)) if record.version == v => {}
        (None, None) => {
            // Validate the value through the existing setter at the keyed
            // sample, even if the playhead is elsewhere.
            animation::write(&mut scene.clone(), &key, value)?;
        }
        _ => return Err("Kit channel schema does not match the saved package".into()),
    }
    let setup = scene.animation.setup;
    let entry = scene
        .animation
        .channels
        .entry(key.clone())
        .or_insert_with(|| AnimChannel {
            curve: crate::anim_curve::Curve {
                stepped,
                ..Default::default()
            },
            rest,
        });
    entry.curve.set(time, value);
    if version.is_none() {
        let posed = if setup {
            entry.rest
        } else {
            entry.curve.value_at(scene.time.current)
        };
        animation::write(scene, &key, posed)?;
    }
    Ok(())
}
