//! Reference items through the bridge without the app: `command_run`
//! reaches `reference.add` / `reload` / `makeLocal`, and `scene_info`'s
//! `references` give each one's file, contents and whether it changed on
//! disk (the signal to reload).
use operandi_mcp::{Bridge, protocol};
use serde_json::{Value, json};

fn call(b: &mut Bridge, name: &str, arguments: Value) -> Result<Value, String> {
    let r = protocol::handle(
        b,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": name, "arguments": arguments}}),
    )
    .expect("a response");
    let result = &r["result"];
    if result["isError"] == json!(true) {
        Err(result["content"][0]["text"].as_str().unwrap().to_string())
    } else {
        Ok(result["structuredContent"].clone())
    }
}

fn run(b: &mut Bridge, command: &str, args: Value) -> Result<Value, String> {
    call(b, "command_run", json!({"command": command, "args": args}))
}

/// A worker's part: a scene with one named cube, saved at `path`.
fn save_part(path: &std::path::Path, name: &str, size: f64) {
    let mut w = Bridge::new();
    call(&mut w, "scene_new", json!({})).unwrap();
    run(&mut w, "item.name", json!({"name": name})).unwrap();
    call(
        &mut w,
        "primitive_add",
        json!({"shape": "cube", "params": {"size": [size, size, size]}}),
    )
    .unwrap();
    call(&mut w, "scene_save", json!({"path": path})).unwrap();
}

#[test]
fn a_headless_scene_links_parts_reloads_them_and_makes_them_local() {
    let dir = std::env::temp_dir().join(format!("operandi-mcp-references-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (table, chair) = (dir.join("table.opscene"), dir.join("chair.opscene"));
    save_part(&table, "Table", 1.0);
    save_part(&chair, "Chair", 0.5);

    let mut b = Bridge::new();
    call(&mut b, "scene_new", json!({})).unwrap();
    run(&mut b, "reference.add", json!({"filename": table})).unwrap();
    run(&mut b, "reference.add", json!({"filename": chair})).unwrap();
    let info = call(&mut b, "scene_info", json!({})).unwrap();
    let refs = info["references"].as_array().unwrap();
    assert_eq!(refs.len(), 2, "{info}");
    for r in refs {
        assert_eq!(r["parent"], Value::Null, "both at the top: {r}");
        assert_eq!(r["state"], "ok");
        assert_eq!(r["changed_on_disk"], false);
    }
    assert_eq!(refs[0]["file"], json!(table));
    assert_eq!(refs[0]["items"][0]["name"], "Table");
    assert_eq!(refs[0]["items"][0]["faces"], 6);

    // A worker saves a new version: scene_info says so until a reload.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    save_part(&chair, "Chair", 0.6);
    let info = call(&mut b, "scene_info", json!({})).unwrap();
    assert_eq!(info["references"][1]["changed_on_disk"], true, "{info}");
    assert_eq!(info["references"][0]["changed_on_disk"], false);
    let id = info["references"][1]["id"].clone();
    run(&mut b, "reference.reload", json!({"item": id})).unwrap();
    let info = call(&mut b, "scene_info", json!({})).unwrap();
    assert_eq!(info["references"][1]["changed_on_disk"], false, "{info}");

    // Make Local by id: the chair's items become document items.
    run(&mut b, "reference.makeLocal", json!({"item": id})).unwrap();
    let info = call(&mut b, "scene_info", json!({})).unwrap();
    assert_eq!(info["references"].as_array().unwrap().len(), 1);
    assert!(
        info["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["name"] == "Chair")
    );
    std::fs::remove_dir_all(dir).ok();
}
