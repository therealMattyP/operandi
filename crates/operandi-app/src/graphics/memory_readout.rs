//! Where this process's memory goes, by category (huge-scene guardrails
//! G4, 2026-12-06): the scene's points, polygons, UV and normal maps and
//! other attributes, packed meshes, the undo history, the viewport's
//! CPU-side drawing lists, the picking trees, stored subdivision
//! surfaces and the card, against what
//! the system says the process holds. What no category explains shows as
//! "unaccounted", so a new big holder can't hide.
//!
//! `operandi.debug.memory` prints it (status line and the log); the
//! big-scene probe and the huge-scene test print it as a PERF line.
//!
//! Each shared allocation is counted once (instances, undo copies and the
//! scene share meshes). Sizes are capacities: what the allocator holds,
//! not what is in use. Map and set nodes count their keys and values, not
//! the tree's own bookkeeping, so attributes read a little low.
use crate::graphics::process_memory::{self, MB};
use crate::*;
use operandi_core::{Face, MeshAttributes, MeshView, Shared};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::mem::size_of;

/// One readout: bytes per category, and the process's own figure.
#[derive(Clone, Debug, Default)]
pub(crate) struct Readout {
    pub rows: Vec<(&'static str, u64)>,
    /// What the system says the process holds now
    /// (graphics/process_memory.rs `Reading::now`).
    pub process: u64,
    /// Viewport mesh lists and depth-peeling allocations. On a computer that
    /// shares graphics memory, this is also included in `process`.
    pub card: u64,
}

impl Readout {
    /// All categories together.
    pub fn counted(&self) -> u64 {
        self.rows.iter().map(|r| r.1).sum()
    }

    /// One line: `name=MB` per category, then the process figure and what
    /// no category explains.
    pub fn line(&self) -> String {
        let mut out: Vec<String> = self
            .rows
            .iter()
            .map(|(name, bytes)| format!("{name}_mb={:.0}", *bytes as f64 / MB))
            .collect();
        out.push(format!("counted_mb={:.0}", self.counted() as f64 / MB));
        out.push(format!(
            "{}_mb={:.0}",
            process_memory::NOW_NAME,
            self.process as f64 / MB
        ));
        out.push(format!(
            "unaccounted_mb={:.0}",
            (self.process as f64 - self.counted() as f64) / MB
        ));
        out.push(format!("card_held_mb={:.0}", self.card as f64 / MB));
        out.join(" ")
    }
}

/// The scene's mesh data by category, each allocation once.
#[derive(Default)]
struct MeshCensus {
    seen: HashSet<usize>,
    stamps: HashSet<u64>,
    points: u64,
    polygons: u64,
    uv_maps: u64,
    normal_maps: u64,
    attributes: u64,
    packed: u64,
}

fn vec_bytes<T>(v: &Vec<T>) -> u64 {
    (v.capacity() * size_of::<T>()) as u64
}

/// A list per polygon (UV, weight and colour maps).
fn rows_bytes<T>(rows: &Vec<Vec<T>>) -> u64 {
    vec_bytes(rows) + rows.iter().map(vec_bytes).sum::<u64>()
}

/// A map keyed by name: each entry's key, value and name text.
fn named<V>(map: &BTreeMap<String, V>, value: impl Fn(&V) -> u64) -> u64 {
    map.iter()
        .map(|(k, v)| (size_of::<String>() + size_of::<V>() + k.capacity()) as u64 + value(v))
        .sum()
}

fn set_bytes<T>(set: &BTreeSet<T>) -> u64 {
    (set.len() * size_of::<T>()) as u64
}

fn map_bytes<K, V>(map: &BTreeMap<K, V>) -> u64 {
    (map.len() * (size_of::<K>() + size_of::<V>())) as u64
}

fn faces_bytes(faces: &[Face], capacity: usize) -> u64 {
    (capacity * size_of::<Face>()) as u64
        + faces
            .iter()
            .map(|f| {
                (f.vertices.capacity() * 4
                    + f.uv
                        .as_ref()
                        .map_or(0, |u| u.capacity() * size_of::<glam::DVec2>())
                    + f.material.capacity()
                    + f.part.as_ref().map_or(0, String::capacity)
                    + f.material_label.as_ref().map_or(0, String::capacity)) as u64
            })
            .sum::<u64>()
}

/// A normal row's own heap block, when its corners don't fit inline.
fn normal_row_bytes(row: &operandi_core::NormalRow) -> u64 {
    let start = std::ptr::from_ref(row) as usize;
    let data = row.as_ptr() as usize;
    let inline = data >= start && data < start + size_of::<operandi_core::NormalRow>();
    if inline {
        0
    } else {
        std::mem::size_of_val(&row[..]) as u64
    }
}

impl MeshCensus {
    /// Counts `shared`'s block once; false when it was counted already.
    fn first<T>(&mut self, shared: &Shared<T>) -> bool {
        self.seen.insert(shared.addr())
    }

