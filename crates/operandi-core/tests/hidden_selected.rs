//! A hidden mesh shows, picks and edits while it is selected (#2764,
//! hidden_selected.rs): in Vertices, Edges, Polygons and Materials mode it
//! is drawn; in Items mode it stays hidden but edits still change it.
use glam::DVec3;
use operandi_core::item_common::{DisplayVisible, Isolated, ItemCommonEdit};
use operandi_core::polygon_tags::PolygonTagKind;
use operandi_core::*;
use std::collections::BTreeSet;

const COMPONENT_MODES: [Mode; 3] = [Mode::Vertex, Mode::Edge, Mode::Polygon];

/// Two cube meshes; the first is selected alone, in Items mode.
fn cubes() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    let ids = [0., 5.].map(|x| {
        e.dispatch(Command::NewMesh).unwrap();
        let item = e.scene.active_mut().unwrap();
        item.mesh = cube_geometry(DVec3::new(x, 0., 0.), DVec3::ONE)
            .unwrap()
            .into();
        item.id
    });
    e.dispatch(Command::SelectItem(Some(ids[0]))).unwrap();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    (e, ids[0], ids[1])
}

fn drawn(e: &Editor, id: u64) -> bool {
    e.scene.shown_in_view().has(e.scene.item(id).unwrap())
}
fn picked(e: &Editor, id: u64) -> bool {
    e.scene.shown_to_pick().has(e.scene.item(id).unwrap())
}
fn polygons(e: &Editor, id: u64) -> usize {
    e.scene.item(id).unwrap().mesh.faces.len()
}
fn mode(e: &mut Editor, mode: Mode) {
    e.dispatch(Command::Mode(mode)).unwrap();
}

#[test]
fn it_is_drawn_and_picked_in_component_modes_only() {
    let (mut e, a, b) = cubes();
    e.dispatch(Command::Visibility(a)).unwrap();
    assert!(!drawn(&e, a) && !picked(&e, a), "Items mode");
    for m in COMPONENT_MODES {
        mode(&mut e, m);
        assert!(drawn(&e, a) && picked(&e, a), "{m:?}");
        assert_eq!(e.scene.active_meshes(), [a]);
        mode(&mut e, Mode::Item);
        assert!(!drawn(&e, a), "back in Items mode");
    }
    // Its eye stays off, and renders and exports read the eye.
    mode(&mut e, Mode::Polygon);
    let item = e.scene.item(a).unwrap();
    assert!(!item.visible && !e.scene.shows(item));
    // Selecting another mesh hides it at once; selecting it shows it.
    e.dispatch(Command::SelectItem(Some(b))).unwrap();
    assert!(!drawn(&e, a) && !picked(&e, a));
    e.dispatch(Command::SelectItem(Some(a))).unwrap();
    assert!(drawn(&e, a));
    // With nothing selected, the last selected mesh doesn't hold it.
    e.dispatch(Command::SelectItem(None)).unwrap();
    assert!(!drawn(&e, a));
}

#[test]
fn every_way_of_hiding_it_follows_the_rule() {
    for visible in [DisplayVisible::No, DisplayVisible::NoHideChildren] {
        let (mut e, a, _) = cubes();
        e.scene
            .apply_item_common(&[a], &ItemCommonEdit::Visible(visible))
            .unwrap();
        assert!(!drawn(&e, a), "{visible:?}");
        mode(&mut e, Mode::Polygon);
        assert!(drawn(&e, a) && picked(&e, a), "{visible:?}");
    }
    // Through its parent's eye.
    let (mut e, a, b) = cubes();
    e.dispatch(Command::SetParent {
        item: a,
        parent: Some(b),
        keep_position: true,
    })
    .unwrap();
    let parent = e.scene.item_mut(b).unwrap();
    (parent.visible, parent.hides_children) = (false, true);
    assert!(!drawn(&e, a));
    mode(&mut e, Mode::Polygon);
    assert!(drawn(&e, a) && picked(&e, a));
    assert!(!drawn(&e, b), "the parent isn't selected");
}

#[test]
fn materials_mode_shows_it_and_the_other_tag_modes_do_not() {
    let (mut e, a, _) = cubes();
    e.dispatch(Command::Visibility(a)).unwrap();
    mode(&mut e, Mode::Polygon);
    for (kind, shows) in [
        (PolygonTagKind::Material, true),
        (PolygonTagKind::Part, false),
    ] {
        e.scene.selection.tag = Some(TagSelection {
            kind,
            regions: Vec::new(),
        });
        assert_eq!(drawn(&e, a), shows, "{kind:?}");
        assert_eq!(picked(&e, a), shows, "{kind:?}");
    }
}

#[test]
fn center_and_pivot_modes_keep_what_the_mode_before_showed() {
    for frame_mode in [Mode::Center, Mode::Pivot] {
        let (mut e, a, _) = cubes();
        e.dispatch(Command::Visibility(a)).unwrap();
        mode(&mut e, frame_mode);
        assert!(!drawn(&e, a), "from Items mode");
        mode(&mut e, Mode::Polygon);
        mode(&mut e, frame_mode);
        assert!(drawn(&e, a), "from Polygons mode");
    }
}

