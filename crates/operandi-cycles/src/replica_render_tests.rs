//! Replicators (G8 RP-4): renders get every copy as its prototype's mesh
//! placed by the copy's matrix, built once and shared (same points and
//! triangles, so the Cycles session instances one mesh).
use super::*;
use operandi_core::evaluate::Purpose;
use operandi_core::{Command, Editor, Mesh, Mode, Tool};

#[test]
fn replicator_copies_render_as_shared_meshes() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh =
        Mesh::box_mesh(glam::DVec3::ZERO, glam::DVec3::splat(0.5), 0)
            .unwrap()
            .into();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    e.dispatch(Command::Activate(Tool::Array)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.duplicate.copier = Some(operandi_core::duplicate_copier::Copier::Replica);
    p.duplicate.array.count = [3, 1, 2];
    p.duplicate.placed = true;
    e.session.tweak_held = true;
    e.dispatch(Command::Preview(p)).unwrap();
    e.end_tweak();
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(
        scene_meshes(&e.scene).unwrap().len(),
        1,
        "the document: one mesh"
    );
    let meshes = scene_meshes(&e.evaluated(Purpose::Final)).unwrap();
    assert_eq!(meshes.len(), 6, "the original and five copies");
    let first = &meshes[1];
    for m in &meshes[2..] {
        assert_eq!(m.positions, first.positions);
        assert_eq!(m.triangles, first.triangles);
        assert_ne!(m.transform, first.transform);
    }
    assert_eq!(
        meshes[0].positions, first.positions,
        "the prototype's own mesh"
    );
}

/// #3246: a light's Light Linking treats a Replicator's copies as the mesh
/// they are made from, which is the one an item group can hold.
#[test]
fn copies_are_linked_to_lights_as_their_prototype() {
    use operandi_core::camera_light::{LightKind, LightLinking, LightSettings, LinkMode};
    use operandi_core::item_list::AddItemKind;
    use operandi_core::replicator::{self, Replicator};
    for mode in [LinkMode::Include, LinkMode::Exclude] {
        let mut e = Editor::default();
        let mut add = |mesh: Mesh| {
            e.dispatch(Command::NewMesh).unwrap();
            let item = e.scene.active_mut().unwrap();
            item.mesh = mesh.into();
            item.id
        };
        let proto = add(Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap());
        let cloud = add(Mesh {
            vertices: vec![DVec3::X * 3.0, DVec3::X * 6.0, DVec3::X * 9.0],
            ..Default::default()
        });
        let floor = add(Mesh::box_mesh(-DVec3::Y * 2.0, DVec3::ONE, 0).unwrap());
        e.dispatch(Command::AddItem(AddItemKind::Replicator))
            .unwrap();
        let item = e.scene.selection.item.unwrap();
        e.dispatch(Command::SetReplicator {
            item,
            settings: Box::new(Replicator {
                point_source: cloud,
                prototype: proto,
                ..Default::default()
            }),
        })
        .unwrap();
        let group = e.scene.new_group(Some("Linked"), &[proto]).unwrap();
        let mut light = LightSettings::new(LightKind::Point);
        light.linking = Some(LightLinking {
            control: true,
            group: Some(group),
            mode,
        });
        e.scene.add_light(light, Default::default()).unwrap();

        let scene = e.evaluated(Purpose::Final);
        let allowed = scene_lights(&scene)[0].light_membership.unwrap();
        let meshes = scene_meshes(&scene).unwrap();
        let lit = |m: &RenderMesh| allowed & (1 << m.light_set) != 0;
        let of_group = mode == LinkMode::Include;
        let copies: Vec<&RenderMesh> = (meshes.iter())
            .filter(|m| replicator::copy_replicator(m.item_id).is_some())
            .collect();
        assert_eq!(copies.len(), 3);
        assert!(copies.iter().all(|m| lit(m) == of_group), "{mode:?}");
        for (id, want) in [(proto, of_group), (floor, !of_group)] {
            let mesh = meshes.iter().find(|m| m.item_id == id).unwrap();
            assert_eq!(lit(mesh), want, "{mode:?}");
        }
    }
}
