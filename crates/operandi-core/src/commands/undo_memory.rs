//! What the undo history really holds in memory (hidden-limits sweep A1).
//!
//! The history used to count only `size_of::<Item>()` per item per step, so
//! a mesh's points and polygons were never counted: 100 edits of a 5M
//! polygon scan kept about 100 versions of about 1 GB each, and the app ran
//! out of memory instead of trimming. Here each step is charged the bytes
//! of the mesh data only it keeps alive. Copies share data (a point move
//! keeps the old polygons, a checkpoint shares unchanged meshes), so every
//! allocation is counted once: walking the history from the newest step
//! back, a step pays for allocations not already held by the scene, the
//! redo list or a newer step. Trimming the oldest step then frees about
//! what it was charged. The scene's own data (animation, shader tree,
//! materials, images) is counted the same way in undo_memory/scene_data.rs.
use crate::{Face, Item, MeshAttributes, MeshSlot, MeshView, NormalRow, Scene, Shared};
use glam::{DVec2, DVec3, DVec4};
use std::collections::{BTreeMap, HashSet};
use std::mem::size_of;

mod scene_data;

/// The bytes of one polygon list, remembered per allocation.
struct FaceBytes(usize);
/// The bytes of one mesh's UV maps, remembered per allocation.
struct UvBytes(usize);
/// The bytes of one mesh's attributes, remembered per allocation.
struct AttributeBytes(usize);

fn faces_bytes(faces: &Shared<Vec<Face>>) -> usize {
    faces
        .derived(|faces| {
            FaceBytes(
                faces.capacity() * size_of::<Face>()
                    + faces
                        .iter()
                        .map(|f| {
                            f.vertices.capacity() * 4
                                + f.uv
                                    .as_ref()
                                    .map_or(0, |u| u.capacity() * size_of::<DVec2>())
                        })
                        .sum::<usize>(),
            )
        })
        .0
}

type UvMaps = std::collections::BTreeMap<String, Vec<Vec<Option<DVec2>>>>;

fn uv_bytes(maps: &Shared<UvMaps>) -> usize {
    maps.derived(|maps| {
        UvBytes(
            maps.values()
                .map(|map| {
                    map.capacity() * size_of::<Vec<Option<DVec2>>>()
                        + map
                            .iter()
                            .map(|f| f.capacity() * size_of::<Option<DVec2>>())
                            .sum::<usize>()
                })
                .sum(),
        )
    })
    .0
}

/// The heap bytes of a mesh's attributes: normals, weights, colours,
/// morphs, typed maps, sets and the rest (huge-scene B3). Only
/// `size_of::<MeshAttributes>()` was counted before, so a step that kept
/// its own copy of a mesh's normals was charged almost nothing and undo
/// held far more than its budget.
fn attribute_bytes(attributes: &Shared<MeshAttributes>) -> usize {
    attributes
        .derived(|a| {
            AttributeBytes(
                size_of::<MeshAttributes>()
                    + typed_map_bytes(&a.typed_maps)
                    + set_bytes(a)
                    + corner_map_bytes(a)
                    + point_map_bytes(a)
                    + list_bytes(a),
            )
        })
        .0
}

/// Most entries a node of the standard library's B-tree holds.
const BTREE_NODE_ENTRIES: usize = 11;
/// Entries per B-tree node on average: a tree built in order (`collect`)
/// has full nodes, one grown by inserts about half full; 8 sits between,
/// and keeps the undo probe within its 20% (`undo_bytes_match_growth`).
const BTREE_ENTRIES_PER_NODE: usize = 8;
/// A B-tree node's own fields beside its entries: parent link, its place
/// in the parent and its length.
const BTREE_NODE_FIELDS: usize = 16;

/// The nodes of a B-tree of `len` entries of `K` and `V`, estimated (the
/// standard library doesn't say).
fn btree_bytes<K, V>(len: usize) -> usize {
    let node = BTREE_NODE_ENTRIES * (size_of::<K>() + size_of::<V>()) + BTREE_NODE_FIELDS;
    len.div_ceil(BTREE_ENTRIES_PER_NODE) * node
}

