//! Strands for Cycles: a polyline on a mesh with a "widths" weight map
//! (Grow Strands writes it, root to tip) renders as a round Cycles curve
//! with that width, shaded with a hair BSDF (`OcSurface.hair`). So do
//! curves a USD file gave widths: a Curve, B-Spline or Bezier goes as the
//! curve it draws. Polylines without the map stay out of renders, as
//! modeling curves always have.

use crate::RenderMesh;
use operandi_core::Mesh;
use operandi_core::meshop_strand_grow::WIDTHS_MAP;
use operandi_core::meshop_strand_tubes::drawn_strand;
use std::borrow::Cow;

/// The width of a strand point the map leaves out: Grow Strands' own
/// default root width (1 mm).
const DEFAULT_WIDTH: f64 = 0.001;

/// Polyline `index` of `mesh` as curve keys (x, y, z, radius), or `None`
/// when it isn't a strand: not a polyline, under two points, or a mesh
/// without the widths map. A smooth curve is sampled as it draws, and a
/// closed one ends where it started.
pub(crate) fn strand_keys(mesh: &Mesh, index: usize) -> Option<Vec<[f32; 4]>> {
    let widths = mesh.attributes.typed_maps.get(WIDTHS_MAP)?;
    let width = |v: u32| {
        let width = widths.points.get(&v).and_then(|w| w.first()).copied();
        width.unwrap_or(DEFAULT_WIDTH)
    };
    let line = drawn_strand(mesh, index, width)?;
    let mut keys: Vec<[f32; 4]> = (line.points.iter().zip(&line.radii))
        .map(|(p, r)| [p.x as f32, p.y as f32, p.z as f32, *r as f32])
        .collect();
    if line.closed {
        keys.push(keys[0]);
    }
    Some(keys)
}

/// Adds one strand's keys to a strand mesh (`curve_firsts` starts as
/// `[0]`).
pub(crate) fn push_strand(r: &mut RenderMesh, keys: &[[f32; 4]]) {
    if r.curve_firsts.is_empty() {
        r.curve_firsts.push(0);
    }
    r.curve_keys.extend_from_slice(keys);
    r.curve_firsts.push(r.curve_keys.len() as u32);
}

/// The points a mesh moves by across the shutter: its strands' keys, or
/// its triangles' points.
pub(crate) fn moving_points(r: &RenderMesh) -> Cow<'_, [[f32; 3]]> {
    if is_strands(r) {
        Cow::Owned(r.curve_keys.iter().map(|k| [k[0], k[1], k[2]]).collect())
    } else {
        Cow::Borrowed(&r.positions)
    }
}

