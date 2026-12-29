//! The editable Material Node View board (node editing NE-01..NE-17),
//! pinned before it moves onto the shared node canvas
//! (docs/ONE_SCHEMATIC_HANDOFF.md, step 3): what it paints at three zooms,
//! and what every gesture does, through real egui input. These tests were
//! written against the old board code and must pass unchanged after the
//! move.
//!
//! Two recorded files hold the expectations; rerun with
//! `OPERANDI_RECORD_BOARD=1` to write them again, only when the board is
//! meant to change:
//! - `node_board_canvas_shapes.txt`: the shapes, compared as a sorted list
//!   (the move may paint the same shapes in another order: stubs after
//!   the wires; `a_box_above_covers_the_value_cells_below` pins the one
//!   order that shows);
//! - `node_board_canvas_gestures.txt`: per scripted gesture, the
//!   `BoardAction`s each frame produced, the selection, the pan and zoom.
use crate::node_edit_ui::{BoardAction, board_canvas};
use crate::node_material_ui::GraphWindow;
use crate::tests::box_app;
use eframe::egui::epaint::{ClippedShape, Shape};
use eframe::egui::{
    self, CentralPanel, Context, Event, Frame, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2,
    Rect, Vec2, pos2, vec2,
};
use operandi_core::Command;
use operandi_core::node_view::{NodeEdit, Target, layer_name, mix_name};
use operandi_core::shader_tree::{Drop, NewLayer, NodeId, ShaderTree, ShaderTreeEdit};

const SIZE: Vec2 = vec2(800., 600.);
/// The Base Material layer `box_app` starts with.
const MATERIAL: u64 = 4;
/// The pan every scripted gesture starts from, at zoom 1: page point
/// (0, 0) is at screen (40, 40).
const PAN: Vec2 = vec2(40., 40.);

const SHAPES: &str = include_str!("node_board_canvas_shapes.txt");
const GESTURES: &str = include_str!("node_board_canvas_gestures.txt");
const SHAPES_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/nodes/node_board_canvas_shapes.txt"
);
const GESTURES_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/nodes/node_board_canvas_gestures.txt"
);

/// Where each box sits on the page (top-left corner). Heights follow the
/// board's rows: 26 + 18 per row + 6.
const PLACES: [(&str, [f64; 2]); 7] = [
    ("Noise", [0., 0.]),
    ("TextureCoordinates", [0., 120.]),
    ("Constant", [0., 200.]),
    ("Multiply", [260., 200.]),
    ("layer:4", [260., 0.]),
    ("mix:4", [520., 0.]),
    ("output", [520., 120.]),
];

/// An original synthetic Material Group with every case the board draws:
/// a material layer with a driven input, its locked mixing node, the
/// Material Output, a free node feeding the layer, one feeding nothing
/// (dimmed), a hidden one wired into it (a stub) and one whose output
/// fits nothing on the board but a float.
fn scene(extra: &[(&str, [f64; 2])]) -> (ShaderTree, NodeId) {
    let mut app = box_app();
    let e = &mut app.editor;
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Add {
        layer: NewLayer::Group,
        selected: None,
    }))
    .unwrap();
    let group = e.scene.shader_tree.next_id - 1;
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Move {
        ids: vec![MATERIAL],
        drop: Drop {
            parent: Some(group),
            index: 0,
        },
    }))
    .unwrap();
    let add = |category: &str, ty: &str| {
        BoardAction::Edit(NodeEdit::Add {
            category: category.into(),
            ty: ty.into(),
            at: [0., 0.],
        })
    };
    let connect = |from: &str, to: Target| {
        BoardAction::Edit(NodeEdit::Connect {
            from: from.into(),
            output: "out".into(),
            to,
        })
    };
    let mut actions = vec![
        add("noise3d", "color3"),
        add("multiply", "color3"),
        add("constant", "float"),
        add("texcoord", "vector2"),
        connect(
            "Noise",
            Target::Layer {
                layer: MATERIAL,
                channel: "diffuse_color".into(),
            },
        ),
        connect(
            "Constant",
            Target::Free {
                node: "Multiply".into(),
                input: "in1".into(),
            },
        ),
        BoardAction::Edit(NodeEdit::Hide(vec!["Constant".into()])),
    ];
    actions.extend(PLACES.iter().chain(extra).map(|(name, at)| {
        BoardAction::Edit(NodeEdit::Move {
            places: vec![((*name).into(), *at)],
            continuing: false,
        })
    }));
    app.apply_board_actions(group, actions);
    let tree = app.editor.scene.shader_tree.to_owned_value();
    let board = tree.board(group).unwrap();
    for (name, at) in PLACES.iter().chain(extra).rev() {
        let placed = board.get(name).unwrap().at;
        assert!(
            extra.iter().any(|(n, _)| n == name) || placed == Some(*at),
            "{name} placed: {placed:?}"
        );
    }
    assert!(board.get("Constant").unwrap().hidden);
    assert!(board.get(&layer_name(MATERIAL)).is_some());
    assert!(board.get(&mix_name(MATERIAL)).unwrap().locked);
    (tree, group)
}

/// A board in a window, and what each frame did.
struct Rig {
    ctx: Context,
    tree: ShaderTree,
    group: NodeId,
    w: GraphWindow,
    /// After the last frame: did Delete and Backspace get past the board
    /// (were they still there to consume after it drew)?
    keys_left: (bool, bool),
}

impl Rig {
    fn new() -> Self {
        Self::with(&[])
    }

