//! Script commands for a mesh operation's Selection and Falloffs rows
//! (`selop.*`, `meshop.falloff*`), split out of
//! [`mesh_stack_editor::script_command`](crate::mesh_stack_editor) so
//! that function stays under the size limit.
use crate::meshop_selection::{SelKind, SelOp};
use crate::meshops::mesh_stack_editor::{IndexEdit, OpRef, OpRow, SelOpEdit};
use crate::{Command, Editor, Result};

type Args = serde_json::Map<String, serde_json::Value>;

/// The op picked in the Mesh Stack list.
pub(crate) fn selected_op(e: &Editor) -> Result<OpRef> {
    match e.meshop_row {
        Some(OpRow { item, op: Some(op) }) => Ok(OpRef { item, op }),
        _ => Err("Select a mesh operation first".into()),
    }
}

/// The op named by argument `key`, written op:<item>:<op>, else the
/// picked one.
pub(crate) fn op_or_selected(e: &Editor, a: &Args, key: &str) -> Result<OpRef> {
    match a.get(key) {
        None | Some(serde_json::Value::Null) => selected_op(e),
        Some(v) => v
            .as_str()
            .and_then(OpRef::parse)
            .ok_or_else(|| format!("{key} must be an op, written op:<item>:<op>")),
    }
}

/// The command a row script command makes; `None` for other names.
pub(crate) fn script_command(e: &Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    if name.starts_with("meshop.falloff") {
        return falloff_command(e, name, a);
    }
    if name.starts_with("selop.") {
        return selop_command(e, name, a);
    }
    Ok(None)
}

/// The group named by argument `group` (a selection or falloff group's
/// item id), if any: the edit then works on that group's rows (MSS-80..82).
fn group_arg(a: &Args) -> Result<Option<u64>> {
    crate::command_exec::opt_u64(a, "group")
}

/// A list of row numbers or item ids: a JSON array, or text such as
/// "0,1" or "[0, 1]" from the command line.
fn number_list(a: &Args, key: &str) -> Result<Vec<u64>> {
    let bad = || format!("{key} must be a list of numbers, such as 0,1");
    let value = a
        .get(key)
        .filter(|v| !v.is_null())
        .ok_or_else(|| format!("{key} is required"))?;
    let list: Vec<u64> = match value {
        serde_json::Value::Array(v) => v
            .iter()
            .map(|x| x.as_u64().ok_or_else(bad))
            .collect::<Result<_>>()?,
        serde_json::Value::Number(n) => vec![n.as_u64().ok_or_else(bad)?],
        serde_json::Value::String(t) => t
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']')
            .split(',')
            .filter(|w| !w.trim().is_empty())
            .map(|w| w.trim().parse().map_err(|_| bad()))
            .collect::<Result<_>>()?,
        _ => return Err(bad()),
    };
    if list.is_empty() {
        return Err(bad());
    }
    Ok(list)
}

/// `meshop.falloff*`: Tool Chain falloffs (meshop_tool_chain.rs),
/// Operandi's own names. `group:<id>` makes Add, Link, Unlink, LinkSet
/// and Move work on that falloff group's rows (MSS-80..82).
fn falloff_command(e: &Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    use crate::meshop_tool_chain::FalloffEdit;
    let op = || op_or_selected(e, a, "op");
    let edit = match name {
        "meshop.falloffSet" => falloff_set(a)?,
        "meshop.falloffGroup" => FalloffEdit::Group {
            op: op()?,
            group: group_arg(a)?,
            falloffs: number_list(a, "falloffs")?,
        },
        "meshop.falloffUngroup" => FalloffEdit::Ungroup {
            op: op()?,
            group: group_arg(a)?,
            falloff: crate::command_exec::opt_u64(a, "falloff")?.ok_or("falloff is required")?,
        },
        _ => match falloff_row_edit(name, a, op)? {
            None => return Ok(None),
            Some(edit) => match group_arg(a)? {
                Some(group) => FalloffEdit::InGroup {
                    op: op()?,
                    group,
                    edit: Box::new(edit),
                },
                None => edit,
            },
        },
    };
    Ok(Some(Command::MeshOpFalloff(Box::new(edit))))
}

