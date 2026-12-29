//! The read-only Node Material graph view (NM-15), pinned before it moves
//! onto the shared node canvas (docs/ONE_SCHEMATIC_HANDOFF.md, step 2):
//! what it paints at three zooms, and how it pans, zooms, fits and
//! selects. These tests were written against the old drawing code and
//! must pass unchanged after the move.
use crate::node_material_ui::{GraphWindow, graph_canvas};
use crate::tests::pointer;
use eframe::egui::epaint::{ClippedShape, Shape};
use eframe::egui::{
    self, CentralPanel, Context, Event, Frame, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2,
    Rect, Vec2, pos2, vec2,
};
use operandi_core::node_graph::StoredGraph;

const SIZE: Vec2 = vec2(800., 600.);

/// The recorded shapes the snapshot test compares with. Rerun the test
/// with `OPERANDI_RECORD_GRAPH_SHAPES=1` to write it again (only when the
/// look is meant to change).
const SNAPSHOT: &str = include_str!("node_graph_canvas_shapes.txt");
const SNAPSHOT_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/nodes/node_graph_canvas_shapes.txt"
);

/// An original synthetic graph with every case the view draws: supported
/// and unsupported nodes, two nodes sharing a name, a link from a node
/// that doesn't exist, and nodes with more outputs than inputs.
fn graph() -> StoredGraph {
    serde_json::from_value(serde_json::json!({
        "id": 7,
        "material": {
            "name": "Synthetic",
            "nodes": [
                {"name": "Noise", "type": "ShaderNodeTexNoise",
                 "inputs": {"Scale": {"type": "VALUE", "value": 4.0}},
                 "location": [-500, 150]},
                {"name": "Noise", "type": "ShaderNodeTexNoise",
                 "location": [-500, -150]},
                {"name": "Mystery", "type": "ShaderNodeNotAThing",
                 "location": [-500, 400]},
                {"name": "Shader", "type": "ShaderNodeBsdfPrincipled",
                 "inputs": {"Metallic": {"type": "VALUE", "value": 0.5}},
                 "location": [-200, 100]},
                {"name": "Material Output", "type": "ShaderNodeOutputMaterial",
                 "location": [100, 100]}
            ],
            "links": [
                {"from": ["Noise", "Fac"], "to": ["Shader", "Roughness"]},
                {"from": ["Noise", "Color"], "to": ["Shader", "Base Color"]},
                {"from": ["Mystery", "Color"], "to": ["Shader", "Emission Color"]},
                {"from": ["Ghost", "Vector"], "to": ["Shader", "Normal"]},
                {"from": ["Shader", "BSDF"], "to": ["Material Output", "Surface"]}
            ]
        }
    }))
    .expect("a graph")
}

fn empty_graph() -> StoredGraph {
    serde_json::from_value(serde_json::json!({
        "id": 8,
        "material": {"name": "Empty", "nodes": []}
    }))
    .expect("a graph")
}

/// One frame of the view filling the window; returns what it painted.
fn frame(ctx: &Context, g: &StoredGraph, w: &mut GraphWindow, events: Vec<Event>) -> Vec<Shape> {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
        events,
        ..Default::default()
    };
    let out = ctx.run(raw, |ctx| {
        CentralPanel::default()
            .frame(Frame::NONE)
            .show(ctx, |ui| graph_canvas(ui, g, w));
    });
    let mut shapes = vec![];
    for ClippedShape { shape, .. } in out.shapes {
        flatten(shape, &mut shapes);
    }
    shapes
}

fn flatten(shape: Shape, out: &mut Vec<Shape>) {
    match shape {
        Shape::Vec(v) => v.into_iter().for_each(|s| flatten(s, out)),
        Shape::Noop => {}
        s => out.push(s),
    }
}

