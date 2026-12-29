//! Align the work plane to the selection (Work Plane spec WP-11, WP-20..28;
//! issue #142): the result is always a fixed plane, through the selection
//! and turned onto it.
//!
//! - One polygon (WP-20): its centre and normal; Z along its longest edge.
//!   Two or more (WP-42c): the middle of the box round them, turned by the
//!   directions their edges run in (`workplane_mesh_fit`).
//! - Points (WP-22..25): one point moves only the centre; two give a line
//!   (Z along it, the normal as near world up as it can be: provisional,
//!   WP-Q3); three give their triangle with the centre on the first; four
//!   or more give their best-fit plane through their middle.
//! - Edges (WPE-1..9): `workplane_edge_fit`.
//! - Nothing selected in a component mode (WP-27, WP-42c): the visible
//!   polygons of the active meshes together, as several polygons. Item mode (WP-28): the first selected item's
//!   position and axes (several items: provisional, WP-Q5); with none
//!   selected, the ground plane at the origin, whatever the view (WP-42).
//!
//! When a component mode has nothing at all to fit, the plane takes the
//! major plane facing the view (`view_plane`, provisional, WP-Q4). Which way
//! a plane fitted to points faces: the way the polygons around the selection
//! do, else toward the positive world axes.
use super::workplane_edge_fit::fit_edges;
use super::workplane_mesh_fit::MeshFit;
use crate::workplane_frame::{TINY, frame_from, major_frame};
use crate::{Item, Mesh, Mode, Scene, Workplane};
use glam::{DMat3, DMat4, DVec3};

/// The command line that aligns the work plane to the selection: what the
/// Work Plane button (while grey) and Work Plane Settings run (UIC-220/221).
pub const ALIGN_TO_SELECTION: &str = "operandi.workPlane.alignToSelection";

/// The fixed work plane fitted to `scene`'s selection. `view_plane` is the
/// major plane the automatic work plane is on in the view (the fallback
/// orientation); the current plane's axes are kept for a single point.
pub fn fit_workplane(scene: &Scene, view_plane: u8) -> Workplane {
    let items_mode = scene.selection.mode == Mode::Item;
    if items_mode && scene.selected_items().is_empty() {
        // WP-42: fixed, with the centre and the rotation all zero.
        return Workplane::fixed_with_frame(DVec3::ZERO, DMat3::IDENTITY);
    }
    let fallback = major_frame(view_plane.min(2));
    let fitted = if items_mode {
        fit_item(scene)
    } else {
        fit_components(scene, fallback)
    };
    let plane = usable(fitted, view_plane);
    if scene.selection.mode == Mode::Vertex
        && unique(scene.selection.vertices.iter().copied()).len() == 1
    {
        // WP-22: one vertex moves the plane and leaves its turn alone.
        return Workplane {
            fixed: true,
            center: plane.center,
            ..scene.workplane.clone()
        };
    }
    plane
}

/// `fitted` as a plane; with nothing to fit, the one the view faces,
/// unturned at the origin.
fn usable(fitted: Option<(DVec3, DMat3)>, view_plane: u8) -> Workplane {
    match fitted.filter(|(c, f)| c.is_finite() && f.is_finite()) {
        Some((center, frame)) => Workplane::fixed_with_frame(center, frame),
        None => Workplane::unturned(DVec3::ZERO, view_plane),
    }
}

/// The major plane (0 XZ, 1 YZ, 2 XY, as `Workplane::plane`) whose normal
/// is nearest `normal`. A zero or broken normal gives the ground (XZ).
pub fn nearest_major_plane(normal: DVec3) -> u8 {
    let n = normal.abs();
    if !n.is_finite() || n.max_element() <= 0. {
        return 0;
    }
    if n.y >= n.x && n.y >= n.z {
        0
    } else if n.x >= n.z {
        1
    } else {
        2
    }
}

