//! The Vertex Maps panel (#147): the list by kind, selecting, renaming
//! and deleting maps, and closed groups.
use crate::tests::{draw, pointer};
use crate::tree_list::{ClickHow, DropAt, TreeEvent};
use crate::vertex_maps_ui::{Entry, VertexMapsPanel, entries};
use crate::*;
use operandi_core::statistics::MapKind;
use operandi_core::uv_maps::{UvMapEdit, current_map};
use std::collections::BTreeSet;

const SIZE: Vec2 = vec2(1440., 1000.);

/// A cube with two weight maps (Mask, Bend) and two UV maps (Iris and
/// the cube's own), the Vertex Maps panel in front of the upper group.
fn app(ctx: &Context) -> Operandi {
    theme::install(ctx);
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    let i = a
        .editor
        .scene
        .item_index(a.editor.scene.selection.item.unwrap())
        .unwrap();
    a.editor.scene.items[i].mesh = operandi_core::cube_geometry(DVec3::ZERO, DVec3::ONE)
        .unwrap()
        .into();
    for name in ["Mask", "Bend"] {
        a.run(Command::NewWeightMap {
            name: name.into(),
            value: Some(0.5),
        });
    }
    a.run(Command::UvMap(UvMapEdit::New(Some("Iris".into()))));
    a.upper_frame.add(panel_registry::PanelKind::VertexMaps);
    a
}

fn mesh(a: &Operandi) -> &operandi_core::Mesh {
    &a.editor.scene.active().unwrap().mesh
}

fn list(a: &Operandi) -> Vec<Entry> {
    entries(&a.listed_meshes(), &a.vertex_maps.closed)
}

fn key_of(a: &Operandi, entry: &Entry) -> usize {
    list(a).iter().position(|e| e == entry).unwrap()
}

#[test]
fn lists_maps_by_kind_in_name_order_and_closed_groups_hide_theirs() {
    let ctx = Context::default();
    let a = app(&ctx);
    let all = list(&a);
    let weights: Vec<&Entry> = all
        .iter()
        .skip_while(|e| **e != Entry::Group(MapKind::Weight))
        .skip(1)
        .take_while(|e| matches!(e, Entry::Map(MapKind::Weight, _)))
        .collect();
    assert_eq!(
        weights,
        [
            &Entry::Map(MapKind::Weight, "Bend".into()),
            &Entry::Map(MapKind::Weight, "Mask".into())
        ]
    );
    assert!(all.contains(&Entry::Group(MapKind::Uv)));
    assert!(all.contains(&Entry::Map(MapKind::Uv, "Iris".into())));
    // Weight comes before UV (MapKind::ALL). A kind New Map… makes has its
    // group, with only the "(new map)" row, while empty (VML-03b).
    let at = |e: Entry| all.iter().position(|x| *x == e).unwrap();
    assert!(at(Entry::Group(MapKind::Weight)) < at(Entry::Group(MapKind::Uv)));
    let morph = at(Entry::Group(MapKind::Morph));
    assert_eq!(all[morph + 1], Entry::New(MapKind::Morph));
    assert!(!all.contains(&Entry::Group(MapKind::Normal)));
    let closed = BTreeSet::from([MapKind::Weight]);
    let shut = entries(&[mesh(&a)], &closed);
    assert!(shut.contains(&Entry::Group(MapKind::Weight)));
    assert!(
        !shut
            .iter()
            .any(|e| matches!(e, Entry::Map(MapKind::Weight, _)))
    );
    assert!(!shut.contains(&Entry::New(MapKind::Weight)));
    assert!(entries(&[], &BTreeSet::new()).is_empty());
}