/// A shape as one line of text, numbers to a tenth of a point.
fn describe(shape: &Shape) -> String {
    let p = |p: Pos2| format!("({:.1},{:.1})", p.x, p.y);
    match shape {
        Shape::Rect(r) => format!(
            "rect {}-{} round {:?} fill {:?} stroke {:.1} {:?} {:?}",
            p(r.rect.min),
            p(r.rect.max),
            r.corner_radius,
            r.fill,
            r.stroke.width,
            r.stroke.color,
            r.stroke_kind
        ),
        Shape::Circle(c) => format!(
            "circle {} r {:.2} fill {:?} stroke {:.1} {:?}",
            p(c.center),
            c.radius,
            c.fill,
            c.stroke.width,
            c.stroke.color
        ),
        Shape::Text(t) => {
            let format = &t.galley.job.sections[0].format;
            format!(
                "text {} {:?} size {:.2} {:?}",
                p(t.pos),
                t.galley.text(),
                format.font_id.size,
                format.color
            )
        }
        Shape::CubicBezier(b) => format!(
            "bezier {} {} {} {} stroke {:.2} {:?}",
            p(b.points[0]),
            p(b.points[1]),
            p(b.points[2]),
            p(b.points[3]),
            b.stroke.width,
            b.stroke.color
        ),
        other => format!("other {other:?}"),
    }
}

/// The view at `zoom` with node 3 selected, panned so the graph's left
/// edge is on screen.
fn painted_at(zoom: f32) -> Vec<String> {
    let ctx = Context::default();
    let g = graph();
    let mut w = GraphWindow {
        zoom,
        pan: vec2(450., 120.),
        selected: Some(3),
        ..GraphWindow::default()
    };
    frame(&ctx, &g, &mut w, vec![]);
    let mut lines = vec![format!("# zoom {zoom}")];
    lines.extend(frame(&ctx, &g, &mut w, vec![]).iter().map(describe));
    lines
}

#[test]
fn graph_view_paints_the_same_shapes_at_three_zooms() {
    let lines: Vec<String> = [1., 0.4, 2.5].into_iter().flat_map(painted_at).collect();
    let now = lines.join("\n") + "\n";
    if std::env::var_os("OPERANDI_RECORD_GRAPH_SHAPES").is_some() {
        std::fs::write(SNAPSHOT_PATH, &now).expect("write the snapshot");
        return;
    }
    let want = SNAPSHOT.replace("\r\n", "\n");
    for (i, (a, b)) in now.lines().zip(want.lines()).enumerate() {
        assert_eq!(a, b, "shape line {} differs", i + 1);
    }
    assert_eq!(now.lines().count(), want.lines().count(), "shape count");
}

/// A view already framed at zoom 1 with its pan at `pan`.
fn framed(pan: Vec2) -> GraphWindow {
    GraphWindow {
        zoom: 1.,
        pan,
        ..GraphWindow::default()
    }
}

/// Node 3 ("Shader") of `graph()` at zoom 1 and pan 450, 120: a point
/// inside its body, below the header.
const ON_SHADER: Pos2 = pos2(450. - 200. + 80., 120. - 100. + 60.);
/// A point no box covers.
const EMPTY: Pos2 = pos2(700., 550.);

