//! What scripts and kits read about the open tool and the settings it
//! works with (state_query.rs), and about the commands (command_query.rs).
use glam::DVec3;
use operandi_core::command_registry::COMMANDS;
use operandi_core::kit_commands::answer_line;
use operandi_core::{
    ActionContext, Command, Editor, LinearFalloff, Mode, Result, Symmetry, Tool, Workplane,
};
use serde_json::{Value, json};

fn ask(e: &Editor, line: &str) -> Result<Value> {
    let text = answer_line(e, line).expect("a query")?;
    Ok(serde_json::from_str(&text).unwrap())
}

fn read(e: &Editor, line: &str) -> Value {
    ask(e, line).unwrap()
}

/// Two unit squares facing up, a gap apart: x 0..1 and x 3..4, at y 0.
fn two_squares() -> (Editor, u64) {
    let mut e = Editor::default();
    e.scene.items.clear();
    e.scene.selection = Default::default();
    operandi_core::command_line::run_line(&mut e, "mesh.new")
        .unwrap()
        .unwrap();
    let square = |x: f64| [[x, 0., 0.], [x, 0., 1.], [x + 1., 0., 1.], [x + 1., 0., 0.]];
    e.set_mesh_data(
        None,
        [square(0.), square(3.)].concat(),
        Some(vec![vec![0, 1, 2, 3], vec![4, 5, 6, 7]]),
    )
    .unwrap();
    let id = e.scene.selection.item.unwrap();
    e.scene.selection.mode = Mode::Polygon;
    e.scene.selection.faces = vec![0, 1].into();
    (e, id)
}

#[test]
fn the_open_tool_is_read_with_its_values() {
    let (mut e, _) = two_squares();
    assert_eq!(read(&e, "operandi.tool.query"), Value::Null);

    e.dispatch(Command::Activate(Tool::Bevel)).unwrap();
    let mut params = e.session.live.as_ref().unwrap().params.clone();
    params.inset = 0.25;
    e.dispatch(Command::Preview(params)).unwrap();
    let (scene, steps) = (e.scene.clone(), e.history.undo.len());
    let tool = read(&e, "operandi.tool.query");
    assert_eq!(tool["name"], "Bevel");
    assert_eq!(tool["label"], Tool::Bevel.label());
    assert_eq!(tool["values"]["inset"], 0.25);
    assert_eq!(tool["armed"], false);
    assert_eq!(tool["preset"], Value::Null);
    assert!(e.scene == scene && e.history.undo.len() == steps);
}

/// Every kind of tool session answers, not only the live tools.
#[test]
fn a_primitive_session_is_read_too() {
    let (mut e, _) = two_squares();
    e.dispatch(Command::ArmCone).unwrap();
    let tool = read(&e, "operandi.tool.query");
    assert_eq!(tool["name"], "Cone");
    assert!(tool["values"]["sides"].is_number(), "{tool}");
}

#[test]
fn the_action_center_is_where_move_would_start() {
    let (mut e, id) = two_squares();
    let auto = read(&e, "operandi.actionCenter.query");
    assert_eq!(auto["center"], json!([2., 0., 0.5]));
    assert_eq!(auto["axes"][0], json!([1., 0., 0.]));
    assert_eq!(auto["groups"].as_array().unwrap().len(), 1);

    e.dispatch(Command::ActionContext(ActionContext::LOCAL))
        .unwrap();
    let local = read(&e, "operandi.actionCenter.query");
    assert_eq!(local["name"], "Local");
    let groups = local["groups"].as_array().unwrap();
    let centers: Vec<&Value> = groups.iter().map(|g| &g["center"]).collect();
    assert_eq!(centers, [&json!([0.5, 0., 0.5]), &json!([3.5, 0., 0.5])]);
    assert!(groups.iter().all(|g| g["item"] == id));

    // The answer is the open Move tool's own, to the digit.
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    assert_eq!(read(&e, "operandi.actionCenter.query"), local);
}

#[test]
fn the_picked_vertex_maps_are_read() {
    let (mut e, id) = two_squares();
    let none = json!({"weight": null, "morphs": [], "colors": [], "item": id, "uv": null});
    assert_eq!(read(&e, "operandi.vertexMap.query"), none);
    for line in [
        "vertMap.new Mask weight true value:0.5",
        "vertMap.new Smile morf",
        "vertMap.new Frown morf",
        "select.vertexMap Smile morf add",
        "vertMap.new Paint rgb",
        "vertMap.new Atlas txuv",
        "select.vertexMap Mask weight set",
    ] {
        operandi_core::command_line::run_line(&mut e, line)
            .unwrap()
            .unwrap();
    }
    let maps = read(&e, "operandi.vertexMap.query");
    assert_eq!(maps["weight"], "Mask");
    assert_eq!(maps["morphs"], json!(["Frown", "Smile"]));
    assert_eq!(maps["colors"], json!(["Paint"]));
    assert_eq!(maps["uv"], "Atlas");
    assert_eq!(
        read(&e, &format!("operandi.vertexMap.query item:{id}")),
        maps
    );
    assert!(ask(&e, "operandi.vertexMap.query item:987654").is_err());
}

