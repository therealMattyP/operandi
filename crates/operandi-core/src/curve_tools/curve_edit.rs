//! One undoable edit of a drawn curve (Curve, B-Spline, Bezier, polyline):
//! the Draw tools' clicks and drags each end in one of these (DRW-01: one
//! undo step per click or drag, the tool stays on).
//!
//! The edited curve is rebuilt at the end of its mesh's polygon list, so
//! the tool always finds it as the mesh's last polygon. Its old points are
//! removed unless another polygon uses them.
//!
//! Filled and Make UVs (spec pen-curves-2026-12-02, PC-04, PC-05): a
//! closed curve can carry a fill polygon, rebuilt just before the curve on
//! every edit; Make UVs writes the Default Texture Map. The fill follows the
//! curve's shape (CC-10), so a Bezier or B-Spline, which doesn't pass
//! through its stored points, fills on new points along its outline, the
//! same as Make Curve Fill (#1789).
use crate::clipboard::{KeptFace, subset};
use crate::curves::CurveKind;
use crate::{Editor, Face, Mesh, PolygonRepresentation, Result};
use glam::{DVec2, DVec3};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq)]
pub struct CurveEdit {
    /// The mesh to draw into; `None` = the active mesh, or a new one.
    pub item: Option<u64>,
    /// The curve polygon being changed; `None` adds a new one.
    pub face: Option<u32>,
    /// Control points in world space. Empty removes the curve.
    pub points: Vec<DVec3>,
    pub closed: bool,
    pub kind: CurveKind,
    /// Filled, Make UVs and the fill polygon being replaced.
    pub fill: CurveFill,
    /// Undo label, such as "Curve Point".
    pub label: String,
}

/// A drawn curve's Filled and Make UVs options (PC-04, PC-05).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CurveFill {
    /// Add a polygon filling the curve (over its points, or along the
    /// outline of a Bezier or B-Spline). Needs Closed.
    pub filled: bool,
    /// Write the Default Texture Map: along the curve (u 0, v from 0 to 1)
    /// and planar X and Y on the fill polygon (provisional).
    pub make_uvs: bool,
    /// The fill polygon an earlier edit made, removed with the curve.
    pub fill_face: Option<u32>,
}

/// The refusal for Filled on an open curve (PC-04).
pub const CANT_FILL_OPEN: &str = "Can't fill open curves.";

/// `mesh` without polygon `face` and the points only it used.
pub fn without_face(mesh: &Mesh, face: usize) -> Result<Mesh> {
    let kept: Vec<KeptFace> = (0..mesh.faces.len())
        .filter(|&f| f != face)
        .map(|f| KeptFace {
            source: f,
            corners: (0..mesh.faces[f].vertices.len()).collect(),
        })
        .collect();
    let own: BTreeSet<u32> = mesh.faces[face].vertices.iter().copied().collect();
    let used = mesh.used_points();
    // Loose points stay loose; points only this curve used go.
    let loose: BTreeSet<u32> = (0..mesh.vertices.len() as u32)
        .filter(|v| !used[*v as usize] && !own.contains(v))
        .collect();
    Ok(subset(mesh, &kept, &loose)?.0)
}

/// A one-polygon mesh holding the curve.
pub fn curve_mesh(points: Vec<DVec3>, closed: bool, kind: CurveKind) -> Mesh {
    let mut m = Mesh::default();
    let n = points.len() as u32;
    m.vertices = points;
    m.faces.push(Face {
        vertices: (0..n).collect(),
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    });
    m.attributes
        .representations
        .push(PolygonRepresentation::Polyline {
            closed,
            curve: kind,
        });
    m
}

/// The curve's mesh with its fill polygon (before the curve, so the curve
/// stays last) and UVs, as `fill` asks.
pub fn filled_curve_mesh(
    points: Vec<DVec3>,
    closed: bool,
    kind: CurveKind,
    fill: &CurveFill,
) -> Result<Mesh> {
    if fill.filled && !closed {
        return Err(CANT_FILL_OPEN.into());
    }
    let mut m = curve_mesh(points, closed, kind);
    let curve_points = m.vertices.len();
    if fill.filled {
        let mut polygon = m.faces[0].clone();
        polygon.vertices = fill_corners(&mut m.vertices, kind);
        m.faces.insert(0, polygon);
        m.attributes
            .representations
            .insert(0, PolygonRepresentation::Face);
    }
    if fill.make_uvs {
        // v = i / (n - 1) along an open curve, i / n round a closed one.
        let steps = if closed {
            curve_points
        } else {
            curve_points.saturating_sub(1)
        }
        .max(1) as f64;
        let along: Vec<Option<DVec2>> = (0..curve_points)
            .map(|i| Some(DVec2::new(0., i as f64 / steps)))
            .collect();
        let mut rows = Vec::new();
        if fill.filled {
            let corners = &m.faces[0].vertices;
            rows.push(
                corners
                    .iter()
                    .map(|&v| Some(m.vertices[v as usize].truncate()))
                    .collect(),
            );
        }
        rows.push(along);
        m.uv_maps.insert(crate::user_defaults::texture_map(), rows);
    }
    Ok(m)
}

