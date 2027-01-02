//! The UV view on a mesh with a Mesh Stack (#3190, MSU-01..33): it draws and
//! selects on the step the 3D view shows.
use super::*;
use operandi_core::mesh_stack_editor::{OpRef, OpRow};
use std::collections::BTreeSet;

const REDUCE: &str = "poly.reduct.item";
const TRIANGULATE: &str = "pmodel.triangulate.item";
const BASE: usize = 16;
const TRIANGLES: usize = 32;
const REDUCED: usize = 12;

struct Stacked {
    app: Operandi,
    item: u64,
    reduce: u64,
    triangulate: u64,
    r: Rect,
    view: UvView,
}

impl Stacked {
    /// A 4 x 4 UV-mapped grid under Triangulate (32), then Polygon Reduce
    /// (to 12).
    fn new() -> Self {
        let mut app = Operandi::empty();
        app.run(Command::NewMesh);
        app.editor.scene.active_mut().unwrap().mesh = speed_tests::big_uv_grid(4).into();
        let item = app.editor.scene.active().unwrap().id;
        let mut add = |kind: &str| {
            assert!(app.run_ok(Command::MeshOpCreate(kind.into())), "{kind}");
            app.editor.meshop_row.unwrap().op.unwrap()
        };
        let (triangulate, reduce) = (add(TRIANGULATE), add(REDUCE));
        let values = serde_json::json!({ "number": REDUCED });
        app.run(Command::MeshOpSet {
            op: OpRef { item, op: reduce },
            values: values.as_object().unwrap().clone(),
        });
        app.run(Command::Mode(Mode::Polygon));
        let mut stacked = Self {
            app,
            item,
            reduce,
            triangulate,
            r: Rect::from_min_size(Pos2::ZERO, vec2(600., 600.)),
            view: UvView::default(),
        };
        stacked.pick(None);
        stacked
    }

    fn pick(&mut self, op: Option<u64>) {
        let item = self.item;
        let row = op.map(|op| OpRow { item, op: Some(op) });
        self.app.run(Command::MeshOpSelect(row));
    }

    fn edit_base(&mut self, on: bool) {
        let item = self.item;
        self.app.run(Command::MeshOpEditBase { item, on });
    }

    fn data(&self) -> std::rc::Rc<uv_cache::UvData> {
        let shown = self.app.uv_shown().unwrap();
        shown.data(&self.app.uv_map_on(&shown).unwrap())
    }

    fn polygons(&self) -> usize {
        self.data().geometry.polygons.len()
    }

    fn result(&self) -> usize {
        let result = self.app.editor.stack_result(self.item).unwrap();
        result.mesh.faces.len()
    }

    fn click(&mut self, at: DVec2, mods: Modifiers) {
        let at = self.view.to_screen(self.r, at);
        self.app.uv_view_click(self.r, &self.view, at, mods);
    }

    /// What the 3D view shows selected.
    fn picked(&self) -> operandi_core::Selection {
        let pick = operandi_core::evaluate::Purpose::Pick;
        self.app.editor.evaluated(pick).selection.clone()
    }

    fn base_uvs(&self) -> Vec<Vec<Option<DVec2>>> {
        let mesh = &self.app.editor.scene.active().unwrap().mesh;
        mesh.uv_maps["Texture"].iter().map(|r| r.to_vec()).collect()
    }
}

fn middle(corners: &[DVec2]) -> DVec2 {
    corners.iter().sum::<DVec2>() / corners.len() as f64
}

/// MSU-01, MSU-10, MSU-11: each pick draws one level, whatever the ghost does.
#[test]
fn the_uv_view_draws_the_picked_step() {
    let mut s = Stacked::new();
    assert_eq!(s.result(), REDUCED);
    assert_eq!(s.polygons(), REDUCED, "the mesh: the finished result");
    s.pick(Some(s.reduce));
    assert_eq!(s.polygons(), REDUCED, "the top step");
    s.pick(Some(s.triangulate));
    assert_eq!(s.polygons(), TRIANGLES, "a lower step");
    s.app.editor.set_ghosted_view(s.item, false);
    assert_eq!(s.polygons(), s.result(), "Ghosted view off");
    s.app.editor.set_ghosted_view(s.item, true);
    s.edit_base(true);
    assert_eq!(s.polygons(), BASE, "Base Mesh");
    s.edit_base(false);
    s.app.run(Command::Mode(Mode::Item));
    s.pick(None);
    assert_eq!(s.polygons(), s.result(), "Item mode");
}

