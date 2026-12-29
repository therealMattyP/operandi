//! Item mode through the pivot service (AC-RULES v6, section 4). Item
//! transforms use the same rule table as component transforms: the
//! "points" are the selected items' pivots.
//!
//! Each item the tool moves gets its own world frame ([`item_frame`]):
//!
//! - Centre: Origin is the world origin; Parent the item's parent's pivot
//!   (the world origin without a parent); Element and Screen their picked
//!   or placed point; a centre placed by a press that point. Every other
//!   centre rule (None, Automatic, Selection, Selection Border, Local,
//!   Pivot) is the item's own pivot. An item turned about a centre that
//!   isn't its own pivot moves round it.
//! - Axes: World, Work Plane and Screen as chosen; Parent the item's
//!   parent's axes (World without one); Selection, Element, Local and Pivot
//!   the item's own axes.
//!
//! Symmetry never applies. Locked items and items below another selected
//! item are left out (`Scene::item_transform_targets`).
//!
//! The tool's values are a world edit of the item about that frame; it is
//! then written into the item's Position, Rotation, Shear and Scale
//! channels ([`transform_items`]). An edit that stretches an item along
//! axes turned from its own leans it: that goes into its Shear
//! (item_shear.rs), so the item lands where its polygons would in a
//! component mode. (It was refused before items could hold a lean,
//! ACR-Q32.)
//!
//! The default Action Center ((none): no centre rule, World axes, no
//! placed centre) keeps writing the values straight into the channels, as
//! Item mode always has (IT-07, MAM-Q10; ACR-Q31).
use crate::Mode;
use crate::pivot_service::PivotRequest;
use crate::scene_items::center_pivot::{
    CenterEdit, frame, parent_world, rotation, set_center, set_pivot,
};
use crate::{ActionContext, ActionFrame, AxisOrientation, CenterMode, Parameters, Result};
use crate::{Scene, Tool, Transform};
use glam::{DMat3, DMat4, DQuat, DVec3};

/// How an item's channels take the tool's values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemEdit {
    /// The default Action Center with one item selected: the values go
    /// straight into the item's own channels (a child moves in its
    /// parent's space, IT-07).
    Channels,
    /// The default Action Center with several items selected: as
    /// `Channels`, but Move is in world space so they move together
    /// (MAM-Q10).
    ChannelsWorldMove,
    /// Every other Action Center: the item is moved, turned and scaled
    /// about its frame in the world, and its channels follow.
    About,
}

/// One item an Item-mode transform moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemTarget {
    pub item: u64,
    /// The world frame the item takes the tool's values in.
    pub frame: ActionFrame,
    pub edit: ItemEdit,
}

pub use crate::scene_items::item_shear::own_axes;

/// The world frame item `id` takes an Item-mode transform's values in
/// under `context` (the module's table). `placed` is a centre set by a
/// press or typed in (ACS-07): one centre for every item.
pub fn item_frame(
    context: ActionContext,
    scene: &Scene,
    id: u64,
    placed: Option<DVec3>,
) -> Result<ActionFrame> {
    let item = scene.item(id).ok_or("Select an item")?;
    let mode = scene.selection.mode;
    let edited_frame = mode
        .edits_item_frame()
        .then(|| scene.item_frame(id, mode))
        .transpose()?;
    let center = match (placed, context.center) {
        (Some(at), _) => at,
        (None, CenterMode::Origin) => scene.workplane_origin(),
        (None, CenterMode::Parent) => match item.parent {
            Some(parent) => scene.item_pivot(parent)?,
            None => DVec3::ZERO,
        },
        (None, CenterMode::Element(p) | CenterMode::Screen(p)) => p.point(),
        (None, CenterMode::Pivot) => scene.item_pivot(id)?,
        (None, _) => match edited_frame {
            Some(frame) => frame.w_axis.truncate(),
            None => scene.item_pivot(id)?,
        },
    };
    let basis = match context.axis {
        // A-SEL, A-ELEM and A-LOCAL use each item's own axes in Item mode
        // (section 4); so does A-PIVOT, "the item's own axes"
        // (provisional for several items, ACR-Q33).
        AxisOrientation::Selection
        | AxisOrientation::Element(_)
        | AxisOrientation::Local
        | AxisOrientation::Item => match edited_frame {
            Some(frame) => DMat3::from_mat4(frame),
            None => own_axes(scene.world_matrix(id)?),
        },
        AxisOrientation::Parent => match item.parent {
            Some(parent) => own_axes(scene.world_matrix(parent)?),
            None => DMat3::IDENTITY,
        },
        // Automatic's axes follow a work plane set off world (ACR-Q38).
        fixed => fixed.basis_in(scene)?,
    };
    if !center.is_finite() || !basis.is_finite() {
        return Err("The action center must be finite".into());
    }
    Ok(ActionFrame { center, basis })
}

