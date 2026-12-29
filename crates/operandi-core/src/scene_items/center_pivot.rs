//! Center and Pivot selection frames (CP-10..51).
use super::item_shear::own_axes;
use crate::{Mode, Result, Scene};
use glam::{DMat3, DMat4, DQuat, DVec3, EulerRot};
use std::borrow::Cow;

pub(crate) fn parent_world(scene: &Scene, id: u64) -> Result<DMat4> {
    scene
        .item(id)
        .ok_or("Missing item")?
        .parent
        .map_or(Ok(DMat4::IDENTITY), |parent| scene.world_matrix(parent))
}

pub(crate) fn validate_targets(scene: &Scene, ids: &[u64]) -> Result<()> {
    scene.refuse_locked(ids)?;
    if ids.iter().any(|&id| {
        scene
            .item(id)
            .is_some_and(|item| item.environment.is_some())
    }) {
        return Err(crate::environment::NO_TRANSFORM.into());
    }
    Ok(())
}

// Channel decomposition can add roundoff to an unchanged affine frame.
const FRAME_EPSILON: f64 = 1e-12;

fn inverse(matrix: DMat4) -> Result<DMat4> {
    let inverse = matrix.inverse();
    if !inverse.is_finite() {
        return Err("The item or its parent has a flat transform".into());
    }
    Ok(inverse)
}

/// Evaluated origin or pivot, with its world orientation.
pub(crate) fn frame(scene: &Scene, id: u64, mode: Mode) -> Result<DMat4> {
    if mode == Mode::Pivot {
        // The pivot's own axes: turning the item doesn't turn them.
        let turn = DMat3::from_quat(scene.pivot_of(id).unwrap_or_default().turn());
        let rotation = own_axes(parent_world(scene, id)?) * turn;
        return Ok(crate::item_shear::placed(rotation, scene.item_pivot(id)?));
    }
    let world = scene.world_matrix(id)?;
    Ok(crate::item_shear::placed(
        own_axes(world),
        world.w_axis.truncate(),
    ))
}

/// Solve for the channels with the other stack rows held fixed.
/// Compensation can adjust a locked child's stored channels because its
/// world pose stays put.
pub(crate) fn write_item_world(scene: &mut Scene, id: u64, world: DMat4) -> Result<()> {
    let local = inverse(parent_world(scene, id)?)? * world;
    let item = scene.item_mut(id).ok_or("Missing item")?;
    let channels = item.primaries_for_placement(local)?;
    let mut next = item.transform.clone();
    next.translation = channels.w_axis.truncate();
    let linear = DMat3::from_mat4(channels);
    if linear.abs_diff_eq(DMat3::from_mat4(next.matrix()), FRAME_EPSILON) && channels.is_finite() {
        item.transform = next;
        return Ok(());
    }
    item.transform = crate::item_shear::from_matrix(channels, &next)
        .ok_or("The item cannot hold this transform")?;
    Ok(())
}

/// What turns a center. The two differ only when the item's pivot is away
/// from its center (PIV-D01, both measured 2026-12-22).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CenterEdit {
    /// A command that sets the center's rotation. The pivot stays and the
    /// center swings around it, with the children.
    Command,
    /// The Move, Rotate and Transform tools. The center goes where the tool
    /// puts it, the children stay, and the pivot moves.
    Tool,
}

/// Center edits rebase positions and direction maps in the mesh, plus the
/// local transforms of direct children. Descendants inherit the compensation.
///
/// No pivot value changes. Moving the center takes the pivot along. Turning
/// it with the pivot somewhere else slides the geometry, without turning it,
/// by the step the center would make around a fixed pivot. `by` says what
/// else moves.
pub(crate) fn set_center(scene: &mut Scene, id: u64, world: DMat4, by: CenterEdit) -> Result<()> {
    let old = scene.world_matrix(id)?;
    if old.abs_diff_eq(world, FRAME_EPSILON) {
        return Ok(());
    }
    check_center_edit(scene, id)?;
    let swing = pivot_swing(scene, id, old, world);
    if by == CenterEdit::Tool || swing == DVec3::ZERO {
        return keep_geometry(scene, id, [swing, DVec3::ZERO], |scene| {
            write_item_world(scene, id, world)
        });
    }
    let position = scene.item(id).ok_or("Missing item")?.transform.translation;
    keep_geometry(scene, id, [swing; 2], |scene| {
        write_item_world(scene, id, DMat4::from_translation(swing) * world)?;
        // Without the roundoff, so a plain turn gives Position no key.
        let item = scene.item_mut(id).ok_or("Missing item")?;
        if item
            .transform
            .translation
            .abs_diff_eq(position, FRAME_EPSILON)
        {
            item.transform.translation = position;
        }
        Ok(())
    })
}

/// How far an item's center would swing around its pivot, held in place,
/// when the item's world axes go from those of `old` to those of `new`.
fn pivot_swing(scene: &Scene, id: u64, old: DMat4, new: DMat4) -> DVec3 {
    let offset = scene.pivot_of(id).unwrap_or_default().position;
    let swing = old.transform_vector3(offset) - new.transform_vector3(offset);
    if swing.abs_diff_eq(DVec3::ZERO, FRAME_EPSILON) {
        return DVec3::ZERO;
    }
    swing
}