fn button(at: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos: at,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// Presses `which` at `from`, moves to `to` in two steps and lets go.
fn drag(
    ctx: &Context,
    g: &StoredGraph,
    w: &mut GraphWindow,
    which: PointerButton,
    from: Pos2,
    to: Pos2,
) {
    let mid = from + (to - from) * 0.5;
    frame(ctx, g, w, vec![Event::PointerMoved(from)]);
    frame(ctx, g, w, vec![button(from, which, true)]);
    frame(ctx, g, w, vec![Event::PointerMoved(mid)]);
    frame(ctx, g, w, vec![Event::PointerMoved(to)]);
    frame(ctx, g, w, vec![button(to, which, false)]);
    frame(ctx, g, w, vec![]);
}

fn click(ctx: &Context, g: &StoredGraph, w: &mut GraphWindow, at: Pos2) {
    frame(ctx, g, w, vec![Event::PointerMoved(at)]);
    frame(ctx, g, w, vec![pointer(at, true, Modifiers::NONE)]);
    frame(ctx, g, w, vec![pointer(at, false, Modifiers::NONE)]);
    frame(ctx, g, w, vec![]);
}

#[test]
fn dragging_pans_with_every_button_even_over_a_box() {
    let g = graph();
    for which in [
        PointerButton::Primary,
        PointerButton::Secondary,
        PointerButton::Middle,
    ] {
        let ctx = Context::default();
        let start = vec2(450., 120.);
        let mut w = framed(start);
        w.selected = Some(3);
        drag(
            &ctx,
            &g,
            &mut w,
            which,
            ON_SHADER,
            ON_SHADER + vec2(40., -30.),
        );
        assert_eq!(w.pan - start, vec2(40., -30.), "{which:?} pans by the drag");
        assert_eq!(w.zoom, 1., "{which:?} keeps the zoom");
        assert_eq!(w.selected, Some(3), "{which:?} keeps the selection");
    }
}

/// Zoom about `at` from zoom 1: `at` keeps showing the same page point.
fn zoomed_pan(start: Vec2, at: Pos2, zoom: f32) -> Vec2 {
    at.to_vec2() + (start - at.to_vec2()) * zoom
}

fn assert_near(a: Vec2, b: Vec2, what: &str) {
    assert!((a - b).length() < 0.01, "{what}: {a:?} vs {b:?}");
}

#[test]
fn wheel_zooms_about_the_pointer_within_limits() {
    let g = graph();
    let ctx = Context::default();
    let start = vec2(450., 120.);
    let mut w = framed(start);
    let at = pos2(300., 200.);
    frame(&ctx, &g, &mut w, vec![Event::PointerMoved(at)]);
    let wheel = Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: vec2(0., 100.),
        modifiers: Modifiers::NONE,
    };
    frame(&ctx, &g, &mut w, vec![wheel.clone()]);
    for _ in 0..60 {
        frame(&ctx, &g, &mut w, vec![]);
    }
    let want = (100_f32 * 0.002).exp();
    assert!((w.zoom - want).abs() < 1e-4, "zoom {} vs {want}", w.zoom);
    assert_near(
        w.pan,
        zoomed_pan(start, at, w.zoom),
        "pan about the pointer",
    );
    // Far past the largest zoom: held at 3.
    for _ in 0..20 {
        frame(&ctx, &g, &mut w, vec![wheel.clone()]);
    }
    for _ in 0..60 {
        frame(&ctx, &g, &mut w, vec![]);
    }
    assert!((w.zoom - 3.).abs() < 1e-4, "held at 3: {}", w.zoom);
}

#[test]
fn pinch_zooms_about_the_pointer_within_limits() {
    let g = graph();
    let ctx = Context::default();
    let start = vec2(450., 120.);
    let mut w = framed(start);
    let at = pos2(500., 300.);
    frame(&ctx, &g, &mut w, vec![Event::PointerMoved(at)]);
    frame(&ctx, &g, &mut w, vec![Event::Zoom(1.5)]);
    assert!((w.zoom - 1.5).abs() < 1e-5, "zoom {}", w.zoom);
    assert_near(w.pan, zoomed_pan(start, at, 1.5), "pan about the pointer");
    frame(&ctx, &g, &mut w, vec![Event::Zoom(0.01)]);
    assert!((w.zoom - 0.1).abs() < 1e-5, "held at 0.1: {}", w.zoom);
}

#[test]
fn clicking_selects_the_top_box_and_empty_space_clears() {
    let g = graph();
    let ctx = Context::default();
    let mut w = framed(vec2(450., 120.));
    click(&ctx, &g, &mut w, ON_SHADER);
    assert_eq!(w.selected, Some(3), "the Shader node");
    click(&ctx, &g, &mut w, EMPTY);
    assert_eq!(w.selected, None, "empty space clears");
    click(&ctx, &g, &mut w, ON_SHADER);
    drag(
        &ctx,
        &g,
        &mut w,
        PointerButton::Primary,
        EMPTY,
        EMPTY - vec2(50., 50.),
    );
    assert_eq!(w.selected, Some(3), "a drag never selects");
}

#[test]
fn overlapping_boxes_select_the_one_drawn_last() {
    let mut g = graph();
    // Put node 4 right over node 3.
    g.material.nodes[4]
        .extra
        .insert("location".into(), serde_json::json!([-200, 100]));
    let ctx = Context::default();
    let mut w = framed(vec2(450., 120.));
    // Inside both: the output box is only 44 high.
    click(&ctx, &g, &mut w, ON_SHADER - vec2(0., 30.));
    assert_eq!(w.selected, Some(4));
}

