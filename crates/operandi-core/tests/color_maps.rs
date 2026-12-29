//! Colour maps: making, picking, Set Value, Clear, Paste, their kind and
//! the Vertex Color tool
//! (SPEC-COLOUR-MAPS v1; cases-colour-maps.json CLR-CASE-xx on the spec's
//! 1 × 1 × 1 cube, points numbered as in the spec).
use glam::{DVec3, DVec4};
use operandi_core::color_maps::{ColorKind, kind_of};
use operandi_core::*;
use serde_json::{Value, json};

fn cube() -> Editor {
    let faces = [
        [0, 1, 2, 3],
        [4, 7, 6, 5],
        [0, 4, 5, 1],
        [1, 5, 6, 2],
        [2, 6, 7, 3],
        [3, 7, 4, 0],
    ];
    let point = |i: usize| {
        let x = if matches!(i % 4, 1 | 2) { 0.5 } else { -0.5 };
        let z = if i % 4 >= 2 { 0.5 } else { -0.5 };
        DVec3::new(x, if i >= 4 { 0.5 } else { -0.5 }, z)
    };
    let mesh = Mesh {
        vertices: (0..8).map(point).collect(),
        faces: faces
            .iter()
            .map(|f| Face {
                vertices: f.to_vec(),
                uv: None,
                material: "Default".into(),
                smooth: false,
                part: None,
                material_label: None,
            })
            .collect(),
        ..Default::default()
    };
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.synchronize_identities().unwrap();
    e.history.undo.clear();
    e
}

fn mesh(e: &Editor) -> &Mesh {
    &e.scene.active().unwrap().mesh
}

fn run(e: &mut Editor, name: &str, args: Value) -> Result<()> {
    command_exec::run(e, name, args.as_object().unwrap()).map(|_| ())
}

/// Map `name`'s value on every point (`None` = no value).
fn values(e: &Editor, name: &str) -> Vec<Option<DVec4>> {
    let map = &mesh(e).attributes.point_colors[name];
    (0..8).map(|v| map.get(&v).copied()).collect()
}

fn select_points(e: &mut Editor, points: &[u32]) {
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    e.scene.selection.vertices = points.to_vec().into();
}

#[test]
fn a_new_map_is_empty_keeps_its_kind_and_is_picked() {
    let mut e = cube();
    run(&mut e, "vertMap.new", json!({"name": "C", "type": "rgb"})).unwrap();
    run(&mut e, "vertMap.new", json!({"name": "D", "type": "rgba"})).unwrap();
    assert!(values(&e, "C").iter().all(Option::is_none), "CLR-02");
    assert_eq!(kind_of(mesh(&e), "C"), Some(ColorKind::Rgb));
    assert_eq!(kind_of(mesh(&e), "D"), Some(ColorKind::Rgba));
    assert_eq!(e.edit_color_map(), Some("D"), "CLR-10");
    // The name is taken, whichever kind: the new one is numbered (VML-21).
    run(&mut e, "vertMap.new", json!({"name": "C", "type": "rgba"})).unwrap();
    assert_eq!(kind_of(mesh(&e), "C (2)"), Some(ColorKind::Rgba));
    e.dispatch(Command::Undo).unwrap();
    // One undo step each.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(kind_of(mesh(&e), "D"), None);
    assert_eq!(kind_of(mesh(&e), "C"), Some(ColorKind::Rgb));
}

#[test]
fn case_02_init_value_colours_every_point() {
    let mut e = cube();
    run(
        &mut e,
        "vertMap.new",
        json!({"name": "E", "type": "rgb", "init": true, "color": "0.2 0.4 0.6"}),
    )
    .unwrap();
    let want = DVec4::new(0.2, 0.4, 0.6, 1.);
    assert!(values(&e, "E").iter().all(|v| *v == Some(want)), "CLR-02");
}

