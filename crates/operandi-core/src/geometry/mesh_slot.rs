//! Where an item keeps its mesh (stage 2 of the packed-mesh plan).
//!
//! A `MeshSlot` holds a mesh packed (`PackedMesh`), open (today's `Mesh`
//! behind a `Shared` handle), or both: an open copy that matches its packed
//! form exactly.
//!
//! - Reading through `Deref` (`item.mesh.faces`, `&*item.mesh`) gives the
//!   open `Mesh`, opening a packed slot first. That open is allowed but
//!   counted (`read_opens`), so tests can catch code that quietly opens
//!   meshes nobody is editing. Code that only looks at a mesh should use
//!   `read()`, which never opens anything.
//! - Writing through `DerefMut` (`item.mesh.vertices[i] = p`) opens the slot,
//!   drops the packed form (it no longer matches) and takes a new content
//!   stamp. Sharing works as with `Shared<Mesh>`: a slot shared with a
//!   history checkpoint is copied before its first change.
//! - The content stamp changes only when the contents may have changed:
//!   on `DerefMut`, on assigning a new mesh, and never on packing or
//!   opening. Caches can key on it instead of on a pointer.
//!
//! A slot packs when `pack()` is called (Static Mesh items, static_mesh.rs
//! `Scene::pack_static`: nobody edits them, so they stay packed) or when
//! a pack job runs (`pack_job`, for the idle packer, huge-scene E3c). A
//! job packs the content once for every copy of it: the packed form lands
//! in the facts the copies share. A copy of a slot that has a packed form
//! is packed (`Clone`), so `Editor::shed_open_copies` frees the open form
//! from the scene, its undo steps and the element identities alike.
use crate::packed_mesh::{self, MeshRead, PackedMesh, worth_packing};
use crate::{FaceSummary, Mesh, Result, Shared};
use glam::DVec3;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

