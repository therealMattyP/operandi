//! A tool preset as a graph (node graph plan 5.2, #1732; spec page 05
//! section 5, NG-289..299): the chain **Tool → layers → Preset** built
//! from one preset's row as written (tool_preset_user.rs), and the edits
//! the graph makes to that row. The Tool Presets form edits the same row,
//! so the two views always agree (NG-294).
//!
//! - one node per layer, in pipe order, each with a `tool` input and
//!   output (NG-290); a falloff layer also takes a `falloff` input, fed by
//!   its own falloff node holding the kind, shape and Start at Tool
//!   (NG-291);
//! - each value is a row of its node, marked when exposed (NG-292);
//! - the chain's wires come from the recipe, never drawn by hand (NG-293);
//! - moving, adding or removing a layer lays the chain out again
//!   (NG-296), so those edits drop the saved layout.
use super::tool_preset_user::{self as user, Table, Value};

/// The tool node's key.
pub const TOOL: &str = "tool";
/// The Preset node's key.
pub const PRESET: &str = "preset";
/// A falloff layer's falloff node's key (one falloff layer per preset).
pub const FALLOFF: &str = "falloff";
/// The chain port every layer has (NG-21a).
pub const CHAIN: &str = "tool";

/// The layer slots, in the order the Add menu lists them: word and name.
pub const SLOTS: [(&str, &str); 4] = [
    ("action_center", "Action Center"),
    ("action_axis", "Action Axis"),
    ("falloff", "Falloff"),
    ("snapping", "Snapping"),
];

/// Why a wire can't be drawn by hand (NG-293).
pub const STRAIGHT_CHAIN: &str = "A preset is a straight chain, Tool → layers → Preset, so a \
    layer can't feed two or take two. Drop a layer on a chain wire to move it";

/// Why a factory preset's graph doesn't change (NG-298, NG-83).
pub const READ_ONLY: &str = "Factory presets are read only: Duplicate it to make your own";

/// What a node is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Tool,
    Layer,
    Falloff,
    Preset,
}

/// One value on a node: its address (`falloff.shape`, `tool.shift`), its
/// name and value as shown, and whether it is exposed (NG-292).
#[derive(Clone, Debug, PartialEq)]
pub struct ValueRow {
    pub key: String,
    pub label: String,
    pub value: String,
    pub exposed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PresetNode {
    /// `tool`, `layer:<slot>`, `falloff` or `preset`.
    pub key: String,
    pub role: Role,
    pub label: String,
    /// A layer's place in the pipe, from 1.
    pub place: Option<usize>,
    /// Its chain ports: (input, output).
    pub chain: (bool, bool),
    /// A falloff layer's `falloff` input, or a falloff node's output.
    pub falloff: bool,
    pub rows: Vec<ValueRow>,
    /// Lines under the rows (the Preset node's "From the user", NG-290).
    pub notes: Vec<String>,
}

/// A wire: `from`'s output port into `to`'s input port.
#[derive(Clone, Debug, PartialEq)]
pub struct PresetWire {
    pub from: String,
    pub to: String,
    /// `tool` for the chain, `falloff` for a falloff layer's.
    pub port: &'static str,
    /// A chain wire's place: a layer dropped on wire `n` goes to place `n`.
    pub chain: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PresetGraph {
    pub id: String,
    pub nodes: Vec<PresetNode>,
    pub wires: Vec<PresetWire>,
    /// A user preset; factory ones are read only (NG-298).
    pub editable: bool,
}

impl PresetGraph {
    pub fn node(&self, key: &str) -> Option<&PresetNode> {
        self.nodes.iter().find(|n| n.key == key)
    }
}

/// The node key of a layer in slot `slot`.
pub fn layer_key(slot: &str) -> String {
    format!("layer:{slot}")
}

/// A slot word's name (`falloff` → "Falloff").
pub fn slot_name(slot: &str) -> &str {
    SLOTS
        .iter()
        .find(|(w, _)| *w == slot)
        .map_or(slot, |(_, n)| n)
}

/// A table word as shown: `selection_border` → "Selection Border".
pub fn words(word: &str) -> String {
    word.split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_uppercase().chain(c).collect::<String>())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A value as shown.
pub fn value_text(v: &Value) -> String {
    match v {
        Value::Boolean(on) => if *on { "On" } else { "Off" }.into(),
        Value::String(s) => words(s),
        Value::Integer(i) => i.to_string(),
        Value::Float(f) => format!("{}", (f * 1000.).round() / 1000.),
        other => other.to_string(),
    }
}

/// A value key's name (`radius_px` → "Radius", `at_tool` → "Start at Tool").
pub fn value_name(key: &str) -> String {
    match key {
        "radius_px" => "Radius".into(),
        "at_tool" => "Start at Tool".into(),
        "max_smoothing_angle" => "Max Smoothing Angle".into(),
        other => words(other),
    }
}

/// The keys of a falloff layer that its falloff node shows (NG-291).
const FALLOFF_KEYS: [&str; 3] = ["kind", "shape", "at_tool"];
/// The actor's keys that name what runs rather than set a value.
const ACTOR_NAMES: [&str; 3] = ["tool", "operation", "app"];

/// The layers of `table`, as written.
pub fn layers(table: &Table) -> Vec<Table> {
    table
        .get("layers")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|l| l.as_table().cloned()).collect())
        .unwrap_or_default()
}