/// CLR-03: Init Value without a colour is the form's grey, 0.9 as shown;
/// an RGBA colour has full alpha unless it names one.
#[test]
fn init_value_starts_at_light_grey_and_full_alpha() {
    let mut e = cube();
    for (name, kind) in [("C", "rgb"), ("D", "rgba")] {
        let args = json!({"name": name, "type": kind, "init": true});
        run(&mut e, "vertMap.new", args).unwrap();
        let c = values(&e, name)[3].unwrap();
        assert!((c.x - 0.787).abs() < 1e-3 && c.x == c.y && c.y == c.z);
        assert_eq!(c.w, 1.);
    }
    let args = json!({"name": "E", "type": "rgba", "color": "1 0 0"});
    run(&mut e, "vertMap.new", args).unwrap();
    assert_eq!(values(&e, "E")[3], Some(DVec4::new(1., 0., 0., 1.)));
    let args = json!({"name": "F", "type": "rgba", "color": "1 0 0 0.5"});
    run(&mut e, "vertMap.new", args).unwrap();
    assert_eq!(values(&e, "F")[3], Some(DVec4::new(1., 0., 0., 0.5)));
}

#[test]
fn set_value_writes_one_component_of_the_selected_points() {
    let mut e = cube();
    run(&mut e, "vertMap.new", json!({"name": "D", "type": "rgba"})).unwrap();
    select_points(&mut e, &[6]);
    let set = |component: u32, value: f64| json!({"component": component, "value": value});
    run(&mut e, "operandi.colorMap.setValue", set(3, 0.5)).unwrap();
    assert_eq!(
        values(&e, "D")[6],
        Some(DVec4::new(0., 0., 0., 0.5)),
        "CLR-30"
    );
    assert!(values(&e, "D")[7].is_none());
    // A component of a point that has a value leaves the others alone.
    run(&mut e, "operandi.colorMap.setValue", set(0, 1.)).unwrap();
    assert_eq!(values(&e, "D")[6], Some(DVec4::new(1., 0., 0., 0.5)));
    // An RGB map has no alpha to set, and stores 1.
    run(&mut e, "vertMap.new", json!({"name": "C", "type": "rgb"})).unwrap();
    assert!(run(&mut e, "operandi.colorMap.setValue", set(3, 0.5)).is_err());
    run(&mut e, "operandi.colorMap.setValue", set(1, 0.25)).unwrap();
    assert_eq!(values(&e, "C")[6], Some(DVec4::new(0., 0.25, 0., 1.)));
    assert_eq!(kind_of(mesh(&e), "C"), Some(ColorKind::Rgb));
}

/// CLR-30a: a point's own corners get the component too, and keep their
/// others; the neighbours' stay.
#[test]
fn set_value_also_sets_the_component_in_the_points_corners() {
    let mut e = cube();
    run(&mut e, "vertMap.new", json!({"name": "C", "type": "rgb"})).unwrap();
    let green = DVec4::new(0., 1., 0., 1.);
    let mut m = mesh(&e).clone();
    let face = (m.faces.iter())
        .position(|f| (4..8).all(|v| f.vertices.contains(&v)))
        .unwrap();
    let rows = (m.faces.iter().enumerate())
        .map(|(f, c)| vec![(f == face).then_some(green); c.vertices.len()])
        .collect();
    m.attributes.corner_colors.insert("C".into(), rows);
    e.scene.active_mut().unwrap().mesh = m.into();
    select_points(&mut e, &[6]);
    let args = json!({"component": 0, "value": 0.5});
    run(&mut e, "operandi.colorMap.setValue", args).unwrap();
    assert_eq!(values(&e, "C")[6], Some(DVec4::new(0.5, 0., 0., 1.)));
    let m = mesh(&e);
    for (f, row) in m.attributes.corner_colors["C"].iter().enumerate() {
        for (&v, c) in m.faces[f].vertices.iter().zip(row) {
            let want = match (f == face, v) {
                (true, 6) => Some(DVec4::new(0.5, 1., 0., 1.)),
                (true, _) => Some(green),
                _ => None,
            };
            assert_eq!(*c, want, "corner {v}@{f}");
        }
    }
}

/// CLR-30b: with polygons selected, their points.
#[test]
fn set_value_with_polygons_selected_writes_their_points() {
    let mut e = cube();
    run(&mut e, "vertMap.new", json!({"name": "C", "type": "rgb"})).unwrap();
    // Points selected before don't count in Polygon mode.
    select_points(&mut e, &[0]);
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    let face = (mesh(&e).faces.iter())
        .position(|f| (4..8).all(|v| f.vertices.contains(&v)))
        .unwrap();
    e.scene.selection.faces = vec![face as u32].into();
    let args = json!({"component": 0, "value": 0.5});
    run(&mut e, "operandi.colorMap.setValue", args).unwrap();
    let red = Some(DVec4::new(0.5, 0., 0., 1.));
    let v = values(&e, "C");
    assert!(v[..4].iter().all(Option::is_none));
    assert!(v[4..].iter().all(|c| *c == red));
}

