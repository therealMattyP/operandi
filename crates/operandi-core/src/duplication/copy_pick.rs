//! Picked Instancer copies and the transform tools on them (Replicators
//! 2.0, RP2-Q13, provisional; Beyond Modo, Jason's OK).
//!
//! A double-click on a copy in the view picks that copy alone
//! (`Command::PickInstanceCopies`): the Instancer is the selected item and
//! `Selection::instance_copies` names the copies by instance id. While the
//! pick is live, Item-mode Move, Rotate, Scale and Transform move the
//! picked copies instead of the Instancer: the drag edits each copy's
//! override (instance_override.rs), so the copies stay virtual and one
//! undo step undoes it. Detach Selected turns the picked copies into real
//! items.
//!
//! The pick is trusted only while the Instancer is the one selected item
//! in Item mode; any other selection change (a click, the Items list,
//! Select All, a mode change) drops it, so a plain click on a copy still
//! picks and moves the whole Instancer, as before.
use crate::{ActionFrame, Mode, Result, Scene, Selection};
use glam::{DMat3, DMat4, DQuat, DVec3};
use serde::{Deserialize, Serialize};

/// The copies of one Instancer picked in the view.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopyPick {
    pub instancer: u64,
    /// Instance ids, in pick order.
    pub ids: Vec<u64>,
}

impl Selection {
    /// The picked copies, while they still apply: Item mode, their
    /// Instancer the only selected item.
    pub fn picked_copies(&self) -> Option<&CopyPick> {
        self.instance_copies.as_deref().filter(|pick| {
            self.mode == Mode::Item
                && self.item == Some(pick.instancer)
                && self.also.is_empty()
                && !pick.ids.is_empty()
        })
    }
}

/// One picked copy a transform tool moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CopyTarget {
    pub instancer: u64,
    /// The copy's instance id.
    pub id: u64,
    /// The world frame its override is applied in: cloud × point (the
    /// copy's world without its own offset).
    pub point: DMat4,
    /// The copy's world matrix when the drag started.
    pub world: DMat4,
}

/// The picked copies of `scene` as transform targets, at Display
/// Density (the copies the view shows and the click picked). `None`
/// without a live pick; an error when none of the picked copies shows.
pub fn copy_targets(scene: &Scene) -> Option<Result<Vec<CopyTarget>>> {
    let pick = scene.selection.picked_copies()?;
    let rep = pick.instancer;
    let shown = super::replicator::copies(scene, rep, true);
    let targets: Vec<CopyTarget> = pick
        .ids
        .iter()
        .filter_map(|id| shown.iter().find(|c| c.id == *id))
        .filter(|c| c.offset.determinant().abs() > f64::EPSILON)
        .map(|c| CopyTarget {
            instancer: rep,
            id: c.id,
            point: c.world * c.offset.inverse(),
            world: c.world,
        })
        .filter(|t| t.point.is_finite() && t.point.determinant().abs() > f64::EPSILON)
        .collect();
    Some(if targets.is_empty() {
        Err("The picked copies aren't shown any more: double-click a copy to pick it".into())
    } else {
        Ok(targets)
    })
}

/// The handle frame for `targets`: the middle of their places; world
/// axes, or under Local axes the first copy's own (provisional).
pub fn copy_frame(
    targets: &[CopyTarget],
    context: crate::ActionContext,
    placed: Option<DVec3>,
) -> ActionFrame {
    let center = placed
        .unwrap_or_else(|| crate::box_centre(targets.iter().map(|t| t.world.w_axis.truncate())));
    let local = context.axis == crate::AxisOrientation::Local;
    let basis = targets
        .first()
        .filter(|_| local)
        .and_then(|t| {
            let m = DMat3::from_mat4(t.world);
            Some(DMat3::from_cols(
                m.x_axis.try_normalize()?,
                m.y_axis.try_normalize()?,
                m.z_axis.try_normalize()?,
            ))
        })
        .unwrap_or(DMat3::IDENTITY);
    ActionFrame { center, basis }
}

/// The world edit a tool's values make about `frame`: translate, turn
/// (degrees, XYZ) and scale along the frame's axes.
pub fn world_edit(frame: ActionFrame, translate: DVec3, angles: DVec3, factors: DVec3) -> DMat4 {
    let turn = DMat3::from_quat(DQuat::from_euler(
        glam::EulerRot::XYZ,
        angles.x.to_radians(),
        angles.y.to_radians(),
        angles.z.to_radians(),
    ));
    let b = frame.basis;
    let linear = b * turn * DMat3::from_diagonal(factors) * b.transpose();
    DMat4::from_translation(frame.center + b * translate)
        * DMat4::from_mat3(linear)
        * DMat4::from_translation(-frame.center)
}

