//! Shift+W Edge Weight (spec shift-w-edge-weights 2026-12-22, SW-01..11):
//! the key, what gets weighted in each mode (Vertices mode: point SubD
//! weights, VW-01..06), the sideways drag anywhere,
//! Additive, no limits, the remembered Weight and Show Weight's labels.
use crate::tools::drag_anywhere_tests::Rig;
use crate::*;

/// The weight on edge `(a, b)` of the active mesh, if it has one.
fn weight(a: &Operandi, e: (u32, u32)) -> Option<f64> {
    let e = (e.0.min(e.1), e.0.max(e.1));
    a.editor
        .scene
        .active()
        .unwrap()
        .mesh
        .attributes
        .creases
        .iter()
        .find(|c| (c.a, c.b) == e)
        .map(|c| c.weight)
}

/// The active mesh's vertex SubD weights (VW-01).
fn vertex_weights(a: &Operandi) -> std::collections::BTreeMap<u32, f64> {
    let item = a.editor.scene.active().unwrap();
    item.mesh.attributes.vertex_weights.clone()
}

fn crease_count(a: &Operandi) -> usize {
    a.editor
        .scene
        .active()
        .unwrap()
        .mesh
        .attributes
        .creases
        .len()
}

/// Shift+W's action, as the key runs it.
fn shift_w(rig: &mut Rig) {
    rig.a.execute("Edge Weight");
    assert_eq!(
        rig.a.editor.session.live.as_ref().map(|l| l.tool),
        Some(Tool::EdgeCrease),
        "{}",
        rig.a.status
    );
    rig.frame(vec![]);
}

fn live_weight(a: &Operandi) -> f64 {
    a.editor.session.live.as_ref().unwrap().params.shift
}

/// Hands the live tool new values as its panel does.
fn set_params(a: &mut Operandi, f: impl FnOnce(&mut operandi_core::Parameters)) {
    let mut p = a.editor.session.live.as_ref().unwrap().params.clone();
    f(&mut p);
    a.run(Command::Preview(p));
}

#[test]
fn shift_w_is_edge_weight_in_component_modes_and_key_position_in_items() {
    let map = input::default_bindings();
    assert_eq!(map["Edge Weight"], "Shift+W");
    assert_eq!(map["Key Position"], "Shift+W");
    // SW-01: the Set Value brush is left without a key.
    assert_eq!(map["Vertex Map Set Value"], "");
    for mode in [Mode::Vertex, Mode::Edge, Mode::Polygon] {
        assert!(input::available("Edge Weight", mode, false), "{mode:?}");
    }
    assert!(!input::available("Edge Weight", Mode::Item, false));
    assert!(input::available("Key Position", Mode::Item, false));
}

#[test]
fn sideways_drag_anywhere_weights_both_edges_live_and_vertical_does_nothing() {
    let mut rig = Rig::new(Mode::Edge);
    rig.a.editor.scene.selection.edges = vec![(5, 6), (6, 10)].into();
    shift_w(&mut rig);
    // SW-06: turning the tool on applies nothing.
    assert_eq!(crease_count(&rig.a), 0);
    // SW-07: up/down changes nothing.
    let corner = rig.corner();
    rig.drag(corner, vec2(0., -80.));
    assert_eq!(live_weight(&rig.a), 0., "{}", rig.a.status);
    assert_eq!(crease_count(&rig.a), 0);
    // Live: the edges take the value while the drag is still held.
    rig.frame(vec![Event::PointerMoved(corner)]);
    rig.frame(vec![crate::tests::pointer(corner, true, Modifiers::NONE)]);
    for step in 1..=4 {
        rig.frame(vec![Event::PointerMoved(
            corner + vec2(10. * step as f32, 0.),
        )]);
    }
    let held = weight(&rig.a, (5, 6)).expect("weighted mid-drag");
    assert_eq!(weight(&rig.a, (6, 10)), Some(held));
    rig.frame(vec![crate::tests::pointer(
        corner + vec2(40., 0.),
        false,
        Modifiers::NONE,
    )]);
    // About 1 % per screen point.
    let w = live_weight(&rig.a);
    assert!((0.2..=0.45).contains(&w), "{w}");
    assert_eq!(weight(&rig.a, (5, 6)), Some(w));
    assert_eq!(weight(&rig.a, (6, 10)), Some(w));
    // Each drag carries on from the field's value; left lowers it.
    rig.drag(corner, vec2(-20., 0.));
    let lower = live_weight(&rig.a);
    assert!(lower < w && lower > 0., "{lower} {w}");
    rig.a.run(Command::Drop);
    assert_eq!(weight(&rig.a, (5, 6)), Some(lower));
}