/// True for a mesh Cycles draws as strands.
pub(crate) fn is_strands(r: &RenderMesh) -> bool {
    r.curve_firsts.len() >= 2 && r.curve_keys.len() >= 2
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;
    use operandi_core::PolygonRepresentation;
    use operandi_core::curves::CurveKind;
    use operandi_core::meshop_strand_tubes::SPAN_POINTS;

    fn strand_mesh(widths: bool) -> Mesh {
        let mut mesh = Mesh::default();
        for i in 0..3 {
            mesh.vertices.push(DVec3::new(0.0, f64::from(i) * 0.1, 0.0));
        }
        mesh.faces.push(operandi_core::Face {
            vertices: vec![0, 1, 2],
            uv: None,
            material: Default::default(),
            smooth: false,
            part: None,
            material_label: None,
        });
        mesh.attributes
            .representations
            .push(operandi_core::PolygonRepresentation::Polyline {
                closed: false,
                curve: operandi_core::CurveKind::Line,
            });
        if widths {
            let map = operandi_core::mesh_attributes::TypedMap {
                kind: "weight1".into(),
                dimension: 1,
                zero_default: true,
                points: [(0, vec![0.002]), (1, vec![0.001])].into(),
                corners: Vec::new(),
            };
            mesh.attributes.typed_maps.insert(WIDTHS_MAP.into(), map);
        }
        mesh
    }

    #[test]
    fn a_polyline_with_widths_becomes_keys_with_half_the_width() {
        let keys = strand_keys(&strand_mesh(true), 0).unwrap();
        assert_eq!(keys.len(), 3);
        assert_eq!(keys[0][3], 0.001);
        assert_eq!(keys[1][3], 0.0005);
        // Left out of the map: the default root width.
        assert_eq!(keys[2][3], 0.0005);
        assert!((keys[2][1] - 0.2).abs() < 1e-6);
    }

    /// Four points in a zigzag as one line element, 2 mm wide at its first
    /// point and 1 mm at the others.
    fn zigzag(curve: CurveKind, closed: bool) -> Mesh {
        let mut mesh = strand_mesh(true);
        mesh.vertices = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]
            .map(|[x, y]| DVec3::new(x, y, 0.0))
            .to_vec();
        mesh.faces[0].vertices = vec![0, 1, 2, 3];
        mesh.attributes.representations[0] = PolygonRepresentation::Polyline { closed, curve };
        let widths = mesh.attributes.typed_maps.get_mut(WIDTHS_MAP).unwrap();
        widths.points = [0.002, 0.001, 0.001, 0.001]
            .iter()
            .enumerate()
            .map(|(k, w)| (k as u32, vec![*w]))
            .collect();
        mesh
    }

    #[test]
    fn smooth_curves_render_as_they_draw_not_through_their_control_points() {
        for kind in [CurveKind::Bezier, CurveKind::BSpline] {
            let keys = strand_keys(&zigzag(kind, false), 0).unwrap();
            assert_eq!(keys.len(), SPAN_POINTS + 1, "{kind:?}: one span");
            assert_eq!(keys[0][..3], [0.0, 0.0, 0.0]);
            assert_eq!(keys[SPAN_POINTS][..3], [1.0, 0.0, 0.0]);
            // The cubic through these four rises to 3/4, its handles to 1.
            let top = keys.iter().map(|k| k[1]).fold(0.0, f32::max);
            assert!((top - 0.75).abs() < 1e-6, "{kind:?}: {top}");
            assert_eq!(keys[0][3], 0.001, "{kind:?}: half the first width");
            assert_eq!(keys[SPAN_POINTS][3], 0.0005);
            assert!(keys.windows(2).all(|k| k[1][3] <= k[0][3]), "{kind:?}");
        }
    }

    #[test]
    fn a_closed_curve_ends_where_it_starts() {
        let line = strand_keys(&zigzag(CurveKind::Line, true), 0).unwrap();
        assert_eq!(line.len(), 5);
        assert_eq!(line[0], line[4]);
        let smooth = CurveKind::Curve {
            start_control: false,
            end_control: false,
        };
        for kind in [smooth, CurveKind::BSpline] {
            let keys = strand_keys(&zigzag(kind, true), 0).unwrap();
            assert_eq!(keys.len(), 4 * SPAN_POINTS + 1, "{kind:?}: four spans");
            assert_eq!(keys.first(), keys.last(), "{kind:?}");
        }
    }

    #[test]
    fn a_polyline_without_widths_is_no_strand() {
        assert!(strand_keys(&strand_mesh(false), 0).is_none());
    }

    /// A scene of one item: a box with a strand, with or without widths.
    fn strand_scene(widths: bool) -> operandi_core::Scene {
        let mut mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap();
        let first = mesh.vertices.len() as u32;
        let strand = strand_mesh(widths);
        mesh.vertices.extend(&strand.vertices);
        let mut face = strand.faces[0].clone();
        face.vertices.iter_mut().for_each(|v| *v += first);
        mesh.faces.push(face);
        let mut reps = mesh.attributes.representations.clone();
        reps.resize(
            mesh.faces.len() - 1,
            operandi_core::PolygonRepresentation::default(),
        );
        reps.push(strand.attributes.representations[0]);
        mesh.attributes.representations = reps;
        if let Some(map) = strand.attributes.typed_maps.get(WIDTHS_MAP) {
            let mut map = map.clone();
            map.points = map
                .points
                .iter()
                .map(|(k, w)| (k + first, w.clone()))
                .collect();
            mesh.attributes.typed_maps.insert(WIDTHS_MAP.into(), map);
        }
        let mut scene = operandi_core::Scene::default();
        scene.new_mesh().unwrap();
        scene.items.last_mut().unwrap().mesh = mesh.into();
        scene
    }

    #[test]
    fn a_strand_with_widths_renders_as_its_own_curve_mesh() {
        let meshes = crate::scene_meshes(&strand_scene(true)).unwrap();
        let strands: Vec<_> = meshes.iter().filter(|m| is_strands(m)).collect();
        assert_eq!(strands.len(), 1, "one strand mesh beside the box");
        let r = strands[0];
        assert!(r.triangles.is_empty());
        assert_eq!(r.curve_firsts, vec![0, 3]);
        assert_eq!(r.curve_keys[0][3], 0.001, "half the root width");
        let boxes = meshes.iter().filter(|m| !m.triangles.is_empty()).count();
        assert_eq!(boxes, 1, "the box still renders");
    }

    #[test]
    fn a_polyline_without_widths_stays_out_of_renders() {
        let meshes = crate::scene_meshes(&strand_scene(false)).unwrap();
        assert!(meshes.iter().all(|m| !is_strands(m)));
        assert_eq!(meshes.len(), 1);
    }

    #[test]
    fn hair_on_a_subdivided_surface_still_renders() {
        use operandi_core::subdivision::{Toggle, toggle};
        let plain = strand_scene(true);
        let keys_of = |scene: &operandi_core::Scene| {
            let meshes = crate::scene_meshes(scene).unwrap();
            let hair: Vec<_> = meshes.iter().filter(|m| is_strands(m)).collect();
            assert_eq!(hair.len(), 1);
            let skin = meshes.iter().find(|m| !m.triangles.is_empty()).unwrap();
            (hair[0].curve_keys.clone(), skin.triangles.len())
        };
        let (keys, flat) = keys_of(&plain);
        for kind in [Toggle::Subdivision, Toggle::CatmullClark] {
            let mut scene = strand_scene(true);
            let item = scene.items.last_mut().unwrap();
            let skin: Vec<u32> = (0..item.mesh.faces.len() as u32 - 1).collect();
            item.mesh = toggle(&item.mesh, &skin, kind).unwrap().into();
            let (smooth_keys, triangles) = keys_of(&scene);
            assert_eq!(smooth_keys, keys, "{kind:?}");
            assert!(triangles > flat, "{kind:?}: the surface is subdivided");
        }
    }

    #[test]
    fn hair_moves_and_bends_across_the_shutter() {
        use operandi_core::motion_blur::ItemMotion;
        let at = |x: f32, tip: f32| {
            let mut r = RenderMesh {
                item_id: 1,
                transform: Some([1.0, 0.0, 0.0, x, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]),
                ..Default::default()
            };
            push_strand(&mut r, &[[0.0, 0.0, 0.0, 0.001], [tip, 1.0, 0.0, 0.001]]);
            vec![r]
        };
        let mut meshes = at(1.0, 0.1);
        let samples = [at(0.0, 0.0), at(1.0, 0.1), at(2.0, 0.2)];
        crate::motion_samples::attach(&mut meshes, &samples, |_| ItemMotion::default());
        let motion = &meshes[0].motion;
        assert_eq!(motion.transforms.len(), 3, "a moving head carries its hair");
        assert_eq!(motion.positions.len(), 3, "and the hair bends");
        assert_eq!(motion.positions[2], [[0.0, 0.0, 0.0], [0.2, 1.0, 0.0]]);
        crate::validate_meshes(&meshes).unwrap();
    }

    #[test]
    fn renderer_kits_get_no_empty_mesh_for_hair() {
        let scene = strand_scene(true);
        let meshes = crate::scene_meshes(&scene).unwrap();
        assert_eq!(meshes.len(), 2);
        let view =
            crate::View::perspective(DVec3::new(0., 1., 8.), DVec3::X, DVec3::Y, -DVec3::Z, 0.4);
        let settings = crate::Settings::studio(64, 64, view);
        let sent = crate::snapshot::snapshot(&scene, &meshes, &settings, &[]);
        assert_eq!(sent.meshes.len(), 1, "only the box");
        assert!(!sent.meshes[0].triangles.0.is_empty());
        assert!(
            sent.notes.iter().any(|n| n.contains("Hair")),
            "{:?}",
            sent.notes
        );
    }

    #[test]
    fn strands_add_up_with_their_starts() {
        let mut r = RenderMesh::default();
        push_strand(&mut r, &[[0.0; 4]; 3]);
        push_strand(&mut r, &[[0.0; 4]; 2]);
        assert_eq!(r.curve_firsts, vec![0, 3, 5]);
        assert!(is_strands(&r));
    }
}
