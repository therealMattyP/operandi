//! Mesh Stack steps that return a whole mesh (`effect = "mesh"`). The kit
//! here is Rust that speaks the packet; a real one's Python is tested with
//! the interpreter.
use operandi_core::kits::kit_contract::KitContract;
use operandi_core::kits::kit_meshop_bulk::{MeshCall, Runners, WorkerMeshOps};
use operandi_core::mesh_stack::OpKind;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::{Command, Editor, Mesh, evaluate::Purpose};
use operandi_kit_api::mesh_packet::{Label, MAIN, NONE, Packet, Writer, domain, flag, stream};
use serde_json::json;

fn contract(step: &str) -> KitContract {
    KitContract::parse(&format!(
        r#"
[kit]
id = "test"
name = "Test"
version = "1.0.0"
api_version = 4
licence = "MIT"
[[meshop]]
name = "{step}"
label = "Spike"
callback = "spike"
effect = "mesh"
selection = true
[[meshop.field]]
key = "height"
label = "Height"
kind = "distance"
default = 2.0
[[meshop.field]]
key = "source"
label = "Source"
kind = "item"
"#
    ))
    .unwrap()
}

type Bytes = Box<dyn AsRef<[u8]>>;

fn runners(
    mesh: impl Fn(MeshCall<'_>) -> Result<Bytes, String> + Send + Sync + 'static,
) -> Runners {
    Runners {
        positions: Box::new(|_| Err("not a position step".into())),
        mesh: Box::new(mesh),
    }
}

/// Adds a point above the last one and a triangle to it, and keeps the rest.
fn spike(call: MeshCall<'_>) -> Result<Bytes, String> {
    assert_eq!(call.callback, "spike");
    let packet = Packet::read(&call.packet)?;
    let height = call.values["height"].as_f64().unwrap();
    let find = |kind| packet.find(MAIN, kind).unwrap();
    let mut points: Vec<[f64; 3]> = packet.rows(find(stream::POSITIONS))?.collect();
    let mut ends: Vec<[u32; 1]> = packet.rows(find(stream::FACE_OFFSETS))?.collect();
    let mut corners: Vec<[u32; 1]> = packet.rows(find(stream::CORNER_POINTS))?.collect();
    let count = points.len() as u32;
    let [x, y, z] = points[count as usize - 1];
    // Never in line with the two before it.
    points.push([x, y + height, z + f64::from(count)]);
    // On the edge the last polygon ends with, wound the other way round.
    let (a, b) = if count % 2 == 1 {
        (count - 1, count - 2)
    } else {
        (count - 2, count - 1)
    };
    corners.extend([[a], [b], [count]]);
    ends.push([corners.len() as u32]);

    let mut out = Writer::new(packet.basis, 1);
    let at = |kind, domain| Label::new(MAIN, kind, domain);
    out.write(at(stream::POSITIONS, domain::POINT), points);
    out.write(at(stream::FACE_OFFSETS, domain::POLYGON), ends.clone());
    out.write(at(stream::CORNER_POINTS, domain::CORNER), corners);
    out.keep(at(stream::SOURCE_POINTS, domain::POINT));
    let polygons = ends.len() as u32 - 1;
    out.write(
        at(stream::SOURCE_POLYGONS, domain::POLYGON),
        (0..polygons).map(|f| [if f + 1 == polygons { NONE } else { f }]),
    );
    for entry in &packet.streams {
        let mine = entry.mesh == MAIN
            && !matches!(
                entry.kind,
                stream::STRING_ENDS
                    | stream::STRING_BYTES
                    | stream::POSITIONS
                    | stream::FACE_OFFSETS
                    | stream::CORNER_POINTS
                    | stream::SELECTED
                    | stream::FALLOFF
            );
        if mine {
            let mut label = at(entry.kind, entry.domain);
            if entry.name != NONE {
                label = label.named(out.string(packet.name(entry))?);
            }
            out.keep(label);
        }
    }
    Ok(Box::new(out.finish()))
}

fn editor() -> (Editor, u64) {
    let mut e = Editor::default();
    operandi_core::command_line::run_line(&mut e, "mesh.new")
        .unwrap()
        .unwrap();
    let id = e.scene.selection.item.unwrap();
    e.set_mesh_data(
        None,
        vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
        Some(vec![vec![0, 1, 2]]),
    )
    .unwrap();
    let mut mesh = e.scene.item(id).unwrap().mesh.open().clone();
    mesh.faces[0].material = "Copper".into();
    mesh.uv_maps.insert(
        "Layout".into(),
        vec![vec![Some(glam::DVec2::Y), None, Some(glam::DVec2::X)]],
    );
    let a = &mut *mesh.attributes;
    a.point_weights.insert("Mask".into(), [(1, 0.3)].into());
    a.vertex_sets.insert("Tip".into(), [2].into());
    e.scene.item_mut(id).unwrap().mesh = mesh.into();
    (e, id)
}

fn add(e: &mut Editor, id: u64, step: &str) -> OpRef {
    e.dispatch(Command::MeshOpCreate(format!("test.{step}.item")))
        .unwrap();
    let stack = e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap();
    OpRef {
        item: id,
        op: stack.ops.last().unwrap().id,
    }
}

fn set(e: &mut Editor, op: OpRef, key: &str, value: serde_json::Value) {
    e.dispatch(Command::MeshOpSet {
        op,
        values: [(key.into(), value)].into_iter().collect(),
    })
    .unwrap();
}

fn result(e: &Editor, id: u64) -> Mesh {
    let shown = e.evaluated(Purpose::Final);
    shown.item(id).unwrap().mesh.open().clone()
}

fn problem(e: &Editor, id: u64) -> String {
    let item = e.scene.item(id).unwrap();
    format!(
        "{:?}",
        e.mesh_stack.current(&e.scene, item).unwrap().statuses
    )
}

#[test]
fn kit_whole_mesh_step_adds_geometry_and_keeps_every_map() {
    let _on = WorkerMeshOps::register_all(&contract("addSpike"), runners(spike)).unwrap();
    let (mut e, id) = editor();
    let base = e.scene.item(id).unwrap().mesh.open().clone();
    let op = add(&mut e, id, "addSpike");
    let mesh = result(&e, id);
    assert_eq!(mesh.vertices[..3], base.vertices[..]);
    assert_eq!(mesh.vertices[3].y, 3.0);
    assert_eq!(mesh.faces[0], base.faces[0]);
    assert_eq!(mesh.faces[1].vertices, [2, 1, 3]);
    let layout = &mesh.uv_maps["Layout"];
    assert_eq!(layout[0], base.uv_maps["Layout"][0]);
    assert!(layout.get(1).is_none_or(|f| f.iter().all(Option::is_none)));
    assert_eq!(mesh.attributes.point_weights, base.attributes.point_weights);
    assert_eq!(mesh.attributes.vertex_sets, base.attributes.vertex_sets);

    // On top of itself, undone and redone.
    set(&mut e, op, "height", json!(5.0));
    assert_eq!(result(&e, id).vertices[3].y, 6.0);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(result(&e, id), mesh);
    e.dispatch(Command::Redo).unwrap();
    add(&mut e, id, "addSpike");
    let twice = result(&e, id);
    let counts = (twice.vertices.len(), twice.faces.len());
    assert_eq!(counts, (5, 3), "{}", problem(&e, id));
    assert_eq!(*e.scene.item(id).unwrap().mesh.open(), base);
}

#[test]
fn kit_whole_mesh_step_is_told_the_selection_and_linked_items() {
    let told = |call: MeshCall<'_>| {
        let packet = Packet::read(&call.packet)?;
        let link = packet.streams.iter().find(|s| s.kind == stream::ITEM_ID);
        let link = link.ok_or("no link")?;
        let [world] = packet
            .rows::<f64, 16>(packet.find(link.mesh, stream::ITEM_WORLD).unwrap())?
            .collect::<Vec<_>>()[..]
        else {
            return Err("one place".into());
        };
        let [first] = packet
            .rows::<f64, 3>(packet.find(link.mesh, stream::POSITIONS).unwrap())?
            .take(1)
            .collect::<Vec<_>>()[..]
        else {
            return Err("one point".into());
        };
        Err(format!(
            "meshes {} name {} x {} first {}",
            packet.meshes,
            packet.name(link),
            world[12],
            first[0]
        ))
    };
    let _on = WorkerMeshOps::register_all(&contract("toldSpike"), runners(told)).unwrap();
    let (mut e, id) = editor();
    let (other, _) = (e.scene.items.len(), ());
    operandi_core::command_line::run_line(&mut e, "mesh.new")
        .unwrap()
        .unwrap();
    let source = e.scene.items[other].id;
    e.set_mesh_data(
        Some(source),
        vec![[1., 0., 0.], [2., 0., 0.], [1., 1., 0.]],
        Some(vec![vec![0, 1, 2]]),
    )
    .unwrap();
    let item = e.scene.item_mut(source).unwrap();
    item.name = "Guide".into();
    item.transform.translation.x = 4.0;
    e.dispatch(Command::SelectItem(Some(id))).unwrap();
    let op = add(&mut e, id, "toldSpike");
    set(&mut e, op, "source", json!(source));
    // In the space of the step's own item, with the link's place beside it.
    let said = problem(&e, id);
    assert!(said.contains("meshes 2 name Guide x 4 first 5"), "{said}");
}

