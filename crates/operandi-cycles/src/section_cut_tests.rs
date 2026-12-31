//! Section Cuts in the meshes a render gets (section_cut.rs). Acceptance
//! criteria:
//!
//! 1. A cut solid stays closed: its volume is the solid's less the box's,
//!    for a box anywhere, turned, scaled or mirrored (SCT-03, 04, 12).
//! 2. The scene's meshes don't change, and a hidden cutter doesn't cut
//!    (SCT-01, 05).
//! 3. Several boxes take away what is in any of them, with no wall between
//!    those that touch (SCT-32, 33).
//! 4. The cut face takes the target's material, or the cutter's own when
//!    one is made for it (SCT-20, 21).
//! 5. Clip Enable off keeps a material whole (SCT-07).
//! 6. UVs and vertex maps run on across the cut.
//! 7. Copies of an Instancer are cut each at its own place (SCT-50).
use super::*;
use crate::scene_meshes;
use operandi_core::item_list::AddItemKind;
use operandi_core::shader_tree::{GroupMask, NewLayer, NodeId};
use operandi_core::{Command, Editor, Mesh, Transform};

/// A scene with a block from `low` to `high`; returns the block's id.
fn block(e: &mut Editor, low: DVec3, high: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let id = e.scene.active().unwrap().id;
    let mesh = Mesh::box_mesh((low + high) / 2., high - low, 0).unwrap();
    e.scene.item_mut(id).unwrap().mesh = mesh.into();
    id
}

fn cutter(e: &mut Editor, transform: Transform) -> u64 {
    e.dispatch(Command::AddItem(AddItemKind::SectionCut))
        .unwrap();
    let id = e.scene.selection.item.unwrap();
    e.scene.item_mut(id).unwrap().transform = transform;
    id
}

/// A cutter whose box goes from `low` to `high`.
fn cutter_box(e: &mut Editor, low: DVec3, high: DVec3) -> u64 {
    let place = Transform {
        translation: (low + high) / 2.,
        scale: high - low,
        ..Default::default()
    };
    cutter(e, place)
}

fn triangles(meshes: &[RenderMesh]) -> Vec<[DVec3; 3]> {
    let mut out = Vec::new();
    for m in meshes {
        let points = m.world_positions();
        let mirrored = matrix(m.transform.as_ref()).determinant() < 0.;
        for t in &m.triangles {
            let [a, b, c] = t.map(|i| Vec3::from(points[i as usize]).as_dvec3());
            out.push(if mirrored { [a, c, b] } else { [a, b, c] });
        }
    }
    out
}

/// The volume inside, after checking that the surface is closed.
fn volume(meshes: &[RenderMesh]) -> f64 {
    let all = triangles(meshes);
    let around: DVec3 = all.iter().map(|[a, b, c]| (b - a).cross(c - a)).sum();
    assert!(around.length() < 1e-4, "not closed: {around}");
    all.iter().map(|[a, b, c]| a.dot(b.cross(*c)) / 6.).sum()
}

#[track_caller]
fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-4, "{a} instead of {b}");
}

/// The area of `item`'s meshes facing `way`.
fn area_facing(meshes: &[RenderMesh], way: DVec3) -> f64 {
    (triangles(meshes).iter())
        .map(|[a, b, c]| (b - a).cross(c - a) / 2.)
        .filter(|n| n.normalize_or_zero().dot(way) > 0.999)
        .map(|n| n.length())
        .sum()
}

#[test]
fn a_box_takes_its_corner_and_the_cut_is_closed() {
    let mut e = Editor::default();
    block(&mut e, DVec3::ZERO, DVec3::splat(2.));
    // Radius 0.5 is half the side: a 1 m box, half of it in the block's
    // corner on every axis.
    let id = cutter(&mut e, Transform::default());
    let before = e.scene.clone();
    let meshes = scene_meshes(&e.scene).unwrap();
    close(volume(&meshes), 8. - 0.125);
    // Copies of one mesh are cut differently: none passes for another.
    assert!(meshes.iter().all(|m| m.shared_geometry.is_none()));
    assert_eq!(e.scene, before);
    // Every corner's normal faces the way its triangle does.
    for m in &meshes {
        for (t, normals) in m.triangles.iter().zip(m.normals.chunks(3)) {
            let [a, b, c] = t.map(|i| Vec3::from(m.positions[i as usize]));
            let n = (b - a).cross(c - a).normalize_or_zero();
            assert!(normals.iter().all(|k| n.dot(Vec3::from(*k)) > 0.99));
        }
    }
    e.scene.item_mut(id).unwrap().visible = false;
    close(volume(&scene_meshes(&e.scene).unwrap()), 8.);
}

