//! MeshBlend strip picking (#114, meshblend_strip_pick.rs).
//!
//! Acceptance criteria:
//! 1. With Pick Strips on, a press on a strip selects that strip by id;
//!    the hover highlight covers every polygon of the strip (A-1, A-2).
//! 2. Shift adds, Ctrl toggles, a plain click on nothing clears; Shift or
//!    Ctrl on nothing keeps the selection (A-3, A-5).
//! 3. A double-click on a strip selects every strip (A-4).
//! 4. List rows: a click selects one, Shift a range from the anchor, Ctrl
//!    toggles (A-6; UIC-30..32).
//! 5. The selection survives a rebuild, drops strips that are gone and
//!    doesn't bring them back; deselecting the item clears it and turns
//!    Pick Strips off (A-8, Q1).
//! 6. With Pick Strips off a press selects as before; on, a press on a
//!    surface polygon only clears, and never selects result polygons
//!    (A-9).
//! 7. Edits of several selected strips are one undo step (A-7).
//! 8. A corner patch shows selected only while every strip it joins is
//!    selected; never on hover (A-10).
//! 9. A selected tapered strip shows a marker at its Start end; an
//!    untapered or unselected one, and a ring, show none (#115 B-5, B-6).
use crate::items::meshblend_strip_pick::StripPick;
use crate::tree_list::ClickHow;
use crate::*;
use operandi_core::meshblend::MeshBlendCommand;
use operandi_core::meshblend::corpus;
use operandi_core::meshblend::op::{last_polygon_strips, last_strips};

/// The op keeps what it last made by its settings, for the whole process:
/// two tests with the same settings on different boxes would read each
/// other's strips. Every test here that evaluates a blend takes its turn.
fn turn() -> std::sync::MutexGuard<'static, ()> {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    TURN.lock().unwrap_or_else(|e| e.into_inner())
}

fn smooth(mut m: operandi_core::Mesh) -> operandi_core::Mesh {
    m.attributes.representations =
        vec![operandi_core::PolygonRepresentation::CatmullClark; m.faces.len()];
    m
}

/// A MeshBlend Item of `boxes` (centre, size), selected, its result
/// evaluated, seen from the front; Pick Strips off.
fn blended(boxes: &[([f64; 3], [f64; 3])]) -> (Operandi, u64, Rect) {
    let mut a = Operandi::empty();
    let mut ids = Vec::new();
    for &(centre, size) in boxes {
        a.run(Command::NewMesh);
        let item = a.editor.scene.items.last_mut().unwrap();
        item.mesh = smooth(corpus::boxed(centre, size, [2; 3], false)).into();
        ids.push(item.id);
    }
    a.run(Command::SelectItems(ids));
    a.run(Command::MeshBlend(MeshBlendCommand::New));
    let blend = a.editor.scene.selection.item.unwrap();
    // Evaluated now, as the background would.
    let _ = a.editor.evaluated(operandi_core::evaluate::Purpose::Final);
    a.strip_pick.sync(&a.editor.scene);
    a.camera.view = View::Front;
    a.camera.distance = 4.;
    a.camera.target = DVec3::new(0.25, 0.25, 0.25);
    (a, blend, Rect::from_min_size(Pos2::ZERO, vec2(700., 700.)))
}

fn two() -> (Operandi, u64, Rect) {
    blended(&[([0.; 3], [1.; 3]), ([0.5; 3], [1.; 3])])
}

fn values(a: &Operandi, blend: u64) -> serde_json::Value {
    a.editor
        .scene
        .item(blend)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap()
        .ops[0]
        .kind
        .values()
}

fn display(a: &Operandi) -> operandi_core::Scene {
    a.editor
        .evaluated(operandi_core::evaluate::Purpose::Display { base_edit: None })
        .into_owned()
}