#[test]
fn kit_whole_mesh_step_that_fails_passes_its_input_through() {
    let broken = |call: MeshCall<'_>| {
        let height = call.values["height"].as_f64().unwrap();
        if height == 1.0 {
            return Err("the kit gave up".into());
        }
        let packet = Packet::read(&call.packet)?;
        let mut out = Writer::new(packet.basis, 1);
        let at = |kind, domain| Label::new(MAIN, kind, domain);
        let y = if height == 2.0 { f64::NAN } else { 0.0 };
        out.write(at(stream::POSITIONS, domain::POINT), [[0.0, y, 0.0]]);
        out.keep(at(stream::FACE_OFFSETS, domain::POLYGON));
        out.keep(at(stream::CORNER_POINTS, domain::CORNER));
        let mut bytes = out.finish();
        if height == 4.0 {
            bytes.truncate(100);
        }
        Ok(Box::new(bytes) as Bytes)
    };
    let _on = WorkerMeshOps::register_all(&contract("badSpike"), runners(broken)).unwrap();
    let (mut e, id) = editor();
    let base = e.scene.item(id).unwrap().mesh.open().clone();
    let op = add(&mut e, id, "badSpike");
    for (height, why) in [
        (1.0, "the kit gave up"),
        (2.0, "finite"),
        (3.0, "only 1 points"),
        (4.0, "Spike: "),
    ] {
        set(&mut e, op, "height", json!(height));
        assert_eq!(result(&e, id), base);
        let said = problem(&e, id);
        assert!(said.contains("Failed") && said.contains(why), "{said}");
    }
}

