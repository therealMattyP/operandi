//! Compare the view used during a drag with an independent full rebuild.
use super::*;
use speed_tests::big_uv_grid;
use std::rc::Rc;

fn matches_rebuild(item: &operandi_core::Item) -> Rc<uv_cache::UvData> {
    let cached = uv_cache::uv_data(item, "Texture");
    let hidden = cached.geometry.hidden.clone();
    let fresh = uv_geometry(&item.mesh, "Texture", hidden);
    assert_eq!(cached.geometry.polygons, fresh.polygons);
    assert_eq!(cached.geometry.wire, fresh.wire);
    assert_eq!(cached.geometry.seams, fresh.seams);
    assert_eq!(cached.geometry.wire_starts, fresh.wire_starts);
    assert_eq!(cached.geometry.seam_starts, fresh.seam_starts);
    assert_eq!(cached.geometry.borders, fresh.borders);
    assert_eq!(cached.geometry.border_starts, fresh.border_starts);
    for ((_, _, corners), bounds) in fresh.polygons.iter().zip(&cached.bounds) {
        assert_eq!(*bounds, uv_patch::bounds(corners));
    }
    cached
}

#[test]
fn small_uv_edits_reuse_geometry_and_match_rebuilt_seams_and_picks() {
    let mut app = Operandi::empty();
    app.run(Command::NewMesh);
    let item = app.editor.scene.active_mut().unwrap();
    item.mesh = big_uv_grid(51).into();
    let face = item.mesh.faces.len() - 1;
    let initial = matches_rebuild(item);
    let polygon_buffer = initial.geometry.polygons.as_ptr();
    let before_copies = initial.point_copies().to_vec();
    drop(initial);
    let shift = DVec2::new(-0.12, -0.23);
    for uv in item.mesh.uv_maps.get_mut("Texture").unwrap()[face]
        .iter_mut()
        .flatten()
    {
        *uv += shift;
    }
    let moved = matches_rebuild(item);
    assert_eq!(moved.geometry.polygons.as_ptr(), polygon_buffer);
    assert_ne!(moved.point_copies(), before_copies);
    assert_eq!(
        moved.point_copies(),
        uv_partners::point_copies(moved.geometry.polygons.iter())
    );
    drop(moved);
    // Pull one interior corner away from the other three on its point,
    // then sew it back. Both changes alter the number of wire segments.
    let original = item.mesh.uv_maps["Texture"][0][2];
    item.mesh.uv_maps.get_mut("Texture").unwrap()[0][2] = original.map(|p| p + shift);
    matches_rebuild(item);
    item.mesh.uv_maps.get_mut("Texture").unwrap()[0][2] = original;
    matches_rebuild(item);
    // A partially mapped polygon disappears from both rendering and picking.
    item.mesh.uv_maps.get_mut("Texture").unwrap()[0][2] = None;
    matches_rebuild(item);
}

/// #3210: dragging beside hidden polygons patches the drawn lines too, and
/// so does moving a hidden one.
#[test]
fn small_uv_edits_beside_hidden_polygons_match_a_rebuild() {
    let mut app = Operandi::empty();
    app.run(Command::NewMesh);
    let item = app.editor.scene.active_mut().unwrap();
    item.mesh = big_uv_grid(51).into();
    let hide = [0, 1, 51, 52, 2600];
    item.elements.hidden.faces = hide.into_iter().collect();
    let buffer = matches_rebuild(item).geometry.polygons.as_ptr();
    for face in [2, 0, 2599, 2600] {
        for uv in item.mesh.uv_maps.get_mut("Texture").unwrap()[face].iter_mut() {
            *uv = uv.map(|p| p + DVec2::new(1e-9, 0.));
        }
        let patched = matches_rebuild(item);
        assert_eq!(patched.geometry.polygons.as_ptr(), buffer);
    }
    for face in [2, 0] {
        item.mesh.uv_maps.get_mut("Texture").unwrap()[face][1] = Some(DVec2::splat(2.));
        matches_rebuild(item);
    }
}