fn slot_of(layer: &Table) -> String {
    layer
        .get("slot")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_owned()
}

/// The exposed value keys of `table` (NG-292).
pub fn exposed(table: &Table) -> Vec<String> {
    table
        .get("exposed")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn rows(prefix: &str, values: &Table, keys: &[String], shown: &[String]) -> Vec<ValueRow> {
    keys.iter()
        .filter_map(|k| {
            let v = values.get(k)?;
            let key = format!("{prefix}.{k}");
            Some(ValueRow {
                exposed: shown.contains(&key),
                label: value_name(k),
                value: value_text(v),
                key,
            })
        })
        .collect()
}

/// Preset `id`'s graph, or why there is none.
pub fn build(id: &str) -> Result<PresetGraph, String> {
    let table = user::source(id).ok_or_else(|| format!("No tool preset called {id}"))?;
    Ok(build_from(id, &table, user::is_user(id)))
}

/// The graph of a preset written as `table`.
pub fn build_from(id: &str, table: &Table, editable: bool) -> PresetGraph {
    let shown = exposed(table);
    let actor = table
        .get("actor")
        .and_then(|v| v.as_table())
        .cloned()
        .unwrap_or_default();
    let runs = ACTOR_NAMES
        .iter()
        .find_map(|k| actor.get(*k).and_then(|v| v.as_str()))
        .unwrap_or("Tool");
    let tool_keys: Vec<String> = actor
        .keys()
        .filter(|k| !ACTOR_NAMES.contains(&k.as_str()))
        .cloned()
        .collect();
    let mut nodes = vec![PresetNode {
        key: TOOL.into(),
        role: Role::Tool,
        label: words(runs),
        place: None,
        chain: (false, true),
        falloff: false,
        rows: rows("tool", &actor, &tool_keys, &shown),
        notes: Vec::new(),
    }];
    let mut wires = Vec::new();
    let mut chain = vec![TOOL.to_owned()];
    for (i, layer) in layers(table).iter().enumerate() {
        let slot = slot_of(layer);
        let key = layer_key(&slot);
        let is_falloff = slot == "falloff";
        let own: Vec<String> = layer
            .keys()
            .filter(|k| *k != "slot" && !(is_falloff && FALLOFF_KEYS.contains(&k.as_str())))
            .cloned()
            .collect();
        nodes.push(PresetNode {
            key: key.clone(),
            role: Role::Layer,
            label: slot_name(&slot).to_owned(),
            place: Some(i + 1),
            chain: (true, true),
            falloff: is_falloff,
            rows: rows(&slot, layer, &own, &shown),
            notes: Vec::new(),
        });
        if is_falloff {
            let keys: Vec<String> = FALLOFF_KEYS
                .iter()
                .filter(|k| layer.contains_key(**k))
                .map(|k| (*k).to_owned())
                .collect();
            let kind = layer
                .get("kind")
                .and_then(|v| v.as_str())
                .unwrap_or("linear");
            nodes.push(PresetNode {
                key: FALLOFF.into(),
                role: Role::Falloff,
                label: format!("{} Falloff", words(kind)),
                place: None,
                chain: (false, false),
                falloff: true,
                rows: rows("falloff", layer, &keys, &shown),
                notes: Vec::new(),
            });
            wires.push(PresetWire {
                from: FALLOFF.into(),
                to: key.clone(),
                port: "falloff",
                chain: None,
            });
        }
        chain.push(key);
    }
    let used: Vec<String> = layers(table).iter().map(slot_of).collect();
    let from_user: Vec<&str> = SLOTS
        .iter()
        .filter(|(w, _)| !used.iter().any(|u| u == w))
        .map(|(_, n)| *n)
        .collect();
    let exposed_names: Vec<String> = shown.iter().map(|k| exposed_name(k)).collect();
    nodes.push(PresetNode {
        key: PRESET.into(),
        role: Role::Preset,
        label: table
            .get("label")
            .and_then(|v| v.as_str())
            .unwrap_or(id)
            .to_owned(),
        place: None,
        chain: (true, false),
        falloff: false,
        rows: Vec::new(),
        notes: vec![
            format!("From the user: {}", list_or_none(&from_user)),
            format!("Exposed: {}", list_or_none(&exposed_names)),
        ],
    });
    chain.push(PRESET.into());
    for (n, pair) in chain.windows(2).enumerate() {
        wires.push(PresetWire {
            from: pair[0].clone(),
            to: pair[1].clone(),
            port: CHAIN,
            chain: Some(n),
        });
    }
    PresetGraph {
        id: id.to_owned(),
        nodes,
        wires,
        editable,
    }
}

fn list_or_none<S: AsRef<str>>(names: &[S]) -> String {
    if names.is_empty() {
        "none".into()
    } else {
        names
            .iter()
            .map(AsRef::as_ref)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// An exposed key as the Preset node lists it (`falloff.shape` → "Shape").
fn exposed_name(key: &str) -> String {
    key.split_once('.')
        .map_or_else(|| key.to_owned(), |(_, k)| value_name(k))
}

/// A new layer's values (the form's Add Layer and the graph's Add menu).
pub fn fresh_layer(slot: &str) -> Option<Table> {
    let values: &[(&str, Value)] = &match slot {
        "action_center" => vec![("center", "selection".into())],
        "action_axis" => vec![("axis", "selection".into())],
        "falloff" => vec![("kind", "linear".into()), ("shape", "linear".into())],
        "snapping" => vec![("target", "points".into()), ("radius_px", 20.0.into())],
        _ => return None,
    };
    let mut t = Table::new();
    t.insert("slot".into(), slot.into());
    for (k, v) in values {
        t.insert((*k).into(), v.clone());
    }
    Some(t)
}

fn put_layers(table: &mut Table, layers: Vec<Table>) {
    if layers.is_empty() {
        table.remove("layers");
    } else {
        let array = layers.into_iter().map(Value::Table).collect();
        table.insert("layers".into(), Value::Array(array));
    }
}

fn put_exposed(table: &mut Table, keys: Vec<String>) {
    if keys.is_empty() {
        table.remove("exposed");
    } else {
        let array = keys.into_iter().map(Value::String).collect();
        table.insert("exposed".into(), Value::Array(array));
    }
}

/// NG-296: the chain changed, so it is laid out again.
pub fn relayout(table: &mut Table) {
    table.remove("layout");
    table.remove("elbows");
}

/// Moves the layer in `slot` to place `to` (0 is first; a place past the
/// end is last), counted before it leaves its own: dropping a layer on
/// chain wire `n` (NG-297).
pub fn move_layer(table: &mut Table, slot: &str, to: usize) -> Result<(), String> {
    let mut all = layers(table);
    let from = all
        .iter()
        .position(|l| slot_of(l) == slot)
        .ok_or_else(|| format!("The preset has no {} layer", slot_name(slot)))?;
    let layer = all.remove(from);
    let to = if to > from { to - 1 } else { to }.min(all.len());
    all.insert(to, layer);
    put_layers(table, all);
    relayout(table);
    Ok(())
}

/// Adds a layer in `slot` at place `at`, or last (NG-297).
pub fn add_layer(table: &mut Table, slot: &str, at: Option<usize>) -> Result<(), String> {
    let mut all = layers(table);
    if all.iter().any(|l| slot_of(l) == slot) {
        return Err(format!(
            "The preset already has a {} layer: one per slot",
            slot_name(slot)
        ));
    }
    let layer = fresh_layer(slot).ok_or_else(|| format!("There is no layer slot {slot}"))?;
    let at = at.unwrap_or(all.len()).min(all.len());
    all.insert(at, layer);
    put_layers(table, all);
    relayout(table);
    Ok(())
}

/// Removes the layer in `slot` and its exposed values; its slot goes back
/// to the user (NG-290, NG-297).
pub fn remove_layer(table: &mut Table, slot: &str) -> Result<(), String> {
    let mut all = layers(table);
    let before = all.len();
    all.retain(|l| slot_of(l) != slot);
    if all.len() == before {
        return Err(format!("The preset has no {} layer", slot_name(slot)));
    }
    put_layers(table, all);
    let prefix = format!("{slot}.");
    let keep = exposed(table)
        .into_iter()
        .filter(|k| !k.starts_with(&prefix))
        .collect();
    put_exposed(table, keep);
    relayout(table);
    Ok(())
}

/// Drops exposed values whose layer is gone (the form removed it).
pub fn prune_exposed(table: &mut Table) {
    let slots: Vec<String> = layers(table).iter().map(slot_of).collect();
    let keys = exposed(table);
    let keep: Vec<String> = keys
        .iter()
        .filter(|k| {
            k.split_once('.')
                .is_some_and(|(p, _)| p == "tool" || slots.iter().any(|s| s == p))
        })
        .cloned()
        .collect();
    if keep.len() != keys.len() {
        put_exposed(table, keep);
    }
}

/// Exposes value `key` or fixes it again (NG-292).
pub fn toggle_exposed(table: &mut Table, key: &str) {
    let mut keys = exposed(table);
    match keys.iter().position(|k| k == key) {
        Some(i) => {
            keys.remove(i);
        }
        None => keys.push(key.to_owned()),
    }
    put_exposed(table, keys);
}

/// Sets value `key` (`tool.shift`, `falloff.shape`, `action_center.center`).
pub fn set_value(table: &mut Table, key: &str, value: Value) -> Result<(), String> {
    let (part, name) = key
        .split_once('.')
        .ok_or_else(|| format!("{key} isn't a value"))?;
    if part == "tool" {
        let mut actor = table
            .get("actor")
            .and_then(|v| v.as_table())
            .cloned()
            .unwrap_or_default();
        actor.insert(name.into(), value);
        table.insert("actor".into(), Value::Table(actor));
        return Ok(());
    }
    let mut all = layers(table);
    let layer = all
        .iter_mut()
        .find(|l| slot_of(l) == part)
        .ok_or_else(|| format!("The preset has no {} layer", slot_name(part)))?;
    layer.insert(name.into(), value);
    put_layers(table, all);
    Ok(())
}

/// The value `key` holds, as written.
pub fn value(table: &Table, key: &str) -> Option<Value> {
    let (part, name) = key.split_once('.')?;
    if part == "tool" {
        return table.get("actor")?.as_table()?.get(name).cloned();
    }
    layers(table)
        .into_iter()
        .find(|l| slot_of(l) == part)?
        .get(name)
        .cloned()
}

/// Keeps node `key`'s place, in page units (NG-296).
pub fn set_place(table: &mut Table, key: &str, at: [f32; 2]) {
    let mut layout = table
        .get("layout")
        .and_then(|v| v.as_table())
        .cloned()
        .unwrap_or_default();
    let xy = Value::Array(vec![
        f64::from(at[0].round()).into(),
        f64::from(at[1].round()).into(),
    ]);
    layout.insert(key.into(), xy);
    table.insert("layout".into(), Value::Table(layout));
}

/// The name wire `w`'s elbows are saved under: its two ends (NG-135c).
pub fn elbow_key(w: &PresetWire) -> String {
    format!("{}|{}>{}|{}", w.from, w.port, w.to, w.port)
}

/// Keeps wire `key`'s elbows, in page units; none clears them.
pub fn set_elbows(table: &mut Table, key: &str, points: &[[f32; 2]]) {
    let saved = table.get("elbows").and_then(|v| v.as_table());
    let mut all = saved.cloned().unwrap_or_default();
    if points.is_empty() {
        all.remove(key);
    } else {
        let xy =
            |p: &[f32; 2]| Value::Array(p.iter().map(|v| f64::from(v.round()).into()).collect());
        all.insert(key.into(), Value::Array(points.iter().map(xy).collect()));
    }
    if all.is_empty() {
        table.remove("elbows");
    } else {
        table.insert("elbows".into(), Value::Table(all));
    }
}

/// Wire `key`'s saved elbows.
pub fn elbows(table: &Table, key: &str) -> Vec<[f32; 2]> {
    let saved = table.get("elbows").and_then(|v| v.as_table());
    let points = saved.and_then(|t| t.get(key)).and_then(|v| v.as_array());
    points.into_iter().flatten().filter_map(pair).collect()
}

/// An `[x, y]` as written.
fn pair(v: &Value) -> Option<[f32; 2]> {
    let xy = v.as_array()?;
    let n = |v: &Value| v.as_float().or_else(|| v.as_integer().map(|i| i as f64));
    Some([n(xy.first()?)? as f32, n(xy.get(1)?)? as f32])
}

/// Node `key`'s saved place.
pub fn place(table: &Table, key: &str) -> Option<[f32; 2]> {
    pair(table.get("layout")?.as_table()?.get(key)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flex() -> Table {
        user::source("Flex").expect("the factory Flex preset")
    }

    #[test]
    fn ng290_flex_is_a_chain_tool_layers_preset() {
        let g = build_from("Flex", &flex(), false);
        let keys: Vec<&str> = g.nodes.iter().map(|n| n.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "tool",
                "layer:action_center",
                "layer:action_axis",
                "layer:falloff",
                "falloff",
                "preset"
            ]
        );
        let chain: Vec<(&str, &str)> = g
            .wires
            .iter()
            .filter(|w| w.chain.is_some())
            .map(|w| (w.from.as_str(), w.to.as_str()))
            .collect();
        assert_eq!(chain.len(), 4);
        assert_eq!(chain[0], ("tool", "layer:action_center"));
        assert_eq!(chain[3], ("layer:falloff", "preset"));
        let notes = &g.node(PRESET).unwrap().notes;
        assert_eq!(notes[0], "From the user: Snapping");
        let fo = g.node(FALLOFF).unwrap();
        assert_eq!(fo.label, "Selection Falloff");
        assert!(fo.rows.iter().any(|r| r.key == "falloff.kind"));
    }

    #[test]
    fn ng297_move_add_remove_and_expose() {
        let mut t = flex();
        set_place(&mut t, TOOL, [5., 5.]);
        move_layer(&mut t, "falloff", 0).unwrap();
        let slots: Vec<String> = layers(&t).iter().map(slot_of).collect();
        assert_eq!(slots, ["falloff", "action_center", "action_axis"]);
        assert!(place(&t, TOOL).is_none(), "the chain is laid out again");
        // Dropped on the last chain wire (into Preset): last.
        move_layer(&mut t, "falloff", 3).unwrap();
        assert_eq!(slot_of(&layers(&t)[2]), "falloff");
        add_layer(&mut t, "snapping", Some(1)).unwrap();
        assert_eq!(slot_of(&layers(&t)[1]), "snapping");
        assert!(add_layer(&mut t, "snapping", None).is_err(), "one per slot");
        toggle_exposed(&mut t, "snapping.radius_px");
        toggle_exposed(&mut t, "falloff.shape");
        assert_eq!(exposed(&t), ["snapping.radius_px", "falloff.shape"]);
        remove_layer(&mut t, "snapping").unwrap();
        assert_eq!(exposed(&t), ["falloff.shape"], "its exposed values go");
        set_value(&mut t, "falloff.shape", "smooth".into()).unwrap();
        assert_eq!(value(&t, "falloff.shape"), Some("smooth".into()));
        set_place(&mut t, FALLOFF, [10.4, -3.6]);
        assert_eq!(place(&t, FALLOFF), Some([10., -4.]));
    }
}
