//! Screen-space Center and Pivot markers (CP-11/12, UIC-01): every item's
//! in the mark's own mode, where clicking one picks the item, and those a
//! view's Show Pivots and Show Centers ask for (GS-44), which only draw.
use super::*;
use crate::view_display::MarkShow;

const MARKER_RADIUS: f32 = 5.;
const MARKER_PICK_RADIUS: f32 = 10.;
const MARKER_STROKE: f32 = 1.5;

impl Operandi {
    fn item_frame_markers<'a>(
        &'a self,
        scene: &'a operandi_core::Scene,
        r: Rect,
    ) -> impl Iterator<Item = (u64, Pos2, f64)> + 'a {
        let mode = scene.selection.mode;
        scene.items.iter().filter_map(move |item| {
            if !mode.edits_item_frame() || !scene.shows(item) || item.environment.is_some() {
                return None;
            }
            let frame = scene.item_frame(item.id, mode).ok()?;
            let (point, depth) = self.camera.project(frame.w_axis.truncate(), r)?;
            r.contains(point).then_some((item.id, point, depth))
        })
    }

    pub(super) fn pick_item_frame_marker(&self, point: Pos2, r: Rect) -> Option<u64> {
        let scene = self
            .editor
            .before_replicators(operandi_core::evaluate::Purpose::Pick);
        self.pick_item_frame_marker_on(&scene, point, r)
    }

    fn pick_item_frame_marker_on(
        &self,
        scene: &operandi_core::Scene,
        point: Pos2,
        r: Rect,
    ) -> Option<u64> {
        self.item_frame_markers(scene, r)
            .filter(|&(id, at, _)| {
                point.distance(at) <= MARKER_PICK_RADIUS
                    && scene
                        .item(id)
                        .is_some_and(|item| item.is_viewport_selectable())
            })
            .min_by(|a, b| {
                point
                    .distance_sq(a.1)
                    .total_cmp(&point.distance_sq(b.1))
                    .then_with(|| a.2.total_cmp(&b.2))
            })
            .map(|(id, _, _)| id)
    }

    pub(super) fn draw_item_frame_markers(&self, painter: &Painter, r: Rect, hover: Option<Pos2>) {
        let mode = self.editor.scene.selection.mode;
        let drawing = &self.display.settings.drawing;
        let shows = drawing.pivots != MarkShow::None || drawing.centers != MarkShow::None;
        if !(mode.edits_item_frame() || shows) || self.playblasting() {
            return;
        }
        let scene = self
            .editor
            .before_replicators(operandi_core::evaluate::Purpose::Pick);
        let hovered = hover
            .filter(|_| self.editor.session.live.is_none())
            .and_then(|p| self.pick_item_frame_marker_on(&scene, p, r));
        let selected: std::collections::BTreeSet<_> = scene.selected_items().into_iter().collect();
        let lit = |id| selected.contains(&id) || hovered == Some(id);
        for (id, point, _) in self.item_frame_markers(&scene, r) {
            self.draw_item_frame_marker(painter, r, &scene, (id, mode), point, lit(id));
        }
        for kind in [Mode::Pivot, Mode::Center] {
            if kind == mode {
                continue;
            }
            for id in self.shown_marks(&scene, kind) {
                let at = scene
                    .item_frame(id, kind)
                    .ok()
                    .and_then(|frame| self.camera.project(frame.w_axis.truncate(), r))
                    .filter(|(point, _)| r.contains(*point));
                if let Some((point, _)) = at {
                    self.draw_item_frame_marker(painter, r, &scene, (id, kind), point, lit(id));
                }
            }
        }
    }

    /// The items whose `kind` mark (Pivot or Center) this view shows outside
    /// that mode: Show Pivots and Show Centers (GS-44c).
    fn shown_marks(&self, scene: &operandi_core::Scene, kind: Mode) -> Vec<u64> {
        let drawing = &self.display.settings.drawing;
        let show = if kind == Mode::Pivot {
            drawing.pivots
        } else {
            drawing.centers
        };
        let drawn = |item: &operandi_core::Item| {
            let kind_shown = if item.camera.is_some() {
                drawing.cameras
            } else if item.light.is_some() {
                drawing.lights
            } else {
                true
            };
            item.environment.is_none()
                && scene.shows(item)
                && scene.drawn_in_viewport(item.id, kind_shown)
        };
        match show {
            MarkShow::None => Vec::new(),
            // A selected camera or light the view hides has no mark either.
            MarkShow::Selected => scene
                .selected_items()
                .into_iter()
                .filter(|&id| scene.item(id).is_some_and(drawn))
                .collect(),
            MarkShow::All => scene
                .items
                .iter()
                .filter(|item| drawn(item))
                .map(|item| item.id)
                .collect(),
        }
    }

    /// One mark at `point`: a diamond for a pivot, with a line to the item's
    /// center, or a circle for a center.
    fn draw_item_frame_marker(
        &self,
        painter: &Painter,
        r: Rect,
        scene: &operandi_core::Scene,
        (id, kind): (u64, Mode),
        point: Pos2,
        lit: bool,
    ) {
        let color = if lit {
            theme::chrome::active()
        } else {
            theme::text()
        };
        let stroke = Stroke::new(MARKER_STROKE, color);
        if kind != Mode::Pivot {
            painter.circle_stroke(point, MARKER_RADIUS, stroke);
            return;
        }
        if let Ok(center) = scene.item_frame(id, Mode::Center)
            && let Some((at, _)) = self.camera.project(center.w_axis.truncate(), r)
        {
            painter.line_segment([at, point], stroke);
        }
        let offsets = [
            vec2(0., -MARKER_RADIUS),
            vec2(MARKER_RADIUS, 0.),
            vec2(0., MARKER_RADIUS),
            vec2(-MARKER_RADIUS, 0.),
        ];
        painter.add(Shape::closed_line(
            offsets.map(|offset| point + offset).to_vec(),
            stroke,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn center_and_pivot_markers_pick_items_and_setup_opens_the_shared_dialog() {
        let mut app = Operandi::empty();
        app.run(Command::NewMesh);
        let id = app.editor.scene.active().unwrap().id;
        app.execute("Center");
        assert_eq!(
            app.editor.scene.selection.mode,
            Mode::Center,
            "{}",
            app.status
        );
        let r = Rect::from_min_size(Pos2::ZERO, vec2(640., 480.));
        let p = app.camera.project(DVec3::ZERO, r).unwrap().0;
        assert_eq!(app.pick_item_frame_marker(p, r), Some(id));
        assert_eq!(app.pick_component(p, r), Some((id, Component::Item)));
        app.execute("Pivot");
        assert_eq!(
            app.editor.scene.selection.mode,
            Mode::Pivot,
            "{}",
            app.status
        );
        app.execute("operandi.transform.setPosition");
        assert!(
            matches!(
                app.set_position,
                Some(crate::set_position_dialog::PositionDialog::Frame(_))
            ),
            "{}",
            app.status
        );
    }

    /// GS-44c: which items each choice shows, and that cameras follow the
    /// view's Show Cameras.
    #[test]
    fn show_pivots_picks_the_items_and_centers_are_their_own_choice() {
        let mut app = Operandi::empty();
        app.run(Command::NewMesh);
        let first = app.editor.scene.active().unwrap().id;
        app.run(Command::NewMesh);
        let second = app.editor.scene.active().unwrap().id;
        app.execute("item.create camera");
        let camera = app
            .editor
            .scene
            .items
            .iter()
            .find(|i| i.camera.is_some())
            .expect("a camera")
            .id;
        app.editor.scene.selection.item = Some(second);
        app.editor.scene.selection.also.clear();
        let marks = |app: &Operandi, kind| app.shown_marks(&app.editor.scene, kind);
        assert!(marks(&app, Mode::Pivot).is_empty(), "None to start with");
        for mode in [Mode::Item, Mode::Vertex, Mode::Edge, Mode::Polygon] {
            app.editor.scene.selection.mode = mode;
            app.display.settings.drawing.pivots = MarkShow::Selected;
            assert_eq!(marks(&app, Mode::Pivot), [second]);
            app.display.settings.drawing.pivots = MarkShow::All;
            let all = marks(&app, Mode::Pivot);
            assert!(all.contains(&first) && all.contains(&second), "{all:?}");
            assert!(!all.contains(&camera), "Show Cameras is off");
        }
        assert!(marks(&app, Mode::Center).is_empty());
        app.display.settings.drawing.cameras = true;
        assert!(marks(&app, Mode::Pivot).contains(&camera));
    }

    /// GS-44a, GS-44d: the setting draws in Item mode, and its marks don't
    /// take clicks.
    #[test]
    fn shown_marks_draw_without_taking_clicks() {
        let mut app = Operandi::empty();
        app.run(Command::NewMesh);
        app.execute("Item");
        let r = Rect::from_min_size(Pos2::ZERO, vec2(640., 480.));
        let shapes = |app: &Operandi| {
            let ctx = Context::default();
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                let painter = ctx.layer_painter(egui::LayerId::background());
                app.draw_item_frame_markers(&painter, r, None);
            });
            output.shapes.len()
        };
        let none = shapes(&app);
        app.execute("operandi.view3d.showCenters All");
        assert_eq!(app.display.settings.drawing.centers, MarkShow::All);
        assert_eq!(shapes(&app), none + 1, "one circle");
        app.execute("operandi.view3d.showPivots Selected");
        assert_eq!(shapes(&app), none + 3, "a diamond and its line too");
        let p = app.camera.project(DVec3::ZERO, r).unwrap().0;
        assert_eq!(app.pick_item_frame_marker(p, r), None);
        app.execute("operandi.view3d.showCenters None");
        app.execute("operandi.view3d.showPivots None");
        assert_eq!(shapes(&app), none);
    }
}
