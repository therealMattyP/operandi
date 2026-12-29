//! Item shear: an item's lean (docs/ITEM_SHEAR.md).
//!
//! An item's matrix is move · turn · shear · scale. Shear is three
//! numbers, in the item's own space:
//!
//! - **XY**: how far the Y axis leans toward X, per unit of Y;
//! - **XZ**: how far the Z axis leans toward X, per unit of Z;
//! - **YZ**: how far the Z axis leans toward Y, per unit of Z.
//!
//! The X axis never leans, and the rotation stays a square set of axes: X
//! along the item's X, Y its Y made square to that, Z = X × Y (the frame
//! `item_pivots::own_axes` gives). Shear sits outside the scale, so the
//! lean is the same whatever the scale.
//!
//! Every matrix that isn't squashed flat is exactly one position,
//! rotation, shear and scale ([`from_matrix`]), so an edit never has to be
//! refused because the channels can't hold it.
//!
//! Provisional (SHEAR-Q01): the meaning and the channel names are our own
//! until the spec side says what a file's shear item holds.
use crate::scene::Transform;
use glam::{DMat3, DMat4, DQuat, DVec3};

/// The shear channel names, XY first (`transform.channel`).
pub const CHANNELS: [&str; 3] = ["shearXY", "shearXZ", "shearYZ"];

/// A lean smaller than this is none: what's left over when a matrix made
/// without shear is taken apart again.
pub const NONE_BELOW: f64 = 1e-9;

/// No shear (serde: the field is left out of the file).
pub fn is_none(shear: &DVec3) -> bool {
    *shear == DVec3::ZERO
}

/// The shear matrix alone: X stays, Y leans toward X by `shear.x`, Z
/// toward X by `shear.y` and toward Y by `shear.z`.
pub fn matrix(shear: DVec3) -> DMat3 {
    DMat3::from_cols(
        DVec3::X,
        DVec3::new(shear.x, 1., 0.),
        DVec3::new(shear.y, shear.z, 1.),
    )
}

/// Shear · scale: an item's shape before it is turned and moved.
pub fn shape(shear: DVec3, scale: DVec3) -> DMat3 {
    matrix(shear) * DMat3::from_diagonal(scale)
}

/// A linear part taken apart: `rotation · shape(shear, scale)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Parts {
    pub rotation: DMat3,
    pub shear: DVec3,
    pub scale: DVec3,
}

/// `linear` as a rotation, a shear and a scale, or `None` when it is
/// squashed flat or not finite. A mirrored matrix needs an odd number of
/// negative scales: the signs follow `like` (the scale it had), changing
/// one axis when the count is wrong, the first negative one or else X.
pub fn split(linear: DMat3, like: DVec3) -> Option<Parts> {
    if !linear.is_finite() {
        return None;
    }
    // Gram-Schmidt: X as it is, Y made square to it, Z to both.
    let l0 = linear.x_axis.length();
    let q0 = linear.x_axis / l0;
    let u01 = q0.dot(linear.y_axis);
    let r1 = linear.y_axis - q0 * u01;
    let l1 = r1.length();
    let q1 = r1 / l1;
    let u02 = q0.dot(linear.z_axis);
    let u12 = q1.dot(linear.z_axis);
    let r2 = linear.z_axis - q0 * u02 - q1 * u12;
    let l2 = r2.length();
    let q2 = r2 / l2;
    let lengths = [l0, l1, l2];
    let largest = l0.max(linear.y_axis.length()).max(linear.z_axis.length());
    if lengths
        .iter()
        .any(|l| !l.is_finite() || *l <= 1e-12 * largest || *l <= 1e-300)
    {
        return None;
    }
    let mirrored = q0.cross(q1).dot(q2) < 0.;
    let mut sign = like.to_array().map(|s| if s < 0. { -1. } else { 1. });
    if (sign[0] * sign[1] * sign[2] < 0.) != mirrored {
        let axis = (0..3).find(|&i| sign[i] < 0.).unwrap_or(0);
        sign[axis] = -sign[axis];
    }
    let rotation = DMat3::from_cols(q0 * sign[0], q1 * sign[1], q2 * sign[2]);
    let scale = DVec3::new(l0 * sign[0], l1 * sign[1], l2 * sign[2]);
    // Row i of the upper triangle takes sign i; each lean is its entry
    // over its column's scale.
    let lean = |row: usize, upper: f64, column: usize| {
        let v = sign[row] * upper / scale[column];
        if v.abs() < NONE_BELOW { 0. } else { v }
    };
    Some(Parts {
        rotation,
        shear: DVec3::new(lean(0, u01, 1), lean(0, u02, 2), lean(1, u12, 2)),
        scale,
    })
}

