//! The bake item commands, `operandi.bake.item.*`: add, delete, change and
//! fill the lists of bake items, read them, and ask the app to bake
//! (bake items spec v2, sections 2, 3 and 8).
use super::{BakeFormat, BakeItem, BakeKind, BakeRequest, FIRST_TILE, LAST_TILE};
use crate::shader_tree::{Node, NodeId, NodeKind, TextureLayer, TextureSource};
use crate::{Command, Editor, Result, Scene};
use operandi_files::MAX_TEXTURE_SIDE;
use serde_json::{Map, Value, json};

type Args = Map<String, Value>;

/// Settings a texture bake item doesn't have: they come from the texture
/// and its image.
const OUTPUTS_ONLY: [&str; 12] = [
    "uvMap",
    "hiddenOutputs",
    "tangentNormal",
    "save",
    "width",
    "height",
    "pattern",
    "folder",
    "format",
    "udim",
    "udimStart",
    "udimEnd",
];

fn first_name(kind: BakeKind) -> &'static str {
    match kind {
        BakeKind::Outputs => "Bake Item",
        BakeKind::Textures => "Texture Bake Item",
    }
}

/// Runs the bake item commands that do something.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    match name {
        "operandi.bake.item.add" => add(e, a)?,
        "operandi.bake.item.delete" => {
            let ids = items_arg(&e.scene, a)?.ok_or("Give items (bake item ids or names)")?;
            step(e, "Delete Bake Item", |s| {
                s.bake_items.retain(|b| !ids.contains(&b.id));
                Ok(())
            })?;
        }
        "operandi.bake.item.set" => {
            let id = item_arg(&e.scene, a)?;
            step(e, "Bake Item Settings", |s| edit(bake_item(s, id)?, a))?;
        }
        "operandi.bake.item.link" => link(e, a)?,
        "operandi.bake.item.bake" => bake(e, a)?,
        _ => return Err(format!("Unknown command {name}")),
    }
    Ok(None)
}

/// Answers `operandi.bake.item.query`.
pub fn answer(e: &Editor, name: &str) -> Option<Result<String>> {
    if name != "operandi.bake.item.query" {
        return None;
    }
    let items = e.scene.bake_items.iter().map(|item| {
        let mut row = json!(item);
        row["kind"] = item.kind.word().into();
        row["textures"] = json!(item.textures);
        row["format"] = item.format.label().into();
        row["problems"] = super::checks::bake_problems(&e.scene, item)
            .into_iter()
            .map(|p| json!({"stops": p.stops, "text": p.text}))
            .collect();
        row
    });
    let items: Vec<Value> = items.collect();
    Some(serde_json::to_string_pretty(&items).map_err(|err| err.to_string()))
}

/// One undo step on the scene; an error or no change leaves none.
fn step(e: &mut Editor, label: &str, edit: impl FnOnce(&mut Scene) -> Result<()>) -> Result<()> {
    let before = e.scene.clone();
    if let Err(err) = edit(&mut e.scene) {
        e.scene = before;
        return Err(err);
    }
    if e.scene != before {
        e.record(label.into(), before);
        e.revision = e.revision.wrapping_add(1);
    }
    Ok(())
}

fn bake_item(s: &mut Scene, id: u64) -> Result<&mut BakeItem> {
    let found = s.bake_items.iter_mut().find(|b| b.id == id);
    found.ok_or_else(|| format!("No bake item {id}"))
}

fn add(e: &mut Editor, a: &Args) -> Result<()> {
    let kind = match text_arg(a, "kind")? {
        None => BakeKind::Outputs,
        Some(word) => (BakeKind::ALL.into_iter())
            .find(|k| k.word() == word)
            .ok_or_else(|| format!("kind is outputs or textures, not {word}"))?,
    };
    step(e, "Add Bake Item", |s| {
        if s.next_id >= u64::MAX - 1 {
            return Err("Scene item/identity budget exhausted".into());
        }
        let taken = s.bake_items.iter().map(|b| b.name.as_str());
        let mut item = BakeItem {
            id: s.next_id,
            name: crate::user_defaults::free_name_among(first_name(kind), taken),
            kind,
            ..BakeItem::default()
        };
        edit(&mut item, a)?;
        s.next_id += 1;
        s.bake_items.push(item);
        Ok(())
    })
}