#[test]
fn polygon_mode_weights_the_outline() {
    // SW-04: one quad gives its 4 edges.
    let mut rig = Rig::new(Mode::Polygon);
    shift_w(&mut rig);
    let corner = rig.corner();
    rig.drag(corner, vec2(40., 0.));
    rig.a.run(Command::Drop);
    assert_eq!(crease_count(&rig.a), 4, "{}", rig.a.status);
    for e in [(5, 6), (6, 10), (9, 10), (5, 9)] {
        assert!(weight(&rig.a, e).is_some(), "{e:?}");
    }
    // SW-04a: two neighbouring quads give their outline (6 edges).
    let mut rig = Rig::new(Mode::Polygon);
    rig.a.editor.scene.selection.faces = vec![4, 5].into();
    shift_w(&mut rig);
    let corner = rig.corner();
    rig.drag(corner, vec2(40., 0.));
    rig.a.run(Command::Drop);
    assert_eq!(crease_count(&rig.a), 6, "{}", rig.a.status);
    assert_eq!(weight(&rig.a, (6, 10)), None);
}

#[test]
fn vertex_mode_weights_the_selected_points_not_their_edges() {
    // VW-02: the same sideways drag weights the selected points.
    let mut rig = Rig::new(Mode::Vertex);
    rig.a.editor.scene.selection.vertices = vec![5, 6].into();
    shift_w(&mut rig);
    let corner = rig.corner();
    rig.drag(corner, vec2(40., 0.));
    let w = live_weight(&rig.a);
    assert!(w > 0., "{}", rig.a.status);
    rig.a.run(Command::Drop);
    let weights = vertex_weights(&rig.a);
    assert_eq!(weights.keys().copied().collect::<Vec<_>>(), vec![5, 6]);
    assert!(weights.values().all(|&v| v == w), "{weights:?}");
    assert_eq!(crease_count(&rig.a), 0, "edge weights stay as they were");
    // Undo takes the point weights away again.
    rig.a.run(Command::Undo);
    assert!(vertex_weights(&rig.a).is_empty());
}

#[test]
fn vertex_mode_with_nothing_selected_weights_every_point() {
    let mut rig = Rig::new(Mode::Vertex);
    rig.a.editor.scene.selection.vertices = vec![].into();
    shift_w(&mut rig);
    let corner = rig.corner();
    rig.drag(corner, vec2(40., 0.));
    rig.a.run(Command::Drop);
    let all = rig.a.editor.scene.active().unwrap().mesh.vertices.len();
    assert_eq!(vertex_weights(&rig.a).len(), all, "{}", rig.a.status);
}

#[test]
fn nothing_selected_weights_every_edge() {
    for mode in [Mode::Edge, Mode::Polygon] {
        let mut rig = Rig::new(mode);
        rig.a.editor.scene.selection.edges = vec![].into();
        rig.a.editor.scene.selection.faces = vec![].into();
        shift_w(&mut rig);
        let corner = rig.corner();
        rig.drag(corner, vec2(40., 0.));
        rig.a.run(Command::Drop);
        let all = rig.a.editor.scene.active().unwrap().mesh.edges().len();
        assert_eq!(crease_count(&rig.a), all, "{mode:?}: {}", rig.a.status);
    }
}

#[test]
fn additive_adds_to_the_starting_weights() {
    let mut rig = Rig::new(Mode::Edge);
    let edges = [(5, 6), (6, 10), (9, 10)];
    let mesh = rig.a.editor.scene.active().unwrap().mesh.clone();
    let mesh = operandi_core::edge_crease_geometry(&mesh, &edges[..1], 0.2, false).unwrap();
    let mesh = operandi_core::edge_crease_geometry(&mesh, &edges[1..2], 0.6, false).unwrap();
    rig.a.editor.scene.active_mut().unwrap().mesh = mesh.into();
    rig.a.editor.scene.selection.edges = edges.to_vec().into();
    shift_w(&mut rig);
    // SW-08a: switching Additive on changes nothing by itself.
    set_params(&mut rig.a, |p| p.edge_weight_additive = true);
    assert_eq!(weight(&rig.a, (5, 6)), Some(0.2));
    // Several updates add to the starting values, not to each other.
    for w in [0.05, 0.1] {
        set_params(&mut rig.a, |p| p.shift = w);
    }
    rig.a.run(Command::Drop);
    for (e, want) in edges.into_iter().zip([0.3, 0.7, 0.1]) {
        let got = weight(&rig.a, e).unwrap();
        assert!((got - want).abs() < 1e-9, "{e:?}: {got}");
    }
}

#[test]
fn drags_have_no_limit_and_fine_steps_are_small() {
    let mut rig = Rig::new(Mode::Edge);
    shift_w(&mut rig);
    let corner = rig.corner() + vec2(0., 200.);
    rig.drag(corner, vec2(300., 0.));
    assert!(live_weight(&rig.a) > 1.5, "{}", live_weight(&rig.a));
    rig.drag(corner + vec2(600., 0.), vec2(-600., 0.));
    let low = live_weight(&rig.a);
    assert!(low < -1.5, "{low}");
    rig.a.run(Command::Drop);
    assert_eq!(weight(&rig.a, (5, 6)), Some(low));
    // Fine Steps: about 1/32 of the rate.
    let mut rig = Rig::new(Mode::Edge);
    shift_w(&mut rig);
    set_params(&mut rig.a, |p| {
        p.shift = 0.;
        p.edge_weight_fine = true;
    });
    let corner = rig.corner();
    rig.drag(corner, vec2(64., 0.));
    let fine = live_weight(&rig.a);
    assert!(fine > 0. && fine < 0.03, "{fine}");
}

