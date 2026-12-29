//! CP-51: optional, versioned pivot metadata in Operandi-exported LXO.
//! A mesh that leans, or is below one that does, can't be written with its
//! transform rows yet (SHEAR-Q01), so its Position, Rotation and Scale carry
//! where it is, and the metadata restores its pivot when the file comes back
//! into Operandi.
//! Every other mesh has its pivot as rows (`transform_rows_write.rs`).
use super::{Candidate, Control, Error, wire::Chunk};
use crate::scene::Item;
use crate::scene_items::center_pivot::{frame, set_pivot};
use crate::{Mode, Result, Scene};
use glam::{DMat3, DVec3};

const TAG: [u8; 4] = *b"OPPV";
const VERSION: u32 = 1;
const FRAME_VALUES: usize = 6;
const RECORD_BYTES: usize = 4 + FRAME_VALUES * 8;

pub(crate) fn write(scene: &Scene, notes: &mut Vec<String>) -> Result<Vec<u8>> {
    let combined = |item: &Item| item.transform_stack.is_some() && leans(scene, item);
    if !scene.items.iter().any(combined) {
        return super::export::write(scene, notes);
    }
    let mut projected = scene.clone();
    let mut records = Vec::new();
    let items = scene.items.iter().filter(|item| {
        (0..item.mesh.faces.len()).any(|f| {
            !item.mesh.is_polyline(f)
                && !item.mesh.attributes.degenerate_faces.contains(&(f as u32))
        })
    });
    for (layer, item) in items.enumerate() {
        let Some(stack) = item.transform_stack.as_ref().filter(|_| combined(item)) else {
            continue;
        };
        let local = scene.local_matrix(item);
        let transform = crate::item_shear::from_matrix(local, &item.transform)
            .ok_or("LXO export cannot preserve a pivot or added transform on a flat item")?;
        projected
            .item_mut(item.id)
            .ok_or("Missing mesh")?
            .place_whole(transform);
        if stack.has_extras() {
            notes.push(format!(
                "{}: added transforms combined into its Position, Rotation and Scale, because of shear",
                item.name
            ));
        }
        if item.pivot().is_none() {
            continue;
        }
        let pivot = frame(scene, item.id, Mode::Pivot)?;
        let (x, y, z) = DMat3::from_mat4(pivot).to_euler(glam::EulerRot::XYZ);
        records.extend((layer as u32).to_be_bytes());
        for value in pivot
            .w_axis
            .truncate()
            .to_array()
            .into_iter()
            .chain([x, y, z])
        {
            records.extend(value.to_be_bytes());
        }
    }
    let mut bytes = super::export::write(&projected, notes)?;
    if !records.is_empty() {
        let size = u32::try_from(4 + records.len()).map_err(|_| "Too many LXO pivots")?;
        let form_size =
            u32::try_from(bytes.len() + size as usize).map_err(|_| "LXO file exceeds 4 GiB")?;
        bytes.extend(TAG);
        bytes.extend(size.to_be_bytes());
        bytes.extend(VERSION.to_be_bytes());
        bytes.extend(records);
        bytes[4..8].copy_from_slice(&form_size.to_be_bytes());
    }
    Ok(bytes)
}

/// Whether `item` or one above it has shear, which is baked into the points
/// of the whole branch.
fn leans(scene: &Scene, item: &Item) -> bool {
    std::iter::successors(Some(item), |i| scene.item(i.parent?))
        .any(|i| !crate::item_shear::is_none(&i.transform.shear))
}

pub(super) fn read(
    chunks: &[Chunk<'_>],
    control: &mut Control<'_>,
) -> super::Result<Option<Candidate>> {
    let Some((last, base)) = chunks.split_last().filter(|(last, _)| last.id == TAG) else {
        return super::lxe::read(chunks, control);
    };
    let mut candidate = super::lxe::read(base, control)?
        .ok_or_else(|| error("Pivot data requires an Operandi mesh export"))?;
    let Some((header, records)) = last.data.split_at_checked(4) else {
        return Err(error("Missing pivot data version"));
    };
    if header != VERSION.to_be_bytes() || !records.len().is_multiple_of(RECORD_BYTES) {
        return Err(error("Unsupported pivot data version or size"));
    }
    let mut previous = None;
    for record in records.as_chunks::<RECORD_BYTES>().0 {
        control.check("LXO pivot placement")?;
        let layer = u32::from_be_bytes(record[..4].try_into().unwrap());
        if previous.is_some_and(|old| old >= layer) {
            return Err(error("Pivot layers must be unique and ordered"));
        }
        previous = Some(layer);
        let item = candidate
            .scene
            .items
            .get(layer as usize)
            .ok_or_else(|| error("Missing pivot mesh"))?;
        let id = item.id;
        let mut values = [0.; FRAME_VALUES];
        for (value, raw) in values.iter_mut().zip(record[4..].as_chunks::<8>().0) {
            *value = f64::from_be_bytes(*raw);
            if !value.is_finite() {
                return Err(error("Non-finite pivot placement"));
            }
        }
        let [px, py, pz, x, y, z] = values;
        let axes = DMat3::from_euler(glam::EulerRot::XYZ, x, y, z);
        let frame = crate::item_shear::placed(axes, DVec3::new(px, py, pz));
        set_pivot(&mut candidate.scene, id, frame).map_err(|why| error(&why))?;
    }
    candidate.scene.validate().map_err(|why| error(&why))?;
    Ok(Some(candidate))
}

fn error(message: &str) -> Error {
    Error::new("invalid_pivot_metadata", 0, message)
}
