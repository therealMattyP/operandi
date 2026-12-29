//! Where an installed Operandi keeps its settings and kits.
use std::path::{Path, PathBuf};

/// The data folder of a person whose home is `home`; `local_data` is
/// Windows' `LOCALAPPDATA`.
pub fn data_folder(home: &Path, local_data: Option<PathBuf>, windows: bool) -> PathBuf {
    let base = if windows {
        local_data.unwrap_or_else(|| home.join("AppData").join("Local"))
    } else {
        home.join("Library").join("Application Support")
    };
    base.join("Operandi-milestone1")
}
