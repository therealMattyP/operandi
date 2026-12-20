//! Where a Layout scene's object load points on disk. A relative name is
//! looked up next to the scene and in its parent (the content folder); a
//! name that is unsafe, climbs out with `..`, or matches two different
//! files is refused rather than guessed.
use crate::Result;
use std::path::{Component, Path, PathBuf};

const BAD_PATH: &str = "Unsafe or ambiguous object path in Layout scene";

fn safe(name: &str) -> bool {
    let suffix = if cfg!(windows) && name.as_bytes().get(1) == Some(&b':') {
        &name[2..]
    } else {
        name
    };
    !name.is_empty()
        && name.trim() == name
        && !name.starts_with("//")
        && !name.starts_with("\\\\")
        && (cfg!(windows) || !name.contains('\\'))
        && !suffix.contains(['"', ':'])
        && !name.chars().any(char::is_control)
}

fn same(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(x),Ok(y)) if x == y)
}

pub(in crate::interchange) fn resolve_object_path(dir: &Path, raw: &str) -> Result<PathBuf> {
    let mac = raw.starts_with(':');
    let name = raw.replacen(':', "/", usize::from(mac));
    if !safe(&name) {
        return Err(BAD_PATH.into());
    }
    let mut path = PathBuf::from(&name);
    if path
        .components()
        .any(|part| matches!(part, Component::ParentDir))
    {
        return Err(BAD_PATH.into());
    }
    if path.is_relative() {
        // Layout can search both the scene directory and content root.
        // Never infer identity from the basename alone.
        if path
            .components()
            .any(|part| matches!(part, Component::Prefix(_) | Component::RootDir))
        {
            return Err(BAD_PATH.into());
        }
        let sibling = dir.join(&path);
        let content = dir.parent().map(|p| p.join(&path)).filter(|p| p.is_file());
        path = match (sibling.is_file(), content) {
            (true, Some(other)) if !same(&sibling, &other) => return Err(BAD_PATH.into()),
            (false, Some(other)) => other,
            _ => sibling,
        };
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn ambiguous_relative_reference_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("Body one.lwo"), []).unwrap();
        let scenes = dir.path().join("Scenes");
        fs::create_dir(&scenes).unwrap();
        fs::write(scenes.join("Body one.lwo"), []).unwrap();
        assert!(resolve_object_path(&scenes, "Body one.lwo").is_err());
        assert!(resolve_object_path(&scenes, "../Body one.lwo").is_err());
        let only = resolve_object_path(dir.path(), "Body one.lwo").unwrap();
        assert_eq!(only, dir.path().join("Body one.lwo"));
    }
}
