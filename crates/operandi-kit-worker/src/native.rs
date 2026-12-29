//! API 4 bootstrapping for trusted native code inside a kit worker.

mod mesh;
mod positions;

pub use mesh::{Field, ValueKind};

use libloading::Library;
use operandi_kit_api::abi::{
    Buffer, CapabilityInfo, HostV4, KitV4, Limit, MAJOR, MINOR, OpenKit, Status, TableHeader, Text,
};
use operandi_kit_api::capability::{Catalog, Requirement};
use std::path::Path;
use std::sync::OnceLock;

/// Keeps the reviewed library and its bootstrap tables live in the child.
pub struct NativeKit {
    library: Library,
    positions: std::collections::BTreeMap<String, operandi_kit_api::abi::EvaluatePositions>,
    meshes: mesh::Evaluators,
    host: Box<HostV4>,
    _kit: Box<KitV4>,
}

static CAPABILITIES: OnceLock<Catalog> = OnceLock::new();

impl NativeKit {
    /// Call in a dedicated child after validating the package and obtaining trust.
    ///
    /// # Safety
    ///
    /// The trusted library implements the published API 4 calling convention
    /// and obeys the ABI's pointer and storage requirements.
    pub unsafe fn open(path: &Path, catalog: Catalog) -> Result<Self, String> {
        CAPABILITIES
            .set(catalog)
            .map_err(|_| "Native runtime already initialized")?;
        let library = load_library(path).map_err(|e| e.to_string())?;
        let host = Box::new(HostV4 {
            header: header::<HostV4>(),
            capability: Some(query),
            reserve_result: Some(mesh::reserve_result),
            explain: Some(mesh::explain),
        });
        let mut kit = Box::new(KitV4 {
            header: header::<KitV4>(),
            mesh_evaluate_revision: 0,
            reserved: 0,
        });
        // SAFETY: the API 4 entry point has the published OpenKit signature.
        // Both pointers are aligned, initialized and live for the library's lifetime.
        let status = unsafe {
            let open = library
                .get::<OpenKit>(b"op_kit_open\0")
                .map_err(|e| e.to_string())?;
            open(&*host, &mut *kit)
        };
        if status != Status::OK {
            return Err(format!("op_kit_open returned status {}", status.0));
        }
        // The kit answers with as much of the table as it knows: a 4.0 kit
        // the header alone, a 4.1 kit all of it.
        let known = kit.header.byte_size as usize;
        if !kit.header.supports(0, size_of::<TableHeader>()) || known > size_of::<KitV4>() {
            return Err("Invalid native kit table header".into());
        }
        let revision_end = std::mem::offset_of!(KitV4, mesh_evaluate_revision) + size_of::<u32>();
        let mesh_revision = if known >= revision_end {
            kit.mesh_evaluate_revision
        } else {
            0
        };
        Ok(Self {
            library,
            positions: Default::default(),
            meshes: mesh::Evaluators::built_for(mesh_revision),
            host,
            _kit: kit,
        })
    }
}

#[cfg(not(windows))]
fn load_library(path: &Path) -> Result<Library, libloading::Error> {
    // SAFETY: only the trusted child opens its staged library and runs initializers.
    unsafe { Library::new(path) }
}

#[cfg(windows)]
fn load_library(path: &Path) -> Result<Library, libloading::Error> {
    use libloading::os::windows::{LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32};
    // SAFETY: the trusted child opens an absolute path to its staged library.
    // Keep dependencies in the kit library directory or the system directory.
    unsafe {
        libloading::os::windows::Library::load_with_flags(
            path,
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
        .map(Library::from)
    }
}

fn header<T>() -> TableHeader {
    TableHeader {
        byte_size: size_of::<T>() as u32,
        api_major: MAJOR,
        api_minor: MINOR,
    }
}

unsafe extern "C" fn query(
    name: Text,
    major: u32,
    limits: Buffer<Limit>,
    info: *mut CapabilityInfo,
) -> Status {
    /// Keeps the foreign name read bounded within a worker.
    const MAX_NAME_BYTES: u64 = 256;
    if name.data.is_null()
        || name.count == 0
        || name.count > MAX_NAME_BYTES
        || info.is_null()
        || !info.is_aligned()
    {
        return Status::INVALID_INPUT;
    }
    // SAFETY: the native contract requires name.data to point to name.count readable bytes.
    let bytes = unsafe { std::slice::from_raw_parts(name.data, name.count as usize) };
    let Ok(name) = std::str::from_utf8(bytes) else {
        return Status::INVALID_INPUT;
    };
    let Ok(key) = format!("{name}@{major}").parse::<Requirement>() else {
        return Status::INVALID_INPUT;
    };
    {
        let Some(value) = CAPABILITIES.get().and_then(|state| state.get(&key)) else {
            return Status::UNAVAILABLE;
        };
        // SAFETY: the native caller provides aligned, writable output.
        unsafe {
            info.write(CapabilityInfo {
                minor: value.minor,
                limit_count: value.limits.len() as u32,
            })
        };
        if limits.capacity < value.limits.len() as u64 {
            return Status::BUFFER_TOO_SMALL;
        }
        if !value.limits.is_empty() && (limits.data.is_null() || !limits.data.is_aligned()) {
            return Status::INVALID_INPUT;
        }
        for (index, (name, value)) in value.limits.iter().enumerate() {
            // SAFETY: the supplied capacity covers these writes. Names borrow the
            // negotiated catalog, which is held for the life of this worker.
            unsafe {
                limits.data.add(index).write(Limit {
                    name: Text {
                        data: name.as_ptr(),
                        count: name.len() as u64,
                    },
                    value: *value,
                });
            }
        }
        Status::OK
    }
}
