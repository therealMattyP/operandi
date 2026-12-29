//! Rename Material, `operandi.material.rename old:<tag> new:<tag>` (GitHub
//! #299, Jason's review 2026-12-01). Acceptance criteria:
//!
//! 1. It renames tag `Paint` on its polygons, the group's mask, its `Paint
//!    Material` layer and the stored material; Statistics list the new name.
//! 2. The group's label follows only while it still reads the old tag; a
//!    label the user chose stays.
//! 3. Undo puts every one of them back; redo renames again; the result
//!    survives save and reopen.
//! 4. An empty name, `Default` (either side), another material's name or an
//!    unknown material is refused and changes nothing.
//! 5. It runs from a command line, as one undo step labelled for its name.
//! 6. Renaming a group in the Shader Tree (Replace with a new label) still
//!    leaves the polygons' tag and the mask alone.
use glam::DVec3;
use operandi_core::shader_tree::*;
use operandi_core::*;
use serde_json::{Map, Value};

/// A box with face 0 tagged `Paint` and face 1 tagged `Other`.
fn tagged_box() -> (Editor, NodeId) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap().into();
    e.scene.selection.mode = Mode::Polygon;
    e.synchronize_identities().unwrap();
    for (face, name) in [(0, "Paint"), (1, "Other")] {
        e.scene.selection.faces = vec![face].into();
        e.dispatch(Command::SetMaterial(MaterialAssignment {
            name: name.into(),
            expected: None,
            material: Some(Material::default()),
        }))
        .unwrap();
    }
    let group = group_of(&e, "Paint");
    (e, group)
}

fn group_of(e: &Editor, tag: &str) -> NodeId {
    e.scene
        .shader_tree
        .nodes
        .iter()
        .find(|n| matches!(&n.kind, NodeKind::Group(g) if g.tag == TagMask::Name(tag.into())))
        .unwrap_or_else(|| panic!("no group for {tag}"))
        .id
}

/// Rename Material as a script runs it.
fn rename(e: &mut Editor, old: &str, new: &str) -> Result<()> {
    let mut args = Map::new();
    args.insert("old".into(), Value::String(old.into()));
    args.insert("new".into(), Value::String(new.into()));
    command_exec::run(e, "operandi.material.rename", &args).map(|_| ())
}

fn face_tag(e: &Editor, face: usize) -> String {
    e.scene.active().unwrap().mesh.faces[face]
        .material
        .to_string()
}

fn layer_names(e: &Editor) -> Vec<String> {
    e.scene
        .shader_tree
        .nodes
        .iter()
        .map(|n| n.name.clone())
        .collect()
}

#[test]
fn renaming_a_material_renames_its_tag_everywhere() {
    let (mut e, group) = tagged_box();
    let steps = e.history.undo.len();
    rename(&mut e, "Paint", " Lacquer ").unwrap();
    assert_eq!(e.history.undo.len(), steps + 1, "one undo step");
    assert_eq!(
        e.history.undo.last().unwrap().label,
        "Rename Material Lacquer"
    );
    assert_eq!(face_tag(&e, 0), "Lacquer");
    assert_eq!(face_tag(&e, 1), "Other", "other materials stay");
    let node = e.scene.shader_tree.get(group).unwrap();
    assert_eq!(node.name, "Lacquer", "the automatic label follows");
    assert!(matches!(&node.kind, NodeKind::Group(g) if g.tag == TagMask::Name("Lacquer".into())));
    let names = layer_names(&e);
    assert!(names.contains(&"Lacquer Material".to_owned()), "{names:?}");
    assert!(!names.iter().any(|n| n.contains("Paint")), "{names:?}");
    assert!(e.scene.materials.contains_key("Lacquer"));
    assert!(!e.scene.materials.contains_key("Paint"));
    let materials = &e.scene.active().unwrap().mesh.face_summary().materials;
    assert!(materials.iter().any(|m| m == "Lacquer"), "{materials:?}");
    assert!(!materials.iter().any(|m| m == "Paint"), "{materials:?}");
    assert!(e.scene.shader_tree.material_for_tag("Lacquer").is_some());
}