/// The active mesh with the matrices that take its points and normals to
/// the world.
#[derive(Clone, Copy)]
pub(super) struct Placed<'a> {
    pub(super) mesh: &'a Mesh,
    world: DMat4,
    normals: DMat3,
}
impl Placed<'_> {
    pub(super) fn point(&self, v: u32) -> Option<DVec3> {
        let p = self.mesh.vertices.get(v as usize)?;
        Some(self.world.transform_point3(*p))
    }
    fn face_ok(&self, f: u32) -> bool {
        (f as usize) < self.mesh.faces.len()
    }
    /// Polygon `f`'s unit normal in the world (inverse transpose, so a
    /// stretched item keeps its faces' true facing).
    pub(super) fn normal(&self, f: u32) -> DVec3 {
        (self.normals * self.mesh.normal(f as usize)).normalize_or_zero()
    }
    fn center(&self, f: u32) -> DVec3 {
        let corners = &self.mesh.faces[f as usize].vertices;
        let sum: DVec3 = corners.iter().filter_map(|&v| self.point(v)).sum();
        sum / corners.len().max(1) as f64
    }
    /// Polygon `f`'s longest edge, as a world direction.
    fn longest_edge(&self, f: u32) -> DVec3 {
        let corners = &self.mesh.faces[f as usize].vertices;
        (0..corners.len())
            .filter_map(|i| {
                Some(self.point(corners[(i + 1) % corners.len()])? - self.point(corners[i])?)
            })
            .fold(DVec3::ZERO, |best, e| {
                if e.length_squared() > best.length_squared() + TINY {
                    e
                } else {
                    best
                }
            })
    }
    /// The summed normals of the polygons touching any of `points`: which
    /// way a plane fitted through those points should face.
    fn facing_around(&self, points: &[u32]) -> DVec3 {
        let mut touched = vec![false; self.mesh.vertices.len()];
        for &v in points {
            if let Some(t) = touched.get_mut(v as usize) {
                *t = true;
            }
        }
        (0..self.mesh.faces.len() as u32)
            .filter(|&f| {
                self.mesh.faces[f as usize]
                    .vertices
                    .iter()
                    .any(|&v| touched.get(v as usize) == Some(&true))
            })
            .map(|f| self.normal(f))
            .sum()
    }
}

/// GS-42b: the one fixed plane fitted to `polygons` of several meshes
/// together, by the rule for several polygons of one (WP-42c).
/// `view_plane` is as for `fit_workplane`.
pub(crate) fn fit_across(scene: &Scene, polygons: &[(u64, Vec<u32>)], view_plane: u8) -> Workplane {
    let fallback = major_frame(view_plane.min(2));
    let mut picked = polygons.to_vec();
    let order = scene.picked_items();
    picked.sort_by_key(|(id, _)| order.iter().position(|o| o == id));
    usable(fit_picked(&visible(scene, &picked), fallback), view_plane)
}

fn placed<'a>(scene: &Scene, item: &'a Item) -> Option<Placed<'a>> {
    let world = scene.world_matrix(item.id).ok()?;
    Some(Placed {
        mesh: &item.mesh,
        world,
        normals: DMat3::from_mat4(world).inverse().transpose(),
    })
}

fn fit_components(scene: &Scene, fallback: DMat3) -> Option<(DVec3, DMat3)> {
    let item = scene.active()?;
    let placed = placed(scene, item)?;
    let sel = &scene.selection;
    let fitted = match sel.mode {
        Mode::Polygon => {
            let picked: Vec<_> = (counted_meshes(scene).into_iter())
                .map(|id| (id, sel.faces_of(id).to_vec()))
                .collect();
            fit_picked(&visible(scene, &picked), fallback)
        }
        Mode::Edge => fit_edges(&placed, sel.edges.as_ref(), fallback),
        Mode::Vertex => {
            let current = scene.workplane.frame();
            fit_points(
                &placed,
                &unique(sel.vertices.iter().copied()),
                current,
                fallback,
            )
        }
        Mode::Item | Mode::Center | Mode::Pivot => None,
    };
    // WP-27: nothing (usable) selected: the visible polygons.
    fitted.or_else(|| {
        let whole: Vec<_> = (counted_meshes(scene).into_iter())
            .filter_map(|id| Some((id, (0..scene.item(id)?.mesh.faces.len() as u32).collect())))
            .collect();
        fit_together(&visible(scene, &whole), SharedEdges::Once, fallback)
    })
}

/// The meshes a fit counts, in the order they were picked: the shown
/// selected ones, or the primary one when none of them is shown.
fn counted_meshes(scene: &Scene) -> Vec<u64> {
    let shown = scene.active_meshes();
    if shown.is_empty() {
        return scene.selection.item.into_iter().collect();
    }
    let picked = scene.picked_items().into_iter();
    picked.filter(|id| shown.contains(id)).collect()
}

/// Polygons of one mesh, by index.
type Counted<'a> = (Placed<'a>, Vec<u32>);

