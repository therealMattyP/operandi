//! `mesh_check` (mesh_check.rs): each mesh's health report (closed, open
//! and non-manifold edges, pieces, holes, volume, where it leaks) and
//! parts that almost touch, without a layout.
use operandi_mcp::Bridge;
use serde_json::{Value, json};

fn call(b: &mut Bridge, tool: &str, args: Value) -> Value {
    b.call(tool, &args)
        .unwrap_or_else(|e| panic!("{tool}: {e}"))
}

/// Adds a box of `size` centred at `position` as a new mesh item;
/// answers its item id.
fn cube(b: &mut Bridge, size: [f64; 3], position: [f64; 3]) -> u64 {
    call(b, "command_run", json!({"command": "mesh.new"}));
    call(
        b,
        "primitive_add",
        json!({"shape": "cube", "params": {"size": size, "position": position}}),
    );
    call(b, "scene_info", json!({}))["selection"]["item"]
        .as_u64()
        .unwrap()
}

#[test]
fn a_closed_box_reports_its_volume_and_no_issues() {
    let mut b = Bridge::new();
    let id = cube(&mut b, [2.0, 1.0, 0.5], [0.0, 0.25, 0.0]);
    let r = call(&mut b, "mesh_check", json!({}));
    assert_eq!(
        (r["checked"].clone(), r["closed"].clone()),
        (json!(1), json!(1)),
        "{r:#}"
    );
    assert_eq!(r["meshes"], json!([]), "only meshes with issues by default");
    let r = call(&mut b, "mesh_check", json!({"items": [id]}));
    let m = &r["meshes"][0];
    assert_eq!(m["closed"], true, "{m:#}");
    assert_eq!(
        (m["pieces"].clone(), m["holes"].clone()),
        (json!(1), json!(0))
    );
    assert!((m["volume"].as_f64().unwrap() - 1.0).abs() < 1e-9, "{m:#}");
    assert_eq!(m["issues"], json!([]));
}

#[test]
fn a_box_without_its_top_leaks_at_the_top() {
    let mut b = Bridge::new();
    let id = cube(&mut b, [1.0, 1.0, 1.0], [0.0, 0.5, 0.0]);
    // The polygon facing up: the one whose points all sit at y 1.
    let mesh = call(&mut b, "mesh_get", json!({"item": id, "world": true}));
    let points = mesh["vertices"].as_array().unwrap();
    let top = mesh["faces"]
        .as_array()
        .unwrap()
        .iter()
        .position(|f| {
            f["vertices"].as_array().unwrap().iter().all(|i| {
                (points[i.as_u64().unwrap() as usize][1].as_f64().unwrap() - 1.0).abs() < 1e-9
            })
        })
        .expect("a top polygon");
    call(
        &mut b,
        "select",
        json!({"mode": "polygon", "item": id, "faces": [top]}),
    );
    call(&mut b, "command_run", json!({"command": "delete"}));
    let r = call(&mut b, "mesh_check", json!({}));
    let m = &r["meshes"][0];
    assert_eq!(m["closed"], false, "{r:#}");
    assert_eq!(m["open_edges"], 4);
    assert_eq!(m["volume"], Value::Null);
    assert_eq!(m["open_at"][1], 1.0, "the leak is at the top: {m:#}");
    assert!(
        m["issues"][0].as_str().unwrap().starts_with("open"),
        "{m:#}"
    );
}

#[test]
fn a_leg_just_under_the_table_top_is_a_near_miss() {
    let mut b = Bridge::new();
    let top = cube(&mut b, [1.0, 0.04, 0.6], [0.0, 0.72, 0.0]);
    // 5 mm short of the top's underside at 0.70.
    let leg = cube(&mut b, [0.05, 0.695, 0.05], [0.4, 0.3475, 0.2]);
    let r = call(&mut b, "mesh_check", json!({}));
    let near = r["near_misses"].as_array().unwrap();
    assert_eq!(near.len(), 1, "{r:#}");
    assert_eq!(near[0]["a"]["id"], top);
    assert_eq!(near[0]["b"]["id"], leg);
    assert_eq!(near[0]["gap_mm"], 5.0);
    // Joined, it's quiet; a smaller gap than 5 mm asked for, too.
    let r = call(&mut b, "mesh_check", json!({"gap": 0.004}));
    assert_eq!(r["near_misses"], json!([]), "{r:#}");
}

#[test]
fn touching_parts_are_not_near_misses() {
    let mut b = Bridge::new();
    cube(&mut b, [1.0, 0.04, 0.6], [0.0, 0.72, 0.0]);
    cube(&mut b, [0.05, 0.70, 0.05], [0.4, 0.35, 0.2]);
    let r = call(&mut b, "mesh_check", json!({}));
    assert_eq!(r["near_misses"], json!([]), "{r:#}");
}

#[test]
fn unknown_arguments_and_bad_gaps_are_refused() {
    let mut b = Bridge::new();
    cube(&mut b, [1.0, 1.0, 1.0], [0.0, 0.5, 0.0]);
    let err = b.call("mesh_check", &json!({"gaps": 1})).unwrap_err();
    assert!(err.contains("gaps"), "{err}");
    let err = b.call("mesh_check", &json!({"gap": -1})).unwrap_err();
    assert!(err.contains("above 0"), "{err}");
}
