//! Mesh Stack selection items and links (BEHAVIOR-MESHOP-SELECTIONS
//! MSS-01..22, meshop_selection_items.rs): selection ops are items of the
//! scene, linked into each op's Selection input with the row's own
//! Enable / Invert / Blend Mode.
use operandi_core::mesh_stack::{MeshOp, OpStatus};
use operandi_core::mesh_stack_editor::{IndexEdit, OpRef, SelOpEdit};
use operandi_core::meshop_selection::{Blend, SelKind, SelOp, resolve};
use operandi_core::meshop_selection_items::SelLink;
use operandi_core::meshop_types::SelElement;
use operandi_core::{Command, Editor, Mesh, persistence};
use serde_json::json;

const TRI: &str = "pmodel.triangulate.item";
/// Every edge of the cube, as a Select by Index.
const ALL_EDGES: &str = "0,1,2,3,4,5,6,7,8,9,10,11";

/// An editor with a mesh holding a Cube op (6 polygons).
fn cube_stack() -> (Editor, u64) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let id = e.scene.items.last().unwrap().id;
    add(&mut e, id, "prim.cube.item");
    (e, id)
}
fn add(e: &mut Editor, item: u64, type_id: &str) -> OpRef {
    e.scene.select_item(Some(item));
    e.dispatch(Command::MeshOpCreate(type_id.into())).unwrap();
    OpRef {
        item,
        op: e
            .scene
            .item(item)
            .unwrap()
            .mesh_stack
            .as_ref()
            .unwrap()
            .ops
            .last()
            .unwrap()
            .id,
    }
}
fn op(e: &Editor, r: OpRef) -> &MeshOp {
    let s = e.scene.item(r.item).unwrap().mesh_stack.as_ref().unwrap();
    &s.ops[s.index_of(r.op).unwrap()]
}
fn add_row(e: &mut Editor, r: OpRef, s: SelOp) {
    e.dispatch(Command::MeshOpSelOp {
        op: r,
        edit: SelOpEdit::Add(s),
    })
    .unwrap();
}
fn index(text: &str) -> SelOp {
    SelOp::new(SelKind::Index {
        index: text.into(),
        made_on: None,
    })
}
/// Triangulate on a cube: each picked quad becomes two triangles.
fn faces(e: &Editor, item: u64) -> usize {
    e.mesh_stack
        .current(&e.scene, e.scene.item(item).unwrap())
        .unwrap()
        .mesh
        .faces
        .len()
}
fn status(e: &Editor, item: u64, n: usize) -> OpStatus {
    e.mesh_stack
        .current(&e.scene, e.scene.item(item).unwrap())
        .unwrap()
        .statuses[n]
        .clone()
}
fn cube_mesh() -> Mesh {
    operandi_core::cube_geometry(glam::DVec3::ZERO, glam::DVec3::ONE).unwrap()
}

/// MSS-11: the 16-case blend grid on a 6-polygon cube. Bottom row picks
/// 0-2, top row 2-3; each Blend Mode with Invert off and on, on both rows.
#[test]
fn blend_grid_on_a_cube() {
    let m = cube_mesh();
    let all: Vec<u32> = (0..6).collect();
    let set = |v: &[u32]| v.to_vec();
    let not = |v: &[u32]| {
        all.iter()
            .copied()
            .filter(|f| !v.contains(f))
            .collect::<Vec<_>>()
    };
    for bottom_inv in [false, true] {
        let below = if bottom_inv {
            not(&[0, 1, 2])
        } else {
            set(&[0, 1, 2])
        };
        for top_inv in [false, true] {
            let mine = if top_inv { not(&[2, 3]) } else { set(&[2, 3]) };
            for blend in Blend::ALL {
                let want: Vec<u32> = all
                    .iter()
                    .copied()
                    .filter(|f| {
                        let (a, b) = (below.contains(f), mine.contains(f));
                        match blend {
                            Blend::Override => b,
                            Blend::Add => a || b,
                            Blend::Subtract => a && !b,
                            Blend::Multiply => a && b,
                        }
                    })
                    .collect();
                let rows = [
                    SelOp {
                        invert: bottom_inv,
                        blend: Blend::Override,
                        ..index("0-2")
                    },
                    SelOp {
                        invert: top_inv,
                        blend,
                        ..index("2-3")
                    },
                ];
                let got = resolve(&rows, &m, SelElement::Polygon).unwrap().unwrap();
                assert_eq!(got, want, "{blend:?}, invert {bottom_inv}/{top_inv}");
            }
        }
    }
}

