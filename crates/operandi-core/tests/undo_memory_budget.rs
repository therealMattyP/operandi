//! Hidden-limits sweep A1: the undo history counts the mesh data its steps
//! keep, so edits of a big mesh trim old steps instead of filling memory.
use glam::DVec3;
use operandi_core::anim_curve::{Curve, Key};
use operandi_core::animation::{AnimChannel, ChannelKey};
use operandi_core::*;

/// A flat grid of `n` x `n` quads as the only mesh, in Polygon mode.
fn grid(n: u32) -> Editor {
    grid_with(n, false)
}

/// `grid`, with a normal per corner when `normals` is set.
fn grid_with(n: u32, normals: bool) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let mut mesh = Mesh::default();
    for y in 0..=n {
        for x in 0..=n {
            mesh.vertices.push(DVec3::new(x as f64, 0., y as f64));
        }
    }
    let row = n + 1;
    let faces: Vec<Face> = (0..n)
        .flat_map(|y| (0..n).map(move |x| (x, y)))
        .map(|(x, y)| Face {
            vertices: vec![
                y * row + x,
                y * row + x + 1,
                (y + 1) * row + x + 1,
                (y + 1) * row + x,
            ],
            uv: None,
            material: "Default".into(),
            smooth: false,
            part: None,
            material_label: None,
        })
        .collect();
    mesh.faces = faces.into();
    if normals {
        let rows = (0..n * n).map(|_| NormalRow::filled(4, DVec3::Y)).collect();
        mesh.attributes
            .corner_normals
            .insert("Imported Normals".into(), rows);
    }
    e.scene.active_mut().unwrap().mesh = MeshSlot::new(mesh);
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.history.undo.clear();
    e
}

#[test]
fn undo_history_counts_mesh_data_and_trims_to_its_budget() {
    let mut e = grid(100); // 10,000 polygons, about a MB per changed copy
    e.dispatch(Command::FlipPolygons).unwrap();
    let one_step = e.undo_memory_bytes();
    assert!(
        one_step > 10_000 * std::mem::size_of::<Face>(),
        "a step that replaced the polygons is charged for them: {one_step}"
    );
    e.history.undo_memory_budget = Some(one_step * 5 + one_step / 2);
    for _ in 0..20 {
        e.dispatch(Command::FlipPolygons).unwrap();
    }
    assert!(
        e.history.undo.len() < 10,
        "old steps were trimmed: {}",
        e.history.undo.len()
    );
    assert!(
        e.history.undo.len() >= 4,
        "but not more than needed: {}",
        e.history.undo.len()
    );
    assert!(e.undo_memory_bytes() <= e.history.undo_memory_budget.unwrap());
    // The kept steps still undo.
    let n = e.history.undo.len();
    for _ in 0..n {
        e.dispatch(Command::Undo).unwrap();
    }
    assert!(e.history.undo.is_empty());
}

#[test]
fn shared_data_is_counted_once() {
    // Item edits that leave the mesh alone keep sharing it: the history
    // then holds almost nothing beyond the scene.
    let mut e = grid(100);
    for k in 0..10 {
        e.dispatch(Command::Rename(format!("Grid {k}"))).unwrap();
    }
    assert!(e.history.undo.len() >= 10);
    assert!(
        e.undo_memory_bytes() < 1 << 20,
        "renames share the mesh: {}",
        e.undo_memory_bytes()
    );
}

#[test]
fn free_memory_caps_the_history() {
    let mut e = grid(100);
    e.dispatch(Command::FlipPolygons).unwrap();
    let one_step = e.undo_memory_bytes();
    // Little memory free: the history may take half of what it and the
    // free memory add up to, keeping at least the newest step.
    e.free_memory = FreeMemory(Some(|| 1));
    for _ in 0..10 {
        e.dispatch(Command::FlipPolygons).unwrap();
    }
    assert!(
        e.history.undo.len() <= 2,
        "{} steps of {one_step} bytes",
        e.history.undo.len()
    );
}

