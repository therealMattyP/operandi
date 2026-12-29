//! The value cells of expanded nodes (NG-95), driven through real egui
//! input on the rig Schematic and the Mesh Stack level.
use crate::Operandi;
use crate::node_canvas::model::{CanvasBox, CanvasModel, Display, Port, PortRef, Side, Wire};
use crate::node_canvas::value_cell::CellKind;
use crate::tests::box_app;
use eframe::egui::epaint::Shape;
use eframe::egui::{
    self, CentralPanel, Context, Event, Frame, Key, Modifiers, PointerButton, Pos2, Rect, Vec2,
    vec2,
};
use operandi_core::animation::{ChannelKey, read};
use operandi_core::rigging::node_rows;
use operandi_core::schematic_layout::{Metrics, expanded_size};

const SIZE: Vec2 = vec2(1000., 640.);

/// An expanded page with two items: the first's `pos.X` is an output, the
/// second's `pos.X` an input it drives and its `pos.Y` a free input.
struct Rig {
    ctx: Context,
    a: Operandi,
    source: u64,
    driven: u64,
}

impl Rig {
    fn new() -> Self {
        crate::anim_switch::set_for_test(true);
        let mut a = box_app();
        a.ui_preferences.graph_compact = false;
        a.editor.scene.new_mesh().unwrap();
        let ids: Vec<u64> = a.editor.scene.items.iter().map(|i| i.id).collect();
        let (source, driven) = (ids[0], ids[1]);
        for line in [
            format!(
                "operandi.rig.workspaceAdd name:V place:{{item:{source}@0/0,item:{driven}@400/0}}"
            ),
            format!("operandi.rig.linkAdd driven:{driven}:pos.X driver:{source}:pos.X"),
            format!("operandi.graph.map node:item:{driven} channel:pos.Y as:input"),
        ] {
            a.execute(&line);
            assert!(a.last_failure.is_none(), "{line}: {}", a.status);
        }
        let ctx = Context::default();
        crate::theme::install(&ctx);
        let mut rig = Self {
            ctx,
            a,
            source,
            driven,
        };
        rig.frame(vec![]);
        rig.frame(vec![]);
        rig
    }