/// The ones of `polygons` that exist and aren't hidden (WP-42c), each
/// mesh's in mesh order, so the order they were picked in changes nothing.
fn visible<'a>(scene: &'a Scene, polygons: &[(u64, Vec<u32>)]) -> Vec<Counted<'a>> {
    let each = polygons.iter().filter_map(|(id, faces)| {
        let item = scene.item(*id)?;
        let placed = placed(scene, item)?;
        let hidden = &item.elements.hidden.faces;
        let mut faces: Vec<u32> = (faces.iter().copied())
            .filter(|f| placed.face_ok(*f) && !hidden.contains(f))
            .collect();
        faces.sort_unstable();
        faces.dedup();
        Some((placed, faces))
    });
    each.collect()
}

/// Selected polygons: one alone by its own rule (WP-20), more together.
fn fit_picked(meshes: &[Counted], fallback: DMat3) -> Option<(DVec3, DMat3)> {
    let mut all =
        (meshes.iter()).flat_map(|(placed, faces)| faces.iter().map(move |&f| (placed, f)));
    let (placed, face) = all.next()?;
    if all.next().is_some() {
        // WP-42i: every side of a closed mesh leaves no edge that isn't
        // shared, so that is fitted as if nothing were selected.
        return fit_together(meshes, SharedEdges::Skip, fallback)
            .or_else(|| fit_together(meshes, SharedEdges::Once, fallback));
    }
    let frame = frame_from(placed.normal(face), placed.longest_edge(face)).unwrap_or(fallback);
    Some((placed.center(face), frame))
}

/// What an edge between two of the counted polygons counts for (WP-42g).
#[derive(Clone, Copy, PartialEq)]
enum SharedEdges {
    /// Nothing selected: once.
    Once,
    /// Selected polygons: not at all.
    Skip,
}

/// WP-42c: polygons fitted together, in the world. `None` when no edge is
/// left to go by.
fn fit_together(
    meshes: &[Counted],
    shared: SharedEdges,
    fallback: DMat3,
) -> Option<(DVec3, DMat3)> {
    let mut fit = MeshFit::default();
    for (placed, faces) in meshes {
        let skipped = match shared {
            SharedEdges::Once => Default::default(),
            SharedEdges::Skip => edges_between(placed.mesh, faces),
        };
        let mut used = crate::fxhash::FxHashSet::default();
        for &f in faces {
            fit.polygon(placed.normal(f));
            for (a, b) in corner_pairs(placed.mesh, f) {
                let (from, to) = (placed.point(a)?, placed.point(b)?);
                fit.point(from);
                let edge = (a.min(b), a.max(b));
                if !skipped.contains(&edge) && used.insert(edge) {
                    fit.edge(from, to);
                }
            }
        }
    }
    fit.finish(fallback)
}

/// Polygon `f`'s edges as it goes round, the closing one last.
pub(super) fn corner_pairs(mesh: &Mesh, f: u32) -> impl Iterator<Item = (u32, u32)> + '_ {
    let corners = &mesh.faces[f as usize].vertices;
    let next = corners.iter().cycle().skip(1);
    corners.iter().copied().zip(next.copied())
}

/// The edges two or more of `faces` share, lower point first.
fn edges_between(mesh: &Mesh, faces: &[u32]) -> crate::fxhash::FxHashSet<(u32, u32)> {
    let mut owner = crate::fxhash::FxHashMap::default();
    let mut shared = crate::fxhash::FxHashSet::default();
    for &f in faces {
        for (a, b) in corner_pairs(mesh, f) {
            let edge = (a.min(b), a.max(b));
            if *owner.entry(edge).or_insert(f) != f {
                shared.insert(edge);
            }
        }
    }
    shared
}

/// WP-22..25: points in the order they were selected. `current` is the
/// plane's axes now (one point keeps them).
fn fit_points(
    placed: &Placed,
    points: &[u32],
    current: DMat3,
    fallback: DMat3,
) -> Option<(DVec3, DMat3)> {
    let world: Vec<DVec3> = points.iter().filter_map(|&v| placed.point(v)).collect();
    match world.as_slice() {
        [] => None,
        [p] => Some((*p, current)),
        [a, b] => Some((*a, line_frame(*b - *a)?)),
        [a, b, c] => {
            let normal = (*b - *a).cross(*c - *a);
            let scale = (*b - *a).length_squared() * (*c - *a).length_squared();
            if normal.length_squared() <= scale * TINY {
                // Three points on a line: as two points.
                return Some((*a, line_frame(*c - *a).or(line_frame(*b - *a))?));
            }
            let normal = facing(normal, placed.facing_around(points));
            Some((*a, frame_from(normal, *b - *a)?))
        }
        [a, b, ..] => {
            let center = world.iter().sum::<DVec3>() / world.len() as f64;
            let frame = least_spread_axis(&world, center)
                .map(|n| facing(n, placed.facing_around(points)))
                .and_then(|n| frame_from(n, *b - *a))
                .unwrap_or(fallback);
            Some((center, frame))
        }
    }
}

