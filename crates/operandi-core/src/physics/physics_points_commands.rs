//! Read-only physics queries for scripts and the MCP bridge: a simulated
//! item's points with their values (`operandi.physics.points`) and the
//! rules that act on one item (`operandi.physics.rules`).

type Args = serde_json::Map<String, Value>;
use crate::Editor;
use crate::Result;
use crate::physics::physics_commands::{id_arg, whole_arg};
use crate::physics_particles::PointData;
use glam::DVec3;
use serde_json::{Value, json};

/// How many points `operandi.physics.points` lists by default.
const DEFAULT_LIMIT: i64 = 1000;

/// `operandi.physics.points` and `operandi.physics.rules`; `None` for
/// every other command.
pub fn answer(e: &Editor, name: &str, a: &Args) -> Option<Result<String>> {
    match name {
        "operandi.physics.points" => Some(points_answer(e, a)),
        "operandi.physics.rules" => Some(rules_answer(e, a)),
        _ => None,
    }
}

/// The item the query is about: `item`, or the one selected item.
fn one_item(e: &Editor, a: &Args) -> Result<u64> {
    if let Some(id) = id_arg(a, "item")? {
        return e
            .scene
            .item(id)
            .map(|_| id)
            .ok_or_else(|| format!("There is no item {id}"));
    }
    match e.scene.picked_items().as_slice() {
        [id] => Ok(*id),
        [] => Err("Select an item or give item".into()),
        _ => Err("Select one item or give item".into()),
    }
}

fn points_answer(e: &Editor, a: &Args) -> Result<String> {
    let id = one_item(e, a)?;
    let frame = whole_arg(a, "frame")?.unwrap_or_else(|| e.scene.time.current_frame());
    let every = whole_arg(a, "every")?.unwrap_or(1);
    let limit = whole_arg(a, "limit")?.unwrap_or(DEFAULT_LIMIT);
    if every < 1 {
        return Err("every is 1 or more".into());
    }
    if limit < 0 {
        return Err("limit is 0 or more".into());
    }
    let points = e
        .physics_points_at(frame)
        .ok_or("Nothing is simulated yet, or a Simulate is running; try again when it ends")?;
    let Some(shown) = points.get(id) else {
        return Ok(json!({ "item": id, "frame": frame, "count": 0, "points": [] }).to_string());
    };
    Ok(points_json(id, frame, &shown.data, every as usize, limit as usize).to_string())
}

/// The summary of `data` (count, box, average place and speed, each
/// value's range and average) and every `every`th point, at most `limit`.
pub(crate) fn points_json(
    id: u64,
    frame: i64,
    data: &PointData,
    every: usize,
    limit: usize,
) -> Value {
    let n = data.len();
    let listed: Vec<Value> = (0..n)
        .step_by(every)
        .take(limit)
        .map(|i| point_json(data, i))
        .collect();
    json!({
        "item": id,
        "frame": frame,
        "count": n,
        "bounds": bounds(&data.positions),
        "mean": mean(&data.positions),
        "meanSpeed": if n == 0 { 0.0 } else {
            data.velocities.iter().map(|v| v.length()).sum::<f64>() / n as f64
        },
        "values": data.values.iter().map(|(name, v)| (name.clone(), value_stats(v))).collect::<serde_json::Map<_, _>>(),
        "every": every,
        "listed": listed.len(),
        "points": listed,
    })
}

fn point_json(data: &PointData, i: usize) -> Value {
    let mut p = serde_json::Map::new();
    p.insert("id".into(), json!(data.ids.get(i)));
    p.insert("position".into(), vec3(data.positions[i]));
    if let Some(v) = data.velocities.get(i) {
        p.insert("velocity".into(), vec3(*v));
    }
    for (name, values) in &data.values {
        if let Some(v) = values.get(i) {
            p.insert(name.clone(), json!(v));
        }
    }
    Value::Object(p)
}

fn vec3(v: DVec3) -> Value {
    json!([v.x, v.y, v.z])
}

fn bounds(points: &[DVec3]) -> Value {
    let Some((first, rest)) = points.split_first() else {
        return Value::Null;
    };
    let (lo, hi) = rest
        .iter()
        .fold((*first, *first), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    json!({ "min": vec3(lo), "max": vec3(hi) })
}

fn mean(points: &[DVec3]) -> Value {
    if points.is_empty() {
        return Value::Null;
    }
    vec3(points.iter().sum::<DVec3>() / points.len() as f64)
}

fn value_stats(v: &[f32]) -> Value {
    if v.is_empty() {
        return Value::Null;
    }
    let lo = v.iter().copied().fold(f32::INFINITY, f32::min);
    let hi = v.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let mean = v.iter().map(|&x| f64::from(x)).sum::<f64>() / v.len() as f64;
    json!({ "min": lo, "max": hi, "mean": mean })
}

/// Every rule of every Dynamics Solver whose Target is the item, with
/// the solver and its index there (as `operandi.physics.rule.set` takes it).
fn rules_answer(e: &Editor, a: &Args) -> Result<String> {
    let id = one_item(e, a)?;
    let rules: Vec<Value> = e
        .scene
        .dynamics_solvers()
        .flat_map(|item| {
            let s = item.dynamics_solver().expect("filtered");
            let listed = crate::physics_rules::query(&s.rules);
            let listed = listed.as_array().cloned().unwrap_or_default();
            (s.rules.iter().zip(listed))
                .filter(|(r, _)| r.target == Some(id))
                .map(|(_, mut v)| {
                    v["solver"] = json!(item.id);
                    v["solverName"] = json!(item.name);
                    v
                })
                .collect::<Vec<_>>()
        })
        .collect();
    Ok(json!({ "item": id, "rules": rules }).to_string())
}
