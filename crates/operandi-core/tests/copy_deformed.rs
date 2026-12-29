//! Cut and Copy take a mesh as it is deformed at the current frame
//! (CPD-01..22, commands/clipboard/shown_shape.rs): morphs, joints, Mesh
//! Stack steps and a cloth that was just switched off.
use crate::mesh_stack_tools::{add, cube, with_base};
use glam::DVec3;
use operandi_core::evaluate::Purpose;
use operandi_core::mesh_stack_editor::{OpRef, OpRow};
use operandi_core::meshop_morph_influence::{MorphInfluenceOp, add_morph_influence};
use operandi_core::morph_maps::MorphKind;
use operandi_core::*;
use serde_json::json;

const MOVED: u32 = 6;
const OFFSET: DVec3 = DVec3::new(0., 0.25, 0.);
const TRIANGULATE: &str = "pmodel.triangulate.item";

/// A cube with morph "M" (point 6 up 0.25) on it, with `keys` on its
/// Strength, moved away from the origin.
fn morphed(keys: &[(i64, f64)]) -> (Editor, OpRef) {
    let mut m = cube();
    morph_maps::new_morph(&mut m, "M", MorphKind::Relative, true).unwrap();
    let morphs = &mut m.attributes.relative_morphs;
    morphs.get_mut("M").unwrap().insert(MOVED, OFFSET);
    let (mut e, item) = with_base(m);
    e.scene.item_mut(item).unwrap().transform.translation = DVec3::new(2., 0., 1.);
    let rate = e.scene.time.rate;
    let keys: Vec<_> = keys.iter().map(|&(f, v)| (rate.tick_of(f), v)).collect();
    let op = MorphInfluenceOp {
        map_name: "M".into(),
        ..Default::default()
    };
    let op = add_morph_influence(&mut e.scene, item, &op, None, &keys, &[]).unwrap();
    (e, OpRef { item, op })
}

fn world(scene: &Scene, item: u64) -> Vec<DVec3> {
    let m = scene.world_matrix(item).unwrap();
    let points = &scene.item(item).unwrap().mesh.vertices;
    points.iter().map(|v| m.transform_point3(*v)).collect()
}

/// `item`'s points as they render, and as they are stored.
fn shown(e: &Editor, item: u64) -> Vec<DVec3> {
    world(&e.evaluated(Purpose::Final), item)
}
fn stored(e: &Editor, item: u64) -> Vec<DVec3> {
    world(&e.scene, item)
}

fn same_points(a: &[DVec3], b: &[DVec3]) -> bool {
    a.len() == b.len() && a.iter().all(|p| b.iter().any(|q| p.distance(*q) < 1e-9))
}

fn mode(e: &mut Editor, item: u64, mode: Mode) {
    e.scene.select_item(Some(item));
    e.scene.selection.mode = mode;
}

fn pick(e: &mut Editor, item: u64, hit: Component) {
    e.dispatch(Command::Select {
        item,
        hit,
        replace: true,
        remove: false,
    })
    .unwrap();
}

/// Pastes into a new empty mesh; gives it.
fn paste_new(e: &mut Editor) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let target = e.scene.active().unwrap().id;
    e.dispatch(Command::PasteSelection).unwrap();
    target
}

/// CPD-01, CPD-02, CPD-20, CPD-22: the whole morphed mesh, in its place
/// in the world, as plain geometry.
#[test]
fn copy_takes_the_morphed_shape() {
    let (mut e, op) = morphed(&[]);
    let want = shown(&e, op.item);
    assert!(!same_points(&want, &stored(&e, op.item)));
    for m in [Mode::Vertex, Mode::Edge, Mode::Polygon] {
        mode(&mut e, op.item, m);
        e.copy_selection().unwrap();
        let pasted = paste_new(&mut e);
        assert!(same_points(&stored(&e, pasted), &want), "{m:?}");
        assert!(e.scene.item(pasted).unwrap().mesh_stack.is_none());
    }
}