/// Center to Pivot on a mesh item: the item takes its pivot's place and
/// turn and keeps its scale. The pivot, now the same as the center, loses
/// its rows and their keys; the geometry stays (measured 2026-12-22).
pub(crate) fn center_to_pivot(scene: &mut Scene, id: u64) -> Result<()> {
    let Some(pivot) = scene.pivot_of(id) else {
        return Ok(());
    };
    check_center_edit(scene, id)?;
    let parent = parent_world(scene, id)?;
    let at = inverse(parent)?.transform_point3(scene.item_pivot(id)?);
    let t = &scene.item(id).ok_or("Missing item")?.transform;
    let shape = crate::item_shear::shape(t.shear, t.scale);
    let local = crate::item_shear::placed(DMat3::from_quat(pivot.turn()) * shape, at);
    keep_geometry(scene, id, [DVec3::ZERO; 2], |scene| {
        scene.remove_pivot_of(id);
        write_item_world(scene, id, parent * local)
    })
}

/// Refuses a center edit of a mesh item whose points others depend on.
fn check_center_edit(scene: &Scene, id: u64) -> Result<()> {
    let item = scene.item(id).ok_or("Missing item")?;
    if item.is_mesh()
        && (item.instance_of.is_some()
            || item.mesh_stack.is_some()
            || item.multires.is_some()
            || item.mesh.attributes.solid_sketch.is_some()
            || scene
                .items
                .iter()
                .any(|other| other.instance_of == Some(id)))
    {
        return Err("Center editing needs an independent base mesh".into());
    }
    Ok(())
}

/// Runs `edit`, which places item `id` anew, then puts a mesh item's points
/// and the item's children back where they were in the world, each moved by
/// its shift: the points', then the children's.
fn keep_geometry(
    scene: &mut Scene,
    id: u64,
    shifts: [DVec3; 2],
    edit: impl FnOnce(&mut Scene) -> Result<()>,
) -> Result<()> {
    let [points, family] = shifts.map(DMat4::from_translation);
    let old = scene.world_matrix(id)?;
    let children = child_worlds(scene, id)?;
    edit(scene)?;
    let actual = scene.world_matrix(id)?;
    let item = scene.item_mut(id).ok_or("Missing item")?;
    if item.is_mesh() {
        let rebase = inverse(actual)? * points * old;
        item.mesh = crate::item_transform_ops::bake_mesh(&item.mesh, rebase).into();
    }
    for (child, world) in children {
        write_item_world(scene, child, family * world)?;
    }
    Ok(())
}

/// Puts a pivot at `desired` in the world. The item stays where it is: the
/// pivot's compensation takes the difference (ITS-20), its Position and
/// Rotation keep their values.
pub(crate) fn set_pivot(scene: &mut Scene, id: u64, desired: DMat4) -> Result<()> {
    if frame(scene, id, Mode::Pivot)?.abs_diff_eq(desired, FRAME_EPSILON) {
        return Ok(());
    }
    let world = scene.world_matrix(id)?;
    let parent = own_axes(parent_world(scene, id)?);
    let local = parent.transpose() * DMat3::from_mat4(desired);
    let old = scene.item_pivot(id)?;
    let point = desired.w_axis.truncate();
    // A pivot that only turns keeps its exact place.
    let position = if point.abs_diff_eq(old, FRAME_EPSILON) {
        scene.pivot_of(id).unwrap_or_default().position
    } else {
        inverse(world)?.transform_point3(point)
    };
    scene.move_pivot_of(id, position, DQuat::from_mat3(&local).normalize())
}

/// Typed or dragged angles as a rotation, Z turned first.
pub(crate) fn rotation(angles: DVec3) -> DQuat {
    DQuat::from_euler(EulerRot::XYZ, angles.x, angles.y, angles.z)
}

impl Scene {
    /// The world position and axes of an item's center or pivot.
    pub fn item_frame(&self, id: u64, mode: Mode) -> Result<DMat4> {
        frame(self, id, mode)
    }
}

impl crate::Editor {
    /// The editable preview rebases the mesh and the inverse item placement
    /// together. The viewport can keep using the already cached geometry
    /// while both changes cancel in world space. A center turned about a
    /// pivot away from it carries its geometry along unturned; that is the
    /// base scene with the item moved.
    pub(crate) fn frame_edit_display(&self) -> Option<Cow<'_, Scene>> {
        let live = self.session.live.as_ref()?;
        let mode = live.base.selection.mode;
        if !mode.edits_item_frame() || !live.tool.transforms_items() {
            return None;
        }
        if mode == Mode::Pivot {
            return Some(Cow::Borrowed(&live.base));
        }
        let mut ids = live.base.selected_items();
        if !ids
            .iter()
            .all(|&id| live.base.item(id).is_some_and(|item| item.is_mesh()))
        {
            return None;
        }
        ids.sort_by_key(|&id| (crate::item_transform_ops::depth(&live.base, id), id));
        let mut shown = Cow::Borrowed(&live.base);
        for id in ids {
            let old = live.base.world_matrix(id).ok()?;
            let new = self.scene.world_matrix(id).ok()?;
            let swing = pivot_swing(&live.base, id, old, new);
            if swing != DVec3::ZERO {
                let shown = shown.to_mut();
                let children = child_worlds(shown, id).ok()?;
                write_item_world(shown, id, DMat4::from_translation(swing) * old).ok()?;
                for (child, world) in children {
                    write_item_world(shown, child, world).ok()?;
                }
            }
        }
        Some(shown)
    }
}

/// The direct children of `id` and where each is in the world.
fn child_worlds(scene: &Scene, id: u64) -> Result<Vec<(u64, DMat4)>> {
    scene
        .items
        .iter()
        .filter(|child| child.parent == Some(id))
        .map(|child| Ok((child.id, scene.world_matrix(child.id)?)))
        .collect()
}