/// A row edit of an op's Falloffs list (or a group's, once wrapped).
fn falloff_row_edit(
    name: &str,
    a: &Args,
    op: impl Fn() -> Result<OpRef>,
) -> Result<Option<crate::meshop_tool_chain::FalloffEdit>> {
    use crate::command_exec::{opt_bool, opt_u64, req_str};
    use crate::meshop_tool_chain::{FalloffEdit, FalloffKind};
    let falloff =
        || -> Result<u64> { opt_u64(a, "falloff")?.ok_or_else(|| "falloff is required".into()) };
    Ok(Some(match name {
        "meshop.falloffAdd" => {
            let word = req_str(a, "type")?;
            if word == "group" {
                FalloffEdit::AddGroup { op: op()? }
            } else if word.eq_ignore_ascii_case("weightmap") {
                FalloffEdit::AddWeightMap { op: op()? }
            } else if let Some(kind) = crate::kits::kit_falloffs::named(word) {
                FalloffEdit::AddKit { op: op()?, kind }
            } else {
                let kind = FalloffKind::parse(word).ok_or_else(|| {
                    format!("“{word}” isn't a falloff type: use linear, radial, cylinder, noise, weightmap, group or the name of a kit's that is on (falloff.kit.…)")
                })?;
                FalloffEdit::Add { op: op()?, kind }
            }
        }
        "meshop.falloffLink" => FalloffEdit::Link {
            op: op()?,
            falloff: falloff()?,
        },
        "meshop.falloffUnlink" => FalloffEdit::Unlink {
            op: op()?,
            falloff: falloff()?,
        },
        "meshop.falloffLinkSet" => FalloffEdit::SetRow {
            op: op()?,
            falloff: falloff()?,
            enable: opt_bool(a, "enable")?,
            invert: opt_bool(a, "invert")?,
            blend: falloff_blend(a)?,
        },
        "meshop.falloffMove" => FalloffEdit::Move {
            op: op()?,
            falloff: falloff()?,
            position: opt_u64(a, "position")?.ok_or("position is required")? as usize,
        },
        _ => return Ok(None),
    }))
}

/// `blend:<word>`, if given.
fn falloff_blend(a: &Args) -> Result<Option<crate::meshop_tool_chain::FalloffBlend>> {
    use crate::meshop_tool_chain::FalloffBlend;
    let Some(v) = a.get("blend").filter(|v| !v.is_null()) else {
        return Ok(None);
    };
    let word = v.as_str().ok_or("blend must be a word")?;
    Ok(Some(FalloffBlend::parse(word).ok_or_else(|| {
        format!(
            "“{word}” isn't a blend: use {}",
            FalloffBlend::ALL.map(|b| b.word()).join(", ")
        )
    })?))
}