/// `m` as channels: the position, rotation (in `like`'s rotation order),
/// shear and scale that make it. `like` is the transform it replaces: its
/// rotation order and scale signs are kept, and its angles when the turn
/// is the same. `None` for a matrix squashed flat.
pub fn from_matrix(m: DMat4, like: &Transform) -> Option<Transform> {
    if !m.is_finite() {
        return None;
    }
    let parts = split(DMat3::from_mat4(m), like.scale)?;
    let mut out = like.clone();
    out.translation = m.w_axis.truncate();
    out.scale = parts.scale;
    out.shear = parts.shear;
    out.rotation = like.angles_for(DQuat::from_mat3(&parts.rotation).normalize());
    // Keep the old angles when the turn is the same (no 180-degree
    // relabelling of an unchanged rotation).
    if like.rotation_quat().dot(out.rotation_quat()).abs() > 1. - 1e-15 {
        out.rotation = like.rotation;
    }
    Some(out)
}

/// `plain` when it makes `m` (channels worked out without a lean), else
/// `m` as channels with its lean, in `plain`'s rotation order and with its
/// scale signs. `plain` again for a matrix squashed flat.
pub fn or_leaning(plain: Transform, m: DMat4) -> Transform {
    let tolerance = 1e-9
        * m.abs()
            .to_cols_array()
            .iter()
            .fold(1., |a: f64, &b| a.max(b));
    if plain.matrix().abs_diff_eq(m, tolerance) {
        return plain;
    }
    from_matrix(m, &plain).unwrap_or(plain)
}

/// Whether `m`'s axes lean: they aren't square to each other. (A matrix
/// squashed flat doesn't count.)
pub fn leans(m: DMat4) -> bool {
    split(DMat3::from_mat4(m), DVec3::ONE).is_some_and(|p| p.shear != DVec3::ZERO)
}

/// `m`'s turn and its shape (shear · scale), with `turn · shape` its
/// linear part: what stays when an item is only turned, and what stays
/// when it is only reshaped. `None` for a matrix squashed flat.
pub fn turn_and_shape(m: DMat4) -> Option<(DMat3, DMat3)> {
    let parts = split(DMat3::from_mat4(m), DVec3::ONE)?;
    Some((parts.rotation, shape(parts.shear, parts.scale)))
}

/// The matrix with linear part `linear` at `position`.
pub fn placed(linear: DMat3, position: DVec3) -> DMat4 {
    DMat4::from_cols(
        linear.x_axis.extend(0.),
        linear.y_axis.extend(0.),
        linear.z_axis.extend(0.),
        position.extend(1.),
    )
}