#[test]
fn a_click_selects_the_weight_map_or_the_uv_map() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    let bend = key_of(&a, &Entry::Map(MapKind::Weight, "Bend".into()));
    let at = a
        .vertex_maps
        .tree
        .rects
        .iter()
        .find(|(k, _)| *k == bend)
        .expect("the Bend row is drawn")
        .1
        .center();
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![
            pointer(at, true, Modifiers::NONE),
            pointer(at, false, Modifiers::NONE),
        ],
    );
    assert_eq!(
        a.editor.selected_weight_map.as_deref(),
        Some("Bend"),
        "{}",
        a.status
    );
    // A UV map becomes the current UV map.
    let list = list(&a);
    let iris = key_of(&a, &Entry::Map(MapKind::Uv, "Iris".into()));
    let mut panel = std::mem::take(&mut a.vertex_maps);
    a.vertex_maps_event(
        &mut panel,
        &list,
        TreeEvent::Click {
            key: iris,
            how: ClickHow::Only,
        },
    );
    a.vertex_maps = panel;
    assert_eq!(current_map(mesh(&a)).as_deref(), Some("Iris"));
    // VML-10: the weight map's pick stays.
    let picked = [(MapKind::Weight, "Bend"), (MapKind::Uv, "Iris")];
    assert_eq!(a.vertex_maps.picked, picked.map(|(k, n)| (k, n.to_owned())));
}

#[test]
fn rename_and_delete_run_the_statistics_commands_one_undo_step_each() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    let list = list(&a);
    let mask = key_of(&a, &Entry::Map(MapKind::Weight, "Mask".into()));
    let steps = a.editor.history.undo.len();
    let mut panel = VertexMapsPanel::default();
    a.vertex_maps_event(
        &mut panel,
        &list,
        TreeEvent::Rename {
            key: mask,
            name: "Falloff".into(),
        },
    );
    let names = operandi_core::statistics::map_names(mesh(&a));
    assert!(
        names.contains(&(MapKind::Weight, "Falloff".into())),
        "{}",
        a.status
    );
    assert!(!names.contains(&(MapKind::Weight, "Mask".into())));
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    a.execute("operandi.statistics.delete row:{vertices.map:weight:Falloff}");
    let names = operandi_core::statistics::map_names(mesh(&a));
    assert!(!names.iter().any(|(_, n)| n == "Falloff"), "{}", a.status);
    a.run(Command::Undo);
    a.run(Command::Undo);
    let names = operandi_core::statistics::map_names(mesh(&a));
    assert!(names.contains(&(MapKind::Weight, "Mask".into())));
}

#[test]
fn the_disclosure_closes_and_opens_a_kind() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    let list = list(&a);
    let group = key_of(&a, &Entry::Group(MapKind::Weight));
    let mut panel = VertexMapsPanel::default();
    let event = || TreeEvent::Disclosure {
        key: group,
        subtree: false,
    };
    a.vertex_maps_event(&mut panel, &list, event());
    assert!(panel.closed.contains(&MapKind::Weight));
    a.vertex_maps_event(&mut panel, &list, event());
    assert!(panel.closed.is_empty());
}

/// The weight maps as the list shows them.
fn weights(a: &Operandi) -> Vec<String> {
    list(a)
        .into_iter()
        .filter_map(|e| match e {
            Entry::Map(MapKind::Weight, n) => Some(n),
            _ => None,
        })
        .collect()
}

#[test]
fn dragging_a_map_within_its_group_reorders_it_one_undo_step() {
    // VMO-04 / UIC-143.
    let ctx = Context::default();
    let mut a = app(&ctx);
    assert_eq!(weights(&a), ["Bend", "Mask"]);
    let list = list(&a);
    let mask = key_of(&a, &Entry::Map(MapKind::Weight, "Mask".into()));
    let bend = key_of(&a, &Entry::Map(MapKind::Weight, "Bend".into()));
    let steps = a.editor.history.undo.len();
    let mut panel = VertexMapsPanel::default();
    let drop = |at| TreeEvent::Drop {
        keys: vec![mask],
        at,
        alt: false,
    };
    a.vertex_maps_event(&mut panel, &list, drop(DropAt::Before(bend)));
    assert_eq!(weights(&a), ["Mask", "Bend"], "{}", a.status);
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    a.run(Command::Undo);
    assert_eq!(weights(&a), ["Bend", "Mask"]);
    // Onto a map of another kind, or the group row: nothing moves.
    let iris = key_of(&a, &Entry::Map(MapKind::Uv, "Iris".into()));
    let group = key_of(&a, &Entry::Group(MapKind::Weight));
    a.vertex_maps_event(&mut panel, &list, drop(DropAt::Before(iris)));
    a.vertex_maps_event(&mut panel, &list, drop(DropAt::On(group)));
    assert_eq!(weights(&a), ["Bend", "Mask"]);
    assert_eq!(a.editor.history.undo.len(), steps, "no new undo step");
}