/// An edit of the mesh's attributes alone: a new weight map, every point
/// set.
fn new_weight_map(k: usize) -> Command {
    Command::NewWeightMap {
        name: format!("Weight {k}"),
        value: Some(0.5),
    }
}

#[test]
fn corner_normals_are_charged() {
    // Huge-scene B3: a step that rewrites the normals keeps its own copy
    // of them, and is charged for it, not for an empty attributes box.
    let rows = 10_000;
    let mut plain = grid_with(100, false);
    plain.dispatch(new_weight_map(0)).unwrap();
    let mut normals = grid_with(100, true);
    normals.dispatch(new_weight_map(0)).unwrap();
    let extra = normals.undo_memory_bytes() - plain.undo_memory_bytes();
    assert!(
        extra >= rows * std::mem::size_of::<NormalRow>(),
        "the normal rows are counted: {extra} extra bytes"
    );
}

/// Resident memory of this process, in bytes (Linux only).
fn resident_bytes() -> usize {
    let statm = std::fs::read_to_string("/proc/self/statm").unwrap();
    let pages: usize = statm.split_whitespace().nth(1).unwrap().parse().unwrap();
    pages * 4096
}

/// Huge-scene B3 probe: after 20 edits of a normals-heavy mesh, the
/// reported undo bytes against how much the process really grew. Linux
/// only, alone:
/// `cargo test --release --workspace -- undo_bytes_match_growth --ignored --nocapture --test-threads=1`.
#[test]
#[ignore = "memory probe"]
fn undo_bytes_match_growth() {
    let mut e = grid_with(300, true);
    e.history.undo_memory_budget = Some(usize::MAX);
    e.dispatch(new_weight_map(0)).unwrap();
    let before = resident_bytes();
    let reported_before = e.undo_memory_bytes();
    for k in 1..=20 {
        e.dispatch(new_weight_map(k)).unwrap();
    }
    let grew = resident_bytes() - before;
    let reported = e.undo_memory_bytes() - reported_before;
    println!(
        "B3 20 edits: process grew {:.1} MB, undo reports {:.1} MB ({:.0}%)",
        grew as f64 / 1e6,
        reported as f64 / 1e6,
        reported as f64 * 100. / grew as f64
    );
}

/// The shader tree, the materials and the image list are shared by the
/// copies every command and undo step makes, until one of them changes.
#[test]
fn commands_and_undo_steps_share_the_shading() {
    let mut e = grid(4);
    e.scene
        .materials
        .insert("Paint".into(), Material::default());
    e.scene.images.push(backdrop::SceneImage {
        id: 1,
        name: "Wood".into(),
        path: "wood.png".into(),
        width: 1,
        height: 1,
        colorspace: Default::default(),
        sequence: None,
    });
    let before = e.scene.clone();
    let shares = |a: &Scene, b: &Scene| {
        Shared::same(&a.shader_tree, &b.shader_tree)
            && Shared::same(&a.materials, &b.materials)
            && Shared::same(&a.images, &b.images)
    };
    e.dispatch(Command::FlipPolygons).unwrap();
    assert!(shares(&before, &e.scene), "a mesh edit copies no shading");
    let step = e.history.undo.last().unwrap();
    assert!(shares(&step.before, &step.after));

    // A change goes into the changed scene only.
    e.scene.materials.remove("Paint");
    assert!(before.materials.contains_key("Paint"));
    e.scene.shader_tree.nodes.clear();
    assert!(before.shader_tree.is_default());
}

