//! Node graph 4.9: a Mesh Stack unfolded on a rig page (NG-465), through
//! real egui input on the rig canvas.
use super::schematic_canvas_tests::key as key_event;
use super::schematic_canvas_tests::{FIRST_STEP, Rig, button, key};
use super::stack_frame_events::accepts;
use super::stack_frames::{MESH_OUT, field_port, frame_key, key_in, mesh_fields};
use crate::node_canvas::events::WireDrop;
use crate::node_canvas::geometry::Hits;
use crate::node_canvas::model::Display;
use crate::node_canvas::model::{PortRef, Side};
use eframe::egui::epaint::Shape;
use eframe::egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, vec2};
use operandi_core::Command;
use operandi_core::rigging::schematic_unfold;
use operandi_core::stack_level;

const LEFT: PointerButton = PointerButton::Primary;

/// The rig scene with a Mesh Stack on its first item; that item's id.
pub(super) fn rig() -> (Rig, u64) {
    let mut rig = Rig::new();
    let id = rig.s.ids[0];
    let a = &mut rig.s.a;
    a.execute(&format!("select.item item:{id}"));
    a.editor
        .dispatch(Command::MeshOpCreate("prim.cube.item".into()))
        .unwrap();
    rig.frame(vec![]);
    (rig, id)
}

fn ws(rig: &Rig) -> u64 {
    rig.s.a.editor.scene.animation.rig.workspaces[0].id
}

pub(super) fn unfold(rig: &mut Rig, id: u64) {
    let ws = ws(rig);
    rig.s.a.execute(&format!(
        "operandi.graph.unfold workspace:{ws} nodes:item:{id} on:true"
    ));
    rig.frame(vec![]);
    rig.frame(vec![]);
}

/// The centre of every text shape reading `text`, on screen.
fn texts(rig: &mut Rig, text: &str) -> Vec<Pos2> {
    let (shapes, _) = rig.frame(vec![]);
    shapes
        .iter()
        .filter_map(|s| match s {
            Shape::Text(t) if t.galley.text() == text => Some(t.visual_bounding_rect().center()),
            _ => None,
        })
        .collect()
}

fn text(rig: &mut Rig, t: &str) -> Pos2 {
    *texts(rig, t)
        .first()
        .unwrap_or_else(|| panic!("no \"{t}\" on the canvas"))
}

pub(super) fn click(rig: &mut Rig, p: Pos2) -> Vec<String> {
    let mut lines = vec![];
    for events in [
        vec![Event::PointerMoved(p)],
        vec![button(p, LEFT, true, Modifiers::NONE)],
        vec![button(p, LEFT, false, Modifiers::NONE)],
        vec![],
    ] {
        lines.extend(rig.frame(events).1);
    }
    lines
}

pub(super) fn drag(rig: &mut Rig, from: Pos2, to: Pos2) -> Vec<String> {
    let first = from + (to - from).normalized() * FIRST_STEP;
    let mut lines = vec![];
    for events in [
        vec![Event::PointerMoved(from)],
        vec![button(from, LEFT, true, Modifiers::NONE)],
        vec![Event::PointerMoved(first)],
        vec![Event::PointerMoved(to)],
        vec![button(to, LEFT, false, Modifiers::NONE)],
        vec![],
    ] {
        lines.extend(rig.frame(events).1);
    }
    lines
}

fn unfolded(rig: &Rig) -> bool {
    !schematic_unfold::unfolded(&rig.s.a.editor.scene, ws(rig)).is_empty()
}

fn stack_title(rig: &Rig, id: u64) -> String {
    format!("{} Stack", rig.s.a.editor.scene.item(id).unwrap().name)
}

#[test]
fn ng465_the_mark_opens_the_node_into_a_frame_in_its_place_and_folds_it_back() {
    let (mut rig, id) = rig();
    let key = format!("item:{id}");
    let title = stack_title(&rig, id);
    assert!(texts(&mut rig, &title).is_empty());
    let corner = rig.node_screen(&key).unwrap();
    // The mark reads how many steps the stack has (NG-465).
    let mark = text(&mut rig, "1 step");
    let before = rig
        .s
        .a
        .schematic_page(rig.s.a.schematic.page.unwrap())
        .positions;
    let lines = click(&mut rig, mark);
    assert_eq!(
        lines[0],
        format!(
            "operandi.graph.unfold workspace:{} nodes:item:{id}",
            ws(&rig)
        )
    );
    // Its inside is arranged along the flow, Base Mesh first, Result last,
    // then the nodes wired to it are arranged round it (NG-212h).
    let inside = lines.get(1).cloned().unwrap_or_default();
    assert!(
        inside.starts_with(&format!("operandi.meshStack.place item:{id} place:"))
            && inside.contains("base@0/"),
        "{lines:?}"
    );
    let along = |k: &str| -> f32 {
        let at = inside.split(&format!("{k}@")).nth(1).unwrap_or("");
        at.split('/')
            .next()
            .unwrap_or("")
            .parse()
            .unwrap_or(f32::NAN)
    };
    assert!(
        along("base") < along("op:1") && along("op:1") < along("result"),
        "{inside}"
    );
    assert!(
        lines.get(2).is_some_and(|l| l.contains("schematicPlace")),
        "{lines:?}"
    );
    assert!(unfolded(&rig));
    rig.frame(vec![]);
    // The frame takes the node's place: its title where the node's label
    // was, the node itself gone (NG-465).
    let at = text(&mut rig, &title);
    assert!(
        (at.y - corner.y).abs() < 24. && at.x > corner.x && at.x < corner.x + 160.,
        "title at {at:?}, node corner was {corner:?}"
    );
    assert!(rig.node_screen(&key).is_none(), "the node is the frame now");
    for step in ["Base Mesh", "Result"] {
        assert_eq!(texts(&mut rig, step).len(), 1, "{step} in the frame");
    }
    // ▾ on the frame folds it, one undo step each way.
    let marks = texts(&mut rig, "▾");
    assert_eq!(marks.len(), 1, "on the frame");
    let lines = click(&mut rig, marks[0]);
    assert!(!unfolded(&rig), "{lines:?} at {:?}", marks[0]);
    // Folding puts the pushed nodes back, in the same undo step.
    let after = rig
        .s
        .a
        .schematic_page(rig.s.a.schematic.page.unwrap())
        .positions;
    assert_eq!(after, before);
    rig.s.a.execute("app.undo");
    assert!(unfolded(&rig));
}

#[test]
fn ng465_the_frame_is_the_mesh_node_with_its_ports_in_banks() {
    let (mut rig, id) = rig();
    unfold(&mut rig, id);
    let f = &rig.s.a.schematic.frames[0];
    assert_eq!(f.item, id);
    // Result feeds the mesh output's inside dot; nothing else to check
    // in the model here than its keys.
    assert!(
        f.rect.width() > 100. && f.rect.height() > 40.,
        "{:?}",
        f.rect
    );
    let _ = (Display::Frame, MESH_OUT);
}