    /// The scene with some boxes placed elsewhere.
    fn with(extra: &[(&str, [f64; 2])]) -> Self {
        let (tree, group) = scene(extra);
        let ctx = Context::default();
        crate::theme::install(&ctx);
        portable_text(&ctx);
        Self {
            ctx,
            tree,
            group,
            w: GraphWindow {
                group: Some(group),
                pan: PAN,
                zoom: 1.,
                ..GraphWindow::default()
            },
            keys_left: (false, false),
        }
    }

    /// One frame of the board filling the window: its shapes and actions.
    fn frame(&mut self, events: Vec<Event>) -> (Vec<Shape>, Vec<BoardAction>) {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            events,
            ..Default::default()
        };
        let board = self.tree.board(self.group).unwrap();
        let mut actions = vec![];
        let mut keys_left = (false, false);
        let (tree, group, w) = (&self.tree, self.group, &mut self.w);
        let out = self.ctx.run(raw, |ctx| {
            CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                board_canvas(ui, &board, tree, group, w, &mut actions)
            });
            keys_left = ctx.input_mut(|i| {
                (
                    i.consume_key(Modifiers::NONE, Key::Delete),
                    i.consume_key(Modifiers::NONE, Key::Backspace),
                )
            });
        });
        self.keys_left = keys_left;
        let mut shapes = vec![];
        for ClippedShape { shape, .. } in out.shapes {
            flatten(shape, &mut shapes);
        }
        (shapes, actions)
    }

    /// A frame where the board isn't drawn (the panel closed, or "As
    /// rendered" showing the graph instead).
    fn blank(&mut self, events: Vec<Event>) {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            events,
            ..Default::default()
        };
        let _ = self.ctx.run(raw, |ctx| {
            CentralPanel::default().show(ctx, |_| {});
        });
    }
}

/// The text size the recordings were made with: egui's own font at 11
/// points, as the app uses on Windows and Linux.
const RECORDED_TEXT_SIZE: f32 = 11.;

/// Pins the text to what the recordings were made with. On macOS the
/// theme uses the installed system face at its own size (FONT-001), which
/// changes text widths, and so where right-aligned values and value cells
/// land; the board's own layout doesn't depend on the platform.
fn portable_text(ctx: &Context) {
    ctx.set_fonts(egui::FontDefinitions::default());
    ctx.style_mut(|s| {
        for font in s.text_styles.values_mut() {
            font.size = RECORDED_TEXT_SIZE;
        }
    });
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
        Shape::LineSegment { points, stroke } => format!(
            "line {} {} stroke {:.2} {:?}",
            p(points[0]),
            p(points[1]),
            stroke.width,
            stroke.color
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
        Shape::Path(path) => format!(
            "path {} points from {} closed {} fill {:?} stroke {:?}",
            path.points.len(),
            path.points.first().map_or(String::new(), |q| p(*q)),
            path.closed,
            path.fill,
            path.stroke
        ),
        other => format!("other {other:?}"),
    }
}

/// A board action as one line of text.
fn action(a: &BoardAction) -> String {
    match a {
        BoardAction::Edit(e) => format!("{e:?}"),
        BoardAction::Layer(node, continuing) => {
            format!("Layer({}, continuing: {continuing})", node.id)
        }
        BoardAction::Refused(why) => format!("Refused({why:?})"),
        BoardAction::Open(layer) => format!("Open({layer})"),
    }
}

/// Compares `now` with a recorded file, or writes it when recording.
fn check_recorded(now: &str, recorded: &str, path: &str, sorted: bool) {
    if std::env::var_os("OPERANDI_RECORD_BOARD").is_some() {
        std::fs::write(path, now).expect("write the recording");
        return;
    }
    let want = recorded.replace("\r\n", "\n");
    let (mut a, mut b): (Vec<&str>, Vec<&str>) = (now.lines().collect(), want.lines().collect());
    if sorted {
        a.sort_unstable();
        b.sort_unstable();
    }
    for (i, (x, y)) in a.iter().zip(&b).enumerate() {
        assert_eq!(x, y, "line {} differs ({path})", i + 1);
    }
    assert_eq!(a.len(), b.len(), "line count ({path})");
}

/// The board at `zoom` with Multiply selected; its shapes in paint order,
/// under a heading per zoom.
fn painted_at(zoom: f32) -> Vec<String> {
    let mut rig = Rig::new();
    rig.w.zoom = zoom;
    rig.w.board.selected = Some("Multiply".into());
    rig.frame(vec![]);
    let (shapes, _) = rig.frame(vec![]);
    shapes
        .iter()
        .map(|s| format!("zoom {zoom}: {}", describe(s)))
        .collect()
}

#[test]
fn board_paints_the_same_shapes_at_three_zooms() {
    let lines: Vec<String> = [1., 0.5, 2.].into_iter().flat_map(painted_at).collect();
    let now = lines.join("\n") + "\n";
    check_recorded(&now, SHAPES, SHAPES_PATH, true);
}

// -- Scripted gestures --------------------------------------------------

/// A page point on screen, at the scripts' pan and zoom 1.
fn at(x: f32, y: f32) -> Pos2 {
    pos2(x, y) + PAN
}

/// An input port of the box at page `(x, y)`: row `k`.
fn input(x: f32, y: f32, k: usize) -> Pos2 {
    at(x, y + 26. + 18. * k as f32 + 9.)
}

/// A box's `out` port (its first output row).
fn output(x: f32, y: f32) -> Pos2 {
    at(x + 190., y + 35.)
}

/// The middle of the wire from Noise to the layer's first row.
fn on_noise_wire() -> Pos2 {
    output(0., 0.) + (input(260., 0., 0) - output(0., 0.)) * 0.5
}

/// Multiply's header: inside the box, clear of ports and value fields.
fn on_multiply() -> Pos2 {
    at(260. + 95., 200. + 10.)
}