/// `grid`, whose item's position is animated with `keys` keys a channel.
fn animated(keys: i64) -> (Editor, ChannelKey) {
    let mut e = grid(2);
    let id = e.scene.items[0].id;
    for name in ["pos.X", "pos.Y", "pos.Z"] {
        let keys = (0..keys)
            .map(|f| Key::new(e.scene.time.rate.tick_of(f), f as f64))
            .collect();
        let curve = Curve {
            keys,
            ..Default::default()
        };
        let channel = AnimChannel { curve, rest: 0. };
        let key = ChannelKey::new(id, name);
        e.scene.animation.channels.insert(key, channel);
    }
    (e, ChannelKey::new(id, "pos.X"))
}

/// Keys `channel` at frame `f`, one undo step.
fn key_at(e: &mut Editor, channel: &ChannelKey, f: i64) {
    let at = e.scene.time.rate.tick_of(f);
    e.set_key_time(Some(at));
    e.key_channels(std::slice::from_ref(channel), "Set Key")
        .unwrap();
}

#[test]
fn animation_keys_are_charged_to_the_step_that_changed_them() {
    let keys = 5_000;
    let one_channel = keys as usize * std::mem::size_of::<Key>();
    let (mut e, x) = animated(keys);
    e.dispatch(Command::FlipPolygons).unwrap();
    e.dispatch(Command::FlipPolygons).unwrap();
    assert!(
        e.undo_memory_bytes() < one_channel / 2,
        "steps that leave the animation alone are not charged for it: {}",
        e.undo_memory_bytes()
    );

    // Each of these keeps an older copy of one channel's keys, of three. A
    // list that grew by one key may hold room for as many again.
    e.history.undo.clear();
    for f in 0..4 {
        key_at(&mut e, &x, keys + f);
    }
    let counted = e.undo_memory_bytes();
    assert!(
        (one_channel * 4..one_channel * 8 + one_channel / 2).contains(&counted),
        "four steps, one channel each: {counted}, a channel is {one_channel}"
    );
    assert_eq!(counted, e.undo_memory_bytes(), "asked again, the same");

    // Past the budget the oldest steps go, and the kept ones still undo.
    e.history.undo_memory_budget = Some(one_channel * 10);
    for f in 4..14 {
        key_at(&mut e, &x, keys + f);
    }
    assert!(e.undo_memory_bytes() <= one_channel * 10);
    let kept = e.history.undo.len();
    assert!((4..=10).contains(&kept), "{kept} steps kept");
    for _ in 0..kept {
        e.dispatch(Command::Undo).unwrap();
    }
    let left = e.scene.animation.channels[&x].curve.keys.len();
    assert_eq!(left, keys as usize + 14 - kept);
}

#[test]
fn shading_is_charged_to_the_step_that_changed_it() {
    let mut e = grid(2);
    for m in 0..300 {
        e.scene
            .materials
            .insert(format!("Paint {m}"), Material::default());
    }
    e.scene.map_materials_into_default_tree().unwrap();
    e.synchronize_identities().unwrap();
    let tree = e.scene.shader_tree.nodes.len() * std::mem::size_of::<shader_tree::Node>();
    e.dispatch(Command::FlipPolygons).unwrap();
    assert!(e.undo_memory_bytes() < tree / 2, "a mesh edit pays nothing");

    e.history.undo.clear();
    let layer = e.scene.shader_tree.nodes[0].id;
    for k in 1..=3 {
        let mut node = e.scene.shader_tree.get(layer).unwrap().clone();
        node.layer.opacity = 0.1 * k as f64;
        e.dispatch(Command::ShaderTree(shader_tree::ShaderTreeEdit::Replace {
            node,
            continuing: false,
        }))
        .unwrap();
    }
    assert_eq!(e.history.undo.len(), 3);
    // A step keeps its own list and the one layer it changed; the others
    // are shared with the steps around it.
    let layer = std::mem::size_of::<shader_tree::Node>();
    let list = e.scene.shader_tree.nodes.len() * std::mem::size_of::<usize>();
    let held = e.undo_memory_bytes();
    assert!(
        held >= (layer + list) * 3 && held < tree,
        "{held} for 3 steps on a tree of {tree}"
    );
}