/// Writes the world edit `edit` into each target's override in `scene`,
/// starting from its override in `base`: the copy lands where `edit`
/// takes it (a shear the override can't hold is dropped).
pub fn transform_copies(
    scene: &mut Scene,
    base: &Scene,
    targets: &[CopyTarget],
    edit: DMat4,
) -> Result<()> {
    for t in targets {
        let before = base
            .item(t.instancer)
            .and_then(|i| i.replicator.as_deref())
            .ok_or("Select an Instancer")?
            .overrides
            .get(&t.id)
            .cloned()
            .unwrap_or_default();
        let next = moved_override(&before, t.point, edit)?;
        let settings = scene
            .item_mut(t.instancer)
            .and_then(|i| i.replicator.as_deref_mut())
            .ok_or("Select an Instancer")?;
        if next.is_default() {
            settings.overrides.remove(&t.id);
        } else {
            settings.overrides.insert(t.id, next);
        }
    }
    Ok(())
}

/// `before` after the world edit `edit`, for a copy whose override sits
/// in world frame `point`: point · new = edit · point · before.
fn moved_override(
    before: &super::instance_override::InstanceOverride,
    point: DMat4,
    edit: DMat4,
) -> Result<super::instance_override::InstanceOverride> {
    let m = point.inverse() * edit * point * before.matrix();
    if !m.is_finite() {
        return Err("The copy's place can't be worked out (a zero scale)".into());
    }
    let (scale, rotation, offset) = m.to_scale_rotation_translation();
    let angles = crate::Transform::default().angles_for(rotation);
    let mut next = before.clone();
    next.offset = snap(offset, before.offset);
    next.rotation = snap(angles.map(f64::to_degrees), before.rotation);
    next.scale = snap(scale, before.scale);
    next.validate()?;
    Ok(next)
}

/// `value`, or `was` when they differ only by rounding, so a plain Move
/// leaves the turn and scale fields exactly as they were.
fn snap(value: DVec3, was: DVec3) -> DVec3 {
    const ROUNDING: f64 = 1e-9;
    if (value - was).abs().max_element() <= ROUNDING {
        was
    } else {
        value
    }
}

impl crate::Editor {
    /// Picks Instancer `item`'s copies `ids` (`add`: toggles them in the
    /// current pick of the same Instancer): one selection step.
    pub(crate) fn pick_instance_copies(
        &mut self,
        item: u64,
        ids: Vec<u64>,
        add: bool,
    ) -> Result<()> {
        self.require_idle()?;
        let instancer = self
            .scene
            .item(item)
            .filter(|i| i.replicator.is_some())
            .ok_or("Pick copies of an Instancer")?;
        if !instancer.is_viewport_selectable() {
            return Err(format!("{} can't be selected in the view", instancer.name));
        }
        let before = self.scene.clone();
        let mut picked = match self.scene.selection.picked_copies() {
            Some(p) if add && p.instancer == item => p.ids.clone(),
            _ => Vec::new(),
        };
        for id in ids {
            if let Some(at) = picked.iter().position(|p| *p == id) {
                if add {
                    picked.remove(at);
                }
            } else {
                picked.push(id);
            }
        }
        if self.scene.selection.mode != Mode::Item {
            self.scene.selection.mode = Mode::Item;
        }
        self.scene.select_item(Some(item));
        self.scene.selection.instance_copies = (!picked.is_empty()).then(|| {
            Box::new(CopyPick {
                instancer: item,
                ids: picked,
            })
        });
        if self.scene != before {
            self.record_selection("Pick Copies".into(), before);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::duplication::instance_override::InstanceOverride;

    #[test]
    fn a_move_in_a_turned_point_frame_lands_in_world() {
        let point = DMat4::from_rotation_z(std::f64::consts::FRAC_PI_2)
            * DMat4::from_scale(DVec3::splat(2.));
        let edit = DMat4::from_translation(DVec3::new(1., 0., 0.));
        let next = moved_override(&InstanceOverride::default(), point, edit).unwrap();
        // World +X is the point frame's −Y, at half size.
        assert!((next.offset - DVec3::new(0., -0.5, 0.)).length() < 1e-12);
        assert_eq!(next.rotation, DVec3::ZERO);
        assert_eq!(next.scale, DVec3::ONE);
    }

    #[test]
    fn a_turn_about_the_copy_keeps_its_place() {
        let point = DMat4::from_translation(DVec3::new(3., 0., 0.));
        let frame = ActionFrame {
            center: DVec3::new(3., 0., 0.),
            basis: DMat3::IDENTITY,
        };
        let edit = world_edit(frame, DVec3::ZERO, DVec3::new(0., 0., 90.), DVec3::ONE);
        let next = moved_override(&InstanceOverride::default(), point, edit).unwrap();
        assert!(next.offset.length() < 1e-9);
        assert!((next.rotation - DVec3::new(0., 0., 90.)).length() < 1e-9);
    }
}
