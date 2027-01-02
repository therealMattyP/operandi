//! A spot in the 3D view that a lesson's step or the MCP Bridge points at:
//! one polygon, edge, point, item or handle. It is found again every frame,
//! so the ring follows it while the view or the mesh moves.
use crate::*;
use serde::{Deserialize, Serialize};

/// Room round a point or a handle.
const SPOT: f32 = 11.;
/// The line round it, and how dark the one below it is.
const LINE: f32 = 3.;
const UNDER: u8 = 130;
/// Room round an item.
const ITEM_ROOM: f32 = 4.;

/// The view a lesson's handles are looked for in when it is checked.
const CHECKED_IN: Rect = Rect::from_min_max(Pos2::ZERO, pos2(1200., 800.));

/// What to mark, as a lesson file writes it: `{"polygon": 5}`. Polygons,
/// edges and points are the active mesh's, counted from 0.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) enum Mark {
    Polygon(u32),
    /// By its two points.
    Edge([u32; 2]),
    Point(u32),
    /// By name.
    Item(String),
    /// By the name its tooltip shows. Of several with one name it is the
    /// top one in the view; "Size 2" is the one below it.
    Handle(String),
}

/// A mark on the screen.
pub(crate) enum Spot {
    /// An outline, closed when it has more than two points.
    Outline(Vec<Pos2>),
    Circle(Pos2, f32),
    Box(Rect),
}

impl Spot {
    /// Draws it, `out` wider than it is while it beats.
    pub(crate) fn draw(&self, painter: &egui::Painter, out: f32, color: Color32) {
        let line = Stroke::new(LINE + out / 2., color);
        // Dark below, so it shows on a selected polygon too.
        let under = Stroke::new(line.width + 2., Color32::from_black_alpha(UNDER));
        for stroke in [under, line] {
            painter.add(match self {
                Spot::Outline(points) if points.len() > 2 => {
                    Shape::closed_line(points.clone(), stroke)
                }
                Spot::Outline(points) => Shape::line(points.clone(), stroke),
                Spot::Circle(at, radius) => Shape::circle_stroke(*at, radius + out, stroke),
                Spot::Box(rect) => {
                    Shape::rect_stroke(rect.expand(out), 4., stroke, StrokeKind::Outside)
                }
            });
        }
    }

    pub(crate) fn bounds(&self) -> Rect {
        match self {
            Spot::Outline(points) => Rect::from_points(points),
            Spot::Circle(at, radius) => Rect::from_center_size(*at, Vec2::splat(radius * 2.)),
            Spot::Box(rect) => *rect,
        }
    }
}

impl Operandi {
    /// Why the scene doesn't have `mark`, if it doesn't. A handle shows only
    /// once its tool is open and drawn, so that isn't looked at.
    pub(crate) fn mark_missing(&self, mark: &Mark) -> Option<String> {
        let scene = &self.editor.scene;
        let mesh = scene.active().map(|item| &item.mesh);
        let point = |i: u32| mesh.is_some_and(|m| (i as usize) < m.vertices.len());
        match mark {
            Mark::Polygon(i) => mesh
                .is_none_or(|m| m.faces.len() <= *i as usize)
                .then(|| format!("the mesh has no polygon {i}")),
            Mark::Edge([a, b]) => {
                let there = mesh.is_some_and(|m| {
                    m.faces.iter().any(|f| {
                        let v = &f.vertices;
                        (0..v.len()).any(|i| {
                            let (from, to) = (v[i], v[(i + 1) % v.len()]);
                            (from, to) == (*a, *b) || (to, from) == (*a, *b)
                        })
                    })
                });
                (!there).then(|| format!("the mesh has no edge from point {a} to point {b}"))
            }
            Mark::Point(i) => (!point(*i)).then(|| format!("the mesh has no point {i}")),
            Mark::Item(name) => (!scene.items.iter().any(|item| item.name == *name))
                .then(|| format!("no item is called {name}")),
            Mark::Handle(name) => name
                .trim()
                .is_empty()
                .then(|| "a handle needs a name".into()),
        }
    }

