//! Which way is outward along a coil (Jason, 2027-01-02). What is swept or
//! cloned along a curve is carried round its bends without turning about it,
//! and along a coil that adds up: a screw thread's profile slowly rolls
//! over. So the Spiral step says for each point of its curve which way is
//! outward, and Curve Extrude, Curve Clone and Strand Tubes keep to it. No
//! other curve says so, and those are followed as ever.
//!
//! It is kept in the weight map [`OUTWARD_MAP`], as the angle between
//! outward and the side the curve bends away from: 0 on an even coil. An
//! angle to the curve's own shape stays right when the curve is moved,
//! turned, scaled or bent afterwards.
use crate::Mesh;
use crate::geometry::mesh_attributes::TypedMap;
use glam::DVec3;

/// The weight map the angles (radians) are in.
pub const OUTWARD_MAP: &str = "outward";

/// A curve that bends less than this share of the distance between a
/// point's neighbours doesn't say which side it bends to.
const LEAST_BEND: f64 = 1e-9;

/// The way the curve runs at point `i` and the side it bends away from
/// there, square to that; `None` where it runs straight.
fn bend(points: &[DVec3], i: usize) -> Option<(DVec3, DVec3)> {
    if points.len() < 3 {
        return None;
    }
    // An end takes the bend of the point beside it.
    let middle = i.clamp(1, points.len() - 2);
    let (a, b, c) = (points[middle - 1], points[middle], points[middle + 1]);
    let way = (c - a).try_normalize()?;
    let along = match i.cmp(&middle) {
        std::cmp::Ordering::Equal => way,
        // And runs as the circle through the three does.
        order => {
            let chord = if order.is_lt() { b - a } else { c - b }.try_normalize()?;
            chord * (2. * way.dot(chord)) - way
        }
    };
    let away = 2. * b - a - c;
    let away = away - along * away.dot(along);
    (away.length() > LEAST_BEND * a.distance(c)).then(|| (along, away.normalize()))
}

/// Writes which way is outward (`ways`) at the points of curve `f`.
pub fn write(mesh: &mut Mesh, f: usize, ways: &[DVec3]) {
    let ids = mesh.faces[f].vertices.clone();
    let points: Vec<DVec3> = ids.iter().map(|&v| mesh.vertices[v as usize]).collect();
    let angles = ids
        .iter()
        .zip(ways)
        .enumerate()
        .filter_map(|(i, (&v, way))| {
            let (along, away) = bend(&points, i)?;
            let angle = way.dot(along.cross(away)).atan2(way.dot(away));
            Some((v, vec![angle]))
        });
    let points = angles.collect();
    mesh.attributes.typed_maps.insert(
        OUTWARD_MAP.into(),
        TypedMap {
            kind: "weight1".into(),
            dimension: 1,
            zero_default: true,
            points,
            corners: Vec::new(),
        },
    );
}

/// Which way is outward at each point of curve `f`; empty when it doesn't
/// say. A point without an angle has the way of the one before it.
pub fn read(mesh: &Mesh, f: usize) -> Vec<DVec3> {
    let Some(map) = mesh.attributes.typed_maps.get(OUTWARD_MAP) else {
        return Vec::new();
    };
    let ids = &mesh.faces[f].vertices;
    let points: Vec<DVec3> = ids.iter().map(|&v| mesh.vertices[v as usize]).collect();
    let way = |(i, v): (usize, &u32)| {
        let angle = map.points.get(v)?.first()?;
        let (along, away) = bend(&points, i)?;
        Some(away * angle.cos() + along.cross(away) * angle.sin())
    };
    let ways: Vec<Option<DVec3>> = ids.iter().enumerate().map(way).collect();
    let Some(mut last) = ways.iter().flatten().next().copied() else {
        return Vec::new();
    };
    ways.into_iter()
        .map(|way| {
            last = way.unwrap_or(last);
            last
        })
        .collect()
}

/// Between two of the ways, `share` of the turn from one to the other.
pub fn between(a: DVec3, b: DVec3, share: f64) -> DVec3 {
    let whole = a.angle_between(b);
    if !(whole > 1e-6 && whole < std::f64::consts::PI - 1e-6) {
        return if share < 0.5 { a } else { b };
    }
    (a * ((1. - share) * whole).sin() + b * (share * whole).sin()) / whole.sin()
}

/// `way` made square to `along`; `None` when they are the same line.
pub fn square_to(way: DVec3, along: DVec3) -> Option<DVec3> {
    let square = way - along * way.dot(along);
    (square.length_squared() > LEAST_BEND).then(|| square.normalize())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curves::CurveKind;
    use crate::spiral::SpiralOptions;
    use glam::{DMat4, DQuat};

    /// Turned, moved and scaled with its curve, outward stays outward.
    #[test]
    fn outward_goes_where_the_curve_goes() {
        let mut o = SpiralOptions::between(DVec3::ZERO, DVec3::new(0., 6., 0.));
        o.add_after(1, DVec3::new(3., 8., 1.)).unwrap();
        o.rings[1].radius = 0.2;
        o.points_per_turn = 24;
        let (points, ways): (Vec<_>, Vec<_>) =
            (o.shape().unwrap().points_outward().unwrap().into_iter()).unzip();
        let straight = CurveKind::Curve {
            start_control: false,
            end_control: false,
        };
        let mut mesh = crate::curve_edit::curve_mesh(points, false, straight);
        assert!(read(&mesh, 0).is_empty(), "a plain curve doesn't say");
        write(&mut mesh, 0, &ways);
        let turn = DQuat::from_euler(glam::EulerRot::XYZ, 1., -2., 0.5);
        let moved = DMat4::from_scale_rotation_translation(DVec3::splat(3.), turn, DVec3::X);
        for p in &mut mesh.vertices {
            *p = moved.transform_point3(*p);
        }
        let found = read(&mesh, 0);
        assert_eq!(found.len(), ways.len());
        for (i, (found, way)) in found.iter().zip(&ways).enumerate() {
            let off = found.angle_between(turn * *way).to_degrees();
            // `way` leans along the curve where the radius changes.
            assert!(off < 12., "point {i}: {off}");
        }
    }

    #[test]
    fn a_straight_run_takes_the_way_before_it() {
        let line = |n: usize| (0..n).map(|i| DVec3::Y * i as f64).collect();
        let mut mesh = crate::curve_edit::curve_mesh(line(5), false, CurveKind::Line);
        write(&mut mesh, 0, &[DVec3::X; 5]);
        assert!(read(&mesh, 0).is_empty(), "nothing to measure from");
        assert_eq!(square_to(DVec3::Y, DVec3::Y), None);
        let half = between(DVec3::X, DVec3::Y, 0.5);
        assert!(half.distance((DVec3::X + DVec3::Y).normalize()) < 1e-12);
    }
}