/// A screen point over a polygon of `blend`'s result for which `want`
/// holds (its strip index, or `None` for a surface polygon), that picks it.
fn over(a: &Operandi, blend: u64, r: Rect, want: impl Fn(Option<u32>) -> bool) -> Pos2 {
    let shown = display(a);
    let item = shown.item(blend).unwrap();
    let matrix = shown.world_matrix(blend).unwrap();
    let per = last_polygon_strips(&values(a, blend)).unwrap();
    let surface = crate::picking::Surface::of_item(&shown, blend);
    for (f, face) in item.mesh.faces.iter().enumerate() {
        if !want(per[f]) {
            continue;
        }
        let centre = face
            .vertices
            .iter()
            .map(|&v| matrix.transform_point3(item.mesh.vertices[v as usize]))
            .sum::<DVec3>()
            / face.vertices.len() as f64;
        if let Some((p, _)) = a.camera.project(centre, r)
            && surface
                .pick(&a.camera, p, r)
                .is_some_and(|(_, hit, _)| hit as usize == f)
        {
            return p;
        }
    }
    panic!("no visible polygon of that kind");
}

fn press(a: &mut Operandi, p: Pos2, r: Rect, mods: Modifiers, time: f64) -> bool {
    a.strip_press(p, r, mods, time, 0.3).is_some()
}

#[test]
fn a_press_on_a_strip_selects_it_and_its_hover_covers_the_whole_strip() {
    let _turn = turn();
    let (mut a, blend, r) = two();
    let id = last_strips(&values(&a, blend))[0].id.clone();
    let on_strip = over(&a, blend, r, |s| s == Some(0));
    // Off: the press isn't taken.
    assert!(!press(&mut a, on_strip, r, Modifiers::NONE, 0.));
    a.strip_pick.picking = true;
    let shown = display(&a);
    let hover = a
        .strip_pick
        .strip_at(&shown, &a.editor.scene, &a.camera, on_strip, r);
    assert_eq!(hover.as_deref(), Some(id.as_str()));
    let lit = a
        .strip_pick
        .marks(&shown, &a.editor.scene, hover.as_deref());
    let per = last_polygon_strips(&values(&a, blend)).unwrap();
    let strip_polygons = per.iter().filter(|s| **s == Some(0)).count();
    assert_eq!(lit.len(), strip_polygons, "every polygon of the strip");
    assert!(press(&mut a, on_strip, r, Modifiers::NONE, 0.));
    assert_eq!(a.strip_pick.selected, std::slice::from_ref(&id));
    assert_eq!(a.strip_pick.reveal.as_deref(), Some(id.as_str()));
    // Selected and not hovered: still drawn, in the selection colour.
    let lit = a.strip_pick.marks(&shown, &a.editor.scene, None);
    assert_eq!(lit.len(), strip_polygons);
    assert!(
        lit.iter()
            .all(|(_, c)| *c == crate::theme::viewport::selection())
    );
    // Picking never touches the scene's selection (A-9).
    assert_eq!(a.editor.scene.selection.item, Some(blend));
    assert!(a.editor.scene.selection.faces.is_empty());
}

#[test]
fn a_surface_polygon_or_empty_space_only_clears() {
    let _turn = turn();
    let (mut a, blend, r) = two();
    a.strip_pick.picking = true;
    let on_strip = over(&a, blend, r, |s| s == Some(0));
    let on_surface = over(&a, blend, r, |s| s.is_none());
    press(&mut a, on_strip, r, Modifiers::NONE, 0.);
    assert_eq!(a.strip_pick.selected.len(), 1);
    // Shift or Ctrl on nothing keeps it.
    press(&mut a, on_surface, r, Modifiers::SHIFT, 1.);
    press(&mut a, pos2(3., 3.), r, Modifiers::CTRL, 2.);
    assert_eq!(a.strip_pick.selected.len(), 1);
    let faces_before = a.editor.scene.selection.faces.clone();
    assert!(press(&mut a, on_surface, r, Modifiers::NONE, 3.));
    assert!(a.strip_pick.selected.is_empty());
    assert_eq!(a.editor.scene.selection.faces, faces_before);
    press(&mut a, on_strip, r, Modifiers::NONE, 4.);
    press(&mut a, pos2(3., 3.), r, Modifiers::NONE, 5.);
    assert!(a.strip_pick.selected.is_empty());
}

