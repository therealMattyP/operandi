//! Hidden polygons in the UV view (#3210, rules UVH-01..21).
use super::*;
use operandi_core::{ElementKind, ElementOp};
use std::rc::Rc;

/// Polygons along one side of the test's square grid, all one island.
const N: u32 = 4;

struct Grid {
    app: Operandi,
    view: UvView,
    r: Rect,
}

/// A view that shows each grid square 180 pixels wide.
fn close_up() -> UvView {
    UvView {
        center: DVec2::splat(0.036),
        zoom: 10_000.,
        ..UvView::default()
    }
}

impl Grid {
    /// The grid with `faces` hidden, in `mode` with nothing selected.
    fn new(faces: &[u32], mode: Mode) -> Self {
        let mut app = Operandi::empty();
        app.run(Command::NewMesh);
        app.editor.scene.active_mut().unwrap().mesh = speed_tests::big_uv_grid(N).into();
        let mut grid = Grid {
            app,
            view: close_up(),
            r: Rect::from_min_size(Pos2::ZERO, vec2(800., 800.)),
        };
        grid.hide(faces);
        grid.app.run(Command::Mode(mode));
        grid.app.run(Command::ClearSelection);
        grid
    }

    fn hide(&mut self, faces: &[u32]) {
        self.app.run(Command::Mode(Mode::Polygon));
        let edit = |op| Command::EditElements {
            kind: ElementKind::Hide,
            op,
        };
        self.app.run(edit(ElementOp::Clear));
        if !faces.is_empty() {
            self.app.editor.scene.selection.faces = faces.to_vec().into();
            self.app.run(edit(ElementOp::Selected));
        }
    }

    fn data(&self) -> Rc<uv_cache::UvData> {
        uv_cache::uv_data(self.app.editor.scene.active().unwrap(), "Texture")
    }

    /// The screen spot `i`, `j` grid squares from the UV view's origin.
    fn at(&self, i: f64, j: f64) -> Pos2 {
        let square = self.data().bounds[0].1;
        self.view.to_screen(self.r, square * DVec2::new(i, j))
    }

    fn hit(&self, i: f64, j: f64) -> Option<Component> {
        let hit = self.app.uv_hit(self.r, &self.view, self.at(i, j));
        hit.map(|(component, _)| component)
    }

    fn lasso(&mut self, from: f64, to: f64) -> &operandi_core::Selection {
        let path = [self.at(from, from), self.at(to, to)];
        self.app.lasso_style = lasso::Style::Rectangle;
        let mods = egui::Modifiers::NONE;
        self.app.uv_lasso(self.r, &self.view, &path, mods);
        &self.app.editor.scene.selection
    }
}

/// The corner block of four polygons at the origin.
const BLOCK: [u32; 4] = [0, 1, N, N + 1];

#[test]
fn hidden_polygons_are_not_drawn_and_shared_edges_stay() {
    let mut grid = Grid::new(&[], Mode::Polygon);
    let all = grid.data();
    grid.hide(&BLOCK);
    let data = grid.data();
    let g = &data.geometry;
    // Of the block's 12 edges and 9 points, its 4 edges and 5 points
    // towards the rest stay (UVH-01, UVH-03).
    assert_eq!(g.wire.len(), all.geometry.wire.len() - 8);
    assert_eq!(data.point_copies().len(), all.point_copies().len() - 4);
    let everything = data.visible(DVec2::splat(-1.), DVec2::splat(2.));
    assert!(everything.eq((0..16).filter(|k| !BLOCK.contains(&(*k as u32)))));
    // They don't turn into borders (UVH-05).
    assert_eq!(g.borders.len(), all.geometry.borders.len() - 4);
    assert!(g.seams.is_empty());
    grid.hide(&[]);
    assert_eq!(grid.data().geometry.wire, all.geometry.wire);
}

#[test]
fn a_seam_beside_a_hidden_polygon_stays_a_seam() {
    let mut grid = Grid::new(&[], Mode::Polygon);
    let item = grid.app.editor.scene.active_mut().unwrap();
    for uv in item.mesh.uv_maps.get_mut("Texture").unwrap()[0].iter_mut() {
        *uv = uv.map(|p| p - DVec2::splat(0.5));
    }
    assert_eq!(grid.data().geometry.seams.len(), 4);
    grid.hide(&[0]);
    let data = grid.data();
    assert_eq!(data.geometry.seams.len(), 2);
    // Point 1 is on the seam, point 2 isn't.
    assert!(data.is_split(1) && !data.is_split(2));
}