static NEXT_STAMP: AtomicU64 = AtomicU64::new(1);
thread_local! {
    /// Per thread, so a test's count isn't moved by tests running beside
    /// it in the same program (the counter was process-wide and
    /// `packing_keeps_contents_and_stamp_and_counts_hidden_opens` failed
    /// now and then).
    static READ_OPENS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn next_stamp() -> u64 {
    NEXT_STAMP.fetch_add(1, Ordering::Relaxed)
}

/// How many times a packed slot has been opened only to be read on this
/// thread, since it started. Tests compare it before and after the code
/// they check (each test runs on its own thread).
pub fn read_opens() -> u64 {
    READ_OPENS.with(|n| n.get())
}

/// `OPERANDI_TRACE_OPENS=1` prints where each hidden open comes from
/// (the code that should use `read()` instead), for hunting them down.
fn trace_open() {
    static ON: OnceLock<bool> = OnceLock::new();
    if *ON.get_or_init(|| std::env::var_os("OPERANDI_TRACE_OPENS").is_some()) {
        eprintln!(
            "mesh slot opened to be read:\n{}",
            std::backtrace::Backtrace::force_capture()
        );
    }
}

/// While recording (`record_open_sites`), notes where a slot that holds
/// a packed form was read through `Deref`. Every such read is noted, not
/// only the first one that opens the slot: once something has opened it,
/// later readers would go unseen, and each of them opens it again after
/// the slot is packed anew.
fn note_packed_read() {
    if OPEN_SITES.with_borrow(|s| s.is_none()) {
        return;
    }
    let site = open_site(&std::backtrace::Backtrace::force_capture().to_string());
    OPEN_SITES.with_borrow_mut(|s| {
        if let Some(sites) = s {
            *sites.entry(site).or_default() += 1;
        }
    });
}

thread_local! {
    /// Where packed slots were read through `Deref` on this thread while
    /// recording (`record_open_sites`), with how many each.
    static OPEN_SITES: std::cell::RefCell<Option<std::collections::BTreeMap<String, u64>>> =
        const { std::cell::RefCell::new(None) };
}

/// Starts (or stops) remembering, on this thread, where slots holding a
/// packed form are read through `Deref` (each such read is a hidden open
/// once the slot rests packed), for the hidden-open probe (huge-scene
/// E3a). Slow while on: every such read takes a backtrace.
pub fn record_open_sites(on: bool) {
    OPEN_SITES.with_borrow_mut(|s| *s = on.then(Default::default));
}

/// The sites recorded since the last call (or since recording started):
/// each function that read a slot holding a packed form through `Deref`,
/// with how many times. Recording stays on.
pub fn take_open_sites() -> std::collections::BTreeMap<String, u64> {
    OPEN_SITES.with_borrow_mut(|s| s.as_mut().map(std::mem::take).unwrap_or_default())
}

/// The first frame of a backtrace in this workspace's own code outside
/// this file: the function that read the slot through `Deref`. Frames
/// print as `N: function` (test builds carry no line numbers, so the
/// function names the site). `<A as Trait>::f` frames from std and the
/// slot's own frames are skipped; closure suffixes are dropped so one
/// function is one site.
fn open_site(trace: &str) -> String {
    for line in trace.lines().map(str::trim) {
        let Some((number, function)) = line.split_once(": ") else {
            continue;
        };
        if !number.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let ours = function.contains("operandi_") && !function.contains("mesh_slot");
        let foreign = ["<std::", "<core::", "<alloc::"]
            .iter()
            .any(|p| function.starts_with(p));
        if ours && !foreign {
            return function
                .split("::{closure")
                .next()
                .unwrap_or(function)
                .to_owned();
        }
    }
    "unknown (no frame in the workspace)".to_owned()
}

/// Preview provenance. Stamps identify contents even across Undo and Redo.
#[derive(Clone, Debug)]
pub struct UvChanges {
    pub base: u64,
    pub map: String,
    pub faces: Arc<[usize]>,
}

pub struct MeshSlot {
    /// The open form. Always set unless the slot is packed.
    open: OnceLock<Shared<Mesh>>,
    /// The packed form. When both are set they hold the same contents.
    packed: Option<PackedMesh>,
    /// What every command asks of every mesh (`Facts`), for a slot with
    /// a packed form: answered here, so asking doesn't open it. Copies
    /// of a slot share it, so each fact is worked out once for them all.
    facts: Arc<Facts>,
    stamp: u64,
}

/// What `Scene::validate` and the views ask of a mesh that nobody is
/// editing, each worked out the first time it is asked for. The extent
/// and the summary are read from the packed lists; only `valid` still
/// needs an open copy (a passing one, dropped at once).
#[derive(Default)]
struct Facts {
    valid: OnceLock<Result<()>>,
    uv_changes: OnceLock<UvChanges>,
    extent: OnceLock<(f64, Option<(DVec3, DVec3)>)>,
    summary: OnceLock<Arc<FaceSummary>>,
    edges: OnceLock<usize>,
    /// The packed form, made once for every copy of this content (the
    /// idle packer, `pack_job`, huge-scene E3c). A copy that holds an open
    /// form beside it has a spare open copy (`has_spare_open`), which
    /// copying the slot drops (`Clone`), so undo steps that hold the same
    /// content let go of their open copies too.
    packed: OnceLock<PackedMesh>,
}

/// Packing one slot's content away from the frame: made by
/// [`MeshSlot::pack_job`], run on any thread. The packed form lands in the
/// facts every copy of that content shares, so it reaches the scene and
/// its undo steps without touching them, and an edit made meanwhile (a
/// new stamp, new facts) is never given a packed form that doesn't match.
pub struct PackJob {
    mesh: Shared<Mesh>,
    facts: Arc<Facts>,
}

impl PackJob {
    /// Packs the content. False when it can't be packed (it stays open).
    pub fn run(self) -> bool {
        if self.facts.packed.get().is_some() {
            return true;
        }
        let Ok(packed) = PackedMesh::from_mesh(&self.mesh) else {
            return false;
        };
        // Asked while the open form is here to answer (`Shared` may
        // already remember it), before the packed form is seen.
        self.facts.valid.get_or_init(|| self.mesh.validate());
        // The edge count too, here on the worker: the first command after
        // packing numbers every mesh's identities (`identity_block::
        // id_count`), and counting a packed form's edges sorts its sides.
        // Scene b's 2,000 packed parts made that command take 0.8 s
        // instead of 0.2 s (WinDev, 2026-12-22).
        self.facts.edges.get_or_init(|| self.mesh.edges().len());
        // The same for the bounds and the material summary: the open form
        // remembered its own, and the first frame that asks a freshly
        // packed slot would read all its points and polygons (2,000 parts
        // at once: one 0.29 s frame on WinDev after the first command).
        self.facts
            .extent
            .get_or_init(|| packed_mesh::extent(&packed));
        self.facts
            .summary
            .get_or_init(|| Arc::new(packed_mesh::face_summary(&packed)));
        let _ = self.facts.packed.set(packed);
        true
    }
}

/// A read-only view of a slot's mesh in whichever form it has, without
/// opening it.
#[derive(Clone, Copy)]
pub enum MeshView<'a> {
    Open(&'a Mesh),
    Packed(&'a PackedMesh),
}
impl<'a> MeshView<'a> {
    /// The view as a `MeshRead`, for code written against the trait.
    pub fn as_read(&self) -> &'a dyn MeshRead {
        match *self {
            Self::Open(m) => m,
            Self::Packed(p) => p,
        }
    }
}

impl MeshSlot {
    pub fn new(mesh: impl Into<Shared<Mesh>>) -> Self {
        Self {
            open: OnceLock::from(mesh.into()),
            packed: None,
            facts: Arc::default(),
            stamp: next_stamp(),
        }
    }

    /// A slot holding only `packed`.
    pub fn from_packed(packed: PackedMesh) -> Self {
        Self {
            open: OnceLock::new(),
            packed: Some(packed),
            facts: Arc::default(),
            stamp: next_stamp(),
        }
    }

    /// The content stamp: equal stamps mean equal contents. Packing and
    /// opening keep it; any change gives a new one.
    pub fn stamp(&self) -> u64 {
        self.stamp
    }

    /// UV rows that can differ from a known base. Any mutable access drops
    /// the hint along with the other facts about this content stamp.
    pub fn uv_changes(&self) -> Option<&UvChanges> {
        self.facts.uv_changes.get()
    }

    pub(crate) fn record_uv_changes(&self, changes: UvChanges) {
        self.facts
            .uv_changes
            .set(changes)
            .expect("new UV preview slot");
    }

    /// True when the slot has no open copy (reading it through `Deref`
    /// would open it).
    pub fn is_packed(&self) -> bool {
        self.open.get().is_none()
    }

    /// True when the slot holds a packed form (with or without an open copy).
    pub fn has_packed(&self) -> bool {
        self.packed_form().is_some()
    }

    /// The packed form: the slot's own, or one made for its content by a
    /// pack job (`PackJob`).
    fn packed_form(&self) -> Option<&PackedMesh> {
        self.packed.as_ref().or_else(|| self.facts.packed.get())
    }

    /// A job that packs this slot's content on another thread, for an
    /// open slot big enough to pack (`PACK_MIN_POLYGONS`) whose content has
    /// no packed form yet. Its open form stays until the slot is copied
    /// (`Clone`, `static_mesh::OpenCopySweep`) or packed (`pack`).
    pub fn pack_job(&self) -> Option<PackJob> {
        let open = self.open.get()?;
        if self.packed_form().is_some() || !worth_packing(open) {
            return None;
        }
        Some(PackJob {
            mesh: open.clone(),
            facts: self.facts.clone(),
        })
    }

    /// True when the slot holds a packed form and an open copy beside
    /// it: something read it through `Deref` (or `open()`) and the copy is
    /// still here. `pack()` drops it; so does copying the slot (`Clone`),
    /// which is how a list of items that is shared, and so can't be
    /// changed in place, sheds them (`static_mesh::OpenCopySweep`).
    pub fn has_spare_open(&self) -> bool {
        self.packed_form().is_some() && self.open.get().is_some()
    }

    /// The mesh in whichever form the slot holds, never opening it. The open
    /// form wins when both are present, since it is what tools edit.
    pub fn read(&self) -> MeshView<'_> {
        match (self.open.get(), self.packed_form()) {
            (Some(open), _) => MeshView::Open(open),
            (None, Some(packed)) => MeshView::Packed(packed),
            (None, None) => unreachable!("a mesh slot always holds one form"),
        }
    }

    /// The open form's shared handle when the slot has one, never opening
    /// it.
    pub fn open_handle(&self) -> Option<&Shared<Mesh>> {
        self.open.get()
    }

    /// The open mesh's shared handle, opening a packed slot (counted).
    pub fn shared(&self) -> &Shared<Mesh> {
        if self.packed_form().is_some() {
            note_packed_read();
        }
        self.open.get_or_init(|| {
            READ_OPENS.with(|n| n.set(n.get() + 1));
            trace_open();
            let packed = self
                .packed_form()
                .expect("a mesh slot always holds one form");
            Shared::new(packed.to_mesh())
        })
    }

    /// Opens the slot for editing: drops the packed form and takes a new
    /// stamp. Returns the shared handle so callers can replace it whole.
    pub fn shared_mut(&mut self) -> &mut Shared<Mesh> {
        if self.open.get().is_none() {
            // The slot's own packed form or one a pack job made (a shed
            // copy holds only that). Opening for an edit is expected, so it
            // isn't counted.
            let mesh = self
                .packed_form()
                .expect("a mesh slot always holds one form")
                .to_mesh();
            let _ = self.open.set(Shared::new(mesh));
        }
        self.packed = None;
        self.facts = Arc::default();
        self.stamp = next_stamp();
        self.open.get_mut().expect("opened above")
    }

    /// Packs the slot and drops its open copy. Small meshes (under
    /// `PACK_MIN_POLYGONS`) and meshes that can't be packed stay open.
    /// Returns whether the slot is packed afterwards. Keeps the stamp.
    pub fn pack(&mut self) -> bool {
        if self.packed.is_none() {
            if let Some(job) = self.pack_job()
                && !job.run()
            {
                return false;
            }
            match self.facts.packed.get() {
                Some(packed) => self.packed = Some(packed.clone()),
                // Open and too small to pack (or never open: unreachable).
                None => return self.open.get().is_none(),
            }
        }
        // Asked while the open form is still here to answer (and may
        // already hold the answer: `Shared` remembers a passed check).
        if let Some(open) = self.open.get() {
            self.facts.valid.get_or_init(|| open.validate());
        }
        self.open = OnceLock::new();
        true
    }

    /// Gives up the packed form and keeps the mesh open, with the same
    /// stamp (the contents don't change): for a mesh the idle packer packed
    /// that keeps being read, so it isn't opened and shed over and over.
    /// Copies elsewhere (undo steps) keep their packed form.
    pub fn keep_open(&mut self) {
        let Some(packed) = self.packed_form() else {
            return;
        };
        let open = match self.open.get() {
            Some(open) => open.clone(),
            // Opening on purpose, like `open()`: not counted.
            None => Shared::new(packed.to_mesh()),
        };
        self.open = OnceLock::from(open);
        self.packed = None;
        self.facts = Arc::default();
    }

    /// The largest point coordinate, in absolute value (`Shared<Mesh>::reach`),
    /// without opening a packed slot.
    pub fn reach(&self) -> f64 {
        match self.packed_form() {
            Some(packed) => self.extent(packed).0,
            None => self.shared().reach(),
        }
    }

    /// The points' bounds (`Shared<Mesh>::bounds`), without opening a
    /// packed slot.
    pub fn bounds(&self) -> Option<(DVec3, DVec3)> {
        match self.packed_form() {
            Some(packed) => self.extent(packed).1,
            None => self.shared().bounds(),
        }
    }

    /// Reach and bounds of a slot with a packed form, read from its
    /// packed points once for every copy of the slot.
    fn extent(&self, packed: &PackedMesh) -> (f64, Option<(DVec3, DVec3)>) {
        *self
            .facts
            .extent
            .get_or_init(|| packed_mesh::extent(packed))
    }

    /// `Mesh::face_summary`, without opening a packed slot.
    pub fn face_summary(&self) -> Arc<FaceSummary> {
        match self.packed_form() {
            Some(packed) => self
                .facts
                .summary
                .get_or_init(|| Arc::new(packed_mesh::face_summary(packed)))
                .clone(),
            None => self.shared().face_summary(),
        }
    }

    /// The number of points, without opening a packed slot.
    pub fn point_count(&self) -> usize {
        self.read().as_read().point_count()
    }

    /// The number of polygons, without opening a packed slot.
    pub fn polygon_count(&self) -> usize {
        self.read().as_read().polygon_count()
    }

    /// The mesh's attributes (UV map choice, normals, line kinds, Solid
    /// Sketch ...), without opening a packed slot: a packed form keeps
    /// them as they are.
    pub fn read_attributes(&self) -> &crate::MeshAttributes {
        self.read().as_read().attributes()
    }

    /// Whether the scene file writes any of this mesh's arrays packed
    /// (`mesh_pack::mesh_packs`), without opening a packed slot: a packed
    /// form has at least `PACK_MIN_POLYGONS` polygons (`worth_packing`),
    /// so it always does; a smaller one made another way is asked open.
    pub fn writes_packed_arrays(&self) -> bool {
        match self.read() {
            MeshView::Open(mesh) => crate::mesh_pack::mesh_packs(mesh),
            MeshView::Packed(packed) if crate::mesh_pack::packs(packed.polygon_count()) => true,
            MeshView::Packed(_) => crate::mesh_pack::mesh_packs(self.shared()),
        }
    }

    /// The number of polygon corners, without opening a packed slot.
    pub fn corner_count(&self) -> usize {
        self.read().as_read().corner_count()
    }

    /// `Mesh::edges().len()`, without opening a packed slot unless it has
    /// line or curve polygons (`PackedMesh::edge_count`). Remembered for
    /// the slot and its copies; the open form remembers its own
    /// (`topology_cache.rs`).
    pub fn edge_count(&self) -> usize {
        if let Some(open) = self.open.get() {
            return open.edges().len();
        }
        if let Some(&known) = self.facts.edges.get() {
            return known;
        }
        let packed = self
            .packed_form()
            .expect("a mesh slot always holds one form");
        match packed.edge_count() {
            Some(count) => *self.facts.edges.get_or_init(|| count),
            None => self.shared().edges().len(),
        }
    }

    /// True when both slots hold the same polygons (the same corners in
    /// the same order and the same line or curve kinds; an open line has
    /// one edge fewer) over the same number of points: their points may
    /// differ, so every point, polygon, corner and edge identity names
    /// the same component. Doesn't open either slot.
    pub fn same_polygons(a: &Self, b: &Self) -> bool {
        if Self::same(a, b) {
            return true;
        }
        match (a.read(), b.read()) {
            (MeshView::Open(x), MeshView::Open(y)) => {
                x.vertices.len() == y.vertices.len()
                    && x.faces.len() == y.faces.len()
                    && x.attributes.representations == y.attributes.representations
                    && (Shared::same(&x.faces, &y.faces)
                        || x.faces
                            .iter()
                            .zip(y.faces.iter())
                            .all(|(f, g)| f.vertices == g.vertices))
            }
            (MeshView::Packed(x), MeshView::Packed(y)) => {
                x.point_count() == y.point_count()
                    && x.attributes().representations == y.attributes().representations
                    && x.starts() == y.starts()
                    && x.corners() == y.corners()
            }
            (x, y) => {
                let (x, y) = (x.as_read(), y.as_read());
                x.point_count() == y.point_count()
                    && x.polygon_count() == y.polygon_count()
                    && x.attributes().representations == y.attributes().representations
                    && (0..x.polygon_count()).all(|f| x.polygon(f) == y.polygon(f))
            }
        }
    }

    /// What caches that share work between items showing the same mesh
    /// key it by, without opening a packed slot: the open allocation's
    /// address (`Shared::addr`) for a slot with no packed form, and for
    /// one with a packed form a number made from its stamp, which every
    /// copy of the slot keeps and any change replaces. The two kinds never
    /// meet: stamps count up from 1, and the stamp-made numbers count down
    /// from the top of the address range, where no allocation lives. A
    /// form a pack job made counts too (huge-scene E3e): the key changes
    /// once when the job lands, and the copy that then sheds its open form
    /// is never opened again by a view that keys on it.
    pub fn cache_id(&self) -> usize {
        if self.packed_form().is_some() {
            self.content_id()
        } else {
            self.shared().addr()
        }
    }

    /// A number for the slot's content that every copy keeps and any
    /// change replaces (made from the stamp, counting down from the top of
    /// the address range): `cache_id` for a packed slot. A view that keyed
    /// an open slot by its allocation tells by this that the slot it now
    /// sees packed holds the same content (huge-scene E3e).
    pub fn content_id(&self) -> usize {
        usize::MAX - self.stamp as usize
    }

    /// Opens the slot for reading without counting it as a hidden open
    /// (for the active mesh, which is opened on purpose). Keeps the packed
    /// form and the stamp.
    pub fn open(&self) -> &Mesh {
        self.open.get_or_init(|| {
            Shared::new(
                self.packed_form()
                    .expect("a mesh slot always holds one form")
                    .to_mesh(),
            )
        })
    }

    /// True when both slots hold the same contents without comparing them:
    /// the same stamp, or the same shared open allocation. False does not
    /// mean different.
    pub fn same(a: &Self, b: &Self) -> bool {
        a.stamp == b.stamp
            || matches!((a.open.get(), b.open.get()), (Some(x), Some(y)) if Shared::same(x, y))
    }

    /// An owned copy of the open mesh.
    pub fn to_owned_value(&self) -> Mesh {
        self.shared().to_owned_value()
    }

    /// `Mesh::validate`, memoised on the open allocation (see `shared.rs`),
    /// or for a slot with a packed form on the slot (and its copies), so
    /// asking again doesn't open it. A slot that was never open is checked
    /// from its packed lists (`PackedMesh::validate_plain`); only a mesh
    /// with lines, creases, UV record ids or exceptional edges is checked
    /// through a passing open copy.
    pub fn validate(&self) -> Result<()> {
        match self.packed_form() {
            Some(packed) => self
                .facts
                .valid
                .get_or_init(|| match self.open.get() {
                    Some(open) => open.validate(),
                    None => packed
                        .validate_plain()
                        .unwrap_or_else(|| packed.to_mesh().validate()),
                })
                .clone(),
            None => self.shared().validate(),
        }
    }

    /// For a slot that holds a packed form and was never open: its
    /// validity read from the packed lists (`PackedMesh::validate_plain`)
    /// and remembered, so [`Self::validate`] doesn't work it out again.
    /// `None`, with nothing remembered, when the lists can't answer (the
    /// mesh has lines, creases, UV record ids or exceptional edges) or the
    /// slot has an open form.
    pub fn validate_plain(&self) -> Option<Result<()>> {
        let packed = self.packed_form()?;
        if self.open.get().is_some() {
            return None;
        }
        if let Some(known) = self.facts.valid.get() {
            return Some(known.clone());
        }
        let answer = packed.validate_plain()?;
        Some(self.facts.valid.get_or_init(|| answer).clone())
    }

    /// The two slots' contents compared in whichever forms they hold,
    /// opening neither.
    fn same_contents(a: &Self, b: &Self) -> bool {
        match (a.read(), b.read()) {
            (MeshView::Open(x), MeshView::Open(y)) => x == y,
            (MeshView::Packed(x), MeshView::Packed(y)) => x == y,
            (x, y) => packed_mesh::same_contents(x.as_read(), y.as_read()),
        }
    }
}