/// MSS-15 beside MSS-13: a rule that matches nothing selects nothing (the
/// op leaves the mesh alone); an empty Select by Index is as if it weren't
/// there (the op works on the whole mesh).
#[test]
fn an_empty_rule_is_nothing_but_an_empty_index_is_everything() {
    let (mut e, id) = cube_stack();
    let tri = add(&mut e, id, TRI);
    assert_eq!(faces(&e, id), 12, "no rows: the whole mesh");
    add_row(
        &mut e,
        tri,
        SelOp::new(SelKind::PolygonTag {
            tag: 0,
            name: "Nobody".into(),
        }),
    );
    assert_eq!(faces(&e, id), 6, "a tag nobody has: nothing");
    assert!(crate::mesh_stack_tools::picks_nothing(&status(&e, id, 1)));
    e.dispatch(Command::MeshOpSelOp {
        op: tri,
        edit: SelOpEdit::Remove(0),
    })
    .unwrap();
    add_row(&mut e, tri, index(""));
    assert_eq!(
        faces(&e, id),
        12,
        "an empty Select by Index: the whole mesh"
    );
    // Every row off: the whole mesh too (MSS-12).
    e.dispatch(Command::MeshOpSelOp {
        op: tri,
        edit: SelOpEdit::Set(
            0,
            SelOp {
                enable: false,
                ..index("0")
            },
        ),
    })
    .unwrap();
    assert_eq!(faces(&e, id), 12);
}

/// MSS-01/02: a new row is an item of the scene, linked with the default
/// settings (MSS-10 v1.1: on, not inverted, Add).
#[test]
fn a_new_row_is_a_linked_item_with_its_own_settings() {
    let (mut e, id) = cube_stack();
    let tri = add(&mut e, id, TRI);
    add_row(&mut e, tri, index("0,1"));
    let link = op(&e, tri).selection[0].clone();
    assert_eq!(link.blend, Blend::Add);
    assert!(link.enable && !link.invert);
    let item = e.scene.selection_items.get(link.item).unwrap();
    assert_eq!(item.name, "Select by Index");
    assert_eq!(faces(&e, id), 8);
}

/// MSS-14/21: one shared item drives ops on two meshes, each with its own
/// Blend Mode and Invert; editing the item changes both.
#[test]
fn a_shared_item_drives_two_meshes_with_their_own_row_settings() {
    let (mut e, a) = cube_stack();
    let tri_a = add(&mut e, a, TRI);
    add_row(&mut e, tri_a, index("0-3"));
    e.scene.new_mesh().unwrap();
    let b = e.scene.items.last().unwrap().id;
    add(&mut e, b, "prim.cube.item");
    let tri_b = add(&mut e, b, TRI);
    let shared = op(&e, tri_a).selection[0].item;
    // Op B: everything but the shared item (Invert on its own row).
    {
        let s = e.scene.item_mut(b).unwrap().mesh_stack.as_mut().unwrap();
        let n = s.index_of(tri_b.op).unwrap();
        s.ops[n].selection.push(SelLink {
            invert: true,
            ..SelLink::new(shared)
        });
    }
    assert_eq!(faces(&e, a), 6 + 4);
    assert_eq!(faces(&e, b), 6 + 2);
    assert_eq!(e.scene.selection_item_users(shared).len(), 2);
    // Editing the item through op A reaches op B.
    e.dispatch(Command::MeshOpSelOp {
        op: tri_a,
        edit: SelOpEdit::Set(0, index("0")),
    })
    .unwrap();
    assert_eq!(faces(&e, a), 6 + 1);
    assert_eq!(faces(&e, b), 6 + 5);
    // Row settings stay on the row: A's row isn't inverted.
    assert!(!op(&e, tri_a).selection[0].invert);
    assert!(op(&e, tri_b).selection[0].invert);
    // Saved and reopened, both meshes still share it.
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back, e.scene);
    assert_eq!(back.selection_item_users(shared).len(), 2);
}