    fn frame(&mut self, events: Vec<Event>) -> Vec<Shape> {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            events,
            ..Default::default()
        };
        let a = &mut self.a;
        let out = self.ctx.run(raw, |ctx| {
            CentralPanel::default()
                .frame(Frame::NONE)
                .show(ctx, |ui| a.schematic_panel(ui));
        });
        let mut shapes = vec![];
        for c in out.shapes {
            super::schematic_kit_wire_tests::flatten(c.shape, &mut shapes);
        }
        shapes
    }

    /// The middle of a channel's cell on screen.
    fn cell(&mut self, item: u64, port: &str, output: bool) -> Pos2 {
        let page = self.a.schematic.page.expect("a page");
        let view = self.a.schematic_page(page);
        let key = format!("item:{item}");
        let n = view.schematic.nodes.iter().find(|n| n.key == key).unwrap();
        let m = Metrics::default();
        let columns = node_rows::node_columns([&n.inputs, &n.outputs], &n.composed, n.value_w);
        let [from, to] = node_rows::value_span(columns, expanded_size(n, &m)[0]).unwrap();
        let y = m.port_y(n, port, output).unwrap();
        // From the node's title, at zoom 1: 8 points of padding and an
        // item's icon with its room before it (NG-90a), centred on the
        // header.
        let name = n.label.clone();
        let shapes = self.frame(vec![]);
        let title = shapes.iter().find_map(|s| match s {
            Shape::Text(t) if t.galley.text() == name => {
                Some(t.pos - vec2(40., (m.head_h - t.galley.size().y) / 2.))
            }
            _ => None,
        });
        title.expect("the node's title") + vec2((from + to) / 2., y)
    }

    fn value(&self, item: u64, channel: &str) -> f64 {
        read(&self.a.editor.scene, &ChannelKey::new(item, channel)).unwrap()
    }

    fn click(&mut self, at: Pos2) {
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![button(at, true)]);
        self.frame(vec![button(at, false)]);
    }

    /// Presses on `at` and moves `dx` sideways, the button still down.
    fn drag(&mut self, at: Pos2, dx: f32) {
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![button(at, true)]);
        for i in 1..=4 {
            let to = at + vec2(dx * i as f32 / 4., 0.);
            self.frame(vec![Event::PointerMoved(to)]);
        }
    }

    fn type_text(&mut self, text: &str, end: Key) {
        let all = Event::Key {
            key: Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        };
        self.frame(vec![all]);
        self.frame(vec![Event::Text(text.into())]);
        self.frame(vec![key(end)]);
        self.frame(vec![]);
    }
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn key(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn ng95_dragging_a_cell_sets_its_channel_in_one_undo_step() {
    let mut rig = Rig::new();
    let at = rig.cell(rig.driven, "pos.Y", false);
    let (before, mark) = (rig.value(rig.driven, "pos.Y"), rig.a.editor.history_mark());
    rig.drag(at, 40.);
    assert!(rig.value(rig.driven, "pos.Y") > before, "previewed live");
    assert_eq!(rig.a.editor.steps_since(mark), 0, "no step while dragging");
    rig.frame(vec![button(at + vec2(40., 0.), false)]);
    assert!(rig.value(rig.driven, "pos.Y") > before);
    assert_eq!(rig.a.editor.steps_since(mark), 1);
    rig.a.execute("app.undo");
    assert!(rig.a.last_failure.is_none(), "{}", rig.a.status);
    assert_eq!(rig.value(rig.driven, "pos.Y"), before);
}

#[test]
fn ng95_escape_drops_a_drag() {
    let mut rig = Rig::new();
    let at = rig.cell(rig.driven, "pos.Y", false);
    let (before, mark) = (rig.value(rig.driven, "pos.Y"), rig.a.editor.history_mark());
    rig.drag(at, 40.);
    rig.frame(vec![key(Key::Escape)]);
    rig.frame(vec![button(at + vec2(40., 0.), false)]);
    assert_eq!(rig.value(rig.driven, "pos.Y"), before);
    assert_eq!(rig.a.editor.steps_since(mark), 0);
}

#[test]
fn ng95_a_click_types_enter_keeps_and_escape_drops() {
    let mut rig = Rig::new();
    let at = rig.cell(rig.driven, "pos.Y", false);
    let mark = rig.a.editor.history_mark();
    rig.click(at);
    rig.type_text("2.5", Key::Enter);
    assert_eq!(rig.value(rig.driven, "pos.Y"), 2.5);
    assert_eq!(rig.a.editor.steps_since(mark), 1);
    rig.click(at);
    rig.type_text("9", Key::Escape);
    assert_eq!(rig.value(rig.driven, "pos.Y"), 2.5);
    assert_eq!(rig.a.editor.steps_since(mark), 1);
}

#[test]
fn ng95_only_a_wired_input_refuses_and_an_output_still_edits() {
    let mut rig = Rig::new();
    let own = rig.value(rig.driven, "pos.X");
    let driven = rig.cell(rig.driven, "pos.X", false);
    rig.click(driven);
    rig.type_text("4", Key::Enter);
    assert_eq!(
        rig.value(rig.driven, "pos.X"),
        own,
        "the driven row is fixed"
    );
    // The wired output edits, and what it drives follows.
    let out = rig.cell(rig.source, "pos.X", true);
    rig.click(out);
    rig.type_text("3", Key::Enter);
    assert_eq!(rig.value(rig.source, "pos.X"), 3.);
    let posed = rig.a.editor.posed();
    let key = ChannelKey::new(rig.driven, "pos.X");
    assert_eq!(read(&posed, &key), Some(3.));
}

/// A box with one input row per name, wide enough for a value.
fn a_box(id: &str, ports: &[&str]) -> CanvasBox {
    let port = |(i, name): (usize, &&str)| Port {
        name: (*name).into(),
        side: Side::Input,
        y: 30. + 20. * i as f32,
        ..Port::default()
    };
    CanvasBox {
        id: crate::node_canvas::model::BoxId::new(id),
        rect: [0., 0., 200., 100.],
        ports: ports.iter().enumerate().map(port).collect(),
        title: "Source".into(),
        display: Display::Expanded,
        value_w: 56.,
        ..CanvasBox::default()
    }
}

#[test]
fn ng95_a_driven_cell_is_the_number_alone_and_names_its_driver() {
    let mut rig = Rig::new();
    let (a, b) = (rig.source, rig.driven);
    rig.a
        .execute(&format!("item.channel item:{a} name:pos.X value:3"));
    let (from, to) = (format!("item:{a}"), format!("item:{b}"));
    let wire = Wire {
        from: PortRef::new(&from, "pos.X", Side::Output),
        to: PortRef::new(&to, "pos.X", Side::Input),
        ..Wire::default()
    };
    let model = CanvasModel {
        boxes: vec![
            a_box(&from, &[]),
            a_box(&to, &["pos.X", "pos.Y", "pos", "world"]),
        ],
        wires: vec![wire],
        ..CanvasModel::default()
    };
    let cells = rig.a.value_cells(&model, None);
    let cells = cells.of(&to);
    // The composed pos and the world transform show no value.
    assert_eq!(cells.len(), 2);
    let tip = "Driven by Source › pos.X: change it there, or cut the wire";
    assert_eq!(cells[0].1.locked.as_deref(), Some(tip));
    assert!(
        cells[0].1.text.parse::<f64>().is_ok(),
        "{}",
        cells[0].1.text
    );
    assert_eq!(
        (cells[1].1.locked.clone(), &cells[1].1.kind),
        (None, &CellKind::Number)
    );
}

#[test]
fn ng95_a_steps_value_is_its_meshs_channel() {
    let mut rig = Rig::new();
    let item = rig.source;
    let mesh = rig.a.editor.scene.item(item).unwrap().name.clone();
    rig.a.editor.scene.selection.item = Some(item);
    let cube = operandi_core::Command::MeshOpCreate("prim.cube.item".into());
    rig.a.editor.dispatch(cube).unwrap();
    let stack = rig.a.editor.scene.item(item).unwrap().mesh_stack.as_ref();
    let op = stack
        .unwrap_or_else(|| panic!("{mesh}: {}", rig.a.status))
        .ops[0]
        .id;
    let keys = operandi_core::meshop_channels::names(&rig.a.editor.scene, item);
    let own = format!("op{op}.");
    let names: Vec<&str> = keys.iter().filter_map(|k| k.strip_prefix(&own)).collect();
    assert!(!names.is_empty());
    let level = CanvasModel {
        boxes: vec![a_box(&format!("op:{op}"), &names)],
        ..CanvasModel::default()
    };
    let framed = CanvasModel {
        boxes: vec![a_box(&format!("stk:{item}/op:{op}"), &names)],
        ..CanvasModel::default()
    };
    let on_level = rig.a.value_cells(&level, Some(item));
    let in_frame = rig.a.value_cells(&framed, None);
    let (one, two) = (
        on_level.of(&format!("op:{op}")),
        in_frame.of(&format!("stk:{item}/op:{op}")),
    );
    assert_eq!(one.len(), names.len());
    assert_eq!(one, two, "the same cells in its tab and unfolded");
    assert_eq!(
        one[0].0,
        ChannelKey::new(item, &format!("{own}{}", names[0]))
    );
}