#[test]
fn keys_and_right_click_do_nothing_on_the_graph() {
    let g = graph();
    let ctx = Context::default();
    let start = vec2(450., 120.);
    let mut w = framed(start);
    w.selected = Some(3);
    frame(&ctx, &g, &mut w, vec![Event::PointerMoved(ON_SHADER)]);
    for key in [Key::Delete, Key::Backspace, Key::Escape] {
        let press = Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        frame(&ctx, &g, &mut w, vec![press]);
    }
    frame(
        &ctx,
        &g,
        &mut w,
        vec![button(ON_SHADER, PointerButton::Secondary, true)],
    );
    frame(
        &ctx,
        &g,
        &mut w,
        vec![button(ON_SHADER, PointerButton::Secondary, false)],
    );
    frame(&ctx, &g, &mut w, vec![]);
    assert_eq!(w.selected, Some(3));
    assert_eq!((w.pan, w.zoom), (start, 1.));
}

/// The first show frames the graph: its boxes plus 80 page units fill
/// the window, zoom held to 0.2-1.5, centred.
#[test]
fn first_show_fits_like_before() {
    let g = graph();
    let ctx = Context::default();
    let mut w = GraphWindow::default();
    frame(&ctx, &g, &mut w, vec![]);
    // Boxes span x -500..260 (the output box is 160 wide) and y
    // -400..(150 + the Noise box's height): 28 + 16 * 2 rows = 60.
    let (lo, hi) = (pos2(-500., -400.), pos2(260., 210.));
    let span = hi - lo + vec2(80., 80.);
    let zoom = (SIZE.x / span.x).min(SIZE.y / span.y).clamp(0.2, 1.5);
    assert!((w.zoom - zoom).abs() < 1e-5, "zoom {} vs {zoom}", w.zoom);
    let pan = (SIZE * 0.5) - (lo.to_vec2() + hi.to_vec2()) * 0.5 * zoom;
    assert_near(w.pan, pan, "centred");
    // Shown again: not fitted again.
    w.pan += vec2(10., 0.);
    frame(&ctx, &g, &mut w, vec![]);
    assert_near(w.pan, pan + vec2(10., 0.), "kept");
}

#[test]
fn an_empty_graph_fits_like_before() {
    let g = empty_graph();
    let ctx = Context::default();
    let mut w = GraphWindow::default();
    frame(&ctx, &g, &mut w, vec![]);
    let zoom = (SIZE.x / 81.).min(SIZE.y / 81.).clamp(0.2, 1.5);
    assert_eq!(w.zoom, zoom);
    assert_near(w.pan, SIZE * 0.5, "centred on the page origin");
}

/// Ticking and unticking "As rendered" switches between the graph and the
/// board, which share one pan and zoom.
#[test]
fn as_rendered_keeps_pan_and_zoom() {
    use crate::layouts_tests::{data_root, frames, launch};
    use operandi_core::Command;
    use operandi_core::shader_tree::{NewLayer, NodeKind, ShaderTreeEdit};
    let root = data_root();
    let ctx = Context::default();
    let mut a = launch(&root, &ctx);
    frames(&mut a, &ctx, 2);
    a.editor
        .dispatch(Command::ShaderTree(ShaderTreeEdit::Add {
            layer: NewLayer::Group,
            selected: None,
        }))
        .unwrap();
    let group = a
        .editor
        .scene
        .shader_tree
        .nodes
        .iter()
        .rfind(|n| matches!(n.kind, NodeKind::Group(_)))
        .expect("a material group")
        .id;
    a.execute(&format!("operandi.nodeMaterial.showGraph layer:{group}"));
    frames(&mut a, &ctx, 3);
    let (pan, zoom) = (vec2(123., 45.), 1.25);
    a.graph_window.pan = pan;
    a.graph_window.zoom = zoom;
    for as_rendered in [true, false, true] {
        a.graph_window.board.as_rendered = as_rendered;
        frames(&mut a, &ctx, 3);
        assert_eq!(
            (a.graph_window.pan, a.graph_window.zoom),
            (pan, zoom),
            "as rendered {as_rendered}"
        );
    }
}