/// The fill polygon's corners for a closed curve over `vertices`. A Curve
/// or polyline fills on its own points (CC-10, observed); a Bezier or
/// B-Spline fills on new points appended along its outline, so the fill
/// follows the drawn shape instead of the handles (CC-10, #1789).
fn fill_corners(vertices: &mut Vec<DVec3>, kind: CurveKind) -> Vec<u32> {
    let own = (0..vertices.len() as u32).collect();
    if !matches!(kind, CurveKind::Bezier | CurveKind::BSpline) {
        return own;
    }
    let outline = crate::curves::sample(vertices, kind, true, crate::curve_commands::FILL_STEPS);
    if outline.len() < 3 {
        return own;
    }
    let first = vertices.len() as u32;
    vertices.extend(outline);
    (first..vertices.len() as u32).collect()
}

/// World-space geometry to add to the active mesh (or a new one) as one
/// undo step: Sketch strokes and Draw Patch surfaces.
#[derive(Clone, Debug, PartialEq)]
pub struct AddGeometry {
    pub item: Option<u64>,
    pub mesh: Mesh,
    pub label: String,
    /// `(added point, existing point)` pairs: the added point merges into
    /// the target mesh's existing one, so a Patch Curves grid reuses the
    /// curves' own corner points (G7 PC-5). Empty for plain additions.
    pub weld: Vec<(u32, u32)>,
    /// `(existing point, existing point)` pairs of the target mesh merged
    /// too: a live patch joins its curves' separate end points at each
    /// corner, so moving a corner moves both curves (G7 PC-7).
    pub join: Vec<(u32, u32)>,
}

/// A mesh to add, its `(added, existing)` welds and `(existing, existing)`
/// joins (see [`AddGeometry`]).
type Addition = (Mesh, Vec<(u32, u32)>, Vec<(u32, u32)>);

/// The curve polygon being replaced and its fill polygon, if any.
#[derive(Clone, Copy, Debug, Default)]
struct CurveFaces {
    curve: Option<u32>,
    fill: Option<u32>,
}

impl CurveFaces {
    /// `mesh` without the curve and its fill (the higher index first, so
    /// the other stays put). The fill goes only if it's still a plain
    /// polygon over exactly the curve's points, or (a Bezier or B-Spline
    /// fill) over points of its own that no other polygon uses.
    fn removed_from(self, mut mesh: Mesh) -> Result<Mesh> {
        let Some(curve) = self.curve.map(|f| f as usize) else {
            return Ok(mesh);
        };
        if curve >= mesh.faces.len() || !mesh.is_polyline(curve) {
            return Err("The curve being edited no longer exists".into());
        }
        let fill = self.fill.map(|f| f as usize).filter(|&f| {
            f < mesh.faces.len()
                && f != curve
                && !mesh.is_polyline(f)
                && (mesh.faces[f].vertices == mesh.faces[curve].vertices
                    || is_outline_fill(&mesh, f, curve))
        });
        let mut order = vec![curve];
        order.extend(fill);
        order.sort_unstable_by(|a, b| b.cmp(a));
        for f in order {
            mesh = without_face(&mesh, f)?;
        }
        Ok(mesh)
    }
}

/// How far (relative to the curve's size) a stored outline point may sit
/// from the recomputed one and still count as the curve's fill.
const OUTLINE_MATCH: f64 = 1e-9;

/// True when `face` is the outline fill [`fill_corners`] made for closed
/// `curve`: its corners sit exactly on the curve's outline and no other
/// polygon uses them, so a polygon of the model is never taken for it.
fn is_outline_fill(mesh: &Mesh, face: usize, curve: usize) -> bool {
    let Some(kind) = crate::curve_commands::closed_curve(mesh, curve) else {
        return false;
    };
    let mut vertices: Vec<DVec3> = mesh.faces[curve]
        .vertices
        .iter()
        .map(|&v| mesh.vertices[v as usize])
        .collect();
    let n = vertices.len() as u32;
    let corners = fill_corners(&mut vertices, kind);
    let expected: Vec<DVec3> = corners
        .iter()
        .filter(|&&c| c >= n)
        .map(|&c| vertices[c as usize])
        .collect();
    let own = &mesh.faces[face].vertices;
    let found: Vec<DVec3> = own.iter().map(|&v| mesh.vertices[v as usize]).collect();
    // Sampled in world space, stored in item space: equal up to rounding.
    let size = expected
        .iter()
        .fold(0f64, |m, p| m.max(p.abs().max_element()))
        .max(1.);
    let close = |a: &DVec3, b: &DVec3| (*a - *b).abs().max_element() <= OUTLINE_MATCH * size;
    if expected.is_empty()
        || found.len() != expected.len()
        || !found.iter().zip(&expected).all(|(a, b)| close(a, b))
    {
        return false;
    }
    let own: BTreeSet<u32> = own.iter().copied().collect();
    mesh.faces
        .iter()
        .enumerate()
        .all(|(f, other)| f == face || other.vertices.iter().all(|v| !own.contains(v)))
}

