//! The shading normals an export writes, one per polygon corner, so a box
//! stays sharp and a tube smooth in other programs.
//!
//! Measured in the reference (2026-12-24, docs/questions/export-normals.md):
//! OBJ and Alembic both carry a normal per corner, following the smoothing
//! angle, the smoothing amount, smoothing groups and hard edges.
use super::WorldMesh;
use crate::Mesh;
use crate::subdivision::has_smooth;
use glam::{DMat3, DVec3};

/// Per-corner normals, by the scene's smoothing (SS-02) so an export
/// shades like the viewport.
pub(crate) fn corner_normals(m: &WorldMesh) -> Vec<Vec<DVec3>> {
    crate::shading::mesh_corner_normals(&m.mesh, &m.smoothing)
}

/// The normals OBJ and Alembic files get. None for the rough cage of a
/// smoothed mesh: its own normals say nothing about the smooth shape.
pub(super) fn written(m: &WorldMesh) -> Option<Vec<Vec<DVec3>>> {
    (!has_smooth(&m.mesh)).then(|| corner_normals(m))
}

/// Takes the mesh's vertex normal maps along when its points go through
/// `linear`. Lengths don't survive; shading doesn't use them.
pub(super) fn transform_maps(mesh: &mut Mesh, linear: DMat3) {
    if mesh.attributes.corner_normals.is_empty() || linear == DMat3::IDENTITY {
        return;
    }
    // A flattened item has no inverse; its polygons' own normals are used.
    let normals = linear.inverse().transpose();
    let usable = normals.is_finite();
    for rows in mesh.attributes.corner_normals.values_mut() {
        for n in rows.iter_mut().flatten() {
            *n = n.map(|n| {
                if usable {
                    (normals * n).normalize_or_zero()
                } else {
                    DVec3::ZERO
                }
            });
        }
    }
}

/// Follows a polygon whose corners were reversed after the first one.
pub(super) fn reverse_corners(mesh: &mut Mesh, polyline: &[bool]) {
    for rows in mesh.attributes.corner_normals.values_mut() {
        for (row, line) in rows.iter_mut().zip(polyline) {
            if !line && row.len() > 1 {
                row[1..].reverse();
            }
        }
    }
}