/// `scene` with every lean baked into the mesh points, for a file format
/// that can't say a shear: each leaning item's points take its lean (as a
/// Freeze of just the shear would) and its children's channels are
/// rewritten so nothing moves; a child that leans in turn is baked the
/// same way, parents first. Also the names of the items it changed.
pub fn baked_into_points(scene: &crate::Scene) -> (crate::Scene, Vec<String>) {
    let mut out = scene.clone();
    let mut names = Vec::new();
    // Nearly every scene: nothing leans, so nothing below would change.
    if scene.items.iter().all(|i| is_none(&i.transform.shear)) {
        return (out, names);
    }
    let children_of = scene.children_by_parent();
    for id in scene.tree_order() {
        let Some(item) = out.item(id) else { continue };
        let t = item.transform.clone();
        if is_none(&t.shear) {
            continue;
        }
        // move · turn · shear · scale = (move · turn · scale) · B, with
        // B = scale⁻¹ · shear · scale.
        let b = DMat4::from_mat3(
            DMat3::from_diagonal(t.scale.recip()) * matrix(t.shear) * DMat3::from_diagonal(t.scale),
        );
        if !b.is_finite() {
            continue;
        }
        let baked = crate::item_transform_ops::bake_mesh(&item.mesh, b);
        names.push(item.name.clone());
        let children: Vec<(u64, Transform)> = children_of
            .get(&id)
            .into_iter()
            .flatten()
            .filter_map(|&c| {
                let c = out.item(c)?;
                let placed = c.primaries_for_placement(b * c.placement_matrix()).ok()?;
                Some((c.id, from_matrix(placed, &c.transform)?))
            })
            .collect();
        if let Some(item) = out.item_mut(id) {
            item.mesh = baked.into();
            item.transform.shear = DVec3::ZERO;
        }
        for (child, next) in children {
            if let Some(c) = out.item_mut(child) {
                c.transform = next;
            }
        }
    }
    (out, names)
}

/// The matrix that takes a surface normal from an item's own space into
/// the world, for world matrix `world`: the inverse transpose of its
/// linear part. Under a lean or an uneven scale the plain matrix would tip
/// a normal off its surface. The result isn't unit length, and stays on
/// the side the plain matrix sends it to (a mirrored item included). The
/// plain matrix for one squashed flat.
pub fn normal_matrix(world: DMat4) -> DMat3 {
    let linear = DMat3::from_mat4(world);
    let turned = linear.inverse().transpose();
    if turned.is_finite() { turned } else { linear }
}

/// `normal` (in an item's own space) in the world ([`normal_matrix`]).
pub fn normal_in_world(world: DMat4, normal: DVec3) -> DVec3 {
    normal_matrix(world) * normal
}

/// Which shear channel `name` is (0 = XY), any case.
pub fn channel(name: &str) -> Option<usize> {
    CHANNELS
        .iter()
        .position(|c| c.eq_ignore_ascii_case(name.trim()))
}