/// CPD-01: the frame counts, so a keyed deformer copies as it is now.
#[test]
fn copy_takes_the_shape_at_the_current_frame() {
    let (mut e, op) = morphed(&[(0, 0.), (10, 1.)]);
    let rate = e.scene.time.rate;
    for frame in [0, 5, 10] {
        e.set_current_time(rate.tick_of(frame), false).unwrap();
        let up = OFFSET * (frame as f64 / 10.);
        let want = stored(&e, op.item)[MOVED as usize] + up;
        mode(&mut e, op.item, Mode::Vertex);
        e.copy_selection().unwrap();
        let pasted = paste_new(&mut e);
        let got = stored(&e, pasted);
        assert!(
            got.iter().any(|p| p.distance(want) < 1e-9),
            "frame {frame}: {got:?}"
        );
    }
}

/// CPD-02: only what is selected, in the deformed place.
#[test]
fn copy_of_a_selection_on_a_stack_takes_only_that() {
    let (mut e, op) = morphed(&[]);
    let want = shown(&e, op.item)[MOVED as usize];
    mode(&mut e, op.item, Mode::Vertex);
    pick(&mut e, op.item, Component::Vertex(MOVED));
    e.copy_selection().unwrap();
    let pasted = paste_new(&mut e);
    let got = stored(&e, pasted);
    assert_eq!(got.len(), 1);
    assert!(got[0].distance(want) < 1e-9);
}

/// CPD-03: a step that is switched off leaves the stored points.
#[test]
fn a_switched_off_step_copies_the_stored_points() {
    let (mut e, op) = morphed(&[]);
    e.dispatch(Command::MeshOpEnable { op, on: false }).unwrap();
    mode(&mut e, op.item, Mode::Polygon);
    e.copy_selection().unwrap();
    let pasted = paste_new(&mut e);
    assert!(same_points(&stored(&e, pasted), &stored(&e, op.item)));
}

/// CPD-01 with a modeling step: the finished mesh is copied, and a
/// polygon picked on it is that polygon (9 exists only on the result).
/// At a lower row it is the geometry shown there.
#[test]
fn copy_takes_the_finished_mesh_of_a_stack() {
    let (mut e, item) = with_base(cube());
    let first = add(&mut e, item, TRIANGULATE, json!({}));
    e.dispatch(Command::MeshOpSelect(None)).unwrap();
    mode(&mut e, item, Mode::Polygon);
    e.copy_selection().unwrap();
    assert_eq!(e.clipboard.as_ref().unwrap().mesh.faces.len(), 12);
    pick(&mut e, item, Component::Polygon(9));
    e.copy_selection().unwrap();
    let clip = e.clipboard.clone().unwrap();
    assert_eq!(clip.mesh.faces.len(), 1);
    assert_eq!(clip.mesh.vertices.len(), 3);

    // The Base Mesh: six quads, whatever the steps make of it.
    ok(
        &mut e,
        &format!("deformer.selectBaseMesh item:{item} select:true"),
    );
    e.copy_selection().unwrap();
    assert_eq!(e.clipboard.as_ref().unwrap().mesh.faces.len(), 6);
    ok(
        &mut e,
        &format!("deformer.selectBaseMesh item:{item} select:false"),
    );

    // A picked row below another step.
    // The Base Mesh row is still picked; a new step would go right above it.
    e.dispatch(Command::MeshOpSelect(None)).unwrap();
    let second = add(&mut e, item, "subdivide.tool.item", json!({}));
    let row = |r: OpRef| OpRow {
        item: r.item,
        op: Some(r.op),
    };
    let faces_at = |e: &mut Editor, r: OpRef| {
        e.dispatch(Command::MeshOpSelect(Some(row(r)))).unwrap();
        e.scene.selection.mode = Mode::Polygon;
        e.copy_selection().unwrap();
        e.clipboard.as_ref().unwrap().mesh.faces.len()
    };
    assert_eq!(faces_at(&mut e, first), 12);
    assert!(faces_at(&mut e, second) > 12);
}

