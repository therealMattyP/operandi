//! Which view a transform tool works in (UVH-01..09, issue #2607): a UV
//! view and a 3D view side by side, driven with real keys and presses.
use super::*;
use crate::tests::{draw, key, pointer};
use crate::uv::uv_editing_tests::uv_app;

const SIZE: Vec2 = vec2(1440., 1000.);

struct Side {
    a: Operandi,
    ctx: Context,
    uv: u32,
    model: u32,
}

impl Side {
    /// A grid with a UV map, one polygon selected, both views open.
    fn new() -> Self {
        let ctx = Context::default();
        let mut a = uv_app(&ctx);
        let uv = a.active_view;
        a.split_view();
        a.toggle_uv_view();
        let model = a.active_view;
        assert!(a.is_uv_view(uv) && !a.is_uv_view(model));
        a.editor.scene.selection.faces = vec![0].into();
        let mut side = Side { a, ctx, uv, model };
        side.frame(vec![]);
        side
    }
    fn frame(&mut self, events: Vec<Event>) {
        draw(&mut self.a, &self.ctx, SIZE, events);
    }
    fn area(&self, view: u32) -> Rect {
        self.a.corner.areas[&view]
    }
    /// A place in `view` with nothing under it.
    fn empty_in(&self, view: u32) -> Pos2 {
        let r = self.area(view);
        // The corner holds the 3D view's axes.
        pos2(r.center().x, r.bottom() - 60.)
    }
    fn rest(&mut self, at: Pos2) {
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![]);
    }
    fn click(&mut self, at: Pos2) {
        self.rest(at);
        self.frame(vec![pointer(at, true, Modifiers::NONE)]);
        self.frame(vec![pointer(at, false, Modifiers::NONE)]);
        self.frame(vec![]);
    }
    fn drag(&mut self, from: Pos2, by: Vec2) {
        self.rest(from);
        self.frame(vec![pointer(from, true, Modifiers::NONE)]);
        for k in 1..=8 {
            self.frame(vec![Event::PointerMoved(from + by * (k as f32 / 8.))]);
        }
        self.frame(vec![pointer(from + by, false, Modifiers::NONE)]);
        self.frame(vec![]);
    }
    /// Over neither view.
    fn panel(&self) -> Pos2 {
        let p = pos2(SIZE.x - 60., SIZE.y / 2.);
        assert!(self.a.corner.areas.values().all(|r| !r.contains(p)));
        p
    }
    fn press_key(&mut self, k: Key) {
        self.frame(vec![key(k)]);
        let mut up = key(k);
        if let Event::Key { pressed, .. } = &mut up {
            *pressed = false;
        }
        self.frame(vec![up]);
    }
    /// Handles in the UV view, and only there (UVH-01), or the reverse.
    #[track_caller]
    fn works_in(&self, view: u32, what: &str) {
        let in_uv = view == self.uv;
        assert_eq!(self.a.uv_tool_live(), in_uv, "{what}: {}", self.a.status);
        assert_eq!(self.a.uv_tool_pivot().is_some(), in_uv, "{what}");
        let handles = self.a.handles(self.a.view_rects[&self.model]);
        assert_eq!(handles.is_empty(), in_uv, "{what}: 3D handles");
    }
    fn uvs(&self) -> Vec<Vec<Option<DVec2>>> {
        self.a.editor.scene.active().unwrap().mesh.uv_maps["Texture"].clone()
    }
    fn points(&self) -> Vec<DVec3> {
        self.a.editor.scene.active().unwrap().mesh.vertices.clone()
    }
}

/// The spec's table: last click, where the pointer rests, how the tool
/// starts, and where it works.
#[test]
fn the_view_under_the_pointer_decides_for_a_key_and_the_clicked_one_for_a_button() {
    for (clicked_uv, over, with_key, in_uv) in [
        (false, Some(true), true, true),
        (true, Some(false), true, false),
        (false, Some(true), false, false),
        (true, Some(false), false, true),
        (true, None, true, true),
        (false, None, true, false),
    ] {
        let what = format!("clicked UV {clicked_uv}, over UV {over:?}, key {with_key}");
        let mut s = Side::new();
        let view = |s: &Side, uv: bool| if uv { s.uv } else { s.model };
        let at = s.empty_in(view(&s, clicked_uv));
        s.click(at);
        s.a.editor.scene.selection.faces = vec![0].into();
        // A click in a panel doesn't reset the clicked view.
        let panel = s.panel();
        s.click(panel);
        let at = over.map_or(panel, |uv| s.empty_in(view(&s, uv)));
        s.rest(at);
        if with_key {
            s.press_key(Key::W);
        } else {
            s.a.execute_from(Source::Button, "Move");
            s.frame(vec![]);
        }
        assert!(s.a.editor.session.live.is_some(), "{what}: {}", s.a.status);
        s.works_in(view(&s, in_uv), &what);
        // UVH-04: moving the pointer changes nothing.
        for uv in [true, false] {
            let at = s.empty_in(view(&s, uv));
            s.rest(at);
            s.works_in(view(&s, in_uv), &what);
        }
    }
}

