//! A mesh's session identities, held as one numbered block until something
//! reads them (big-scene speed, fix 1).
//!
//! Every command synchronises the identities of every item. Building a
//! `MeshIdentity` (a list per point, polygon and corner plus an edge map) for
//! each of 17,000 or 100,000 meshes on the first command cost seconds and
//! tens of gigabytes, although only the meshes a tool edits are ever read.
//!
//! A fresh identity is always `MeshIdentity::bootstrap`: consecutive IDs from
//! a start, in a fixed order (points, polygons, corners, then edges in
//! `Mesh::edges` order). So it is fully described by its scope, its first ID,
//! how many IDs it uses and the mesh it was numbered from. `LazyIdentity`
//! keeps just that, and builds the lists the first time anything dereferences
//! it, exactly as `bootstrap` would have. Checks that only need the scope, the
//! highest ID or "does it still fit this mesh" answer from the block.
use crate::identity::{CornerId, EdgeId, FaceId, IdentityScope, MeshIdentity, VertexId};
use crate::{Mesh, MeshSlot, Result, Shared};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};

/// A mesh's identities: an unbuilt bootstrap block, or built lists.
#[derive(Clone)]
pub struct LazyIdentity(Arc<Slot>);

struct Slot {
    /// Set when the identities are a bootstrap block (`LazyIdentity::block`).
    block: Option<Block>,
    /// The lists, built on first read (or given, `From<MeshIdentity>`).
    full: OnceLock<Shared<MeshIdentity>>,
}

struct Block {
    scope: IdentityScope,
    first: u64,
    count: u64,
    /// The mesh the block was numbered from. Its polygons, polygon kinds and
    /// point count fix the layout; point positions play no part. A slot, so
    /// a mesh that rests packed is held packed and isn't opened to be
    /// numbered (huge-scene E3b). Behind a lock so that, once the mesh's
    /// content is packed, the block can let go of its open form through
    /// any holder (`shed_open_copy`, E3c).
    mesh: Mutex<MeshSlot>,
}

