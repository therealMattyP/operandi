//! Select Non-Adjacent Vertices, as the Select menu's tool and as a Mesh
//! Stack selection row.
use crate::meshop_tidy_selops::grid;
use operandi_core::mesh_stack_editor::{OpRef, SelOpEdit};
use operandi_core::meshop_selection::{SelKind, SelOp, resolve};
use operandi_core::meshop_types::SelElement;
use operandi_core::non_adjacent_vertices::{NonAdjacentVertexOptions, select};
use operandi_core::select_tools::SelectRequest;
use operandi_core::{Command, Editor, Mesh, Mode, persistence};

fn options(number: u32, seed: u32) -> NonAdjacentVertexOptions {
    NonAdjacentVertexOptions {
        number,
        seed,
        ..Default::default()
    }
}

#[test]
fn no_two_picks_share_an_edge_and_nothing_more_fits() {
    let mesh = grid(12, 12);
    for seed in 0..8 {
        let picks = select(&mesh, options(1000, seed)).unwrap();
        let picked = |v: u32| picks.contains(&v);
        let mut near = vec![false; mesh.vertices.len()];
        for (a, b) in mesh.edges() {
            assert!(!(picked(a) && picked(b)), "seed {seed}: {a} and {b}");
            near[a as usize] |= picked(b);
            near[b as usize] |= picked(a);
        }
        for v in 0..mesh.vertices.len() as u32 {
            assert!(picked(v) || near[v as usize], "seed {seed}: {v} would fit");
        }
    }
}

#[test]
fn a_higher_number_keeps_the_picks_before_it() {
    let mesh = grid(12, 12);
    let all = select(&mesh, options(20, 3)).unwrap();
    assert_eq!(all.len(), 20);
    for n in 1..20 {
        let fewer = select(&mesh, options(n, 3)).unwrap();
        assert_eq!(fewer, all[..n as usize], "{n}");
    }
    assert_ne!(select(&mesh, options(20, 4)).unwrap(), all);
}

#[test]
fn percentage_counts_only_when_number_is_zero_and_stays_in_range() {
    // 100 points.
    let mesh = grid(9, 9);
    let share = |percentage| {
        let share = NonAdjacentVertexOptions {
            percentage,
            ..Default::default()
        };
        select(&mesh, share)
    };
    assert_eq!(share(10.).unwrap().len(), 10);
    assert!(share(0.).unwrap().is_empty());
    for bad in [-1., 100.5, f64::NAN] {
        assert!(share(bad).unwrap_err().contains("between 0 and 100"));
    }
    assert_eq!(select(&mesh, options(3, 0)).unwrap().len(), 3);
}

fn editor(mesh: Mesh) -> (Editor, u64) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let id = e.scene.items[0].id;
    e.scene.item_mut(id).unwrap().mesh = mesh.into();
    e.scene.select_item(Some(id));
    (e, id)
}

#[test]
fn the_tool_selects_in_one_undo_step_and_deselect_takes_the_same_picks_away() {
    let (mut e, _) = editor(grid(6, 6));
    e.scene.selection.mode = Mode::Item;
    let run = |e: &mut Editor, deselect| {
        let options = options(4, 1);
        let request = SelectRequest::NonAdjacentVertices { options, deselect };
        e.dispatch(Command::SelectTool(request)).unwrap();
    };
    let steps = e.history.undo.len();
    run(&mut e, false);
    assert_eq!(e.scene.selection.mode, Mode::Vertex);
    assert_eq!(e.scene.selection.vertices.len(), 4);
    assert_eq!(e.history.undo.len(), steps + 1);
    e.scene.selection.vertices = (0..49).collect::<Vec<u32>>().into();
    run(&mut e, true);
    assert_eq!(e.scene.selection.vertices.len(), 45);
}

#[test]
fn the_mesh_stack_row_picks_the_same_and_survives_saving() {
    let kind = SelKind::NonAdjacentVertices {
        number: 5,
        percent: 10.,
        seed: 9,
    };
    let mesh = grid(8, 8);
    let row = SelOp::new(kind.clone());
    let mut tool = select(&mesh, options(5, 9)).unwrap();
    tool.sort_unstable();
    let picked = resolve(std::slice::from_ref(&row), &mesh, SelElement::Point);
    assert_eq!(picked.unwrap().unwrap(), tool);
    // No edge or polygon has all its points picked.
    for element in [SelElement::Edge, SelElement::Polygon] {
        let none = resolve(std::slice::from_ref(&row), &mesh, element);
        assert!(none.unwrap().unwrap().is_empty());
    }

    let (mut e, id) = editor(mesh);
    e.dispatch(Command::MeshOpCreate("poly.bevel.item".into()))
        .unwrap();
    let stack = e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap();
    let op = OpRef {
        item: id,
        op: stack.ops.last().unwrap().id,
    };
    let edit = SelOpEdit::Add(row);
    e.dispatch(Command::MeshOpSelOp { op, edit }).unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back, e.scene);
    assert!(back.selection_items.items.iter().any(|i| i.kind == kind));
}
