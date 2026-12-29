//! The `pymeshop_*` tools: write, check and test Python Mesh Ops live
//! (operandi-core `meshop_python.rs`). With `viewport_capture` an agent can
//! loop: write a script, see its error or its point and polygon counts,
//! look at the result, fix it.
//!
//! - `pymeshop_list`: every Python Mesh Op, approved or not, its state.
//! - `pymeshop_get`: one op's code, channels, error, printed text and the
//!   counts of its input and result.
//! - `pymeshop_validate`: syntax and sandbox rules, without running.
//! - `pymeshop_set_code`: check, add declared channels, approve, set the
//!   code, evaluate: one undo step; answers with the outcome.
//! - `pymeshop_channels`: add, change or remove user channels.
//! - `pymeshop_presets`: the shipped example scripts.
use crate::bridge::{Result, op_status};
use operandi_core::command_exec::{opt_bool, req_str};
use operandi_core::mesh_stack::{OpKind, OpStatus};
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::meshop_python::{self as py, Channel, ChannelKind, PYTHON_MESHOP, PyOpValues};
use operandi_core::{Command, Editor};
use serde_json::{Map, Value, json};

/// Notes for agents writing scripts (pymeshop_help): (name, text).
pub const NOTES: [(&str, &str); 4] = [
    ("api", include_str!("pymeshop_notes/api.md")),
    ("channels", include_str!("pymeshop_notes/channels.md")),
    ("lessons", include_str!("pymeshop_notes/lessons.md")),
    ("motion", include_str!("pymeshop_notes/motion.md")),
];

/// The sandbox's rules, for agents.
pub const SANDBOX_HELP: &str = "Sandbox: no files, processes or network; open, eval, exec, \
getattr and friends are gone; names with double underscores are refused; imports only from math, cmath, random, \
itertools, functools, operator, collections, re, json, string, statistics, heapq, bisect, copy, enum, dataclasses, \
typing, numbers, array, struct, colorsys, decimal, fractions and numpy (when installed). Each run has a 10 s limit.";

/// The scripting contract, for agents (pymeshop_get include_help).
pub fn api_help() -> String {
    format!("{}\n{SANDBOX_HELP}\n", NOTES[0].1)
}