/// MSU-02, and the same level is worked out once, not every frame.
#[test]
fn the_uv_view_follows_the_stack() {
    let mut s = Stacked::new();
    assert!(std::rc::Rc::ptr_eq(&s.data(), &s.data()));
    let op = OpRef {
        item: s.item,
        op: s.reduce,
    };
    s.app.run(Command::MeshOpEnable { op, on: false });
    assert_eq!(s.polygons(), TRIANGLES);
    s.app.run(Command::MeshOpEnable { op, on: true });
    assert_eq!(s.polygons(), REDUCED);
    let values = serde_json::json!({ "number": 8 });
    let values = values.as_object().unwrap().clone();
    s.app.run(Command::MeshOpSet { op, values });
    assert_eq!(s.polygons(), 8);
}

/// MSU-20, MSU-21: every polygon of each level can be clicked, and the 3D
/// view shows that one selected.
#[test]
fn clicks_select_the_polygons_the_uv_view_draws() {
    let mut s = Stacked::new();
    for row in [None, Some(s.triangulate)] {
        s.pick(row);
        for (face, _, corners) in s.data().geometry.polygons.clone() {
            s.click(middle(&corners), Modifiers::NONE);
            assert_eq!(*s.picked().faces, [face], "{row:?}");
            assert_eq!(*s.app.uv_selection().faces, [face]);
        }
    }
    let faces = s.data().geometry.polygons.clone();
    s.click(middle(&faces[2].2), Modifiers::SHIFT);
    assert_eq!(s.picked().faces.len(), 2, "Shift adds");
    s.click(middle(&faces[2].2), Modifiers::CTRL);
    assert_eq!(s.picked().faces.len(), 1, "Ctrl removes");
    let base = &s.app.editor.scene.selection;
    assert!(base.faces.is_empty(), "the Base Mesh's own stays empty");
}

/// MSU-22: points, edges and painting over polygons.
#[test]
fn points_edges_and_painting_select_on_the_result() {
    let mut s = Stacked::new();
    s.pick(Some(s.triangulate));
    let (_, points, corners) = s.data().geometry.polygons[BASE + 4].clone();
    s.app.run(Command::Mode(Mode::Vertex));
    s.click(corners[0], Modifiers::NONE);
    assert_eq!(*s.picked().vertices, [points[0]]);
    assert!(s.app.uv_selection().uv_copy_picks().is_some());
    s.app.run(Command::Mode(Mode::Edge));
    s.click((corners[0] + corners[1]) / 2., Modifiers::NONE);
    let edge = (points[0].min(points[1]), points[0].max(points[1]));
    assert_eq!(*s.picked().edges, [edge]);
    assert!(s.app.uv_selection().uv_edge_picks("Texture").is_some());
    s.app.run(Command::Mode(Mode::Polygon));
    let polygons = s.data().geometry.polygons.clone();
    for (face, _, corners) in polygons.into_iter().take(3) {
        let at = s.view.to_screen(s.r, middle(&corners));
        s.app.uv_paint_at(s.r, &s.view, at, false);
        assert!(s.picked().faces.contains(&face));
    }
    assert_eq!(s.picked().faces.len(), 3);
}

/// UVV-04 on the shown level: a double-click takes the whole UV island.
#[test]
fn a_double_click_selects_the_island_on_the_result() {
    let mut s = Stacked::new();
    s.view.double_click = true;
    let view = s.app.active_view;
    s.app.uv_views.insert(view, UvView::default());
    let (_, _, corners) = s.data().geometry.polygons[0].clone();
    s.click(middle(&corners), Modifiers::NONE);
    assert_eq!(s.picked().faces.len(), REDUCED, "{}", s.app.status);
}

impl Stacked {
    /// A right-button box over the UV corners `a` and `b`.
    fn lasso(&mut self, a: DVec2, b: DVec2, mods: Modifiers) {
        let path = [a, b].map(|p| self.view.to_screen(self.r, p));
        self.app.uv_lasso(self.r, &self.view, &path, mods);
    }

    /// How far the square grid reaches in U and V, from 0.
    fn size(&self) -> f64 {
        let polygons = &self.data().geometry.polygons;
        let all: Vec<DVec2> = polygons.iter().flat_map(|p| p.2.clone()).collect();
        bounds(&all).1.x
    }