#[test]
fn a_group_label_the_user_chose_stays() {
    let (mut e, group) = tagged_box();
    relabel(&mut e, group, "My label");
    rename(&mut e, "Paint", "Lacquer").unwrap();
    let node = e.scene.shader_tree.get(group).unwrap();
    assert_eq!(node.name, "My label");
    assert!(matches!(&node.kind, NodeKind::Group(g) if g.tag == TagMask::Name("Lacquer".into())));
    assert_eq!(face_tag(&e, 0), "Lacquer");
}

#[test]
fn relabelling_a_group_in_the_shader_tree_keeps_the_tag() {
    let (mut e, group) = tagged_box();
    relabel(&mut e, group, "Lacquer");
    assert_eq!(face_tag(&e, 0), "Paint");
    let node = e.scene.shader_tree.get(group).unwrap();
    assert!(matches!(&node.kind, NodeKind::Group(g) if g.tag == TagMask::Name("Paint".into())));
}

#[test]
fn undo_redo_and_save_reopen_a_material_rename() {
    let (mut e, _) = tagged_box();
    let before = e.scene.clone();
    rename(&mut e, "Paint", "Lacquer").unwrap();
    let after = e.scene.clone();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(face_tag(&e, 0), "Paint");
    assert_eq!(e.scene.shader_tree, before.shader_tree);
    assert_eq!(e.scene.materials, before.materials);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(face_tag(&e, 0), "Lacquer");
    assert_eq!(e.scene.shader_tree, after.shader_tree);
    let reopened = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(reopened.items[0].mesh.faces[0].material, "Lacquer");
    assert_eq!(reopened.shader_tree, e.scene.shader_tree);
    assert_eq!(reopened.materials, e.scene.materials);
}

#[test]
fn a_bad_material_rename_is_refused_and_changes_nothing() {
    let (mut e, _) = tagged_box();
    let before = e.scene.clone();
    let steps = e.history.undo.len();
    for (old, new) in [
        ("Paint", ""),
        ("Paint", "  "),
        ("Paint", "Default"),
        ("Paint", "Other"),
        ("Default", "Lacquer"),
        ("Missing", "Lacquer"),
    ] {
        assert!(
            rename(&mut e, old, new).is_err(),
            "{old} -> {new:?} was taken"
        );
        assert_eq!(e.scene, before, "{old} -> {new:?} changed the scene");
    }
    // Its own name changes nothing and records nothing.
    rename(&mut e, "Paint", "Paint").unwrap();
    assert_eq!(e.scene, before);
    assert_eq!(e.history.undo.len(), steps);
}

/// The Shader Tree's Rename…: a new label for `group`, nothing else.
fn relabel(e: &mut Editor, group: NodeId, label: &str) {
    let mut node = e.scene.shader_tree.get(group).unwrap().clone();
    node.name = label.into();
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Replace {
        node,
        continuing: false,
    }))
    .unwrap();
}

#[test]
fn renamed_faces_export_and_accept_further_assignments() {
    let (mut e, _) = tagged_box();
    rename(&mut e, "Paint", "Lacquer").unwrap();
    let bytes = lxo::export::write(&e.scene, &mut Vec::new()).unwrap();
    let reopened = lxo::parse(&bytes, &mut lxo::Control::new(&mut |_| true)).unwrap();
    let mesh = &reopened
        .scene
        .items
        .iter()
        .find(|i| !i.mesh.faces.is_empty())
        .unwrap()
        .mesh;
    assert_eq!(mesh.faces[0].material, "Lacquer");

    e.scene.selection.faces = vec![2].into();
    e.dispatch(Command::SetMaterial(MaterialAssignment {
        name: "Lacquer".into(),
        expected: None,
        material: None,
    }))
    .unwrap();
    assert_eq!(face_tag(&e, 2), "Lacquer");
}