#[test]
fn turned_scaled_and_mirrored_boxes_and_targets_stay_closed() {
    for scale in [DVec3::new(1., 0.5, 2.), DVec3::new(-1., 0.5, 2.)] {
        for target in [DVec3::ONE, DVec3::new(1., -1., 1.)] {
            let mut e = Editor::default();
            let id = block(&mut e, DVec3::splat(-2.), DVec3::splat(2.));
            e.scene.item_mut(id).unwrap().transform.scale = target;
            let place = Transform {
                translation: DVec3::new(0.1, 0.2, -0.3),
                rotation: DVec3::new(0.3, 0.7, 1.1),
                scale,
                ..Default::default()
            };
            cutter(&mut e, place);
            // Wholly inside: a room of the box's own size.
            close(volume(&scene_meshes(&e.scene).unwrap()), 64. - 1.);
        }
    }
}

#[test]
fn boxes_take_away_what_is_in_any_of_them() {
    let cut = |boxes: &[(DVec3, DVec3)]| {
        let mut e = Editor::default();
        block(&mut e, DVec3::ZERO, DVec3::splat(4.));
        for (low, high) in boxes {
            cutter_box(&mut e, *low, *high);
        }
        scene_meshes(&e.scene).unwrap()
    };
    let at = DVec3::new;
    // Side by side, 2 x 1 x 1 together: no wall between them.
    let touching = cut(&[
        (at(1., 1., 1.), at(2., 2., 2.)),
        (at(2., 1., 1.), at(3., 2., 2.)),
    ]);
    close(volume(&touching), 64. - 2.);
    close(area_facing(&touching, DVec3::X), 16. + 1.);
    // Overlapping, and ending at the same plane x = 1.
    let overlapping = cut(&[
        (at(1., 1., 1.), at(2., 2., 2.)),
        (at(1., 1.5, 1.), at(3., 3., 2.)),
    ]);
    close(volume(&overlapping), 64. - (1. + 3. - 0.5));
    close(area_facing(&overlapping, DVec3::X), 16. + 2.);
    // One inside the other.
    let nested = cut(&[
        (at(1., 1., 1.), at(3., 3., 3.)),
        (at(1.5, 1.5, 1.5), at(2., 2., 2.)),
    ]);
    close(volume(&nested), 64. - 8.);
}

#[test]
fn a_target_flush_with_the_box_leaves_no_skin() {
    let mut e = Editor::default();
    // Numbers single precision can't hold exactly.
    block(&mut e, DVec3::splat(0.1), DVec3::splat(0.7));
    cutter_box(&mut e, DVec3::new(0.1, 0.1, 0.3), DVec3::new(0.7, 0.7, 0.7));
    let meshes = scene_meshes(&e.scene).unwrap();
    close(volume(&meshes), 0.6 * 0.6 * 0.2);
    // Nothing left round where the rest was.
    assert!(triangles(&meshes).iter().flatten().all(|p| p.z < 0.301));
}

/// The scene's Material Groups for one item, with a Material of `color`.
fn material_for(e: &mut Editor, item: u64, color: [f64; 3]) -> NodeId {
    let tree = &mut e.scene.shader_tree;
    let group = tree.add(NewLayer::Group, None).unwrap();
    let material = tree.add(NewLayer::Material, Some(group)).unwrap();
    for n in tree.nodes.iter_mut() {
        if n.id == group {
            n.kind = NodeKind::Group(GroupMask {
                item: ItemMask::Item(item),
                ..Default::default()
            });
        } else if n.id == material
            && let NodeKind::Material(m) = &mut n.kind
        {
            m.diffuse_color = color;
        }
    }
    material
}