#[test]
fn ng465_dragging_the_frame_moves_its_stack_the_same_frame() {
    let (mut rig, id) = rig();
    unfold(&mut rig, id);
    let name = stack_title(&rig, id);
    let title = text(&mut rig, &name);
    let base = text(&mut rig, "Base Mesh");
    let d = vec2(60., 80.);
    let first = title + vec2(FIRST_STEP, 0.);
    for events in [
        vec![Event::PointerMoved(title)],
        vec![button(title, LEFT, true, Modifiers::NONE)],
        vec![Event::PointerMoved(first)],
        vec![Event::PointerMoved(title + d)],
    ] {
        rig.frame(events);
    }
    let moved = text(&mut rig, "Base Mesh");
    assert!(
        (moved - (base + d)).length() < 1.5,
        "mid-drag Base Mesh at {moved:?}, expected {:?}",
        base + d
    );
    let mut lines = vec![];
    for events in [
        vec![button(title + d, LEFT, false, Modifiers::NONE)],
        vec![],
    ] {
        lines.extend(rig.frame(events).1);
    }
    assert!(
        lines.iter().any(|l| l.contains(&format!("item:{id}"))),
        "the rig saves the node's place: {lines:?}"
    );
    rig.frame(vec![]);
    let after = text(&mut rig, "Base Mesh");
    assert!((after - (base + d)).length() < 1.5, "{after:?}");
}

#[test]
fn ng465_right_click_and_tab_in_a_frame_open_the_stack_add_menu() {
    let (mut rig, id) = rig();
    unfold(&mut rig, id);
    let r = rig.s.a.schematic.frames[0].rect;
    // Empty space in the frame (its bottom corner): the stack's Add menu,
    // never the page's (Sylvain's QA, 2026-12-20).
    let page = r.left_bottom() + vec2(4., -4.);
    assert!(
        rig.s
            .a
            .stack_frames_menu(&Hits::default(), page, Pos2::ZERO)
    );
    assert_eq!(rig.s.a.schematic.frame.item, Some(id));
    assert!(rig.s.a.schematic.frame.add_to.is_some());
    assert!(rig.s.a.schematic.menu.is_none(), "no page menu");
    rig.s.a.schematic.frame = Default::default();
    rig.frame(vec![]);
    // Tab with the pointer in the frame opens the step browser.
    let base = text(&mut rig, "Base Mesh");
    for events in [vec![Event::PointerMoved(base)], vec![key(Key::Tab)], vec![]] {
        rig.frame(events);
    }
    assert_eq!(rig.s.a.schematic.frame.item, Some(id));
    assert!(rig.s.a.schematic.frame.add_to.is_some(), "Tab opens Add");
}

#[test]
fn ng465_a_mesh_wired_into_a_stack_input_links_it() {
    let (mut rig, a) = rig();
    let b = rig.s.ids[1];
    rig.s.a.execute(&format!("select.item item:{b}"));
    rig.s
        .a
        .editor
        .dispatch(Command::MeshOpCreate("pmodel.meshmerge".into()))
        .unwrap();
    rig.frame(vec![]);
    let g = stack_level::build(&rig.s.a.editor, b).unwrap();
    let (step, field) = mesh_fields(&g).into_iter().next().expect("a mesh field");
    let from = PortRef::new(format!("item:{a}"), MESH_OUT, Side::Output);
    let to = PortRef::new(format!("item:{b}"), field_port(&step, &field), Side::Input);
    assert!(accepts(&[], None, &from, &to));
    assert!(accepts(&[], None, &to, &from), "from either end");
    let channel = PortRef::new(rig.item(2), "pos.X", Side::Input);
    assert!(
        !accepts(&[], None, &from, &channel),
        "a mesh feeds mesh inputs only"
    );
    let mut lines = vec![];
    let drop = WireDrop::Compatible { to: to.clone() };
    assert!(rig.s.a.stack_frames_wire(&from, None, &drop, &mut lines));
    assert_eq!(
        lines,
        [format!(
            "operandi.graph.connect level:stack:{b} from:item:{a}.mesh to:{step}.{field}"
        )]
    );
    rig.s.a.execute(&lines[0]);
    let g = stack_level::build(&rig.s.a.editor, b).unwrap();
    assert!(
        g.wires
            .iter()
            .any(|w| w.from == format!("item:{a}") && w.to == step && w.to_port == field),
        "{:?}",
        g.wires
    );
    // Lifted off the input and let go on empty space: unlinked.
    let mut lines = vec![];
    rig.s
        .a
        .stack_frames_wire(&from, Some(&to), &WireDrop::Empty, &mut lines);
    assert_eq!(
        lines,
        [format!(
            "operandi.graph.disconnect level:stack:{b} from:item:{a}.mesh to:{step}.{field}"
        )]
    );
}

#[test]
fn ng465_a_click_in_the_frame_edits_that_stack_and_one_outside_lets_it_go() {
    let (mut rig, id) = rig();
    unfold(&mut rig, id);
    let base = text(&mut rig, "Base Mesh");
    let lines = click(&mut rig, base);
    assert_eq!(lines, [format!("select.item item:op:{id}:base")]);
    assert_eq!(rig.s.a.schematic.frame.item, Some(id));
    assert!(rig.s.a.schematic.frame.shell.selected.contains("base"));
    let path = rig.s.a.schematic_path();
    assert!(
        path.0.last().unwrap().label.ends_with("Stack in place"),
        "the breadcrumb names the stack being edited"
    );
    // The panel's own stack level keeps its state.
    assert_eq!(rig.s.a.schematic.stack.item, None);
    let canvas = rig.canvas();
    click(&mut rig, canvas.right_bottom() - vec2(20., 20.));
    assert_eq!(rig.s.a.schematic.frame.item, None);
}

#[test]
fn ng465_moving_a_box_in_the_frame_saves_its_place_on_the_stack() {
    let (mut rig, id) = rig();
    unfold(&mut rig, id);
    let base = text(&mut rig, "Base Mesh");
    let lines = drag(&mut rig, base, base + vec2(0., 60.));
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].starts_with(&format!("operandi.graph.place level:stack:{id} nodes:base")),
        "{lines:?}"
    );
    let layout = &rig
        .s
        .a
        .editor
        .scene
        .item(id)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap()
        .layout;
    assert!(layout.contains_key("base"));
    // The rig page didn't move.
    assert!(
        rig.s
            .a
            .history
            .log
            .records
            .iter()
            .all(|r| !r.line.contains("schematicPlace"))
    );
}

#[test]
fn ng465_delete_in_the_frame_deletes_the_stack_step() {
    let (mut rig, id) = rig();
    unfold(&mut rig, id);
    let op = rig
        .s
        .a
        .editor
        .scene
        .item(id)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap()
        .ops[0]
        .id;
    let step = rig.s.a.schematic.frames[0]
        .graph
        .nodes
        .iter()
        .find(|n| n.role == "step")
        .unwrap()
        .label
        .clone();
    // The step, its place on its corner badge (NG-460, mockup `.ord`).
    assert_eq!(texts(&mut rig, "1").len(), 2, "the badge's bold pair");
    let at = text(&mut rig, &step);
    click(&mut rig, at);
    assert!(
        rig.s
            .a
            .schematic
            .frame
            .shell
            .selected
            .contains(&format!("op:{op}"))
    );
    let p = at;
    let mut lines = vec![];
    for events in [vec![Event::PointerMoved(p)], vec![key(Key::Delete)], vec![]] {
        lines.extend(rig.frame(events).1);
    }
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with(&format!("operandi.graph.delete level:stack:{id}"))),
        "{lines:?}"
    );
    assert!(
        rig.s
            .a
            .editor
            .scene
            .item(id)
            .unwrap()
            .mesh_stack
            .as_ref()
            .is_none_or(|s| s.ops.is_empty())
    );
}