impl Editor {
    pub(crate) fn add_geometry(&mut self, add: AddGeometry) -> Result<()> {
        if add.mesh.faces.is_empty() {
            return Err("Nothing to add".into());
        }
        add.mesh.validate()?;
        self.edit_world(
            add.item,
            CurveFaces::default(),
            Some((add.mesh, add.weld, add.join)),
            add.label,
        )
    }

    pub(crate) fn set_curve(&mut self, edit: CurveEdit) -> Result<()> {
        if !edit.points.is_empty() && edit.points.len() < 2 {
            return Err("A curve needs at least two points".into());
        }
        let mesh = if edit.points.is_empty() {
            None
        } else {
            Some(filled_curve_mesh(
                edit.points.clone(),
                edit.closed,
                edit.kind,
                &edit.fill,
            )?)
        };
        self.edit_world(
            edit.item,
            CurveFaces {
                curve: edit.face,
                fill: edit.fill.fill_face,
            },
            mesh.map(|m| (m, Vec::new(), Vec::new())),
            edit.label,
        )
    }

    /// Remove curve `faces` (if any) and append `add` (world space) to the
    /// target mesh, as one undo step labelled `label`.
    fn edit_world(
        &mut self,
        item: Option<u64>,
        faces: CurveFaces,
        add: Option<Addition>,
        label: String,
    ) -> Result<()> {
        self.require_idle()?;
        let before = self.scene.clone();
        let ids_before = self.identities.current.clone();
        let mut scene = self.scene.clone();
        let target = match item
            .filter(|id| scene.items.iter().any(|i| i.id == *id && i.is_mesh()))
            .or_else(|| scene.active().filter(|i| i.is_mesh()).map(|i| i.id))
        {
            Some(id) => id,
            None => {
                let next = scene.next_id.max(self.next_item_id);
                if next >= u64::MAX - 1 || scene.items.len() >= crate::MAX_SCENE_ITEMS {
                    return Err("Scene item/identity budget exhausted".into());
                }
                scene.next_id = next;
                scene.new_mesh()?;
                scene.active().ok_or("Missing new mesh")?.id
            }
        };
        let world = scene.world_matrix(target)?;
        if world.determinant().abs() < 1e-15 {
            return Err("The mesh's transform is flat; can't draw in it".into());
        }
        let inverse = world.inverse();
        let entry = scene.item_mut(target).ok_or("Missing mesh")?;
        let mut mesh: Mesh = (*entry.mesh).clone();
        mesh = faces.removed_from(mesh)?;
        if let Some((mut add, weld, join)) = add {
            for v in &mut add.vertices {
                *v = inverse.transform_point3(*v);
            }
            let offset = mesh.vertices.len() as u32;
            crate::append_mesh(&mut mesh, add)?;
            if !weld.is_empty() || !join.is_empty() {
                let mut pairs: Vec<(u32, u32)> = Vec::new();
                for &(a, b) in &join {
                    if a >= offset || b >= offset {
                        return Err("A point to join no longer exists".into());
                    }
                    if a != b {
                        pairs.push((a, b));
                    }
                }
                for &(new, old) in &weld {
                    if old >= offset {
                        return Err("A point to join no longer exists".into());
                    }
                    pairs.push((new + offset, old));
                }
                mesh = crate::topology_pen::weld_geometry(&mesh, &pairs, false)?;
            }
        }
        entry.mesh = mesh.into();
        scene.selection.vertices.clear();
        scene.selection.edges.clear();
        scene.selection.faces.clear();
        if scene.selection.item != Some(target) {
            scene.select_item(Some(target));
        }
        self.scene = scene;
        self.next_item_id = self.next_item_id.max(self.scene.next_id);
        if let Err(e) = self
            .scene
            .validate()
            .and_then(|()| self.identities.synchronize(&self.scene))
        {
            self.scene = before;
            self.identities.current = ids_before;
            return Err(e);
        }
        self.record(label, before);
        Ok(())
    }
}