/// A map by name: its nodes, the names, and `value` of each entry.
fn named<V>(map: &BTreeMap<String, V>, value: impl Fn(&V) -> usize) -> usize {
    btree_bytes::<String, V>(map.len())
        + map
            .iter()
            .map(|(name, v)| name.capacity() + value(v))
            .sum::<usize>()
}

/// A list of rows: the list, and each row's own list.
fn rows<T>(rows: &Vec<Vec<T>>) -> usize {
    rows.capacity() * size_of::<Vec<T>>()
        + rows
            .iter()
            .map(|r| r.capacity() * size_of::<T>())
            .sum::<usize>()
}

fn typed_map_bytes(maps: &BTreeMap<String, crate::TypedMap>) -> usize {
    named(maps, |m| {
        m.kind.capacity()
            + btree_bytes::<u32, Vec<f64>>(m.points.len())
            + m.points
                .values()
                .map(|v| v.capacity() * size_of::<f64>())
                .sum::<usize>()
            + rows(&m.corners)
            + m.corners
                .iter()
                .flatten()
                .flatten()
                .map(|v| v.capacity() * size_of::<f64>())
                .sum::<usize>()
    })
}

/// Selection sets and their groups.
fn set_bytes(a: &MeshAttributes) -> usize {
    named(&a.vertex_sets, |s| btree_bytes::<u32, ()>(s.len()))
        + named(&a.polygon_sets, |s| btree_bytes::<u32, ()>(s.len()))
        + named(&a.edge_sets, |s| btree_bytes::<(u32, u32), ()>(s.len()))
        + named(&a.set_groups, |g| {
            g.capacity() * size_of::<crate::SetRef>()
                + g.iter().map(|r| r.name.capacity()).sum::<usize>()
        })
        + btree_bytes::<u32, ()>(a.degenerate_faces.len())
}

/// Maps with a value per polygon corner: normals, weights, colours, UV
/// records.
fn corner_map_bytes(a: &MeshAttributes) -> usize {
    named(&a.corner_normals, |r| {
        r.capacity() * size_of::<NormalRow>() + r.iter().map(normal_row_heap).sum::<usize>()
    }) + named(&a.corner_weights, rows)
        + named(&a.corner_colors, rows)
        + named(&a.uv_records, rows)
}

/// A normal row's own heap block: rows of up to four corners are kept
/// inside the row (normal_rows.rs `INLINE_CORNERS`); a longer one is a
/// list of its own. A row whose corners don't fit in the row's own size
/// is on the heap.
fn normal_row_heap(row: &NormalRow) -> usize {
    let corners = row.len() * size_of::<crate::CornerNormal>();
    if corners > size_of::<NormalRow>() {
        corners
    } else {
        0
    }
}

/// Maps with a value per point: UVs, morphs, weights, colours.
fn point_map_bytes(a: &MeshAttributes) -> usize {
    named(&a.point_uvs, |m| btree_bytes::<u32, DVec2>(m.len()))
        + named(&a.relative_morphs, |m| btree_bytes::<u32, DVec3>(m.len()))
        + named(&a.point_weights, |m| btree_bytes::<u32, f64>(m.len()))
        + named(&a.point_colors, |m| btree_bytes::<u32, DVec4>(m.len()))
}

/// The plain per-polygon and per-edge lists, and the rest.
fn list_bytes(a: &MeshAttributes) -> usize {
    named(&a.extrude_edge_uses, |v| {
        v.capacity() * size_of::<[u32; 3]>()
    }) + a.smoothing_labels.capacity() * size_of::<Option<String>>()
        + a.smoothing_labels
            .iter()
            .flatten()
            .map(String::capacity)
            .sum::<usize>()
        + a.representations.capacity() * size_of::<crate::PolygonRepresentation>()
        + a.creases.capacity() * size_of::<crate::MeshCrease>()
        + a.normal_map_order.capacity() * size_of::<String>()
        + a.normal_map_order
            .iter()
            .map(String::capacity)
            .sum::<usize>()
        + a.solid_sketch
            .as_ref()
            .map_or(0, |_| size_of::<crate::solid_sketch_store::StoredSketch>())
        + a.current_uv_map.as_ref().map_or(0, String::capacity)
}