/// MSS-20/21: Existing in the Add browser links an item already in the
/// scene on top, with a new row's settings; one undo step takes it out.
#[test]
fn linking_an_existing_item_shares_it() {
    let (mut e, a) = cube_stack();
    let first = add(&mut e, a, TRI);
    add_row(&mut e, first, index("0-3"));
    let second = add(&mut e, a, TRI);
    let shared = op(&e, first).selection[0].item;
    e.dispatch(Command::MeshOpSelOp {
        op: second,
        edit: SelOpEdit::Link(shared),
    })
    .unwrap();
    let row = &op(&e, second).selection[0];
    assert_eq!(row.item, shared);
    assert_eq!(
        (row.enable, row.invert, row.blend),
        (true, false, Blend::Add)
    );
    assert_eq!(e.scene.selection_item_users(shared), [first, second]);
    assert_eq!(e.scene.selection_items.items.len(), 1, "no copy was made");
    e.dispatch(Command::Undo).unwrap();
    assert!(op(&e, second).selection.is_empty());
    // A gone item is refused.
    assert!(
        e.dispatch(Command::MeshOpSelOp {
            op: second,
            edit: SelOpEdit::Link(999),
        })
        .is_err()
    );
}

/// MSS-70: Convert From picks in another kind and hands the result over
/// in the op's kind; it belongs to the row, saves and undoes.
#[test]
fn convert_from_picks_in_another_kind() {
    let m = cube_mesh();
    let from = |s: SelOp, k: SelElement| SelOp {
        convert: Some(k),
        ..s
    };
    // MSS-110 (spec v1.2): going up needs all parts. Edge 0 alone is no
    // polygon; all twelve edges are all six.
    let got = resolve(
        &[from(index("0"), SelElement::Edge)],
        &m,
        SelElement::Polygon,
    )
    .unwrap()
    .unwrap();
    assert!(got.is_empty(), "one edge makes no polygon");
    let got = resolve(
        &[from(index(ALL_EDGES), SelElement::Edge)],
        &m,
        SelElement::Polygon,
    )
    .unwrap()
    .unwrap();
    assert_eq!(got.len(), 6);
    // Polygon 0 as points: its four corners.
    let got = resolve(
        &[from(index("0"), SelElement::Polygon)],
        &m,
        SelElement::Point,
    )
    .unwrap()
    .unwrap();
    assert_eq!(got.len(), 4);
    // Converting from the op's own kind changes nothing.
    let same = resolve(
        &[from(index("2"), SelElement::Polygon)],
        &m,
        SelElement::Polygon,
    );
    assert_eq!(same.unwrap().unwrap(), [2]);
    // Point 7 on its own covers no edge (an edge needs both its points).
    let got = resolve(&[from(index("7"), SelElement::Point)], &m, SelElement::Edge)
        .unwrap()
        .unwrap();
    assert!(got.is_empty(), "one point covers no edge");
    // On an op: the row's own setting, saved and undone.
    let (mut e, a) = cube_stack();
    let tri = add(&mut e, a, TRI);
    add_row(&mut e, tri, index("0"));
    assert_eq!(faces(&e, a), 6 + 1);
    e.dispatch(Command::MeshOpSelOp {
        op: tri,
        edit: SelOpEdit::Set(0, from(index(ALL_EDGES), SelElement::Edge)),
    })
    .unwrap();
    assert_eq!(op(&e, tri).selection[0].convert, Some(SelElement::Edge));
    assert_eq!(faces(&e, a), 6 * 2);
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back, e.scene);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(op(&e, tri).selection[0].convert, None);
    assert_eq!(faces(&e, a), 6 + 1);
}

