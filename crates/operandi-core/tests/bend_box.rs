//! DForm (bend_box.rs, deform_box.rs): fits its box, bends, and behaves
//! like the other Deform tools round Cancel, undo, falloffs, Symmetry and
//! several meshes.
use glam::DVec3;
use operandi_core::*;

/// A 1 x 4 x 1 m column standing on the ground, in Polygon mode.
fn column() -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::Y * 2., DVec3::new(1., 4., 1.), 0)
        .unwrap()
        .into();
    e.scene.selection.mode = Mode::Polygon;
    e.history.undo.clear();
    e
}
fn start(e: &mut Editor) -> BendBoxOptions {
    e.dispatch(Command::Activate(Tool::BendBox)).unwrap();
    options(e)
}
fn options(e: &Editor) -> BendBoxOptions {
    e.session.live.as_ref().unwrap().params.bend_box.clone()
}
fn set(e: &mut Editor, change: impl FnOnce(&mut BendBoxOptions)) {
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    change(&mut p.bend_box);
    e.dispatch(Command::Preview(p)).unwrap();
}
fn vertices(e: &Editor) -> Vec<DVec3> {
    e.scene.active().unwrap().mesh.vertices.clone()
}
fn near(a: DVec3, b: DVec3) {
    assert!((a - b).length() < 1e-9, "{a} is not {b}");
}

#[test]
fn starts_live_with_the_box_round_the_mesh() {
    let mut e = column();
    let before = vertices(&e);
    let o = start(&mut e);
    assert_eq!(e.armed_tool(), None, "no click needed (UIC-77)");
    near(o.area.center, DVec3::Y * 2.);
    near(o.area.size, DVec3::new(1., 4., 1.));
    assert_eq!((o.area.axis, o.strength), (1, 0.));
    assert_eq!(vertices(&e), before);
}

#[test]
fn the_box_follows_the_selection_and_fit_brings_it_back() {
    let mut e = column();
    let top = {
        let mesh = &e.scene.active().unwrap().mesh;
        (0..mesh.vertices.len() as u32)
            .filter(|&v| mesh.vertices[v as usize].y > 3.)
            .collect::<Vec<_>>()
    };
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    e.scene.selection.vertices = top.into();
    let o = start(&mut e);
    near(o.area.center, DVec3::Y * 4.);
    near(o.area.size, DVec3::new(1., 0., 1.));
    set(&mut e, |o| {
        o.area.size.x = 7.;
        o.strength = 20.;
    });
    e.dispatch(Command::FitDeformBox).unwrap();
    assert_eq!(options(&e).area, o.area);
    assert_eq!(options(&e).strength, 20.);
}

#[test]
fn bends_cancels_and_undoes() {
    let mut e = column();
    let before = e.scene.clone();
    start(&mut e);
    set(&mut e, |o| o.strength = 90.);
    let bent = vertices(&e);
    // The bottom stays; the top lands on its side, toward X.
    for (was, now) in before.active().unwrap().mesh.vertices.iter().zip(&bent) {
        if was.y < 1. {
            near(*now, *was);
        } else {
            assert!(now.x > 2., "{now}");
        }
    }
    e.dispatch(Command::Cancel).unwrap();
    assert_eq!(e.scene, before);

    start(&mut e);
    set(&mut e, |o| o.strength = 90.);
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(vertices(&e), bent);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(vertices(&e), bent);
}

/// The next use starts from no bend, round the new target, with the
/// options as they were.
#[test]
fn remembers_the_options_but_not_the_amount_or_the_box() {
    let mut e = column();
    let fitted = start(&mut e).area;
    set(&mut e, |o| {
        o.mode = BendMode::Unlimited;
        o.origin = BendOrigin::CenterS;
        o.area.size.y = 9.;
        o.strength = 30.;
    });
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::Undo).unwrap();
    let o = start(&mut e);
    assert_eq!(
        (o.mode, o.origin),
        (BendMode::Unlimited, BendOrigin::CenterS)
    );
    assert_eq!((o.strength, o.area), (0., fitted));
}