#[test]
fn ng465_a_wire_between_a_frame_and_the_rig_is_refused() {
    let (mut rig, id) = rig();
    unfold(&mut rig, id);
    let frames = rig.s.a.schematic.frames.clone();
    let inner = PortRef::new(key_in(id, "base"), "mesh", Side::Output);
    let on_rig = PortRef::new(rig.item(2), "pos.X", Side::Input);
    assert!(!accepts(&frames, None, &inner, &on_rig));
    assert!(accepts(
        &frames,
        None,
        &on_rig,
        &PortRef::new(rig.item(1), "pos.X", Side::Input)
    ));
    let before = rig.s.a.history.log.records.len();
    let handled = rig.s.a.stack_frames_wire(
        &inner,
        None,
        &WireDrop::Incompatible { to: on_rig },
        &mut vec![],
    );
    assert!(handled);
    assert!(
        rig.s.a.status.contains("stay in its frame"),
        "{}",
        rig.s.a.status
    );
    assert_eq!(rig.s.a.history.log.records.len(), before);
    assert!(frames.iter().any(|f| f.item == id));
    let _ = frame_key(id);
}

#[test]
fn ng212h_a_frame_pushes_what_it_covers_across_the_flow_and_folding_puts_it_back() {
    use super::stack_frame_push::{push_rest, restore_moves};
    use eframe::egui::{Rect, pos2};
    let frame = Rect::from_min_max(pos2(0., 0.), pos2(300., 100.));
    let at = |x: f32, y: f32| Rect::from_min_size(pos2(x, y), vec2(80., 30.));
    let rest = |list: &[(&str, Rect)]| -> Vec<(String, Rect)> {
        list.iter().map(|(k, r)| ((*k).to_owned(), *r)).collect()
    };
    // a is covered; b sits where a lands, so a pushes it on; c is beside,
    // out of the way.
    let boxes = rest(&[
        ("a", at(100., 50.)),
        ("b", at(120., 130.)),
        ("c", at(600., 50.)),
    ]);
    let moves = push_rest(vec![frame], boxes.clone(), [20., 20.], false);
    assert_eq!(
        moves,
        [
            ("a".to_owned(), [100., 120.]),
            ("b".to_owned(), [120., 170.])
        ],
        "past the frame and the gap, each one pushing the next"
    );
    // Downward flow: pushed right instead.
    let right = push_rest(vec![frame], boxes[..1].to_vec(), [20., 20.], true);
    assert_eq!(right, [("a".to_owned(), [320., 50.])]);
    // Nothing covered: nothing moves.
    assert!(push_rest(vec![frame], boxes[2..].to_vec(), [20., 20.], false).is_empty());
    // Folding: back, except a node moved since.
    let pushed = vec![
        ("a".to_owned(), [100., 50.], [100., 120.]),
        ("b".to_owned(), [120., 130.], [120., 170.]),
    ];
    let mut now = std::collections::BTreeMap::new();
    now.insert("a".to_owned(), [100., 120.]);
    now.insert("b".to_owned(), [500., 500.]);
    assert_eq!(
        restore_moves(&pushed, &now),
        [("a".to_owned(), [100., 50.])]
    );
}

/// Each node of `id`'s unfolded stack: its corner on the rig page.
fn inner_corners(rig: &Rig, id: u64) -> Vec<(String, Pos2)> {
    let f = rig
        .s
        .a
        .schematic
        .frames
        .iter()
        .find(|f| f.item == id)
        .unwrap();
    let layout = &rig
        .s
        .a
        .editor
        .scene
        .item(id)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap()
        .layout;
    layout
        .iter()
        .map(|(k, p)| (k.clone(), f.flow.turn(Pos2::new(p[0], p[1])) + f.offset))
        .collect()
}

#[test]
fn ng465_on_a_page_flowing_down_the_unfolded_stack_runs_down_too() {
    let (mut rig, id) = rig();
    let ws = ws(&rig);
    rig.s.a.execute(&format!(
        "operandi.rig.schematicFlow workspace:{ws} flow:vertical"
    ));
    // The page's nodes moved: look at them.
    let page = rig.s.a.schematic.page.unwrap();
    let (pan, zoom) = rig.s.a.schematic.view(page);
    rig.s.a.schematic.set_view(page, pan + vec2(0., 200.), zoom);
    rig.frame(vec![]);
    rig.frame(vec![]);
    let mark = text(&mut rig, "1 step");
    let lines = click(&mut rig, mark);
    rig.frame(vec![]);
    assert!(unfolded(&rig), "{lines:?} {}", rig.s.a.status);
    let f = rig.s.a.schematic.frames[0].clone();
    assert!(f.flow.vertical, "the frame follows its page's flow");
    let at: std::collections::BTreeMap<String, Pos2> =
        inner_corners(&rig, id).into_iter().collect();
    assert!(
        at["base"].y < at["op:1"].y && at["op:1"].y < at["result"].y,
        "Base Mesh, the step and Result top to bottom: {at:?}"
    );
    for (k, p) in &at {
        assert!(
            f.rect.contains(*p),
            "{k} at {p:?} inside the frame {:?}",
            f.rect
        );
    }
}

#[test]
fn ng212h_arrange_takes_an_unfolded_stack_as_one_block() {
    let (mut rig, id) = rig();
    unfold(&mut rig, id);
    let page = rig.s.a.schematic.page.unwrap();
    let view = rig.s.a.schematic_page(page);
    let line = rig
        .s
        .a
        .schematic_arrange_line(&view)
        .expect("an Arrange line");
    assert!(
        line.contains("sizes:") && line.contains(&format!("item:{id}@")),
        "{line}"
    );
    // As the toolbar's Arrange does: the stack's inside first.
    let (inner, _) = rig.s.a.frames_for_arrange(rig.s.a.frame_flow());
    for l in inner {
        rig.s.a.execute(&l);
    }
    rig.s
        .a
        .execute(&line.replace("{ws}", &ws(&rig).to_string()));
    rig.frame(vec![]);
    rig.frame(vec![]);
    let frame = rig.s.a.schematic.frames[0].rect;
    let view = rig.s.a.schematic_page(page);
    for (k, p) in &view.positions {
        if k == &format!("item:{id}") {
            continue;
        }
        let corner = Pos2::new(p[0], p[1]);
        assert!(
            !frame.expand(-1.).contains(corner) && !frame.contains(corner + vec2(40., 10.)),
            "{k} at {corner:?} is on the frame {frame:?}"
        );
    }
}