/// Writes the settings named in `a` into `item`.
fn edit(item: &mut BakeItem, a: &Args) -> Result<()> {
    if item.kind == BakeKind::Textures
        && let Some(key) = OUTPUTS_ONLY.iter().find(|k| a.contains_key(**k))
    {
        return Err(format!(
            "A texture bake has no {key}: the texture and its image say it"
        ));
    }
    let texts = [
        ("uvMap", &mut item.uv_map),
        ("cage", &mut item.cage),
        ("pattern", &mut item.pattern),
        ("folder", &mut item.folder),
    ];
    for (key, setting) in texts {
        if let Some(text) = text_arg(a, key)? {
            *setting = text;
        }
    }
    if let Some(name) = text_arg(a, "name")? {
        let name = name.trim();
        if name.is_empty() {
            return Err("A bake item needs a name".into());
        }
        item.name = name.into();
    }
    let switches = [
        ("fromSource", &mut item.from_source),
        ("hiddenTargets", &mut item.hidden_targets),
        ("hiddenSources", &mut item.hidden_sources),
        ("hiddenOutputs", &mut item.hidden_outputs),
        ("tangentNormal", &mut item.tangent_normal),
        ("save", &mut item.save),
        ("udim", &mut item.udim),
    ];
    for (key, setting) in switches {
        if let Some(on) = bool_arg(a, key)? {
            *setting = on;
        }
    }
    let numbers = [
        ("width", &mut item.width, 1..=MAX_TEXTURE_SIDE),
        ("height", &mut item.height, 1..=MAX_TEXTURE_SIDE),
        ("udimStart", &mut item.udim_start, FIRST_TILE..=LAST_TILE),
        ("udimEnd", &mut item.udim_end, FIRST_TILE..=LAST_TILE),
    ];
    for (key, setting, range) in numbers {
        if let Some(number) = whole_arg(a, key)? {
            let fits = u32::try_from(number).ok().filter(|n| range.contains(n));
            *setting =
                fits.ok_or_else(|| format!("{key} is {} to {}", range.start(), range.end()))?;
        }
    }
    if let Some(distance) = number_arg(a, "distance")? {
        if !distance.is_finite() || distance < 0.0 {
            return Err("distance is 0 or more".into());
        }
        item.distance = distance;
    }
    if let Some(format) = text_arg(a, "format")? {
        let named = |f: &BakeFormat| f.label().eq_ignore_ascii_case(format.trim());
        item.format = BakeFormat::ALL.into_iter().find(named).ok_or_else(|| {
            let all: Vec<&str> = BakeFormat::ALL.iter().map(|f| f.label()).collect();
            format!("No format {format}; it is one of {}", all.join(", "))
        })?;
    }
    Ok(())
}

