//! `scene_info`'s filters and pages, so a client can read a big scene a
//! part at a time: hundreds of items in one answer can be larger than a
//! client takes, and a client that only sees the start of the list can't
//! tell what the rest holds. With no arguments the answer is unchanged.
use crate::bridge::Result;
use operandi_core::command_exec::{check_keys, opt_bool, opt_str, opt_u64};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

/// The arguments `scene_info` takes, sorted.
pub const KEYS: &[&str] = &[
    "brief", "history", "kind", "limit", "name", "offset", "under", "within",
];

/// The fields a `brief` item keeps.
const BRIEF_FIELDS: &[&str] = &["bounds", "id", "kind", "name", "parent"];

/// Filters `info["items"]` (as `scene_info` built it) by `args`, then
/// pages them. Adds `total` (items that matched), and `next_offset` when
/// more remain, whenever a filter or page was asked for.
pub fn apply(info: &mut Value, args: &Map<String, Value>) -> Result<()> {
    check_keys("scene_info", args, KEYS)?;
    if args.is_empty() {
        return Ok(());
    }
    let items = info["items"].as_array().cloned().unwrap_or_default();
    let keep = Filter::from_args(args, &items)?;
    let matched: Vec<Value> = items.into_iter().filter(|i| keep.matches(i)).collect();
    let total = matched.len();
    let offset = opt_u64(args, "offset")?.unwrap_or(0) as usize;
    let limit = opt_u64(args, "limit")?.map(|l| l as usize);
    let end = limit.map_or(total, |l| offset.saturating_add(l).min(total));
    let brief = opt_bool(args, "brief")?.unwrap_or(false);
    let page: Vec<Value> = matched
        .into_iter()
        .skip(offset)
        .take(end.saturating_sub(offset))
        .map(|i| if brief { brief_item(i) } else { i })
        .collect();
    info["items"] = Value::Array(page);
    info["total"] = json!(total);
    if end < total {
        info["next_offset"] = json!(end);
    }
    if !opt_bool(args, "history")?.unwrap_or(true)
        && let Some(m) = info.as_object_mut()
    {
        m.remove("undo");
        m.remove("redo");
    }
    Ok(())
}

fn brief_item(item: Value) -> Value {
    match item {
        Value::Object(m) => Value::Object(
            m.into_iter()
                .filter(|(k, _)| BRIEF_FIELDS.contains(&k.as_str()))
                .collect(),
        ),
        other => other,
    }
}

/// Which items an answer keeps.
struct Filter {
    under: Option<HashSet<u64>>,
    name: Option<String>,
    kind: Option<String>,
    within: Option<([f64; 3], [f64; 3])>,
}

impl Filter {
    fn from_args(args: &Map<String, Value>, items: &[Value]) -> Result<Self> {
        let under = match opt_u64(args, "under")? {
            Some(root) => Some(subtree(items, root)?),
            None => None,
        };
        Ok(Filter {
            under,
            name: opt_str(args, "name")?.map(str::to_lowercase),
            kind: opt_str(args, "kind")?.map(str::to_owned),
            within: args.get("within").map(within_box).transpose()?,
        })
    }

    fn matches(&self, item: &Value) -> bool {
        let id = item["id"].as_u64().unwrap_or_default();
        let name = item["name"].as_str().unwrap_or_default().to_lowercase();
        self.under.as_ref().is_none_or(|ids| ids.contains(&id))
            && self.name.as_ref().is_none_or(|p| wildcard(p, &name))
            && self
                .kind
                .as_ref()
                .is_none_or(|k| item["kind"] == k.as_str())
            && self.within.is_none_or(|b| overlaps(&item["bounds"], b))
    }
}

/// `root` and every item below it.
fn subtree(items: &[Value], root: u64) -> Result<HashSet<u64>> {
    if !items.iter().any(|i| i["id"] == root) {
        return Err(format!("under: no item {root}"));
    }
    let mut children: HashMap<u64, Vec<u64>> = HashMap::new();
    for i in items {
        if let (Some(id), Some(parent)) = (i["id"].as_u64(), i["parent"].as_u64()) {
            children.entry(parent).or_default().push(id);
        }
    }
    let mut out = HashSet::from([root]);
    let mut todo = vec![root];
    while let Some(id) = todo.pop() {
        for &c in children.get(&id).into_iter().flatten() {
            if out.insert(c) {
                todo.push(c);
            }
        }
    }
    Ok(out)
}