/// CLR-29b: only the first-picked map is written, whichever was made first.
#[test]
fn only_the_first_picked_map_is_written() {
    for (first, second) in [("C", "D"), ("D", "C")] {
        let mut e = cube();
        for n in ["C", "D"] {
            run(&mut e, "vertMap.new", json!({"name": n, "type": "rgb"})).unwrap();
        }
        let pick = |n: &str, mode: &str| json!({"name": n, "type": "rgb", "mode": mode});
        run(&mut e, "select.vertexMap", pick(first, "set")).unwrap();
        run(&mut e, "select.vertexMap", pick(second, "add")).unwrap();
        select_points(&mut e, &[6]);
        let args = json!({"component": 0, "value": 1});
        run(&mut e, "operandi.colorMap.setValue", args).unwrap();
        assert!(values(&e, first)[6].is_some());
        assert!(values(&e, second)[6].is_none());
        run(&mut e, "select.vertexMap", pick(first, "remove")).unwrap();
        assert_eq!(e.edit_color_map(), Some(second));
    }
}

#[test]
fn set_value_takes_edges_or_every_point() {
    for mode in [Mode::Vertex, Mode::Edge, Mode::Polygon] {
        let mut e = cube();
        run(&mut e, "vertMap.new", json!({"name": "C", "type": "rgb"})).unwrap();
        e.dispatch(Command::Mode(mode)).unwrap();
        let args = json!({"component": 0, "value": 1});
        run(&mut e, "operandi.colorMap.setValue", args).unwrap();
        assert!(values(&e, "C").iter().all(Option::is_some), "CLR-30c");
        assert!(mesh(&e).attributes.corner_colors.is_empty());
    }
    let mut e = cube();
    run(&mut e, "vertMap.new", json!({"name": "C", "type": "rgb"})).unwrap();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    e.scene.selection.edges = vec![(6, 7)].into();
    let args = json!({"component": 0, "value": 1});
    run(&mut e, "operandi.colorMap.setValue", args).unwrap();
    let written: Vec<bool> = values(&e, "C").iter().map(Option::is_some).collect();
    assert_eq!(
        written,
        [false, false, false, false, false, false, true, true]
    );
}

#[test]
fn set_value_needs_a_picked_map_and_a_component_mode() {
    let mut e = cube();
    let args = json!({"component": 0, "value": 1});
    assert!(run(&mut e, "operandi.colorMap.setValue", args.clone()).is_err());
    run(&mut e, "vertMap.new", json!({"name": "C", "type": "rgb"})).unwrap();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    let before = e.scene.clone();
    assert!(run(&mut e, "operandi.colorMap.setValue", args).is_err());
    assert!(e.scene == before);
}

#[test]
fn the_last_picked_of_a_weight_and_a_colour_map_shows() {
    let mut e = cube();
    run(&mut e, "vertMap.new", json!({"name": "C", "type": "rgb"})).unwrap();
    assert!(e.color_map_shown);
    run(&mut e, "vertMap.new", json!({"name": "W"})).unwrap();
    assert!(!e.color_map_shown, "the new weight map shows");
    run(
        &mut e,
        "select.vertexMap",
        json!({"name": "C", "type": "rgb"}),
    )
    .unwrap();
    assert!(e.color_map_shown);
    run(&mut e, "select.vertexMap", json!({"name": "W"})).unwrap();
    assert!(!e.color_map_shown);
    assert_eq!(e.edit_color_map(), Some("C"), "still picked");
    let args = json!({"type": "rgb", "mode": "remove"});
    run(&mut e, "select.vertexMap", args).unwrap();
    assert_eq!(e.edit_color_map(), None);
}