    /// Where `mark` is in the view `r`; `None` when it isn't there or out of
    /// the picture.
    pub(crate) fn mark_spot(&self, mark: &Mark, r: Rect) -> Option<Spot> {
        if self.mark_missing(mark).is_some() {
            return None;
        }
        let spot = match mark {
            Mark::Polygon(i) => {
                let item = self.editor.scene.active()?;
                let corners = &item.mesh.faces[*i as usize].vertices;
                Spot::Outline(self.points_on_screen(corners, r)?)
            }
            Mark::Edge(ends) => Spot::Outline(self.points_on_screen(ends, r)?),
            Mark::Point(i) => Spot::Circle(self.points_on_screen(&[*i], r)?[0], SPOT),
            Mark::Item(name) => Spot::Box(self.item_on_screen(name, r)?),
            Mark::Handle(name) => Spot::Circle(self.handle_called(name, r)?, SPOT),
        };
        r.intersects(spot.bounds()).then_some(spot)
    }

    /// Why a step that starts now can't be pointed at with `mark`, if it
    /// can't. Handles are looked for from a plain camera, so the person's own
    /// view doesn't matter.
    pub(crate) fn mark_unfit(&mut self, mark: &Mark) -> Option<String> {
        if let Some(missing) = self.mark_missing(mark) {
            return Some(missing);
        }
        let Mark::Handle(name) = mark else {
            return None;
        };
        if !self.handle_preferences.unselected_shown() {
            return None;
        }
        let theirs = std::mem::take(&mut self.camera);
        let found = self.handle_called(name, CHECKED_IN);
        let mut names: Vec<String> = Vec::new();
        for (name, _) in self.named_handles(CHECKED_IN) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        self.camera = theirs;
        let there = if names.is_empty() {
            "no handle shows".into()
        } else {
            format!("there are: {}", names.join(", "))
        };
        found
            .is_none()
            .then(|| format!("no handle is called {name} ({there})"))
    }

    fn points_on_screen(&self, points: &[u32], r: Rect) -> Option<Vec<Pos2>> {
        let scene = &self.editor.scene;
        let item = scene.active()?;
        let world = scene.world_matrix(item.id).ok()?;
        let place = |i: &u32| {
            let at = world.transform_point3(*item.mesh.vertices.get(*i as usize)?);
            self.camera.project(at, r).map(|(p, _)| p)
        };
        points.iter().map(place).collect()
    }

    fn item_on_screen(&self, name: &str, r: Rect) -> Option<Rect> {
        let scene = &self.editor.scene;
        let item = scene.items.iter().find(|item| item.name == name)?;
        let world = scene.world_matrix(item.id).ok()?;
        let mut corners = vec![world.transform_point3(DVec3::ZERO)];
        let mesh = &item.mesh.vertices;
        if let Some(first) = mesh.first() {
            let (least, most) = mesh
                .iter()
                .fold((*first, *first), |(a, b), v| (a.min(*v), b.max(*v)));
            corners = (0..8)
                .map(|i| {
                    let pick = |bit: usize, a: f64, b: f64| if i >> bit & 1 == 0 { a } else { b };
                    world.transform_point3(DVec3::new(
                        pick(0, least.x, most.x),
                        pick(1, least.y, most.y),
                        pick(2, least.z, most.z),
                    ))
                })
                .collect();
        }
        let shown: Vec<Pos2> = corners
            .into_iter()
            .filter_map(|at| self.camera.project(at, r).map(|(p, _)| p))
            .collect();
        (!shown.is_empty()).then(|| Rect::from_points(&shown).expand(ITEM_ROOM + SPOT / 2.))
    }

    fn handle_called(&self, name: &str, r: Rect) -> Option<Pos2> {
        let named = self.named_handles(r);
        let called = |name: &str, nth: usize| {
            let same = named
                .iter()
                .filter(|(n, _)| n.eq_ignore_ascii_case(name.trim()));
            same.map(|(_, at)| *at).nth(nth)
        };
        called(name, 0).or_else(|| {
            let (name, number) = name.trim().rsplit_once(' ')?;
            called(name, number.parse::<usize>().ok()?.checked_sub(1)?)
        })
    }
}
