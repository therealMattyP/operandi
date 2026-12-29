//! NG-90a: the icon of what a node stands for, on the rig Schematic and a
//! Mesh Stack level (`node_icons.rs`).
use super::node_icons::{item_icon, stack_node_icon};
use super::schematic_canvas_tests::Rig;
use crate::controls::icons::Icon;
use eframe::egui::epaint::Shape;
use eframe::egui::{Pos2, Rect, TextureId};
use operandi_core::stack_level::StackNode;

fn node(role: &'static str, key: &str, kind: Option<&str>) -> StackNode {
    StackNode {
        key: key.into(),
        label: "N".into(),
        role,
        kind: kind.map(str::to_owned),
        locked: false,
        enabled: true,
        unplugged: false,
        broken: None,
        notes: vec![],
        inputs: vec![],
        outputs: vec![],
    }
}

#[test]
fn ng90a_a_stack_levels_nodes_take_the_lists_icons_by_role() {
    let rig = Rig::new();
    let scene = &rig.s.a.editor.scene;
    let mesh = rig.s.ids[0];
    assert_eq!(
        stack_node_icon(scene, &node("base", "base", None)),
        Some(Icon::ListMesh)
    );
    assert_eq!(
        stack_node_icon(scene, &node("result", "result", None)),
        Some(Icon::ListMeshStack)
    );
    assert_eq!(
        stack_node_icon(scene, &node("selection", "sel:3", None)),
        Some(Icon::TagSelectionSet)
    );
    assert_eq!(
        stack_node_icon(scene, &node("falloff", "falloff:4", None)),
        Some(Icon::ListFalloff)
    );
    // A step: its Mesh Stack list icon; a kind with none shows none.
    assert_eq!(
        stack_node_icon(scene, &node("step", "op:1", Some("poly.bevel.item"))),
        crate::items::mesh_stack_ui::op_icon("poly.bevel.item")
    );
    assert!(crate::items::mesh_stack_ui::op_icon("poly.bevel.item").is_some());
    assert_eq!(
        stack_node_icon(scene, &node("step", "op:1", Some("no.such.op"))),
        None
    );
    // A linked mesh: its own Items list icon (a plain mesh here).
    let linked = node("item", &format!("item:{mesh}"), None);
    assert_eq!(stack_node_icon(scene, &linked), Some(Icon::ListMesh));
    assert_eq!(item_icon(scene.item(mesh).unwrap()), Some(Icon::ListMesh));
}

/// Every image drawn on the canvas: its texture and screen rect.
fn images(shapes: &[Shape]) -> Vec<(TextureId, Rect)> {
    shapes
        .iter()
        .filter_map(|s| match s {
            Shape::Mesh(m) => Some((
                m.texture_id,
                Rect::from_points(&m.vertices.iter().map(|v| v.pos).collect::<Vec<Pos2>>()),
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn ng90a_rig_item_nodes_show_their_icon_before_their_name_and_pieces_none() {
    let mut rig = Rig::new();
    let canvas = rig.canvas();
    let (shapes, _) = rig.frame(vec![]);
    let page = rig.s.a.schematic.page.expect("a page");
    let nodes = rig.s.a.schematic_page(page).schematic.nodes.clone();
    let named = |label: &str| {
        shapes.iter().find_map(|s| match s {
            Shape::Text(t) if t.galley.text() == label => Some(t.pos),
            _ => None,
        })
    };
    let icons: Vec<Rect> = images(&shapes)
        .into_iter()
        .filter(|(_, r)| canvas.contains(r.center()) && (r.width() - 16.).abs() < 0.5)
        .map(|(_, r)| r)
        .collect();
    let mut items = 0;
    // The icon's 5 units of room after it, then the 6-unit gap (NG-90b).
    const AFTER: f32 = 11.;
    for n in nodes.iter().filter(|n| !n.piece) {
        let Some(at) = named(&n.label) else {
            continue;
        };
        items += 1;
        assert!(
            icons
                .iter()
                .any(|r| (r.right() + AFTER - at.x).abs() < 0.5 && r.top() < at.y + 13.),
            "{} has its icon just before its name: {icons:?} {at:?}",
            n.label
        );
    }
    assert!(items >= 2, "the page's item nodes");
    let piece = nodes.iter().find(|n| n.piece).expect("the Math piece");
    let at = named(&piece.label).expect("its name");
    assert!(
        !icons.iter().any(|r| (r.right() + AFTER - at.x).abs() < 0.5),
        "a piece has no icon"
    );
}
