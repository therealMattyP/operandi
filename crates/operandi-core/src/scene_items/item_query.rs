//! `operandi.item.list` (UIC-163): every item as JSON, for scripts and
//! kits (docs/KITS.md, kit API 2). A kit finds the items it made by their
//! tags (`tag:<Type>` channels) instead of keeping ids of its own.
use serde_json::{Map, Value, json};

/// The handler behind the registry entry: a query changes nothing.
pub fn run(
    _: &mut crate::Editor,
    _: &str,
    _: &Map<String, Value>,
) -> Result<Option<crate::Command>, String> {
    Ok(None)
}

/// Every word [`kind`] gives.
pub const KINDS: [&str; 16] = [
    "backdrop",
    "camera",
    "environment",
    "falloff",
    "generator",
    "groupLocator",
    "kit",
    "light",
    "locator",
    "mesh",
    "push_apart",
    "replicator",
    "section_cut",
    "splats",
    "texture_locator",
    "volume",
];

/// What kind of item it is: the one list of words `operandi.item.list`,
/// `scene_info` and `item_get` share. "mesh" is only an item that holds a
/// mesh ([`crate::ItemData::is_mesh`]).
pub fn kind(i: &crate::Item) -> &'static str {
    if i.camera.is_some() {
        "camera"
    } else if i.light.is_some() {
        "light"
    } else if i.backdrop.is_some() {
        "backdrop"
    } else if i.environment.is_some() {
        "environment"
    } else if i.kit.is_some() {
        "kit"
    } else if i.is_group_locator() {
        "groupLocator"
    } else if i.locator.is_some() {
        "locator"
    } else if i.falloff.is_some() {
        "falloff"
    } else if i.replicator.is_some() {
        "replicator"
    } else if i.generator.is_some() {
        "generator"
    } else if i.push_apart.is_some() {
        "push_apart"
    } else if i.volume.is_some() {
        "volume"
    } else if i.section_cut.is_some() {
        "section_cut"
    } else if i.splats.is_some() {
        "splats"
    } else if i.texture.is_some() {
        "texture_locator"
    } else {
        "mesh"
    }
}

/// `operandi.item.list [tag:<Type>] [value:<v>]`: id, name, kind, parent,
/// visible, tags and item groups of each item, in Items-list order; with `tag`, only the
/// items that have that tag (with `value`, that value too).
pub fn answer(
    e: &crate::Editor,
    name: &str,
    a: &Map<String, Value>,
) -> Option<Result<String, String>> {
    if name != "operandi.item.list" {
        return None;
    }
    let want_tag = a.get("tag").and_then(Value::as_str).map(str::trim);
    let want_value = a.get("value").map(|v| match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    });
    let items: Vec<Value> =
        e.scene
            .items
            .iter()
            .filter(|i| match want_tag {
                None => true,
                Some(kind) => {
                    i.common.extras.tags.iter().any(|t| {
                        t.kind == kind && want_value.as_ref().is_none_or(|v| &t.value == v)
                    })
                }
            })
            .map(|i| {
                let tags: Map<String, Value> = i
                    .common
                    .extras
                    .tags
                    .iter()
                    .map(|t| (t.kind.clone(), Value::String(t.value.clone())))
                    .collect();
                json!({
                    "id": i.id,
                    "name": i.name,
                    "kind": kind(i),
                    "parent": i.parent,
                    "visible": i.visible,
                    // The active item and the others selected with it.
                    "selected": e.scene.selection.item == Some(i.id)
                        || e.scene.selection.also.contains(&i.id),
                    "tags": tags,
                    // The item groups it is in, by name (Groups panel).
                    "groups": e
                        .scene
                        .groups_of(i.id)
                        .into_iter()
                        .filter_map(|g| e.scene.group(g).map(|g| g.name.clone()))
                        .collect::<Vec<_>>(),
                })
            })
            .collect();
    Some(Ok(Value::Array(items).to_string()))
}

/// `operandi.itemGroup.add name:<group> [items:<ids>]` and
/// `operandi.itemGroup.remove name:<group> [items:<ids>]`: put items (by
/// default the selected ones) into the item group called `name`, making
/// it when there is none, or take them out; one undo step. For scripts and
/// kits (an exporter's AE_Export group) as the Groups panel does it.
pub fn group_run(
    e: &mut crate::Editor,
    name: &str,
    a: &Map<String, Value>,
) -> Result<Option<crate::Command>, String> {
    let group = a
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .ok_or(format!("{name} needs name:<group>"))?;
    let items: Vec<u64> = match a.get("items") {
        None | Some(Value::Null) => {
            let s = &e.scene.selection;
            s.item.into_iter().chain(s.also.iter().copied()).collect()
        }
        Some(v) => {
            let text = match v {
                Value::String(t) => t.clone(),
                other => other.to_string(),
            };
            text.split(',')
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(|p| {
                    p.parse::<u64>()
                        .map_err(|_| format!("items: {p} isn't an item id"))
                        .and_then(|id| e.scene.item(id).map(|_| id).ok_or(format!("No item {id}")))
                })
                .collect::<Result<_, _>>()?
        }
    };
    let mut unique = Vec::new();
    for id in items {
        if !unique.contains(&id) {
            unique.push(id);
        }
    }
    if unique.is_empty() {
        return Err("Select the items first".into());
    }
    let found = e
        .scene
        .groups
        .iter()
        .find(|g| g.name == group)
        .map(|g| g.id);
    match (name, found) {
        ("operandi.itemGroup.add", None) => Ok(Some(crate::Command::NewGroup {
            name: Some(group.to_string()),
            members: unique,
        })),
        ("operandi.itemGroup.add", Some(g)) => {
            let members = e.scene.group_members(g);
            let new: Vec<u64> = unique
                .into_iter()
                .filter(|i| !members.contains(i))
                .collect();
            if new.is_empty() {
                return Err(format!("They are already in {group}"));
            }
            Ok(Some(crate::Command::AddToGroup {
                group: g,
                items: new,
            }))
        }
        (_, None) => Err(format!("No item group {group}")),
        (_, Some(g)) => {
            let members = e.scene.group_members(g);
            let out: Vec<u64> = unique.into_iter().filter(|i| members.contains(i)).collect();
            if out.is_empty() {
                return Err(format!("None of them is in {group}"));
            }
            Ok(Some(crate::Command::RemoveFromGroup {
                group: g,
                items: out,
            }))
        }
    }
}