impl Block {
    /// The mesh the block was numbered from (a cheap copy of the slot).
    fn mesh(&self) -> MeshSlot {
        self.mesh.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// How many IDs a bootstrap of a mesh uses, remembered per mesh allocation
/// (instances and duplicates share one).
struct IdentityCount(u64);

/// The IDs `MeshIdentity::bootstrap` takes for `mesh`: one per point, polygon,
/// corner and edge. An open slot remembers it per mesh allocation; a slot
/// with a packed form counts from its lists (`MeshSlot::edge_count`
/// remembers the slow part) without opening.
pub(crate) fn id_count(mesh: &MeshSlot) -> u64 {
    if mesh.has_packed() {
        let count = mesh.point_count() + mesh.polygon_count() + mesh.corner_count();
        return (count + mesh.edge_count()) as u64;
    }
    mesh.shared()
        .derived(|m| {
            let corners: usize = m.faces.iter().map(|f| f.vertices.len()).sum();
            IdentityCount((m.vertices.len() + m.faces.len() + corners + m.edges().len()) as u64)
        })
        .0
}

impl LazyIdentity {
    /// The identities `MeshIdentity::bootstrap(mesh, scope, &mut next)` would
    /// give, with `next` at `first`, without building them. The caller has
    /// validated `mesh` and reserved `first..first + id_count(mesh)`.
    pub(crate) fn block(mesh: &MeshSlot, scope: IdentityScope, first: u64) -> Self {
        Self(Arc::new(Slot {
            block: Some(Block {
                scope,
                first,
                count: id_count(mesh),
                mesh: Mutex::new(mesh.clone()),
            }),
            full: OnceLock::new(),
        }))
    }
    /// The lists, built now if this is an unread block.
    fn full(&self) -> &Shared<MeshIdentity> {
        self.0.full.get_or_init(|| {
            let b = self
                .0
                .block
                .as_ref()
                .expect("an identity without lists is a block");
            // Reading the lists is a real read: a packed mesh opens here.
            let slot = b.mesh();
            let mesh = slot.shared();
            let ids = Shared::new(numbered(mesh, b.scope, b.first));
            // Numbered exactly as `bootstrap` numbers a validated mesh, which
            // passes `validate_layout` by construction.
            ids.record_checked_against(mesh);
            ids
        })
    }
    /// An unread block (no lists built yet).
    fn unread(&self) -> Option<&Block> {
        self.0
            .block
            .as_ref()
            .filter(|_| self.0.full.get().is_none())
    }
    /// Whether the lists have been built (or were given).
    pub fn is_built(&self) -> bool {
        self.0.full.get().is_some()
    }
    /// True when both handles share one identity (a clone of the other).
    pub fn same(a: &Self, b: &Self) -> bool {
        Arc::ptr_eq(&a.0, &b.0)
    }
    pub fn scope(&self) -> IdentityScope {
        match &self.0.block {
            Some(b) => b.scope,
            None => self.full().scope,
        }
    }
    /// The highest ID these identities hold, 0 for none.
    pub(crate) fn max_id(&self) -> u64 {
        if let Some(b) = &self.0.block {
            return if b.count == 0 {
                0
            } else {
                b.first + b.count - 1
            };
        }
        *self.full().derived(|ids| {
            ids.vertices
                .iter()
                .map(|x| x.0)
                .chain(ids.faces.iter().map(|x| x.0))
                .chain(ids.corners.iter().flatten().map(|x| x.0))
                .chain(ids.edges.values().map(|x| x.0))
                .max()
                .unwrap_or(0)
        })
    }
    /// `MeshIdentity::validate` against `mesh`, answered from the block when
    /// `mesh` has the layout the block was numbered from.
    pub fn validate_shared(&self, mesh: &Shared<Mesh>) -> Result<()> {
        if let Some(b) = &self.0.block
            && b.mesh()
                .open_handle()
                .is_some_and(|from| same_layout(from, mesh))
        {
            return mesh.validate();
        }
        self.full().validate_shared(mesh)
    }
    /// `validate_shared` for an item's mesh slot: answered from the block
    /// without opening a packed slot when it has the block's layout.
    pub fn validate_slot(&self, mesh: &MeshSlot) -> Result<()> {
        if let Some(b) = &self.0.block
            && MeshSlot::same_polygons(&b.mesh(), mesh)
        {
            return mesh.validate();
        }
        self.full().validate_shared(mesh.shared())
    }
    /// Remembers that these identities passed against `mesh`.
    pub(crate) fn record_checked_against(&self, mesh: &Shared<Mesh>) {
        self.full().record_checked_against(mesh);
    }
    /// The same identities for `mesh`, which has the same layout with points
    /// moved: an unread block is renumbered from nothing, so it stays unread
    /// and lets go of the old point list.
    pub(crate) fn moved_to(&self, mesh: &MeshSlot) -> Self {
        if let Some(b) = self.unread() {
            return Self(Arc::new(Slot {
                block: Some(Block {
                    scope: b.scope,
                    first: b.first,
                    count: b.count,
                    mesh: Mutex::new(mesh.clone()),
                }),
                full: OnceLock::new(),
            }));
        }
        self.record_checked_against(mesh.shared());
        self.clone()
    }
    /// Lets go of the open form of the mesh the block was numbered from,
    /// once that content has a packed form (`MeshSlot::has_spare_open`):
    /// every holder of these identities, undo steps included, then stops
    /// keeping it alive. True when it let one go.
    pub(crate) fn shed_open_copy(&self) -> bool {
        let Some(b) = &self.0.block else {
            return false;
        };
        let mut mesh = b.mesh.lock().unwrap_or_else(|e| e.into_inner());
        if !mesh.has_spare_open() {
            return false;
        }
        // A copy of a slot with a packed form is packed (`MeshSlot::clone`).
        *mesh = mesh.clone();
        true
    }
}

/// Whether `b`'s identities fit `a`'s exactly: the same polygons, point count
/// and polygon kinds (what `validate_layout` and the edge set read).
fn same_layout(a: &Shared<Mesh>, b: &Shared<Mesh>) -> bool {
    Shared::same(a, b)
        || (Shared::same(&a.faces, &b.faces)
            && a.vertices.len() == b.vertices.len()
            && (Shared::same(&a.attributes, &b.attributes)
                || a.attributes.representations == b.attributes.representations))
}

/// `MeshIdentity::bootstrap`'s numbering, from `first`, for a mesh already
/// validated.
fn numbered(mesh: &Mesh, scope: IdentityScope, first: u64) -> MeshIdentity {
    let mut next = first;
    let mut take = || {
        let id = next;
        next += 1;
        id
    };
    let vertices: Vec<VertexId> = mesh.vertices.iter().map(|_| VertexId(take())).collect();
    let faces: Vec<FaceId> = mesh.faces.iter().map(|_| FaceId(take())).collect();
    let corners = mesh
        .faces
        .iter()
        .map(|f| f.vertices.iter().map(|_| CornerId(take())).collect())
        .collect();
    let edges: BTreeMap<_, _> = mesh
        .edges()
        .into_iter()
        .map(|(a, b)| {
            let (a, b) = (vertices[a as usize], vertices[b as usize]);
            (if a < b { (a, b) } else { (b, a) }, EdgeId(take()))
        })
        .collect();
    MeshIdentity {
        scope,
        vertices,
        logical_faces: faces.clone(),
        faces,
        corners,
        edges,
        layout: mesh.faces.iter().map(|f| f.vertices.clone()).collect(),
    }
}

impl std::ops::Deref for LazyIdentity {
    type Target = MeshIdentity;
    fn deref(&self) -> &MeshIdentity {
        self.full()
    }
}
/// Changing identities in place (tests, and tools that edit a copy) builds
/// them first and leaves plain lists, which no longer claim to be a block.
impl std::ops::DerefMut for LazyIdentity {
    fn deref_mut(&mut self) -> &mut MeshIdentity {
        let full = self.full().clone();
        *self = full.into();
        let slot = Arc::get_mut(&mut self.0).expect("a fresh slot is unique");
        slot.full.get_mut().expect("lists were just set")
    }
}
impl From<MeshIdentity> for LazyIdentity {
    fn from(ids: MeshIdentity) -> Self {
        Shared::new(ids).into()
    }
}
impl From<Shared<MeshIdentity>> for LazyIdentity {
    fn from(ids: Shared<MeshIdentity>) -> Self {
        let full = OnceLock::new();
        let _ = full.set(ids);
        Self(Arc::new(Slot { block: None, full }))
    }
}
impl PartialEq for LazyIdentity {
    fn eq(&self, other: &Self) -> bool {
        if Arc::ptr_eq(&self.0, &other.0) {
            return true;
        }
        // Two unread blocks: a scope's generation is never reused, so the
        // same scope, start and size are the same identities.
        if let (Some(a), Some(b)) = (self.unread(), other.unread()) {
            return a.scope == b.scope && a.first == b.first && a.count == b.count;
        }
        **self.full() == **other.full()
    }
}
impl Eq for LazyIdentity {}
impl std::fmt::Debug for LazyIdentity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        (**self.full()).fmt(f)
    }
}
impl serde::Serialize for LazyIdentity {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        (**self.full()).serialize(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;

    fn scope(generation: u64) -> IdentityScope {
        IdentityScope {
            process: 1,
            epoch: 1,
            item: 1,
            generation,
        }
    }

    #[test]
    fn a_block_builds_exactly_the_bootstrap() {
        let mesh: Shared<Mesh> = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 2).unwrap().into();
        let mut next = 41;
        let fresh = MeshIdentity::bootstrap(&mesh, scope(3), &mut next).unwrap();
        let block = LazyIdentity::block(&mesh.clone().into(), scope(3), 41);
        assert_eq!(
            41 + id_count(&mesh.clone().into()),
            next,
            "the block reserves what bootstrap takes"
        );
        assert_eq!(block.max_id(), next - 1);
        assert_eq!(block.scope(), scope(3));
        assert_eq!(*block, fresh);
        assert_eq!(block.max_id(), next - 1, "the same once built");
    }

