//! Kits in their own processes (kit API 4), without any interface: which ones
//! may start, starting and watching them, and calling them. The app and
//! `operandi-mcp` both use it.
mod approval;
mod callbacks;
mod calls;
mod catalog;
mod child;
mod driver_host;
mod evaluation;
mod jobs;
mod mesh_positions;
mod shown;
mod tool_meshes;
mod workers;

pub use callbacks::CallbackPort;
pub use calls::{KitCalls, callback_job};
pub use catalog::interaction_review;
pub use child::run_child_if_requested;
pub use evaluation::EvaluationPort;
pub use jobs::source;
pub use shown::Shown;
pub use workers::{Polled, RunningKit, Workers};

pub(crate) type Result<T> = std::result::Result<T, String>;