/// `meshop.falloffSet`: a falloff item's layers, a Weight Map Falloff's
/// `map` (a name, or `none`) and `strength` (percent, WMF-02), or a kit
/// falloff's `values`.
fn falloff_set(a: &Args) -> Result<crate::meshop_tool_chain::FalloffEdit> {
    let falloff = crate::command_exec::opt_u64(a, "falloff")?.ok_or("falloff is required")?;
    let given = |k: &str| a.get(k).filter(|v| !v.is_null());
    if given("map").is_some() || given("strength").is_some() {
        let map = match given("map") {
            None => None,
            Some(v) => {
                let name = v.as_str().map_or_else(|| v.to_string(), str::to_owned);
                Some((!name.eq_ignore_ascii_case("none")).then_some(name))
            }
        };
        let strength = match given("strength") {
            None => None,
            Some(v) => Some(v.as_f64().ok_or("strength must be a number")? / 100.),
        };
        return Ok(crate::meshop_tool_chain::FalloffEdit::SetWeightMap {
            falloff,
            map,
            strength,
        });
    }
    // The command line gives JSON as text.
    let json = |key: &str, given: &serde_json::Value| match given {
        serde_json::Value::String(t) => serde_json::from_str(t).map_err(|e| format!("{key}: {e}")),
        v => Ok(v.clone()),
    };
    if let Some(values) = given("values") {
        let serde_json::Value::Object(values) = json("values", values)? else {
            return Err("values must be an object, such as {\"size\": 0.5}".into());
        };
        return Ok(crate::meshop_tool_chain::FalloffEdit::SetKit { falloff, values });
    }
    let layers = json("layers", given("layers").ok_or("layers is required")?)?;
    Ok(crate::meshop_tool_chain::FalloffEdit::Set {
        falloff,
        layers: serde_json::from_value(layers).map_err(|e| format!("layers: {e}"))?,
    })
}

/// `selop.*`: an op's selection rows. `group:<id>` makes `selop.create`,
/// `selop.edit`, `selop.group` and `selop.ungroup` work on that selection
/// group's rows instead of the op's own (MSS-80..82).
fn selop_command(e: &Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    use crate::command_exec::opt_u64;
    let op_or_selected = |key: &str| op_or_selected(e, a, key);
    let in_group = |edit: SelOpEdit| -> Result<SelOpEdit> {
        Ok(match group_arg(a)? {
            Some(g) => SelOpEdit::InGroup(g, Box::new(edit)),
            None => edit,
        })
    };
    let index =
        || -> Result<usize> { Ok(opt_u64(a, "index")?.ok_or("index is required")? as usize) };
    Ok(Some(match name {
        "selop.indexcreate" => Command::MeshOpIndex {
            op: selected_op(e)?,
            edit: IndexEdit::Set,
        },
        "selop.selection" => {
            let mode = match a.get("mode") {
                None | Some(serde_json::Value::Null) => "set".to_string(),
                Some(v) => v.as_str().map_or_else(|| v.to_string(), str::to_owned),
            };
            Command::MeshOpIndex {
                op: op_or_selected("item")?,
                edit: IndexEdit::parse(&mode)
                    .ok_or("mode must be set, clear, add or remove (0 to 3)")?,
            }
        }
        "selop.create" => Command::MeshOpSelOp {
            op: op_or_selected("item")?,
            // `existing:<id>` links a selection item already in the scene
            // (MSS-20/21), as the Add browser's Existing list does.
            edit: in_group(match opt_u64(a, "existing")? {
                Some(id) => SelOpEdit::Link(id),
                None => SelOpEdit::Add(SelOp::new(selop_kind(a)?)),
            })?,
        },
        "selop.edit" => {
            let op = op_or_selected("item")?;
            Command::MeshOpSelOp {
                op,
                edit: in_group(selop_edit(e, a, op, index()?)?)?,
            }
        }
        // Group / Ungroup in place, as the row menu does (MSS-Q11).
        "selop.group" => Command::MeshOpSelOp {
            op: op_or_selected("item")?,
            edit: SelOpEdit::Group(
                group_arg(a)?,
                number_list(a, "rows")?
                    .into_iter()
                    .map(|n| n as usize)
                    .collect(),
            ),
        },
        "selop.ungroup" => Command::MeshOpSelOp {
            op: op_or_selected("item")?,
            edit: SelOpEdit::Ungroup(group_arg(a)?, index()?),
        },
        _ => return Ok(None),
    }))
}

