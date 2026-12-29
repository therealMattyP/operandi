//! `scene_info` read in parts (scene_info_filter.rs): a client that can't
//! take a big scene's whole answer filters and pages it instead.
use operandi_mcp::Bridge;
use serde_json::{Value, json};

fn call(b: &mut Bridge, tool: &str, args: Value) -> Value {
    b.call(tool, &args)
        .unwrap_or_else(|e| panic!("{tool}: {e}"))
}

fn names(info: &Value) -> Vec<String> {
    info["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["name"].as_str().unwrap().to_owned())
        .collect()
}

/// Two groups of four cubes in a row along x, named like a warehouse.
fn warehouse() -> Bridge {
    let mut b = Bridge::new();
    for row in 1..=2 {
        call(
            &mut b,
            "command_run",
            json!({"command": "item.create", "args": {"type": "locator"}}),
        );
        call(
            &mut b,
            "command_run",
            json!({"command": "item.name", "args": {"name": format!("Row{row}")}}),
        );
        let group = call(&mut b, "scene_info", json!({}))["selection"]["item"]
            .as_u64()
            .unwrap();
        for crate_ in 1..=4 {
            call(
                &mut b,
                "command_run",
                json!({"command": "item.create", "args": {"type": "mesh"}}),
            );
            call(
                &mut b,
                "command_run",
                json!({"command": "item.name", "args": {"name": format!("R{row}_Crate_{crate_}")}}),
            );
            let x = f64::from(row * 10 + crate_);
            call(
                &mut b,
                "primitive_add",
                json!({"shape": "cube", "params": {"size": [1, 1, 1], "position": [x, 0.5, 0]}}),
            );
            let id = call(&mut b, "scene_info", json!({}))["selection"]["item"]
                .as_u64()
                .unwrap();
            call(
                &mut b,
                "command_run",
                json!({"command": "item.parent", "args": {"item": id, "parent": group}}),
            );
        }
    }
    b
}

#[test]
fn a_row_its_crates_and_a_box_of_the_world_come_alone() {
    let mut b = warehouse();
    let all = call(&mut b, "scene_info", json!({}));
    let row2 = all["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["name"] == "Row2")
        .unwrap()["id"]
        .clone();
    let under = call(&mut b, "scene_info", json!({"under": row2, "brief": true}));
    assert_eq!(
        names(&under),
        [
            "Row2",
            "R2_Crate_1",
            "R2_Crate_2",
            "R2_Crate_3",
            "R2_Crate_4"
        ]
    );
    assert_eq!(under["total"], 5);
    let crates = call(
        &mut b,
        "scene_info",
        json!({"name": "*_crate_2", "kind": "mesh"}),
    );
    assert_eq!(names(&crates), ["R1_Crate_2", "R2_Crate_2"]);
    let boxed = call(
        &mut b,
        "scene_info",
        json!({"within": {"min": [12.6, 0, -1], "max": [14, 1, 1]}}),
    );
    assert_eq!(names(&boxed), ["R1_Crate_3", "R1_Crate_4"]);
}

#[test]
fn pages_cover_every_item_once() {
    let mut b = warehouse();
    let whole = names(&call(&mut b, "scene_info", json!({})));
    let mut paged = Vec::new();
    let mut offset = Some(json!(0));
    while let Some(at) = offset {
        let page = call(
            &mut b,
            "scene_info",
            json!({"offset": at, "limit": 3, "history": false}),
        );
        assert!(page.get("undo").is_none());
        paged.extend(names(&page));
        offset = page.get("next_offset").cloned();
    }
    assert_eq!(paged, whole);
}

#[test]
fn without_arguments_the_answer_is_as_before() {
    let mut b = warehouse();
    let info = call(&mut b, "scene_info", json!({}));
    assert!(info.get("total").is_none());
    assert!(info["undo"].is_array());
    assert!(b.call("scene_info", &json!({"page": 1})).is_err());
}