impl Default for MeshSlot {
    fn default() -> Self {
        Self::new(Mesh::default())
    }
}
impl Clone for MeshSlot {
    /// A slot that holds a packed form is copied packed: its open copy,
    /// when it has one, was opened only to be read, and a copy that kept
    /// it (an undo checkpoint, a drag's base scene) would keep the full
    /// form in memory after the slot itself is packed again.
    fn clone(&self) -> Self {
        let open = OnceLock::new();
        let packed = self.packed_form().cloned();
        if let Some(mesh) = self.open.get().filter(|_| packed.is_none()) {
            let _ = open.set(mesh.clone());
        }
        Self {
            open,
            packed,
            facts: self.facts.clone(),
            stamp: self.stamp,
        }
    }
}
impl std::ops::Deref for MeshSlot {
    type Target = Mesh;
    fn deref(&self) -> &Mesh {
        self.shared()
    }
}
impl std::ops::DerefMut for MeshSlot {
    fn deref_mut(&mut self) -> &mut Mesh {
        self.shared_mut()
    }
}
impl From<Mesh> for MeshSlot {
    fn from(mesh: Mesh) -> Self {
        Self::new(mesh)
    }
}
impl From<Shared<Mesh>> for MeshSlot {
    fn from(mesh: Shared<Mesh>) -> Self {
        Self::new(mesh)
    }
}
impl From<&MeshSlot> for Shared<Mesh> {
    fn from(slot: &MeshSlot) -> Self {
        slot.shared().clone()
    }
}
impl From<MeshSlot> for Shared<Mesh> {
    fn from(slot: MeshSlot) -> Self {
        slot.shared().clone()
    }
}
impl PartialEq for MeshSlot {
    fn eq(&self, other: &Self) -> bool {
        Self::same(self, other) || Self::same_contents(self, other)
    }
}
/// For caches that still hold a `Shared<Mesh>` key: equal when the slot's
/// open copy is that allocation, or the contents match.
impl PartialEq<MeshSlot> for Shared<Mesh> {
    fn eq(&self, slot: &MeshSlot) -> bool {
        match slot.read() {
            MeshView::Open(open) => {
                slot.open.get().is_some_and(|o| Shared::same(self, o)) || **self == *open
            }
            MeshView::Packed(packed) => packed_mesh::same_contents(&**self, packed),
        }
    }
}
impl PartialEq<Mesh> for MeshSlot {
    fn eq(&self, other: &Mesh) -> bool {
        match self.read() {
            MeshView::Open(open) => open == other,
            MeshView::Packed(packed) => packed_mesh::same_contents(packed, other),
        }
    }
}
impl std::fmt::Debug for MeshSlot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.read() {
            MeshView::Open(mesh) => mesh.fmt(f),
            MeshView::Packed(packed) => write!(
                f,
                "PackedMesh({} points, {} polygons)",
                packed.point_count(),
                packed.polygon_count()
            ),
        }
    }
}
impl Serialize for MeshSlot {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        match self.read() {
            MeshView::Open(mesh) => mesh.serialize(s),
            // Written from its lists, the same bytes as its open form
            // would write; a mesh with a list too short to pack (rare: a
            // packed mesh has 1,024 polygons or more) goes through a
            // temporary open copy.
            MeshView::Packed(packed) if crate::mesh_pack::from_lists::writes(packed) => {
                crate::mesh_pack::from_lists::serialize(packed, s)
            }
            MeshView::Packed(packed) => packed.to_mesh().serialize(s),
        }
    }
}
impl<'de> Deserialize<'de> for MeshSlot {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        Mesh::deserialize(d).map(Self::new)
    }
}