#[test]
fn ctrl_click_unselects_the_selected_weight_map() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    let list = list(&a);
    let key = key_of(&a, &Entry::Map(MapKind::Weight, "Bend".into()));
    assert_eq!(a.editor.selected_weight_map.as_deref(), Some("Bend"));
    let mut panel = VertexMapsPanel::default();
    let click = || TreeEvent::Click {
        key,
        how: ClickHow::Toggle,
    };
    a.vertex_maps_event(&mut panel, &list, click());
    assert_eq!(a.editor.selected_weight_map, None);
    a.vertex_maps_event(&mut panel, &list, click());
    assert_eq!(a.editor.selected_weight_map.as_deref(), Some("Bend"));
}

#[test]
fn drop_places_count_the_moved_map_out_first() {
    use crate::vertex_maps_ui::drop_place;
    let list = vec![
        Entry::Group(MapKind::Uv),
        Entry::Map(MapKind::Uv, "A".into()),
        Entry::Map(MapKind::Uv, "B".into()),
        Entry::Map(MapKind::Uv, "C".into()),
    ];
    let to = |key, at| drop_place(&list, key, &at).map(|(_, _, i)| i);
    // A after C: last. C before A: first. Next to itself: no move.
    assert_eq!(to(1, DropAt::After(3)), Some(2));
    assert_eq!(to(3, DropAt::Before(1)), Some(0));
    assert_eq!(to(1, DropAt::Before(2)), None);
    assert_eq!(to(2, DropAt::After(1)), None);
    assert_eq!(to(1, DropAt::End), None);
}

/// Clicks the map `name` of `kind` in the list.
fn click(a: &mut Operandi, kind: MapKind, name: &str, how: ClickHow) {
    let list = list(a);
    let key = key_of(a, &Entry::Map(kind, name.into()));
    let mut panel = std::mem::take(&mut a.vertex_maps);
    a.vertex_maps_event(&mut panel, &list, TreeEvent::Click { key, how });
    a.vertex_maps = panel;
}

/// VML-11, VML-14: Ctrl-click adds a weight map to the pick, the first one
/// stays the one edited, and Ctrl-click takes a map out again.
#[test]
fn several_weight_maps_keep_the_first_picked_as_the_selected_one() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    let selected = |a: &Operandi| a.editor.selected_weight_map.clone();
    click(&mut a, MapKind::Weight, "Bend", ClickHow::Only);
    click(&mut a, MapKind::Weight, "Mask", ClickHow::Toggle);
    assert_eq!(selected(&a).as_deref(), Some("Bend"));
    assert_eq!(a.vertex_maps.picked.len(), 2);
    click(&mut a, MapKind::Weight, "Bend", ClickHow::Toggle);
    assert_eq!(selected(&a).as_deref(), Some("Mask"));
    click(&mut a, MapKind::Weight, "Mask", ClickHow::Toggle);
    assert_eq!(selected(&a), None);
    // Selecting a map outside the list leaves only that one lit.
    click(&mut a, MapKind::Weight, "Bend", ClickHow::Only);
    click(&mut a, MapKind::Weight, "Mask", ClickHow::Toggle);
    a.run(Command::SelectWeightMap(Some("Mask".into())));
    draw(&mut a, &ctx, SIZE, vec![]);
    let weights = |a: &Operandi| {
        let picked = a.vertex_maps.picked.iter();
        picked.filter(|p| p.0 == MapKind::Weight).count()
    };
    assert_eq!(weights(&a), 0);
}

