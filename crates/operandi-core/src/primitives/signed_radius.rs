//! Negative Sphere and Cylinder radii (GitHub #1497 follow-up).
//!
//! The radius fields never clamp at 0 (research 2026-12-16, measured by
//! script): a negative radius is kept as typed and the shape fills the same
//! space as its absolute radii, mirrored on each negative axis. Which way
//! its polygons face then depends on the shape (the measured table):
//!
//! | Negative | Globe, Quad Ball | Tessellated | Cylinder (length Y) |
//! | -------- | ---------------- | ----------- | ------------------- |
//! | X        | out              | in          | in                  |
//! | Y        | out              | in          | out                 |
//! | Z        | out              | in          | in                  |
//! | X+Y      | out              | out         | in                  |
//! | X+Z      | out              | out         | out                 |
//! | Y+Z      | out              | out         | in                  |
//! | X+Y+Z    | in               | in          | out                 |
//!
//! So Globe and Quad Ball turn inward only with all three negative, a
//! Tessellated sphere is a true mirror (inward with an odd count), and a
//! Cylinder ignores its length axis and turns inward when exactly one of
//! the two others is negative. Every radius 0 makes nothing.
use crate::Mesh;
use glam::DVec3;

/// Which way a shape with negative radii faces (the table above).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Facing {
    /// Globe and Quad Ball spheres.
    InwardWhenAllNegative,
    /// Tessellated spheres.
    Mirror,
    /// Cylinders along `axis`.
    Cylinder { axis: usize },
}

impl Facing {
    /// Whether the shape faces inward with these radii.
    fn inward(self, radius: DVec3) -> bool {
        let negative = |a: usize| radius[a] < 0.;
        match self {
            Self::InwardWhenAllNegative => (0..3).all(negative),
            Self::Mirror => (0..3).filter(|&a| negative(a)).count() % 2 == 1,
            Self::Cylinder { axis } => negative((axis + 1) % 3) != negative((axis + 2) % 3),
        }
    }
}

/// `mesh`, built with the absolute radii around `position`, mirrored on
/// each axis whose `radius` is negative and turned to face as `facing`
/// says. Unchanged when no radius is negative.
pub(crate) fn apply(mut mesh: Mesh, position: DVec3, radius: DVec3, facing: Facing) -> Mesh {
    let negative: Vec<usize> = (0..3).filter(|&a| radius[a] < 0.).collect();
    if negative.is_empty() {
        return mesh;
    }
    for p in &mut mesh.vertices {
        for &a in &negative {
            p[a] = 2. * position[a] - p[a];
        }
    }
    // A mirror on an odd number of axes turns the polygons inside out.
    let mirrored_inward = negative.len() % 2 == 1;
    if mirrored_inward != facing.inward(radius) {
        reverse_every_polygon(&mut mesh);
    }
    mesh
}

/// Turn every polygon of a freshly built primitive the other way: the
/// first corner stays first and the rest reverse, with every corner map
/// (as Flip does, polygons/flip.rs).
fn reverse_every_polygon(mesh: &mut Mesh) {
    fn flip<T>(row: &mut [T]) {
        if row.len() > 1 {
            row[1..].reverse();
        }
    }
    for fi in 0..mesh.faces.len() {
        flip(&mut mesh.faces[fi].vertices);
        if let Some(uv) = &mut mesh.faces[fi].uv {
            flip(uv);
        }
        for map in mesh.uv_maps.values_mut() {
            flip(&mut map[fi]);
        }
        let attributes = &mut mesh.attributes;
        for map in attributes.uv_records.values_mut() {
            flip(&mut map[fi]);
        }
        for map in attributes.corner_weights.values_mut() {
            flip(&mut map[fi]);
        }
        for map in attributes.corner_colors.values_mut() {
            flip(&mut map[fi]);
        }
        for map in attributes.corner_normals.values_mut() {
            flip(&mut map[fi]);
        }
        for map in attributes.typed_maps.values_mut() {
            if !map.corners.is_empty() {
                flip(&mut map.corners[fi]);
            }
        }
    }
}