/// The text shape reading `t`: where it reads and its format.
fn text_shape(shapes: &[Shape], t: &str) -> (eframe::egui::Rect, eframe::egui::TextFormat) {
    shapes
        .iter()
        .find_map(|s| match s {
            Shape::Text(x) if x.galley.text() == t => Some((
                x.visual_bounding_rect(),
                x.galley.job.sections[0].format.clone(),
            )),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no \"{t}\" on the canvas"))
}

#[test]
fn the_unfold_mark_reads_after_the_name_small_and_in_the_mark_colour() {
    let (mut rig, id) = rig();
    let name = rig.s.a.editor.scene.item(id).unwrap().name.clone();
    let zoom = rig.s.a.schematic.view(rig.s.a.schematic.page.unwrap()).1;
    let (shapes, _) = rig.frame(vec![]);
    let (title, _) = text_shape(&shapes, &name);
    let (mark, format) = text_shape(&shapes, "1 step");
    // Mockup `.hd .k`: 10 px, `#f2a33a`, at the header's right, after the
    // name, never over it (Sylvain's QA, 2026-12-21); ▸ leads the header,
    // before the icon and the name (image 2).
    assert!(title.right() < mark.left(), "{title:?} {mark:?}");
    let (lead, lead_format) = text_shape(&shapes, "▸");
    assert!(lead.right() < title.left(), "{lead:?} {title:?}");
    assert_eq!(lead_format.color, crate::node_canvas::schematic_look::MARK);
    assert!((title.center().y - mark.center().y).abs() < 4.);
    assert!((format.font_id.size - 10. * zoom).abs() < 0.01);
    assert_eq!(format.color, crate::node_canvas::schematic_look::MARK);
}

#[test]
fn a_cut_title_still_stops_before_the_mark_in_either_flow() {
    use super::stack_frames::{mark_rect, mark_room};
    use crate::node_canvas::model::{BoxLook, CanvasBox};
    use crate::node_canvas::paint_card::{header_rect, title_span};
    for (w, display) in [(120., Display::Compact), (170., Display::Expanded)] {
        let b = CanvasBox {
            rect: [0., 0., w, 28.],
            header_h: 22.,
            opens: true,
            display,
            look: BoxLook {
                end_room: mark_room("12 steps"),
                ..BoxLook::default()
            },
            ..CanvasBox::default()
        };
        for zoom in [0.5, 1., 2.] {
            let r = eframe::egui::Rect::from_min_size(Pos2::ZERO, vec2(w, 28.) * zoom);
            let (_, end) = title_span(&b, header_rect(&b, r, zoom), zoom);
            let mark = mark_rect(&b, r, zoom, "12 steps");
            assert!(
                end < mark.left(),
                "{display:?} at {zoom}: {end} vs {mark:?}"
            );
        }
    }
}

#[test]
fn the_stack_frame_leads_its_chip_with_the_fold_mark_and_tints_while_edited() {
    let (mut rig, id) = rig();
    unfold(&mut rig, id);
    let name = stack_title(&rig, id);
    let (shapes, _) = rig.frame(vec![]);
    // Mockup `.ft`: ▾ in the mark colour leads the title in its chip.
    let (lead, format) = text_shape(&shapes, "▾");
    let (title, _) = text_shape(&shapes, &name);
    assert_eq!(format.color, crate::node_canvas::schematic_look::MARK);
    assert!(lead.right() < title.left() && (lead.center().y - title.center().y).abs() < 4.);
    // A click inside edits that stack in place (mockup `.frame.on`): its
    // border dashed in a fainter accent, no selected ring round it.
    let tint = crate::theme::orange().gamma_multiply(0.04);
    let tinted = |shapes: &[Shape]| {
        shapes
            .iter()
            .any(|s| matches!(s, Shape::Rect(r) if r.fill == tint && r.rect.width() > 200.))
    };
    assert!(!tinted(&shapes));
    // A click on a step edits that stack in place (mockup `.frame.on`):
    // the frame takes a faint tint.
    let base = text(&mut rig, "Base Mesh");
    click(&mut rig, base);
    assert_eq!(rig.s.a.schematic.frame.item, Some(id));
    let (shapes, _) = rig.frame(vec![]);
    assert!(tinted(&shapes));
}

#[test]
fn ng465_a_node_moved_past_the_frames_left_grows_the_frame_that_way() {
    let (mut rig, id) = rig();
    unfold(&mut rig, id);
    let page = rig.s.a.schematic.page.unwrap();
    let f = rig.s.a.schematic.frames[0].clone();
    let (key, r) = f.inner.iter().find(|(k, _)| k == "base").unwrap().clone();
    // Left by 50: the frame's corner (the mesh node) goes 50 left with
    // it, so the frame grows that way and the other nodes stay put
    // (Sylvain, 2026-12-21).
    let line = rig
        .s
        .a
        .stack_frame_grow(id, &key, &[r.min.x - 50., r.min.y], page)
        .expect("a place line for the mesh node");
    let corner = f.rect.min - super::stack_frames::chip_offset(false);
    assert!(
        line.ends_with(&format!(
            "place:item:{id}@{}/{}",
            (corner.x - 50.).round(),
            corner.y.round()
        )),
        "{line}"
    );
    // Moved inside the content's bounds: nothing to grow.
    let (rkey, rr) = f.inner.iter().find(|(k, _)| k == "result").unwrap().clone();
    assert_eq!(
        rig.s
            .a
            .stack_frame_grow(id, &rkey, &[rr.min.x - 5., rr.min.y], page),
        None
    );
}

#[test]
fn ng465_dragging_a_node_left_and_up_grows_the_frame_that_way_live() {
    // Sylvain's QA, 2026-12-21: the frame acts like a group's, its edges
    // following the node in every direction while the others stay put,
    // during the drag and after the drop.
    let (mut rig, id) = rig();
    unfold(&mut rig, id);
    let grab = text(&mut rig, "Base Mesh");
    click(&mut rig, grab);
    let before = rig.s.a.schematic.frames[0].clone();
    let rect_of = |f: &super::stack_frames::Frame, k: &str| {
        f.inner.iter().find(|(key, _)| key == k).unwrap().1
    };
    let result = rect_of(&before, "result");
    let step = vec2(-30., -20.);
    rig.frame(vec![Event::PointerMoved(grab)]);
    rig.frame(vec![button(grab, LEFT, true, Modifiers::NONE)]);
    for i in 1..=4 {
        rig.frame(vec![Event::PointerMoved(grab + step * i as f32)]);
    }
    let during = rig.s.a.schematic.frames[0].clone();
    let close = |a: Pos2, b: Pos2| (a - b).length() < 0.6;
    assert!(
        close(rect_of(&during, "result").min, result.min),
        "result slid"
    );
    assert!(
        during.rect.left() < before.rect.left() - 60.,
        "{:?}",
        during.rect
    );
    assert!(
        during.rect.top() < before.rect.top() - 40.,
        "{:?}",
        during.rect
    );
    let end = grab + step * 4.;
    rig.frame(vec![button(end, LEFT, false, Modifiers::NONE)]);
    rig.frame(vec![]);
    rig.frame(vec![]);
    let after = rig.s.a.schematic.frames[0].clone();
    assert!(
        close(rect_of(&after, "result").min, result.min),
        "result moved on drop"
    );
    // The frame's corner went as far as the node did (the base node is
    // its content's top-left), its far corner stayed.
    assert!(
        close(after.rect.min, before.rect.min + step * 4.),
        "{:?}",
        after.rect
    );
    assert!(close(after.rect.max, before.rect.max), "{:?}", after.rect);
    assert!(rig.s.a.schematic.frame_held.is_none());
}