/// The tools' definitions, for tools/list.
pub fn definitions() -> Vec<Value> {
    let op = json!({"type": "string", "description": "op:<item>:<op> (pymeshop_list gives them). Default: the only Python Mesh Op on the active mesh."});
    let channel = json!({"type": "object", "properties": {
        "name": {"type": "string"},
        "type": {"enum": ChannelKind::ALL.map(ChannelKind::word)},
        "value": {"description": "number, boolean, text, or [x, y, z] for xyz and rgb; default zero"},
        "label": {"type": "string"}
    }, "required": ["name"]});
    vec![
        def(
            "pymeshop_list",
            "Every Python Mesh Op in the scene (mesh operations whose result a Python script computes): its op address, item, whether it is on and approved, its channels and its state (ok, or failed with the error). Also says whether this Operandi has Python.",
            json!({"type": "object", "properties": {}, "additionalProperties": false}),
        ),
        def(
            "pymeshop_get",
            "One Python Mesh Op in full: code, user channels (name, type, value, label), approved, state, error (traceback) and printed text from its last run, and the point and polygon counts of its input and result. include_help adds the scripting contract.",
            json!({"type": "object", "properties": {
                "op": op,
                "include_help": {"type": "boolean"}
            }, "additionalProperties": false}),
        ),
        def(
            "pymeshop_validate",
            "Check a Python Mesh Op script without running it: syntax, the sandbox rules (imports, builtins, double-underscore names) and run(mesh, channels). Returns issues (error or warning, with line), whether it would be refused, the channels its header declares and the ones it reads; with op, also which of those the op lacks.",
            json!({"type": "object", "properties": {
                "code": {"type": "string"},
                "op": op
            }, "required": ["code"], "additionalProperties": false}),
        ),
        def(
            "pymeshop_set_code",
            "Write a Python Mesh Op's script and run it, as one undo step: check it (errors refuse it unless force), add the channels its '# channels:' header declares (create_channels, default true), approve it for this computer (approve, default true; false leaves it waiting for the person to approve in Properties), set it and evaluate. Without op it uses the only Python Mesh Op on item (default the active mesh), or adds one. code, or preset to load a shipped example. Returns the outcome: state, error with traceback, printed text, result counts. Then look with viewport_capture. The scripting contract is in pymeshop_get include_help.",
            json!({"type": "object", "properties": {
                "op": op,
                "item": {"type": "integer", "description": "Mesh item to work on when op isn't given."},
                "code": {"type": "string", "description": "The script's Python source."},
                "preset": {"type": "string", "description": "A preset name (pymeshop_presets), instead of code."},
                "approve": {"type": "boolean"},
                "inputs": {"type": "array", "items": {"type": "integer"}, "description": "Mesh items the script reads as inputs (replaces the op's list)."},
                "create_channels": {"type": "boolean"},
                "force": {"type": "boolean", "description": "Write the code even if the check finds errors."}
            }, "additionalProperties": false}),
        ),
        def(
            "pymeshop_channels",
            "Change a Python Mesh Op's user channels (one undo step), and answer with the op's state. set adds channels or changes them (type, value, label); remove takes names; sync adds what the code's header declares and removes channels nobody declares or reads. Values in the channel's units: metres, radians, fractions.",
            json!({"type": "object", "properties": {
                "op": op,
                "set": {"type": "array", "items": channel},
                "remove": {"type": "array", "items": {"type": "string"}},
                "sync": {"type": "boolean"}
            }, "additionalProperties": false}),
        ),
        def(
            "pymeshop_help",
            "Notes for writing Python Mesh Op scripts: without arguments the scripting contract (the Mesh object, maps, inputs, selection, falloff, the sandbox) and the list of notes; note gives one note in full (api, channels, lessons, motion: history and state for secondary motion); query gives the paragraphs of every note that mention all its words.",
            json!({"type": "object", "properties": {
                "note": {"type": "string"},
                "query": {"type": "string"}
            }, "additionalProperties": false}),
        ),
        def(
            "pymeshop_presets",
            "The example Python Mesh Op scripts that ship with Operandi: without name, their names and descriptions; with name, one preset's code and the channels it declares.",
            json!({"type": "object", "properties": {
                "name": {"type": "string"}
            }, "additionalProperties": false}),
        ),
    ]
}

fn def(name: &str, description: &str, schema: Value) -> Value {
    json!({"name": name, "description": description, "inputSchema": schema})
}

/// Runs one `pymeshop_*` tool.
pub fn call(e: &mut Editor, name: &str, args: &Map<String, Value>) -> Result<Value> {
    operandi_python::install_meshop_engine();
    match name {
        "pymeshop_list" => list(e),
        "pymeshop_get" => {
            let r = resolve(e, args, false)?.ok_or("no Python Mesh Op")?;
            let mut out = describe(e, r);
            if opt_bool(args, "include_help")?.unwrap_or(false) {
                out["help"] = json!(api_help());
            }
            Ok(out)
        }
        "pymeshop_validate" => validate(e, args),
        "pymeshop_set_code" => set_code(e, args),
        "pymeshop_channels" => channels(e, args),
        "pymeshop_presets" => presets(args),
        "pymeshop_help" => help(args),
        _ => Err(format!("Unknown tool {name}")),
    }
}

/// Runs `f` on a copy, kept only when it works.
fn staged(e: &mut Editor, f: impl FnOnce(&mut Editor) -> Result<()>) -> Result<()> {
    let mut copy = e.clone();
    f(&mut copy)?;
    *e = copy;
    Ok(())
}

// ---- finding ops ----

