//! Python Mesh Ops and replicators (feature requests from scene building):
//! an op's `mesh.rotations` / `mesh.scales` become the replica maps a
//! Replicator reads, `mesh.members` picks the variant each copy shows, and
//! input items reach the script with their parts, UVs and vertex maps, not
//! only points, polygons and materials.
#![cfg(feature = "python")]
use operandi_core::duplication::replicator::{self, ROTATION_MAP, SCALE_MAP};
use operandi_mcp::{Bridge, protocol};
use serde_json::{Value, json};

fn call(b: &mut Bridge, name: &str, arguments: Value) -> Result<Value, String> {
    let r = protocol::handle(
        b,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {"name": name, "arguments": arguments}}),
    )
    .expect("a request gets a response");
    let result = &r["result"];
    if result["isError"] == json!(true) {
        Err(result["content"][0]["text"].as_str().unwrap().to_string())
    } else {
        Ok(result["structuredContent"].clone())
    }
}

/// A new empty mesh item; returns its id.
fn new_mesh(b: &mut Bridge) -> u64 {
    call(b, "command_run", json!({"command": "mesh.new"})).unwrap();
    b.editor.scene.selection.item.unwrap()
}

const CLOUD_OP: &str = "def run(mesh, channels):
    out = Mesh()
    for i in range(3):
        out.add_point(i, 0, 0)
        out.rotations[i] = (0.0, 0.5 * i, 0.0)
    out.scales[2] = (2.0, 2.0, 2.0)
    return out
";

#[test]
fn a_mesh_op_cloud_carries_rotations_and_scales_to_a_replicator() {
    let mut b = Bridge::new();
    call(
        &mut b,
        "tool_run",
        json!({"tool": "prim.cube", "params": {"size": [1, 1, 1]}}),
    )
    .unwrap();
    let proto = b.editor.scene.selection.item.unwrap();
    let cloud = new_mesh(&mut b);
    let out = call(
        &mut b,
        "pymeshop_set_code",
        json!({"item": cloud, "code": CLOUD_OP}),
    )
    .unwrap();
    assert_eq!(out["ok"], true, "{out}");
    // The op's result has the replica maps.
    let result = b.editor.stack_result(cloud).expect("the stack evaluates");
    let maps = &result.mesh.attributes.typed_maps;
    assert_eq!(maps[ROTATION_MAP].points[&1], vec![0.0, 0.5, 0.0]);
    assert_eq!(maps[SCALE_MAP].points[&2], vec![2.0, 2.0, 2.0]);
    assert!(!maps[SCALE_MAP].points.contains_key(&0));
    // A Replicator on that cloud turns and sizes its copies by them.
    let rep = b.editor.scene.add_replicator().unwrap();
    {
        let r = b.editor.scene.item_mut(rep).unwrap();
        let r = r.replicator.as_mut().unwrap();
        r.point_source = cloud;
        r.prototype = proto;
    }
    let scene = b
        .editor
        .before_replicators(operandi_core::evaluate::Purpose::Final)
        .into_owned();
    let copies = replicator::copies(&scene, rep, false);
    assert_eq!(copies.len(), 3);
    let (scale, turn, at) = copies[2].world.to_scale_rotation_translation();
    assert!((at.x - 2.0).abs() < 1e-9, "{at}");
    assert!((scale.x - 2.0).abs() < 1e-9, "{scale}");
    let (_, unscaled, _) = copies[1].world.to_scale_rotation_translation();
    let angle = unscaled.angle_between(glam::DQuat::IDENTITY);
    assert!((angle - 0.5).abs() < 1e-6, "{angle}");
    assert!((turn.angle_between(glam::DQuat::IDENTITY) - 1.0).abs() < 1e-6);
}

#[test]
fn clearing_the_maps_removes_them() {
    let mut b = Bridge::new();
    let cloud = new_mesh(&mut b);
    let code = format!(
        "{CLOUD_OP}\nOLD = run\ndef run(mesh, channels):\n    out = OLD(mesh, channels)\n    out.rotations = {{}}\n    out.scales.clear()\n    return out\n"
    );
    let out = call(
        &mut b,
        "pymeshop_set_code",
        json!({"item": cloud, "code": code}),
    )
    .unwrap();
    assert_eq!(out["ok"], true, "{out}");
    let result = b.editor.stack_result(cloud).unwrap();
    let maps = &result.mesh.attributes.typed_maps;
    assert!(!maps.contains_key(ROTATION_MAP) && !maps.contains_key(SCALE_MAP));
}

#[test]
fn a_bad_rotation_is_a_clear_error() {
    let mut b = Bridge::new();
    let cloud = new_mesh(&mut b);
    let code = "def run(mesh, channels):\n    out = Mesh([(0, 0, 0)])\n    out.rotations[5] = (0, 1, 0)\n    return out\n";
    let out = call(
        &mut b,
        "pymeshop_set_code",
        json!({"item": cloud, "code": code}),
    )
    .unwrap();
    assert_eq!(out["ok"], false, "{out}");
    let error = out["error"].as_str().unwrap();
    assert!(
        error.contains("rotation") && error.contains("point 5"),
        "{error}"
    );
}