/// The model the canvas draws: a box per node in the material's order,
/// read only and unmovable, and a wire per link whose ends exist (a link
/// from a node that isn't there draws nothing; a shared name resolves to
/// the first node, as before).
#[test]
fn graph_model_has_a_box_per_node_and_a_wire_per_resolvable_link() {
    use crate::node_canvas::model::{Interaction, PortRef, Side};
    let g = graph();
    let m = crate::nodes::node_graph_canvas::graph_model(&g, Some(3));
    assert_eq!(m.interaction, Interaction::ReadOnly);
    let ids: Vec<&str> = m.boxes.iter().map(|b| b.id.0.as_str()).collect();
    assert_eq!(ids, ["0", "1", "2", "3", "4"]);
    assert!(m.boxes.iter().all(|b| !b.movable && !b.hidden));
    let selected: Vec<bool> = m.boxes.iter().map(|b| b.selected).collect();
    assert_eq!(selected, [false, false, false, true, false]);
    // Shader: four linked inputs (the Ghost link's Normal too) and Metallic.
    let shader = &m.boxes[3];
    assert_eq!(shader.rect, [-200., -100., 160., 28. + 16. * 5.]);
    let ins: Vec<(&str, f32)> = shader
        .ports
        .iter()
        .filter(|p| p.side == Side::Input)
        .map(|p| (p.name.as_str(), p.y))
        .collect();
    assert_eq!(
        ins,
        [
            ("Roughness", 36.),
            ("Base Color", 52.),
            ("Emission Color", 68.),
            ("Normal", 84.),
            ("Metallic", 100.)
        ]
    );
    let wires: Vec<(&str, PortRef)> = m
        .wires
        .iter()
        .map(|w| (w.id.as_str(), w.from.clone()))
        .collect();
    assert_eq!(
        wires,
        [
            ("0", PortRef::new("0", "Fac", Side::Output)),
            ("1", PortRef::new("0", "Color", Side::Output)),
            ("2", PortRef::new("2", "Color", Side::Output)),
            ("4", PortRef::new("3", "BSDF", Side::Output)),
        ],
        "no wire for the Ghost link"
    );
}

#[test]
fn zoom_during_pan_keeps_grabbed_point_under_cursor() {
    let g = graph();
    for (kind, zoom_event) in [
        (
            "wheel",
            Event::MouseWheel {
                unit: MouseWheelUnit::Line,
                delta: vec2(0., 3.),
                modifiers: Modifiers::NONE,
            },
        ),
        (
            "trackpad scroll",
            Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: vec2(0., 80.),
                modifiers: Modifiers::NONE,
            },
        ),
        ("trackpad pinch", Event::Zoom(1.2)),
    ] {
        let ctx = Context::default();
        let mut w = framed(vec2(450., 120.));
        let pressed = ON_SHADER;
        let before = pressed + vec2(20., 5.);
        let delta = vec2(48., -36.);
        let after = before + delta;
        frame(&ctx, &g, &mut w, vec![Event::PointerMoved(pressed)]);
        frame(
            &ctx,
            &g,
            &mut w,
            vec![button(pressed, PointerButton::Primary, true)],
        );
        frame(&ctx, &g, &mut w, vec![Event::PointerMoved(before)]);
        let page_point = (before.to_vec2() - w.pan) / w.zoom;
        let prior_zoom = w.zoom;
        frame(
            &ctx,
            &g,
            &mut w,
            vec![Event::PointerMoved(after), zoom_event],
        );
        let drift = page_point * w.zoom + w.pan - after.to_vec2();
        assert!(w.zoom > prior_zoom, "{kind} zooms");
        assert_near(drift, Vec2::ZERO, kind);
    }
}

#[test]
fn ng270_part_rows_sit_under_their_port() {
    use crate::nodes::node_graph_canvas::under_their_port;
    let rows = ["mix.r", "fg.g", "bg", "fg", "fg.r"]
        .map(String::from)
        .to_vec();
    assert_eq!(
        under_their_port(rows),
        ["bg", "fg", "fg.g", "fg.r", "mix.r"].map(String::from)
    );
}