/// Adds to, replaces or takes from one of an item's lists.
fn link(e: &mut Editor, a: &Args) -> Result<()> {
    let id = item_arg(&e.scene, a)?;
    let list = text_arg(a, "list")?.ok_or("Give list (targets, sources, outputs or textures)")?;
    let kind = e.scene.bake_item(id).map(|b| b.kind).unwrap_or_default();
    if list == "outputs" && kind != BakeKind::Outputs {
        return Err("A texture bake has no outputs; use list:textures".into());
    }
    if list == "textures" && kind != BakeKind::Textures {
        return Err("Only a texture bake (kind:textures) has textures".into());
    }
    let ids = match list.as_str() {
        "targets" | "sources" => mesh_ids(&e.scene, a)?,
        "outputs" => layer_ids(&e.scene, a, "render output", |n| {
            matches!(n.kind, NodeKind::RenderOutput(_))
        })?,
        "textures" => layer_ids(&e.scene, a, "Image Map texture", is_image_map)?,
        _ => {
            return Err(format!(
                "list is targets, sources, outputs or textures, not {list}"
            ));
        }
    };
    let mode = text_arg(a, "mode")?.unwrap_or_else(|| "add".into());
    step(e, "Bake Item Links", |s| {
        let item = bake_item(s, id)?;
        let links = match list.as_str() {
            "targets" => &mut item.targets,
            "sources" => &mut item.sources,
            "textures" => &mut item.textures,
            _ => &mut item.outputs,
        };
        match mode.as_str() {
            "set" => links.clear(),
            "add" => {}
            "remove" => {
                links.retain(|l| !ids.contains(l));
                return Ok(());
            }
            _ => return Err(format!("mode is add, set or remove, not {mode}")),
        }
        for id in ids {
            if !links.contains(&id) {
                links.push(id);
            }
        }
        Ok(())
    })
}

/// The meshes `link` works on: `ids`, or those `from` names.
fn mesh_ids(scene: &Scene, a: &Args) -> Result<Vec<u64>> {
    if let Some(words) = list_arg(a, "ids")? {
        let meshes = || scene.items.iter().filter(|i| i.is_mesh());
        let find = |w: &String| {
            let by_id = meshes().find(|i| w.parse() == Ok(i.id));
            let found = by_id.or_else(|| meshes().find(|i| i.name == *w));
            found.map(|i| i.id).ok_or_else(|| format!("No mesh {w}"))
        };
        return words.iter().map(find).collect();
    }
    let from = text_arg(a, "from")?.unwrap_or_else(|| "selected".into());
    let ids = match from.as_str() {
        "selected" => scene.selected_meshes(),
        "active" => scene.active_meshes_not_hidden(),
        "inactive" => {
            let active = scene.active_meshes_not_hidden();
            let inactive =
                |i: &&crate::Item| i.is_mesh() && scene.shows(i) && !active.contains(&i.id);
            scene.items.iter().filter(inactive).map(|i| i.id).collect()
        }
        _ => return Err(format!("from is selected, active or inactive, not {from}")),
    };
    match ids.is_empty() {
        true => Err(format!("There are no {from} meshes")),
        false => Ok(ids),
    }
}

/// Whether a layer shows an image, which a texture bake can bake into.
pub fn is_image_map(node: &Node) -> bool {
    matches!(
        node.kind,
        NodeKind::Texture(TextureLayer {
            source: TextureSource::ImageMap { .. },
            ..
        })
    )
}

/// The Shader Tree layers `link` works on: those `wanted`, called `what`.
fn layer_ids(
    scene: &Scene,
    a: &Args,
    what: &str,
    wanted: impl Fn(&Node) -> bool,
) -> Result<Vec<NodeId>> {
    let words = list_arg(a, "ids")?.ok_or_else(|| format!("Give ids ({what} ids or names)"))?;
    let layers = || scene.shader_tree.nodes.iter().filter(|n| wanted(n));
    let find = |w: &String| {
        let by_id = layers().find(|n| w.parse() == Ok(n.id));
        let found = by_id.or_else(|| layers().find(|n| n.name == *w));
        found.map(|n| n.id).ok_or_else(|| format!("No {what} {w}"))
    };
    words.iter().map(find).collect()
}

/// Asks the app for a bake: `items` in the order given, the one at
/// `index`, or every item.
fn bake(e: &mut Editor, a: &Args) -> Result<()> {
    if bool_arg(a, "cancel")?.unwrap_or(false) {
        e.anim.bake_requests.push(BakeRequest::Cancel);
        return Ok(());
    }
    let all = &e.scene.bake_items;
    let ids = match (items_arg(&e.scene, a)?, whole_arg(a, "index")?) {
        (Some(_), Some(_)) => return Err("Give items or index, not both".into()),
        (Some(ids), None) => ids,
        (None, Some(index)) => {
            let item = usize::try_from(index).ok().and_then(|i| all.get(i));
            let missing = || format!("No bake item {index}: there are {}, from 0", all.len());
            vec![item.ok_or_else(missing)?.id]
        }
        (None, None) => all.iter().map(|b| b.id).collect(),
    };
    if ids.is_empty() {
        return Err("There are no bake items".into());
    }
    let create_folders = bool_arg(a, "createFolder")?.unwrap_or(false);
    e.anim.bake_requests.push(BakeRequest::Bake {
        items: ids,
        create_folders,
    });
    Ok(())
}