#[test]
fn inputs_carry_parts_uvs_and_vertex_maps() {
    let mut b = Bridge::new();
    let source = new_mesh(&mut b);
    call(
        &mut b,
        "python_run",
        json!({"code": "import operandi
operandi.mesh_set([(0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0)], [[0, 1, 2, 3]],
                  materials=['Brick'], parts=['Wall'],
                  uvs={'Texture': [[(0, 0), (1, 0), (1, 1), (0, 1)]]},
                  weights={'Moss': {2: 0.75}})"}),
    )
    .unwrap();
    let reader = new_mesh(&mut b);
    let code = "def run(mesh, channels):
    i = inputs[0]
    print(i.parts[0], i.materials[0], sorted(i.uvs), i.weights['Moss'][2], i.kinds[0])
    return i.copy()
";
    let out = call(
        &mut b,
        "pymeshop_set_code",
        json!({"item": reader, "code": code, "inputs": [source]}),
    )
    .unwrap();
    assert_eq!(out["ok"], true, "{out}");
    assert_eq!(out["printed"], "Wall Brick ['Texture'] 0.75 face");
    // A straight copy keeps them on the op's result.
    let result = b.editor.stack_result(reader).unwrap();
    assert_eq!(result.mesh.faces[0].part.as_deref(), Some("Wall"));
    assert!(result.mesh.uv_maps.contains_key("Texture"));
    assert_eq!(result.mesh.attributes.point_weights["Moss"][&2], 0.75);
}

/// The Replicator variant each copy shows, chosen per point by the script.
const MEMBERS_OP: &str = "def run(mesh, channels):
    out = Mesh()
    for i in range(4):
        out.add_point(i, 0, 0)
        out.members[i] = (i + 1) % 2
    return out
";

#[test]
fn a_mesh_op_cloud_picks_each_copys_variant_with_members() {
    let mut b = Bridge::new();
    let mut protos = Vec::new();
    for size in [1.0, 2.0] {
        call(&mut b, "command_run", json!({"command": "mesh.new"})).unwrap();
        call(
            &mut b,
            "tool_run",
            json!({"tool": "prim.cube", "params": {"size": [size, size, size]}}),
        )
        .unwrap();
        protos.push(b.editor.scene.selection.item.unwrap());
    }
    let cloud = new_mesh(&mut b);
    let out = call(
        &mut b,
        "pymeshop_set_code",
        json!({"item": cloud, "code": MEMBERS_OP}),
    )
    .unwrap();
    assert_eq!(out["ok"], true, "{out}");
    let result = b.editor.stack_result(cloud).expect("the stack evaluates");
    let members = &result.mesh.attributes.typed_maps[replicator::MEMBER_MAP];
    assert_eq!(members.dimension, 1);
    assert_eq!(members.points[&0], vec![1.0]);
    assert_eq!(members.points[&1], vec![0.0]);
    let rep = b.editor.scene.add_replicator().unwrap();
    {
        let r = b.editor.scene.item_mut(rep).unwrap();
        let r = r.replicator.as_mut().unwrap();
        r.point_source = cloud;
        r.prototype = protos[0];
        r.variants = protos
            .iter()
            .map(|&item| replicator::Variant {
                item,
                ..Default::default()
            })
            .collect();
        r.pick = replicator::VariantPick::PointMap;
    }
    let scene = b
        .editor
        .before_replicators(operandi_core::evaluate::Purpose::Final)
        .into_owned();
    let copies = replicator::copies(&scene, rep, false);
    let sources: Vec<u64> = copies.iter().map(|c| c.source).collect();
    assert_eq!(sources, [protos[1], protos[0], protos[1], protos[0]]);
    // Read back as the script wrote them, so a script can pass them on.
    let reader = new_mesh(&mut b);
    let out = call(
        &mut b,
        "pymeshop_set_code",
        json!({"item": reader, "inputs": [cloud],
               "code": "def run(mesh, channels):\n    print(sorted(inputs[0].members.items()))\n    return Mesh()\n"}),
    )
    .unwrap();
    assert_eq!(out["printed"], "[(0, 1), (1, 0), (2, 1), (3, 0)]", "{out}");
}

#[test]
fn a_bad_member_is_a_clear_error() {
    let mut b = Bridge::new();
    let cloud = new_mesh(&mut b);
    let code = "def run(mesh, channels):\n    out = Mesh([(0, 0, 0)])\n    out.members[0] = -1\n    return out\n";
    let out = call(
        &mut b,
        "pymeshop_set_code",
        json!({"item": cloud, "code": code}),
    )
    .unwrap();
    assert_eq!(out["ok"], false, "{out}");
    let error = out["error"].as_str().unwrap();
    assert!(
        error.contains("member") && error.contains("whole number"),
        "{error}"
    );
}