#[test]
fn it_is_edited_like_a_visible_mesh_and_undo_restores_it() {
    for m in [Mode::Polygon, Mode::Item] {
        let (mut e, a, b) = cubes();
        e.dispatch(Command::Visibility(a)).unwrap();
        mode(&mut e, m);
        let before = e.scene.item(a).unwrap().mesh.clone();
        e.dispatch(Command::Triangulate(Default::default()))
            .unwrap();
        assert_eq!((polygons(&e, a), polygons(&e, b)), (12, 6), "{m:?}");
        assert!(!e.scene.item(a).unwrap().visible, "{m:?}");
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(e.scene.item(a).unwrap().mesh, before, "{m:?}");
    }
    // Not selected, it is left alone.
    let (mut e, a, b) = cubes();
    e.dispatch(Command::Visibility(a)).unwrap();
    e.dispatch(Command::SelectItem(Some(b))).unwrap();
    e.dispatch(Command::Triangulate(Default::default()))
        .unwrap();
    assert_eq!((polygons(&e, a), polygons(&e, b)), (6, 12));
}

#[test]
fn items_mode_edits_every_selected_mesh_hidden_or_not() {
    let (mut e, a, b) = cubes();
    e.dispatch(Command::Visibility(a)).unwrap();
    e.dispatch(Command::SelectItems(vec![b, a])).unwrap();
    e.dispatch(Command::SubdividePolygons {
        options: Default::default(),
        times: 1,
    })
    .unwrap();
    assert_eq!((polygons(&e, a), polygons(&e, b)), (24, 24));
}

#[test]
fn solo_draws_it_but_it_cannot_be_picked() {
    let (mut e, a, b) = cubes();
    e.scene.isolated = Isolated::new(Some(&BTreeSet::from([b])));
    assert!(!drawn(&e, a), "Items mode");
    mode(&mut e, Mode::Polygon);
    assert!(drawn(&e, a) && !picked(&e, a));
    e.dispatch(Command::Triangulate(Default::default()))
        .unwrap();
    assert_eq!(polygons(&e, a), 12, "still edited");
}

/// Adds a cube or a triangle to the active mesh, one way each.
type Add = fn(&mut Editor) -> Result<()>;
fn unit_cube(e: &mut Editor) -> Result<()> {
    e.dispatch(Command::InsertUnit {
        tool: Tool::Box,
        destination: UnitDestination::ExistingMesh,
    })
}
fn cube_tool(e: &mut Editor) -> Result<()> {
    e.dispatch(Command::Activate(Tool::Box))?;
    let drawn = Parameters {
        size: DVec3::splat(2.),
        ..e.session.live.as_ref().unwrap().params.clone()
    };
    e.dispatch(Command::Preview(drawn))?;
    e.dispatch(Command::Drop)
}
fn pen(e: &mut Editor) -> Result<()> {
    e.dispatch(Command::PenStart)?;
    for p in [DVec3::ZERO, DVec3::X, DVec3::Z] {
        e.dispatch(Command::PenCapture(p))?;
    }
    e.dispatch(Command::Drop)
}

#[test]
fn the_cube_unit_cube_and_pen_add_to_it() {
    // Pen needs Polygons mode for any mesh.
    let cases: [(Add, usize, &[Mode]); 3] = [
        (unit_cube, 6, &[Mode::Item, Mode::Polygon]),
        (cube_tool, 6, &[Mode::Item, Mode::Polygon]),
        (pen, 1, &[Mode::Polygon]),
    ];
    for (add, made, modes) in cases {
        for (&m, solo) in modes.iter().flat_map(|m| [(m, false), (m, true)]) {
            let (mut e, a, b) = cubes();
            if solo {
                e.scene.isolated = Isolated::new(Some(&BTreeSet::from([b])));
            } else {
                e.dispatch(Command::Visibility(a)).unwrap();
            }
            mode(&mut e, m);
            let items = e.scene.items.len();
            let before = e.scene.item(a).unwrap().mesh.clone();
            add(&mut e).unwrap();
            assert_eq!((polygons(&e, a), polygons(&e, b)), (6 + made, 6), "{m:?}");
            assert_eq!(e.scene.items.len(), items, "no new mesh");
            assert_eq!(e.scene.selection.item, Some(a));
            assert_eq!(e.scene.item(a).unwrap().visible, solo, "its eye stays");
            assert_eq!(drawn(&e, a), m == Mode::Polygon, "{m:?}");
            e.dispatch(Command::Undo).unwrap();
            assert_eq!(e.scene.item(a).unwrap().mesh, before);
        }
    }
}

#[test]
fn what_was_not_measured_still_refuses_new_shapes() {
    let refuses = |mut e: Editor, add: Add| {
        let before = e.scene.clone();
        assert!(add(&mut e).is_err());
        assert_eq!(e.scene, before);
    };
    for m in [Mode::Vertex, Mode::Edge] {
        let (mut e, a, _) = cubes();
        e.dispatch(Command::Visibility(a)).unwrap();
        mode(&mut e, m);
        refuses(e.clone(), unit_cube);
        refuses(e, cube_tool);
    }
    // Several selected meshes.
    let (mut e, a, b) = cubes();
    e.dispatch(Command::Visibility(a)).unwrap();
    e.dispatch(Command::SelectItems(vec![a, b])).unwrap();
    refuses(e, unit_cube);
    // Hidden through its parent.
    let (mut e, a, b) = cubes();
    e.scene.item_mut(a).unwrap().parent = Some(b);
    let parent = e.scene.item_mut(b).unwrap();
    (parent.visible, parent.hides_children) = (false, true);
    refuses(e.clone(), unit_cube);
    mode(&mut e, Mode::Polygon);
    refuses(e, pen);
    // The other shapes.
    let (mut e, a, _) = cubes();
    e.dispatch(Command::Visibility(a)).unwrap();
    refuses(e, |e| e.dispatch(Command::Activate(Tool::Sphere)));
}