/// The meshes that are cut faces of the side facing +X, with that area.
fn faces_x(meshes: &[RenderMesh]) -> Vec<(u64, f64)> {
    (meshes.iter())
        .map(|m| (m.item_id, area_facing(std::slice::from_ref(m), DVec3::X)))
        .filter(|(_, area)| *area > 1e-6)
        .collect()
}

#[test]
fn the_cut_face_takes_the_targets_material_or_the_cutters_own() {
    let mut e = Editor::default();
    let wall = block(&mut e, DVec3::ZERO, DVec3::new(2., 2., 2.));
    let pipe = block(&mut e, DVec3::new(0., 0.9, 0.9), DVec3::new(2., 1.1, 1.1));
    let id = cutter_box(&mut e, DVec3::splat(-1.) + 2. * DVec3::X, DVec3::splat(5.));
    let red = material_for(&mut e, wall, [1., 0., 0.]);
    // No material of its own: each target's, with the pipe in the wall.
    let meshes = scene_meshes(&e.scene).unwrap();
    let mut faces = faces_x(&meshes);
    faces.sort_by_key(|f| f.0);
    assert_eq!((faces[0].0, faces[1].0), (wall, pipe));
    close(faces[0].1, 4. - 0.04);
    close(faces[1].1, 0.04);
    let shown = meshes.iter().filter(|m| m.item_id == wall);
    assert!(shown.map(|m| &m.principled).all(|p| p.is_some()));
    // One made for it: the whole cut face, as the cutter's.
    let white = material_for(&mut e, id, [1.; 3]);
    let meshes = scene_meshes(&e.scene).unwrap();
    let faces = faces_x(&meshes);
    assert_eq!(faces.len(), 1);
    assert_eq!(faces[0].0, id);
    close(faces[0].1, 4.);
    assert_ne!(red, white);
    // Own Material off: the targets' again.
    let item = e.scene.item_mut(id).unwrap();
    item.section_cut.as_mut().unwrap().own_material = false;
    let faces = faces_x(&scene_meshes(&e.scene).unwrap());
    assert!(faces.len() == 2 && faces.iter().all(|f| f.0 != id));
}

#[test]
fn clip_enable_off_keeps_a_material_whole() {
    let mut e = Editor::default();
    let kept = block(&mut e, DVec3::ZERO, DVec3::splat(2.));
    block(&mut e, DVec3::new(5., 0., 0.), DVec3::new(7., 2., 2.));
    cutter_box(&mut e, DVec3::splat(-1.), DVec3::new(10., 1., 5.));
    let material = material_for(&mut e, kept, [1., 0., 0.]);
    close(volume(&scene_meshes(&e.scene).unwrap()), 8.);
    for n in e.scene.shader_tree.nodes.iter_mut() {
        if n.id == material
            && let NodeKind::Material(m) = &mut n.kind
        {
            m.more.clip_enable = false;
        }
    }
    close(volume(&scene_meshes(&e.scene).unwrap()), 8. + 4.);
}