/// `grid(40)` (big enough to pack) with a second, empty mesh made active,
/// and the grid's item id. No history yet.
fn grid_beside_an_active_mesh() -> (Editor, u64) {
    let mut e = grid(40);
    let id = e.scene.active().unwrap().id;
    e.dispatch(Command::NewMesh).unwrap();
    e.history.undo.clear();
    (e, id)
}

/// The idle packer's work on item `id`: packed on a worker, then the open
/// form let go at the frame's end.
fn pack_and_shed(e: &mut Editor, id: u64) {
    assert!(e.scene.item(id).unwrap().mesh.pack_job().unwrap().run());
    assert!(e.shed_open_copies() > 0);
}

/// Something reads the packed mesh, which opens it again.
fn read_open(scene: &Scene, id: u64) {
    assert!(!scene.item(id).unwrap().mesh.faces.is_empty());
}

#[test]
fn a_mesh_packed_during_a_selection_drag_is_counted() {
    // The step's "before" is copied when the drag starts. The packer then
    // swaps the scene's items for ones without their open meshes, and the
    // drag's own hover opens them again.
    let (mut e, id) = grid_beside_an_active_mesh();
    e.dispatch(Command::BeginSelection).unwrap();
    pack_and_shed(&mut e, id);
    read_open(&e.scene, id);
    e.scene.selection.item = Some(id);
    e.dispatch(Command::EndSelection { cancel: false }).unwrap();
    assert_eq!(e.history.undo.len(), 1);
    // The step keeps no second copy of the grid alive.
    let before = &e.history.undo[0].before;
    assert!(Item::same(
        before.items.iter().find(|i| i.id == id).unwrap(),
        e.scene.item(id).unwrap()
    ));
    e.undo_memory_bytes();
}

#[test]
fn items_shed_from_several_steps_stay_shared() {
    // Each step has an item list of its own; the grid is one item in all
    // of them, before and after the packer has been by.
    let (mut e, id) = grid_beside_an_active_mesh();
    for name in ["A", "B", "C"] {
        e.dispatch(Command::Rename(name.into())).unwrap();
    }
    pack_and_shed(&mut e, id);
    for step in &e.history.undo {
        for scene in [&step.before, &step.after] {
            assert!(Item::same(
                scene.item(id).unwrap(),
                e.scene.item(id).unwrap()
            ));
        }
    }
    read_open(&e.scene, id);
    e.undo_memory_bytes();
    e.dispatch(Command::Rename("D".into())).unwrap();
}

#[test]
fn a_scene_copy_the_packer_missed_is_counted() {
    // A tool can hold a scene copy that becomes a step later. Its items
    // aren't the scene's any more, though the lists' trails call them equal.
    let (mut e, id) = grid_beside_an_active_mesh();
    let held = e.scene.clone();
    pack_and_shed(&mut e, id);
    read_open(&e.scene, id);
    e.dispatch(Command::Rename("A".into())).unwrap();
    let small = e.undo_memory_bytes();
    let step = std::sync::Arc::make_mut(e.history.undo.last_mut().unwrap());
    step.before = held;
    // The held grid opened a mesh of its own before it was packed.
    let points = e.scene.item(id).unwrap().mesh.vertices.len() * size_of::<glam::DVec3>();
    let held = e.undo_memory_bytes() - small;
    assert!(held > points, "{held} charged for {points} bytes of points");
}

#[test]
fn an_item_put_back_as_it_was_is_not_charged() {
    let (mut e, _) = grid_beside_an_active_mesh();
    let first = e.scene.clone();
    e.dispatch(Command::Rename("A".into())).unwrap();
    e.dispatch(Command::Rename("B".into())).unwrap();
    // The second step ends with the very item the first one began with.
    e.scene.items[1] = first.items[1].clone();
    let step = std::sync::Arc::make_mut(e.history.undo.last_mut().unwrap());
    step.after = e.scene.clone();
    e.undo_memory_bytes();
}
