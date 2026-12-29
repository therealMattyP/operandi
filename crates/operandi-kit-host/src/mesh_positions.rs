//! Mesh Stack packet layout. All numbers in the bulk packet are little endian.
use crate::evaluation::EvaluationPort;
use operandi_core::kits::kit_meshop_bulk::{MeshBatch, PositionCall};
use operandi_kit_api::fixture::EvaluationKind;
use serde_json::{Value, json};

/// Three item-space coordinates in the returned position buffer.
const AXES: usize = 3;
const POSITION_BYTES: usize = AXES * size_of::<f64>();

pub(crate) fn run(port: &EvaluationPort, call: PositionCall<'_>) -> Result<Vec<[f64; 3]>, String> {
    let count = call.mesh.positions.len();
    if count == 0 {
        return Ok(Vec::new());
    }
    let (arguments, packet) = encode(&call)?;
    let (values, bytes) = port.run(
        EvaluationKind::MeshPositions,
        call.callback,
        None,
        arguments,
        packet,
    )?;
    if !values.is_empty() {
        return Err("A Mesh Stack callback returned channel values".into());
    }
    let bytes = bytes.ok_or("The Mesh Stack callback returned no positions")?;
    decode(bytes.as_ref(), count)
}

fn encode(call: &PositionCall<'_>) -> Result<(Value, Vec<u8>), String> {
    let selection = call.selection.unwrap_or_default();
    let bytes = wire_size(&call.mesh)
        + call.weights.len() * size_of::<f64>()
        + std::mem::size_of_val(selection)
        + call
            .links
            .iter()
            .map(|link| wire_size(&link.mesh))
            .sum::<usize>();
    if bytes > operandi_kit_worker::MAX_PACKET_BYTES {
        return Err("The Mesh Stack snapshot exceeds the worker packet limit".into());
    }
    let mut packet = Vec::with_capacity(bytes);
    let header = write_mesh(&mut packet, &call.mesh, Some(&call.weights));
    let linked: Vec<_> = call
        .links
        .iter()
        .map(|link| json!({ "item": link.item, "mesh": write_mesh(&mut packet, &link.mesh, None) }))
        .collect();
    for index in selection {
        packet.extend(index.to_le_bytes());
    }
    Ok((
        json!({
            "mesh": header,
            "linked": linked,
            "values": call.values,
            "seconds": call.time,
            "selected_faces": call.selection.map(<[u32]>::len),
        }),
        packet,
    ))
}

fn wire_size(mesh: &MeshBatch) -> usize {
    mesh.positions.len() * POSITION_BYTES
        + (mesh.face_offsets.len() + mesh.corner_points.len()) * size_of::<u32>()
        + mesh.face_tags.len() * (2 * size_of::<u32>() + size_of::<u8>())
        + mesh
            .tag_names
            .iter()
            .map(|tag| size_of::<u32>() + tag.len())
            .sum::<usize>()
}

fn write_mesh(packet: &mut Vec<u8>, mesh: &MeshBatch, weights: Option<&[f64]>) -> Value {
    let offset = packet.len();
    for (index, position) in mesh.positions.iter().enumerate() {
        for coordinate in position {
            packet.extend(coordinate.to_le_bytes());
        }
        if let Some(weights) = weights {
            packet.extend(weights[index].to_le_bytes());
        }
    }
    for index in mesh.face_offsets.iter().chain(&mesh.corner_points) {
        packet.extend(index.to_le_bytes());
    }
    for tag in &mesh.face_tags {
        packet.extend(tag.material.to_le_bytes());
        packet.extend(tag.part.unwrap_or(u32::MAX).to_le_bytes());
        packet.push(u8::from(tag.smooth));
    }
    for name in &mesh.tag_names {
        packet.extend((name.len() as u32).to_le_bytes());
        packet.extend(name.as_bytes());
    }
    json!({
        "offset": offset,
        "points": mesh.positions.len(),
        "faces": mesh.face_tags.len(),
        "corners": mesh.corner_points.len(),
        "tags": mesh.tag_names.len(),
        "weighted": weights.is_some(),
    })
}

fn decode(bytes: &[u8], points: usize) -> Result<Vec<[f64; 3]>, String> {
    if bytes.len() != points * POSITION_BYTES {
        return Err("The Mesh Stack callback returned the wrong position count".into());
    }
    Ok(bytes
        .as_chunks::<POSITION_BYTES>()
        .0
        .iter()
        .map(|position| {
            std::array::from_fn(|axis| {
                let start = axis * size_of::<f64>();
                f64::from_le_bytes(position[start..][..size_of::<f64>()].try_into().unwrap())
            })
        })
        .collect())
}
