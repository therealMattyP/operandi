//! The Checker's pictures on the graphics card (graphics/checker_picture.rs).
//!
//! They lie in a storage buffer: the fill shader already reads as many
//! textures as a card has to allow (16). Each place holds one picture at
//! every size, packed one RGBA pixel to a `u32`. The buffer is a stand-in
//! until a view shows a picture, grows a place at a time, and goes again
//! under memory pressure; without it the Checker shows Numbered.
use super::*;
use crate::graphics::checker_picture::{LEVELS, Picture, SIZE, SLOTS};

/// The scene group binding, after the values per point.
pub(crate) const BINDING: u32 = point_values::POLYGONS_BINDING + 1;
/// Pixels of one picture at every size together.
const TEXELS: u32 = (4u32.pow(LEVELS) - 1) / 3;
const PICTURE_BYTES: u64 = TEXELS as u64 * 4;

pub(super) struct CheckerPictures {
    buffer: wgpu::Buffer,
    /// What each place in the buffer holds; its length is the room there is.
    held: Vec<Option<Picture>>,
}

impl CheckerPictures {
    pub fn placeholder(device: &wgpu::Device) -> Self {
        Self::with_room(device, 0)
    }

    fn with_room(device: &wgpu::Device, places: usize) -> Self {
        Self {
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Operandi checker pictures"),
                // A binding can't be empty.
                size: (places as u64 * PICTURE_BYTES).max(4),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            held: vec![None; places],
        }
    }

    pub fn binding(&self) -> wgpu::BindGroupEntry<'_> {
        wgpu::BindGroupEntry {
            binding: BINDING,
            resource: self.buffer.as_entire_binding(),
        }
    }

    fn write(&mut self, queue: &wgpu::Queue, place: usize, picture: Picture) {
        if let Some(pixels) = picture.pixels() {
            let all = pixels.levels.concat();
            let start = place as u64 * PICTURE_BYTES;
            queue.write_buffer(&self.buffer, start, all.as_flattened());
            self.held[place] = Some(picture);
        }
    }
}

pub(super) fn layout_entry() -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding: BINDING,
        ..view_colour::layout_entry()
    }
}

pub(super) fn world_shader() -> String {
    include_str!("checker_pictures.wgsl")
        .replace("{binding}", &BINDING.to_string())
        .replace("{size}", &SIZE.to_string())
        .replace("{levels}", &LEVELS.to_string())
        .replace("{texels}", &TEXELS.to_string())
}

impl ViewportGpu {
    /// Sends the picture `world`'s Checker shows when the card doesn't hold
    /// it. Returns whether the scene group must be rebuilt.
    pub(super) fn sync_checker_pictures(&mut self, world: &WorldDraw) -> bool {
        let shown = world.looks.iter().find(|look| look.checker);
        let Some((picture, place)) =
            shown.and_then(|look| Some((look.checker_picture, look.checker_picture.slot()?)))
        else {
            return false;
        };
        let room = self.checker_pictures.held.len();
        if self.checker_pictures.held.get(place) == Some(&Some(picture)) {
            return false;
        }
        let grow = place >= room;
        if grow {
            debug_assert!(place < SLOTS);
            let more = (place + 1 - room) as u64 * PICTURE_BYTES;
            if more > self.optional_surface_headroom {
                return false;
            }
            self.optional_surface_headroom -= more;
            let larger = CheckerPictures::with_room(&self.state.device, place + 1);
            let before = std::mem::replace(&mut self.checker_pictures, larger);
            for (i, held) in before.held.into_iter().enumerate() {
                if let Some(held) = held {
                    self.checker_pictures.write(&self.state.queue, i, held);
                }
            }
        }
        self.checker_pictures
            .write(&self.state.queue, place, picture);
        // A view's picture of itself doesn't know which pixels a place
        // holds (`card_state`).
        self.changes += 1;
        grow
    }

    /// Memory pressure: the Checker shows Numbered until there is room.
    pub(super) fn drop_checker_pictures(&mut self) -> bool {
        if self.checker_pictures.held.is_empty() {
            return false;
        }
        self.checker_pictures = CheckerPictures::placeholder(&self.state.device);
        self.rebuild_scene_group();
        self.changes += 1;
        true
    }
}

#[cfg(test)]
#[path = "checker_pictures_tests.rs"]
mod tests;
