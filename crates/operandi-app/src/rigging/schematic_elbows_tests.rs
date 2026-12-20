//! Wire elbows on the rig Schematic (node graph 1.8, NG-135c, NG-184b):
//! added and removed by double-click, dragged, deleted, moved with both
//! ends, cleared with their wire, and turned with the flow.
use super::schematic_canvas_tests::{FIRST_STEP, Rig, button, key};
use eframe::egui::{Event, Key, Modifiers, PointerButton, Pos2, Vec2, pos2};
use operandi_core::rigging::schematic_elbows::{self, wire_key};

const LEFT: PointerButton = PointerButton::Primary;

impl Rig {
    /// The page's workspace id.
    fn ws(&self) -> u64 {
        self.s.a.editor.scene.animation.rig.workspaces[0].id
    }

    /// The first rig wire between two nodes on the page: its key and ends.
    fn first_wire(&mut self) -> (String, String, String) {
        let page = self.s.a.schematic.page.expect("a page");
        let view = self.s.a.schematic_page(page);
        let w = view
            .schematic
            .wires
            .iter()
            .find(|w| view.positions.contains_key(&w.from) && view.positions.contains_key(&w.to))
            .expect("a wire on the page");
        (
            wire_key(&w.from, &w.from_port, &w.to, &w.to_port),
            w.from.clone(),
            w.to.clone(),
        )
    }

    /// Wire `key`'s saved elbows.
    fn elbows_of(&self, key: &str) -> Vec<[f32; 2]> {
        schematic_elbows::elbows(&self.s.a.editor.scene, self.ws(), key).to_vec()
    }

    /// Sets the first wire's elbows by command: two on one row, well
    /// below the nodes, so the piece between them is straight. Its key.
    fn two_elbows(&mut self) -> String {
        let (k, ..) = self.first_wire();
        let w = &self.s.a.editor.scene.animation.rig.workspaces[0];
        let below = w.nodes.iter().map(|n| n.y).fold(0., f32::max) + 300.;
        let ws = self.ws();
        self.s.a.execute(&format!(
            "operandi.graph.wireElbows workspace:{ws} wire:{{{k}}} points:{{0/{below},400/{below}}}"
        ));
        self.frame(vec![]);
        k
    }

    /// A page point on screen.
    fn screen(&mut self, p: [f32; 2]) -> Pos2 {
        self.frame(vec![]);
        let t = self.s.a.schematic.transform.expect("drawn");
        t.to_screen(pos2(p[0], p[1]))
    }

    fn elbow_drag(&mut self, from: Pos2, by: Vec2) -> Vec<String> {
        let to = from + by;
        let first = from + by.normalized() * FIRST_STEP;
        let mods = self.mods;
        let mut lines = vec![];
        for events in [
            vec![Event::PointerMoved(from)],
            vec![button(from, LEFT, true, mods)],
            vec![Event::PointerMoved(first)],
            vec![Event::PointerMoved(to)],
            vec![button(to, LEFT, false, mods)],
            vec![],
        ] {
            lines.extend(self.frame(events).1);
        }
        lines
    }

    fn elbow_click(&mut self, p: Pos2) -> Vec<String> {
        let mods = self.mods;
        let mut lines = vec![];
        for events in [
            vec![Event::PointerMoved(p)],
            vec![button(p, LEFT, true, mods)],
            vec![button(p, LEFT, false, mods)],
            vec![],
        ] {
            lines.extend(self.frame(events).1);
        }
        lines
    }
}

#[test]
fn ng184b_double_click_on_a_wire_adds_an_elbow_where_it_was_clicked() {
    let mut rig = Rig::new();
    let k = rig.two_elbows();
    let [a, b] = [rig.elbows_of(&k)[0], rig.elbows_of(&k)[1]];
    let mid = rig.screen([(a[0] + b[0]) / 2., a[1]]);
    let undo = rig.s.a.editor.history.undo.len();
    let lines = rig.double_click(mid);
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("operandi.graph.wireElbows ")),
        "{lines:?}"
    );
    let now = rig.elbows_of(&k);
    assert_eq!(now.len(), 3, "{now:?}");
    assert_eq!((now[0], now[2]), (a, b), "goes in between");
    assert!((now[1][0] - (a[0] + b[0]) / 2.).abs() < 2., "{now:?}");
    assert_eq!(rig.s.a.editor.history.undo.len(), undo + 1);
}

#[test]
fn ng184b_double_click_on_an_elbow_removes_it() {
    let mut rig = Rig::new();
    let k = rig.two_elbows();
    let keep = rig.elbows_of(&k)[1];
    let on = rig.screen(rig.elbows_of(&k)[0]);
    rig.double_click(on);
    assert_eq!(rig.elbows_of(&k), vec![keep]);
}