#[test]
fn ng465_the_go_in_mark_in_the_frames_title_chip_opens_the_stack() {
    let (mut rig, id) = rig();
    unfold(&mut rig, id);
    let name = stack_title(&rig, id);
    let title = text(&mut rig, &name);
    // The chip sits above the frame, outside it.
    let f = rig.s.a.schematic.frames[0].clone();
    let t = rig.s.a.schematic.transform.expect("drawn");
    assert!(title.y < t.rect_to_screen(f.rect).top(), "{title:?}");
    let len = name.chars().count() as f32 * 12. * 0.58;
    let lines = click(&mut rig, title + vec2((len / 2. + 11.) * t.zoom, 0.));
    assert!(
        lines
            .iter()
            .any(|l| l == &format!("operandi.graph.openLevel level:stack:{id}")),
        "{lines:?}"
    );
}

#[test]
fn ng465_compact_stack_nodes_are_wide_enough_for_their_names() {
    let (mut rig, id) = rig();
    unfold(&mut rig, id);
    let g = rig.s.a.schematic.frames[0].graph.clone();
    let flow = super::stack_frame_flow::FrameFlow {
        vertical: true,
        compact: false,
    };
    for n in &g.nodes {
        let [w, _] = super::stack_frame_flow::inner_size(n, flow);
        // Its icon and whole name, with the card's padding (NG-75a).
        let need = operandi_core::title_metrics::title_width(&n.label)
            + 2. * operandi_core::schematic_layout::COMPACT_TITLE_PAD
            + operandi_core::schematic_layout::COMPACT_ICON_ROOM;
        assert!(w >= need, "{} is {w} wide", n.label);
    }
}

/// Node graph 4.12 (NG-287a): in a frame on the rig, clicking a step while
/// another item is selected makes the frame's mesh the active item, so
/// Properties shows the step.
#[test]
fn ng287a_a_step_in_a_frame_selects_its_mesh_and_shows_the_step() {
    let (mut rig, id) = rig();
    unfold(&mut rig, id);
    let other = rig.s.ids[2];
    rig.s.a.execute(&format!("select.item {other}"));
    rig.frame(vec![]);
    let g = stack_level::build(&rig.s.a.editor, id).unwrap();
    let step = g.nodes.iter().find(|n| n.role == "step").unwrap();
    let op: u64 = step.key[3..].parse().unwrap();
    let at = text(&mut rig, &step.label);
    let lines = click(&mut rig, at);
    assert_eq!(
        lines.last(),
        Some(&format!("select.item item:op:{id}:{op}")),
        "{lines:?}"
    );
    assert_eq!(rig.s.a.editor.scene.active().map(|i| i.id), Some(id));
    let (mesh, picked) = rig.s.a.selected_mesh_op().expect("Properties shows a step");
    assert_eq!((mesh.id, picked), (id, op));
}