#[test]
fn a_falloff_takes_its_share() {
    let mut e = column();
    let before = vertices(&e);
    start(&mut e);
    set(&mut e, |o| o.strength = 40.);
    let full = vertices(&e);
    e.dispatch(Command::Cancel).unwrap();
    e.dispatch(Command::SpatialFalloff(Some(Falloff::Linear(
        LinearFalloff {
            start: DVec3::ZERO,
            end: DVec3::Y * 8.,
            ..Default::default()
        },
    ))))
    .unwrap();
    start(&mut e);
    set(&mut e, |o| o.strength = 40.);
    for ((was, all), now) in before.iter().zip(&full).zip(vertices(&e)) {
        let (whole, part) = (was.distance(*all), was.distance(now));
        if was.y < 1. {
            near(now, *was);
        } else {
            assert!(part > 0.01 && part < whole - 0.01, "{part} of {whole}");
        }
    }
}

#[test]
fn symmetry_bends_the_other_side_as_a_mirror_image() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let mut mesh = Mesh::box_mesh(DVec3::new(2., 2., 0.), DVec3::new(1., 4., 1.), 0).unwrap();
    let other = Mesh::box_mesh(DVec3::new(-2., 2., 0.), DVec3::new(1., 4., 1.), 0).unwrap();
    let first = mesh.vertices.len() as u32;
    mesh.vertices.extend(other.vertices);
    for mut face in other.faces {
        face.vertices.iter_mut().for_each(|v| *v += first);
        mesh.faces.push(face);
    }
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.scene.selection.mode = Mode::Polygon;
    e.dispatch(Command::Symmetry(Symmetry::x())).unwrap();
    let o = start(&mut e);
    near(o.area.size, DVec3::new(1., 4., 1.));
    set(&mut e, |o| o.strength = 50.);
    let after = vertices(&e);
    assert!(after.iter().any(|p| (p.x.abs() - 2.).abs() > 0.6));
    for p in &after {
        let twin = DVec3::new(-p.x, p.y, p.z);
        assert!(after.iter().any(|q| q.distance(twin) < 1e-6), "{p}");
    }
}

#[test]
fn needs_points_to_bend() {
    let mut e = Editor::default();
    assert!(e.dispatch(Command::Activate(Tool::BendBox)).is_err());
    let mut e = column();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    let before = e.scene.clone();
    assert!(e.dispatch(Command::Activate(Tool::BendBox)).is_err());
    assert_eq!(e.scene, before);
    assert!(e.dispatch(Command::FitDeformBox).is_err());
}

/// The ordinary Bend is untouched: its own settings, its own start.
#[test]
fn the_old_bend_stays_as_it_was() {
    let mut e = column();
    start(&mut e);
    set(&mut e, |o| o.strength = 60.);
    e.dispatch(Command::Cancel).unwrap();
    e.dispatch(Command::Activate(Tool::Bend)).unwrap();
    let live = e.session.live.as_ref().unwrap();
    assert_eq!((live.tool, live.params.bend.angle), (Tool::Bend, 0.));
}

/// Only what is selected bends, in a box fitted to it, in every component
/// mode; the rest stays where it is and nothing comes apart.
#[test]
fn only_the_selected_points_edges_or_polygons_change() {
    for mode in [Mode::Vertex, Mode::Edge, Mode::Polygon] {
        let mut e = column();
        // Four stories of 1 m, so there is a middle to select.
        e.scene.active_mut().unwrap().mesh =
            Mesh::box_mesh(DVec3::Y * 2., DVec3::new(1., 4., 1.), 0)
                .map(|m| stories(&m, 4))
                .unwrap()
                .into();
        e.dispatch(Command::Mode(mode)).unwrap();
        let mesh = e.scene.active().unwrap().mesh.clone();
        let picked = |v: u32| mesh.vertices[v as usize].y > 1.5;
        let mut selection = e.scene.selection.clone();
        match mode {
            Mode::Vertex => {
                selection.vertices = (0..mesh.vertices.len() as u32)
                    .filter(|&v| picked(v))
                    .collect::<Vec<_>>()
                    .into();
            }
            Mode::Edge => {
                selection.edges = mesh
                    .edges()
                    .into_iter()
                    .filter(|&(a, b)| picked(a) && picked(b))
                    .collect();
            }
            _ => {
                selection.faces = (0..mesh.faces.len() as u32)
                    .filter(|&f| mesh.faces[f as usize].vertices.iter().all(|&v| picked(v)))
                    .collect::<Vec<_>>()
                    .into();
            }
        }
        e.scene.selection = selection;
        let before = e.scene.clone();
        let o = start(&mut e);
        near(o.area.center, DVec3::Y * 3.);
        near(o.area.size, DVec3::new(1., 2., 1.));
        set(&mut e, |o| {
            o.strength = 60.;
            o.rings.list[1].size = 0.5;
            o.rings.list[1].twist = 30.;
        });
        let now = e.scene.active().unwrap().mesh.clone();
        assert_eq!(now.faces.len(), mesh.faces.len(), "{mode:?}");
        for (v, (was, now)) in mesh.vertices.iter().zip(&now.vertices).enumerate() {
            // The box's bottom is the row the selection starts at.
            if was.y < 2.5 {
                near(*now, *was);
            } else {
                assert!(now.distance(*was) > 0.1, "{mode:?}: point {v} stayed");
            }
        }
        e.dispatch(Command::Cancel).unwrap();
        assert_eq!(e.scene, before, "{mode:?}");
    }
}