/// The items an Item-mode transform moves, primary first: the selected
/// items less the locked ones and those below another selected item, or
/// just the active item.
fn target_ids(scene: &Scene) -> Result<(Vec<u64>, bool)> {
    Ok(match scene.item_transform_targets() {
        Some(ids) => (ids, true),
        None => (
            vec![
                scene
                    .active()
                    .ok_or("Select an item; empty selection does not target all items")?
                    .id,
            ],
            false,
        ),
    })
}

/// The item an Item-mode transform's one handle is drawn for: the primary
/// item (the one selected last), or the first item the tool moves when the
/// primary is left out.
fn primary_item(scene: &Scene) -> Result<u64> {
    let active = scene
        .active()
        .ok_or("Select a mesh; empty item selection targets nothing")?
        .id;
    Ok(match scene.item_transform_targets() {
        Some(ids) if !ids.is_empty() && !ids.contains(&active) => ids[0],
        _ => active,
    })
}

/// The world axes item `id`'s three rotation channels turn it about right
/// now, one per column (X, Y, Z), with `extra` (radians) added to its
/// channels: a gimbal (IRS-02, GitHub #610). For the rotation order
/// "A first, then B, then C" the last channel C turns about the parent
/// frame's C axis, B about that axis carried round by C, and A about the
/// item's own A axis (carried by C and B). The three are in general not
/// square to each other, and two of them line up when the middle channel
/// is a quarter turn (gimbal lock, IRS-12). The parent frame is the
/// parent's axes with its scale taken out (IRS-11), turned by the item's
/// pivot; the World's for an item without a parent (IRS-09).
pub fn gimbal_axes(scene: &Scene, id: u64, extra: DVec3) -> Result<DMat3> {
    let item = scene.item(id).ok_or("Select an item")?;
    let parent = match item.parent {
        Some(parent) => own_axes(scene.world_matrix(parent)?),
        None => DMat3::IDENTITY,
    };
    let frame = parent * scene.item_pivot_offset(id).1;
    let angles = item.transform.rotation + extra;
    let [first, middle, last] = item.transform.rotation_order().axes();
    let unit = |axis: usize| DVec3::AXES[axis];
    let turn = |axis: usize| DMat3::from_axis_angle(unit(axis), angles[axis]);
    let mut axes = DMat3::ZERO;
    *axes.col_mut(last) = frame * unit(last);
    *axes.col_mut(middle) = frame * turn(last) * unit(middle);
    *axes.col_mut(first) = frame * turn(last) * turn(middle) * unit(first);
    if !axes.is_finite() {
        return Err("The rotation rings must be finite".into());
    }
    Ok(axes)
}

impl crate::Editor {
    /// The axes the live Rotate or Transform tool's three rings turn about
    /// when they are an item's gimbal (`gimbal_axes`, IRS-02): Item mode
    /// under the default Action Center, where each ring adds its angle to
    /// one rotation channel of every item the tool turns (IRS-06,
    /// IRS-10). They are the primary item's, with the tool's angles so
    /// far, so the rings follow the item as it turns. `None` otherwise:
    /// the rings then lie in the handle frame's planes.
    pub fn item_ring_axes(&self) -> Option<DMat3> {
        let live = self.session.live.as_ref()?;
        let angles = match live.tool {
            Tool::Rotate => live.params.delta,
            Tool::Transform => live.params.rotation_delta,
            _ => return None,
        };
        if live.params.uv.is_some() || live.base.selection.mode != crate::Mode::Item {
            return None;
        }
        let targets = &self.live_pivots()?.ok()?.item_targets;
        if targets.is_empty() || targets.iter().any(|t| t.edit == ItemEdit::About) {
            return None;
        }
        let primary = primary_item(&live.base).ok()?;
        gimbal_axes(&live.base, primary, angles.map(f64::to_radians)).ok()
    }
}