#[test]
fn corners_keep_their_values_through_the_cut() {
    // A sheet from 0 to 4 with UVs and an attribute saying where each
    // corner is, moved by 1 in x, and a hole of 1 x 2 in it.
    let positions = vec![[0., 0., 0.], [4., 0., 0.], [4., 4., 0.], [0., 4., 0.]];
    let triangles = vec![[0u32, 1, 2], [0, 2, 3]];
    let corners: Vec<[f32; 3]> = (triangles.iter().flatten())
        .map(|&i| positions[i as usize])
        .collect();
    let mut sheet = RenderMesh {
        uvs: corners.iter().map(|p| [p[0], p[1]]).collect(),
        attributes: corners.iter().map(|p| [p[1], p[0], 0., 1.]).collect(),
        normals: vec![[0., 0., 1.]; 6].into(),
        smooth: vec![1, 0].into(),
        transform: Some([1., 0., 0., 1., 0., 1., 0., 0., 0., 0., 1., 0.]),
        positions: positions.into(),
        triangles: triangles.into(),
        ..Default::default()
    };
    let mut e = Editor::default();
    let id = cutter_box(&mut e, DVec3::new(2., 1., -1.), DVec3::new(3., 3., 1.));
    let from_box = e.scene.world_matrix(id).unwrap() * DMat4::from_scale(DVec3::splat(0.5));
    let place = matrix(sheet.transform.as_ref());
    let cutter = Cutter {
        item: e.scene.item(id).unwrap(),
        world: DMat4::IDENTITY,
        from_box,
        to_box: from_box.inverse(),
        own_material: false,
    };
    cut_surface(&mut sheet, &cutter, &place);
    let r = &sheet;
    let count = r.triangles.len() * 3;
    assert_eq!(
        (r.uvs.len(), r.normals.len(), r.attributes.len()),
        (count, count, count)
    );
    assert_eq!(r.smooth.len(), r.triangles.len());
    let mut area = 0.;
    for (t, tri) in r.triangles.iter().enumerate() {
        let p = tri.map(|i| Vec3::from(r.positions[i as usize]));
        area += (p[1] - p[0]).cross(p[2] - p[0]).z / 2.;
        for (k, at) in p.iter().enumerate() {
            let (uv, a) = (r.uvs[t * 3 + k], r.attributes[t * 3 + k]);
            assert!(at.truncate().distance(Vec2::from(uv)) < 1e-5);
            assert!((a[0] - at.y).abs() < 1e-5 && (a[1] - at.x).abs() < 1e-5);
        }
    }
    close(f64::from(area), 14.);
}

#[test]
fn copies_are_cut_each_at_its_own_place() {
    use operandi_core::evaluate::Purpose;
    use operandi_core::replicator::Replicator;
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let cloud = e.scene.active().unwrap().id;
    e.scene.item_mut(cloud).unwrap().mesh = Mesh {
        vertices: vec![DVec3::new(-3., 0., 0.), DVec3::new(3., 0., 0.)],
        ..Default::default()
    }
    .into();
    let proto = block(&mut e, DVec3::splat(-0.5), DVec3::splat(0.5));
    e.dispatch(Command::AddItem(AddItemKind::Replicator))
        .unwrap();
    let rep = e.scene.selection.item.unwrap();
    e.dispatch(Command::SetReplicator {
        item: rep,
        settings: Box::new(Replicator {
            point_source: cloud,
            prototype: proto,
            ..Default::default()
        }),
    })
    .unwrap();
    e.scene.item_mut(proto).unwrap().visible = false;
    // Half of the copy at x = 3.
    cutter_box(&mut e, DVec3::new(3., -2., -2.), DVec3::new(9., 2., 2.));
    let scene = e.evaluated(Purpose::Final);
    let meshes = scene_meshes(&scene).unwrap();
    let left: Vec<_> = triangles(&meshes);
    close(volume(&meshes), 1.5);
    let far = left.iter().flatten().map(|p| p.x).fold(f64::MIN, f64::max);
    close(far, 3.);
}

/// A pipe through a wall shows its own material across the wall's cut face,
/// though neither lies inside the other (SCT-31).
#[test]
fn a_pipe_shows_where_it_runs_through_a_wall() {
    let mut e = Editor::default();
    let at = DVec3::new;
    let wall = block(&mut e, at(-0.3, 0., -1.4), at(0.3, 2.2, 1.4));
    let pipe = block(&mut e, at(-1.2, 1., -0.1), at(1.1, 1.14, 0.1));
    cutter_box(&mut e, at(-0.7, -0.15, 0.05), at(5.5, 3., 3.5));
    let meshes = scene_meshes(&e.scene).unwrap();
    let of = |item: u64| -> Vec<RenderMesh> {
        (meshes.iter())
            .filter(|m| m.item_id == item)
            .cloned()
            .collect()
    };
    // The pipe's cut face and the whole end left of the box; none of it
    // goes to the wall.
    close(area_facing(&of(pipe), DVec3::Z), 2.3 * 0.14);
    close(area_facing(&of(wall), DVec3::Z), 0.6 * (2.2 - 0.14));
}