/// MSS-22: removing a row keeps its item; deleting the op deletes the
/// items nothing else uses, and keeps the shared ones.
#[test]
fn deleting_an_op_or_mesh_cleans_up_its_unshared_items() {
    let (mut e, a) = cube_stack();
    let tri = add(&mut e, a, TRI);
    add_row(&mut e, tri, index("0"));
    add_row(&mut e, tri, index("1"));
    let (first, second) = (op(&e, tri).selection[0].item, op(&e, tri).selection[1].item);
    e.dispatch(Command::MeshOpSelOp {
        op: tri,
        edit: SelOpEdit::Remove(1),
    })
    .unwrap();
    assert!(
        e.scene.selection_items.get(second).is_some(),
        "only the link goes"
    );
    // Share the first with another mesh, then delete op A.
    e.scene.new_mesh().unwrap();
    let b = e.scene.items.last().unwrap().id;
    add(&mut e, b, "prim.cube.item");
    let tri_b = add(&mut e, b, TRI);
    {
        let s = e.scene.item_mut(b).unwrap().mesh_stack.as_mut().unwrap();
        let n = s.index_of(tri_b.op).unwrap();
        s.ops[n].selection.push(SelLink::new(first));
    }
    add_row(&mut e, tri, index("2"));
    let own = op(&e, tri).selection[1].item;
    e.dispatch(Command::MeshOpDelete(vec![tri])).unwrap();
    assert!(
        e.scene.selection_items.get(first).is_some(),
        "still used by B"
    );
    assert!(
        e.scene.selection_items.get(own).is_none(),
        "used only by the deleted op"
    );
    // Undo brings the op and its item back.
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.selection_items.get(own).is_some());
    e.dispatch(Command::Redo).unwrap();
    // Deleting mesh B deletes the item it was the last user of.
    e.scene.select_item(Some(b));
    e.dispatch(Command::DeleteItem).unwrap();
    assert!(e.scene.selection_items.get(first).is_none());
}

/// A copied mesh gets its own selection items, so editing the copy's
/// selection doesn't change the original (Operandi's own).
#[test]
fn a_duplicated_mesh_gets_its_own_selection_items() {
    let (mut e, a) = cube_stack();
    let tri = add(&mut e, a, TRI);
    add_row(&mut e, tri, index("0-2"));
    e.scene.select_item(Some(a));
    e.dispatch(Command::DuplicateItem).unwrap();
    let b = e.scene.items.iter().map(|i| i.id).max().unwrap();
    assert_ne!(a, b);
    let item_a = op(&e, tri).selection[0].item;
    let tri_b = OpRef {
        item: b,
        op: tri.op,
    };
    let item_b = op(&e, tri_b).selection[0].item;
    assert_ne!(item_a, item_b);
    e.dispatch(Command::MeshOpSelOp {
        op: tri_b,
        edit: SelOpEdit::Set(0, index("0")),
    })
    .unwrap();
    assert_eq!(faces(&e, a), 6 + 3);
    assert_eq!(faces(&e, b), 6 + 1);
}

