//! Where a running kit may write files Operandi writes for it
//! (`operandi.write_vdb` in kit Python): inside its `[permissions]
//! folders` (docs/KITS.md). The app records each kit's folders, expanded
//! on this computer, when it turns the kit's Python part on, and drops
//! them when it turns it off.
//!
//! Python isn't sandboxed, so this is no wall a kit can't climb; it keeps
//! a kit's own mistakes (a wrong `{cache}` path, a `..`) from writing
//! where the person never agreed to.
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{LazyLock, Mutex};

static FOLDERS: LazyLock<Mutex<HashMap<String, Vec<PathBuf>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn folders() -> std::sync::MutexGuard<'static, HashMap<String, Vec<PathBuf>>> {
    FOLDERS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Kit `kit` is on: it may write inside the `[permissions] folders`
/// entries `entries` (`{cache}/...`); entries that don't expand here are
/// left out.
pub fn set(kit: &str, entries: &[String]) {
    let expanded = entries
        .iter()
        .filter_map(|e| crate::kit_manifest::expand_folder(e))
        .collect();
    set_expanded(kit, expanded);
}

/// [`set`] with folders already expanded (tests).
pub fn set_expanded(kit: &str, folders_on_disk: Vec<PathBuf>) {
    folders().insert(kit.to_string(), folders_on_disk);
}

/// Kit `kit` is off: it may write nowhere.
pub fn clear(kit: &str) {
    folders().remove(kit);
}

/// Kit `kit`'s folders on this computer, as [`set`] expanded them.
pub fn folders_of(kit: &str) -> Vec<PathBuf> {
    folders().get(kit).cloned().unwrap_or_default()
}

/// Why a write was refused: `operandi.write_vdb` raises `PermissionError`
/// for it (`ValueError` for a path that is no path).
#[derive(Clone, Debug, PartialEq)]
pub enum Refused {
    /// Not an absolute path to a file, or one with `..` in it.
    BadPath(String),
    /// Outside the kit's folders.
    Outside(String),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::BadPath(s) | Refused::Outside(s) => f.write_str(s),
        }
    }
}

/// `path` as an absolute path a writer `kit` may write: any path for a
/// script (`kit` is `None`; provisional, see SPECIFICATION_QUESTIONS.md),
/// else one inside a folder of the kit's that is on.
pub fn check(kit: Option<&str>, path: &str) -> Result<PathBuf, Refused> {
    let p = Path::new(path);
    if !p.is_absolute() || p.file_name().is_none() {
        return Err(Refused::BadPath(format!(
            "{path} isn't an absolute path to a file"
        )));
    }
    if p.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(Refused::BadPath(format!("{path} may not contain \"..\"")));
    }
    let Some(kit) = kit else {
        return Ok(p.to_path_buf());
    };
    let all = folders();
    let Some(mine) = all.get(kit) else {
        return Err(Refused::Outside(format!(
            "Kit {kit} isn't on, or declares no [permissions] folders"
        )));
    };
    if mine.iter().any(|f| p.starts_with(f) && p != f) {
        Ok(p.to_path_buf())
    } else {
        Err(Refused::Outside(format!(
            "Kit {kit} may only write inside its [permissions] folders, not {path}"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kit_writes_only_inside_its_folders() {
        let root = std::env::temp_dir().join("operandi-kit-write-folders");
        let mine = root.join("mine");
        set_expanded("folders_toy", vec![mine.clone()]);
        let inside = mine.join("a/volume.vdb");
        let s = |p: &Path| p.to_string_lossy().into_owned();
        assert_eq!(check(Some("folders_toy"), &s(&inside)), Ok(inside.clone()));
        let outside = root.join("other/volume.vdb");
        assert!(matches!(
            check(Some("folders_toy"), &s(&outside)),
            Err(Refused::Outside(_))
        ));
        // A neighbour whose name only starts like the folder is outside.
        let neighbour = root.join("mine2/volume.vdb");
        assert!(check(Some("folders_toy"), &s(&neighbour)).is_err());
        let sneaky = format!("{}/../other/volume.vdb", s(&mine));
        assert!(matches!(
            check(Some("folders_toy"), &sneaky),
            Err(Refused::BadPath(_))
        ));
        assert!(matches!(
            check(None, "volume.vdb"),
            Err(Refused::BadPath(_))
        ));
        assert!(check(None, &s(&outside)).is_ok(), "scripts write anywhere");
        clear("folders_toy");
        assert!(check(Some("folders_toy"), &s(&inside)).is_err());
    }
}