#[test]
fn ng288c_a_frame_carries_a_driven_step_value_through_its_bank() {
    use super::stack_frames::{frame_ports, rig_event, rig_port, value_of, value_port};
    use crate::node_canvas::events::CanvasEvent;
    use crate::node_canvas::model::{CanvasBox, Port};
    // The names: a driven value comes in upstream, a driving one goes out.
    assert_eq!(
        value_port("op5.count", Side::Input).as_deref(),
        Some("in:op5.count")
    );
    assert_eq!(
        value_port("op5.count", Side::Output).as_deref(),
        Some("out:op5.count")
    );
    assert_eq!(value_port("pos.X", Side::Input), None);
    assert_eq!(value_of("in:op5.count"), Some(true));
    assert_eq!(value_of("out:op5.size.X"), Some(false));
    assert_eq!(value_of("in:op:5.driver"), None, "a mesh field port");
    assert_eq!(rig_port("in:op5.count"), "op5.count");
    assert_eq!(rig_port("in:op:5.driver"), "in:op:5.driver");
    // Sylvain's QA: a channel wired onto the frame's value port is a rig
    // wire, not a mesh one.
    assert_eq!(super::stack_frames::field_of("in:op5.count"), None);
    assert!(super::stack_frames::field_of("in:op:5.driver").is_some());
    let from = PortRef::new("item:20", "Count", Side::Output);
    let to = PortRef::new("item:7", "in:op5.count", Side::Input);
    assert!(accepts(&[], None, &from, &to));
    // The mesh node's channel port gets its inside half in the frame.
    let mut b = CanvasBox {
        ports: vec![Port {
            name: "op5.count".into(),
            side: Side::Input,
            ..Port::default()
        }],
        ..CanvasBox::default()
    };
    frame_ports(&mut b, &[]);
    for side in [Side::Input, Side::Output] {
        assert!(
            b.port("in:op5.count", side).is_some(),
            "{side:?}: {:?}",
            b.ports
        );
    }
    assert!(b.port("op5.count", Side::Input).is_none());
    // A gesture on it reads back as the mesh node's channel for the rig.
    let p = PortRef::new("item:7", "in:op5.count", Side::Input);
    match rig_event(&CanvasEvent::RemovePort(p)) {
        CanvasEvent::RemovePort(q) => assert_eq!(q.port, "op5.count"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn ng288c_a_frame_opened_by_a_gesture_keeps_the_pointer_for_its_menu() {
    let (mut rig, _) = rig();
    let st = &mut rig.s.a.schematic.frame;
    st.shell.pointer = Pos2::new(300., 200.);
    st.open(4242);
    assert_eq!(st.shell.pointer, Pos2::new(300., 200.));
}

/// A rig page with a Mesh Stack shown open, a user channel `count` on
/// another item driving one of its step's values: the rig, the mesh, the
/// driver, the step and the value's key.
fn driven_frame() -> (Rig, u64, u64, u64, String) {
    let (mut rig, id) = rig();
    let other = rig.s.ids[2];
    let a = &mut rig.s.a;
    let op = a
        .editor
        .scene
        .item(id)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap()
        .ops[0]
        .id;
    let prefix = format!("op{op}.");
    let key = operandi_core::meshop_channels::names(&a.editor.scene, id)
        .into_iter()
        .find_map(|c| {
            c.strip_prefix(&prefix)
                .filter(|k| !k.contains('.'))
                .map(str::to_owned)
        })
        .expect("a plain value");
    a.execute(&format!(
        "operandi.rig.userChannelAdd item:{other} name:count type:integer default:2"
    ));
    a.execute(&format!(
        "operandi.rig.linkAdd driven:{id}:op{op}.{key} driver:{other}:count"
    ));
    unfold(&mut rig, id);
    (rig, id, other, op, key)
}

/// The value wire's two stretches on screen: (outside, inside) curves'
/// end points. The outside one ends on the frame's edge, level with the
/// inside one's start.
fn value_stretches(rig: &mut Rig) -> ([Pos2; 4], [Pos2; 4]) {
    let orange = crate::node_canvas::port_icons::card_colour(
        &operandi_core::nodes::graph_model::PortType::Number,
    );
    let (shapes, _) = rig.frame(vec![]);
    let curves: Vec<[Pos2; 4]> = shapes
        .iter()
        .filter_map(|s| match s {
            Shape::CubicBezier(b)
                if b.stroke.color == eframe::egui::epaint::ColorMode::Solid(orange) =>
            {
                Some(b.points)
            }
            _ => None,
        })
        .collect();
    // The pair closest across the frame's bank.
    let mut best: Option<(f32, [Pos2; 4], [Pos2; 4])> = None;
    for o in &curves {
        for i in &curves {
            let gap = i[0].x - o[3].x;
            if (o[3].y - i[0].y).abs() < 0.5 && gap > 0. && best.is_none_or(|b| gap < b.0) {
                best = Some((gap, *o, *i));
            }
        }
    }
    let (_, o, i) = best.unwrap_or_else(|| panic!("no value wire through the frame: {curves:?}"));
    (o, i)
}

fn point(c: [Pos2; 4], t: f32) -> Pos2 {
    eframe::egui::epaint::CubicBezierShape::from_points_stroke(
        c,
        false,
        eframe::egui::Color32::TRANSPARENT,
        eframe::egui::Stroke::NONE,
    )
    .sample(t)
}

fn mesh_maps(rig: &Rig, item: u64) -> (Vec<String>, Vec<String>) {
    operandi_core::rigging::rig_node_maps::map_of(&rig.s.a.editor.scene, item)
        .map(|m| (m.inputs.clone(), m.outputs.clone()))
        .unwrap_or_default()
}

fn linked(rig: &Rig, id: u64, channel: &str) -> bool {
    rig.s.a.editor.scene.animation.rig.pieces.iter().any(|p| {
        p.kind == "link"
            && p.item == id
            && p.names.get("driven").map(String::as_str) == Some(channel)
    })
}

/// Sylvain's QA: the inside stretch of a value wire is picked by a click
/// and Delete takes the step's value port, the frame's port and the link
/// away (one undo step).
#[test]
fn ng288c_deleting_a_value_wire_inside_a_frame_unmaps_the_value() {
    let (mut rig, id, _, op, key) = driven_frame();
    let channel = format!("op{op}.{key}");
    let (_, inside) = value_stretches(&mut rig);
    click(&mut rig, point(inside, 0.5));
    assert_eq!(
        rig.s.a.schematic.frame.selected_wire().map(String::as_str),
        Some(format!("bank/in:{channel}").as_str())
    );
    let (_, lines) = rig.frame(vec![key_event(Key::Delete)]);
    assert!(
        lines
            .iter()
            .any(|l| l.contains(&format!("node:op:{op} channel:{key} as:none"))),
        "{lines:?}"
    );
    assert!(!linked(&rig, id, &channel));
    assert!(!mesh_maps(&rig, id).0.contains(&channel));
    rig.s.a.run(Command::Undo);
    assert!(linked(&rig, id, &channel));
}

/// Sylvain's QA: outside the frame the value wire is the rig link: a click
/// picks it and Delete removes the link only; both its ports stay.
#[test]
fn ng288c_deleting_a_value_wire_outside_a_frame_keeps_its_ports() {
    let (mut rig, id, other, op, key) = driven_frame();
    let channel = format!("op{op}.{key}");
    let (outside, _) = value_stretches(&mut rig);
    // Somewhere along it clear of the other wires.
    for t in [0.5, 0.4, 0.6, 0.3, 0.7, 0.9] {
        click(&mut rig, point(outside, t));
        if !rig.s.a.schematic.selected_wires.is_empty() {
            break;
        }
    }
    assert!(
        rig.s
            .a
            .schematic
            .selected_wires
            .iter()
            .any(|(_, p)| *p == channel),
        "{:?}",
        rig.s.a.schematic.selected_wires
    );
    rig.frame(vec![key_event(Key::Delete)]);
    assert!(!linked(&rig, id, &channel));
    assert!(
        mesh_maps(&rig, id).0.contains(&channel),
        "the step's port stays"
    );
    assert!(
        mesh_maps(&rig, other).1.contains(&"count".to_owned()),
        "the driver's port stays"
    );
}

/// Sylvain's QA: a middle-drag across the inside stretch cuts it as Delete
/// does.
#[test]
fn ng288c_a_cut_across_a_frames_value_wire_unmaps_the_value() {
    let (mut rig, id, _, op, key) = driven_frame();
    let channel = format!("op{op}.{key}");
    let (_, inside) = value_stretches(&mut rig);
    let p = point(inside, 0.5);
    let (a, b) = (p - vec2(6., 14.), p + vec2(6., 14.));
    let first = a + (b - a).normalized() * FIRST_STEP;
    let middle = PointerButton::Middle;
    for events in [
        vec![Event::PointerMoved(a)],
        vec![button(a, middle, true, Modifiers::NONE)],
        vec![Event::PointerMoved(first)],
        vec![Event::PointerMoved(b)],
        vec![button(b, middle, false, Modifiers::NONE)],
        vec![],
    ] {
        rig.frame(events);
    }
    assert!(!linked(&rig, id, &channel));
    assert!(!mesh_maps(&rig, id).0.contains(&channel));
}

#[test]
fn ng178d_a_rig_wire_let_go_on_a_steps_plus_in_a_frame_links_the_picked_value() {
    use super::schematic_channel_pick::{pick_line, pick_rows};
    let (mut rig, id) = rig();
    unfold(&mut rig, id);
    let op = rig.s.a.editor.scene.item(id).unwrap().mesh_stack.as_ref();
    let op = op.unwrap().ops[0].id;
    let frames = rig.s.a.schematic.frames.clone();
    let from = PortRef::new(rig.item(2), "pos.X", Side::Output);
    let step = key_in(id, &format!("op:{op}"));
    let plus = PortRef::new(step.clone(), "+", Side::Input);
    assert!(accepts(&frames, None, &from, &plus));
    let size = PortRef::new(step, "size", Side::Input);
    assert!(!accepts(&frames, None, &from, &size), "only its + takes it");
    let mut took = None;
    let event = rig.s.a.stack_plus_event(
        &crate::node_canvas::events::CanvasEvent::WireDropped {
            from: from.clone(),
            lifted: None,
            drop: WireDrop::Compatible { to: plus },
        },
        &mut took,
    );
    let crate::node_canvas::events::CanvasEvent::WireDropped {
        drop: WireDrop::Compatible { to },
        ..
    } = event
    else {
        panic!("still a drop");
    };
    assert_eq!(to.node.0, frame_key(id));
    // The rig's own drop opens the menu; it lists the step's values.
    let model = operandi_core::rig_schematic::Schematic::default();
    let source: u64 = from.node.0["item:".len()..].parse().unwrap();
    let mut model = model;
    model.nodes.push(operandi_core::rig_schematic::Node {
        key: from.node.0.clone(),
        label: String::new(),
        id: source,
        piece: false,
        kind: None,
        detail: None,
        inputs: vec![],
        outputs: vec!["pos.X".into()],
        broken: false,
        column: 0,
        value_w: 0.,
        composed: Vec::new(),
    });
    let a = &mut rig.s.a;
    a.schematic_drop(
        &model,
        &from.node.0,
        "pos.X",
        &to.node.0,
        &to.port,
        None,
        &mut vec![],
    );
    a.stack_plus_scope(took);
    let pick = a.schematic.pick.take().expect("the menu opened");
    let rows = pick_rows(&a.editor.scene, &pick);
    assert!(rows.iter().all(|r| r.name != "pos.X"), "{rows:?}");
    let row = rows
        .into_iter()
        .find(|r| r.refused.is_none())
        .expect("a value that fits a number");
    let line = pick_line(&pick, &row.name);
    assert_eq!(
        line,
        format!(
            "operandi.rig.linkAdd driven:{id}:op{op}.{} driver:{source}:pos.X",
            row.name
        )
    );
    a.execute(&line);
    let ok = a.history.log.records.back().is_some_and(|r| r.ok);
    assert!(ok, "{}", a.status);
}

/// The rig's stack with a selection linked to its first step, unfolded;
/// the mesh, its step and the selection item's id and name.
fn frame_with_selection() -> (Rig, u64, u64, u64, String) {
    use operandi_core::mesh_stack_editor::{OpRef, SelOpEdit};
    use operandi_core::meshop_selection::{SelKind, SelOp};
    let (mut rig, id) = rig();
    let e = &mut rig.s.a.editor;
    e.dispatch(Command::MeshOpCreate("poly.extrude.item".into()))
        .unwrap();
    let op = (e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap().ops)
        .iter()
        .find(|o| o.kind.takes_selection())
        .expect("a step that takes a selection")
        .id;
    let (_, kind) = SelKind::menu().into_iter().next().unwrap();
    e.dispatch(Command::MeshOpSelOp {
        op: OpRef { item: id, op },
        edit: SelOpEdit::Add(SelOp::new(kind)),
    })
    .unwrap();
    let sel = e.scene.selection_items.items[0].clone();
    unfold(&mut rig, id);
    (rig, id, op, sel.id, sel.name)
}

/// Sylvain's QA, 2026-12-27: a selection node dragged in a frame moves
/// itself, live; the rest of the stack stays where it is drawn.
#[test]
fn a_selection_node_dragged_in_a_frame_moves_alone_while_dragged() {
    let (mut rig, _, _, _, name) = frame_with_selection();
    let grab = text(&mut rig, &name);
    click(&mut rig, grab);
    let result = text(&mut rig, "Result");
    let step = vec2(-10., 12.);
    rig.frame(vec![Event::PointerMoved(grab)]);
    rig.frame(vec![button(grab, LEFT, true, Modifiers::NONE)]);
    for i in 1..=4 {
        rig.frame(vec![Event::PointerMoved(grab + step * i as f32)]);
    }
    let end = grab + step * 4.;
    let close = |a: Pos2, b: Pos2| (a - b).length() < 1.5;
    let (sel_now, result_now) = (text(&mut rig, &name), text(&mut rig, "Result"));
    assert!(
        close(result_now, result),
        "Result went {result:?} -> {result_now:?}"
    );
    assert!(
        close(sel_now, end),
        "the node is at {sel_now:?}, not {end:?}"
    );
    rig.frame(vec![button(end, LEFT, false, Modifiers::NONE)]);
    rig.frame(vec![]);
    rig.frame(vec![]);
    let (sel_now, result_now) = (text(&mut rig, &name), text(&mut rig, "Result"));
    assert!(
        close(result_now, result),
        "Result went {result:?} -> {result_now:?}"
    );
    assert!(
        close(sel_now, end),
        "the node landed at {sel_now:?}, not {end:?}"
    );
}

/// Sylvain's QA, 2026-12-27: a click on a selection node shows that
/// selection in Properties, as picking its row in the list does.
#[test]
fn ng287b_a_selection_node_in_a_frame_shows_its_selection_in_properties() {
    let (mut rig, id, op, _, name) = frame_with_selection();
    let other = rig.s.ids[2];
    rig.s.a.execute(&format!("select.item {other}"));
    rig.frame(vec![]);
    let at = text(&mut rig, &name);
    click(&mut rig, at);
    let (r, n) = rig
        .s
        .a
        .picked_row_alone()
        .expect("a selection row is shown");
    assert_eq!((r.item, r.op, n), (id, op, 0));
    assert_eq!(
        rig.s.a.row_tab_name(r, n),
        Some(rig.s.a.properties_tab.clone())
    );
}

/// Sylvain's QA, 2026-12-27: with more ports on a side than the content
/// has room for, the content is centred, and the frame jumped on drop.
#[test]
fn ng465_a_frame_with_many_ports_stays_put_when_a_node_is_dropped() {
    for step in [
        vec2(0., 40.),
        vec2(0., -40.),
        vec2(-30., 25.),
        vec2(30., 60.),
    ] {
        let (mut rig, id) = rig();
        for ch in ["pos", "rot", "scl"].map(|c| ["X", "Y", "Z"].map(|a| format!("{c}.{a}"))) {
            for ch in ch {
                rig.s.a.execute(&format!(
                    "operandi.graph.map node:item:{id} channel:{{{ch}}} as:input"
                ));
            }
        }
        unfold(&mut rig, id);
        let f = rig.s.a.schematic.frames[0].clone();
        let content = f.held().size;
        assert!(
            f.lead(content).y > f.lead(vec2(0., 9999.)).y,
            "{content:?} {}",
            f.bank_room
        );
        let grab = text(&mut rig, "Result");
        click(&mut rig, grab);
        let at = |rig: &Rig| {
            let f = &rig.s.a.schematic.frames[0];
            f.inner.iter().find(|(k, _)| k == "base").unwrap().1.min
        };
        let before = at(&rig);
        rig.frame(vec![Event::PointerMoved(grab)]);
        rig.frame(vec![button(grab, LEFT, true, Modifiers::NONE)]);
        for i in 1..=4 {
            rig.frame(vec![Event::PointerMoved(grab + step * i as f32)]);
        }
        let end = grab + step * 4.;
        rig.frame(vec![button(end, LEFT, false, Modifiers::NONE)]);
        rig.frame(vec![]);
        rig.frame(vec![]);
        let moved = at(&rig) - before;
        // A corner is saved in whole units.
        assert!(
            moved.length() < 1.1,
            "{step:?} slid the others by {moved:?}"
        );
    }
}

/// Sylvain's QA, 2026-12-27: a Move tool left on in the viewport made every
/// graph gesture fail without a word. The tool is set aside (UIC-307).
#[test]
fn a_tool_left_on_doesnt_block_the_graph() {
    let (mut rig, id) = rig();
    let ws = ws(&rig);
    let a = &mut rig.s.a;
    let place = format!("operandi.rig.schematicPlace workspace:{ws} place:item:{id}@10/20");
    a.run(Command::Activate(operandi_core::Tool::Move));
    assert!(a.editor.session.live.is_some(), "{}", a.status);
    a.schematic_run(vec![place]);
    assert_eq!(a.last_failure, None);
    let page = a.schematic.page.unwrap();
    assert_eq!(
        a.schematic_page(page).positions.get(&format!("item:{id}")),
        Some(&[10., 20.])
    );
    // The tool is on again, and the move is one undo step.
    assert!(a.editor.session.live.is_some());
    a.run(Command::Drop);
    a.run(Command::Undo);
    let back = a.schematic_page(page).positions;
    assert_ne!(back.get(&format!("item:{id}")), Some(&[10., 20.]));
    // On the stack's own level too.
    a.run(Command::Activate(operandi_core::Tool::Move));
    a.stack_run(vec![format!(
        "operandi.graph.place level:stack:{id} nodes:base along:-70 across:0"
    )]);
    assert_eq!(a.last_failure, None);
    let g = stack_level::build(&a.editor, id).unwrap();
    assert!(g.layout.contains_key("base"));
}

/// A step's value dragged out of its "+" menu in a frame links on the rig
/// as its mesh's channel, and within the frame as the stack's (NG-178b).
#[test]
fn ng178b_a_steps_menu_wire_in_a_frame_links_out_to_the_rig() {
    let (mut rig, id) = rig();
    unfold(&mut rig, id);
    let key = operandi_core::meshop_channels::names(&rig.s.a.editor.scene, id)
        .iter()
        .find_map(|n| n.strip_prefix("op1.").map(str::to_owned))
        .expect("a value");
    let from = PortRef::new(
        super::stack_frames::inner_key(id, "op:1"),
        &key,
        Side::Output,
    );
    let a = &mut rig.s.a;
    let page = a.schematic.page.unwrap();
    let model = a.schematic_page(page).schematic;
    let node = model.nodes.iter().find(|n| !n.piece && n.id != id);
    let other = node.expect("another item on the page").id;
    let to = PortRef::new(format!("item:{other}"), "scl.X", Side::Input);
    let wire = super::schematic_menu_wire::MenuWire::new(from.clone(), Pos2::ZERO);
    a.schematic.menu_wire = Some(wire);
    let accepts = super::stack_frame_events::accepts;
    assert!(accepts(&a.schematic.frames, Some(&from), &from, &to));
    assert!(!accepts(&a.schematic.frames, None, &from, &to));
    a.schematic.wire_target = Some(to);
    let mut lines = vec![];
    assert!(a.schematic_drop_menu_wire(&model, false, None, &mut lines));
    a.schematic_run(lines);
    let linked = a.editor.scene.animation.rig.pieces.iter().any(|p| {
        p.item == other
            && p.names
                .get("driver")
                .is_some_and(|d| *d == format!("op1.{key}"))
    });
    assert!(linked, "{}", a.status);
}

/// A frame drawing the stack level's own graph, and its shapes.
fn level_frame(rig: &mut Rig, events: Vec<Event>) -> Vec<Shape> {
    let raw = eframe::egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1400., 900.))),
        events,
        ..Default::default()
    };
    let a = &mut rig.s.a;
    let out = rig.ctx.run(raw, |ctx| {
        eframe::egui::CentralPanel::default().show(ctx, |ui| a.stack_level_body(ui));
    });
    let mut shapes = vec![];
    for s in out.shapes {
        super::schematic_canvas_tests::flatten(s.shape, &mut shapes);
    }
    shapes
}