/// WP-28: the position and axes, without the scale, of the item picked
/// first (`selected_items` starts with the one picked last).
fn fit_item(scene: &Scene) -> Option<(DVec3, DMat3)> {
    let first = *scene.picked_items().first()?;
    let world = scene.world_matrix(first).ok()?;
    let x = world.x_axis.truncate();
    let y = world.y_axis.truncate();
    // Gram-Schmidt: a sheared item still gives square axes, Y kept.
    let y = y.normalize_or_zero();
    let x = (x - y * x.dot(y)).normalize_or_zero();
    let frame = DMat3::from_cols(x, y, x.cross(y));
    (frame.determinant() > 0.5).then_some((world.w_axis.truncate(), frame))
}

/// Z along `line`, the normal as near world up as it can be (provisional,
/// WP-Q3); for an upright line, the nearest of world Z and X.
pub(super) fn line_frame(line: DVec3) -> Option<DMat3> {
    let z = line.normalize_or_zero();
    if z.length_squared() < TINY {
        return None;
    }
    let up = [DVec3::Y, DVec3::Z, DVec3::X]
        .into_iter()
        .map(|u| (u - z * u.dot(z)).normalize_or_zero())
        .find(|u| u.length_squared() > 0.5)?;
    frame_from(up, z)
}

/// `normal`, flipped to face the way `around` (the surrounding polygons)
/// faces, or toward the positive world axes when that says nothing.
fn facing(normal: DVec3, around: DVec3) -> DVec3 {
    let reference = if around.length_squared() > TINY {
        around
    } else {
        DVec3::new(1e-6, 1., 1e-3)
    };
    if normal.dot(reference) < 0. {
        -normal
    } else {
        normal
    }
}

/// The direction `points` spread least in around `center`: the best-fit
/// plane's normal (the smallest eigenvector of their scatter).
fn least_spread_axis(points: &[DVec3], center: DVec3) -> Option<DVec3> {
    let mut scatter = [[0.; 3]; 3];
    for p in points {
        let d = (*p - center).to_array();
        for (i, row) in scatter.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                *cell += d[i] * d[j];
            }
        }
    }
    let (values, vectors) = symmetric_eigen(scatter);
    let smallest = (0..3).min_by(|&a, &b| values[a].total_cmp(&values[b]))?;
    let axis = DVec3::from_array(vectors[smallest]).normalize_or_zero();
    (axis.length_squared() > 0.5).then_some(axis)
}

/// Sweeps of the Jacobi method; 3x3 converges to f64 precision in far
/// fewer.
const JACOBI_SWEEPS: usize = 32;

/// Eigenvalues and unit eigenvectors of a symmetric 3x3 matrix (Jacobi
/// rotations). Vector `k` goes with value `k`.
pub(super) fn symmetric_eigen(mut a: [[f64; 3]; 3]) -> ([f64; 3], [[f64; 3]; 3]) {
    let mut v = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    for _ in 0..JACOBI_SWEEPS {
        let off = a[0][1].abs() + a[0][2].abs() + a[1][2].abs();
        if off < 1e-18 {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q].abs() < 1e-300 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2. * a[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.).sqrt());
            let t = if theta == 0. { 1. } else { t };
            let c = 1. / (t * t + 1.).sqrt();
            let s = t * c;
            for row in &mut a {
                let (x, y) = (row[p], row[q]);
                row[p] = c * x - s * y;
                row[q] = s * x + c * y;
            }
            let (row_p, row_q) = (a[p], a[q]);
            a[p] = std::array::from_fn(|k| c * row_p[k] - s * row_q[k]);
            a[q] = std::array::from_fn(|k| s * row_p[k] + c * row_q[k]);
            for row in &mut v {
                let (x, y) = (row[p], row[q]);
                row[p] = c * x - s * y;
                row[q] = s * x + c * y;
            }
        }
    }
    // Column k of `v` is eigenvector k.
    let vectors = [0, 1, 2].map(|k| [v[0][k], v[1][k], v[2][k]]);
    ([a[0][0], a[1][1], a[2][2]], vectors)
}

/// `points` without repeats, first occurrence kept (selection order).
pub(super) fn unique(points: impl IntoIterator<Item = u32>) -> Vec<u32> {
    let mut seen = std::collections::BTreeSet::new();
    points.into_iter().filter(|v| seen.insert(*v)).collect()
}
