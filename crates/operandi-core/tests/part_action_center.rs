//! Part Action Center (beyond Modo, after Taz's PartActionCenter kit): each
//! part scales and turns about a spot on its own world box.
use glam::DVec3;
use operandi_core::*;

fn quad(v: [u32; 4], part: Option<&str>) -> Face {
    Face {
        vertices: v.to_vec(),
        uv: None,
        material: Default::default(),
        smooth: false,
        part: part.map(Into::into),
        material_label: None,
    }
}

/// Three upright unit quads in the XY plane: A at x 0..1 and B at x 1..2
/// share an edge (one island) but carry Part tags "a" and "b"; C stands
/// apart at x 3..4, lifted to y 2..3, tagged "a".
fn scene(part: PartCenter) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let p = |x: f64, y: f64| DVec3::new(x, y, 0.);
    let vertices = vec![
        p(0., 0.),
        p(1., 0.),
        p(2., 0.),
        p(0., 1.),
        p(1., 1.),
        p(2., 1.),
        p(3., 2.),
        p(4., 2.),
        p(4., 3.),
        p(3., 3.),
    ];
    let faces = vec![
        quad([0, 1, 4, 3], Some("a")),
        quad([1, 2, 5, 4], Some("b")),
        quad([6, 7, 8, 9], Some("a")),
    ];
    e.scene.active_mut().unwrap().mesh = Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
    .into();
    e.synchronize_identities().unwrap();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.scene.selection.faces = vec![0, 1, 2].into();
    e.dispatch(Command::ActionContext(ActionContext {
        center: CenterMode::Part(part),
        axis: AxisOrientation::World,
    }))
    .unwrap();
    e
}

fn scaled(part: PartCenter, factor: DVec3) -> (Vec<DVec3>, Vec<DVec3>) {
    let mut e = scene(part);
    let before = e.scene.active().unwrap().mesh.vertices.clone();
    e.dispatch(Command::Activate(Tool::Scale)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.delta = factor;
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    (before, e.scene.active().unwrap().mesh.vertices.clone())
}

fn close(a: DVec3, b: DVec3, what: &str) {
    assert!((a - b).length() < 1e-9, "{what}: {a:?} != {b:?}");
}

/// Bottom keeps each island standing on its own floor: scaling Y by 2 grows
/// each piece upward from its lowest point.
#[test]
fn bottom_scales_each_island_up_from_its_own_floor() {
    let part = PartCenter {
        position: PartBox::Bottom,
        source: PartSource::Island,
    };
    let (before, after) = scaled(part, DVec3::new(1., 2., 1.));
    for v in [0, 1, 2] {
        close(after[v], before[v], &format!("island 1 floor point {v}"));
    }
    for v in [3, 4, 5] {
        close(
            after[v],
            before[v] + DVec3::Y,
            &format!("island 1 top point {v}"),
        );
    }
    for v in [6, 7] {
        close(after[v], before[v], &format!("island 2 floor point {v}"));
    }
    for v in [8, 9] {
        assert!((after[v].y - 4.).abs() < 1e-9, "island 2 top point {v}");
    }
}

/// Center: each island about the middle of its own box (as Local's centre).
#[test]
fn center_scales_each_island_about_its_own_middle() {
    let part = PartCenter::default();
    let (before, after) = scaled(part, DVec3::splat(0.5));
    // Island 1's box is x 0..2, y 0..1: middle (1, 0.5).
    let c1 = DVec3::new(1., 0.5, 0.);
    for v in 0..6 {
        close(after[v], c1 + (before[v] - c1) * 0.5, &format!("point {v}"));
    }
    let c2 = DVec3::new(3.5, 2.5, 0.);
    for v in 6..10 {
        close(after[v], c2 + (before[v] - c2) * 0.5, &format!("point {v}"));
    }
}

/// Part Tag: A and C (tag "a") share one box though they don't touch; B
/// (tag "b") has its own. A point between A and B goes with its first
/// polygon, A.
#[test]
fn part_tags_group_polygons_across_gaps() {
    let part = PartCenter {
        position: PartBox::Left,
        source: PartSource::PartTag,
    };
    let (before, after) = scaled(part, DVec3::new(0.5, 1., 1.));
    // Tag "a": points 0, 1, 3, 4 (A) and 6..9 (C); box x 0..4, left x = 0.
    for v in [0, 1, 3, 4, 6, 7, 8, 9] {
        close(
            after[v],
            DVec3::new(before[v].x * 0.5, before[v].y, 0.),
            &format!("tag a point {v}"),
        );
    }
    // Tag "b": points 2 and 5 only (1 and 4 went with A); box x = 2..2.
    for v in [2, 5] {
        close(after[v], before[v], &format!("tag b point {v}"));
    }
}

/// All Selected: one box round everything; Top of x 0..4, y 0..3.
#[test]
fn all_selected_is_one_box() {
    let part = PartCenter {
        position: PartBox::Top,
        source: PartSource::AllSelected,
    };
    let (before, after) = scaled(part, DVec3::new(1., 0.5, 1.));
    for (v, &p) in before.iter().enumerate() {
        let want = DVec3::new(p.x, 3. + (p.y - 3.) * 0.5, 0.);
        close(after[v], want, &format!("point {v}"));
    }
}

/// Undo puts every point back; the Part choice stays the Action Center.
#[test]
fn undo_restores_and_the_choice_stays() {
    let part = PartCenter {
        position: PartBox::Bottom,
        source: PartSource::Island,
    };
    let mut e = scene(part);
    let before = e.scene.active().unwrap().mesh.vertices.clone();
    e.dispatch(Command::Activate(Tool::Scale)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.delta = DVec3::splat(3.);
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh.vertices, before);
    assert_eq!(e.action_context.center, CenterMode::Part(part));
    assert_eq!(e.action_context.center.label(), "Part");
}

#[test]
fn script_words_round_trip() {
    for b in PartBox::ALL {
        assert_eq!(PartBox::parse(b.script_name()), Some(b));
    }
    for s in PartSource::ALL {
        assert_eq!(PartSource::parse(s.script_name()), Some(s));
    }
    assert_eq!(PartSource::parse("nope"), None);
}