/// The Select by Index buttons (MSS-43) edit the bottom-most Select by
/// Index row, making one when there is none; Clear empties it.
#[test]
fn index_buttons_edit_the_select_by_index_item() {
    let (mut e, id) = cube_stack();
    let tri = add(&mut e, id, TRI);
    // Picking needs the Base Mesh's polygons; a cube Base Mesh stands in.
    e.scene.item_mut(id).unwrap().mesh = cube_mesh().into();
    e.dispatch(Command::MeshOpEditBase { item: id, on: true })
        .unwrap();
    e.scene.selection.mode = operandi_core::Mode::Polygon;
    e.scene.selection.item = Some(id);
    e.scene.selection.faces = vec![4].into();
    e.dispatch(Command::MeshOpIndex {
        op: tri,
        edit: IndexEdit::Set,
    })
    .unwrap();
    assert_eq!(
        op(&e, tri).index_numbers(&e.scene.selection_items),
        Some(vec![4])
    );
    let item = op(&e, tri).selection[0].item;
    e.dispatch(Command::MeshOpIndex {
        op: tri,
        edit: IndexEdit::Clear,
    })
    .unwrap();
    assert_eq!(
        op(&e, tri).selection[0].item,
        item,
        "the same item, emptied"
    );
    assert_eq!(
        op(&e, tri).index_numbers(&e.scene.selection_items),
        Some(vec![])
    );
}

/// Old scenes: an op's own Select by Index and selection ops become items
/// linked in the same order, with their settings moved onto the links.
#[test]
fn an_old_scene_opens_with_its_selections_as_items() {
    let (mut e, id) = cube_stack();
    add(&mut e, id, TRI);
    let mut doc: serde_json::Value =
        serde_json::from_slice(&persistence::encode(&e.scene).unwrap()).unwrap();
    doc["version"] = json!(70);
    let items = doc["scene"]["items"].as_array_mut().unwrap();
    let mesh = items.iter_mut().find(|i| i["id"] == json!(id)).unwrap();
    let ops = mesh["mesh_ops"]["ops"].as_array_mut().unwrap();
    let tri = ops.last_mut().unwrap();
    tri["select_by_index"] = json!("0-3");
    tri["select_by_index_count"] = json!(6);
    tri["selops"] = json!([{
        "enable": true, "invert": true, "blendmode": "multiply",
        "type": "index.selop.item", "index": "1-2"
    }]);
    let old = serde_json::to_vec(&doc).unwrap();
    let back = persistence::decode(&old).unwrap();
    let op = back
        .items
        .iter()
        .find(|i| i.id == id)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap()
        .ops[1]
        .clone();
    assert_eq!(op.selection.len(), 2);
    assert!(op.selection.iter().all(|l| l.legacy.is_none()));
    assert_eq!(back.selection_items.items.len(), 2);
    let rows: Vec<SelOp> = op
        .selection_rows(&back.selection_items)
        .into_iter()
        .flatten()
        .collect();
    assert_eq!(
        rows[0].kind,
        SelKind::Index {
            index: "0-3".into(),
            made_on: Some(6)
        }
    );
    assert!(rows[1].invert && rows[1].blend == Blend::Multiply);
    // 0-3, Multiply with "not 1-2": polygons 0 and 3.
    let opened = Editor {
        scene: back,
        ..Default::default()
    };
    assert_eq!(faces(&opened, id), 6 + 2);
    // Saved again, it is a version 75 scene with items.
    let again: serde_json::Value =
        serde_json::from_slice(&persistence::encode(&opened.scene).unwrap()).unwrap();
    assert_eq!(again["version"], json!(75));
    assert!(again["scene"]["selection_items"]["items"].is_array());
}

/// A link naming a selection item that is gone (a file or script can leave
/// one) is skipped, and the op's row says so.
#[test]
fn a_missing_item_is_skipped_with_a_note() {
    let (mut e, id) = cube_stack();
    let tri = add(&mut e, id, TRI);
    {
        let s = e.scene.item_mut(id).unwrap().mesh_stack.as_mut().unwrap();
        let n = s.index_of(tri.op).unwrap();
        s.ops[n].selection.push(SelLink::new(999));
    }
    assert_eq!(faces(&e, id), 12, "nothing else counts: the whole mesh");
    assert!(matches!(status(&e, id, 1), OpStatus::Noted(n) if n.iter().any(|n| n.problem)));
}
