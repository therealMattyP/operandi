//! Host-side supervision and a process-local server for API 4 kits: their
//! callbacks, and the jobs in which a kit calls Operandi.

mod jobs;
pub mod native;
pub mod pages;
mod protocol;
mod server;
mod worker;

pub use jobs::{JOB_BUSY, JobEvent, JobPort, Jobs, Notice};
pub use operandi_kit_api as api;
pub use protocol::{Abilities, Post};
pub use server::{Callback, JobSide, Loaded, Outbox, echo, serve, serve_bulk, serve_kit};
pub use worker::{Event, Worker, WorkerError, carries_mesh, publish};

/// Internal argument for the bundled app's worker entry point.
pub const WORKER_ARG: &str = "--kit-api4-worker";

/// Maximum bytes in one callback's request or reply packet. A whole mesh
/// ([`carries_mesh`]) may be bigger.
pub const MAX_PACKET_BYTES: usize = protocol::MAX_BULK_BYTES;
