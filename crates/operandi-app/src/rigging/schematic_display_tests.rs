//! Compact and expanded nodes, double-click expand, the port fan and the
//! flow on the rig Schematic, driven through the real panel (node graph
//! plan 1.5, #1387; NG-44, NG-75..79).
use super::schematic_canvas_tests::{FIRST_STEP, Rig, button};
use eframe::egui::epaint::Shape;
use eframe::egui::{Event, Modifiers, PointerButton, Pos2, Rect, vec2};

const LEFT: PointerButton = PointerButton::Primary;
/// Empty frames (1/60 s each) that outlast egui's 0.3 s double-click time.
const IDLE_FRAMES: usize = 30;

impl Rig {
    /// The Schematic with compact nodes, as a new user sees it.
    pub(super) fn compact() -> Rig {
        let mut rig = Rig::new();
        rig.s.a.ui_preferences.graph_compact = true;
        rig.frame(vec![]);
        rig
    }

    pub(super) fn label_of(&mut self, key: &str) -> String {
        let page = self.s.a.schematic.page.expect("a page");
        let view = self.s.a.schematic_page(page);
        let n = view.schematic.nodes.iter().find(|n| n.key == key);
        n.expect(key).label.clone()
    }

    /// Every text drawn this frame, with its rectangle on screen.
    pub(super) fn texts(&mut self) -> Vec<(String, Rect)> {
        let (shapes, _) = self.frame(vec![]);
        shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Text(t) => Some((
                    t.galley.text().to_owned(),
                    Rect::from_min_size(t.pos, t.galley.size()),
                )),
                _ => None,
            })
            .collect()
    }

    /// The middle of a compact node: its name is drawn centred in it.
    pub(super) fn middle_of(&mut self, key: &str) -> Pos2 {
        let label = self.label_of(key);
        let texts = self.texts();
        let found = texts.iter().find(|(t, _)| *t == label);
        found.expect(&label).1.center()
    }

    pub(super) fn double_click(&mut self, p: Pos2) -> Vec<String> {
        let mods = self.mods;
        let mut lines = vec![];
        // egui counts a click within its double-click time of the last
        // double-click as a triple click; let that time (0.3 s, 1/60 s a
        // frame) run out first.
        for _ in 0..IDLE_FRAMES {
            lines.extend(self.frame(vec![]).1);
        }
        for events in [
            vec![Event::PointerMoved(p)],
            vec![button(p, LEFT, true, mods)],
            vec![button(p, LEFT, false, mods)],
            vec![button(p, LEFT, true, mods)],
            vec![button(p, LEFT, false, mods)],
            vec![],
        ] {
            lines.extend(self.frame(events).1);
        }
        lines
    }

    pub(super) fn hover(&mut self, p: Pos2) {
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![]);
    }

    /// A fan dot from its label pill: the pill sits `PILL_GAP` past the
    /// dot's edge (4-point dot, 5-point gap, 5-point pad), on the right of
    /// an output's dot and the left of an input's.
    pub(super) fn fan_dot(&mut self, label: &str, output: bool) -> Pos2 {
        let texts = self.texts();
        let (_, r) = texts
            .iter()
            .find(|(t, _)| t == label)
            .unwrap_or_else(|| panic!("no fan label {label}: {texts:?}"));
        // The dot's 4-point radius, the 5-point gap and the pill's
        // 6-point padding (NG-94, paint_fan.rs).
        if output {
            Pos2::new(r.left() - 15., r.center().y)
        } else {
            Pos2::new(r.right() + 15., r.center().y)
        }
    }
}

#[test]
fn ng75_compact_nodes_draw_their_names_and_no_port_rows() {
    let mut rig = Rig::compact();
    let keys = [rig.item(0), rig.piece_key()];
    let names: Vec<String> = keys.iter().map(|k| rig.label_of(k)).collect();
    let texts: Vec<String> = rig.texts().into_iter().map(|(t, _)| t).collect();
    for name in &names {
        assert!(texts.contains(name), "{name} in {texts:?}");
    }
    assert!(
        !texts.iter().any(|t| t == "pos.X" || t == "A"),
        "no port rows on compact nodes: {texts:?}"
    );
}