#[test]
fn a_double_click_selects_every_strip() {
    let _turn = turn();
    let (mut a, blend, r) = blended(&[
        ([0.; 3], [1.; 3]),
        ([0.6, 0.3, 0.], [1., 0.6, 0.6]),
        ([0., 0.3, 0.6], [0.6, 0.6, 1.]),
    ]);
    let all: Vec<String> = last_strips(&values(&a, blend))
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(all.len(), 3, "{all:?}");
    a.strip_pick.picking = true;
    let p = over(&a, blend, r, |s| s.is_some());
    press(&mut a, p, r, Modifiers::NONE, 10.);
    assert_eq!(a.strip_pick.selected.len(), 1);
    press(&mut a, p, r, Modifiers::NONE, 10.1);
    assert_eq!(a.strip_pick.selected, all);
    // Too slow is two single clicks.
    press(&mut a, p, r, Modifiers::NONE, 20.);
    press(&mut a, p, r, Modifiers::NONE, 21.);
    assert_eq!(a.strip_pick.selected.len(), 1);
}

#[test]
fn clicks_follow_the_list_selection_rules() {
    let ids: Vec<String> = ["1-2-0", "1-3-0", "2-3-0", "2-3-1"]
        .map(String::from)
        .to_vec();
    let mut p = StripPick::default();
    p.click(Some(ids[1].clone()), Modifiers::NONE);
    p.click(Some(ids[2].clone()), Modifiers::SHIFT);
    assert_eq!(p.selected, [ids[1].clone(), ids[2].clone()]);
    // Shift on a selected strip keeps it; Ctrl toggles it off and on.
    p.click(Some(ids[2].clone()), Modifiers::SHIFT);
    assert_eq!(p.selected.len(), 2);
    p.click(Some(ids[1].clone()), Modifiers::CTRL);
    assert_eq!(p.selected, [ids[2].clone()]);
    p.click(Some(ids[1].clone()), Modifiers::COMMAND);
    assert_eq!(p.selected, [ids[2].clone(), ids[1].clone()]);
    // The list: Shift selects the range from the anchor.
    p.click_row(&ids, &ids[0], ClickHow::Only);
    p.click_row(&ids, &ids[2], ClickHow::Range);
    assert_eq!(p.selected, ids[..3]);
    p.click_row(&ids, &ids[1], ClickHow::Toggle);
    assert_eq!(p.selected, [ids[0].clone(), ids[2].clone()]);
    p.click_row(&ids, &ids[3], ClickHow::Only);
    assert_eq!(p.selected, [ids[3].clone()]);
}

#[test]
fn the_selection_survives_rebuilds_and_ends_with_the_item() {
    let _turn = turn();
    let (mut a, blend, r) = two();
    let id = last_strips(&values(&a, blend))[0].id.clone();
    a.strip_pick.picking = true;
    a.strip_pick.selected = vec![id.clone(), "9-9-9".into()];
    a.strip_pick.sync(&a.editor.scene);
    // A strip that isn't there drops out; the real one stays.
    assert_eq!(a.strip_pick.selected, std::slice::from_ref(&id));
    // Deselecting the item ends the selection and Pick Strips (Q1).
    let source = a.editor.scene.items[0].id;
    a.run(Command::SelectItems(vec![source]));
    a.strip_pick.sync(&a.editor.scene);
    a.run(Command::SelectItems(vec![blend]));
    a.strip_pick.sync(&a.editor.scene);
    assert!(a.strip_pick.selected.is_empty(), "deselecting cleared it");
    assert!(!a.strip_pick.picking, "and turned Pick Strips off (Q1)");
    a.strip_pick.picking = true;
    let p = over(&a, blend, r, |s| s == Some(0));
    press(&mut a, p, r, Modifiers::NONE, 0.);
    // Moving a source rebuilds the result: same strip, still selected.
    a.editor
        .scene
        .item_mut(source)
        .unwrap()
        .transform
        .translation
        .x += 0.05;
    let _ = a.editor.evaluated(operandi_core::evaluate::Purpose::Final);
    a.strip_pick.sync(&a.editor.scene);
    assert_eq!(a.strip_pick.selected, std::slice::from_ref(&id));
    // Pulled apart: no strip, so it drops out, and doesn't come back.
    a.editor
        .scene
        .item_mut(source)
        .unwrap()
        .transform
        .translation
        .x -= 5.;
    let _ = a.editor.evaluated(operandi_core::evaluate::Purpose::Final);
    a.strip_pick.sync(&a.editor.scene);
    assert!(a.strip_pick.selected.is_empty());
    a.editor
        .scene
        .item_mut(source)
        .unwrap()
        .transform
        .translation
        .x += 5.;
    let _ = a.editor.evaluated(operandi_core::evaluate::Purpose::Final);
    a.strip_pick.sync(&a.editor.scene);
    assert!(a.strip_pick.selected.is_empty());
}