const EMPTY: Pos2 = pos2(700., 500.);

fn button(at: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos: at,
        button,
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

fn shift_key(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::SHIFT,
    }
}

/// What a script recorded: one line per frame that produced actions, then
/// the end state.
struct Log(Vec<String>);

impl Log {
    fn frame(&mut self, rig: &mut Rig, events: Vec<Event>) {
        let (_, actions) = rig.frame(events);
        let n = self.0.len();
        for a in &actions {
            self.0.push(format!("  frame {n}: {}", action(a)));
        }
        if actions.is_empty() {
            self.0.push(format!("  frame {n}: -"));
        }
    }

    fn end(mut self, rig: &Rig) -> Vec<String> {
        self.0.push(format!(
            "  selected {:?}, pan ({:.3}, {:.3}), zoom {:.4}",
            rig.w.board.selected, rig.w.pan.x, rig.w.pan.y, rig.w.zoom
        ));
        self.0
    }
}

/// How far the first move of a scripted drag goes: just past egui's
/// 6-point click distance, so the drag starts there (where the old board
/// hit-tests it), still over what was pressed.
const FIRST_STEP: f32 = 7.;

/// Presses `which` at `from`, moves `FIRST_STEP` towards `to`, then to
/// `to`, and lets go.
fn drag(rig: &mut Rig, log: &mut Log, which: PointerButton, from: Pos2, to: Pos2) {
    let first = from + (to - from).normalized() * FIRST_STEP;
    log.frame(rig, vec![Event::PointerMoved(from)]);
    log.frame(rig, vec![button(from, which, true)]);
    log.frame(rig, vec![Event::PointerMoved(first)]);
    log.frame(rig, vec![Event::PointerMoved(to)]);
    log.frame(rig, vec![button(to, which, false)]);
    log.frame(rig, vec![]);
}

fn click(rig: &mut Rig, log: &mut Log, which: PointerButton, p: Pos2) {
    log.frame(rig, vec![Event::PointerMoved(p)]);
    log.frame(rig, vec![button(p, which, true)]);
    log.frame(rig, vec![button(p, which, false)]);
    log.frame(rig, vec![]);
}

fn double_click(rig: &mut Rig, log: &mut Log, p: Pos2) {
    log.frame(rig, vec![Event::PointerMoved(p)]);
    for _ in 0..2 {
        log.frame(rig, vec![button(p, PointerButton::Primary, true)]);
        log.frame(rig, vec![button(p, PointerButton::Primary, false)]);
    }
    log.frame(rig, vec![]);
}

type Script = fn(&mut Rig, &mut Log);