/// Where an Item-mode transform's one handle sits and how its arrows
/// point: the frame of the primary item (the one selected last), or of the
/// first item the tool moves when the primary is left out.
pub fn handle_frame(
    context: ActionContext,
    scene: &Scene,
    placed: Option<DVec3>,
) -> Result<ActionFrame> {
    let primary = primary_item(scene)?;
    let mut frame = item_frame(context, scene, primary, placed)?;
    // GitHub #506: with one item under the default Action Center the
    // values go into its channels, so a child moves in its parent's space
    // (IT-07). Its arrows point along the parent's axes to match;
    // with World arrows a child of a turned parent slid off the arrow
    // while dragged.
    let several = scene.item_transform_targets().is_some();
    if item_edit(context, scene, placed, several, None) == ItemEdit::Channels
        && let Some(parent) = scene.item(primary).and_then(|item| item.parent)
    {
        frame.basis = own_axes(scene.world_matrix(parent)?);
    }
    Ok(frame)
}

/// The parent's linear map for a lone child's Move channels (IT-07).
pub(super) fn channel_axes(scene: &Scene, targets: &[ItemTarget]) -> Result<Option<DMat3>> {
    let [target] = targets else {
        return Ok(None);
    };
    let Some(parent) = scene.item(target.item).and_then(|item| item.parent) else {
        return Ok(None);
    };
    if target.edit != ItemEdit::Channels {
        return Ok(None);
    }

    let axes = DMat3::from_mat4(scene.world_matrix(parent)?);
    let Some(x) = axes.x_axis.try_normalize() else {
        return Ok(None);
    };
    let Some(y) = axes.y_axis.try_normalize() else {
        return Ok(None);
    };
    let Some(z) = axes.z_axis.try_normalize() else {
        return Ok(None);
    };
    // The unit axes expose near-coplanarity regardless of the parent scale.
    let volume = x.dot(y.cross(z)).abs();
    let determinant = axes.determinant();
    let invertible = determinant.is_finite() && determinant != 0. && axes.inverse().is_finite();
    Ok((volume > CHANNEL_AXIS_VOLUME_FLOOR && invertible).then_some(axes))
}

/// Below this relative volume, converting a free drag amplifies rounding
/// enough to make its channel values unreliable.
const CHANNEL_AXIS_VOLUME_FLOOR: f64 = 1e-12;

/// How the items take the tool's values under `context`. (none) writes
/// straight into the channels (ACR-Q31) while its axes are the World's.
/// With the work plane on YZ or XY its axes are the work plane's (A-NONE
/// is "as A-AUTO", ACR-Q38), so the items take the values in that frame.
/// With the plane tilted any other way only Move follows it (WPT-20 to
/// 22, 30): Rotate and Scale still write into the item's own channels
/// (WPT-31, WPT-33). `tool` is `None` for the handle, which Move draws.
fn item_edit(
    context: ActionContext,
    scene: &Scene,
    placed: Option<DVec3>,
    several: bool,
    tool: Option<Tool>,
) -> ItemEdit {
    let tilted_move =
        scene.workplane_axes().is_some() && tool.is_none_or(|tool| tool == Tool::Move);
    if context != ActionContext::default()
        || placed.is_some()
        || scene.workplane_upright()
        || tilted_move
    {
        ItemEdit::About
    } else if several {
        ItemEdit::ChannelsWorldMove
    } else {
        ItemEdit::Channels
    }
}

impl PivotRequest<'_> {
    /// Every item this Item-mode request moves, with its frame and how its
    /// channels take the values. Empty when every selected item is locked.
    pub fn item_targets(&self) -> Result<Vec<ItemTarget>> {
        let (ids, several) = target_ids(self.scene)?;
        let edit = item_edit(
            self.context,
            self.scene,
            self.placed,
            several,
            Some(self.tool),
        );
        ids.into_iter()
            .map(|item| {
                Ok(ItemTarget {
                    item,
                    frame: item_frame(self.context, self.scene, item, self.placed)?,
                    edit,
                })
            })
            .collect()
    }
}