/// A-7: the panel sends one `meshblend.strip` per selected strip, folded
/// into one gesture as the Mesh Stack panel folds them; one undo puts
/// every strip back.
#[test]
fn widths_of_several_strips_undo_in_one_step() {
    let _turn = turn();
    let (mut a, blend, _) = blended(&[
        ([0.; 3], [1.; 3]),
        ([0.6, 0.3, 0.], [1., 0.6, 0.6]),
        ([0., 0.3, 0.6], [0.6, 0.6, 1.]),
    ]);
    let ids: Vec<String> = last_strips(&values(&a, blend))
        .into_iter()
        .map(|s| s.id)
        .collect();
    let before = operandi_core::meshblend::recipe_of(&a.editor.scene, blend)
        .unwrap()
        .1;
    let gesture = crate::colour_field::next_gesture();
    let previous = a.editor.history.undo_fold.replace(gesture);
    for id in &ids {
        a.run(Command::MeshBlend(MeshBlendCommand::Strip {
            blend: Some(blend),
            id: id.clone(),
            enabled: Some(true),
            width: Some(0.05),
            profile: None,
            taper: None,
            start_width: None,
            end_width: None,
            clear: false,
        }));
    }
    a.editor.history.undo_fold = previous;
    let after = operandi_core::meshblend::recipe_of(&a.editor.scene, blend)
        .unwrap()
        .1;
    assert_eq!(after.strips.len(), 3);
    assert!(
        after
            .strips
            .iter()
            .all(|o| o.enabled && o.width == Some(0.05))
    );
    a.run(Command::Undo);
    let undone = operandi_core::meshblend::recipe_of(&a.editor.scene, blend)
        .unwrap()
        .1;
    assert_eq!(undone, before);
}

/// Corner patches light up, in the selection colour, once every strip
/// they join is selected, and only then; hovering never lights them
/// (A-10).
#[test]
fn a_corner_patch_shows_selected_with_all_its_strips() {
    let _turn = turn();
    let (mut a, blend, _) = blended(&[
        ([0.; 3], [1.; 3]),
        ([0.6, 0.3, 0.], [1., 0.6, 0.6]),
        ([0., 0.3, 0.6], [0.6, 0.6, 1.]),
    ]);
    let v = values(&a, blend);
    let shown = display(&a);
    let corners =
        operandi_core::meshblend::op::last_corner_strips(&v, &shown.item(blend).unwrap().mesh)
            .unwrap();
    let corner_faces: Vec<usize> = (0..corners.len())
        .filter(|&f| !corners[f].is_empty())
        .collect();
    assert!(!corner_faces.is_empty());
    let lit = |a: &Operandi, hover: Option<&str>| -> Vec<usize> {
        a.strip_pick
            .marks(&shown, &a.editor.scene, hover)
            .into_iter()
            .map(|(f, _)| f)
            .collect()
    };
    let ids: Vec<String> = last_strips(&v).into_iter().map(|s| s.id).collect();
    // One strip selected, or hovered: no corner.
    a.strip_pick.selected = vec![ids[0].clone()];
    assert!(corner_faces.iter().all(|f| !lit(&a, None).contains(f)));
    a.strip_pick.selected.clear();
    assert!(
        corner_faces
            .iter()
            .all(|f| !lit(&a, Some(&ids[0])).contains(f))
    );
    // All of them: every corner polygon too, in the selection colour.
    a.strip_pick.select_all(&a.editor.scene);
    let marks = a.strip_pick.marks(&shown, &a.editor.scene, None);
    for f in &corner_faces {
        assert!(
            marks
                .iter()
                .any(|(m, c)| m == f && *c == crate::theme::viewport::selection()),
            "corner polygon {f}"
        );
    }
}

