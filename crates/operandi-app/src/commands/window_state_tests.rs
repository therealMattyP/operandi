//! What scripts read of the person's picks and settings (window_state.rs).
use crate::Operandi;
use crate::environment_ui::EnvironmentRow;
use operandi_core::paint_stroke::PaintTool;
use operandi_core::shader_tree::{NewLayer, ShaderTreeEdit};
use operandi_core::{Command, Mode};
use serde_json::{Value, json};

fn ask(app: &Operandi, line: &str) -> Value {
    app.window_query(line).expect("a window query").unwrap()
}

#[test]
fn the_shader_trees_selected_rows_are_read_without_the_gone_ones() {
    let mut app = crate::tests::box_app();
    let none = ask(&app, "operandi.shader.selection");
    assert_eq!(
        none,
        json!({"layers": [], "render": false, "environment": null, "graph": null})
    );
    let id = app.editor.scene.shader_tree.nodes[0].id;
    app.shading.selected = vec![id, 987_654];
    app.shading.environment = Some(EnvironmentRow::Item(987_654));
    let rows = ask(&app, "operandi.shader.selection");
    assert_eq!(rows["layers"], json!([id]));
    assert_eq!(rows["environment"], Value::Null);

    app.select_render_item();
    let rows = ask(&app, "operandi.shader.selection");
    assert_eq!(
        (&rows["layers"], &rows["render"]),
        (&json!([]), &json!(true))
    );
}

#[test]
fn the_schematics_selected_nodes_are_read_with_their_level() {
    let mut app = crate::tests::box_app();
    let item = app.editor.scene.selection.item.unwrap();
    let key = format!("item:{item}");
    app.schematic.selected_nodes =
        [key.clone(), "item:987654".into(), "piece:987654".into()].into();
    let picked = ask(&app, "operandi.graph.selection");
    assert_eq!(picked, json!({"level": "rig", "nodes": [key]}));

    app.execute(&format!("select.item item:{item}"));
    app.editor
        .dispatch(Command::MeshOpCreate("prim.cube.item".into()))
        .unwrap();
    app.execute(&format!("operandi.graph.openLevel level:stack:{item}"));
    app.schematic.stack.shell.selected = ["op:5".to_owned()].into();
    let picked = ask(&app, "operandi.graph.selection");
    assert_eq!(picked["level"], format!("stack:{item}"));
    assert_eq!(picked["nodes"], json!(["op:5"]));
}

/// A material's boxes have the keys `operandi.graph.query` lists.
#[test]
fn a_materials_selected_node_is_read_by_its_key() {
    let mut app = crate::tests::box_app();
    app.editor
        .dispatch(Command::ShaderTree(ShaderTreeEdit::Add {
            layer: NewLayer::Group,
            selected: None,
        }))
        .unwrap();
    let tree = &app.editor.scene.shader_tree;
    let group = tree.nodes.iter().find(|n| tree.board(n.id).is_some());
    let group = group.expect("a Material Group").id;
    let name = tree.board(group).unwrap().boxes[0].name.clone();
    app.execute(&format!("operandi.graph.openLevel level:material:{group}"));
    app.graph_window.board.selected = Some(name);
    let picked = ask(&app, "operandi.graph.selection");
    let level = format!("material:{group}");
    assert_eq!(picked["level"], level);
    let line = format!("operandi.graph.query level:{level}");
    let graph = operandi_core::kit_commands::answer_line(&app.editor, &line);
    let graph: Value = serde_json::from_str(&graph.unwrap().unwrap()).unwrap();
    let listed = graph["nodes"].as_array().unwrap();
    assert!(
        listed.iter().any(|n| n["key"] == picked["nodes"][0]),
        "{picked} isn't in {graph}"
    );
}

#[test]
fn the_picked_item_group_is_read_with_its_members() {
    let mut app = crate::tests::box_app();
    let none = json!({"picked": null, "groups": []});
    assert_eq!(ask(&app, "operandi.itemGroup.query"), none);
    let item = app.editor.scene.items[0].id;
    app.run(Command::Mode(Mode::Item));
    app.run(Command::SelectItem(Some(item)));
    app.new_group_from_selection();
    let picked = ask(&app, "operandi.itemGroup.query");
    let group = &picked["groups"][0];
    assert_eq!(group["members"], json!([item]));
    assert_eq!(picked["picked"], group["id"]);

    app.run(Command::DeleteGroup(group["id"].as_u64().unwrap()));
    assert_eq!(ask(&app, "operandi.itemGroup.query"), none);
}

/// Every setting read can be given back to `operandi.paint.set`.
#[test]
fn the_brush_is_read_by_the_names_that_set_it() {
    let mut app = crate::tests::box_app();
    let idle = ask(&app, "operandi.paint.query");
    assert_eq!(idle["tool"], Value::Null);
    app.painting.brush.tool = Some(PaintTool::Smudge);
    app.execute("operandi.paint.set size:33 blend:softlight fg:0.1,0.2,0.3 lineShape:circle curveConstraint:background2D shape:verysharp");
    let brush = ask(&app, "operandi.paint.query");
    assert_eq!(brush["tool"], "Smudge");
    assert_eq!(brush["command"], "operandi.paint.smudge");
    let s = &brush["settings"];
    assert_eq!(s["size"], 33.);
    assert_eq!(s["blend"], "Soft Light");
    assert_eq!(s["fg"], json!([0.1, 0.2, 0.3]));
    assert_eq!(s["curveConstraint"], "background2D");

    // The other tool starts from its own settings and takes these. The
    // profile's four numbers would make the shape Custom.
    app.painting.brush.tool = Some(PaintTool::Airbrush);
    for (name, value) in s.as_object().unwrap() {
        if name.ends_with("Weight") || name.ends_with("Slope") {
            continue;
        }
        let text = match value {
            Value::Array(c) => c.iter().map(Value::to_string).collect::<Vec<_>>().join(","),
            Value::String(t) => t.clone(),
            other => other.to_string(),
        };
        app.execute(&format!("operandi.paint.set {name}:{{{text}}}"));
    }
    assert_eq!(&ask(&app, "operandi.paint.query")["settings"], s);
}

#[test]
fn a_render_that_failed_says_why() {
    let mut app = crate::tests::box_app();
    let idle = json!({"rendering": false, "path": null, "progress": null, "last": null});
    assert_eq!(ask(&app, "operandi.render.status"), idle);
    app.render.last = Some(Err("No memory".into()));
    let status = ask(&app, "operandi.render.status");
    assert_eq!(status["last"], json!({"error": "No memory"}));
}
