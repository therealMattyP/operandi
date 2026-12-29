//! Subdivision commands through the editor: toggle, settings, Freeze, undo,
//! save and reopen (specifications/subdivision-2026-11-03).
use glam::DVec3;
use operandi_core::subdivision::{SubdivisionSettings, Toggle, has_smooth};
use operandi_core::*;

fn cube_editor() -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap().into();
    e
}

#[test]
fn toggle_acts_on_selected_polygons_and_undoes() {
    let mut e = cube_editor();
    e.scene.selection.mode = Mode::Polygon;
    e.scene.selection.faces = vec![2].into();
    e.dispatch(Command::ToggleSubdivision(Toggle::CatmullClark))
        .unwrap();
    let reps = &e.scene.active().unwrap().mesh.attributes.representations;
    assert_eq!(reps[2], PolygonRepresentation::CatmullClark);
    assert_eq!(
        reps.iter()
            .filter(|r| **r != PolygonRepresentation::Face)
            .count(),
        1
    );
    e.dispatch(Command::Undo).unwrap();
    assert!(!has_smooth(&e.scene.active().unwrap().mesh));
    e.dispatch(Command::Redo).unwrap();
    assert!(has_smooth(&e.scene.active().unwrap().mesh));
}

#[test]
fn settings_and_kinds_survive_save_and_reopen() {
    let mut e = cube_editor();
    e.dispatch(Command::ToggleSubdivision(Toggle::Subdivision))
        .unwrap();
    let settings = SubdivisionSettings {
        subdivision_level: 1,
        ..Default::default()
    };
    e.dispatch(Command::SetSubdivision(settings.clone()))
        .unwrap();
    assert_eq!(
        e.scene.active().unwrap().subdivision,
        Some(settings.clone())
    );
    let bytes = persistence::encode(&e.scene).unwrap();
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back, e.scene);
    // Levels are limited and invalid values change nothing.
    let too_high = SubdivisionSettings {
        catmull_clark_level: 99,
        ..Default::default()
    };
    assert!(e.dispatch(Command::SetSubdivision(too_high)).is_err());
    assert_eq!(e.scene.active().unwrap().subdivision, Some(settings));
}

#[test]
fn freeze_bakes_the_display_level_and_undoes() {
    let mut e = cube_editor();
    e.dispatch(Command::ToggleSubdivision(Toggle::CatmullClark))
        .unwrap();
    e.dispatch(Command::SetSubdivision(SubdivisionSettings {
        catmull_clark_level: 1,
        ..Default::default()
    }))
    .unwrap();
    e.dispatch(Command::Freeze(Default::default())).unwrap();
    let mesh = &e.scene.active().unwrap().mesh;
    assert_eq!((mesh.vertices.len(), mesh.faces.len()), (26, 24));
    assert!(!has_smooth(mesh));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh.faces.len(), 6);
    // Nothing to freeze on a plain mesh.
    let mut plain = cube_editor();
    assert!(plain.dispatch(Command::Freeze(Default::default())).is_err());
}

/// The display surface carries the cage's UV maps (each piece's corners
/// inside its cage polygon's UVs), so image textures map onto Sub-D
/// meshes drawn from the stored surface.
#[test]
fn the_display_surface_keeps_the_uv_maps() {
    let mut e = cube_editor();
    e.dispatch(Command::ToggleSubdivision(Toggle::Subdivision))
        .unwrap();
    let mut mesh: Mesh = (*e.scene.active().unwrap().mesh).clone();
    // One map: every polygon covers the unit square.
    let rows: Vec<Vec<Option<glam::DVec2>>> = mesh
        .faces
        .iter()
        .map(|f| {
            (0..f.vertices.len())
                .map(|c| {
                    let a = c as f64 / f.vertices.len() as f64 * std::f64::consts::TAU;
                    Some(glam::DVec2::new(0.5 + 0.5 * a.cos(), 0.5 + 0.5 * a.sin()))
                })
                .collect()
        })
        .collect();
    mesh.uv_maps = std::collections::BTreeMap::from([("Texture".to_string(), rows)]).into();
    let settings = SubdivisionSettings::default();
    let (surface, sources, _) =
        operandi_core::subdivision::display_surface_edges(&mesh, &settings).unwrap();
    let map = surface.uv_maps.get("Texture").expect("the map carried");
    assert_eq!(map.len(), surface.faces.len());
    assert!(sources.len() > mesh.faces.len(), "refined");
    for (piece, row) in map.iter().enumerate() {
        assert_eq!(row.len(), surface.faces[piece].vertices.len());
        for uv in row {
            let uv = uv.expect("every corner mapped");
            assert!((-1e-9..=1. + 1e-9).contains(&uv.x) && (-1e-9..=1. + 1e-9).contains(&uv.y));
        }
    }
    // Without UV maps the surface stays without.
    mesh.uv_maps = Default::default();
    let (bare, _, _) = operandi_core::subdivision::display_surface_edges(&mesh, &settings).unwrap();
    assert!(bare.uv_maps.is_empty());
}