/// `mesh`, a box with four side polygons, cut into `count` stories.
fn stories(mesh: &Mesh, count: usize) -> Mesh {
    let corners = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)];
    let height = 4. / count as f64;
    let mut out = Mesh {
        vertices: Vec::new(),
        faces: Vec::new().into(),
        ..mesh.clone()
    };
    for story in 0..=count {
        for (x, z) in corners {
            out.vertices.push(DVec3::new(x, story as f64 * height, z));
        }
    }
    for story in 0..count as u32 {
        for side in 0..4 {
            let (a, b) = (story * 4 + side, story * 4 + (side + 1) % 4);
            let mut face = mesh.faces[0].clone();
            face.vertices = vec![a, a + 4, b + 4, b];
            out.faces.push(face);
        }
    }
    out
}

/// Rings survive Drop and Undo as part of the step, and the next use starts
/// with the two plain ones.
#[test]
fn rings_shape_undo_and_start_fresh() {
    let mut e = column();
    let before = vertices(&e);
    start(&mut e);
    set(&mut e, |o| {
        o.rings.blend = RingBlend::Straight;
        o.rings.list[1].size = 0.5;
        o.rings.add(0.5).unwrap();
        o.rings.picked_mut().size = 2.;
    });
    // The column has no points halfway up; its top is half as wide.
    for (was, now) in before.iter().zip(vertices(&e)) {
        let wide = if was.y < 1. { 1. } else { 0.5 };
        near(now, DVec3::new(was.x * wide, was.y, was.z * wide));
    }
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(vertices(&e), before);
    let o = start(&mut e);
    assert_eq!(o.rings.blend, RingBlend::Straight, "a setting stays");
    assert_eq!(o.rings.list, BendRings::default().list, "amounts don't");
    // A ring below 0 or out of order changes nothing.
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.bend_box.rings.list[0].size = -1.;
    assert!(e.dispatch(Command::Preview(p)).is_err());
    assert_eq!(vertices(&e), before);
}

/// Several pieces share one box, and a mesh lying on its side gets a box
/// along itself.
#[test]
fn pieces_share_a_box_and_a_lying_mesh_runs_along_itself() {
    let mut e = column();
    let mut mesh = Mesh::box_mesh(DVec3::new(-3., 0., 0.), DVec3::ONE, 0).unwrap();
    let other = Mesh::box_mesh(DVec3::new(3., 0.5, 0.), DVec3::ONE, 0).unwrap();
    let first = mesh.vertices.len() as u32;
    mesh.vertices.extend(other.vertices);
    mesh.faces.extend(other.faces.into_iter().map(|mut f| {
        f.vertices.iter_mut().for_each(|v| *v += first);
        f
    }));
    e.scene.active_mut().unwrap().mesh = mesh.into();
    let o = start(&mut e);
    assert_eq!(o.area.axis, 0);
    near(o.area.size, DVec3::new(7., 1.5, 1.));
    near(o.area.center, DVec3::new(0., 0.25, 0.));
    let before = vertices(&e);
    set(&mut e, |o| o.rings.list[1].size = 0.);
    // The far end closes on the box's middle line; the near end stays.
    for (was, now) in before.iter().zip(vertices(&e)) {
        if was.x > 3.4 {
            near(now, DVec3::new(was.x, 0.25, 0.));
        } else if was.x < -3.4 {
            near(now, *was);
        }
    }
}