    /// A plain freehand loop through these UVs, let go at the last one.
    fn draw(&mut self, loop_: &[DVec2]) {
        let path: Vec<Pos2> = loop_
            .iter()
            .map(|&p| self.view.to_screen(self.r, p))
            .collect();
        self.app
            .uv_lasso(self.r, &self.view, &path, Modifiers::NONE);
    }
}

/// Just outside everything the test grid maps (0 to 1).
const AROUND: [DVec2; 2] = [DVec2::splat(-0.1), DVec2::splat(1.1)];

fn bounds(corners: &[DVec2]) -> (DVec2, DVec2) {
    let low = corners.iter().copied().reduce(DVec2::min).unwrap();
    let high = corners.iter().copied().reduce(DVec2::max).unwrap();
    (low, high)
}

/// MSU-24, MSU-25, MSU-26: a box takes the shown step's polygons that are
/// wholly inside it; Shift adds and Ctrl removes.
#[test]
fn a_rectangle_lasso_selects_polygons_on_the_result() {
    let mut s = Stacked::new();
    s.app.lasso_style = lasso::Style::Rectangle;
    for (row, count) in [(None, REDUCED), (Some(s.triangulate), TRIANGLES)] {
        s.pick(row);
        let polygons = s.data().geometry.polygons.clone();
        let (low, high) = bounds(&polygons[0].2);
        let margin = DVec2::splat(1e-3);
        let inside =
            |(a, b): (DVec2, DVec2)| a.cmpge(low - margin).all() && b.cmple(high + margin).all();
        let held = polygons.iter().filter(|p| inside(bounds(&p.2))).count();
        assert!(held < count, "the small box leaves some out");
        s.app.run(Command::ClearSelection);
        s.lasso(low + margin, high - margin, Modifiers::NONE);
        assert!(s.picked().faces.is_empty(), "partly inside");
        s.lasso(low - margin, high + margin, Modifiers::NONE);
        assert_eq!(s.picked().faces.len(), held, "{row:?}");
        s.lasso(AROUND[0], AROUND[1], Modifiers::SHIFT);
        assert_eq!(s.picked().faces.len(), count, "Shift adds");
        s.lasso(low - margin, high + margin, Modifiers::CTRL);
        assert_eq!(s.picked().faces.len(), count - held, "Ctrl removes");
    }
}

/// MSU-25..29a: an open freehand loop closes with a straight line and takes
/// what has every corner inside. Plain replaces, and each mode keeps its own.
#[test]
fn a_freehand_lasso_selects_in_every_mode_on_the_result() {
    let mut s = Stacked::new();
    assert_eq!(s.app.lasso_style, lasso::Style::Freeform, "the default");
    // Three sides drawn; the fourth, a slant across the grid, closes it.
    let size = s.size();
    let (near, far) = (-0.1 * size, 1.23 * size);
    let (a, b, c) = (
        DVec2::new(far, near),
        DVec2::splat(near),
        DVec2::new(near, far),
    );
    let inside = |p: DVec2| p.x + p.y < near + far;
    for row in [None, Some(s.triangulate)] {
        s.pick(row);
        let polygons = s.data().geometry.polygons.clone();
        let mut faces = Vec::new();
        let (mut edges, mut points) = (BTreeSet::new(), BTreeSet::new());
        let (mut all_edges, mut all_points) = (BTreeSet::new(), BTreeSet::new());
        for (face, v, q) in &polygons {
            if q.iter().all(|&p| inside(p)) {
                faces.push(*face);
            }
            for i in 0..v.len() {
                let j = (i + 1) % v.len();
                let edge = (v[i].min(v[j]), v[i].max(v[j]));
                all_edges.insert(edge);
                all_points.insert(v[i]);
                if inside(q[i]) {
                    points.insert(v[i]);
                    if inside(q[j]) {
                        edges.insert(edge);
                    }
                }
            }
        }
        assert!(!faces.is_empty() && faces.len() < polygons.len());
        assert!(!edges.is_empty() && edges.len() < all_edges.len());
        assert!(!points.is_empty() && points.len() < all_points.len());
        for mode in [Mode::Polygon, Mode::Edge, Mode::Vertex] {
            s.app.run(Command::Mode(mode));
            s.draw(&[
                AROUND[0],
                DVec2::new(1.1, -0.1),
                AROUND[1],
                DVec2::new(-0.1, 1.1),
            ]);
            s.draw(&[a, b, c]);
        }
        for mode in [Mode::Polygon, Mode::Edge, Mode::Vertex] {
            s.app.run(Command::Mode(mode));
            let picked = s.picked();
            match mode {
                Mode::Polygon => assert_eq!(sorted(&picked.faces), faces, "{row:?}"),
                Mode::Edge => assert_eq!(sorted(&picked.edges), sorted(&edges), "{row:?}"),
                _ => assert_eq!(sorted(&picked.vertices), sorted(&points), "{row:?}"),
            }
        }
        s.app.run(Command::Mode(Mode::Polygon));
    }
}

