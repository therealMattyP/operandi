//! Composed ports on the rig's nodes (`split_ports.rs`), through real egui
//! input on the canvas.
use super::schematic_canvas_tests::Rig;
use super::stack_frames_tests::{click, drag};
use eframe::egui::{Pos2, Rect, Shape, vec2};
use operandi_core::rig_schematic;
use operandi_core::schematic_layout::{Metrics, expanded_size};

/// Two items of the rig scene and the page.
fn rig() -> (Rig, u64, u64) {
    let mut rig = Rig::new();
    let (a, b) = (rig.s.ids[0], rig.s.ids[1]);
    rig.s.a.editor.scene.animation.rig.pieces.clear();
    let ws = rig.s.a.editor.scene.animation.rig.workspaces[0].id;
    // The driver on the left, the driven node beside it, nothing else.
    rig.s.a.editor.scene.animation.rig.workspaces[0]
        .nodes
        .clear();
    let place =
        format!("operandi.rig.schematicPlace workspace:{ws} place:{{item:{a}@0/0,item:{b}@260/0}}");
    run(&mut rig, &place);
    (rig, a, b)
}

fn run(rig: &mut Rig, line: &str) {
    rig.s.a.execute(line);
    rig.frame(vec![]);
    rig.frame(vec![]);
}

fn connect(rig: &mut Rig, a: u64, b: u64, port: &str) {
    let line = format!("operandi.graph.connect from:item:{a}.{port} to:item:{b}.{port}");
    run(rig, &line);
}

fn wires(rig: &Rig) -> Vec<(String, String)> {
    let model = rig_schematic::build(&rig.s.a.editor.scene);
    let ends = |w: &rig_schematic::Wire| (w.from_port.clone(), w.to_port.clone());
    model.wires.iter().map(ends).collect()
}

fn inputs(rig: &mut Rig, id: u64) -> Vec<String> {
    let page = rig.s.a.schematic.page.unwrap();
    let view = rig.s.a.schematic_page(page);
    let key = format!("item:{id}");
    let n = view.schematic.nodes.iter().find(|n| n.key == key);
    n.unwrap().inputs.clone()
}

/// The centres of the texts reading `t` on node `id`'s own area.
fn on_node(rig: &mut Rig, id: u64, t: &str) -> Vec<Pos2> {
    let key = format!("item:{id}");
    let page = rig.s.a.schematic.page.unwrap();
    let view = rig.s.a.schematic_page(page);
    let n = view.schematic.nodes.iter().find(|n| n.key == key).unwrap();
    let [w, h] = expanded_size(n, &Metrics::default());
    let corner = rig.node_screen(&key).expect("on the page");
    let rect = Rect::from_min_size(corner, vec2(w, h));
    let (shapes, _) = rig.frame(vec![]);
    let texts = shapes.iter().filter_map(|s| match s {
        Shape::Text(x) if x.galley.text() == t => Some(x.visual_bounding_rect().center()),
        _ => None,
    });
    texts.filter(|p| rect.contains(*p)).collect()
}

#[test]
fn ng120_the_arrow_opens_a_port_into_a_row_per_part() {
    let (mut rig, a, b) = rig();
    connect(&mut rig, a, b, "pos");
    assert_eq!(wires(&rig), [("pos".to_owned(), "pos".to_owned())]);
    assert_eq!(inputs(&mut rig, b), ["pos"]);
    let at = on_node(&mut rig, b, "▸")[0];
    click(&mut rig, at);
    rig.frame(vec![]);
    assert_eq!(inputs(&mut rig, b), ["pos", "pos.X", "pos.Y", "pos.Z"]);
    assert_eq!(
        on_node(&mut rig, b, "Y").len(),
        1,
        "a part shows its letter"
    );
    let at = on_node(&mut rig, b, "▾")[0];
    click(&mut rig, at);
    rig.frame(vec![]);
    assert_eq!(inputs(&mut rig, b), ["pos"]);
}

#[test]
fn ng123_a_part_under_a_whole_wire_is_faded_and_refuses_a_wire() {
    let (mut rig, a, b) = rig();
    connect(&mut rig, a, b, "pos");
    let ws = rig.s.a.editor.scene.animation.rig.workspaces[0].id;
    let split = format!("operandi.graph.split workspace:{ws} nodes:item:{b} port:pos on:true");
    run(&mut rig, &split);
    let dot = rig.port(&format!("item:{b}"), "pos.X", false);
    let before = rig.s.a.editor.scene.clone();
    drag(&mut rig, dot, dot - vec2(60., 30.));
    let status = rig.s.a.status.clone();
    assert!(status.contains("pos.X is part of pos"), "{status}");
    assert_eq!(rig.s.a.editor.scene, before);
}

#[test]
fn ng122_a_closed_port_gathers_its_parts_wires_with_a_badge() {
    let (mut rig, a, b) = rig();
    let ws = rig.s.a.editor.scene.animation.rig.workspaces[0].id;
    run(
        &mut rig,
        &format!("operandi.graph.map node:item:{b} channel:{{pos}} as:input"),
    );
    for axis in ["X", "Z"] {
        connect(&mut rig, a, b, &format!("pos.{axis}"));
    }
    let split = format!("operandi.graph.split workspace:{ws} nodes:item:{b} port:pos on:false");
    run(&mut rig, &split);
    let page = rig.s.a.schematic.page.unwrap();
    let view = rig.s.a.schematic_page(page);
    assert_eq!(view.schematic.wires.len(), 2);
    let (shapes, _) = rig.frame(vec![]);
    let badge = shapes
        .iter()
        .any(|s| matches!(s, Shape::Text(t) if t.galley.text() == "x z"));
    assert!(badge, "the badge names the wired parts");
}