#[test]
fn clear_rename_paste_and_delete_keep_the_kind_right() {
    let mut e = cube();
    let fill = json!({"name": "D", "type": "rgba", "color": "1 0 0 1"});
    run(&mut e, "vertMap.new", fill).unwrap();
    let row = |n: &str| json!({ "row": format!("vertices.map:color:{n}") });
    // CLR-31: empty, still there and still RGBA.
    run(&mut e, "operandi.statistics.clear", row("D")).unwrap();
    assert!(values(&e, "D").iter().all(Option::is_none));
    assert_eq!(kind_of(mesh(&e), "D"), Some(ColorKind::Rgba));
    let args = json!({"row": "vertices.map:color:D", "name": "F"});
    run(&mut e, "operandi.statistics.rename", args).unwrap();
    assert_eq!(kind_of(mesh(&e), "F"), Some(ColorKind::Rgba));
    run(&mut e, "vertMap.new", json!({"name": "C", "type": "rgb"})).unwrap();
    let args = json!({"row": "vertices.map:color:C", "from": "vertices.map:color:F"});
    assert!(
        run(&mut e, "operandi.statistics.paste", args).is_err(),
        "MRF-32: same type only"
    );
    run(&mut e, "operandi.statistics.delete", row("F")).unwrap();
    assert!(mesh(&e).attributes.rgba_colors.is_empty());
}

#[test]
fn an_empty_rgba_map_survives_save_and_reopen() {
    let mut e = cube();
    run(&mut e, "vertMap.new", json!({"name": "D", "type": "rgba"})).unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    let reopened = persistence::decode(&bytes).unwrap();
    let m = &reopened.active().unwrap().mesh;
    assert_eq!(kind_of(m, "D"), Some(ColorKind::Rgba));
    // An RGB map alone doesn't raise the file's version.
    let mut e = cube();
    run(&mut e, "vertMap.new", json!({"name": "C", "type": "rgb"})).unwrap();
    assert!(mesh(&e).attributes.rgba_colors.is_empty());
}

#[test]
fn tools_carry_the_kind() {
    let mut e = cube();
    run(&mut e, "vertMap.new", json!({"name": "D", "type": "rgba"})).unwrap();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.scene.selection.faces = vec![1].into();
    run(&mut e, "poly.triple", json!({})).unwrap();
    assert_eq!(kind_of(mesh(&e), "D"), Some(ColorKind::Rgba));
    let options = json!({});
    run(&mut e, "poly.subdivide", options).unwrap();
    assert_eq!(kind_of(mesh(&e), "D"), Some(ColorKind::Rgba));
}

// ---- Vertex Color (CLR-20..29c).

const RED: DVec3 = DVec3::X;
const GREEN: DVec3 = DVec3::Y;
const BLUE: DVec3 = DVec3::Z;
/// The spec's top polygon 5 (points 4 5 6 7) and polygon 2 (1 2 6 5).
const TOP: usize = 1;
const SIDE: usize = 3;

/// A cube with an empty map of each `(name, type)`, the first picked.
fn cube_with(maps: &[(&str, &str)]) -> Editor {
    let mut e = cube();
    for (name, kind) in maps {
        run(&mut e, "vertMap.new", json!({"name": name, "type": kind})).unwrap();
    }
    pick(&mut e, maps[0].0);
    e
}

fn pick(e: &mut Editor, name: &str) {
    e.dispatch(Command::PickColorMaps(vec![name.into()]))
        .unwrap();
}

/// Starts the tool, sets `change`, applies and drops it.
fn color(e: &mut Editor, change: impl Fn(&mut Parameters)) {
    e.dispatch(Command::Activate(Tool::VertexColor)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    change(&mut p);
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Apply).unwrap();
    e.dispatch(Command::Drop).unwrap();
}

fn select_polygons(e: &mut Editor, polygons: &[usize]) {
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    let faces: Vec<u32> = polygons.iter().map(|&f| f as u32).collect();
    e.scene.selection.faces = faces.into();
}

/// Map `name`'s corner colours as `(point, polygon, colour)`.
fn corners(e: &Editor, name: &str) -> Vec<(u32, usize, DVec3)> {
    let m = mesh(e);
    let Some(rows) = m.attributes.corner_colors.get(name) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for (f, row) in rows.iter().enumerate() {
        for (&v, c) in m.faces[f].vertices.iter().zip(row) {
            if let Some(c) = c {
                found.push((v, f, c.truncate()));
            }
        }
    }
    found.sort_by_key(|&(v, f, _)| (f, v));
    found
}

/// Every corner of polygon `f` in `color`, as `corners` lists them.
fn polygon_corners(points: [u32; 4], f: usize, color: DVec3) -> Vec<(u32, usize, DVec3)> {
    points.map(|v| (v, f, color)).to_vec()
}

/// The points of `name` that have a colour, with it.
fn points(e: &Editor, name: &str) -> Vec<(usize, DVec3)> {
    let found = values(e, name).into_iter().enumerate();
    found
        .filter_map(|(v, c)| Some((v, c?.truncate())))
        .collect()
}

