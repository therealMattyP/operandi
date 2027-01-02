//! Follow Curve for the path tools (Curve Extrude, Curve Clone and their
//! Bezier / B-Spline / Pen versions): instead of clicking a path out in
//! the view, the path is copied from a curve already in the scene.
//!
//! Provisional reading (docs/SPECIFICATION_QUESTIONS.md, CX-Q-FOLLOW): the
//! curve's points are copied into the tool's path in world space, with
//! the curve's own kind (a plain polyline becomes a Pen path), closure and
//! Start/End Control. The copy is an ordinary path from then on: it can be
//! edited in the view, and the result depends only on the recorded path,
//! never on the curve item (so undo, redo and save/reopen agree). The
//! path keeps the curve's place; Start at Source moves it to the
//! polygons, as for a drawn path.
use crate::curves::CurveKind;
use crate::path_tools::{PathCurve, PathKind};
use crate::{Mesh, Result, Scene};
use glam::{DMat4, DVec3};

/// One curve in the scene: a curve element of a mesh item.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneCurve {
    pub item: u64,
    /// The curve element's index in the item's mesh.
    pub element: u32,
    /// "<item name>: Curve <n>", n counting the item's curves from 1.
    pub label: String,
    /// The path the curve gives (world space).
    pub path: PathCurve,
}

/// The path kind that draws a curve of `curve`'s kind.
pub fn path_kind_of(curve: CurveKind) -> PathKind {
    match curve {
        CurveKind::Line => PathKind::Pen,
        CurveKind::Curve { .. } => PathKind::Curve,
        CurveKind::BSpline => PathKind::BSpline,
        CurveKind::Bezier => PathKind::Bezier,
    }
}

/// The path curve element `f` of `mesh` gives, with its points moved by
/// `to`; `None` when `f` isn't a curve or has too few points for a path.
pub fn path_of(mesh: &Mesh, f: usize, to: DMat4) -> Option<PathCurve> {
    let (curve, closed) = crate::curve_convert::curve_of(mesh, f)?;
    let points: Vec<DVec3> = mesh.faces[f]
        .vertices
        .iter()
        .map(|&v| to.transform_point3(mesh.vertices[v as usize]))
        .collect();
    let (start_control, end_control) = match curve {
        CurveKind::Curve {
            start_control,
            end_control,
        } => (start_control, end_control),
        _ => (false, false),
    };
    let outward = crate::outward::read(mesh, f);
    let path = PathCurve {
        kind: path_kind_of(curve),
        points,
        closed,
        start_control,
        end_control,
        outward: (outward.iter())
            .map(|&way| to.transform_vector3(way).normalize_or(way))
            .collect(),
        ..PathCurve::default()
    };
    (path.points.len() >= path.minimum_points()).then_some(path)
}

/// `mesh`'s curves that make a path, in element order, in the mesh's own
/// space: (element, path).
pub fn curves_in(mesh: &Mesh) -> Vec<(usize, PathCurve)> {
    (0..mesh.faces.len())
        .filter_map(|f| path_of(mesh, f, DMat4::IDENTITY).map(|p| (f, p)))
        .collect()
}

/// Every curve in `scene` that makes a path, item by item in the Items
/// list's order, in world space. Hidden items are left out.
pub fn scene_curves(scene: &Scene) -> Vec<SceneCurve> {
    let mut out = Vec::new();
    for item in scene.items.iter().filter(|i| i.visible) {
        let Ok(world) = scene.world_matrix(item.id) else {
            continue;
        };
        let mesh = &item.mesh;
        let mut n = 0;
        for f in 0..mesh.faces.len() {
            if crate::curve_convert::curve_of(mesh, f).is_none() {
                continue;
            }
            // Numbered among all the item's curves, short ones included.
            n += 1;
            let Some(path) = path_of(mesh, f, world) else {
                continue;
            };
            out.push(SceneCurve {
                item: item.id,
                element: f as u32,
                label: format!("{}: Curve {n}", item.name),
                path,
            });
        }
    }
    out
}

/// The first selected curve of the active mesh that makes a path, in
/// world space (EC-01: select the curve, then the polygons, then start
/// Curve Extrude). Polygon mode only; with no polygon beside it, the curve
/// is the shape to extrude (ESR-08), not the path.
pub fn selected_curve(scene: &Scene) -> Option<PathCurve> {
    if scene.selection.mode != crate::Mode::Polygon {
        return None;
    }
    let item = scene.active()?;
    let is_source = |f: usize| f < item.mesh.faces.len() && !item.mesh.is_polyline(f);
    if !(scene.selection.faces.iter()).any(|&f| is_source(f as usize)) {
        return None;
    }
    let world = scene.world_matrix(item.id).ok()?;
    scene
        .selection
        .faces
        .iter()
        .filter(|&&f| (f as usize) < item.mesh.faces.len())
        .find_map(|&f| path_of(&item.mesh, f as usize, world))
}

/// The curve the direct path tool's first click in empty space takes as
/// its path (EC-33, answers EC-Q1): a curve selected with the source
/// polygons (EC-01), else a curve in a background mesh (visible, not
/// selected, not the one being edited), in world space. Of several, the
/// item made first wins, and in it the curve made first (CPC-01): item ids
/// only ever go up, so the lowest is the oldest, wherever it is listed.
pub fn click_curve(scene: &Scene) -> Option<PathCurve> {
    if let Some(curve) = selected_curve(scene) {
        return Some(curve);
    }
    let active = scene.active().map(|i| i.id);
    let selected = scene.selected_items();
    scene_curves(scene)
        .into_iter()
        .filter(|c| Some(c.item) != active && !selected.contains(&c.item))
        .min_by_key(|c| (c.item, c.element))
        .map(|c| c.path)
}

/// Whether `path` is the path `curve` gives (same kind, points, closure
/// and controls), so a panel can show which curve the path follows.
pub fn follows(path: &PathCurve, curve: &SceneCurve) -> bool {
    let c = &curve.path;
    path.kind == c.kind
        && path.closed == c.closed
        && path.start_control == c.start_control
        && path.end_control == c.end_control
        && path.points.len() == c.points.len()
        && path
            .points
            .iter()
            .zip(&c.points)
            .all(|(a, b)| a.abs_diff_eq(*b, SAME_POINT))
}

/// Points this close (metres) count as the same when matching a path to
/// a curve: well under anything a user can see, above float noise from
/// the world transform.
const SAME_POINT: f64 = 1e-9;

/// Replaces `path`'s shape with `curve`'s, keeping the path's own options
/// (By Length, Create Curve Polygon, Twist). The old points' Bank Angles and
/// Weights go with them.
pub fn follow(path: &mut PathCurve, curve: &SceneCurve) -> Result<()> {
    copy_shape(path, &curve.path)
        .map_err(|_| format!("{} has a point that isn't a number", curve.label))
}

/// Replaces `path`'s shape with `c`'s (kind, points, closure, controls).
pub fn copy_shape(path: &mut PathCurve, c: &PathCurve) -> Result<()> {
    if c.points.iter().any(|p| !p.is_finite()) {
        return Err("The curve has a point that isn't a number".into());
    }
    path.kind = c.kind;
    path.clear_points();
    path.points = c.points.clone();
    path.outward = c.outward.clone();
    path.closed = c.closed;
    path.start_control = c.start_control;
    path.end_control = c.end_control;
    Ok(())
}