/// An Item-mode Move, Rotate, Scale or Transform: each target takes the
/// tool's values as its `edit` says. `base` is the scene the drag started
/// from; `scene` receives the result.
pub(crate) fn transform_items(
    scene: &mut Scene,
    base: &Scene,
    targets: &[ItemTarget],
    tool: Tool,
    p: &Parameters,
) -> Result<()> {
    if targets.is_empty() {
        return Err("Every selected item is locked (Assembly > Lock)".into());
    }
    let (translate, angles, factors) = match tool {
        Tool::Transform => (p.delta, p.rotation_delta, p.scale_delta),
        Tool::Move => (p.delta, DVec3::ZERO, DVec3::ONE),
        Tool::Rotate => (DVec3::ZERO, p.delta, DVec3::ONE),
        Tool::Scale => (DVec3::ZERO, DVec3::ZERO, p.delta),
        _ => return Ok(()),
    };
    for target in targets {
        let id = target.item;
        let before = base.item(id).ok_or("Missing item")?;
        let next = match target.edit {
            ItemEdit::Channels | ItemEdit::ChannelsWorldMove => {
                let mut next = before.transform.clone();
                next.translation += match (target.edit, before.parent) {
                    // Back into the parent's space (the base parent: it
                    // doesn't move, or it's selected and this item isn't a
                    // target).
                    (ItemEdit::ChannelsWorldMove, Some(parent)) => {
                        base.world_to_local(parent)?.transform_vector3(translate)
                    }
                    _ => translate,
                };
                next.rotation += angles.map(f64::to_radians);
                next.scale *= factors;
                next
            }
            ItemEdit::About => about(base, id, target.frame, (translate, angles, factors))?,
        };
        scene.item_mut(id).ok_or("Missing item")?.transform = next;
    }
    Ok(())
}

/// Item `id`'s channels in `base` after the world edit `values` about
/// `frame`: a point v goes to C + B·(R·((Bᵀ·(v − C))·s) + d), as a mesh
/// point does in a component transform. The item's pivot takes that as a
/// point; its rotation, shear and scale take the edit's turn and stretch.
fn about(
    base: &Scene,
    id: u64,
    frame: ActionFrame,
    (translate, angles, factors): (DVec3, DVec3, DVec3),
) -> Result<Transform> {
    let item = base.item(id).ok_or("Missing item")?;
    let before = &item.transform;
    let parent = match item.parent {
        Some(parent) => base.world_matrix(parent)?,
        None => DMat4::IDENTITY,
    };
    let turn = DMat3::from_quat(DQuat::from_euler(
        glam::EulerRot::XYZ,
        angles.x.to_radians(),
        angles.y.to_radians(),
        angles.z.to_radians(),
    ));
    let b = frame.basis;
    // The edit's linear part in the world.
    let edit = b * turn * DMat3::from_diagonal(factors) * b.transpose();
    let to_parent = parent.inverse();
    if parent.determinant() == 0. || !to_parent.is_finite() {
        return Err("The parent's transform can't be inverted (a zero scale)".into());
    }
    let mut next = before.clone();
    let pivot = base.item_pivot(id)?;
    // A plain Move leaves the turn and the scale alone, exactly.
    let moves_only = angles == DVec3::ZERO && factors == DVec3::ONE;
    let moved = if moves_only {
        pivot + b * translate
    } else {
        frame.center + edit * (pivot - frame.center) + b * translate
    };
    let (offset, pivot_turn) = base.item_pivot_offset(id);
    if moved != pivot {
        next.translation = to_parent.transform_point3(moved) - offset;
    }
    if moves_only {
        return Ok(next);
    }
    // The item's own turn R and shape S sit inside its parent's space, R
    // between the pivot's turns: world linear = P·Q·R·I·S (ITS-14). The
    // edit goes in front of that, so with O = P·Q,
    // R'·I·S' = O⁻¹·edit·O·R·I·S.
    let outer = DMat3::from_mat4(parent) * pivot_turn;
    let tilt = DMat3::from_quat(base.pivot_of(id).unwrap_or_default().turn());
    let own = DMat3::from_quat(before.rotation_quat()) * tilt.transpose();
    let linear =
        outer.inverse() * edit * outer * own * crate::item_shear::shape(before.shear, before.scale);
    let columns = [linear.x_axis, linear.y_axis, linear.z_axis];
    let lengths = columns.map(DVec3::length);
    if lengths.iter().any(|l| !l.is_finite() || *l <= 1e-12) {
        return Err("Scale can't be zero".into());
    }
    let unit = [0, 1, 2].map(|i| columns[i] / lengths[i]);
    // Axes that are no longer square to each other lean: the item takes a
    // shear (item_shear.rs).
    let skew = unit[0]
        .dot(unit[1])
        .abs()
        .max(unit[0].dot(unit[2]).abs())
        .max(unit[1].dot(unit[2]).abs());
    let leans = skew > 1e-7 || before.shear != DVec3::ZERO;
    // Each scale channel keeps its sign, except where a negative factor
    // (Negative Scale) flips the item axis lying along the factor's axis.
    let mut sign = before
        .scale
        .to_array()
        .map(|s| if s < 0. { -1. } else { 1. });
    let world_own = outer * own;
    for k in 0..3 {
        if factors[k] < 0. {
            let along = b.col(k);
            let j = (0..3)
                .max_by(|&i, &j| {
                    let d = |i: usize| world_own.col(i).normalize_or_zero().dot(along).abs();
                    d(i).total_cmp(&d(j))
                })
                .unwrap_or(k);
            sign[j] = -sign[j];
        }
    }
    let (rotation, scale, shear) = if leans {
        let parts = crate::item_shear::split(linear, DVec3::from_array(sign))
            .ok_or("Scale can't be zero")?;
        (parts.rotation, parts.scale, parts.shear)
    } else {
        let rotation = |sign: [f64; 3]| {
            DMat3::from_cols(unit[0] * sign[0], unit[1] * sign[1], unit[2] * sign[2])
        };
        if rotation(sign).determinant() < 0. {
            sign[0] = -sign[0];
        }
        let scale = DVec3::new(
            lengths[0] * sign[0],
            lengths[1] * sign[1],
            lengths[2] * sign[2],
        );
        (rotation(sign), scale, DVec3::ZERO)
    };
    // A turn that leaves the item's rotation as it was keeps the channel
    // values exactly; otherwise the angles nearest the ones it had.
    if !rotation.abs_diff_eq(own, 1e-12) {
        let turned = rotation * tilt;
        next.rotation = nearest_angles(before, DQuat::from_mat3(&turned).normalize());
    }
    if !scale.abs_diff_eq(
        before.scale,
        1e-12 * before.scale.abs().max_element().max(1.),
    ) {
        next.scale = scale;
    }
    if !shear.abs_diff_eq(before.shear, 1e-12) {
        next.shear = shear;
    }
    Ok(next)
}