/// Every gesture the board handles, by name.
fn scripts() -> Vec<(&'static str, Script)> {
    vec![
        ("click a box selects it", |r, l| {
            click(r, l, PointerButton::Primary, on_multiply())
        }),
        ("click empty space clears the selection", |r, l| {
            r.w.board.selected = Some("Multiply".into());
            click(r, l, PointerButton::Primary, EMPTY)
        }),
        (
            "drag a box: a Move every frame, later ones fold (NE-16)",
            |r, l| {
                drag(
                    r,
                    l,
                    PointerButton::Primary,
                    on_multiply(),
                    on_multiply() + vec2(40., -30.),
                )
            },
        ),
        ("drag a box out and back (D6)", |r, l| {
            let p = on_multiply();
            l.frame(r, vec![Event::PointerMoved(p)]);
            l.frame(r, vec![button(p, PointerButton::Primary, true)]);
            l.frame(r, vec![Event::PointerMoved(p + vec2(FIRST_STEP, 0.))]);
            l.frame(r, vec![Event::PointerMoved(p + vec2(20., 0.))]);
            l.frame(r, vec![Event::PointerMoved(p)]);
            l.frame(r, vec![button(p, PointerButton::Primary, false)]);
            l.frame(r, vec![]);
        }),
        ("middle-drag across a box cuts no wire (NG-184a)", |r, l| {
            drag(
                r,
                l,
                PointerButton::Middle,
                on_multiply(),
                on_multiply() + vec2(40., -30.),
            )
        }),
        ("right-drag a box (D1)", |r, l| {
            drag(
                r,
                l,
                PointerButton::Secondary,
                on_multiply(),
                on_multiply() + vec2(40., -30.),
            )
        }),
        ("middle-drag across wires cuts them (NG-184a)", |r, l| {
            drag(r, l, PointerButton::Middle, at(225., -20.), at(225., 150.))
        }),
        ("X then a left-drag cuts, once (NG-184a)", |r, l| {
            r.w.board.cut_armed = true;
            drag(r, l, PointerButton::Primary, at(225., -20.), at(225., 150.));
            l.0.push(format!("  armed {}", r.w.board.cut_armed));
        }),
        (
            "middle-drag across a locked wire refuses (NE-05)",
            |r, l| drag(r, l, PointerButton::Middle, at(485., -20.), at(485., 190.)),
        ),
        ("click a wire, then Delete cuts it (NG-184)", |r, l| {
            click(r, l, PointerButton::Primary, on_noise_wire());
            l.0.push(format!("  wire {}", r.w.board.selected_wire.is_some()));
            l.frame(r, vec![key(Key::Delete)]);
        }),
        ("click a wire, then Backspace cuts it (NG-184)", |r, l| {
            click(r, l, PointerButton::Primary, on_noise_wire());
            l.frame(r, vec![key(Key::Backspace)]);
        }),
        ("drag empty space pans", |r, l| {
            drag(r, l, PointerButton::Primary, EMPTY, EMPTY - vec2(50., 20.))
        }),
        ("new wire onto a compatible input", |r, l| {
            drag(
                r,
                l,
                PointerButton::Primary,
                output(0., 0.),
                input(260., 200., 1),
            )
        }),
        ("new wire onto an incompatible input", |r, l| {
            drag(
                r,
                l,
                PointerButton::Primary,
                output(0., 120.),
                input(260., 200., 1),
            )
        }),
        ("new wire onto another output (D2)", |r, l| {
            drag(
                r,
                l,
                PointerButton::Primary,
                output(0., 0.),
                output(0., 120.),
            )
        }),
        ("new wire onto an input with no target (D2)", |r, l| {
            drag(
                r,
                l,
                PointerButton::Primary,
                output(0., 0.),
                input(520., 120., 0),
            )
        }),
        ("new wire onto its own node's input", |r, l| {
            drag(
                r,
                l,
                PointerButton::Primary,
                output(260., 200.),
                input(260., 200., 1),
            )
        }),
        ("new wire onto empty space", |r, l| {
            drag(r, l, PointerButton::Primary, output(0., 0.), EMPTY)
        }),
        ("lift a wire onto empty space disconnects", |r, l| {
            drag(r, l, PointerButton::Primary, input(260., 0., 0), EMPTY)
        }),
        ("lift a wire and put it back", |r, l| {
            let p = input(260., 0., 0);
            l.frame(r, vec![Event::PointerMoved(p)]);
            l.frame(r, vec![button(p, PointerButton::Primary, true)]);
            l.frame(r, vec![Event::PointerMoved(p + vec2(FIRST_STEP, 0.))]);
            l.frame(r, vec![Event::PointerMoved(p + vec2(30., 40.))]);
            l.frame(r, vec![Event::PointerMoved(p)]);
            l.frame(r, vec![button(p, PointerButton::Primary, false)]);
            l.frame(r, vec![]);
        }),
        ("lift a wire onto another input", |r, l| {
            drag(
                r,
                l,
                PointerButton::Primary,
                input(260., 0., 0),
                input(260., 200., 1),
            )
        }),
        ("lift a wire onto its source output (D2)", |r, l| {
            drag(
                r,
                l,
                PointerButton::Primary,
                input(260., 0., 0),
                output(0., 0.),
            )
        }),
        ("drag a layer's output refuses and moves nothing", |r, l| {
            drag(
                r,
                l,
                PointerButton::Primary,
                output(260., 0.),
                output(260., 0.) + vec2(0., 60.),
            )
        }),
        (
            "drag a locked input refuses and moves nothing (NE-05)",
            |r, l| {
                drag(
                    r,
                    l,
                    PointerButton::Primary,
                    input(520., 0., 0),
                    input(520., 0., 0) + vec2(-60., 200.),
                )
            },
        ),
        (
            "drag an input with no target refuses and moves nothing",
            |r, l| {
                drag(
                    r,
                    l,
                    PointerButton::Primary,
                    input(520., 120., 0),
                    input(520., 120., 0) + vec2(-60., 200.),
                )
            },
        ),
        (
            "drag an unwired input onto empty space draws nothing (NG-180)",
            |r, l| {
                drag(
                    r,
                    l,
                    PointerButton::Primary,
                    input(0., 0., 1),
                    input(0., 0., 1) + vec2(60., 200.),
                )
            },
        ),
        (
            "new wire from an unwired input onto an output (NG-180)",
            |r, l| {
                drag(
                    r,
                    l,
                    PointerButton::Primary,
                    input(260., 200., 1),
                    output(0., 0.),
                )
            },
        ),
        (
            "new wire from an input onto a layer's output does nothing",
            |r, l| {
                drag(
                    r,
                    l,
                    PointerButton::Primary,
                    input(260., 200., 1),
                    output(260., 0.),
                )
            },
        ),
        (
            "new wire from an input onto another input does nothing",
            |r, l| {
                drag(
                    r,
                    l,
                    PointerButton::Primary,
                    input(260., 200., 1),
                    input(0., 0., 1),
                )
            },
        ),
        ("click a port's arrow splits it (NG-120)", |r, l| {
            click(
                r,
                l,
                PointerButton::Primary,
                input(0., 0., 0) + vec2(13., 0.),
            )
        }),
        ("double-click a stub shows its box (NE-07)", |r, l| {
            double_click(r, l, input(260., 200., 0) - vec2(24., 0.))
        }),
        ("right-click a box selects it", |r, l| {
            click(r, l, PointerButton::Secondary, on_multiply())
        }),
        ("right-click empty space keeps the selection", |r, l| {
            r.w.board.selected = Some("Multiply".into());
            click(r, l, PointerButton::Secondary, EMPTY)
        }),
        (
            "Delete deletes the selected box (pointer over the board)",
            |r, l| {
                r.w.board.selected = Some("Multiply".into());
                l.frame(r, vec![Event::PointerMoved(EMPTY)]);
                l.frame(r, vec![key(Key::Delete)]);
                l.0.push(format!("  keys left {:?}", r.keys_left));
            },
        ),
        ("Backspace deletes the selected box too (NG-200)", |r, l| {
            r.w.board.selected = Some("Multiply".into());
            l.frame(r, vec![Event::PointerMoved(EMPTY)]);
            l.frame(r, vec![key(Key::Backspace)]);
            l.0.push(format!("  keys left {:?}", r.keys_left));
        }),
        (
            "Shift+Delete takes the selected box off the page (NG-201)",
            |r, l| {
                r.w.board.selected = Some("Multiply".into());
                l.frame(r, vec![Event::PointerMoved(EMPTY)]);
                l.frame(r, vec![shift_key(Key::Delete)]);
            },
        ),
        ("H hides the selected box (NG-202)", |r, l| {
            r.w.board.selected = Some("Multiply".into());
            l.frame(r, vec![Event::PointerMoved(EMPTY)]);
            l.frame(r, vec![key(Key::H)]);
        }),
        (
            "Delete with nothing selected is still taken (D5)",
            |r, l| {
                l.frame(r, vec![Event::PointerMoved(EMPTY)]);
                l.frame(r, vec![key(Key::Delete), key(Key::Backspace)]);
                l.0.push(format!("  keys left {:?}", r.keys_left));
            },
        ),
        ("Delete with the pointer off the board (D5)", |r, l| {
            r.w.board.selected = Some("Multiply".into());
            click(r, l, PointerButton::Primary, on_multiply());
            l.0.push(format!(
                "  focused after a click: {}",
                r.ctx.memory(|m| m.focused().is_some())
            ));
            l.frame(r, vec![Event::PointerGone]);
            l.frame(r, vec![key(Key::Tab)]);
            l.0.push(format!(
                "  focused after Tab: {}",
                r.ctx.memory(|m| m.focused().is_some())
            ));
            l.frame(r, vec![key(Key::Delete)]);
            l.0.push(format!("  keys left {:?}", r.keys_left));
        }),
        ("wheel zooms about the pointer", |r, l| {
            l.frame(r, vec![Event::PointerMoved(on_multiply())]);
            l.frame(
                r,
                vec![Event::MouseWheel {
                    unit: MouseWheelUnit::Point,
                    delta: vec2(0., 100.),
                    modifiers: Modifiers::NONE,
                }],
            );
            for _ in 0..60 {
                r.frame(vec![]);
            }
        }),
        ("pinch zooms, held to 0.1-3", |r, l| {
            l.frame(r, vec![Event::PointerMoved(on_multiply())]);
            l.frame(r, vec![Event::Zoom(1.5)]);
            l.0.push(format!("  zoom after 1.5: {:.4}", r.w.zoom));
            l.frame(r, vec![Event::Zoom(100.)]);
            l.0.push(format!("  zoom after 100: {:.4}", r.w.zoom));
            l.frame(r, vec![Event::Zoom(0.0001)]);
        }),
        ("zoom while panning", |r, l| {
            let p = EMPTY;
            l.frame(r, vec![Event::PointerMoved(p)]);
            l.frame(r, vec![button(p, PointerButton::Primary, true)]);
            l.frame(r, vec![Event::PointerMoved(p - vec2(20., 5.))]);
            l.frame(
                r,
                vec![Event::PointerMoved(p - vec2(68., -31.)), Event::Zoom(1.2)],
            );
            l.frame(r, vec![button(p, PointerButton::Primary, false)]);
        }),
        ("first show fits the board", |r, l| {
            r.w.zoom = 0.;
            r.w.pan = Vec2::ZERO;
            l.frame(r, vec![]);
            l.frame(r, vec![]);
        }),
        (
            "a box drag interrupted by the board closing (D6)",
            |r, l| {
                let p = on_multiply();
                l.frame(r, vec![Event::PointerMoved(p)]);
                l.frame(r, vec![button(p, PointerButton::Primary, true)]);
                l.frame(r, vec![Event::PointerMoved(p + vec2(20., 0.))]);
                r.blank(vec![Event::PointerMoved(p + vec2(40., 0.))]);
                r.blank(vec![button(
                    p + vec2(40., 0.),
                    PointerButton::Primary,
                    false,
                )]);
                r.blank(vec![]);
                l.0.push("  (board not drawn for three frames; released)".into());
                l.frame(r, vec![Event::PointerMoved(p + vec2(60., 0.))]);
                l.frame(r, vec![]);
            },
        ),
        ("a wire drag interrupted by the board closing", |r, l| {
            let p = output(0., 0.);
            l.frame(r, vec![Event::PointerMoved(p)]);
            l.frame(r, vec![button(p, PointerButton::Primary, true)]);
            l.frame(r, vec![Event::PointerMoved(p + vec2(40., 0.))]);
            let q = input(260., 200., 1);
            r.blank(vec![Event::PointerMoved(q)]);
            r.blank(vec![button(q, PointerButton::Primary, false)]);
            r.blank(vec![]);
            l.0.push("  (board not drawn for three frames; released)".into());
            l.frame(r, vec![Event::PointerMoved(q + vec2(5., 0.))]);
            l.frame(r, vec![]);
        }),
        ("an output over an input: the output wins (D7)", |r, l| {
            // Texture Coordinates moved so its output sits 2 points right
            // of Multiply's in2. The drag starts 4 points from the input
            // and 6 from the output.
            *r = Rig::with(&[("TextureCoordinates", [72., 218.])]);
            let p = input(260., 200., 1) + vec2(3., 0.);
            drag(r, l, PointerButton::Primary, p, pos2(100., p.y));
        }),
        (
            "a drag is hit-tested where it starts moving (D8)",
            |r, l| {
                // Pressed just inside Multiply's top edge, moving up: the drag
                // starts above the box, on empty space.
                let p = at(260. + 95., 201.);
                drag(r, l, PointerButton::Primary, p, p - vec2(0., 60.));
            },
        ),
    ]
}

