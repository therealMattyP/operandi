//! Vertex maps across several selected meshes (SPEC-VMAP-LIST VML-01..24).
use operandi_core::morph_maps::MorphKind;
use operandi_core::statistics::{MapKind, map_names};
use operandi_core::uv_maps::{UvMapEdit, current_map};
use operandi_core::vertex_map_names::{combined, free_name};
use operandi_core::*;
use serde_json::{Value, json};

/// Cubes A and B (their ids), both selected, A the active mesh. Each has
/// the UV map Texture.
fn two_cubes() -> (Editor, [u64; 2]) {
    let mut e = Editor::default();
    let ids = [0, 1].map(|_| {
        e.dispatch(Command::NewMesh).unwrap();
        let item = e.scene.active_mut().unwrap();
        item.mesh = CubeShape::default().mesh().unwrap().into();
        item.id
    });
    e.synchronize_identities().unwrap();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    choose(&mut e, &ids);
    e.history.undo.clear();
    (e, ids)
}

/// Selects the meshes `ids`, the first one active.
fn choose(e: &mut Editor, ids: &[u64]) {
    e.scene.selection.item = Some(ids[0]);
    e.scene.selection.also = ids[1..].to_vec().into();
    let active: std::collections::BTreeSet<u64> = e.scene.active_meshes().into_iter().collect();
    assert_eq!(active, ids.iter().copied().collect());
}

fn run(e: &mut Editor, name: &str, args: Value) -> Result<()> {
    command_exec::run(e, name, args.as_object().unwrap()).map(|_| ())
}

fn weight(e: &mut Editor, name: &str) {
    e.dispatch(Command::NewWeightMap {
        name: name.into(),
        value: Some(1.),
    })
    .unwrap();
}

/// Mesh `id`'s maps of `kind`.
fn maps(e: &Editor, id: u64, kind: MapKind) -> Vec<String> {
    let all = map_names(&e.scene.item(id).unwrap().mesh).into_iter();
    all.filter(|(k, _)| *k == kind).map(|(_, n)| n).collect()
}

#[test]
fn a_new_map_goes_on_every_selected_mesh_under_one_free_name() {
    let (mut e, [a, b]) = two_cubes();
    choose(&mut e, &[a]);
    weight(&mut e, "W");
    choose(&mut e, &[a, b]);
    let steps = e.history.undo.len();
    weight(&mut e, "W");
    assert_eq!(e.history.undo.len(), steps + 1);
    assert_eq!(maps(&e, a, MapKind::Weight), ["W", "W (2)"], "VML-21");
    assert_eq!(maps(&e, b, MapKind::Weight), ["W (2)"], "VML-21");
    assert_eq!(e.selected_weight_map.as_deref(), Some("W (2)"), "VML-12");
    weight(&mut e, "W");
    assert_eq!(e.selected_weight_map.as_deref(), Some("W (3)"), "VML-21a");
    weight(&mut e, "W (2)");
    let twice = e.selected_weight_map.as_deref();
    assert_eq!(twice, Some("W (2) (2)"), "VML-21b");

    // Names are unique per kind only (VML-21a), and every kind counts up.
    for want in ["W", "W (2)"] {
        e.dispatch(Command::NewMorph {
            name: "W".into(),
            kind: MorphKind::Relative,
            init: true,
        })
        .unwrap();
        assert_eq!(e.picked_morphs, [want]);
        run(&mut e, "vertMap.new", json!({"name": "W", "type": "rgb"})).unwrap();
        assert_eq!(e.edit_color_map(), Some(want));
    }
    e.dispatch(Command::UvMap(UvMapEdit::New(None))).unwrap();
    for id in [a, b] {
        let mesh = &e.scene.item(id).unwrap().mesh;
        assert_eq!(current_map(mesh).as_deref(), Some("Texture (2)"));
        assert_eq!(maps(&e, id, MapKind::Morph), ["W", "W (2)"]);
        assert_eq!(maps(&e, id, MapKind::Color), ["W", "W (2)"]);
    }
}

#[test]
fn the_list_has_each_name_once_the_active_meshs_first() {
    let (mut e, [a, b]) = two_cubes();
    choose(&mut e, &[a]);
    weight(&mut e, "Z");
    weight(&mut e, "Both");
    choose(&mut e, &[b]);
    weight(&mut e, "Both");
    weight(&mut e, "A only on b");
    let mesh = |id| &*e.scene.item(id).unwrap().mesh;
    let weights = |meshes: &[&Mesh]| -> Vec<String> {
        let all = combined(meshes).into_iter();
        all.filter(|(k, _)| *k == MapKind::Weight)
            .map(|(_, n)| n)
            .collect()
    };
    assert_eq!(weights(&[mesh(a), mesh(b)]), ["Both", "Z", "A only on b"]);
    assert_eq!(weights(&[mesh(b), mesh(a)]), ["A only on b", "Both", "Z"]);
    assert_eq!(free_name([mesh(a)], MapKind::Morph, "Z"), "Z");
}