/// Whether radii have a preview: anything but a line (exactly two radii
/// 0). All three 0 previews as nothing.
pub fn shows(radius: DVec3) -> bool {
    radius.is_finite() && (0..3).filter(|&a| radius[a] == 0.).count() != 2
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Signed volume: positive when the polygons face outward.
    fn volume(mesh: &Mesh) -> f64 {
        let mut v = 0.;
        for face in mesh.faces.iter() {
            let p: Vec<DVec3> = face
                .vertices
                .iter()
                .map(|&i| mesh.vertices[i as usize])
                .collect();
            for i in 1..p.len() - 1 {
                v += p[0].dot(p[i].cross(p[i + 1]));
            }
        }
        v / 6.
    }

    fn sphere(radius: DVec3, level: Option<u32>, quad_ball: bool) -> crate::SphereShape {
        crate::SphereShape {
            radius,
            level,
            quad_ball,
            ..Default::default()
        }
    }

    /// The research table, row by row: X, Y, Z, X+Y, X+Z, Y+Z, X+Y+Z.
    const ROWS: [[bool; 3]; 7] = [
        [true, false, false],
        [false, true, false],
        [false, false, true],
        [true, true, false],
        [true, false, true],
        [false, true, true],
        [true, true, true],
    ];

    fn signed(row: [bool; 3]) -> DVec3 {
        DVec3::from_array(row.map(|n| if n { -0.5 } else { 0.5 }))
    }

    #[test]
    fn negative_radii_face_as_measured() {
        let globe_in = [false, false, false, false, false, false, true];
        let tessellated_in = [true, true, true, false, false, false, true];
        let cylinder_in = [true, false, true, true, false, true, false];
        for (i, row) in ROWS.into_iter().enumerate() {
            let r = signed(row);
            let cases = [
                ("globe", sphere(r, None, false).mesh().unwrap(), globe_in[i]),
                (
                    "quad ball",
                    sphere(r, Some(2), true).mesh().unwrap(),
                    globe_in[i],
                ),
                (
                    "tessellated",
                    sphere(r, Some(2), false).mesh().unwrap(),
                    tessellated_in[i],
                ),
                (
                    "cylinder",
                    crate::CylinderShape {
                        radius: r,
                        ..Default::default()
                    }
                    .mesh()
                    .unwrap(),
                    cylinder_in[i],
                ),
            ];
            for (name, mesh, inward) in cases {
                assert_eq!(volume(&mesh) < 0., inward, "{name} {row:?}");
            }
        }
    }

    #[test]
    fn a_negative_radius_fills_the_same_space() {
        let plus = sphere(DVec3::splat(0.5), None, false).mesh().unwrap();
        let minus = sphere(DVec3::new(-0.5, 0.5, -0.5), None, false)
            .mesh()
            .unwrap();
        let bounds = |m: &Mesh| {
            m.vertices
                .iter()
                .fold((DVec3::MAX, DVec3::MIN), |(lo, hi), p| {
                    (lo.min(*p), hi.max(*p))
                })
        };
        let (a, b) = (bounds(&plus), bounds(&minus));
        assert!((a.0 - b.0).length() < 1e-9 && (a.1 - b.1).length() < 1e-9);
        assert_eq!(plus.faces.len(), minus.faces.len());
    }

    #[test]
    fn every_radius_zero_makes_nothing() {
        let mesh = sphere(DVec3::ZERO, None, false).mesh().unwrap();
        assert!(mesh.vertices.is_empty() && mesh.faces.is_empty());
        let mesh = crate::CylinderShape {
            radius: DVec3::ZERO,
            ..Default::default()
        }
        .mesh()
        .unwrap();
        assert!(mesh.vertices.is_empty() && mesh.faces.is_empty());
        assert!(shows(DVec3::ZERO));
        assert!(!shows(DVec3::new(0., 0., 1.)));
    }
}