#[test]
fn every_board_gesture_does_what_it_did() {
    let mut lines = vec![];
    for (name, script) in scripts() {
        let mut rig = Rig::new();
        let mut log = Log(vec![]);
        script(&mut rig, &mut log);
        lines.push(format!("## {name}"));
        lines.extend(log.end(&rig));
    }
    let now = lines.join("\n") + "\n";
    check_recorded(&now, GESTURES, GESTURES_PATH, false);
}

/// The wire being drawn, half way to `to`: its line and where it sits
/// among the frame's shapes, and where the first box is.
fn drawing_wire(from: Pos2, to: Pos2) -> (String, usize, usize) {
    let mut rig = Rig::new();
    rig.frame(vec![Event::PointerMoved(from)]);
    rig.frame(vec![button(from, PointerButton::Primary, true)]);
    let first = from + (to - from).normalized() * FIRST_STEP;
    rig.frame(vec![Event::PointerMoved(first)]);
    let (shapes, _) = rig.frame(vec![Event::PointerMoved(to)]);
    let lines: Vec<String> = shapes.iter().map(describe).collect();
    let wire = lines
        .iter()
        .position(|l| l.starts_with("bezier") && l.contains("stroke 2.00"))
        .expect("the wire being drawn");
    let first_box = lines
        .iter()
        .position(|l| l.starts_with("rect (300.0,40.0)"))
        .expect("the layer's box");
    (lines[wire].clone(), wire, first_box)
}

