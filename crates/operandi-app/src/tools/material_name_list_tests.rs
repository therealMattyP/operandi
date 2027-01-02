//! #3236: Material Name lists the scene's materials beside the field, on
//! every tool and Mesh Stack step that has one.
use crate::tests::{box_app, draw, pointer};
use crate::*;
use egui::accesskit::{Node, Role};

const SIZE: Vec2 = vec2(1440., 1600.);
const LIST: &str = "Existing names";

fn context() -> Context {
    let ctx = Context::default();
    theme::install(&ctx);
    ctx.enable_accesskit();
    ctx
}

fn frame(a: &mut Operandi, ctx: &Context, events: Vec<Event>) -> Vec<Node> {
    let out = draw(a, ctx, SIZE, events).platform_output;
    let nodes = out.accesskit_update.expect("AccessKit is on").nodes;
    nodes.into_iter().map(|(_, n)| n).collect()
}

fn middle(n: &Node) -> Pos2 {
    let b = n.bounds().expect("a drawn widget");
    pos2((b.x0 + b.x1) as f32 / 2., (b.y0 + b.y1) as f32 / 2.)
}

/// The widgets of this kind with exactly this text.
fn named(nodes: &[Node], role: Role, text: &str) -> Vec<Node> {
    let is = |n: &&Node| n.role() == role && n.label().or(n.value()) == Some(text);
    nodes.iter().filter(is).cloned().collect()
}

fn click(a: &mut Operandi, ctx: &Context, at: Pos2) -> Vec<Node> {
    frame(a, ctx, vec![Event::PointerMoved(at)]);
    frame(a, ctx, vec![pointer(at, true, Modifiers::NONE)]);
    frame(a, ctx, vec![pointer(at, false, Modifiers::NONE)]);
    frame(a, ctx, vec![])
}

/// Opens the one list on screen and returns what is drawn then.
fn open_list(a: &mut Operandi, ctx: &Context) -> Vec<Node> {
    frame(a, ctx, vec![]);
    let arrows = named(&frame(a, ctx, vec![]), Role::ComboBox, LIST);
    assert_eq!(arrows.len(), 1, "one Material Name list");
    click(a, ctx, middle(&arrows[0]))
}

fn pick(a: &mut Operandi, ctx: &Context, name: &str) {
    let entries = named(&open_list(a, ctx), Role::Button, name);
    assert_eq!(entries.len(), 1, "{name} is listed once");
    click(a, ctx, middle(&entries[0]));
    assert!(!egui::Popup::is_any_open(ctx), "a pick closes the list");
}

fn select_first_polygon(a: &mut Operandi) {
    a.run(Command::Select {
        item: a.editor.scene.active().unwrap().id,
        hit: Component::Polygon(0),
        replace: true,
        remove: false,
    });
}

/// The box with one polygon made of Clay, everything selected in `mode`.
fn clay_box(mode: Mode) -> Operandi {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Polygon));
    select_first_polygon(&mut a);
    a.execute("poly.setMaterial Clay");
    a.run(Command::Mode(mode));
    a.run(Command::Selection(SelectionOperation::All));
    a
}

fn answer(a: &mut Operandi, line: &str) -> String {
    a.execute(line);
    a.status.clone()
}

#[test]
fn every_tool_with_use_material_picks_an_existing_material() {
    for (tool, mode) in [
        ("poly.bevel", Mode::Polygon),
        ("edge.bevel", Mode::Edge),
        ("edge.chamfer", Mode::Edge),
        ("edge.extrude", Mode::Edge),
        ("vert.bevel", Mode::Vertex),
        ("vert.extrude", Mode::Vertex),
    ] {
        let ctx = context();
        let mut a = clay_box(mode);
        a.execute(&format!("tool.set {tool} on"));
        a.execute(&format!("tool.attr {tool} useMaterial on"));
        pick(&mut a, &ctx, "Clay");
        let key = match tool {
            "poly.bevel" => "bevel_material",
            "edge.bevel" | "edge.chamfer" => "edge_bevel_material",
            _ => "vertex_material",
        };
        assert_eq!(a.fields[key], "Clay", "{tool}: {}", a.status);
        let values = a.tool_attr_values().unwrap();
        let value = values.iter().find(|(k, _)| k == key).unwrap();
        assert_eq!(value.1, "Clay", "{tool}");
    }
}