#[test]
fn shift_w_again_starts_at_the_last_weight_and_changes_nothing() {
    let mut rig = Rig::new(Mode::Edge);
    shift_w(&mut rig);
    set_params(&mut rig.a, |p| p.shift = 0.585);
    rig.a.run(Command::Drop);
    // A new edge with no weight: the field remembers 58.5 % (SW-06) and
    // the edge stays unweighted until a drag.
    rig.a.editor.scene.selection.edges = vec![(0, 1)].into();
    shift_w(&mut rig);
    assert_eq!(live_weight(&rig.a), 0.585);
    assert_eq!(weight(&rig.a, (0, 1)), None);
    // Show Weight on: still nothing applied, and the label text reads it.
    set_params(&mut rig.a, |p| p.edge_weight_show = true);
    assert_eq!(weight(&rig.a, (0, 1)), None);
    rig.frame(vec![]);
    // Reset (Ctrl+D): factory 0 % with the switches off (SW-05a).
    rig.a.run(Command::ResetToolAttributes);
    let p = &rig.a.editor.session.live.as_ref().unwrap().params;
    assert_eq!(p.shift, 0.);
    assert!(!p.edge_weight_show && !p.edge_weight_fine && !p.edge_weight_additive);
}

/// Weight map "W" of the active mesh.
fn map_values(a: &Operandi) -> std::collections::BTreeMap<u32, f64> {
    let item = a.editor.scene.active().unwrap();
    item.mesh.attributes.point_weights["W"].clone()
}

/// A rig in `mode` with an empty weight map "W" selected.
fn map_rig(mode: Mode) -> Rig {
    let mut rig = Rig::new(mode);
    rig.a.run(Command::NewWeightMap {
        name: "W".into(),
        value: None,
    });
    rig
}

#[test]
fn with_a_weight_map_selected_the_tool_writes_the_map() {
    // WX-02: the points of two neighbouring polygons, the shared ones too.
    let mut rig = map_rig(Mode::Polygon);
    rig.a.editor.scene.selection.faces = vec![4].into();
    let mut want = rig.a.editor.scene.active().unwrap().mesh.faces[4]
        .vertices
        .clone();
    want.sort_unstable();
    shift_w(&mut rig);
    assert!(map_values(&rig.a).is_empty(), "nothing before a drag");
    let corner = rig.corner();
    rig.drag(corner, vec2(40., 0.));
    let w = live_weight(&rig.a);
    assert!(w > 0., "{}", rig.a.status);
    rig.a.run(Command::Drop);
    let got = map_values(&rig.a);
    assert_eq!(got.keys().copied().collect::<Vec<_>>(), want);
    assert!(got.values().all(|&v| v == w), "{got:?}");
    // Subdivision weights stay as they were.
    assert_eq!(crease_count(&rig.a), 0);
    assert!(vertex_weights(&rig.a).is_empty());
    rig.a.run(Command::Undo);
    assert!(map_values(&rig.a).is_empty());
}

#[test]
fn on_a_weight_map_additive_has_no_limit_and_no_selection_means_every_point() {
    let mut rig = map_rig(Mode::Vertex);
    {
        let a = &mut rig.a.editor.scene.active_mut().unwrap().mesh.attributes;
        a.point_weights.get_mut("W").unwrap().insert(5, 1.);
    }
    rig.a.editor.scene.selection.vertices = vec![].into();
    shift_w(&mut rig);
    set_params(&mut rig.a, |p| p.edge_weight_additive = true);
    set_params(&mut rig.a, |p| p.shift = 0.1);
    set_params(&mut rig.a, |p| p.shift = 0.3);
    let got = map_values(&rig.a);
    let all = rig.a.editor.scene.active().unwrap().mesh.vertices.len();
    assert_eq!(got.len(), all);
    assert!((got[&5] - 1.3).abs() < 1e-12 && (got[&0] - 0.3).abs() < 1e-12);
}

#[test]
fn changing_the_pick_mid_tool_keeps_what_was_done() {
    let mut rig = map_rig(Mode::Edge);
    rig.a.editor.scene.selection.edges = vec![(5, 6)].into();
    shift_w(&mut rig);
    set_params(&mut rig.a, |p| p.shift = 0.4);
    rig.a.run(Command::SelectWeightMap(None));
    set_params(&mut rig.a, |p| p.shift = 0.7);
    assert_eq!(weight(&rig.a, (5, 6)), Some(0.7), "{}", rig.a.status);
    let kept = map_values(&rig.a);
    assert_eq!(kept.keys().copied().collect::<Vec<_>>(), [5, 6]);
    assert!(kept.values().all(|&v| v == 0.4), "{kept:?}");
}