/// The wire being drawn is painted under the boxes, orange, and red only
/// over an input it can't drive (NE-08); over an output it stays orange
/// (D2).
#[test]
fn the_wire_being_drawn_is_under_the_boxes_and_red_only_over_a_misfit() {
    let orange = format!("{:?}", crate::theme::orange());
    let red = format!("{:?}", crate::theme::error());
    let fits = drawing_wire(output(0., 0.), input(260., 200., 1));
    assert!(fits.1 < fits.2, "under the boxes: {fits:?}");
    assert!(fits.0.contains(&orange), "{fits:?}");
    let misfit = drawing_wire(output(0., 120.), input(260., 200., 1));
    assert!(misfit.0.contains(&red), "{misfit:?}");
    let on_output = drawing_wire(output(0., 0.), output(0., 120.));
    assert!(on_output.0.contains(&orange), "{on_output:?}");
}

/// A box above another covers the lower box's value cells, as it covers
/// the lower box's own text: each box's cells are drawn with that box,
/// not after every box (the board's paint order before the move).
#[test]
fn a_box_above_covers_the_value_cells_below() {
    // The mixing node, drawn after its layer, moved onto the layer's
    // value cells (page x 410-449 on screen, rows from y 85).
    let mix_at = vec2(300., 60.);
    let mut rig = Rig::with(&[("mix:4", [f64::from(mix_at.x), f64::from(mix_at.y)])]);
    rig.frame(vec![]);
    let (shapes, _) = rig.frame(vec![]);
    let rect_at = |s: &Shape, min: Pos2| match s {
        Shape::Rect(r) => (r.rect.min - min).length() < 0.05 && r.fill.a() > 0,
        _ => false,
    };
    let upper_top_left = (PAN + mix_at).to_pos2();
    let upper = shapes
        .iter()
        .position(|s| rect_at(s, upper_top_left))
        .expect("the mixing node's fill");
    let cell_left = pos2(410., 84.9);
    let cell = shapes
        .iter()
        .position(|s| rect_at(s, cell_left))
        .expect("the layer's first value cell");
    assert!(
        cell < upper,
        "the layer's value cell (shape {cell}) is drawn after the box above it (shape {upper})"
    );
}

/// NG-201: a box taken off the page draws no wire; the box left behind
/// shows a stub named after it, and double-clicking that stub puts it back.
#[test]
fn ng201_a_box_off_the_page_leaves_a_stub() {
    use operandi_core::node_view_board::{Board, Link, NodeBox, Role};
    let shown = NodeBox {
        name: "layer:4".into(),
        title: "Base Material".into(),
        role: Role::Layer(4),
        inputs: Vec::new(),
        outputs: vec!["out".into()],
        output_type: None,
        locked: false,
        dimmed: false,
        hidden: false,
        at: None,
    };
    let board = Board {
        boxes: vec![shown],
        links: vec![Link {
            from: "Noise".into(),
            output: "out".into(),
            to: "layer:4".into(),
            input: "diffuse_color".into(),
            locked: false,
        }],
    };
    let (wires, stubs) = crate::nodes::node_board_canvas::board_wires(&board);
    assert!(wires.is_empty());
    assert_eq!(stubs.len(), 1);
    assert_eq!(stubs[0].id, "Noise");
}

/// #1412: a kit node's output starts wires like a free node's; a layer
/// that stacks refuses, as before.
#[test]
fn a_kit_nodes_output_starts_a_wire() {
    use crate::node_canvas::model::PortDrag;
    use crate::nodes::node_board_canvas::output_port;
    use operandi_core::node_view_board::{Board, NodeBox, Role};
    let mut kit_node = NodeBox {
        name: "layer:7".into(),
        title: "Checker".into(),
        role: Role::Layer(7),
        inputs: Vec::new(),
        outputs: vec!["out".into()],
        output_type: Some("matkit.texture".into()),
        locked: false,
        dimmed: false,
        hidden: false,
        at: None,
    };
    assert_eq!(
        output_port(&Board::default(), &kit_node, 0, "out").drag,
        PortDrag::StartWire
    );
    kit_node.output_type = None;
    assert!(matches!(
        output_port(&Board::default(), &kit_node, 0, "out").drag,
        PortDrag::Refuse(_)
    ));
}