/// CLR-CASE-01 (CLR-21..23).
#[test]
fn vertex_color_writes_points_and_alpha() {
    let mut e = cube_with(&[("C", "rgb"), ("D", "rgba")]);
    select_points(&mut e, &[6, 7]);
    let orange = DVec3::new(1., 0.5, 0.25);
    color(&mut e, |p| p.vertex_color.color = orange);
    assert_eq!(points(&e, "C"), [(6, orange), (7, orange)]);
    select_points(&mut e, &[]);
    color(&mut e, |p| p.vertex_color.color = BLUE);
    assert_eq!(points(&e, "C").len(), 8);
    assert!(points(&e, "C").iter().all(|&(_, c)| c == BLUE));
    assert!(corners(&e, "C").is_empty());
    pick(&mut e, "D");
    select_points(&mut e, &[6]);
    color(&mut e, |p| {
        p.vertex_color.color = RED;
        p.vertex_color.alpha = 0.5;
    });
    select_points(&mut e, &[7]);
    color(&mut e, |p| {
        p.vertex_color.color = GREEN;
        p.vertex_color.alpha = 0.5;
        p.vertex_color.use_alpha = true;
    });
    assert_eq!(values(&e, "D")[6], Some(RED.extend(1.)));
    assert_eq!(values(&e, "D")[7], Some(GREEN.extend(0.5)));
    assert_eq!(points(&e, "D").len(), 2);
    // One undo step a use.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(points(&e, "D").len(), 1);
}

/// CLR-CASE-02 (CLR-24, 25).
#[test]
fn vertex_color_on_polygons_writes_points_and_corners() {
    let mut e = cube_with(&[("C", "rgb"), ("G", "rgb")]);
    select_polygons(&mut e, &[TOP]);
    color(&mut e, |p| p.vertex_color.color = RED);
    assert_eq!(points(&e, "C"), [4, 5, 6, 7].map(|v| (v, RED)));
    assert_eq!(corners(&e, "C"), polygon_corners([4, 5, 6, 7], TOP, RED));
    pick(&mut e, "G");
    color(&mut e, |p| {
        p.vertex_color.color = GREEN;
        p.vertex_color.discontinuous = true;
    });
    assert!(points(&e, "G").is_empty());
    assert_eq!(corners(&e, "G"), polygon_corners([4, 5, 6, 7], TOP, GREEN));
}

/// CLR-27, 28: other corners keep their colours.
#[test]
fn vertex_color_keeps_corners_it_does_not_write() {
    let mut e = cube_with(&[("C", "rgb")]);
    select_polygons(&mut e, &[SIDE]);
    color(&mut e, |p| {
        p.vertex_color.color = GREEN;
        p.vertex_color.discontinuous = true;
    });
    let side = polygon_corners([1, 2, 5, 6], SIDE, GREEN);
    select_points(&mut e, &[6]);
    color(&mut e, |p| p.vertex_color.color = RED);
    assert_eq!(points(&e, "C"), [(6, RED)]);
    assert_eq!(corners(&e, "C"), side);
    select_points(&mut e, &[]);
    color(&mut e, |p| p.vertex_color.color = BLUE);
    assert_eq!(points(&e, "C").len(), 8);
    assert_eq!(corners(&e, "C"), side);
    select_polygons(&mut e, &[TOP]);
    color(&mut e, |p| {
        p.vertex_color.color = RED;
        p.vertex_color.discontinuous = false;
    });
    let mut both = polygon_corners([4, 5, 6, 7], TOP, RED);
    both.extend(side);
    assert_eq!(corners(&e, "C"), both);
}

/// CLR-29, 29a: edges, and nothing selected in each mode.
#[test]
fn vertex_color_follows_the_selection_mode() {
    let mut e = cube_with(&[("C", "rgb")]);
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    e.scene.selection.edges = vec![(6, 7)].into();
    color(&mut e, |p| p.vertex_color.color = RED);
    assert_eq!(points(&e, "C"), [(6, RED), (7, RED)]);
    assert!(corners(&e, "C").is_empty());
    for (mode, discontinuous, point_count, corner_count) in [
        (Mode::Vertex, false, 8, 0),
        (Mode::Edge, false, 8, 0),
        (Mode::Polygon, false, 8, 0),
        (Mode::Polygon, true, 0, 24),
    ] {
        let mut e = cube_with(&[("C", "rgb")]);
        e.dispatch(Command::Mode(mode)).unwrap();
        color(&mut e, |p| p.vertex_color.discontinuous = discontinuous);
        assert_eq!(points(&e, "C").len(), point_count, "{mode:?}");
        assert_eq!(corners(&e, "C").len(), corner_count, "{mode:?}");
    }
}