/// The kind `selop.create type:<id>` names: a menu kind or a new, empty
/// selection group (`operandi.group.selop`).
fn selop_kind(a: &Args) -> Result<SelKind> {
    let type_id = crate::command_exec::req_str(a, "type")?;
    SelKind::creatable()
        .into_iter()
        .map(|(_, k)| k)
        .find(|k| k.type_id().as_deref() == Some(type_id))
        .ok_or_else(|| {
            format!(
                "“{type_id}” isn't a selection operation (command_help selop.create lists them)"
            )
        })
}

/// Row values a row may take even when they're at their default and so
/// left out of its saved form: Convert from and Tight Conversion
/// (MSS-70, GitHub #502).
const ROW_ONLY_VALUES: [&str; 2] = ["convertfrom", "tightconvert"];

/// What a row is, which isn't a value to change: its type, and a kit's
/// rule with its names.
const KIT_ONLY: [&str; 5] = ["type", "op", "label", "kit", "values"];

/// `selop.edit`'s edit of row `n`: remove, move (#19) or new values.
fn selop_edit(e: &Editor, a: &Args, op: OpRef, n: usize) -> Result<SelOpEdit> {
    use crate::command_exec::{opt_bool, opt_u64};
    if opt_bool(a, "remove")?.unwrap_or(false) {
        return Ok(SelOpEdit::Remove(n));
    }
    if let Some(to) = opt_u64(a, "position")? {
        // #19: `selop.edit index:<n> position:<m>` reorders.
        return Ok(SelOpEdit::Move(n, to as usize));
    }
    let mut current = selop_row(e, a, op, n)?;
    if let Some(space) = crate::command_exec::opt_str(a, "space")? {
        if !current.kind.measures_geometry() {
            return Err("Only geometric selection operations have a Space".into());
        }
        use crate::meshop_selection::SelectionSpace;
        current.space = Some(match space.to_ascii_lowercase().as_str() {
            "model" => SelectionSpace::Model,
            "world" => SelectionSpace::World,
            _ => return Err("Space must be Model or World".into()),
        });
        if a.get("values").is_none_or(serde_json::Value::is_null) {
            return Ok(SelOpEdit::Set(n, current));
        }
    }
    let mut v = serde_json::to_value(&current).map_err(|e| e.to_string())?;
    let changes = a
        .get("values")
        .and_then(|v| v.as_object())
        .ok_or("values must be an object of selection-op values")?;
    for (k, x) in changes {
        if let SelKind::Kit(pick) = &current.kind
            && let Some(rule) = pick.rule()
            && rule.fields().iter().any(|f| f.key == *k)
        {
            v["values"][k] = x.clone();
            continue;
        }
        let known = v.get(k).is_some()
            || ROW_ONLY_VALUES.contains(&k.as_str())
            || (k == "space" && current.kind.measures_geometry());
        if KIT_ONLY.contains(&k.as_str()) || !known {
            return Err(format!("The selection operation has no value “{k}”"));
        }
        v[k] = x.clone();
    }
    let next: SelOp = serde_json::from_value(v).map_err(|e| e.to_string())?;
    Ok(SelOpEdit::Set(n, next))
}

/// Row `n` (bottom = 0) of op `op`'s selection rows, or of group
/// `group:<id>`'s rows when given, as a selection op.
fn selop_row(e: &Editor, a: &Args, op: OpRef, n: usize) -> Result<SelOp> {
    let items = &e.scene.selection_items;
    let missing = || "That selection operation doesn't exist".to_string();
    let link = match group_arg(a)? {
        Some(g) => match items.get(g).map(|i| &i.kind) {
            Some(SelKind::Group { rows, .. }) => rows.get(n).cloned(),
            _ => return Err("That selection group doesn't exist".into()),
        },
        None => e
            .scene
            .item(op.item)
            .ok_or("That mesh item doesn't exist")?
            .mesh_stack
            .as_ref()
            .and_then(|s| s.index_of(op.op).map(|i| &s.ops[i]))
            .and_then(|o| o.selection.get(n).cloned()),
    };
    link.and_then(|l| l.view(items)).ok_or_else(missing)
}