#[test]
fn ng76a_double_click_expands_one_node_at_a_time_and_again_shrinks_it() {
    let mut rig = Rig::compact();
    let (item, piece) = (rig.item(0), rig.piece_key());
    let at = rig.middle_of(&item);
    let lines = rig.double_click(at);
    let display: Vec<&String> = lines
        .iter()
        .filter(|l| l.starts_with("operandi.graph.display"))
        .collect();
    assert_eq!(display.len(), 1, "{lines:?}");
    assert!(display[0].contains(&format!("node:{item}")), "{lines:?}");
    assert_eq!(rig.s.a.schematic.expanded.as_deref(), Some(item.as_str()));
    assert!(rig.s.a.status.ends_with("expanded"), "{}", rig.s.a.status);
    let texts: Vec<String> = rig.texts().into_iter().map(|(t, _)| t).collect();
    assert!(
        texts.iter().any(|t| t == "pos.X"),
        "its rows show: {texts:?}"
    );
    // Expanding the piece shrinks the item, and the status says so.
    let at = rig.middle_of(&piece);
    rig.double_click(at);
    assert_eq!(rig.s.a.schematic.expanded.as_deref(), Some(piece.as_str()));
    assert!(
        rig.s.a.status.contains("shrinks back"),
        "{}",
        rig.s.a.status
    );
    // Double-clicking it again shrinks it; nothing is an undo step.
    let steps = rig.s.a.editor.history.undo.len();
    rig.s.a.execute(&format!(
        "operandi.graph.display node:{piece} display:toggle"
    ));
    assert_eq!(rig.s.a.schematic.expanded, None);
    assert_eq!(rig.s.a.editor.history.undo.len(), steps);
}

#[test]
fn ng76a_shift_double_click_only_selects_and_an_expanded_page_has_nothing_to_expand() {
    let mut rig = Rig::compact();
    let item = rig.item(0);
    let at = rig.middle_of(&item);
    rig.mods = Modifiers::SHIFT;
    let lines = rig.double_click(at);
    assert!(
        lines
            .iter()
            .all(|l| !l.starts_with("operandi.graph.display")),
        "{lines:?}"
    );
    assert_eq!(rig.s.a.schematic.expanded, None);
    rig.mods = Modifiers::NONE;
    rig.s.a.execute("operandi.graph.display display:expanded");
    assert!(!rig.s.a.schematic_compact(), "{}", rig.s.a.status);
    rig.frame(vec![]);
    let corner = rig.node_screen(&item).expect("its node");
    let lines = rig.double_click(corner + vec2(80., 8.));
    assert!(
        lines
            .iter()
            .all(|l| !l.starts_with("operandi.graph.display")),
        "{lines:?}"
    );
}

#[test]
fn ng76a_moving_the_expanded_node_saves_where_its_compact_node_goes() {
    let mut rig = Rig::compact();
    let item = rig.item(0);
    let at = rig.middle_of(&item);
    rig.double_click(at);
    let page = rig.s.a.schematic.page.expect("a page");
    let before = rig.s.a.schematic_page(page).positions[&item];
    // Drag the expanded node by its title row 40 to the right.
    let label = rig.label_of(&item);
    let title = rig
        .texts()
        .into_iter()
        .find(|(t, _)| *t == label)
        .expect("its title")
        .1
        .center();
    let to = title + vec2(40., 0.);
    let mut lines = vec![];
    for events in [
        vec![Event::PointerMoved(title)],
        vec![button(title, LEFT, true, Modifiers::NONE)],
        vec![Event::PointerMoved(title + vec2(FIRST_STEP, 0.))],
        vec![Event::PointerMoved(to)],
        vec![button(to, LEFT, false, Modifiers::NONE)],
        vec![],
    ] {
        lines.extend(rig.frame(events).1);
    }
    let place = lines
        .iter()
        .find(|l| l.starts_with("operandi.rig.schematicPlace"))
        .unwrap_or_else(|| panic!("a place line in {lines:?}"));
    assert!(
        place.ends_with(&format!("{item}@{}/{}", before[0] + 40., before[1])),
        "the compact corner moves with it: {place}"
    );
}

