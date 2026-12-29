//! What a kit remembers between sessions (`operandi.settings`, kit
//! platform design 2.4): one JSON object per kit, `<folder>/<kit id>.json`.
//!
//! Every write reads the file first and replaces it whole, so two Operandi
//! windows lose nothing by setting different keys. A file that can't be
//! read is never written over.
use crate::Result;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

fn file(folder: &Path, kit: &str) -> Result<PathBuf> {
    // The id becomes a file name, so it must be a kit's and nothing else.
    crate::kit_manifest::check_id(kit)?;
    Ok(folder.join(format!("{kit}.json")))
}

/// Everything kit `kit` keeps.
pub fn all(folder: &Path, kit: &str) -> Result<Map<String, Value>> {
    let path = file(folder, kit)?;
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(format!("Couldn't read {}: {e}", path.display())),
    };
    serde_json::from_str(&text).map_err(|e| format!("{} isn't valid: {e}", path.display()))
}

/// Keeps `value` under `key`; `None` forgets the key. Whether that changed
/// anything.
pub fn set(folder: &Path, kit: &str, key: &str, value: Option<Value>) -> Result<bool> {
    if key.is_empty() {
        return Err("Give the setting a name".into());
    }
    let mut kept = all(folder, kit)?;
    let before = match value.clone() {
        Some(value) => kept.insert(key.to_owned(), value),
        None => kept.remove(key),
    };
    if before == value {
        return Ok(false);
    }
    if kept.is_empty() {
        return forget(folder, kit).map(|()| true);
    }
    std::fs::create_dir_all(folder)
        .map_err(|e| format!("Couldn't make {}: {e}", folder.display()))?;
    let text = serde_json::to_vec_pretty(&kept).map_err(|e| e.to_string())?;
    crate::persistence::write_atomic(&file(folder, kit)?, &text).map(|()| true)
}

/// Whether kit `kit` keeps anything.
pub fn has_any(folder: &Path, kit: &str) -> bool {
    file(folder, kit).is_ok_and(|path| path.is_file())
}

/// Forgets everything kit `kit` keeps.
pub fn forget(folder: &Path, kit: &str) -> Result<()> {
    let path = file(folder, kit)?;
    match std::fs::remove_file(&path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("Couldn't remove {}: {e}", path.display()))
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!(
            "operandi-kit-settings-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn values_are_kept_per_kit_until_forgotten() {
        let f = folder("kept");
        assert_eq!(all(&f, "toy"), Ok(Map::new()));
        set(&f, "toy", "path", Some(json!("/a"))).unwrap();
        set(&f, "toy", "sizes", Some(json!([1, 2.5]))).unwrap();
        set(&f, "other", "path", Some(json!("/b"))).unwrap();
        let kept = all(&f, "toy").unwrap();
        assert_eq!(kept["path"], "/a");
        assert_eq!(kept["sizes"], json!([1, 2.5]));
        set(&f, "toy", "sizes", None).unwrap();
        assert_eq!(all(&f, "toy").unwrap().len(), 1);
        set(&f, "toy", "path", None).unwrap();
        assert!(!has_any(&f, "toy"), "an empty file goes");
        forget(&f, "other").unwrap();
        forget(&f, "other").unwrap();
        assert!(!has_any(&f, "other"));
        let _ = std::fs::remove_dir_all(&f);
    }

    #[test]
    fn a_damaged_file_and_a_strange_id_are_refused() {
        let f = folder("damaged");
        std::fs::create_dir_all(&f).unwrap();
        std::fs::write(f.join("toy.json"), "{ half").unwrap();
        assert!(all(&f, "toy").is_err());
        assert!(set(&f, "toy", "a", Some(json!(1))).is_err());
        assert_eq!(
            std::fs::read_to_string(f.join("toy.json")).unwrap(),
            "{ half"
        );
        assert!(set(&f, "../toy", "a", Some(json!(1))).is_err());
        assert!(set(&f, "toy", "", Some(json!(1))).is_err());
        let _ = std::fs::remove_dir_all(&f);
    }
}