/// Found in the QA app (2026-12-01): in Item mode with no tool, a press
/// on an item goes to Drop Action first (DA-4), which keeps it until the
/// release, so Pick Strips never saw a click. While Pick Strips is on,
/// Drop Action leaves the press to it; off, a press on the item is a drop
/// as before.
#[test]
fn in_item_mode_a_press_is_the_strip_pickers_while_pick_strips_is_on() {
    let _turn = turn();
    let (mut a, blend, r) = two();
    a.run(Command::Mode(operandi_core::Mode::Item));
    let at = over(&a, blend, r, |s| s == Some(0));
    assert!(
        a.drop_press(at, r, Modifiers::NONE),
        "off: the press on the item starts a drop"
    );
    a.drop_drag = None;
    a.strip_pick.picking = true;
    assert!(
        !a.drop_press(at, r, Modifiers::NONE),
        "on: Drop Action leaves the press to Pick Strips"
    );
    let id = last_strips(&values(&a, blend))[0].id.clone();
    assert!(press(&mut a, at, r, Modifiers::NONE, 0.));
    assert!(a.strip_pick.is_selected(&id), "{}", a.status);
}

/// #115 B-5/B-6: the Start marker shows only on a selected, tapered,
/// open strip, at that strip's Start end.
#[test]
fn a_selected_tapered_strip_marks_its_start() {
    use crate::items::meshblend_strip_start::start_marks;
    let _turn = turn();
    let (mut a, blend, _) = blended(&[
        ([0.; 3], [1.; 3]),
        ([0.6, 0.3, 0.], [1., 0.6, 0.6]),
        ([0., 0.3, 0.6], [0.6, 0.6, 1.]),
    ]);
    let strips = last_strips(&values(&a, blend));
    let s = strips[0].clone();
    let start = s.start.expect("a strip between corners has ends");
    a.strip_pick
        .click_row(std::slice::from_ref(&s.id), &s.id, ClickHow::Only);
    assert!(
        start_marks(&a.editor.scene, &a.strip_pick).is_empty(),
        "not tapered yet"
    );
    a.run(Command::MeshBlend(MeshBlendCommand::Strip {
        blend: Some(blend),
        id: s.id.clone(),
        enabled: Some(true),
        width: None,
        profile: None,
        taper: Some(true),
        start_width: None,
        end_width: Some(0.08),
        clear: false,
    }));
    let _ = a.editor.evaluated(operandi_core::evaluate::Purpose::Final);
    a.strip_pick.sync(&a.editor.scene);
    let world = a.editor.scene.world_matrix(blend).unwrap();
    assert_eq!(
        start_marks(&a.editor.scene, &a.strip_pick),
        vec![world.transform_point3(start)]
    );
    a.strip_pick.selected.clear();
    assert!(
        start_marks(&a.editor.scene, &a.strip_pick).is_empty(),
        "not selected"
    );
    // Two boxes meet in a ring: no ends, no marker.
    let (mut ring, blend, _) = two();
    let only = last_strips(&values(&ring, blend))[0].clone();
    assert_eq!(only.start, None);
    ring.strip_pick
        .click_row(std::slice::from_ref(&only.id), &only.id, ClickHow::Only);
    ring.run(Command::MeshBlend(MeshBlendCommand::Strip {
        blend: Some(blend),
        id: only.id.clone(),
        enabled: Some(true),
        width: None,
        profile: None,
        taper: Some(true),
        start_width: None,
        end_width: None,
        clear: false,
    }));
    let _ = ring
        .editor
        .evaluated(operandi_core::evaluate::Purpose::Final);
    ring.strip_pick.sync(&ring.editor.scene);
    assert!(start_marks(&ring.editor.scene, &ring.strip_pick).is_empty());
}
