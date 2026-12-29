//! Symmetry and the work plane (measured rules WPT-18 to WPT-19h). There
//! are two rules. NEW geometry mirrors across the plane's own axes,
//! whatever Symmetry's Work Plane option says and whichever item it goes
//! in. EDITS of existing points happen in the item and follow that option:
//! off is the item's own axis, on is the plane's.
//!
//! What isn't measured for edits keeps what it did before; see
//! [`edit_is_settled`] and WPT-Q02 in `docs/questions/shapes-on-work-plane.md`.
use crate::symmetry::Creation;
use crate::{Editor, Mesh, Result, Scene, Symmetry};
use glam::{DMat3, DMat4};

const X: usize = 0;
const ARBITRARY: usize = 3;
/// Two directions closer than this are the same direction.
const SAME_DIRECTION: f64 = 1e-12;

fn unturned(m: DMat3) -> bool {
    m.abs_diff_eq(DMat3::IDENTITY, SAME_DIRECTION)
}

impl Symmetry {
    /// The same setting along `frame`'s axes, with Offset counted from its
    /// origin (WPT-19e, WPT-19g).
    fn along(self, frame: DMat4) -> Self {
        let Some(own) = self.normal() else {
            return self;
        };
        let normal = frame.transform_vector3(own);
        let turned = !normal.abs_diff_eq(own, SAME_DIRECTION);
        let normal = if turned { normal } else { own };
        Self {
            axis: if turned { Some(ARBITRARY) } else { self.axis },
            vector: if turned { normal } else { self.vector },
            offset: normal.dot(frame.w_axis.truncate()) + self.offset,
            ..self
        }
    }
}

/// True when edits with Work Plane on have a settled answer for this
/// setting, plane and item (WPT-19b). In a turned item that is only X with
/// no Offset; along a tilted plane it is every axis but Arbitrary.
fn edit_is_settled(symmetry: Symmetry, plane: DMat3, item: DMat3) -> bool {
    let turned_item_is_fine = unturned(item) || (symmetry.axis == Some(X) && symmetry.offset == 0.);
    let tilted_plane_is_fine = unturned(plane) || symmetry.axis != Some(ARBITRARY);
    turned_item_is_fine && tilted_plane_is_fine
}

fn mapped(mut mesh: Mesh, to: DMat4) -> Mesh {
    for v in &mut mesh.vertices {
        *v = to.transform_point3(*v);
    }
    mesh
}

impl Editor {
    /// The mirror for geometry being made now, in the WORLD: the item it
    /// goes in plays no part (WPT-19, WPT-19e to WPT-19h).
    pub fn new_geometry_symmetry(&self) -> Symmetry {
        self.symmetry.along(self.scene.workplane_origin_frame())
    }

    /// The Symmetry setting in effect for edits of the active mesh, in its
    /// own coordinates.
    pub fn active_symmetry(&self) -> Symmetry {
        self.scene
            .active()
            .map_or(self.symmetry, |item| self.symmetry_in(item.id))
    }

    /// The same for the mesh `item`. With Work Plane on, the mirror is the
    /// work plane where it is drawn, brought into the item (WPT-19b).
    pub fn symmetry_in(&self, item: u64) -> Symmetry {
        let symmetry = self.symmetry;
        if !symmetry.work_plane || symmetry.axis.is_none() {
            return symmetry;
        }
        let plane = self.scene.workplane_origin_frame();
        self.unscaled_placement(item)
            .filter(|&placed| {
                edit_is_settled(symmetry, DMat3::from_mat4(plane), DMat3::from_mat4(placed))
            })
            .map_or_else(
                || symmetry.through(self.scene.workplane.center),
                |placed| symmetry.along(placed.inverse() * plane),
            )
    }

    /// Where `item` sits in the world; `None` for a scaled or parented one.
    fn unscaled_placement(&self, item: u64) -> Option<DMat4> {
        let found = self.scene.items.iter().find(|i| i.id == item)?;
        let placed = self.scene.world_matrix(item).ok()?;
        let axes = DMat3::from_mat4(placed);
        let rigid = unturned(axes.transpose() * axes);
        (found.parent.is_none() && rigid).then_some(placed)
    }

    /// A new shape, built in the work plane's axes, put in the world with
    /// its mirror image (SYM-PR-01, SYM-PR-02).
    pub(crate) fn new_shape_in_world(&self, scene: &Scene, mesh: Mesh) -> Result<Mesh> {
        crate::user_defaults::primitive_symmetry(self.new_geometry_symmetry())
            .doubled(scene.mesh_from_workplane(mesh))
    }

    /// New geometry given in the world, in the item's own coordinates and
    /// with its mirror half welded on (SYM3-20..25).
    pub(crate) fn welded_in_item(&self, mesh: Mesh, to_item: DMat4) -> Result<(Mesh, Creation)> {
        let (mesh, creation) = self.new_geometry_symmetry().welded(mesh)?;
        Ok((mapped(mesh, to_item), creation))
    }

    /// True while the open tool makes new geometry that
    /// [`Self::new_geometry_symmetry`] mirrors.
    pub fn makes_mirrored_geometry(&self) -> bool {
        self.session.pen_draft.is_some()
            || self.session.cone.is_some()
            || self.session.ellipsoid.is_some()
            || self.session.shape.is_some()
            || self
                .session
                .live
                .as_ref()
                .is_some_and(|l| l.tool.is_primitive() || l.tool == crate::Tool::VertexCreate)
    }
}