/// A previously rendered or saved snapshot must survive a succession of
/// previews. Also cross a skipped preview, return to the base and Cancel.
#[test]
fn sparse_uv_previews_keep_snapshots_and_reuse_retired_rows() {
    let mut app = Operandi::empty();
    app.run(Command::NewMesh);
    let mut mesh = big_uv_grid(51);
    let f = mesh.faces.len() - 1;
    let original = mesh.uv_maps["Texture"][f].clone();
    let second = mesh.uv_maps["Texture"].clone();
    mesh.uv_maps.insert("Second".into(), second);
    app.editor.scene.active_mut().unwrap().mesh = mesh.into();
    app.run(Command::Mode(Mode::Polygon));
    app.editor.scene.selection.faces = vec![f as u32].into();
    app.editor.dispatch(Command::Activate(Tool::Move)).unwrap();
    app.editor
        .dispatch(Command::UvToolSpace(Some(None)))
        .unwrap();
    let base = app.editor.scene.active().unwrap().mesh.clone();
    let params = app.editor.session.live.as_ref().unwrap().params.clone();
    // One held drag. Separate property edits each keep an Undo snapshot.
    app.editor.session.tweak_held = true;
    let mut preview = |dx| {
        let mut p = params.clone();
        p.delta.x = dx;
        app.editor.dispatch(Command::Preview(p)).unwrap();
        app.editor.scene.active().unwrap().clone()
    };
    let held = preview(0.1);
    let first = held.mesh.uv_changes().unwrap();
    assert_eq!(first.base, base.stamp());
    assert_eq!(&*first.faces, &[f]);
    matches_rebuild(&held);
    let mut buffers = std::collections::BTreeSet::new();
    for k in 2..9 {
        let item = preview(k as f64 / 10.);
        buffers.insert(item.mesh.uv_maps["Texture"][0].as_ptr());
        if k % 2 == 0 {
            matches_rebuild(&item);
        }
        assert_eq!(item.mesh.uv_maps["Texture"][0], base.uv_maps["Texture"][0]);
        assert_eq!(item.mesh.uv_maps["Second"], base.uv_maps["Second"]);
    }
    assert!(
        buffers.len() <= 2,
        "a cleared preview should reuse its UV rows"
    );
    for (uv, start) in held.mesh.uv_maps["Texture"][f].iter().zip(&original) {
        assert!((uv.unwrap() - start.unwrap() - DVec2::new(0.1, 0.)).length() < 1e-9);
    }
    let reset = preview(0.);
    assert_eq!(reset.mesh.stamp(), base.stamp());
    matches_rebuild(&reset);
    preview(0.3);
    app.editor.end_tweak();
    app.editor.dispatch(Command::Cancel).unwrap();
    assert_eq!(
        app.editor.scene.active().unwrap().mesh.uv_maps,
        base.uv_maps
    );
}

#[test]
fn uv_previews_with_different_moved_faces_restore_the_previous_edit() {
    use operandi_core::{TweakElement, TweakGrab, uv_pipe::UvProxy};
    let mut app = Operandi::empty();
    app.run(Command::NewMesh);
    let editor = &mut app.editor;
    let item = editor.scene.active_mut().unwrap();
    item.mesh = big_uv_grid(51).into();
    let item_id = item.id;
    let last = item.mesh.faces.len() - 1;
    let base = item.mesh.clone();
    editor.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    let proxy = UvProxy::build(&editor.scene, "Texture", false).unwrap();
    editor.dispatch(Command::Activate(Tool::Tweak)).unwrap();
    editor.dispatch(Command::UvToolSpace(Some(None))).unwrap();
    let params = editor.session.live.as_ref().unwrap().params.clone();
    editor.session.tweak_held = true;
    for (f, c, untouched) in [(0, 0, last), (last, 2, 0), (0, 0, last)] {
        let mut p = params.clone();
        p.tweak = Some(TweakGrab {
            item: item_id,
            element: TweakElement::Vertex(proxy.corners()[f][c]),
        });
        p.delta.x = 0.125;
        editor.dispatch(Command::Preview(p)).unwrap();
        let item = editor.scene.active().unwrap();
        assert_eq!(&*item.mesh.uv_changes().unwrap().faces, &[f]);
        assert_eq!(
            item.mesh.uv_maps["Texture"][untouched],
            base.uv_maps["Texture"][untouched]
        );
        assert_ne!(
            item.mesh.uv_maps["Texture"][f][c],
            base.uv_maps["Texture"][f][c]
        );
        matches_rebuild(item);
    }
}