#[test]
fn invalid_names_and_oversized_generated_layer_labels_preserve_redo() {
    let (mut e, _) = tagged_box();
    rename(&mut e, "Paint", "Trial").unwrap();
    e.dispatch(Command::Undo).unwrap();
    let before = e.scene.clone();
    for invalid in ["a\nb", &"é".repeat(513), &"x".repeat(1024)] {
        assert!(rename(&mut e, "Paint", invalid).is_err());
        assert_eq!(e.scene, before);
    }
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(face_tag(&e, 0), "Trial");
}

#[test]
fn mask_only_tags_can_be_renamed_and_reserve_their_names() {
    let (mut e, _) = tagged_box();
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::AddGroup {
        tag_type: TagType::Material,
        tag: "Reserved".into(),
        selected: None,
    }))
    .unwrap();
    let before = e.scene.clone();
    assert!(rename(&mut e, "Paint", "Reserved").is_err());
    assert_eq!(e.scene, before);
    let id = group_of(&e, "Reserved");
    rename(&mut e, "Reserved", "Empty group").unwrap();
    assert_eq!(group_of(&e, "Empty group"), id);
    assert_eq!(face_tag(&e, 0), "Paint");
}

#[test]
fn a_locked_library_mask_refuses_the_entire_rename() {
    let (mut e, group) = tagged_box();
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::ToLibrary(vec![group])))
        .unwrap();
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::SetLocked {
        node: group,
        locked: true,
    }))
    .unwrap();
    let before = e.scene.clone();
    let steps = e.history.undo.len();
    assert!(
        rename(&mut e, "Paint", "Lacquer")
            .unwrap_err()
            .contains("locked")
    );
    assert_eq!(e.scene, before);
    assert_eq!(e.history.undo.len(), steps);
}

#[test]
fn sculpt_level_changes_keep_the_renamed_material() {
    let (mut e, _) = tagged_box();
    command_line::run_line(&mut e, "operandi.multires.subdivide")
        .unwrap()
        .unwrap();
    rename(&mut e, "Paint", "Lacquer").unwrap();
    command_line::run_line(&mut e, "operandi.multires.level level:0")
        .unwrap()
        .unwrap();
    assert_eq!(face_tag(&e, 0), "Lacquer");
    assert_eq!(
        e.scene.active().unwrap().mesh.faces[0]
            .material_label
            .as_deref(),
        Some("Lacquer")
    );
}

#[test]
fn rename_updates_all_matching_meshes_and_keeps_unrelated_meshes_packed() {
    let (mut e, _) = tagged_box();
    let first = e.scene.active().unwrap().id;
    let copy = e.scene.active().unwrap().mesh.clone();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = copy;
    let second = e.scene.active().unwrap().id;
    e.dispatch(Command::NewMesh).unwrap();
    let plain = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap();
    let packed = MeshSlot::from_packed(packed_mesh::PackedMesh::from_mesh(&plain).unwrap());
    e.scene.active_mut().unwrap().mesh = packed;
    rename(&mut e, "Paint", "Lacquer").unwrap();
    for id in [first, second] {
        assert_eq!(e.scene.item(id).unwrap().mesh.faces[0].material, "Lacquer");
    }
    assert!(e.scene.active().unwrap().mesh.is_packed());
}

#[test]
fn a_selection_gesture_refuses_a_material_rename_without_consuming_it() {
    let (mut e, _) = tagged_box();
    e.dispatch(Command::BeginSelection).unwrap();
    let steps = e.history.undo.len();
    let before = e.scene.clone();
    assert!(rename(&mut e, "Paint", "Lacquer").is_err());
    assert_eq!(e.scene, before);
    assert!(e.selection_start.is_some());
    assert_eq!(e.history.undo.len(), steps);
}
