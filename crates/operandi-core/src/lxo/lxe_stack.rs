//! The transform items of an LXE mesh that has more than a scale, rotation
//! and translation: its pivot, added and Zero rows (`transform_rows_write.rs`
//! writes them). They are read by the same rules as any other file's
//! (`phase1::item_transform`).
use super::lxe::{Item, Value};
use super::phase1::{self, RawItem};
use super::transform_stack_import::{INVERSE_LINK, is_known_type};
use super::{Control, Report, Result};
use crate::Transform;
use crate::scene_items::transform_stack::TransformStack;
use std::collections::BTreeMap;

const PLAIN: [&str; 3] = ["scale", "rotation", "translation"];

/// The transform items of each mesh that has other ones than the plain
/// three, by their place in its stack. `None` when one isn't an LXE row.
pub(super) fn stacks(
    items: &BTreeMap<u32, Item>,
    values: &BTreeMap<u32, BTreeMap<String, Value>>,
) -> Option<BTreeMap<u32, BTreeMap<u32, RawItem>>> {
    let mut all: BTreeMap<u32, BTreeMap<u32, Vec<u32>>> = BTreeMap::new();
    for (id, item) in items {
        if let Some((mesh, number)) = item.core {
            let row = all.entry(mesh).or_default().entry(number).or_default();
            row.push(*id);
        }
    }
    all.retain(|_, rows| {
        rows.iter().any(|(number, ids)| {
            let plain = PLAIN.get(*number as usize);
            ids.iter().any(|id| plain != Some(&&*items[id].kind))
        })
    });
    let read = |rows: BTreeMap<u32, Vec<u32>>| {
        rows.into_iter()
            .map(|(number, ids)| match ids[..] {
                [id] => Some((number, raw(id, &items[&id], values.get(&id)?)?)),
                _ => None,
            })
            .collect::<Option<_>>()
    };
    all.into_iter()
        .map(|(mesh, rows)| Some((mesh, read(rows)?)))
        .collect()
}

/// `item` as the general reader holds one.
fn raw(id: u32, item: &Item, values: &BTreeMap<String, Value>) -> Option<RawItem> {
    let known = matches!(values.get("type"), Some(Value::Text(word)) if is_known_type(word));
    known.then(|| RawItem {
        id,
        kind: item.kind.clone(),
        visible_name: item.visible_name.clone(),
        channels: values
            .iter()
            .map(|(name, value)| {
                let value = match value {
                    Value::Float(v) => phase1::Value::Number(*v),
                    Value::Text(t) => phase1::Value::Text(t.clone()),
                };
                (name.clone(), value)
            })
            .collect(),
        links: item
            .inverse
            .map(|target| (INVERSE_LINK.to_string(), target, 0))
            .into_iter()
            .collect(),
        ..Default::default()
    })
}

/// The transform and stack `rows` make.
pub(super) fn transform(
    rows: &BTreeMap<u32, RawItem>,
    control: &mut Control<'_>,
    report: &mut Report,
) -> Result<(Transform, Option<TransformStack>)> {
    control.check("LXE transform rows")?;
    let rows: Vec<(u32, &RawItem)> = rows.iter().map(|(n, row)| (*n, row)).collect();
    Ok(phase1::item_transform(&rows, report))
}