/// Plan 3.5 (NG-90b, NG-92, NG-110, NG-111, NG-131): the board's boxes
/// are cards with their family's stripe, its typed rows show their
/// MaterialX type's icon, a row that takes no wires keeps a plain dot,
/// and wires take their type's colour (a locked one stays grey).
#[test]
fn ng90b_the_board_shows_family_stripes_type_icons_and_type_coloured_wires() {
    use crate::node_canvas::model::{DotShape, Side};
    use crate::node_canvas::port_icons::{ORANGE, PortGlyph};
    use crate::nodes::node_board_canvas::board_model;
    let (tree, group) = scene(&[]);
    let board = tree.board(group).unwrap();
    let m = board_model(&board, None);
    let boxed = |name: &str| m.boxes.iter().find(|b| b.id.0 == name).unwrap();
    // The Noise node gives a color3: its output shows the colour icon.
    let noise = boxed("Noise");
    let out = noise.ports.iter().find(|p| p.side == Side::Output).unwrap();
    assert_eq!(out.shape, DotShape::Icon(PortGlyph::Color { alpha: false }));
    // A free node, a layer, its mixing node and the output: four stripes.
    let stripes: Vec<_> = ["Noise".to_owned(), layer_name(MATERIAL), mix_name(MATERIAL)]
        .iter()
        .map(|n| boxed(n).look.strip.expect("a family stripe"))
        .collect();
    assert_ne!(stripes[0], stripes[1]);
    assert_ne!(stripes[1], stripes[2]);
    // No stripe is the accent orange (NG-101).
    assert!(stripes.iter().all(|s| *s != crate::theme::orange()));
    // The layer's typed rows show icons; the mixing node's rows take no
    // wires and keep a plain dot.
    let layer = boxed(&layer_name(MATERIAL));
    assert!(
        layer
            .ports
            .iter()
            .any(|p| p.side == Side::Input && matches!(p.shape, DotShape::Icon(_)))
    );
    let mix = boxed(&mix_name(MATERIAL));
    assert!(
        mix.ports
            .iter()
            .filter(|p| p.side == Side::Input)
            .all(|p| p.shape == DotShape::Circle)
    );
    // Noise → the layer: a value wire, orange.
    let wire = m.wires.iter().find(|w| w.from.node.0 == "Noise").unwrap();
    assert_eq!(wire.colour, ORANGE);
}

/// Plan 3.3 (NG-121, NG-29): a split port's parts are rows of their own,
/// indented under it; a split output's parts sit under the inputs and
/// start wires of a number type; a wire from one becomes a part wire.
#[test]
fn ng121_split_ports_show_part_rows_and_wire_from_a_part() {
    use crate::node_canvas::events::WireDrop;
    use crate::node_canvas::model::{PortDrag, PortRef, Side};
    let (mut tree, group) = scene(&[]);
    for port in ["Noise.out", "Multiply.in2"] {
        tree.edit_nodes(
            group,
            NodeEdit::SetSplit {
                port: port.into(),
                split: true,
            },
        )
        .unwrap();
    }
    // The scene's whole wire from Noise would block its parts (NG-29a).
    let whole = Target::Layer {
        layer: MATERIAL,
        channel: "diffuse_color".into(),
    };
    tree.edit_nodes(group, NodeEdit::Disconnect(whole)).unwrap();
    let board = tree.page_board(group).unwrap();
    let model = crate::nodes::node_board_canvas::board_model(&board, None);
    let noise = model.boxes.iter().find(|b| b.id.0 == "Noise").unwrap();
    let noise_box = board.get("Noise").unwrap();
    let inputs = noise_box.inputs.len();
    let g = noise.port("out.g", Side::Output).unwrap();
    assert_eq!(g.label.as_deref(), Some("g"));
    assert_eq!(g.drag, PortDrag::StartWire);
    // Under the inputs: rows inputs, inputs + 1, inputs + 2.
    assert_eq!(g.y, crate::nodes::node_board_canvas::row_y(inputs + 1));
    assert_eq!(
        noise.rect[3],
        crate::nodes::node_board_canvas::box_height(noise_box)
    );
    let multiply = model.boxes.iter().find(|b| b.id.0 == "Multiply").unwrap();
    let in2 = multiply.port("in2", Side::Input).unwrap();
    assert!(
        in2.label.as_deref().unwrap().starts_with('▾'),
        "{:?}",
        in2.label
    );
    let part = multiply.port("in2.r", Side::Input).unwrap();
    assert_eq!(part.label.as_deref(), Some("    r"));
    // A part output fits a part input; the drop names both parts.
    let from = PortRef::new("Noise", "out.g", Side::Output);
    let to = PortRef::new("Multiply", "in2.r", Side::Input);
    assert!(crate::nodes::node_board_canvas::accepts(
        &board, &tree, group, &from, &to
    ));
    let action = crate::nodes::node_board_canvas::wire_action(
        &board,
        &from,
        None,
        &WireDrop::Compatible { to },
    );
    let Some(BoardAction::Edit(edit)) = action else {
        panic!("no edit");
    };
    assert_eq!(
        edit,
        NodeEdit::Connect {
            from: "Noise".into(),
            output: "out.g".into(),
            to: Target::Free {
                node: "Multiply".into(),
                input: "in2.r".into(),
            },
        }
    );
}