/// The picked material goes on the new polygons, and a new name can still
/// be typed.
#[test]
fn the_picked_material_goes_on_the_new_polygons() {
    let ctx = context();
    let mut a = clay_box(Mode::Polygon);
    a.execute("tool.set poly.bevel on");
    a.execute("tool.attr poly.bevel groupPolygons off");
    a.execute("tool.attr poly.bevel inset 0.2");
    let clay = |a: &Operandi| {
        let mesh = &a.editor.scene.active().unwrap().mesh;
        mesh.faces.iter().filter(|f| f.material == "Clay").count()
    };
    assert_eq!(clay(&a), 1 + 4, "only the Clay polygon and its sides");
    a.execute("tool.attr poly.bevel useMaterial on");
    pick(&mut a, &ctx, "Clay");
    assert_eq!(clay(&a), 1 + 6 * 4, "every side polygon");
    assert!(a.field_errors.is_empty());
    a.execute("tool.attr poly.bevel materialName Brass");
    assert_eq!(
        answer(&mut a, "tool.attr poly.bevel materialName ?"),
        "Brass"
    );
}

#[test]
fn the_list_is_greyed_until_use_material_is_on() {
    let ctx = context();
    let mut a = clay_box(Mode::Polygon);
    a.execute("tool.set poly.bevel on");
    open_list(&mut a, &ctx);
    assert!(!egui::Popup::is_any_open(&ctx));
}

/// UIC-42: a long list has a filter, and clicking in it keeps the list.
#[test]
fn a_long_list_can_be_filtered() {
    let ctx = context();
    let mut a = clay_box(Mode::Polygon);
    for i in 0..20 {
        let materials = &mut a.editor.scene.materials;
        materials.insert(format!("Paint{i:02}"), Default::default());
    }
    a.execute("tool.set poly.bevel on");
    a.execute("tool.attr poly.bevel useMaterial on");
    open_list(&mut a, &ctx);
    frame(&mut a, &ctx, vec![Event::Text("paint07".into())]);
    assert!(egui::Popup::is_any_open(&ctx));
    let nodes = frame(&mut a, &ctx, vec![]);
    assert!(named(&nodes, Role::Button, "Paint08").is_empty());
    let entry = named(&nodes, Role::Button, "Paint07");
    assert_eq!(entry.len(), 1);
    click(&mut a, &ctx, middle(&entry[0]));
    assert_eq!(a.fields["bevel_material"], "Paint07");
}

/// A Mesh Stack step's Material Name has the same list.
#[test]
fn a_mesh_stack_step_picks_an_existing_material() {
    let ctx = context();
    let mut a = clay_box(Mode::Polygon);
    a.run(Command::MeshOpCreate("poly.bevel.item".into()));
    let item = a.editor.scene.active().unwrap();
    let (id, op) = (item.id, item.mesh_stack.as_ref().unwrap().ops[0].id);
    let row = operandi_core::mesh_stack_editor::OpRow {
        item: id,
        op: Some(op),
    };
    a.run(Command::MeshOpSelect(Some(row)));
    let mut values = serde_json::Map::new();
    values.insert("useMat".into(), true.into());
    a.run(Command::MeshOpSet {
        op: operandi_core::mesh_stack_editor::OpRef { item: id, op },
        values,
    });
    let stack_tab = panel_registry::PanelKind::MeshStack;
    let page = a.upper_frame.tabs.iter().position(|k| *k == stack_tab);
    a.upper_frame.show_page(page.unwrap());
    pick(&mut a, &ctx, "Clay");
    let item = a.editor.scene.active().unwrap();
    let values = item.mesh_stack.as_ref().unwrap().ops[0].kind.values();
    assert_eq!(values["matName"], "Clay", "{}", a.status);
}

/// A new step that names a material must be listed in `MATERIAL_KEYS`, or
/// its row has no list.
#[test]
fn every_step_that_names_a_material_has_the_list() {
    use operandi_core::meshop_types::FieldKind;
    for def in operandi_core::meshop_types::op_defs() {
        for f in def.fields() {
            let material = f.kind == FieldKind::Text && f.label.contains("Material");
            // Cable Materials is a list of names, one per cable.
            if material && f.key != "cableMaterials" {
                let listed = mesh_stack_ui::MATERIAL_KEYS.contains(&&*f.key);
                assert!(listed, "{} {}", def.id(), f.key);
            }
        }
    }
}