    fn add_slot(&mut self, slot: &operandi_core::MeshSlot) {
        if !self.stamps.insert(slot.stamp()) {
            return;
        }
        match slot.read() {
            MeshView::Packed(packed) => self.packed += packed.heap_bytes() as u64,
            MeshView::Open(_) => {
                let open = slot.shared();
                if self.first(open) {
                    self.points +=
                        vec_bytes(&open.vertices) + size_of::<operandi_core::Mesh>() as u64;
                }
                if self.first(&open.faces) {
                    self.polygons += faces_bytes(&open.faces, open.faces.capacity());
                }
                if self.first(&open.uv_maps) {
                    self.uv_maps += named(&open.uv_maps, rows_bytes);
                }
                if self.first(&open.attributes) {
                    self.add_attributes(&open.attributes);
                }
            }
        }
    }

    fn add_attributes(&mut self, a: &MeshAttributes) {
        self.normal_maps += named(&a.corner_normals, |rows| {
            vec_bytes(rows) + rows.iter().map(normal_row_bytes).sum::<u64>()
        });
        self.uv_maps += named(&a.point_uvs, map_bytes) + named(&a.uv_records, rows_bytes);
        self.attributes += size_of::<MeshAttributes>() as u64
            + named(&a.typed_maps, |_| 0)
            + named(&a.vertex_sets, set_bytes)
            + named(&a.polygon_sets, set_bytes)
            + named(&a.edge_sets, set_bytes)
            + named(&a.set_groups, vec_bytes)
            + named(&a.corner_weights, rows_bytes)
            + named(&a.corner_colors, rows_bytes)
            + named(&a.extrude_edge_uses, vec_bytes)
            + named(&a.relative_morphs, map_bytes)
            + vec_bytes(&a.smoothing_labels)
            + vec_bytes(&a.representations)
            + vec_bytes(&a.creases)
            + named(&a.point_weights, map_bytes)
            + named(&a.point_colors, map_bytes)
            + set_bytes(&a.degenerate_faces);
    }
}

impl Operandi {
    /// Where the memory goes now (see the module notes).
    pub(crate) fn memory_readout(&self) -> Readout {
        let mut census = MeshCensus::default();
        for item in &self.editor.scene.items {
            census.add_slot(&item.mesh);
        }
        let items = (self.editor.scene.items.capacity() * size_of::<operandi_core::Item>()) as u64;
        // gpu_scene.rs `Resident::bytes`: the CPU-side lists each shared
        // geometry keeps, counted once.
        let drawing = self.resident_cache.bytes();
        // A card without memory of its own (Apple silicon, a chip in the
        // processor, a software renderer) keeps the viewport's buffers in
        // the process's memory: they count here. A card of its own
        // doesn't (gpu_memory.rs draws the same line).
        let card = self
            .viewport_gpu
            .as_ref()
            .map_or(0, |g| g.held_bytes() + g.peel_bytes());
        let shared = self.viewport_gpu.as_ref().is_some_and(|g| {
            g.state.adapter.get_info().device_type != egui_wgpu::wgpu::DeviceType::DiscreteGpu
        });
        Readout {
            rows: vec![
                ("app_start", START.get().copied().unwrap_or(0)),
                ("points", census.points),
                ("polygons", census.polygons),
                ("uv_maps", census.uv_maps),
                ("normal_maps", census.normal_maps),
                ("other_attributes", census.attributes),
                ("packed_meshes", census.packed),
                ("items", items),
                ("undo_history", self.editor.undo_memory_bytes() as u64),
                ("drawing_lists", drawing),
                ("pick_trees", self.surface_cache.bytes() as u64),
                ("subdivision", self.subdivision_cache.bytes() as u64),
                ("card_shared", if shared { card } else { 0 }),
            ],
            process: process_memory::read().now,
            card,
        }
    }
}

/// What the process held before any scene, once the window and its card
/// were ready: the app's own fixed share (program, libraries, driver,
/// Python, fonts), the readout's `app_start` row. The first call wins.
static START: std::sync::OnceLock<u64> = std::sync::OnceLock::new();

/// Notes `app_start` (see `START`): called at the end of every frame, it
/// reads only the first time (a scene named on the command line may
/// already be in it).
pub(crate) fn note_start() {
    START.get_or_init(|| process_memory::read().now);
}

/// `operandi.debug.memory`: prints the readout to the status line and the
/// log. Quiet: it reads, it changes nothing.
pub(crate) const DEBUG_MEMORY: operandi_core::command_registry::Entry =
    operandi_core::command_registry::script(
        "operandi.debug.memory",
        operandi_core::command_registry::Area::Debug,
        "Memory readout: where this process's memory goes, by category.",
    )
    .operandi()
    .quiet();

pub(crate) fn debug_memory(a: &mut Operandi, _: &operandi_core::command_runtime::Call<'_>) {
    let line = a.memory_readout().line();
    crate::log_ring::log_line!("operandi.debug.memory {line}");
    a.status = line;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_big_mesh_counts_as_points_and_polygons_once() {
        let mut a = Operandi::empty();
        a.run(Command::NewMesh);
        let n = 200u32;
        let mut mesh = operandi_core::Mesh::default();
        for j in 0..=n {
            for i in 0..=n {
                mesh.vertices
                    .push(glam::DVec3::new(f64::from(i), f64::from(j), 0.));
            }
        }
        for j in 0..n {
            for i in 0..n {
                let k = j * (n + 1) + i;
                mesh.faces.push(Face {
                    vertices: vec![k, k + 1, k + n + 2, k + n + 1],
                    uv: None,
                    material: String::new(),
                    smooth: false,
                    part: None,
                    material_label: None,
                });
            }
        }
        a.editor.scene.active_mut().unwrap().mesh = mesh.into();
        let one = a.memory_readout();
        let get = |r: &Readout, name| r.rows.iter().find(|x| x.0 == name).unwrap().1;
        // 201^2 points of 24 bytes; 40,000 polygons of at least 16 bytes
        // of corners each.
        assert!(get(&one, "points") >= 201 * 201 * 24, "{}", one.line());
        assert!(get(&one, "polygons") >= 40_000 * 16, "{}", one.line());
        // An instance shares the mesh: nothing more is counted.
        let id = a.editor.scene.selection.item.unwrap();
        let mut copy = a.editor.scene.item(id).unwrap().clone();
        copy.id = a.editor.scene.next_id;
        a.editor.scene.next_id += 1;
        copy.instance_of = Some(id);
        a.editor.scene.items.push(copy);
        let two = a.memory_readout();
        assert_eq!(get(&one, "points"), get(&two, "points"));
        assert_eq!(get(&one, "polygons"), get(&two, "polygons"));
        assert!(two.line().contains("unaccounted_mb="));
    }

    #[test]
    fn the_debug_command_puts_the_readout_on_the_status_line() {
        let mut a = Operandi::empty();
        a.run(Command::NewMesh);
        assert!(a.run_registered("operandi.debug.memory"));
        assert!(a.status.contains("points_mb="), "{}", a.status);
        assert!(a.status.contains("unaccounted_mb="), "{}", a.status);
    }
}