/// An item's own axes in the world, from its world matrix: X along its X,
/// Y its Y made square to that, Z = X × Y. (A parent scaled unevenly can
/// lean them; a mirrored item's Z is flipped so the frame stays
/// right-handed.) World for a flattened item.
pub fn own_axes(world: DMat4) -> DMat3 {
    let m = DMat3::from_mat4(world);
    let Some(x) = m.x_axis.try_normalize() else {
        return DMat3::IDENTITY;
    };
    let Some(y) = (m.y_axis - x * m.y_axis.dot(x)).try_normalize() else {
        return DMat3::IDENTITY;
    };
    DMat3::from_cols(x, y, x.cross(y))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: DMat4, b: DMat4) -> bool {
        a.abs_diff_eq(b, 1e-12)
    }

    #[test]
    fn shear_leans_y_toward_x_and_z_toward_x_and_y() {
        let t = Transform {
            shear: DVec3::new(0.5, 0.25, 2.),
            ..Transform::default()
        };
        assert_eq!(t.point(DVec3::X), DVec3::X);
        assert_eq!(t.point(DVec3::Y), DVec3::new(0.5, 1., 0.));
        assert_eq!(t.point(DVec3::Z), DVec3::new(0.25, 2., 1.));
    }

    #[test]
    fn the_lean_is_the_same_whatever_the_scale() {
        let t = Transform {
            shear: DVec3::new(0.5, 0., 0.),
            scale: DVec3::new(3., 2., 1.),
            ..Transform::default()
        };
        // Y is 2 long before the lean; it leans half of that toward X.
        assert_eq!(t.point(DVec3::Y), DVec3::new(1., 2., 0.));
        assert_eq!(t.point(DVec3::X), DVec3::new(3., 0., 0.));
    }

    #[test]
    fn any_matrix_comes_apart_and_goes_back_together() {
        let mut like = Transform::default();
        like.set_rotation_order(crate::scene::RotationOrder::Yzx);
        for (shear, scale) in [
            (DVec3::new(0.5, -0.25, 2.), DVec3::new(1., 2., 3.)),
            (DVec3::new(0., 0., 0.), DVec3::new(2., 2., 0.5)),
            (DVec3::new(-3., 0.1, 0.), DVec3::new(-1., 2., 3.)),
            (DVec3::new(0.3, 0.2, 0.1), DVec3::new(1., -2., -3.)),
        ] {
            let mut t = like.clone();
            t.translation = DVec3::new(1., -2., 3.);
            t.rotation = DVec3::new(0.3, -1.1, 2.);
            t.shear = shear;
            t.scale = scale;
            let mut hint = like.clone();
            hint.scale = scale;
            let back = from_matrix(t.matrix(), &hint).unwrap();
            assert!(close(back.matrix(), t.matrix()), "{t:?} -> {back:?}");
            assert!(back.shear.abs_diff_eq(shear, 1e-12), "{back:?}");
            assert!(back.scale.abs_diff_eq(scale, 1e-12), "{back:?}");
        }
    }

    #[test]
    fn a_matrix_without_shear_gives_exactly_none() {
        let t = Transform {
            translation: DVec3::new(4., 5., 6.),
            rotation: DVec3::new(0.7, 0.2, -1.3),
            scale: DVec3::new(2., 0.5, 3.),
            ..Transform::default()
        };
        let parent = Transform {
            rotation: DVec3::new(-0.4, 1.9, 0.6),
            scale: DVec3::splat(2.5),
            ..Transform::default()
        };
        let back = from_matrix(
            parent.matrix().inverse() * (parent.matrix() * t.matrix()),
            &t,
        )
        .unwrap();
        assert_eq!(back.shear, DVec3::ZERO);
        assert_eq!(back.rotation, t.rotation);
        assert!(back.scale.abs_diff_eq(t.scale, 1e-12));
    }

    #[test]
    fn a_world_stretch_of_a_turned_item_reads_as_the_note_says() {
        // A cube turned 45 degrees about Y, made twice as wide along world X.
        let t = Transform {
            rotation: DVec3::new(0., 45f64.to_radians(), 0.),
            ..Transform::default()
        };
        let stretched = DMat4::from_scale(DVec3::new(2., 1., 1.)) * t.matrix();
        let back = from_matrix(stretched, &t).unwrap();
        assert!(close(back.matrix(), stretched));
        assert!((back.rotation.y.to_degrees() - 26.565).abs() < 1e-3);
        assert!(back.scale.abs_diff_eq(DVec3::new(1.5811, 1., 1.2649), 1e-4));
        assert!(back.shear.abs_diff_eq(DVec3::new(0., 0.75, 0.), 1e-9));
    }

    #[test]
    fn a_mirrored_matrix_keeps_the_negative_axis_it_had() {
        let t = Transform {
            rotation: DVec3::new(0.2, 0.4, 0.6),
            shear: DVec3::new(0.5, 0., 0.25),
            scale: DVec3::new(1., 1., -2.),
            ..Transform::default()
        };
        let back = from_matrix(t.matrix(), &t).unwrap();
        assert!(back.scale.abs_diff_eq(t.scale, 1e-12), "{back:?}");
        assert_eq!(back.rotation, t.rotation);
        // With no negative axis to follow, the mirror goes on X.
        let plain = from_matrix(t.matrix(), &Transform::default()).unwrap();
        assert!(plain.scale.x < 0. && plain.scale.y > 0. && plain.scale.z > 0.);
        assert!(close(plain.matrix(), t.matrix()));
    }

    #[test]
    fn a_copys_transform_keeps_a_lean_and_a_mirror() {
        let parent = Transform {
            rotation: DVec3::new(0.4, -0.3, 1.2),
            scale: DVec3::new(3., 1., 0.5),
            ..Transform::default()
        }
        .matrix();
        let world = Transform {
            translation: DVec3::new(1., 2., 3.),
            rotation: DVec3::new(0.1, 0.7, 0.),
            scale: DVec3::new(-1., 2., 1.),
            ..Transform::default()
        }
        .matrix();
        // Turned inside an unevenly scaled parent, the copy leans.
        let t = crate::duplicate_items::local_transform(parent, world).unwrap();
        assert!(close(parent * t.matrix(), world));
        assert!(t.shear != DVec3::ZERO && t.scale.x < 0., "{t:?}");
        // At the root it doesn't.
        let t = crate::duplicate_items::local_transform(DMat4::IDENTITY, world).unwrap();
        assert!(close(t.matrix(), world));
        assert_eq!(t.shear, DVec3::ZERO);
    }

    #[test]
    fn baking_leans_into_points_moves_nothing_and_leaves_no_shear() {
        let mut scene = crate::Scene::default();
        let mut add = |t: Transform, parent: Option<u64>| {
            scene.new_mesh().unwrap();
            let item = scene.items.last_mut().unwrap();
            item.mesh = crate::Mesh::box_mesh(DVec3::new(0.2, 0.5, 0.), DVec3::ONE, 0)
                .unwrap()
                .into();
            item.transform = t;
            item.parent = parent;
            item.id
        };
        let parent = add(
            Transform {
                translation: DVec3::new(1., 2., 3.),
                rotation: DVec3::new(0.3, -0.7, 1.1),
                scale: DVec3::new(2., 0.5, 1.5),
                shear: DVec3::new(0.5, -0.25, 0.75),
                ..Transform::default()
            },
            None,
        );
        // Turned under a leaning parent, the child leans once the
        // parent's lean is in its points; the grandchild follows.
        let turned = Transform {
            translation: DVec3::new(0., 1., 0.),
            rotation: DVec3::new(0., 0.4, 0.9),
            ..Transform::default()
        };
        let child = add(turned.clone(), Some(parent));
        let grandchild = add(turned, Some(child));
        let world_points = |s: &crate::Scene, id: u64| -> Vec<DVec3> {
            let w = s.world_matrix(id).unwrap();
            let item = s.item(id).unwrap();
            item.mesh
                .vertices
                .iter()
                .map(|p| w.transform_point3(*p))
                .collect()
        };
        let (baked, names) = baked_into_points(&scene);
        assert_eq!(names.len(), 3, "{names:?}");
        for id in [parent, child, grandchild] {
            assert_eq!(baked.item(id).unwrap().transform.shear, DVec3::ZERO);
            for (a, b) in world_points(&scene, id)
                .iter()
                .zip(world_points(&baked, id))
            {
                assert!(a.abs_diff_eq(b, 1e-9), "{a} vs {b}");
            }
        }
        baked.validate().unwrap();
        // Nothing leans: the scene comes back as it is.
        let (again, names) = baked_into_points(&baked);
        assert!(names.is_empty());
        assert!(again == baked);
    }

    #[test]
    fn a_normal_stays_square_to_its_surface_under_a_lean() {
        let world = Transform {
            rotation: DVec3::new(0.3, 0.2, 0.1),
            scale: DVec3::new(2., 1., -0.5),
            shear: DVec3::new(0.5, 0.25, 0.75),
            ..Transform::default()
        }
        .matrix();
        // The local XZ plane, normal +Y.
        let n = normal_in_world(world, DVec3::Y);
        for along in [DVec3::X, DVec3::Z] {
            assert!(n.dot(world.transform_vector3(along)).abs() < 1e-12);
        }
        // On the side the plain matrix sends +Y to, as for a square item.
        assert!(n.dot(world.transform_vector3(DVec3::Y)) > 0.);
        let square = DMat4::from_rotation_z(0.4);
        assert!(
            normal_in_world(square, DVec3::Y)
                .abs_diff_eq(square.transform_vector3(DVec3::Y), 1e-12)
        );
    }

    #[test]
    fn a_flat_matrix_has_no_channels() {
        let flat = DMat4::from_scale(DVec3::new(1., 0., 1.));
        assert!(from_matrix(flat, &Transform::default()).is_none());
        let nan = DMat4::from_scale(DVec3::new(f64::NAN, 1., 1.));
        assert!(from_matrix(nan, &Transform::default()).is_none());
    }
}