/// NG-124: after a split, rows slide from where they were; new part rows
/// come out of their port's row; it ends within the slide time. NG-122:
/// a port shown whole whose wires all drive parts starts a new wire.
#[test]
fn ng124_split_rows_slide_and_ng122_a_whole_port_with_parts_starts_a_wire() {
    use crate::node_canvas::model::{PortDrag, Side};
    use crate::nodes::node_board_canvas::{Slide, board_model};
    let (mut tree, group) = scene(&[]);
    let before = board_model(&tree.page_board(group).unwrap(), None);
    let header = |m: &crate::node_canvas::model::CanvasModel, port: &str| {
        let b = m.boxes.iter().find(|b| b.id.0 == "Multiply").unwrap();
        (b.port(port, Side::Input).map(|p| p.y), b.rect[3])
    };
    let (in2_y, h0) = header(&before, "in2");
    tree.edit_nodes(
        group,
        NodeEdit::SetSplit {
            port: "Multiply.in2".into(),
            split: true,
        },
    )
    .unwrap();
    let after = board_model(&tree.page_board(group).unwrap(), None);
    let (r_end, h1) = header(&after, "in2.b");
    let slide = Slide::start(&before, 10.);
    let mut mid = after.clone();
    assert!(slide.apply(&mut mid, 10.06));
    let (r_mid, h_mid) = header(&mid, "in2.b");
    let (start, end, now) = (in2_y.unwrap(), r_end.unwrap(), r_mid.unwrap());
    assert!(start < now && now < end, "{start} < {now} < {end}");
    assert!(h0 < h_mid && h_mid < h1);
    let mut done = after.clone();
    assert!(!slide.apply(&mut done, 10.2));
    // Joined again with a part wired: the port's row starts a new wire.
    tree.edit_nodes(
        group,
        NodeEdit::Connect {
            from: "Constant".into(),
            output: "out".into(),
            to: Target::Free {
                node: "Multiply".into(),
                input: "in2.g".into(),
            },
        },
    )
    .unwrap();
    tree.edit_nodes(
        group,
        NodeEdit::SetSplit {
            port: "Multiply.in2".into(),
            split: false,
        },
    )
    .unwrap();
    let joined = board_model(&tree.page_board(group).unwrap(), None);
    let b = joined.boxes.iter().find(|b| b.id.0 == "Multiply").unwrap();
    assert!(b.port("in2.g", Side::Input).is_none());
    assert_eq!(
        b.port("in2", Side::Input).unwrap().drag,
        PortDrag::StartWire
    );
    // Cutting the wire gathered on the whole row cuts the part's (NG-184).
    let board = tree.page_board(group).unwrap();
    let gathered = board
        .links
        .iter()
        .find(|l| l.to == "Multiply" && l.input == "in2");
    let action =
        crate::nodes::node_board_canvas::cut_action(&board, &tree, group, &[gathered.unwrap()]);
    let Some(BoardAction::Edit(edit)) = action else {
        panic!("no edit");
    };
    assert_eq!(
        edit,
        NodeEdit::Disconnect(Target::Free {
            node: "Multiply".into(),
            input: "in2.g".into(),
        })
    );
}

/// NG-29a, NG-123: under a whole wire a port's parts are faded and refuse
/// wires with the reason, on the input's side and on the output's.
#[test]
fn ng29a_parts_under_a_whole_wire_are_faded_and_refuse() {
    use crate::node_canvas::events::WireDrop;
    use crate::node_canvas::model::{PortDrag, PortRef, Side};
    use crate::nodes::node_board_canvas::{accepts, board_model, wire_action};
    let (mut tree, group) = scene(&[]);
    for port in ["Noise.out", "Multiply.in2"] {
        let edit = NodeEdit::SetSplit {
            port: port.into(),
            split: true,
        };
        tree.edit_nodes(group, edit).unwrap();
    }
    let whole = Target::Free {
        node: "Multiply".into(),
        input: "in2".into(),
    };
    let dots = |tree: &ShaderTree| {
        let model = board_model(&tree.page_board(group).unwrap(), None);
        let port = |node: &str, name: &str, side| {
            let b = model.boxes.iter().find(|b| b.id.0 == node).unwrap();
            b.port(name, side).unwrap().clone()
        };
        (
            port("Noise", "out.g", Side::Output),
            port("Multiply", "in2.r", Side::Input),
        )
    };
    // Cut every whole wire at these two ports first.
    let links = tree.page_board(group).unwrap().links;
    for l in links.iter().filter(|l| !l.locked && l.from == "Noise") {
        let to = tree.page_board(group).unwrap();
        let to = to.get(&l.to).unwrap().input(&l.input).unwrap();
        let edit = NodeEdit::Disconnect(to.target.clone().unwrap());
        tree.edit_nodes(group, edit).unwrap();
    }
    if links
        .iter()
        .any(|l| l.to == "Multiply" && l.input == "in2" && l.from != "Noise")
    {
        tree.edit_nodes(group, NodeEdit::Disconnect(whole.clone()))
            .unwrap();
    }
    let (free_out, free_in) = dots(&tree);
    assert_eq!(free_out.drag, PortDrag::StartWire);
    assert_eq!(free_in.drag, PortDrag::StartWire);
    let connect = NodeEdit::Connect {
        from: "Noise".into(),
        output: "out".into(),
        to: whole,
    };
    tree.edit_nodes(group, connect).unwrap();
    let (out, input) = dots(&tree);
    for (now, before) in [(&out, &free_out), (&input, &free_in)] {
        assert!(
            matches!(&now.drag, PortDrag::Refuse(why) if why.contains("whole wire on that side")),
            "{:?}",
            now.drag
        );
        assert_ne!(now.colour, before.colour);
        assert!(!now.drops_ignored);
    }
    // A wire let go on a blocked part is refused with the same reason.
    let board = tree.page_board(group).unwrap();
    let from = PortRef::new("Noise", "out", Side::Output);
    let to = PortRef::new("Multiply", "in2.r", Side::Input);
    assert!(!accepts(&board, &tree, group, &from, &to));
    let action = wire_action(&board, &from, None, &WireDrop::Incompatible { to });
    assert!(
        matches!(&action, Some(BoardAction::Refused(why)) if why.contains("whole wire on that side")),
        "unexpected action"
    );
}