#[test]
fn ng78_hovering_a_compact_node_fans_its_ports_and_a_fan_dot_draws_a_wire() {
    let mut rig = Rig::compact();
    let (item, piece) = (rig.item(0), rig.piece_key());
    let at = rig.middle_of(&item);
    rig.hover(at);
    // The item's output pos.X, wired to the piece's A, is in its fan.
    let from = rig.fan_dot("pos.X", true);
    let first = from + vec2(FIRST_STEP, 0.);
    for events in [
        vec![Event::PointerMoved(from)],
        vec![button(from, LEFT, true, Modifiers::NONE)],
        vec![Event::PointerMoved(first)],
        vec![],
    ] {
        rig.frame(events);
    }
    // While the wire is drawn, the piece fans the inputs that take it.
    let to = rig.fan_dot("B", false);
    let mut lines = vec![];
    for events in [
        vec![Event::PointerMoved(to)],
        vec![button(to, LEFT, false, Modifiers::NONE)],
        vec![],
    ] {
        lines.extend(rig.frame(events).1);
    }
    let id = piece.trim_start_matches("piece:");
    assert!(
        lines
            .iter()
            .any(|l| l.contains(&format!("piece:{id}")) && l.contains("B=")),
        "wired into B: {lines:?} ({})",
        rig.s.a.status
    );
    let _ = item;
}

/// The page shown's own flow (NG-44).
fn page_flow(rig: &Rig) -> operandi_core::rigging::schematic_flow::Flow {
    rig.s.a.page_flow(rig.s.a.schematic.page)
}

#[test]
fn ng44_each_page_has_its_own_flow_and_the_default_is_a_preference() {
    use operandi_core::rigging::schematic_flow::Flow;
    let mut rig = Rig::compact();
    assert_eq!(page_flow(&rig), Flow::Horizontal);
    rig.s.a.execute("operandi.graph.orientation value:vertical");
    assert_eq!(page_flow(&rig), Flow::Vertical, "{}", rig.s.a.status);
    // The page's flow is saved with it, never the preference (NG-44).
    assert!(!rig.s.a.ui_preferences.rig_vertical);
    let ws = rig.s.a.editor.scene.animation.rig.workspaces[0].clone();
    assert_eq!(ws.flow, Some(Flow::Vertical));
    rig.s.a.execute("operandi.graph.orientation value:toggle");
    assert_eq!(page_flow(&rig), Flow::Horizontal);
    rig.s.a.execute("operandi.graph.orientation value:sideways");
    assert_eq!(page_flow(&rig), Flow::Horizontal, "refused");
    // scope:rig sets the default for new pages and moves nothing.
    let before = rig.s.a.editor.scene.animation.rig.clone();
    rig.s
        .a
        .execute("operandi.graph.orientation scope:rig value:vertical");
    assert!(rig.s.a.ui_preferences.rig_vertical);
    assert_eq!(rig.s.a.editor.scene.animation.rig, before);
    assert_eq!(page_flow(&rig), Flow::Horizontal, "this page keeps its own");
    // A new page starts with the default.
    rig.s.a.execute(&format!(
        "operandi.rig.workspaceAdd name:Arms{}",
        rig.s.a.new_page_looks()
    ));
    let arms = rig
        .s
        .a
        .editor
        .scene
        .animation
        .rig
        .workspaces
        .last()
        .unwrap();
    assert_eq!(arms.flow, Some(Flow::Vertical));
    rig.s
        .a
        .execute("operandi.graph.orientation scope:mesh value:vertical");
    assert!(
        rig.s.a.status.contains("only the rig has a default flow"),
        "{}",
        rig.s.a.status
    );
}

#[test]
fn ng156_the_flow_buttons_arrange_the_page_in_one_undo_step() {
    use operandi_core::rigging::schematic_flow::Flow;
    let mut rig = Rig::compact();
    let (source, target) = (rig.item(0), rig.piece_key());
    rig.s.a.schematic.selected_nodes.insert(source.clone());
    let separation = |rig: &mut Rig| rig.middle_of(&target) - rig.middle_of(&source);
    let horizontal = separation(&mut rig);
    assert!(horizontal.x > horizontal.y.abs(), "{horizontal:?}");
    let before = rig.s.a.editor.scene.animation.rig.clone();
    let undo_steps = rig.s.a.editor.history.undo.len();
    use crate::nodes::schematic_bar_widgets::{BarGlyph, glyph_rect};
    for (glyph, value) in [
        (BarGlyph::FlowDown, "vertical"),
        (BarGlyph::FlowRight, "horizontal"),
    ] {
        rig.frame(vec![]);
        let at = glyph_rect(&rig.ctx, glyph).expect("flow button").center();
        rig.frame(vec![Event::PointerMoved(at)]);
        rig.frame(vec![button(at, LEFT, true, Modifiers::NONE)]);
        let (_, lines) = rig.frame(vec![button(at, LEFT, false, Modifiers::NONE)]);
        assert!(lines.contains(&format!("operandi.graph.orientation value:{value}")));
        let delta = separation(&mut rig);
        if value == "vertical" {
            assert!(delta.y > delta.x.abs(), "arranged down the page: {delta:?}");
        } else {
            assert!(delta.x > delta.y.abs(), "arranged across: {delta:?}");
        }
        // The selection is kept (NG-156).
        assert!(rig.s.a.schematic.selected_nodes.contains(&source));
    }
    // Each switch is one undo step: the old flow and every old place.
    assert_eq!(rig.s.a.editor.history.undo.len(), undo_steps + 2);
    rig.s.a.execute("app.undo");
    assert_eq!(page_flow(&rig), Flow::Vertical);
    rig.s.a.execute("app.undo");
    assert_eq!(page_flow(&rig), Flow::Horizontal);
    let now = &rig.s.a.editor.scene.animation.rig.workspaces;
    let was = &before.workspaces;
    assert_eq!(
        now.iter().map(|w| &w.nodes).collect::<Vec<_>>(),
        was.iter().map(|w| &w.nodes).collect::<Vec<_>>(),
        "every node back where it was"
    );
}