/// The rotation channel values giving rotation `q` in `before`'s rotation
/// order that are nearest the values it has now: of the two sets of angles
/// that make the same rotation, each wound by whole turns toward the old
/// value, so a small turn is a small change in the channels.
fn nearest_angles(before: &Transform, q: DQuat) -> DVec3 {
    use std::f64::consts::{PI, TAU};
    let order = before.rotation_order();
    let was = before.rotation;
    let angles = order.angles(q);
    let [first, middle, last] = order.axes();
    let mut other = angles;
    other[first] += PI;
    other[middle] = PI - other[middle];
    other[last] += PI;
    let wound = |a: DVec3| {
        DVec3::from_array(std::array::from_fn(|i| {
            a[i] + TAU * ((was[i] - a[i]) / TAU).round()
        }))
    };
    let (angles, other) = (wound(angles), wound(other));
    if other.distance_squared(was) < angles.distance_squared(was) {
        other
    } else {
        angles
    }
}

pub(crate) fn transform_frames(
    scene: &mut Scene,
    base: &Scene,
    targets: &[ItemTarget],
    tool: Tool,
    p: &Parameters,
) -> Result<()> {
    let (movement, angles) = match tool {
        Tool::Move => (p.delta, DVec3::ZERO),
        Tool::Rotate => (DVec3::ZERO, p.delta),
        Tool::Transform => (p.delta, p.rotation_delta),
        _ => return Ok(()), // CP-23/32: Scale is ignored.
    };
    if !movement.is_finite() || !angles.is_finite() {
        return Err("Transform must be finite".into());
    }
    if movement == DVec3::ZERO && angles == DVec3::ZERO {
        return Ok(());
    }
    if targets.is_empty() {
        return Err("Select an unlocked item".into());
    }
    let mode = base.selection.mode;
    for target in targets {
        let id = target.item;
        crate::scene_items::center_pivot::validate_targets(scene, &[id])?;
        let world = if mode == Mode::Center {
            base.world_matrix(id)?
        } else {
            frame(base, id, mode)?
        };
        let basis = target.frame.basis;
        let parent = parent_world(base, id)?;
        let delta = match target.edit {
            ItemEdit::About => basis * movement,
            ItemEdit::Channels => parent.transform_vector3(movement),
            ItemEdit::ChannelsWorldMove => movement,
        };
        let axes = if target.edit == ItemEdit::About {
            basis
        } else {
            own_axes(parent)
        };
        let turn =
            axes * DMat3::from_quat(rotation(angles.map(f64::to_radians))) * axes.transpose();
        let start = world.w_axis.truncate();
        let about = target.frame.center;
        let desired = crate::item_shear::placed(
            turn * DMat3::from_mat4(world),
            about + turn * (start - about) + delta,
        );
        if mode == Mode::Center {
            set_center(scene, id, desired, CenterEdit::Tool)?;
        } else {
            set_pivot(scene, id, desired)?;
        }
    }
    Ok(())
}