#[test]
fn empty_selection_toggles_only_the_active_mesh_in_one_step() {
    for (mode, which) in [
        (Mode::Polygon, Toggle::Subdivision),
        (Mode::Vertex, Toggle::CatmullClark),
    ] {
        let mut e = cube_editor();
        let first = e.scene.selection.item.unwrap();
        let cube = e.scene.active().unwrap().mesh.clone();
        e.dispatch(Command::NewMesh).unwrap();
        let hidden = e.scene.active_mut().unwrap();
        hidden.mesh = cube.clone();
        hidden.visible = false;
        let hidden_id = hidden.id;
        e.dispatch(Command::NewMesh).unwrap(); // An empty visible mesh.
        e.dispatch(Command::NewMesh).unwrap();
        let second = e.scene.active_mut().unwrap();
        second.mesh = cube;
        let second_id = second.id;
        e.scene.selection.mode = mode;
        let before = e.scene.clone();
        let undo = e.history.undo.len();

        e.dispatch(Command::ToggleSubdivision(which)).unwrap();

        assert_eq!(e.scene.selection, before.selection);
        assert_eq!(e.history.undo.len(), undo + 1);
        assert_eq!(e.scene.item(first), before.item(first));
        assert!(has_smooth(&e.scene.item(second_id).unwrap().mesh));
        assert!(!has_smooth(&e.scene.item(hidden_id).unwrap().mesh));
        let after = e.scene.clone();
        assert_eq!(
            persistence::decode(&persistence::encode(&after).unwrap()).unwrap(),
            after
        );
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(e.scene, before);
        e.dispatch(Command::Redo).unwrap();
        assert_eq!(e.scene, after);
        e.dispatch(Command::ToggleSubdivision(which)).unwrap();
        assert_eq!(e.scene, before);
    }
}

#[test]
fn empty_active_mesh_is_an_unchanged_scene() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.selection.mode = Mode::Polygon;
    let before = e.scene.clone();
    let undo = e.history.undo.len();
    e.dispatch(Command::ToggleSubdivision(Toggle::Subdivision))
        .unwrap();
    assert_eq!(e.scene, before);
    assert_eq!(e.history.undo.len(), undo);
}

#[test]
fn empty_selection_checks_memory_only_for_the_active_mesh() {
    let mut e = cube_editor();
    let cube = e.scene.active().unwrap().mesh.clone();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = cube;
    e.scene.selection.mode = Mode::Polygon;
    e.free_memory = FreeMemory(Some(|| {
        let cube = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap();
        let smooth = subdivision::toggle(&cube, &[], Toggle::Subdivision).unwrap();
        subdivision::display_bytes(&smooth, &SubdivisionSettings::default())
    }));
    let before = e.scene.clone();
    let undo = e.history.undo.len();
    e.dispatch(Command::ToggleSubdivision(Toggle::Subdivision))
        .unwrap();
    assert!(has_smooth(&e.scene.active().unwrap().mesh));
    assert_eq!(e.history.undo.len(), undo + 1);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
}

#[test]
fn toggle_with_no_active_mesh_changes_nothing() {
    let mut e = cube_editor();
    e.scene.selection.mode = Mode::Item;
    e.dispatch(Command::ClearSelection).unwrap();
    assert!(e.scene.active().is_none());
    let before = e.scene.clone();
    let undo = e.history.undo.len();

    e.dispatch(Command::ToggleSubdivision(Toggle::Subdivision))
        .unwrap();

    assert_eq!(e.scene, before);
    assert_eq!(e.history.undo.len(), undo);
}

/// The selected mesh's view levels: Subdivision, Catmull-Clark.
fn view_levels(e: &Editor) -> (u8, u8) {
    let settings = e.scene.active().unwrap().subdivision.clone();
    let settings = settings.unwrap_or_default();
    assert_eq!(
        (
            settings.subdivision_render_level,
            settings.catmull_clark_render_level
        ),
        (2, 2),
        "render levels never change"
    );
    (settings.subdivision_level, settings.catmull_clark_level)
}

/// Measured 2026-12-22: a step changes one view level of the selected mesh;
/// 0 is a shared "off" that the other level comes back from.
#[test]
fn level_keys_step_one_view_level_and_share_off() {
    use Toggle::{CatmullClark, Subdivision};
    let mut e = cube_editor();
    let step = |e: &mut Editor, which, up| {
        e.dispatch(Command::StepSubdivisionLevel(which, up))
            .unwrap();
        view_levels(e)
    };
    // A plain box: no smooth polygons needed. Both start at 2.
    assert_eq!(view_levels(&e), (2, 2));
    assert_eq!(step(&mut e, Subdivision, true), (3, 2));
    assert_eq!(step(&mut e, Subdivision, true), (4, 2));
    assert_eq!(step(&mut e, CatmullClark, false), (4, 1));
    let on = e.scene.clone();
    assert_eq!(step(&mut e, CatmullClark, false), (0, 0));
    let steps = e.history.undo.len();
    assert_eq!(step(&mut e, Subdivision, false), (0, 0));
    assert_eq!(
        e.history.undo.len(),
        steps,
        "nothing changed, nothing to undo"
    );
    assert_eq!(step(&mut e, CatmullClark, true), (4, 1));
    assert_eq!(step(&mut e, CatmullClark, false), (0, 0));
    assert_eq!(step(&mut e, Subdivision, true), (1, 1));
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, on);
    for _ in 0..12 {
        step(&mut e, CatmullClark, true);
    }
    assert_eq!(view_levels(&e), (4, 8));
}

#[test]
fn level_keys_need_exactly_one_mesh() {
    let mut e = cube_editor();
    let first = e.scene.active().unwrap().id;
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    e.dispatch(Command::NewMesh).unwrap();
    let second = e.scene.active().unwrap().id;
    for picked in [vec![], vec![first, second]] {
        e.scene.select_item(picked.first().copied());
        e.scene.selection.also = picked.iter().skip(1).copied().collect::<Vec<_>>().into();
        let before = e.scene.clone();
        let step = Command::StepSubdivisionLevel(Toggle::Subdivision, true);
        assert!(e.dispatch(step).is_err());
        assert_eq!(e.scene, before);
    }
}