#[test]
fn ng156_picking_the_flow_the_page_has_does_nothing() {
    let mut rig = Rig::compact();
    rig.s.a.execute("operandi.graph.orientation value:vertical");
    let undo_steps = rig.s.a.editor.history.undo.len();
    let scene = rig.s.a.editor.scene.animation.rig.clone();
    rig.s.a.execute("operandi.graph.orientation value:vertical");
    assert_eq!(rig.s.a.editor.history.undo.len(), undo_steps);
    assert_eq!(rig.s.a.editor.scene.animation.rig, scene);
}

#[test]
fn schematic_flow_switch_keeps_drags_as_drawn() {
    let mut rig = Rig::compact();
    let piece = rig.piece_key();
    let page = rig.s.a.schematic.page.expect("a page");
    rig.s.a.execute("operandi.graph.orientation value:vertical");
    rig.frame(vec![]);
    let page = match page {
        operandi_core::rigging::schematic_pages::PageId::Saved(_) => page,
        _ => rig.s.a.schematic.page.expect("saved"),
    };
    let arranged = rig.s.a.schematic_page(page).positions[&piece];
    let from = rig.middle_of(&piece);
    let to = from + vec2(40., 0.);
    for events in [
        vec![Event::PointerMoved(from)],
        vec![button(from, LEFT, true, Modifiers::NONE)],
        vec![Event::PointerMoved(from + vec2(FIRST_STEP, 0.))],
        vec![Event::PointerMoved(to)],
        vec![button(to, LEFT, false, Modifiers::NONE)],
        vec![],
    ] {
        rig.frame(events);
    }
    // Places are saved in whole page units (`place_arg`), and node sizes
    // can be fractional (NG-94 pill room): within half a unit.
    assert!((rig.middle_of(&piece) - to).length() < 0.5);
    let saved = rig.s.a.schematic_page(page).positions[&piece];
    assert!((saved[0] - (arranged[0] + 40.)).abs() < 0.5, "{saved:?}");
    assert!((saved[1] - arranged[1]).abs() < 0.5, "{saved:?}");
}

#[test]
fn ng157_switching_compact_and_expanded_is_saved_with_the_page() {
    use operandi_core::rigging::schematic_flow::Display;
    let mut rig = Rig::compact();
    let page = rig.s.a.schematic.page;
    let undo_steps = rig.s.a.editor.history.undo.len();
    rig.s.a.execute("operandi.graph.display display:expanded");
    assert_eq!(
        rig.s.a.page_display(rig.s.a.schematic.page),
        Display::Expanded
    );
    assert!(
        rig.s.a.editor.history.undo.len() > undo_steps,
        "an undo step"
    );
    rig.s.a.execute("app.undo");
    assert_eq!(
        rig.s.a.page_display(rig.s.a.schematic.page.or(page)),
        Display::Compact,
        "{}",
        rig.s.a.status
    );
}

#[test]
fn ng130b_the_shortest_wire_handle_is_the_users_gap() {
    let mut app = crate::tests::box_app();
    assert_eq!(app.wire_spread_of(), 24.);
    app.ui_preferences.arrange_safe_zone = 40;
    assert_eq!(app.wire_spread_of(), 40.);
}