#[test]
fn ng184b_dragging_an_elbow_moves_it_in_one_undo_step() {
    let mut rig = Rig::new();
    let k = rig.two_elbows();
    let [a, b] = [rig.elbows_of(&k)[0], rig.elbows_of(&k)[1]];
    let on = rig.screen(a);
    let zoom = rig.s.a.schematic.transform.expect("drawn").zoom;
    let undo = rig.s.a.editor.history.undo.len();
    let lines = rig.elbow_drag(on, Vec2::new(30., 40.));
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("operandi.graph.wireElbows ")),
        "{lines:?}"
    );
    let now = rig.elbows_of(&k);
    assert!((now[0][0] - a[0] - 30. / zoom).abs() < 1.5, "{now:?}");
    assert!((now[0][1] - a[1] - 40. / zoom).abs() < 1.5, "{now:?}");
    assert_eq!(now[1], b, "the other stays");
    assert_eq!(rig.s.a.editor.history.undo.len(), undo + 1);
}

#[test]
fn ng184b_a_clicked_elbow_goes_with_delete_and_the_wire_stays() {
    let mut rig = Rig::new();
    let k = rig.two_elbows();
    let wires = rig.s.a.editor.scene.animation.rig.clone();
    let keep = rig.elbows_of(&k)[1];
    let on = rig.screen(rig.elbows_of(&k)[0]);
    rig.elbow_click(on);
    assert_eq!(rig.s.a.schematic.selected_elbow, Some((k.clone(), 0)));
    let (_, lines) = rig.frame(vec![key(Key::Delete)]);
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("operandi.graph.wireElbows ")),
        "{lines:?}"
    );
    assert_eq!(rig.elbows_of(&k), vec![keep]);
    let now = &rig.s.a.editor.scene.animation.rig;
    assert_eq!(now.pieces, wires.pieces, "the wire stays");
}

#[test]
fn ng135c_elbows_move_with_both_ends_and_stay_when_one_end_moves() {
    let mut rig = Rig::new();
    let k = rig.two_elbows();
    let (_, from, to) = rig.first_wire();
    let before = rig.elbows_of(&k);
    // One end alone: the elbows stay.
    let on = rig.on_node(&from);
    rig.elbow_drag(on, Vec2::new(0., 30.));
    assert_eq!(rig.elbows_of(&k), before);
    // Both ends together: the elbows follow, in the same undo step.
    let on = rig.on_node(&from);
    rig.elbow_click(on);
    rig.mods = Modifiers::SHIFT;
    let other = rig.on_node(&to);
    rig.elbow_click(other);
    rig.mods = Modifiers::NONE;
    let zoom = rig.s.a.schematic.transform.expect("drawn").zoom;
    let undo = rig.s.a.editor.history.undo.len();
    let on = rig.on_node(&from);
    rig.elbow_drag(on, Vec2::new(40., 20.));
    let now = rig.elbows_of(&k);
    for (n, b) in now.iter().zip(&before) {
        assert!((n[0] - b[0] - 40. / zoom).abs() < 1.5, "{now:?}");
        assert!((n[1] - b[1] - 20. / zoom).abs() < 1.5, "{now:?}");
    }
    assert_eq!(rig.s.a.editor.history.undo.len(), undo + 1);
}

#[test]
fn ng135c_deleting_a_wires_node_clears_its_elbows() {
    let mut rig = Rig::new();
    let k = rig.two_elbows();
    let (_, from, _) = rig.first_wire();
    let on = rig.on_node(&from);
    rig.elbow_click(on);
    rig.frame(vec![Event::PointerMoved(on)]);
    rig.frame(vec![key(Key::Delete)]);
    assert!(rig.elbows_of(&k).is_empty());
}

#[test]
fn ng44_the_flow_switch_turns_elbows_with_the_nodes() {
    let mut rig = Rig::new();
    let k = rig.two_elbows();
    let before = rig.elbows_of(&k);
    rig.s.a.execute("operandi.graph.orientation value:vertical");
    rig.frame(vec![]);
    let turned: Vec<[f32; 2]> = before.iter().map(|p| [p[1], p[0]]).collect();
    assert_eq!(rig.elbows_of(&k), turned);
    rig.s
        .a
        .execute("operandi.graph.orientation value:horizontal");
    rig.frame(vec![]);
    assert_eq!(rig.elbows_of(&k), before);
}

#[test]
fn a_long_wire_is_caught_between_its_sample_points() {
    // Sylvain's QA (2026-12-18): wires were hit only near 17 sample
    // points along each curve piece, so a long one was mostly uncatchable.
    let mut rig = Rig::new();
    let k = rig.two_elbows();
    let [a, b] = [rig.elbows_of(&k)[0], rig.elbows_of(&k)[1]];
    let zoom = rig.s.a.schematic.transform.expect("drawn").zoom;
    // Halfway between the first two samples of the straight piece, 7
    // points off the line: far from every sample, near the line.
    let x = a[0] + (b[0] - a[0]) / 32.;
    let near = rig.screen([x, a[1] + 7. / zoom]);
    let half_gap = (b[0] - a[0]) / 32. * zoom;
    assert!(
        half_gap.hypot(7.) > 10.,
        "the point is clear of the samples"
    );
    rig.double_click(near);
    assert_eq!(rig.elbows_of(&k).len(), 3, "the wire took the double-click");
}