/// `within`: `{"min": [x, y, z], "max": [x, y, z]}`, world metres.
fn within_box(v: &Value) -> Result<([f64; 3], [f64; 3])> {
    let corner = |k: &str| -> Result<[f64; 3]> {
        let a = v[k].as_array().filter(|a| a.len() == 3);
        let a = a.ok_or("within needs min and max, each [x, y, z]")?;
        let n = |i: usize| a[i].as_f64().ok_or("within: corners are numbers");
        Ok([n(0)?, n(1)?, n(2)?])
    };
    Ok((corner("min")?, corner("max")?))
}

/// Whether an item's world `bounds` meet the box; items without geometry
/// (`bounds` null) never do.
fn overlaps(bounds: &Value, (lo, hi): ([f64; 3], [f64; 3])) -> bool {
    let get = |k: &str, i: usize| bounds[k][i].as_f64();
    (0..3).all(|i| match (get("min", i), get("max", i)) {
        (Some(a), Some(b)) => a <= hi[i] && b >= lo[i],
        _ => false,
    })
}

/// `pattern` with `*` for any run of characters, matched against the
/// whole of `text`; without a `*` it matches anywhere in `text`.
fn wildcard(pattern: &str, text: &str) -> bool {
    if !pattern.contains('*') {
        return text.contains(pattern);
    }
    let parts: Vec<&str> = pattern.split('*').collect();
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if !text.starts_with(first) || !text[first.len()..].ends_with(last) {
        return false;
    }
    let mut rest = &text[first.len()..text.len() - last.len()];
    for part in &parts[1..parts.len() - 1] {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info() -> Value {
        let item = |id: u64, name: &str, parent: Option<u64>, x: f64| {
            json!({"id": id, "name": name, "kind": if parent.is_some() { "mesh" } else { "groupLocator" },
                   "parent": parent, "transform": {}, "bounds": {"min": [x, 0, 0], "max": [x + 1., 1, 1]}})
        };
        json!({"items": [item(1, "Row1", None, 0.), item(2, "R1_Crate_1", Some(1), 0.),
                         item(3, "R1_Crate_2", Some(1), 2.), item(4, "Row2", None, 5.),
                         item(5, "R2_Crate_1", Some(4), 5.)],
               "undo": ["a"], "redo": []})
    }
    fn names(v: &Value) -> Vec<&str> {
        v["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["name"].as_str().unwrap())
            .collect()
    }
    fn run(args: Value) -> Value {
        let mut v = info();
        apply(&mut v, args.as_object().unwrap()).unwrap();
        v
    }

    #[test]
    fn no_arguments_change_nothing() {
        assert_eq!(run(json!({})), info());
    }

    #[test]
    fn under_keeps_an_item_and_everything_below_it() {
        assert_eq!(
            names(&run(json!({"under": 1}))),
            ["Row1", "R1_Crate_1", "R1_Crate_2"]
        );
    }

    #[test]
    fn name_matches_wildcards_or_any_part_case_blind() {
        assert_eq!(
            names(&run(json!({"name": "*crate_1"}))),
            ["R1_Crate_1", "R2_Crate_1"]
        );
        assert_eq!(names(&run(json!({"name": "row"}))), ["Row1", "Row2"]);
        assert_eq!(names(&run(json!({"name": "r*_crate_*"}))).len(), 3);
    }

    #[test]
    fn kind_and_within_filter_by_type_and_world_box() {
        assert_eq!(
            names(&run(json!({"kind": "groupLocator"}))),
            ["Row1", "Row2"]
        );
        let v = run(json!({"within": {"min": [1.5, 0, 0], "max": [4, 1, 1]}}));
        assert_eq!(names(&v), ["R1_Crate_2"]);
    }

    #[test]
    fn pages_say_how_many_matched_and_where_the_next_starts() {
        let v = run(json!({"limit": 2}));
        assert_eq!(
            (v["total"].clone(), v["next_offset"].clone()),
            (json!(5), json!(2))
        );
        let last = run(json!({"offset": 4, "limit": 2}));
        assert_eq!(names(&last), ["R2_Crate_1"]);
        assert!(last.get("next_offset").is_none());
    }

    #[test]
    fn brief_items_and_no_history_shrink_the_answer() {
        let v = run(json!({"brief": true, "history": false}));
        assert!(v["items"][0].get("transform").is_none());
        assert!(v["items"][0].get("bounds").is_some());
        assert!(v.get("undo").is_none());
    }

    #[test]
    fn a_missing_root_or_unknown_key_is_refused() {
        let mut v = info();
        assert!(apply(&mut v, json!({"under": 99}).as_object().unwrap()).is_err());
        assert!(apply(&mut v, json!({"page": 1}).as_object().unwrap()).is_err());
    }

    #[test]
    fn keys_stay_sorted() {
        assert!(KEYS.windows(2).all(|w| w[0] < w[1]));
    }
}