/// Every Python Mesh Op, as (item, op).
fn all_ops(e: &Editor) -> Vec<OpRef> {
    let mut out = Vec::new();
    for item in &e.scene.items {
        for op in item.mesh_stack.iter().flat_map(|s| &s.ops) {
            if op.kind.type_id() == PYTHON_MESHOP {
                out.push(OpRef {
                    item: item.id,
                    op: op.id,
                });
            }
        }
    }
    out
}

fn address(r: OpRef) -> String {
    format!("op:{}:{}", r.item, r.op)
}

/// The op `args` names, or the only one on the item (`item`, default the
/// active one). `None` when that item has none (and `may_be_none`).
fn resolve(e: &Editor, args: &Map<String, Value>, may_be_none: bool) -> Result<Option<OpRef>> {
    if let Some(text) = args.get("op").filter(|v| !v.is_null()) {
        let text = text.as_str().ok_or("op is written op:<item>:<op>")?;
        let r = OpRef::parse(text).ok_or("op is written op:<item>:<op>")?;
        if !all_ops(e).contains(&r) {
            return Err(format!(
                "{text} isn't a Python Mesh Op (pymeshop_list lists them)"
            ));
        }
        return Ok(Some(r));
    }
    let item = match args.get("item").filter(|v| !v.is_null()) {
        Some(v) => v.as_u64().ok_or("item is an item id")?,
        None => e
            .scene
            .selection
            .item
            .ok_or("No active mesh: give op or item")?,
    };
    let on_item: Vec<OpRef> = all_ops(e).into_iter().filter(|r| r.item == item).collect();
    match on_item.as_slice() {
        [one] => Ok(Some(*one)),
        [] if may_be_none => Ok(None),
        [] => Err(format!(
            "ItemData {item} has no Python Mesh Op (pymeshop_set_code adds one)"
        )),
        many => Err(format!(
            "ItemData {item} has {} Python Mesh Ops; give op ({})",
            many.len(),
            many.iter()
                .map(|r| address(*r))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

fn op_values(e: &Editor, r: OpRef) -> Result<PyOpValues> {
    let op = e
        .scene
        .item(r.item)
        .and_then(|i| i.mesh_stack.as_ref())
        .and_then(|s| s.ops.iter().find(|o| o.id == r.op))
        .ok_or("The mesh operation is gone")?;
    match op.kind.revived().as_ref() {
        OpKind::Op { values, .. } => PyOpValues::read(values),
        OpKind::Placeholder { reason, .. } => Err(reason.clone()),
    }
}

// ---- reading ----

/// The op's state after evaluating its stack now: status, error, printed
/// text, and the counts of its input and result.
fn outcome(e: &Editor, r: OpRef) -> Value {
    let Some(item) = e.scene.item(r.item) else {
        return json!({});
    };
    let Some(stack) = item.mesh_stack.as_ref() else {
        return json!({});
    };
    let Some(index) = stack.index_of(r.op) else {
        return json!({});
    };
    let evaluated = e.mesh_stack.current(&e.scene, item);
    let status = evaluated
        .as_ref()
        .and_then(|ev| ev.statuses.get(index).cloned());
    let counts =
        |m: &operandi_core::Mesh| json!({"points": m.vertices.len(), "polygons": m.faces.len()});
    let input = if index == 0 {
        Some(counts(item.mesh.shared()))
    } else {
        e.mesh_stack
            .op_result(item.id, index - 1)
            .map(|m| counts(&m))
    };
    let result = e.mesh_stack.op_result(item.id, index).map(|m| counts(&m));
    let mut out = json!({
        "status": status.as_ref().map(op_status),
        "input": input,
        "result": result,
        "ok": matches!(status, Some(OpStatus::Ok | OpStatus::Noted(_))),
    });
    match &status {
        Some(OpStatus::Failed(why)) => {
            out["error"] = json!(why);
            if let Some(line) = operandi_core::meshop_python_log::error_line(why) {
                out["error_line"] = json!(line);
            }
        }
        Some(OpStatus::Noted(notes)) => {
            let printed: Vec<&str> = notes
                .iter()
                .filter_map(|n| n.text.strip_prefix("Printed: "))
                .collect();
            if !printed.is_empty() {
                out["printed"] = json!(printed.join("\n"));
            }
        }
        Some(OpStatus::Off) => out["note"] = json!("The op is off (deformer.enable turns it on)"),
        _ => {}
    }
    out
}

fn describe(e: &Editor, r: OpRef) -> Value {
    let enabled = e
        .scene
        .item(r.item)
        .and_then(|i| i.mesh_stack.as_ref())
        .and_then(|s| s.ops.iter().find(|o| o.id == r.op))
        .is_some_and(|o| o.enabled);
    let mut out = json!({
        "op": address(r),
        "item": r.item,
        "item_name": e.scene.item(r.item).map(|i| i.name.clone()),
        "enabled": enabled,
    });
    match op_values(e, r) {
        Ok(v) => {
            out["code"] = json!(v.code);
            out["channels"] = serde_json::to_value(&v.channels).unwrap_or_default();
            out["approved"] = json!(v.approved());
        }
        Err(why) => out["unreadable"] = json!(why),
    }
    merge(&mut out, outcome(e, r));
    if let Some(log) = e.mesh_stack.script_log(r.item, r.op) {
        out["log"] = log_json(&log);
    }
    out
}

/// The newest entries of the op's run log (the editor's Log section).
fn log_json(log: &operandi_core::meshop_python_log::ScriptLog) -> Value {
    const SHOWN: usize = 20;
    let entries: Vec<Value> = log
        .entries()
        .rev()
        .take(SHOWN)
        .rev()
        .map(|entry| {
            let mut one = json!({
                "run": entry.run,
                "kind": match entry.kind {
                    operandi_core::meshop_python_log::LogKind::Printed => "printed",
                    operandi_core::meshop_python_log::LogKind::Error => "error",
                },
                "text": entry.text,
            });
            if let Some(line) = entry.line {
                one["line"] = json!(line);
            }
            if entry.repeats > 0 {
                one["repeats"] = json!(entry.repeats);
            }
            one
        })
        .collect();
    json!({"runs": log.runs, "entries": entries, "more": log.entries().len().saturating_sub(SHOWN)})
}

fn merge(into: &mut Value, from: Value) {
    if let (Some(a), Value::Object(b)) = (into.as_object_mut(), from) {
        a.extend(b);
    }
}

fn python_state() -> Value {
    match operandi_core::meshop_python::engine() {
        None => json!({"available": false, "why": py::NO_PYTHON}),
        Some(_) => match operandi_python::available() {
            Ok(()) => json!({"available": true, "version": operandi_python::version()}),
            Err(why) => json!({"available": false, "why": why}),
        },
    }
}

fn list(e: &Editor) -> Result<Value> {
    let ops: Vec<Value> = all_ops(e)
        .into_iter()
        .map(|r| {
            let v = op_values(e, r).ok();
            let mut row = json!({
                "op": address(r),
                "item": r.item,
                "item_name": e.scene.item(r.item).map(|i| i.name.clone()),
                "approved": v.as_ref().map(PyOpValues::approved),
                "code_lines": v.as_ref().map(|v| v.code.lines().count()),
                "channels": v.as_ref().map(|v| v.channels.iter().map(|c| c.name.clone()).collect::<Vec<_>>()),
            });
            let o = outcome(e, r);
            for key in ["status", "error", "result"] {
                if let Some(x) = o.get(key) {
                    row[key] = x.clone();
                }
            }
            row
        })
        .collect();
    Ok(json!({"ops": ops, "python": python_state()}))
}

fn validate(e: &Editor, args: &Map<String, Value>) -> Result<Value> {
    let code = req_str(args, "code")?;
    let report = py::check(code)?;
    let (declared, _) = py::declared_channels(code);
    let mut out = json!({
        "issues": report.issues,
        "refused": report.issues.iter().any(py::Issue::is_error),
        "declared_channels": declared,
        "channels_used": report.channels_used,
    });
    if args.get("op").is_some_and(|v| !v.is_null())
        && let Some(r) = resolve(e, args, true)?
    {
        let v = op_values(e, r)?;
        let has = |n: &str| v.channel(n).is_some();
        let missing: Vec<&String> = report
            .channels_used
            .iter()
            .filter(|n| !has(n) && !declared.iter().any(|d| &d.name == *n))
            .collect();
        let to_add: Vec<&String> = declared
            .iter()
            .map(|d| &d.name)
            .filter(|n| !has(n))
            .collect();
        out["missing_channels"] = json!(missing);
        out["channels_to_add"] = json!(to_add);
    }
    Ok(out)
}

// ---- writing ----

/// Sets op `r`'s values (one `MeshOpSet`).
fn write(e: &mut Editor, r: OpRef, v: &PyOpValues) -> Result<()> {
    let Value::Object(values) = v.to_value() else {
        return Err("internal: values aren't an object".into());
    };
    e.dispatch(Command::MeshOpSet { op: r, values })
}

/// Adds a Python Mesh Op on `item` (made active first) and returns it.
fn add_op(e: &mut Editor, item: u64) -> Result<OpRef> {
    let is_mesh = e.scene.item(item).is_some_and(|i| i.takes_mesh_stack());
    if !is_mesh {
        return Err(format!(
            "ItemData {item} isn't a mesh that takes mesh operations"
        ));
    }
    if e.scene.selection.item != Some(item) {
        e.dispatch(Command::SelectItem(Some(item)))?;
    }
    let before = all_ops(e);
    e.dispatch(Command::MeshOpCreate(PYTHON_MESHOP.into()))?;
    all_ops(e)
        .into_iter()
        .find(|r| !before.contains(r))
        .ok_or_else(|| "The Python Mesh Op wasn't added".into())
}

fn set_code(editor: &mut Editor, args: &Map<String, Value>) -> Result<Value> {
    let code = match (
        args.get("code").and_then(Value::as_str),
        args.get("preset").and_then(Value::as_str),
    ) {
        (Some(_), Some(_)) => return Err("give code or preset, not both".into()),
        (Some(c), None) => Some(c.to_owned()),
        (None, Some(name)) => Some(
            py::preset(name)
                .ok_or_else(|| format!("No preset “{name}” (pymeshop_presets lists them)"))?
                .code
                .to_owned(),
        ),
        (None, None) => None,
    };
    let approve = opt_bool(args, "approve")?.unwrap_or(true);
    let create = opt_bool(args, "create_channels")?.unwrap_or(true);
    let force = opt_bool(args, "force")?.unwrap_or(false);
    let inputs: Option<Vec<u64>> = match args.get("inputs").filter(|v| !v.is_null()) {
        None => None,
        Some(v) => Some(
            v.as_array()
                .ok_or("inputs is a list of item ids")?
                .iter()
                .map(|x| {
                    x.as_u64()
                        .ok_or_else(|| "inputs is a list of item ids".to_owned())
                })
                .collect::<Result<Vec<_>>>()?,
        ),
    };
    // Check first: a refused script changes nothing.
    let mut issues = Vec::new();
    let mut checked = true;
    if let Some(code) = &code {
        match py::check(code) {
            Ok(report) => issues = report.issues,
            // No Python: the code is kept; the op will say why it can't run.
            Err(_) => checked = false,
        }
        let errors: Vec<String> = issues
            .iter()
            .filter(|i| i.is_error())
            .map(|i| match i.line {
                Some(l) => format!("line {l}: {}", i.message),
                None => i.message.clone(),
            })
            .collect();
        if !errors.is_empty() && !force {
            return Err(format!(
                "The script was not written: {}. Fix it (pymeshop_validate checks without writing), or pass force true.",
                errors.join("; ")
            ));
        }
    } else if !approve && inputs.is_none() {
        return Err("Nothing to do: give code (or preset), inputs, or approve true".into());
    }
    let mut target = None;
    let mut added = Vec::new();
    let mut created = false;
    staged(editor, |e| {
        let mark = e.history_mark();
        let r = match resolve(e, args, true)? {
            Some(r) => r,
            None => {
                if code.is_none() {
                    return Err("No Python Mesh Op to approve: give code to add one".into());
                }
                let item = match args.get("item").and_then(Value::as_u64) {
                    Some(i) => i,
                    None => e.scene.selection.item.ok_or("No active mesh: give item")?,
                };
                created = true;
                add_op(e, item)?
            }
        };
        let mut v = op_values(e, r)?;
        if let Some(code) = &code {
            if create {
                added = py::add_declared(&mut v, code);
            }
            if *code != v.code {
                v.trust.clear();
            }
            v.code = code.clone();
        }
        if approve {
            v.trust = py::trust_token(&v.code);
        }
        if let Some(list) = &inputs {
            for &id in list {
                let ok = id != r.item && e.scene.item(id).is_some_and(|i| i.is_mesh());
                if !ok {
                    return Err(format!("Input {id} isn't another mesh item"));
                }
            }
            v.sources = list.clone();
        }
        write(e, r, &v)?;
        if e.steps_since(mark) > 1 {
            operandi_core::command_exec::fold_steps(e, mark, "Python Mesh Op Code");
        }
        target = Some(r);
        Ok(())
    })?;
    let r = target.expect("set when staged succeeded");
    let mut out = json!({
        "op": address(r),
        "created": created,
        "approved": op_values(editor, r).is_ok_and(|v| v.approved()),
        "channels_added": added,
        "issues": issues,
        "checked": checked,
        "undo": editor.history.undo.len(),
    });
    merge(&mut out, outcome(editor, r));
    out["next"] = json!(if out["ok"] == json!(true) {
        "Look at it with viewport_capture; change channels with pymeshop_channels."
    } else {
        "Read error, fix the script and call pymeshop_set_code again."
    });
    Ok(out)
}

/// The list `args` gives for `key` (none when left out); anything else is
/// an error, so a wrong shape isn't silently ignored.
fn rows<'a>(args: &'a Map<String, Value>, key: &str, shape: &str) -> Result<&'a [Value]> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(&[]),
        Some(Value::Array(list)) => Ok(list),
        Some(_) => Err(format!("{key} is {shape}")),
    }
}

fn channels(editor: &mut Editor, args: &Map<String, Value>) -> Result<Value> {
    let r = resolve(editor, args, false)?.ok_or("no Python Mesh Op")?;
    let mut v = op_values(editor, r)?;
    let mut changed = Vec::new();
    let mut removed = Vec::new();
    for row in rows(args, "set", "a list of {name, type, value, label}")? {
        let row = row.as_object().ok_or("each set row is an object")?;
        let name = req_str(row, "name")?;
        py::check_name(name)?;
        let given_kind = match row.get("type").and_then(Value::as_str) {
            Some(w) => Some(ChannelKind::parse(w).ok_or_else(|| {
                format!(
                    "“{w}” isn't a channel type ({})",
                    ChannelKind::ALL.map(ChannelKind::word).join(", ")
                )
            })?),
            None => None,
        };
        let label = row.get("label").and_then(Value::as_str);
        let value = row.get("value").filter(|x| !x.is_null());
        match v.channels.iter_mut().find(|c| c.name == name) {
            Some(c) => {
                let kind = given_kind.unwrap_or(c.kind);
                let value = match value {
                    Some(x) => x.clone(),
                    // A new type keeps the value if it fits, else zero.
                    None => kind.coerce(&c.value).unwrap_or_else(|_| kind.zero()),
                };
                c.value = kind.coerce(&value).map_err(|e| format!("{name}: {e}"))?;
                c.kind = kind;
                if let Some(l) = label {
                    c.label = l.into();
                }
            }
            None => {
                let kind = given_kind.unwrap_or(ChannelKind::Float);
                let mut c =
                    Channel::new(name, kind, value.cloned().unwrap_or_else(|| kind.zero()))?;
                c.label = label.unwrap_or_default().into();
                v.channels.push(c);
            }
        }
        changed.push(name.to_owned());
    }
    for name in rows(args, "remove", "a list of channel names")? {
        let name = name.as_str().ok_or("remove takes channel names")?;
        let before = v.channels.len();
        v.channels.retain(|c| c.name != name);
        if v.channels.len() == before {
            return Err(format!("The op has no channel “{name}”"));
        }
        removed.push(name.to_owned());
    }
    if opt_bool(args, "sync")?.unwrap_or(false) {
        let code = v.code.clone();
        changed.extend(py::add_declared(&mut v, &code));
        let (declared, _) = py::declared_channels(&code);
        let used = py::check(&code)
            .map(|r| r.channels_used)
            .unwrap_or_default();
        let keep = |n: &str| declared.iter().any(|d| d.name == n) || used.iter().any(|u| u == n);
        let gone: Vec<String> = v
            .channels
            .iter()
            .filter(|c| !keep(&c.name))
            .map(|c| c.name.clone())
            .collect();
        v.channels.retain(|c| keep(&c.name));
        removed.extend(gone);
    }
    // Re-read: names unique, values of their type.
    let v = PyOpValues::read(&v.to_value())?;
    staged(editor, |e| write(e, r, &v))?;
    let mut out = json!({
        "op": address(r),
        "changed": changed,
        "removed": removed,
        "channels": v.channels,
    });
    merge(&mut out, outcome(editor, r));
    Ok(out)
}

fn presets(args: &Map<String, Value>) -> Result<Value> {
    match args.get("name").and_then(Value::as_str) {
        None => Ok(json!({"presets": py::presets().iter().map(|p| json!({
            "name": p.name,
            "description": p.description,
            "channels": py::declared_channels(p.code).0.iter().map(|c| c.name.clone()).collect::<Vec<_>>(),
        })).collect::<Vec<_>>()})),
        Some(name) => {
            let p = py::preset(name)
                .ok_or_else(|| format!("No preset “{name}” (pymeshop_presets lists them)"))?;
            Ok(json!({
                "name": p.name,
                "description": p.description,
                "code": p.code,
                "channels": py::declared_channels(p.code).0,
            }))
        }
    }
}

fn help(args: &Map<String, Value>) -> Result<Value> {
    if let Some(name) = args.get("note").and_then(Value::as_str) {
        let (n, text) = NOTES
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name.trim()))
            .ok_or_else(|| format!("No note “{name}” (notes: api, channels, lessons, motion)"))?;
        return Ok(json!({"note": n, "text": text}));
    }
    if let Some(query) = args.get("query").and_then(Value::as_str) {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        let hits: Vec<Value> = NOTES
            .iter()
            .flat_map(|(n, text)| text.split("\n\n").map(move |p| (n, p)))
            .filter(|(_, p)| {
                let p = p.to_lowercase();
                !words.is_empty() && words.iter().all(|w| p.contains(w.as_str()))
            })
            .map(|(n, p)| json!({"note": n, "text": p}))
            .collect();
        return Ok(json!({"hits": hits}));
    }
    Ok(json!({
        "help": api_help(),
        "notes": NOTES.iter().map(|(n, _)| *n).collect::<Vec<_>>(),
        "presets": py::presets().iter().map(|p| p.name).collect::<Vec<_>>(),
    }))
}