fn sorted<'a, T: Copy + Ord + 'a>(ids: impl IntoIterator<Item = &'a T>) -> Vec<T> {
    let mut ids: Vec<T> = ids.into_iter().copied().collect();
    ids.sort_unstable();
    ids
}

/// MSU-Q01: the round styles aren't measured on a stack's result, so they
/// pick nothing and say so. The Base Mesh takes them.
#[test]
fn round_lassos_wait_on_a_stacks_result() {
    let mut s = Stacked::new();
    let grid = (DVec2::ZERO, DVec2::splat(s.size()));
    for style in [lasso::Style::Circle, lasso::Style::Ellipse] {
        s.app.lasso_style = style;
        s.app.status.clear();
        s.lasso(grid.0, grid.1, Modifiers::NONE);
        assert_eq!(s.app.uv_selection().component_count(), 0);
        assert_eq!(s.app.status, LASSO_ON_STACK);
    }
    s.edit_base(true);
    s.lasso(grid.0, grid.1, Modifiers::NONE);
    assert!(s.app.uv_selection().component_count() > 0);
}

/// MSU-32, MSU-33: UVs change on the Base Mesh only, and the result follows.
#[test]
fn uvs_are_edited_on_the_base_mesh_only() {
    use operandi_core::uv_edit::{Grouping, IslandOp, IslandRule, UvAxis};
    let flip = || {
        Command::UvIsland(IslandOp {
            rule: IslandRule::Flip { axis: UvAxis::U },
            grouping: Grouping::Entire,
        })
    };
    let mut s = Stacked::new();
    let before = s.base_uvs();
    let corners = s.data().geometry.polygons[0].2.clone();
    s.click(middle(&corners), Modifiers::NONE);
    assert!(!s.app.run_ok(flip()));
    assert_eq!(s.base_uvs(), before);
    s.edit_base(true);
    let corners = s.data().geometry.polygons[0].2.clone();
    s.click(middle(&corners), Modifiers::NONE);
    assert!(s.app.run_ok(flip()), "{}", s.app.status);
    assert_ne!(s.base_uvs(), before);
    let old = Stacked::new().data().geometry.polygons.clone();
    s.edit_base(false);
    s.pick(None);
    assert_ne!(s.data().geometry.polygons, old);
}

/// MSU-30, MSU-31: Move doesn't turn on over a stack's result, the picks
/// stay and clicks go on selecting. In Item mode it moves the item.
#[test]
fn move_is_refused_on_a_stacks_result() {
    let mut s = Stacked::new();
    let polygons = s.data().geometry.polygons.clone();
    s.click(middle(&polygons[0].2), Modifiers::NONE);
    s.app.run(Command::Activate(Tool::Move));
    s.app.sync_uv_tool_space(true);
    assert!(s.app.editor.session.live.is_none());
    let refused = operandi_core::mesh_stack_editor::DIRECT_EDIT_REFUSED;
    assert_eq!(s.app.status, refused);
    assert_eq!(*s.picked().faces, [polygons[0].0]);
    s.click(middle(&polygons[1].2), Modifiers::NONE);
    assert_eq!(*s.picked().faces, [polygons[1].0]);
    s.app.run(Command::Mode(Mode::Item));
    s.app.run(Command::Activate(Tool::Move));
    s.app.sync_uv_tool_space(true);
    assert!(s.app.editor.session.live.is_some());
    s.app.run(Command::Cancel);
    s.app.run(Command::Mode(Mode::Polygon));
    s.edit_base(true);
    s.click(middle(&polygons[0].2), Modifiers::NONE);
    s.app.run(Command::Activate(Tool::Move));
    s.app.sync_uv_tool_space(true);
    assert!(s.app.uv_tool_live(), "the Base Mesh's UVs move (MSU-33)");
}