#[test]
fn an_action_center_with_nothing_to_act_on_says_why() {
    let mut e = Editor::default();
    e.scene.items.clear();
    e.scene.selection = Default::default();
    let center = read(&e, "operandi.actionCenter.query");
    assert_eq!(center["center"], Value::Null);
    assert!(center["reason"].is_string());
}

#[test]
fn the_work_plane_and_symmetry_are_read_as_set() {
    let (mut e, _) = two_squares();
    assert_eq!(read(&e, "operandi.workPlane.query")["automatic"], true);
    assert_eq!(read(&e, "operandi.symmetry.query")["on"], false);

    e.scene.workplane = Workplane {
        fixed: true,
        plane: 2,
        center: DVec3::new(2., 0., 5.),
        rotation: None,
    };
    let plane = read(&e, "operandi.workPlane.query");
    assert_eq!(plane["center"], json!([2., 0., 5.]));
    assert_eq!(plane["normal"], plane["axes"][1]);

    // With Work Plane on, the offset is the one the tools mirror about.
    e.symmetry = Symmetry {
        axis: Some(0),
        work_plane: true,
        ..Default::default()
    };
    let symmetry = read(&e, "operandi.symmetry.query");
    assert_eq!(symmetry["axis"], "x");
    assert_eq!(symmetry["normal"], json!([1., 0., 0.]));
    assert_eq!(symmetry["offset"], 2.);
}

#[test]
fn falloff_weights_come_one_per_point() {
    let (mut e, id) = two_squares();
    assert_eq!(read(&e, "operandi.falloff.weights"), Value::Null);
    let falloff = LinearFalloff {
        start: DVec3::ZERO,
        end: DVec3::new(4., 0., 0.),
        ..Default::default()
    };
    e.dispatch(Command::SpatialFalloff(Some(falloff.into())))
        .unwrap();
    let weights = read(&e, &format!("operandi.falloff.weights item:{id}"));
    let used = e.active_falloff().unwrap().weights(&e.scene, id).unwrap();
    assert_eq!(weights, json!(used));
    assert_eq!(weights.as_array().unwrap().len(), 8);
    assert_ne!(weights[0], weights[7]);

    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let falloffs = &read(&e, "operandi.tool.query")["falloffs"];
    assert_eq!(falloffs[0]["type"], "Linear");
    assert_eq!(falloffs[0]["values"]["end"], json!([4., 0., 0.]));
}

#[test]
fn a_ray_hits_the_nearest_visible_polygon() {
    let (mut e, id) = two_squares();
    let down = "operandi.scene.raycast origin:[3.5,2,0.5] direction:[0,-4,0]";
    let hit = read(&e, down);
    assert_eq!((&hit["item"], &hit["face"]), (&json!(id), &json!(1)));
    assert_eq!(hit["position"], json!([3.5, 0., 0.5]));
    assert_eq!(hit["distance"], 2.);
    assert_eq!(read(&e, &format!("{down} far:1")), Value::Null);
    assert!(
        ask(
            &e,
            "operandi.scene.raycast origin:[0,0,0] direction:[0,0,0]"
        )
        .is_err()
    );
    assert_eq!(read(&e, &format!("{down} items:[{id}]")), hit);
    let missing = ask(&e, &format!("{down} items:[999]"));
    assert_eq!(missing.unwrap_err(), "No item 999");

    // Hidden but selected, it shows in Polygons mode and is hit like a
    // click hits it (#2764); in Items mode it is hidden.
    e.scene.item_mut(id).unwrap().visible = false;
    assert_eq!(read(&e, down), hit);
    e.scene.selection.mode = Mode::Item;
    assert_eq!(read(&e, down), Value::Null);
    e.scene.selection.mode = Mode::Polygon;
    e.scene.selection.item = None;
    assert_eq!(read(&e, down), Value::Null);
}

#[test]
fn commands_are_listed_and_described() {
    let e = Editor::default();
    let all = read(&e, "operandi.command.query");
    assert_eq!(all.as_array().unwrap().len(), COMMANDS.len());
    let some = read(&e, "operandi.command.query filter:raycast");
    assert_eq!(some, json!(["operandi.scene.raycast"]));

    let ray = read(&e, "operandi.command.query name:operandi.scene.raycast");
    assert_eq!(ray["json_args"][0]["name"], "origin");
    assert_eq!(ray["json_args"][0]["required"], true);
    assert_eq!(
        (&ray["query"], &ray["class"]),
        (&json!(true), &json!("quiet"))
    );
    let tool = read(&e, "operandi.command.query name:tool.set");
    assert_eq!(tool["args"][0]["type"], "choice");
    assert!(ask(&e, "operandi.command.query name:no.such").is_err());
}
