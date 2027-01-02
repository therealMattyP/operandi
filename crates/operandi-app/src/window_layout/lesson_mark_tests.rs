//! A lesson's mark in the 3D view: each kind is where the thing is, handles
//! go by their tooltips' names, and a mark that isn't there says why.
use super::lesson_mark::{Mark, Spot};
use crate::tests::{box_app, draw};
use crate::*;
use operandi_core::LinearFalloff;

const SIZE: Vec2 = vec2(1440., 900.);

/// A drawn app with a box, its first polygon selected and `tool` open.
fn app(tool: &str) -> Operandi {
    let (mut a, ctx) = (box_app(), Context::default());
    theme::install(&ctx);
    a.camera.view = View::Perspective;
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = vec![0].into();
    a.execute(tool);
    let _ = draw(&mut a, &ctx, SIZE, vec![]);
    a
}

fn names(a: &Operandi) -> Vec<String> {
    let handles = a.named_handles(a.viewport_rect);
    handles.into_iter().map(|(name, _)| name).collect()
}

#[test]
fn polygons_edges_points_and_items_are_found_where_they_are() {
    let mut a = app("Drop");
    let r = a.viewport_rect;
    let item = a.editor.scene.active().unwrap();
    let (name, corners) = (item.name.clone(), item.mesh.faces[0].vertices.clone());
    let at = |a: &Operandi, point: u32| {
        let item = a.editor.scene.active().unwrap();
        let world = a.editor.scene.world_matrix(item.id).unwrap();
        let place = world.transform_point3(item.mesh.vertices[point as usize]);
        a.camera.project(place, r).unwrap().0
    };
    for _ in 0..2 {
        let Some(Spot::Outline(face)) = a.mark_spot(&Mark::Polygon(0), r) else {
            panic!("no polygon");
        };
        let wanted: Vec<Pos2> = corners.iter().map(|&p| at(&a, p)).collect();
        assert_eq!(face, wanted);
        let edge = a.mark_spot(&Mark::Edge([corners[1], corners[0]]), r);
        assert!(matches!(edge, Some(Spot::Outline(line)) if line == [wanted[1], wanted[0]]));
        let point = a.mark_spot(&Mark::Point(corners[2]), r);
        assert!(matches!(point, Some(Spot::Circle(p, _)) if p == wanted[2]));
        let item = a.mark_spot(&Mark::Item(name.clone()), r).unwrap().bounds();
        assert!(wanted.iter().all(|p| item.contains(*p)));
        // It follows the view and the mesh.
        a.camera.distance *= 1.3;
        a.editor.scene.active_mut().unwrap().mesh.vertices[corners[0] as usize].x += 0.1;
    }
    for (mark, why) in [
        (Mark::Polygon(99), "no polygon 99"),
        (Mark::Edge([0, 0]), "no edge from point 0 to point 0"),
        (Mark::Point(99), "no point 99"),
        (Mark::Item("Teapot".into()), "no item is called Teapot"),
    ] {
        assert!(a.mark_spot(&mark, r).is_none());
        let said = a.mark_unfit(&mark).unwrap();
        assert!(said.contains(why), "{said}");
    }
}

#[test]
fn a_tools_handles_go_by_their_tooltips() {
    for (tool, wanted) in [
        ("Bevel", &["Shift", "Inset"][..]),
        ("Move", &["Move X", "Move Y", "Move Z"]),
        ("Bend", &["Spine", "Angle"]),
        (
            "DForm",
            &[
                "Strength",
                "Size",
                "Bend Start",
                "Bend End",
                "Direction",
                "Twist",
            ],
        ),
    ] {
        let mut a = app(tool);
        let there = names(&a);
        for name in wanted {
            assert!(there.iter().any(|n| n == name), "{tool}: {name}: {there:?}");
            assert_eq!(a.mark_unfit(&Mark::Handle((*name).into())), None);
        }
        let why = a.mark_unfit(&Mark::Handle("Lever".into())).unwrap();
        assert!(
            why.contains("there are: ") && why.contains(wanted[0]),
            "{why}"
        );
    }
}

#[test]
fn of_two_handles_with_one_name_a_number_picks_the_lower() {
    let a = app("DForm");
    let r = a.viewport_rect;
    let at = |name: &str| {
        let spot = a.mark_spot(&Mark::Handle(name.into()), r);
        spot.map(|spot| spot.bounds().center())
    };
    let (first, second) = (at("Size").unwrap(), at("Size 2").unwrap());
    assert!(second.y > first.y, "{first} {second}");
    assert_eq!(at("size 1"), Some(first));
    assert_eq!(at("Size 9"), None);
}

#[test]
fn falloff_handles_have_names_too() {
    let mut a = app("Move");
    a.run(Command::SpatialFalloff(Some(Falloff::Linear(
        LinearFalloff::default(),
    ))));
    let there = names(&a);
    for name in ["Falloff Start", "Falloff End"] {
        assert!(there.iter().any(|n| n == name), "{name}: {there:?}");
    }
}