    #[test]
    fn blocks_compare_without_building() {
        let mesh: Shared<Mesh> = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap().into();
        let slot: MeshSlot = mesh.clone().into();
        let a = LazyIdentity::block(&slot, scope(1), 1);
        let b = LazyIdentity::block(&slot, scope(1), 1);
        let c = LazyIdentity::block(&slot, scope(2), 1);
        assert_eq!(a, b);
        assert_ne!(a, c);
        mesh.validate().unwrap();
        a.validate_shared(&mesh).unwrap();
        let mut moved = (*mesh).clone();
        moved.vertices[0] += DVec3::X;
        let moved: MeshSlot = moved.into();
        let a2 = a.moved_to(&moved);
        a2.validate_slot(&moved).unwrap();
        a2.validate_shared(moved.shared()).unwrap();
        assert_eq!(a2, a);
        // Checked per block: a process-wide count raced with other tests.
        for ids in [&a, &b, &c, &a2] {
            assert!(!ids.is_built(), "nothing was built");
        }
        // A block equals the same identities given as lists.
        let mut next = 1;
        let lists: LazyIdentity = MeshIdentity::bootstrap(&mesh, scope(1), &mut next)
            .unwrap()
            .into();
        assert_eq!(a, lists);
    }

    #[test]
    fn a_changed_layout_is_checked_in_full() {
        let mesh: Shared<Mesh> = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap().into();
        let block = LazyIdentity::block(&mesh.clone().into(), scope(1), 1);
        let mut fewer = (*mesh).clone();
        fewer.faces.pop();
        assert!(block.validate_slot(&fewer.clone().into()).is_err());
        assert!(block.validate_shared(&fewer.into()).is_err());
    }