/// True when both slots hold the same mesh in the same memory. Copies of
/// one packed mesh have the same stamp, but each opens a mesh of its own
/// when it is read.
fn same_memory(a: &MeshSlot, b: &MeshSlot) -> bool {
    MeshSlot::same(a, b)
        && match (a.open_handle(), b.open_handle()) {
            (Some(a), Some(b)) => Shared::same(a, b),
            (None, None) => true,
            _ => false,
        }
}

/// The allocations already counted.
pub(crate) struct Tally<'a> {
    stamps: HashSet<u64>,
    shared: HashSet<usize>,
    /// The current scene while its items are still to be walked: see
    /// `need_root`.
    root: Option<&'a Scene>,
    /// Take no short way: the current scene is walked first and every
    /// list item by item. What debug builds hold the short ways against.
    thorough: bool,
}

impl<'a> Tally<'a> {
    /// A tally for the history of `root`, the current scene. Nothing the
    /// current scene holds is charged to a step.
    fn of(root: &'a Scene) -> Self {
        let mut tally = Self {
            stamps: HashSet::new(),
            shared: HashSet::new(),
            root: Some(root),
            thorough: false,
        };
        tally.shared.insert(root.items.addr());
        scene_data::count_root(&mut tally.shared, root);
        tally
    }

    /// `of`, taking no short way.
    fn thorough(root: &'a Scene) -> Self {
        let mut tally = Self::of(root);
        tally.thorough = true;
        tally.need_root();
        tally
    }

    /// Walks the current scene's items, the first time something asks
    /// whether the current scene holds an allocation too. That walk looks
    /// at every item and its mesh, which for 100,000 items cost more than
    /// the rest of a command, and a history whose steps name the few
    /// items they changed (`add_scene`) and changed no mesh never asks
    /// (huge-scene D7).
    fn need_root(&mut self) {
        if let Some(root) = self.root.take() {
            for i in 0..root.items.len() {
                self.add_item(root, i, None);
            }
        }
    }

    /// `add_scene`, with the scene's own data (scene_data.rs).
    fn add_step_scene(&mut self, scene: &Scene, previous: &Scene) -> usize {
        scene_data::add(&mut self.shared, scene, previous) + self.add_scene(scene, Some(previous))
    }

    /// Counts `scene`'s allocations not seen yet and returns their bytes.
    /// `previous` is the scene walked just before: items whose mesh is the
    /// same slot at the same place are skipped without hashing, which keeps
    /// a history of big multi-item scenes cheap to walk.
    pub(crate) fn add_scene(&mut self, scene: &Scene, previous: Option<&Scene>) -> usize {
        // Scenes share an item list until one of them changes an item
        // (stamped_items.rs), so a list is charged, and walked, once.
        if !self.shared.insert(scene.items.addr()) {
            return 0;
        }
        // The list holds a handle per item; an item's data is shared by
        // every list that hasn't changed that item (`Item`), so it is
        // charged once too.
        let mut bytes = scene.items.capacity() * size_of::<Item>();
        // A list that knows which items were touched since `previous`, or
        // the other way round (the trail in stamped_items.rs), has every
        // other item in common with it: only the touched ones are looked
        // at, so a long history of a scene with very many items is walked
        // by its changes, not by its size (huge-scene D7). Unless one of
        // the two lists had its items swapped for equal ones since, which
        // is other memory that the trail doesn't name (`replaced_since`).
        let touched = previous.filter(|_| !self.thorough).and_then(|p| {
            scene
                .items
                .replaced_since(&p.items)
                .or_else(|| p.items.replaced_since(&scene.items))
        });
        match touched {
            Some(touched) => {
                for &i in touched {
                    bytes += self.add_item(scene, i as usize, previous);
                }
            }
            None => {
                self.need_root();
                for i in 0..scene.items.len() {
                    bytes += self.add_item(scene, i, previous);
                }
            }
        }
        bytes
    }