/// VML-01: a second selected mesh's maps join the list; a shared name
/// shows once.
#[test]
fn lists_the_maps_of_every_selected_mesh() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    let first = a.editor.scene.selection.item.unwrap();
    a.run(Command::NewMesh);
    for name in ["Mask", "Extra"] {
        a.run(Command::NewWeightMap {
            name: name.into(),
            value: None,
        });
    }
    assert_eq!(weights(&a), ["Extra", "Mask"]);
    let second = a.editor.scene.selection.item.unwrap();
    a.editor.scene.selection.item = Some(first);
    a.editor.scene.selection.also = vec![second].into();
    assert_eq!(weights(&a), ["Bend", "Mask", "Extra"]);
    draw(&mut a, &ctx, SIZE, vec![]);
}

/// VML-03: a click on "(new map)" opens New Map… with that kind chosen.
#[test]
fn a_new_map_row_opens_the_form_on_its_kind() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    let row = key_of(&a, &Entry::New(MapKind::Color));
    let rects = a.vertex_maps.tree.rects.iter();
    let at = rects.clone().find(|(k, _)| *k == row).unwrap().1.center();
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    let events = [true, false].map(|down| pointer(at, down, Modifiers::NONE));
    draw(&mut a, &ctx, SIZE, events.to_vec());
    let form = a.vertex_maps.new_form.unwrap();
    assert!(egui::Popup::is_id_open(&ctx, form));
    assert_eq!(a.vertex_maps.drafts.name, "Color");
    // It stays open: the click that opened it isn't a click outside.
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(egui::Popup::is_id_open(&ctx, form));
}

/// RVM-02: Create Tangent Basis acts on the picked UV maps, or on the row
/// right-clicked when that one isn't picked.
#[test]
fn tangent_basis_takes_the_picked_uv_maps() {
    let picked = ["A".to_owned(), "B".to_owned()];
    let run = |name| crate::vertex_maps_ui::tangent_basis_uvs(&picked, name);
    assert_eq!(run("B"), picked);
    assert_eq!(run("C"), ["C"]);
    let ctx = Context::default();
    let mut a = app(&ctx);
    a.run(Command::CreateTangentBasis {
        uvs: vec!["Iris".into()],
    });
    let list = entries(&[mesh(&a)], &BTreeSet::new());
    assert!(list.contains(&Entry::Map(MapKind::Other, "Iris".into())));
}

/// MRF-10a/MRF-11: the Morph group's "(new map)" row starts a relative
/// morph called "Morph"; an absolute one is filled unless Init Value is off.
#[test]
fn a_new_absolute_morph_follows_init_value() {
    use crate::items::vertex_map_forms::NewMapType;
    use operandi_core::morph_maps::MorphKind;
    let ctx = Context::default();
    let mut a = app(&ctx);
    a.vertex_maps.drafts.start(MapKind::Morph);
    assert_eq!(
        a.vertex_maps.drafts.kind,
        NewMapType::Morph(MorphKind::Relative)
    );
    assert_eq!(a.vertex_maps.drafts.name, "Morph");
    let points = mesh(&a).vertices.len();
    a.vertex_maps.drafts.kind = NewMapType::Morph(MorphKind::Absolute);
    for (init, name, filled) in [(true, "Full", points), (false, "Empty", 0)] {
        a.vertex_maps.drafts.name = name.into();
        a.vertex_maps.drafts.morph_init = init;
        let command = a.vertex_maps.drafts.new_map_command();
        assert!(a.run_ok(command));
        let maps = &mesh(&a).attributes;
        assert_eq!(maps.relative_morphs[name].len(), filled);
        assert!(maps.absolute_morphs.contains(name));
    }
}