#[test]
fn rename_and_delete_reach_every_selected_mesh_and_leave_the_pick() {
    let (mut e, [a, b]) = two_cubes();
    weight(&mut e, "W");
    for name in ["M", "N"] {
        run(&mut e, "vertMap.new", json!({"name": name, "type": "morf"})).unwrap();
    }
    e.dispatch(Command::PickMorphs(vec!["M".into(), "N".into()]))
        .unwrap();
    let rename = json!({"row": "vertices.map:weight:W", "name": "V"});
    run(&mut e, "operandi.statistics.rename", rename).unwrap();
    for id in [a, b] {
        assert_eq!(maps(&e, id, MapKind::Weight), ["V"], "VML-23");
    }
    assert_eq!(e.selected_weight_map, None, "VML-13");
    assert_eq!(e.picked_morphs, ["M", "N"], "other kinds stay picked");

    // Deleting a map that isn't picked leaves the pick alone.
    e.dispatch(Command::PickMorphs(vec!["N".into()])).unwrap();
    let delete = |n: &str| json!({"row": format!("vertices.map:morph:{n}")});
    run(&mut e, "operandi.statistics.delete", delete("M")).unwrap();
    assert_eq!(e.picked_morphs, ["N"]);
    run(&mut e, "operandi.statistics.delete", delete("N")).unwrap();
    assert!(e.picked_morphs.is_empty(), "VML-24");
    for id in [a, b] {
        assert!(maps(&e, id, MapKind::Morph).is_empty(), "VML-24");
    }
}

/// A rename one mesh refuses changes none of them.
#[test]
fn a_refused_rename_changes_nothing() {
    let (mut e, [a, b]) = two_cubes();
    weight(&mut e, "W");
    choose(&mut e, &[b]);
    weight(&mut e, "V");
    choose(&mut e, &[a, b]);
    let before = e.scene.clone();
    let rename = json!({"row": "vertices.map:weight:W", "name": "V"});
    assert!(run(&mut e, "operandi.statistics.rename", rename).is_err());
    assert!(e.scene == before);
}

#[test]
fn value_commands_leave_meshes_without_the_map_alone() {
    let (mut e, [a, b]) = two_cubes();
    choose(&mut e, &[b]);
    run(&mut e, "vertMap.new", json!({"name": "C", "type": "rgb"})).unwrap();
    // A is active and has no C; the tool still colours B's (VML-22).
    choose(&mut e, &[a, b]);
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    e.dispatch(Command::Activate(Tool::VertexColor)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.vertex_color.color = glam::DVec3::X;
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Apply).unwrap();
    assert!(maps(&e, a, MapKind::Color).is_empty());
    let colors = |e: &Editor| e.scene.item(b).unwrap().mesh.attributes.point_colors["C"].clone();
    assert_eq!(colors(&e).len(), 8);
    let half = json!({"component": 1, "value": 0.5});
    run(&mut e, "operandi.colorMap.setValue", half).unwrap();
    assert!(maps(&e, a, MapKind::Color).is_empty());
    assert!(colors(&e).values().all(|c| c.y == 0.5));
}

/// VML-04: selecting a UV map selects it on every selected mesh that has it.
#[test]
fn a_uv_map_is_selected_on_every_mesh_that_has_it() {
    let (mut e, [a, b]) = two_cubes();
    e.dispatch(Command::UvMap(UvMapEdit::New(Some("Skin".into()))))
        .unwrap();
    choose(&mut e, &[a]);
    e.dispatch(Command::UvMap(UvMapEdit::New(Some("Mine".into()))))
        .unwrap();
    choose(&mut e, &[a, b]);
    let current = |e: &Editor| [a, b].map(|id| current_map(&e.scene.item(id).unwrap().mesh));
    let pick = |n: &str| Command::UvMap(UvMapEdit::Select(n.into()));
    let both = |a: &str, b: &str| [Some(a.to_owned()), Some(b.to_owned())];
    e.dispatch(pick("Texture")).unwrap();
    assert_eq!(current(&e), both("Texture", "Texture"));
    e.dispatch(pick("Mine")).unwrap();
    assert_eq!(current(&e), both("Mine", "Texture"));
    assert!(e.dispatch(pick("None")).is_err());
}