    /// `add_scene` for the item at `i`.
    fn add_item(&mut self, scene: &Scene, i: usize, previous: Option<&Scene>) -> usize {
        let Some(item) = scene.items.get(i) else {
            return 0;
        };
        let before = previous.and_then(|p| p.items.get(i));
        // The same item as in the scene walked just before: counted there,
        // and known without a look in the set.
        let same = !self.thorough && before.is_some_and(|b| Item::same(b, item));
        // Nor is the current scene's own item charged, while the current
        // scene is still to be walked: a step can put back the item that
        // a newer one changed.
        let current = self.root.and_then(|root| root.items.get(i));
        if same || current.is_some_and(|c| Item::same(c, item)) || !self.shared.insert(item.addr())
        {
            return 0;
        }
        let mut bytes = size_of::<crate::ItemData>();
        if !before.is_some_and(|b| same_memory(&b.mesh, &item.mesh)) {
            // Another item of the current scene may share this mesh.
            self.need_root();
            bytes += self.add_mesh(&item.mesh);
        }
        bytes
    }

    fn add_mesh(&mut self, slot: &MeshSlot) -> usize {
        let first = self.stamps.insert(slot.stamp());
        match slot.read() {
            MeshView::Packed(packed) => {
                if first {
                    packed.heap_bytes()
                } else {
                    0
                }
            }
            MeshView::Open(_) => {
                let open = slot.open_handle().expect("an open view has an open form");
                let mut bytes = 0;
                if self.shared.insert(open.addr()) {
                    bytes += open.vertices.capacity() * size_of::<glam::DVec3>()
                        + size_of::<crate::Mesh>();
                }
                if self.shared.insert(open.faces.addr()) {
                    bytes += faces_bytes(&open.faces);
                }
                if self.shared.insert(open.uv_maps.addr()) {
                    bytes += uv_bytes(&open.uv_maps);
                }
                if self.shared.insert(open.attributes.addr()) {
                    bytes += attribute_bytes(&open.attributes);
                }
                bytes
            }
        }
    }
}

/// Each undo step's charge, oldest first (see the module comment), and the
/// bytes the current scene and the redo list hold, which aren't charged.
pub(crate) fn step_costs(
    scene: &Scene,
    undo: &[std::sync::Arc<crate::Checkpoint>],
    redo: &[std::sync::Arc<crate::Checkpoint>],
) -> Vec<usize> {
    let quick = || step_costs_with(Tally::of(scene), scene, undo, redo);
    let costs = quick();
    // Huge-scene D4, here too: in debug builds, so in every test run, the
    // short ways are held against the walk that takes none. Another thread
    // may read a packed mesh, and so open it, between the two walks; a real
    // difference is there every time.
    let thorough = || step_costs_with(Tally::thorough(scene), scene, undo, redo);
    debug_assert!(
        costs == thorough() || (1..WALK_TRIES).any(|_| quick() == thorough()),
        "the undo memory count missed something"
    );
    costs
}

/// How often debug builds compare the two walks before they call it a
/// miscount (`step_costs`).
const WALK_TRIES: usize = 3;

fn step_costs_with<'a>(
    mut tally: Tally<'a>,
    scene: &'a Scene,
    undo: &'a [std::sync::Arc<crate::Checkpoint>],
    redo: &'a [std::sync::Arc<crate::Checkpoint>],
) -> Vec<usize> {
    let mut previous = scene;
    for step in redo {
        tally.add_step_scene(&step.before, previous);
        tally.add_step_scene(&step.after, &step.before);
        previous = &step.after;
    }
    let mut previous = scene;
    let mut costs: Vec<usize> = undo
        .iter()
        .rev()
        .map(|step| {
            let cost = tally.add_step_scene(&step.after, previous)
                + tally.add_step_scene(&step.before, &step.after);
            previous = &step.before;
            cost
        })
        .collect();
    costs.reverse();
    costs
}