/// CPD-11: Cut on a stack's geometry copies it, removes nothing, makes no
/// undo step, and says so. In Edit Base Mesh it cuts the Base Mesh.
#[test]
fn cut_on_a_stack_only_copies() {
    let (mut e, op) = morphed(&[]);
    let want = shown(&e, op.item);
    mode(&mut e, op.item, Mode::Polygon);
    let (before, steps) = (e.scene.clone(), e.history.undo.len());
    e.dispatch(Command::CutSelection).unwrap();
    assert_eq!(e.scene, before);
    assert_eq!(e.history.undo.len(), steps);
    assert_eq!(
        e.stack_selection_note.as_deref(),
        Some(operandi_core::clipboard::CUT_ONLY_COPIED)
    );
    assert!(same_points(
        &e.clipboard.as_ref().unwrap().mesh.vertices,
        &want
    ));

    let item = op.item;
    ok(
        &mut e,
        &format!("deformer.selectBaseMesh item:{item} select:true"),
    );
    e.scene.selection.faces = vec![0].into();
    e.dispatch(Command::CutSelection).unwrap();
    assert_eq!(e.scene.item(item).unwrap().mesh.faces.len(), 5);
}

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

/// A mesh bound to joints copies as they pose it; its own selection counts.
#[test]
fn copy_takes_a_skinned_mesh_as_posed() {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let mesh = e.scene.items.last().unwrap().id;
    let size = DVec3::new(1.5, 0.2, 0.2);
    e.scene.item_mut(mesh).unwrap().mesh =
        primitive::segmented_cube(DVec3::new(0.25, 0., 0.), size, [30, 2, 2])
            .unwrap()
            .into();
    ok(&mut e, "operandi.skel.add position:-0.4,0,0 name:Shoulder");
    let root = e.scene.items.last().unwrap().id;
    ok(
        &mut e,
        &format!("operandi.skel.add position:0.25,0,0 parent:{root} name:Elbow"),
    );
    let elbow = e.scene.items.last().unwrap().id;
    ok(&mut e, "operandi.anim.setup on:true");
    ok(
        &mut e,
        &format!("operandi.skin.bind items:{mesh} root:{root}"),
    );
    ok(&mut e, "operandi.anim.setup on:false");
    e.scene.item_mut(elbow).unwrap().transform.rotation += DVec3::splat(0.7);
    let posed = shown(&e, mesh);
    assert!(!same_points(&posed, &stored(&e, mesh)), "the arm bends");

    mode(&mut e, mesh, Mode::Polygon);
    e.copy_selection().unwrap();
    assert!(same_points(
        &e.clipboard.as_ref().unwrap().mesh.vertices,
        &posed
    ));

    let far = (0..posed.len()).max_by(|a, b| {
        let moved = |n: usize| posed[n].distance(stored(&e, mesh)[n]);
        moved(*a).total_cmp(&moved(*b))
    });
    let far = far.unwrap();
    mode(&mut e, mesh, Mode::Vertex);
    e.scene.selection.vertices = vec![far as u32].into();
    e.copy_selection().unwrap();
    let got = &e.clipboard.as_ref().unwrap().mesh.vertices;
    assert_eq!(got.len(), 1);
    assert!(got[0].distance(posed[far]) < 1e-9);
}

/// CPD-03 from a script: a cloth switched off and copied at once, with no
/// redraw between, gives its stored points; switched on again, its
/// simulated ones.
#[cfg(feature = "physics")]
#[test]
fn a_cloth_switched_off_and_copied_at_once_gives_its_stored_points() {
    const FALLEN: i64 = 12;
    let (mut e, sheet) = with_base(cube());
    ok(&mut e, &format!("operandi.physics.cloth.make item:{sheet}"));
    ok(&mut e, &format!("operandi.physics.simulate frame:{FALLEN}"));
    let t = e.scene.time.rate.tick_of(FALLEN);
    e.set_current_time(t, false).unwrap();
    let copied = |e: &mut Editor| {
        mode(e, sheet, Mode::Polygon);
        e.copy_selection().unwrap();
        e.clipboard.as_ref().unwrap().mesh.vertices.to_vec()
    };
    let rest = stored(&e, sheet);
    let fallen = copied(&mut e);
    assert!(!same_points(&fallen, &rest), "it fell");
    let set = |e: &mut Editor, on: bool| {
        ok(
            e,
            &format!("operandi.physics.cloth.set item:{sheet} attr:enable value:{on}"),
        );
    };
    set(&mut e, false);
    assert!(same_points(&copied(&mut e), &rest));
    set(&mut e, true);
    assert!(same_points(&copied(&mut e), &fallen));
}
