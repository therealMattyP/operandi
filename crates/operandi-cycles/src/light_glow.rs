//! Which sides of a light's surface glow (#3247).
//!
//! A light's shape casts no shadow, so light from the inside of a closed
//! shape's far wall passes straight through its near wall and lights the
//! scene a second time. A closed shape therefore glows on its outside only.
//! An open one, such as a single polygon, glows on both sides.
use super::{RenderMesh, ShaderOp};
use glam::DVec3;
use operandi_core::shader_eval::GeometryInput;
use std::collections::HashMap;

/// The least volume, as a share of the cube of a shape's size, that tells
/// its inside from its outside. Below it the shape is as good as flat.
const LEAST_VOLUME: f64 = 1e-9;

/// The sides of its polygons a light's surface glows on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GlowSide {
    Both,
    Front,
    /// A closed shape whose polygons face inwards.
    Back,
}

impl GlowSide {
    /// The sides that are the outside of the shape `meshes` make together;
    /// both when it isn't closed.
    pub(crate) fn outside(meshes: &[RenderMesh]) -> Self {
        let mut points: HashMap<[u32; 3], u32> = HashMap::new();
        // Per edge (low point, high point): how many more triangles run
        // along it one way than the other. All 0 = closed, and wound alike.
        let mut edges: HashMap<(u32, u32), i32> = HashMap::new();
        let Some(origin) = meshes.iter().find_map(|m| m.positions.first()) else {
            return Self::Both;
        };
        let origin = DVec3::from(origin.map(f64::from));
        let (mut volume, mut size) = (0.0, 0.0_f64);
        for mesh in meshes {
            for t in &mesh.triangles {
                let corners = t.map(|i| mesh.positions[i as usize]);
                // Meshes meet where their points are the same numbers; + 0
                // makes -0 and 0 one.
                let ids = corners.map(|p| {
                    let next = points.len() as u32;
                    *points.entry(p.map(|v| (v + 0.0).to_bits())).or_insert(next)
                });
                for (a, b) in [(0, 1), (1, 2), (2, 0)].map(|(i, k)| (ids[i], ids[k])) {
                    *edges.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 };
                }
                let [a, b, c] = corners.map(|p| DVec3::from(p.map(f64::from)) - origin);
                volume += a.dot(b.cross(c)) / 6.0;
                size = size.max(a.length()).max(b.length()).max(c.length());
            }
        }
        // A point's edge to itself (a sliver) closes nothing and opens nothing.
        let open = edges.iter().any(|((a, b), n)| a != b && *n != 0);
        if open || volume.abs() <= LEAST_VOLUME * size.powi(3) {
            Self::Both
        } else if volume > 0.0 {
            Self::Front
        } else {
            Self::Back
        }
    }

    /// Adds what makes op `colour` black on the sides that don't glow,
    /// with `black` a black op; the op to read instead of `colour`.
    pub(crate) fn mask(self, ops: &mut Vec<ShaderOp>, colour: i32, black: i32) -> i32 {
        let (front, back) = match self {
            Self::Both => return colour,
            Self::Front => (colour, black),
            Self::Back => (black, colour),
        };
        let backfacing = ops.len() as i32;
        ops.push(ShaderOp {
            op: ShaderOp::GEOMETRY,
            mode: GeometryInput::BackFacing.code(),
            ..super::BLANK_OP
        });
        ops.push(ShaderOp {
            op: ShaderOp::MIX,
            a: front,
            b: back,
            fac: backfacing,
            ..super::BLANK_OP
        });
        backfacing + 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use operandi_core::camera_light::{LightKind, LightSettings};
    use operandi_core::mesh::Mesh;
    use operandi_core::scene::Scene;

    /// The side a mesh light glowing with `mesh` glows on.
    fn side(mesh: Mesh) -> GlowSide {
        let mut scene = Scene::default();
        scene.new_mesh().unwrap();
        scene.items.last_mut().unwrap().mesh = mesh.into();
        GlowSide::outside(&crate::scene_meshes(&scene).unwrap())
    }

    fn cube() -> Mesh {
        Mesh::box_mesh(DVec3::new(0.3, 7.0, -2.1), DVec3::new(0.3, 1.0, 2.0), 1).unwrap()
    }

    fn turned(mut mesh: Mesh, faces: std::ops::Range<usize>) -> Mesh {
        for f in &mut mesh.faces[faces] {
            f.vertices.reverse();
        }
        mesh
    }

    #[test]
    fn only_closed_shapes_have_an_outside() {
        assert_eq!(side(cube()), GlowSide::Front);
        let all = cube().faces.len();
        assert_eq!(side(turned(cube(), 0..all)), GlowSide::Back);
        // Polygons that don't face alike, and an open box.
        assert_eq!(side(turned(cube(), 0..1)), GlowSide::Both);
        let mut open = cube();
        open.faces.pop();
        assert_eq!(side(open), GlowSide::Both);
        assert_eq!(GlowSide::outside(&[]), GlowSide::Both);
    }

    /// A shape in several materials is several meshes, closed together.
    #[test]
    fn a_closed_shape_in_two_materials_is_closed() {
        let mut two = cube();
        two.faces[0].material = "Other".into();
        let mut scene = Scene::default();
        scene.new_mesh().unwrap();
        scene.items.last_mut().unwrap().mesh = two.into();
        let mut meshes = crate::scene_meshes(&scene).unwrap();
        if let [one] = &meshes[..] {
            // One surface to the shader tree: part it by hand.
            let (mut a, mut b) = (one.clone(), one.clone());
            a.triangles.truncate(2);
            b.triangles.drain(..2);
            assert_eq!(GlowSide::outside(&[a.clone()]), GlowSide::Both);
            meshes = vec![a, b];
        }
        assert!(meshes.len() > 1);
        assert_eq!(GlowSide::outside(&meshes), GlowSide::Front);
    }

    /// The light itself asks for the sides (and not the cylinder's).
    #[test]
    fn mesh_lights_mask_only_closed_shapes() {
        for (mesh, masked) in [
            (cube(), true),
            (
                Mesh {
                    faces: cube().faces[..1].to_vec().into(),
                    ..cube()
                },
                false,
            ),
        ] {
            let mut scene = Scene::default();
            scene.new_mesh().unwrap();
            let item = scene.items.last_mut().unwrap();
            item.mesh = mesh.into();
            let mut light = LightSettings::new(LightKind::Mesh);
            light.prototype = Some(item.id);
            scene.add_light(light, Default::default()).unwrap();
            let glowing = &crate::light_meshes(&scene, true).unwrap()[0];
            let ops = &glowing.shader.as_ref().unwrap().ops;
            assert_eq!(ops.iter().any(|o| o.op == ShaderOp::GEOMETRY), masked);
        }
    }
}