/// CLR-20, 29c: it needs a picked map, starting it writes nothing, and it
/// remembers its colour, through a reset too.
#[test]
fn vertex_color_starts_quietly_and_remembers_its_colour() {
    let mut e = cube_with(&[("C", "rgb")]);
    e.dispatch(Command::PickColorMaps(Vec::new())).unwrap();
    select_points(&mut e, &[6]);
    assert!(e.dispatch(Command::Activate(Tool::VertexColor)).is_err());
    pick(&mut e, "C");
    let before = e.scene.clone();
    e.dispatch(Command::Activate(Tool::VertexColor)).unwrap();
    let start = e.session.live.as_ref().unwrap().params.vertex_color;
    assert_eq!(
        (start.alpha, start.use_alpha, start.discontinuous),
        (0., false, false)
    );
    e.dispatch(Command::Drop).unwrap();
    assert!(e.scene == before, "nothing written");
    color(&mut e, |p| {
        p.vertex_color.color = RED;
        p.vertex_color.use_alpha = true;
    });
    e.dispatch(Command::Activate(Tool::VertexColor)).unwrap();
    e.dispatch(Command::ResetToolAttributes).unwrap();
    let kept = e.session.live.as_ref().unwrap().params.vertex_color;
    assert_eq!((kept.color, kept.alpha, kept.use_alpha), (RED, 1., false));
}