/// UVH-02 for the other tools and component modes; UVH-06's rows.
#[test]
fn every_transform_tool_starts_where_the_pointer_is() {
    use crate::{live_fields::LiveFields, tool_form::ToolFields};
    for mode in [Mode::Vertex, Mode::Edge, Mode::Polygon] {
        for (k, tool) in [
            (Key::W, Tool::Move),
            (Key::E, Tool::Rotate),
            (Key::R, Tool::Scale),
            (Key::Y, Tool::Transform),
        ] {
            let mut s = Side::new();
            s.a.run(Command::Mode(mode));
            let at = s.empty_in(s.model);
            s.click(at);
            s.a.run(Command::ClearSelection);
            for view in [s.uv, s.model] {
                let at = s.empty_in(view);
                s.rest(at);
                s.press_key(k);
                let live = s.a.editor.session.live.as_ref();
                assert_eq!(live.map(|l| l.tool), Some(tool), "{mode:?}: {}", s.a.status);
                s.works_in(view, &format!("{mode:?} {tool:?}"));
                let form = LiveFields::form(&s.a, &LiveFields::params(&s.a).unwrap());
                let has = |label: &str| form.fields().iter().any(|f| f.row.label == label);
                assert_eq!(has("Tear Off"), view == s.uv, "{tool:?}");
                if tool == Tool::Move {
                    assert_eq!(has("Position U"), view == s.uv);
                }
                s.a.run(Command::Drop);
                s.frame(vec![]);
            }
        }
    }
}

/// UVH-05: a drag works at once in the view it starts in, on that view's
/// values only, also after the tool has changed something in the other.
#[test]
fn a_drag_in_the_other_view_moves_the_tool_over() {
    let mut s = Side::new();
    let (uv_at, model_at) = (s.empty_in(s.uv), s.empty_in(s.model));
    s.rest(uv_at);
    s.press_key(Key::W);
    s.works_in(s.uv, "started over UV");
    let (uvs, points) = (s.uvs(), s.points());
    s.drag(uv_at, vec2(40., -20.));
    assert_ne!(s.uvs(), uvs);
    assert_eq!(s.points(), points);
    let uvs = s.uvs();
    s.drag(model_at, vec2(40., -20.));
    s.works_in(s.model, "dragged in 3D");
    assert_ne!(s.points(), points, "{}", s.a.status);
    assert_eq!(s.uvs(), uvs);
    let points = s.points();
    s.drag(uv_at, vec2(-30., 0.));
    s.works_in(s.uv, "dragged in UV");
    assert_ne!(s.uvs(), uvs);
    assert_eq!(s.points(), points);
    assert_eq!(s.a.editor.scene.selection.faces, vec![0]);
    // Each space's work is its own undo step.
    s.a.run(Command::Drop);
    s.a.run(Command::Undo);
    assert_eq!((s.uvs(), s.points()), (uvs, points));
}

/// UVH-05: a click in empty space puts the handles there.
#[test]
fn a_click_off_the_handles_places_them_in_uv() {
    let mut s = Side::new();
    let (uv_at, model_at) = (s.empty_in(s.uv), s.empty_in(s.model));
    s.rest(model_at);
    s.press_key(Key::W);
    s.works_in(s.model, "started over 3D");
    let (uvs, points) = (s.uvs(), s.points());
    s.click(uv_at);
    s.works_in(s.uv, "clicked in UV");
    let v = s.a.uv_views[&s.uv].clone();
    let placed = s.a.uv_tool_pivot().unwrap();
    assert!(
        (placed - v.to_uv(v.rect, uv_at)).length() < 1e-6,
        "{placed}"
    );
    let live = s.a.editor.session.live.as_ref().unwrap();
    assert_eq!(live.params.delta, DVec3::ZERO);
    assert_eq!(s.a.editor.scene.selection.faces, vec![0]);
    assert_eq!((s.uvs(), s.points()), (uvs, points));
}

/// UVH-09: Element Move has no handles until a press, and each press
/// decides.
#[test]
fn element_move_goes_where_it_is_pressed() {
    let mut s = Side::new();
    let model_at = s.empty_in(s.model);
    s.rest(model_at);
    s.press_key(Key::T);
    let live = s.a.editor.session.live.as_ref().expect("a tool");
    assert_eq!(live.tool, Tool::Tweak);
    assert!(!s.a.uv_tool_live());
    let (uvs, points) = (s.uvs(), s.points());
    let v = s.a.uv_views[&s.uv].clone();
    s.drag(v.to_screen(v.rect, DVec2::splat(0.25)), vec2(30., 0.));
    assert!(s.a.uv_tool_live());
    assert_ne!(s.uvs(), uvs, "{}", s.a.status);
    assert_eq!(s.points(), points);
    let uvs = s.uvs();
    let r = s.a.view_rects[&s.model];
    let camera = s.a.cameras.get(&s.model).unwrap().clone();
    let at = camera.project(DVec3::new(1.5, 0., 1.5), r).unwrap().0;
    s.drag(at, vec2(30., 0.));
    assert!(!s.a.uv_tool_live());
    assert_ne!(s.points(), points, "{}", s.a.status);
    assert_eq!(s.uvs(), uvs);
}

/// Our own choice (not measured): without a UV map the tool stays in 3D.
#[test]
fn a_mesh_without_a_uv_map_keeps_the_tool_in_3d() {
    let mut s = Side::new();
    s.a.editor.scene.active_mut().unwrap().mesh.uv_maps.clear();
    let uv_at = s.empty_in(s.uv);
    s.rest(uv_at);
    s.press_key(Key::W);
    s.works_in(s.model, "started over UV");
    let points = s.points();
    s.drag(uv_at, vec2(40., 0.));
    s.works_in(s.model, "dragged in UV");
    assert_eq!(s.points(), points);
}
