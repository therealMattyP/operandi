//! Moving the work plane by hand (Work Plane spec WP-14, WP-29..33).
use glam::{DMat3, DVec3};
use operandi_core::workplane_edit::*;
use operandi_core::workplane_frame::major_frame;
use operandi_core::*;

fn close(a: DVec3, b: DVec3) -> bool {
    a.distance(b) < 1e-9
}

fn ground() -> Workplane {
    effective(&Workplane::default(), 0)
}

#[test]
fn wp30_rotate_turns_the_normal_toward_world_minus_z_about_x() {
    let once = rotated(&ground(), 0, 90.);
    assert!(once.fixed, "WP-14: a turned plane is fixed");
    assert!(close(once.normal(), -DVec3::Z), "{}", once.normal());
    let twice = rotated(&once, 0, 90.);
    assert!(close(twice.normal(), -DVec3::Y), "half a turn: upside down");
    // About Z, from the ground: the plane stands up.
    let z = rotated(&ground(), 2, 90.);
    assert!(close(z.normal().abs(), DVec3::X), "{}", z.normal());
    assert!(close(z.center, DVec3::ZERO));
}

#[test]
fn wp31_offset_moves_along_the_planes_own_axis_and_adds_up() {
    let turned = rotated(&ground(), 0, 90.);
    let once = offset(&turned, 1, 2.5);
    let twice = offset(&once, 1, 2.5);
    assert!(close(twice.center, -DVec3::Z * 5.), "{}", twice.center);
    assert!(twice.frame().abs_diff_eq(turned.frame(), 1e-12));
}

#[test]
fn wp33_walk_steps_along_the_normal() {
    let out = walked(&ground(), 0.5);
    assert!(close(out.center, DVec3::Y * 0.5));
    assert!(out.fixed, "WP-33: walking lights the button");
    assert!(close(walked(&out, -0.5).center, DVec3::ZERO));
}

#[test]
fn an_automatic_plane_moves_from_the_view_s_plane() {
    let front = effective(&Workplane::default(), 2);
    assert!(close(front.normal(), DVec3::Z));
    assert!(close(walked(&front, 1.).center, DVec3::Z));
    // A fixed plane is used as it is.
    let fixed = offset(&ground(), 0, 1.);
    assert_eq!(effective(&fixed, 2), fixed);
}

#[test]
fn wp29_surface_point() {
    let p = DVec3::new(1., 2., 3.);
    let w = on_surface(&ground(), p, DVec3::new(1., 1., 0.)).unwrap();
    assert!(close(w.center, p));
    assert!(close(w.normal(), DVec3::new(1., 1., 0.).normalize()));
    assert!(on_surface(&ground(), p, DVec3::ZERO).is_none());
}

/// The spec's own examples: the axis nearest the view, the point's place
/// along it, and nothing else.
#[test]
fn wp88_alt_o_gives_an_unturned_plane_facing_the_view() {
    for (forward, point, plane, center) in [
        ((-0.9, -0.3, 0.2), (0.5, 0.2, -0.3), 1, (0.5, 0., 0.)),
        ((0.2, 0.9, -0.3), (0.1, -0.5, 0.4), 0, (0., -0.5, 0.)),
        ((0., -1., 0.), (1.5, 2.591, 0.7), 0, (0., 2.591, 0.)),
        ((0.1, -0.2, -0.9), (1., 2., 3.), 2, (0., 0., 3.)),
    ] {
        let w = unturned_at(point.into(), forward.into());
        assert!(w.fixed);
        assert_eq!((w.plane, w.rotation), (plane, None));
        assert!(close(w.center, center.into()), "{}", w.center);
    }
}

#[test]
fn wp29b_facing_the_view() {
    let forward = DVec3::new(0., -1., -1.).normalize();
    let up = DVec3::new(0., 1., -1.).normalize();
    let w = facing_view(forward, up, DVec3::X).unwrap();
    assert!(close(w.normal(), forward));
    assert!(close(w.frame().x_axis, DVec3::X));
    assert!(close(w.frame().z_axis, up));
    assert!(close(w.center, DVec3::X));
}

#[test]
fn wp32_edit_fields_round_trip_in_y_x_z_order() {
    let degrees = DVec3::new(30., 40., 50.);
    let w = from_edit_values(DVec3::new(1., 2., 3.), degrees).unwrap();
    // The spec's test vector: the same turn as an item at (-14.25, 46.81,
    // 54.95) in the Z-X-Y order.
    let item = DMat3::from_quat(
        RotationOrder::Zxy.quat(DVec3::new(-14.25, 46.81, 54.95) * (std::f64::consts::PI / 180.)),
    );
    assert!(w.frame().abs_diff_eq(item, 1e-3), "{} vs {item}", w.frame());
    let (center, back) = edit_values(&w);
    assert!(close(center, DVec3::new(1., 2., 3.)));
    assert!(back.abs_diff_eq(degrees, 1e-9), "{back}");
    // A quarter turn reads as whole degrees.
    let (_, quarter) = edit_values(&rotated(&ground(), 0, 90.));
    assert_eq!(quarter, DVec3::new(-90., 0., 0.));
}

#[test]
fn wp14_all_zero_is_automatic_again() {
    assert_eq!(
        from_edit_values(DVec3::ZERO, DVec3::ZERO),
        Some(Workplane::default())
    );
    let moved = from_edit_values(DVec3::Y, DVec3::ZERO).unwrap();
    assert!(moved.fixed);
    assert_eq!((moved.plane, moved.rotation), (0, None));
    assert!(from_edit_values(DVec3::NAN, DVec3::ZERO).is_none());
}

#[test]
fn many_turns_stay_square_and_on_major_planes_store_no_turn() {
    let mut w = ground();
    for _ in 0..1000 {
        w = rotated(&w, 1, 7.);
    }
    let f = w.frame();
    assert!((f.determinant() - 1.).abs() < 1e-9);
    assert!(w.is_valid());
    // Four quarter turns about Y come back to the ground's own axes.
    let mut q = ground();
    for _ in 0..4 {
        q = rotated(&q, 1, 90.);
    }
    assert_eq!(q.rotation, None);
    assert!(q.frame().abs_diff_eq(major_frame(0), 1e-12));
}