/// CLR-29d: as the app starts it, nothing is written before the first
/// click; after it each change of a setting is.
#[test]
fn vertex_color_waits_for_the_first_click() {
    let mut e = cube_with(&[("C", "rgb")]);
    e.auto_activate_flags = true;
    select_points(&mut e, &[6]);
    let before = e.scene.clone();
    e.dispatch(Command::Activate(Tool::VertexColor)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.vertex_color.color = RED;
    e.dispatch(Command::Preview(p.clone())).unwrap();
    assert!(e.scene == before, "no click yet");
    let click = Command::ToolClick {
        point: DVec3::new(9., 0., 9.),
        plane: 1,
    };
    e.dispatch(click).unwrap();
    assert_eq!(points(&e, "C"), [(6, RED)]);
    p.vertex_color.color = GREEN;
    e.dispatch(Command::Preview(p)).unwrap();
    assert_eq!(points(&e, "C"), [(6, GREEN)]);
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert!(points(&e, "C").is_empty(), "one undo step");
}

/// CLR-26a: old + f * (colour - old), black where there was none, and
/// nothing written at f = 0.
#[test]
fn vertex_color_blends_through_a_falloff() {
    use operandi_core::vertex_color::{ColorTarget, VertexColorOptions, paint};
    let mut e = cube_with(&[("C", "rgb")]);
    select_points(&mut e, &[6]);
    color(&mut e, |p| p.vertex_color.color = BLUE);
    let mut m = mesh(&e).clone();
    let options = VertexColorOptions {
        color: RED,
        ..Default::default()
    };
    let target = ColorTarget {
        points: [5, 6, 7].into(),
        ..Default::default()
    };
    let weights = [0., 0., 0., 0., 0., 0.25, 0.25, 0.];
    paint(&mut m, "C", &target, &options, Some(&weights)).unwrap();
    let c = &m.attributes.point_colors["C"];
    assert_eq!(c.get(&6), Some(&DVec4::new(0.25, 0., 0.75, 1.)));
    assert_eq!(c.get(&5), Some(&DVec4::new(0.25, 0., 0., 1.)));
    assert_eq!(c.get(&7), None);
}

/// CLR-26b: with polygons selected the corners blend a second time, from
/// the point's new colour; other polygons get none.
#[test]
fn vertex_color_falloff_blends_the_corners_from_the_new_point() {
    use operandi_core::vertex_color::{ColorTarget, VertexColorOptions, paint};
    for (f, point, corner) in [
        (0.25, (0.25, 0.75), Some((0.4375, 0.5625))),
        (0.5, (0.5, 0.5), Some((0.75, 0.25))),
        (0.75, (0.75, 0.25), Some((0.9375, 0.0625))),
        (1., (1., 0.), Some((1., 0.))),
        (0., (0., 1.), None),
    ] {
        let mut e = cube_with(&[("C", "rgb")]);
        color(&mut e, |p| p.vertex_color.color = BLUE);
        let mut m = mesh(&e).clone();
        let options = VertexColorOptions {
            color: RED,
            ..Default::default()
        };
        let target = ColorTarget {
            points: m.faces[0].vertices.iter().copied().collect(),
            polygons: [0].into(),
        };
        paint(&mut m, "C", &target, &options, Some(&[f; 8])).unwrap();
        let rgb = |(r, b): (f64, f64)| DVec4::new(r, 0., b, 1.);
        let a = &m.attributes;
        for v in &target.points {
            assert_eq!(a.point_colors["C"].get(v), Some(&rgb(point)), "f {f}");
        }
        let rows = &a.corner_colors["C"];
        assert!(rows[0].iter().all(|c| *c == corner.map(rgb)), "f {f}");
        assert!(rows[1..].iter().flatten().all(Option::is_none), "f {f}");
    }
}

/// CLR-26d: a corner's own colour is what it blends from; without one,
/// and with the points left alone (Discontinuous), it's the point's.
#[test]
fn vertex_color_falloff_blends_corners_from_their_own_colour() {
    use operandi_core::vertex_color::{ColorTarget, VertexColorOptions, paint};
    let mut e = cube_with(&[("C", "rgb")]);
    color(&mut e, |p| p.vertex_color.color = BLUE);
    let blue = mesh(&e).clone();
    let with = |color| VertexColorOptions {
        color,
        ..Default::default()
    };
    let corners = ColorTarget {
        polygons: [0].into(),
        ..Default::default()
    };
    let both = ColorTarget {
        points: blue.faces[0].vertices.iter().copied().collect(),
        polygons: [0].into(),
    };
    let f = [0.25; 8];
    let first = |m: &operandi_core::Mesh| m.attributes.corner_colors["C"][0][0];
    let point = |m: &operandi_core::Mesh| m.attributes.point_colors["C"][&m.faces[0].vertices[0]];

    let mut m = blue.clone();
    paint(&mut m, "C", &corners, &with(RED), Some(&f)).unwrap();
    assert_eq!(first(&m), Some(DVec4::new(0.25, 0., 0.75, 1.)));
    assert_eq!(point(&m), BLUE.extend(1.));

    let mut m = blue;
    paint(&mut m, "C", &corners, &with(GREEN), None).unwrap();
    paint(&mut m, "C", &both, &with(RED), Some(&f)).unwrap();
    assert_eq!(first(&m), Some(DVec4::new(0.25, 0.75, 0., 1.)));
    assert_eq!(point(&m), DVec4::new(0.25, 0., 0.75, 1.));
}

/// CLR-26c: from no value, an RGBA map's four values all blend up from 0.
#[test]
fn vertex_color_falloff_blends_alpha_up_from_nothing() {
    use operandi_core::vertex_color::{ColorTarget, VertexColorOptions, paint};
    for use_alpha in [false, true] {
        let e = cube_with(&[("C", "rgba")]);
        let mut m = mesh(&e).clone();
        let options = VertexColorOptions {
            color: RED,
            alpha: 1.,
            use_alpha,
            ..Default::default()
        };
        let target = ColorTarget {
            points: [0, 1].into(),
            ..Default::default()
        };
        paint(&mut m, "C", &target, &options, Some(&[0.25, 0.])).unwrap();
        let c = &m.attributes.point_colors["C"];
        assert_eq!(c.get(&0), Some(&DVec4::new(0.25, 0., 0., 0.25)));
        assert_eq!(c.get(&1), None);
    }
}

/// Picking another map while the tool is live keeps what it did to the
/// first; the next change goes to the new pick.
#[test]
fn vertex_color_keeps_its_result_when_the_pick_changes() {
    let mut e = cube_with(&[("C", "rgb"), ("D", "rgb")]);
    select_points(&mut e, &[6]);
    e.dispatch(Command::Activate(Tool::VertexColor)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.vertex_color.color = RED;
    e.dispatch(Command::Preview(p.clone())).unwrap();
    pick(&mut e, "D");
    p.vertex_color.color = BLUE;
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Apply).unwrap();
    assert_eq!(points(&e, "C"), [(6, RED)]);
    assert_eq!(points(&e, "D"), [(6, BLUE)]);
}