#[test]
fn kit_whole_mesh_step_reopens_without_its_kit_and_freezes() {
    let registration = contract("savedSpike");
    let on = WorkerMeshOps::register_all(&registration, runners(spike)).unwrap();
    let (mut e, id) = editor();
    let op = add(&mut e, id, "savedSpike");
    set(&mut e, op, "height", json!(3.0));
    let made = result(&e, id);
    let bytes = operandi_core::persistence::encode(&e.scene).unwrap();
    e.dispatch(Command::MeshOpFreeze {
        op,
        duplicate: false,
    })
    .unwrap();
    assert_eq!(*e.scene.item(id).unwrap().mesh.open(), made);
    drop(on);

    let reopened = Editor {
        scene: operandi_core::persistence::decode(&bytes).unwrap(),
        ..Default::default()
    };
    let kind = &reopened.scene.items[0].mesh_stack.as_ref().unwrap().ops[0].kind;
    assert!(matches!(kind, OpKind::Placeholder { .. }));
    assert_eq!(
        result(&reopened, id).vertices.len(),
        3,
        "the input as it was"
    );
    let _on = WorkerMeshOps::register_all(&registration, runners(spike)).unwrap();
    assert_eq!(result(&reopened, id), made);
}

#[test]
fn kit_whole_mesh_step_can_start_from_nothing() {
    let build = |_: MeshCall<'_>| {
        let mut out = Writer::new(0, 1);
        let at = |kind, domain| Label::new(MAIN, kind, domain);
        out.write(
            at(stream::POSITIONS, domain::POINT),
            [[0.0f64, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        );
        out.write(at(stream::FACE_OFFSETS, domain::POLYGON), [[0u32], [3]]);
        out.write(
            at(stream::CORNER_POINTS, domain::CORNER),
            [[0u32], [1], [2]],
        );
        let name = out.string("Tint")?;
        out.write(
            at(stream::MAP_COLOR, domain::POINT)
                .named(name)
                .flags(flag::RGBA),
            [[1.0f64, 0.0, 0.0, 0.5]; 3],
        );
        Ok(Box::new(out.finish()) as Bytes)
    };
    let _on = WorkerMeshOps::register_all(&contract("newSpike"), runners(build)).unwrap();
    let (mut e, id) = editor();
    e.set_mesh_data(None, Vec::new(), Some(Vec::new())).unwrap();
    add(&mut e, id, "newSpike");
    let mesh = result(&e, id);
    assert_eq!((mesh.vertices.len(), mesh.faces.len()), (3, 1));
    assert_eq!(mesh.attributes.point_colors["Tint"][&2].w, 0.5);
}
