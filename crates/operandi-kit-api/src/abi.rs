//! Native bootstrap tables. Pointers are local to the worker process.
use crate::identity::ItemId;
use std::mem::{offset_of, size_of};

pub const MAJOR: u16 = 4;
pub const MINOR: u16 = 1;
pub const CAPABILITY_INTRODUCED_IN: u16 = 0;
/// The minor that added whole-mesh evaluators ([`MeshCall`]).
pub const MESH_EVALUATE_INTRODUCED_IN: u16 = 1;
/// Whole-mesh evaluators are experimental: this goes up with each change
/// to them that a kit already built can't follow. A kit gives the number it
/// was built for in [`KitV4::mesh_evaluate_revision`].
pub const MESH_EVALUATE_REVISION: u32 = 1;

/// An integer status can safely carry a code added in a later minor.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status(pub u32);

impl Status {
    pub const OK: Self = Self(0);
    pub const INCOMPATIBLE: Self = Self(1);
    pub const UNAVAILABLE: Self = Self(2);
    pub const INVALID_INPUT: Self = Self(3);
    pub const BUFFER_TOO_SMALL: Self = Self(4);
    /// Since 4.1: the kit can't do it and has said why ([`Explain`]).
    pub const FAILED: Self = Self(5);
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableHeader {
    pub byte_size: u32,
    pub api_major: u16,
    pub api_minor: u16,
}

impl TableHeader {
    pub fn supports(self, introduced_in: u16, end: usize) -> bool {
        self.api_major == MAJOR
            && self.api_minor >= introduced_in
            && end >= size_of::<Self>()
            && self.byte_size as usize >= end
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Text {
    pub data: *const u8,
    pub count: u64,
}

#[repr(C)]
pub struct Span<T> {
    pub data: *const T,
    pub count: u64,
}

// Not derived: a span of any `T` is two plain numbers.
impl<T> Clone for Span<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Span<T> {}

#[repr(C)]
pub struct Buffer<T> {
    pub data: *mut T,
    pub capacity: u64,
}

/// Values are tagged at the native boundary. Consumers check the tag before reading the payload.
#[repr(C)]
#[derive(Clone, Copy)]
pub union ValuePayload {
    pub boolean: u8,
    pub integer: i64,
    pub number: f64,
    pub text: Text,
    pub item: ItemId,
    /// Since 4.1.
    pub items: Span<ItemId>,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct TaggedValue {
    pub tag: u32,
    pub payload: ValuePayload,
}

impl TaggedValue {
    pub const BOOL: u32 = 1;
    pub const INTEGER: u32 = 2;
    pub const NUMBER: u32 = 3;
    pub const TEXT: u32 = 4;
    pub const ITEM: u32 = 5;
    /// Since 4.1.
    pub const ITEMS: u32 = 6;
}

#[repr(C)]
pub struct Limit {
    pub name: Text,
    pub value: u64,
}

#[repr(C)]
pub struct CapabilityInfo {
    pub minor: u32,
    pub limit_count: u32,
}

pub type QueryCapability =
    unsafe extern "C" fn(Text, u32, Buffer<Limit>, *mut CapabilityInfo) -> Status;

/// Since 4.1. Names one call of an evaluator to [`ReserveResult`] and
/// [`Explain`]. It means nothing once the evaluator has returned.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Call {
    pub value: u64,
}

/// Gives the call's result memory: zeroed, at a multiple of 8, owned by the
/// host. Asking again discards the earlier buffer.
pub type ReserveResult = unsafe extern "C" fn(Call, u64, *mut Buffer<u8>) -> Status;

/// Says in a sentence why the call fails. The host copies the text.
pub type Explain = unsafe extern "C" fn(Call, Text) -> Status;

#[repr(C)]
pub struct HostV4 {
    pub header: TableHeader,
    pub capability: Option<QueryCapability>,
    /// Since 4.1.
    pub reserve_result: Option<ReserveResult>,
    pub explain: Option<Explain>,
}

impl HostV4 {
    pub const CAPABILITY_END: usize =
        offset_of!(Self, capability) + size_of::<Option<QueryCapability>>();

    /// # Safety
    ///
    /// The caller supplies an aligned, initialized header and readable storage
    /// through the advertised prefix. Future slots may lie beyond that prefix.
    pub unsafe fn capability_at(host: *const Self) -> Option<QueryCapability> {
        // SAFETY: only read the header until size and version cover the slot.
        let header = unsafe { (&raw const (*host).header).read() };
        if !header.supports(CAPABILITY_INTRODUCED_IN, Self::CAPABILITY_END) {
            return None;
        }
        // SAFETY: the checked prefix covers the initialized nullable function pointer.
        unsafe { (&raw const (*host).capability).read() }
    }
}

#[repr(C)]
pub struct KitV4 {
    pub header: TableHeader,
    /// Since 4.1: [`MESH_EVALUATE_REVISION`] of the header the kit was
    /// built with, written by a kit that exports evaluators; else 0.
    pub mesh_evaluate_revision: u32,
    pub reserved: u32,
}

pub type OpenKit = unsafe extern "C" fn(*const HostV4, *mut KitV4) -> Status;

/// One of a tool's or step's values: its field's key and the value.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NamedValue {
    pub key: Text,
    pub value: TaggedValue,
}

/// A place and three unit axes, in the space of the call's mesh.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    pub position: [f64; 3],
    pub axes: [[f64; 3]; 3],
}

/// The points `p` with `normal . p == offset`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Plane {
    pub normal: [f64; 3],
    pub offset: f64,
}

/// What a whole-mesh evaluator is called with (since 4.1). Later minors
/// only append fields.
#[repr(C)]
pub struct MeshCall {
    pub header: TableHeader,
    pub call: Call,
    /// The input mesh packet ([`crate::mesh_packet`]), at a multiple of 8.
    pub mesh: Span<u8>,
    pub values: Span<NamedValue>,
    /// [`MeshCall::TIME`] and its siblings.
    pub flags: u32,
    pub reserved: u32,
    pub seconds: f64,
    pub action_center: Frame,
    pub symmetry: Plane,
}

impl MeshCall {
    /// `seconds` is set.
    pub const TIME: u32 = 1;
    /// `action_center` is set.
    pub const ACTION_CENTER: u32 = 2;
    /// `symmetry` is set.
    pub const SYMMETRY: u32 = 4;
    /// The call is for a tool, not a Mesh Stack step.
    pub const TOOL: u32 = 8;
}

/// `op_mesh_evaluate_<name>`: a `[[tool]]`'s `evaluate` or a `[[meshop]]`
/// callback with `effect = "mesh"`, in a compiled kit. The pointers live for
/// the call. The result goes into memory from [`ReserveResult`]; none asked
/// for means the mesh stays as it is.
pub type EvaluateMesh = unsafe extern "C" fn(*const HostV4, *const MeshCall) -> Status;

/// Optional `op_mesh_positions_<callback>` symbol requested by the manifest.
/// JSON arguments and input bytes live for the call. On success the kit fills
/// the entire host-owned XYZ buffer. It must not retain any of the pointers.
pub type EvaluatePositions = unsafe extern "C" fn(Text, Span<u8>, Buffer<u8>) -> Status;