#[test]
fn clicks_and_lassos_miss_what_only_hidden_polygons_have() {
    // Polygons: the middle of a hidden and of a visible one.
    let mut grid = Grid::new(&BLOCK, Mode::Polygon);
    assert_eq!(grid.hit(0.5, 0.5), None);
    assert_eq!(grid.hit(2.5, 0.5), Some(Component::Polygon(2)));
    assert!(grid.lasso(-0.2, 2.2).faces.is_empty());
    // Edges: inside the block, then the one it shares (UVH-11).
    let mut grid = Grid::new(&BLOCK, Mode::Edge);
    assert_eq!(grid.hit(1., 0.5), None);
    assert_eq!(grid.hit(2., 0.5), Some(Component::Edge(2, N + 3)));
    assert_eq!(grid.lasso(-0.2, 2.2).edges.len(), 4);
    // Points (UVH-15).
    let mut grid = Grid::new(&BLOCK, Mode::Vertex);
    let copy = |i, j| grid.app.uv_copy_hit(grid.r, &grid.view, grid.at(i, j));
    assert_eq!(copy(1., 1.), None);
    assert_eq!(copy(2., 1.).unwrap().point, N + 3);
    assert_eq!(grid.lasso(-0.2, 2.2).vertices.len(), 5);
}

/// UVH-20, UVH-21: a hidden column still joins the two halves it parts.
#[test]
fn an_island_cut_by_hidden_polygons_is_selected_on_both_sides() {
    let column: Vec<u32> = (0..N).map(|j| j * N + 1).collect();
    let mut grid = Grid::new(&column, Mode::Polygon);
    let at = grid.at(0.5, 0.5);
    let mods = egui::Modifiers::NONE;
    grid.app.uv_view_click(grid.r, &close_up(), at, mods);
    let second = UvView {
        double_click: true,
        ..close_up()
    };
    grid.app.uv_view_click(grid.r, &second, at, mods);
    let mut faces = grid.app.editor.scene.selection.faces.to_vec();
    faces.sort_unstable();
    let shown: Vec<u32> = (0..N * N).filter(|f| !column.contains(f)).collect();
    assert_eq!(faces, shown);
}

/// UVH-41, UVH-43: Overlap leaves hidden polygons out, the coverage doesn't.
#[test]
fn overlap_ignores_hidden_polygons_and_coverage_counts_them() {
    let mut grid = Grid::new(&[], Mode::Polygon);
    let item = grid.app.editor.scene.active_mut().unwrap();
    let rows = item.mesh.uv_maps.get_mut("Texture").unwrap();
    rows[15] = rows[0].clone();
    let all = grid.data();
    let over = |data: &uv_cache::UvData| -> Vec<usize> {
        let marks = data.overlap().iter().enumerate();
        marks.filter(|(_, o)| **o).map(|(k, _)| k).collect()
    };
    assert_eq!(over(&all), [0, 15]);
    grid.hide(&[15]);
    assert!(over(&grid.data()).is_empty());
    assert_eq!(grid.data().coverage(), all.coverage());
}

/// UVH-40: A frames what is shown, and the 0-1 tile when nothing is.
#[test]
fn framing_counts_only_visible_polygons() {
    let all: Vec<u32> = (0..N * N).collect();
    let column: Vec<u32> = (0..N).map(|j| j * N).collect();
    let mut grid = Grid::new(&[], Mode::Polygon);
    grid.app.toggle_uv_view();
    let view = grid.app.active_view;
    let square = grid.data().bounds[0].1.x;
    for (hide, middle) in [(vec![], 2. * square), (column, 2.5 * square), (all, 0.5)] {
        grid.hide(&hide);
        assert!(grid.app.uv_view_frame(false));
        let center = grid.app.uv_views[&view].center.x;
        assert!((center - middle).abs() < 1e-9, "{center} {middle}");
    }
    // Everything hidden leaves the view empty (UVH-50).
    assert!(grid.data().geometry.wire.is_empty());
}

/// UVH-30, UVH-31: a hidden polygon keeps its UVs when a point it shares
/// moves, so the UVs part there.
#[test]
fn moving_a_shared_point_leaves_the_hidden_polygon_alone() {
    for hide in [false, true] {
        let mut grid = Grid::new(if hide { &[1] } else { &[] }, Mode::Vertex);
        // Point 2: a corner of polygons 1 and 2 only.
        grid.app.editor.scene.selection.vertices = vec![2].into();
        grid.app.run(Command::Activate(Tool::Move));
        grid.app.run(Command::UvToolSpace(Some(None)));
        let mut p = grid
            .app
            .editor
            .session
            .live
            .as_ref()
            .unwrap()
            .params
            .clone();
        p.delta.x = 0.25;
        let before = grid.data().geometry.polygons.clone();
        grid.app.editor.dispatch(Command::Preview(p)).unwrap();
        let after = grid.data().geometry.polygons.clone();
        let moved = |f: usize| before[f].2 != after[f].2;
        assert!(moved(2));
        assert_eq!(moved(1), !hide);
    }
}