    /// A mesh that rests packed is numbered, compared and checked from
    /// its packed lists (huge-scene E3b): nothing opens it until the
    /// lists are read, and then they are the bootstrap's.
    #[test]
    fn a_packed_mesh_is_numbered_without_opening_it() {
        // A 64 × 32 sphere, 2,048 polygons: past `PACK_MIN_POLYGONS`.
        let sphere = crate::radial::RadialParameters {
            radius: DVec3::ONE,
            sides: 64,
            segments: 32,
        };
        let mesh = crate::radial::globe_geometry(DVec3::ZERO, sphere).unwrap();
        let mut next = 7;
        let fresh = MeshIdentity::bootstrap(&mesh, scope(2), &mut next).unwrap();
        let mut slot = MeshSlot::new(mesh.clone());
        assert!(slot.pack());
        let opens = crate::mesh_slot::read_opens();
        assert_eq!(7 + id_count(&slot), next, "counted from the packed lists");
        let block = LazyIdentity::block(&slot, scope(2), 7);
        block.validate_slot(&slot).unwrap();
        let copy = slot.clone();
        block.validate_slot(&copy).unwrap();
        assert_eq!(crate::mesh_slot::read_opens(), opens, "nothing opened");
        assert!(!block.is_built());
        // A different layout is checked in full, which reads the lists.
        let mut fewer = MeshSlot::new({
            let mut m = mesh.clone();
            m.faces.pop();
            m
        });
        assert!(fewer.pack());
        assert!(block.validate_slot(&fewer).is_err());
        assert_eq!(*block, fresh, "read, the lists are the bootstrap's");
    }
}