/// `item:` as an id or a name; the only bake item without it.
fn item_arg(scene: &Scene, a: &Args) -> Result<u64> {
    match (list_arg(a, "item")?.as_deref(), scene.bake_items.as_slice()) {
        (Some([word]), _) => find_item(scene, word),
        (None, [only]) => Ok(only.id),
        _ => Err("Give item (one bake item's id or name)".into()),
    }
}

/// `items:` as ids or names.
fn items_arg(scene: &Scene, a: &Args) -> Result<Option<Vec<u64>>> {
    let words = list_arg(a, "items")?;
    let find = |words: Vec<String>| words.iter().map(|w| find_item(scene, w)).collect();
    words.map(find).transpose()
}

fn find_item(scene: &Scene, word: &str) -> Result<u64> {
    let items = &scene.bake_items;
    let by_id = items.iter().find(|b| word.parse() == Ok(b.id));
    if let Some(item) = by_id {
        return Ok(item.id);
    }
    let mut named = items.iter().filter(|b| b.name == word);
    match (named.next(), named.next()) {
        (Some(item), None) => Ok(item.id),
        (Some(_), Some(_)) => Err(format!("Several bake items are called {word}; give an id")),
        (None, _) => Err(format!("No bake item {word}")),
    }
}

/// A list typed with commas, given as a JSON list, or one value alone.
fn list_arg(a: &Args, key: &str) -> Result<Option<Vec<String>>> {
    let word = |v: &Value| match v {
        Value::String(s) => Ok(s.trim().to_owned()),
        Value::Number(n) => Ok(n.to_string()),
        _ => Err(format!("{key} is a list of ids or names")),
    };
    let words: Vec<String> = match a.get(key) {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(s)) => s.split(',').map(|w| w.trim().to_owned()).collect(),
        Some(Value::Array(all)) => all.iter().map(word).collect::<Result<_>>()?,
        Some(one) => vec![word(one)?],
    };
    let words: Vec<String> = words.into_iter().filter(|w| !w.is_empty()).collect();
    match words.is_empty() {
        true => Err(format!("{key} is empty")),
        false => Ok(Some(words)),
    }
}

fn text_arg(a: &Args, key: &str) -> Result<Option<String>> {
    match a.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        // A name typed as digits.
        Some(Value::Number(n)) => Ok(Some(n.to_string())),
        Some(_) => Err(format!("{key} is text")),
    }
}

fn number_arg(a: &Args, key: &str) -> Result<Option<f64>> {
    let number = match a.get(key) {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(s)) => s.trim().parse().ok(),
        Some(v) => v.as_f64(),
    };
    number.map(Some).ok_or_else(|| format!("{key} is a number"))
}

fn whole_arg(a: &Args, key: &str) -> Result<Option<i64>> {
    let number = match a.get(key) {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(s)) => s.trim().parse().ok(),
        Some(v) => v.as_i64(),
    };
    number
        .map(Some)
        .ok_or_else(|| format!("{key} is a whole number"))
}

fn bool_arg(a: &Args, key: &str) -> Result<Option<bool>> {
    let on = match a.get(key) {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Bool(on)) => Some(*on),
        Some(Value::String(s)) => match s.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "on" | "yes" => Some(true),
            "0" | "false" | "off" | "no" => Some(false),
            _ => None,
        },
        Some(v) => v.as_i64().map(|n| n != 0),
    };
    on.map(Some)
        .ok_or_else(|| format!("{key} is true or false"))
}