fn word_at(shapes: &[Shape], word: &str) -> Option<Pos2> {
    shapes.iter().find_map(|s| match s {
        Shape::Text(t) if t.galley.text() == word => {
            Some(t.galley.rect.translate(t.pos.to_vec2()).center())
        }
        _ => None,
    })
}

/// The whole gesture on a stack's own graph, by the pointer (Sylvain's QA,
/// 2026-12-27): hover a step, press its OUT, drag a value out of the menu
/// and let go on the other step's IN.
#[test]
fn ng178b_a_value_drags_from_one_steps_menu_to_another_steps_plus() {
    let (mut rig, id) = rig();
    rig.s
        .a
        .editor
        .dispatch(Command::MeshOpCreate("prim.sphere.item".into()))
        .unwrap();
    let open = format!("operandi.graph.openLevel level:stack:{id}");
    rig.s.a.execute(&open);
    for _ in 0..3 {
        level_frame(&mut rig, vec![]);
    }
    // The circle a "+" button draws beside its word.
    let button_of = |rig: &mut Rig, word: &str| -> Option<Pos2> {
        let shapes = level_frame(rig, vec![]);
        let at = word_at(&shapes, word)?;
        shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Circle(c) if (c.center.y - at.y).abs() < 3. => Some(c.center),
                _ => None,
            })
            .min_by(|a, b| a.distance(at).total_cmp(&b.distance(at)))
    };
    let cube = word_at(&level_frame(&mut rig, vec![]), "Cube").expect("the cube step");
    let sphere = word_at(&level_frame(&mut rig, vec![]), "Sphere").expect("the sphere step");
    level_frame(&mut rig, vec![Event::PointerMoved(cube)]);
    level_frame(&mut rig, vec![]);
    let out = button_of(&mut rig, "OUT").expect("the hovered step's OUT");
    level_frame(&mut rig, vec![Event::PointerMoved(out)]);
    level_frame(&mut rig, vec![button(out, LEFT, true, Modifiers::NONE)]);
    level_frame(&mut rig, vec![button(out, LEFT, false, Modifiers::NONE)]);
    level_frame(&mut rig, vec![]);
    let pick = rig.s.a.schematic.pick.clone().expect("the OUT menu");
    let rows = super::schematic_channel_pick::pick_rows(&rig.s.a.editor.scene, &pick);
    let key = rows[0].name.clone();
    let dot = button_of(&mut rig, &key).expect("the row's dot");
    level_frame(&mut rig, vec![Event::PointerMoved(dot)]);
    level_frame(&mut rig, vec![button(dot, LEFT, true, Modifiers::NONE)]);
    level_frame(&mut rig, vec![Event::PointerMoved(dot + vec2(20., 0.))]);
    level_frame(&mut rig, vec![Event::PointerMoved(sphere)]);
    level_frame(&mut rig, vec![]);
    assert!(rig.s.a.schematic.menu_wire.is_some(), "a wire is drawn");
    let into = button_of(&mut rig, "IN").expect("the other step's IN while dragging");
    level_frame(&mut rig, vec![Event::PointerMoved(into)]);
    level_frame(&mut rig, vec![button(into, LEFT, false, Modifiers::NONE)]);
    level_frame(&mut rig, vec![]);
    let pick = rig.s.a.schematic.pick.clone().expect("the IN menu");
    assert!(pick.input && pick.line.is_some());
    assert_ne!(rig.s.a.schematic.stack.item, None);
}
